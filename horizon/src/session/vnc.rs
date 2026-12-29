//! One attended LAN viewer, RFB 3.8 + VeNCrypt 0.2 X509Plain.
//! The only accepted login is "horizon" with a fresh invitation token.
//! No input, clipboard, OS account authentication or persistent listener.
use super::{Config, Event, Message, Stats, Worker};
use crate::{
    security::{self, Identity},
    transport::{PAIR_TIME, SESSION_TIME},
    video::Pixels,
};
use anyhow::{bail, ensure, Context, Result};
use std::{net::SocketAddr, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::{sleep, timeout},
};
use tokio_rustls::server::TlsStream;

const VERSION: &[u8; 12] = b"RFB 003.008\n";
const FORMAT: [u8; 16] = [32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 16, 8, 0, 0, 0, 0];

async fn authenticate(
    mut tcp: TcpStream,
    identity: &Identity,
    secret: &str,
    strict: bool,
) -> Result<TlsStream<TcpStream>> {
    tcp.set_nodelay(true)?;
    tcp.write_all(VERSION).await?;
    let mut version = [0; 12];
    tcp.read_exact(&mut version).await?;
    ensure!(&version == VERSION, "VNC requires RFB 3.8");
    tcp.write_all(&[1, 19]).await?;
    ensure!(tcp.read_u8().await? == 19, "VeNCrypt required");
    tcp.write_all(&[0, 2]).await?;
    ensure!(tcp.read_u16().await? == 2, "VeNCrypt 0.2 required");
    tcp.write_all(&[0, 1, 0, 0, 1, 6]).await?;
    ensure!(tcp.read_u32().await? == 262, "X509Plain required");
    tcp.write_u8(1).await?;
    let mut tls = security::acceptor(identity, None, strict)?
        .accept(tcp)
        .await?;
    ensure!(
        tls.read_u32().await? == 7 && tls.read_u32().await? == 43,
        "Invalid invitation"
    );
    let mut user = [0; 7];
    let mut value = [0; 43];
    tls.read_exact(&mut user).await?;
    tls.read_exact(&mut value).await?;
    ensure!(
        &user == b"horizon" && security::hash(value) == security::hash(secret),
        "Invalid invitation"
    );
    Ok(tls)
}

impl Worker {
    pub(super) async fn vnc(&mut self, config: Config) -> Result<()> {
        ensure!(
            config.company.is_none() && config.route.relay_cert.is_empty(),
            "VNC is limited to personal LAN sessions"
        );
        let addr: SocketAddr = config
            .route
            .address
            .parse()
            .context("Use a private IPv4 address and port")?;
        ensure!(
            matches!(addr.ip(),std::net::IpAddr::V4(ip) if ip.is_loopback() || ip.is_private()),
            "Use a specific private IPv4 address"
        );
        let listener = TcpListener::bind(addr).await?;
        let identity = Identity::for_host(addr.ip().to_string())?;
        let secret = security::token()?;
        let fingerprint = security::decode(&identity.fingerprint())?
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(":");
        self.events
            .send(Event::VncInvitation {
                secret: secret.clone(),
                address: listener.local_addr()?.to_string(),
                certificate: identity.cert.clone(),
                fingerprint: fingerprint.clone(),
            })
            .await?;
        let pairing = async {
            let (tcp, peer) = listener.accept().await?;
            drop(listener);
            let tls = timeout(
                Duration::from_secs(90),
                authenticate(tcp, &identity, &secret, config.strict),
            )
            .await??;
            Ok::<_, anyhow::Error>((tls, peer))
        };
        let (mut tls, peer) = tokio::select! {
            _=self.commands.recv()=>return Ok(()),
            result=timeout(PAIR_TIME,pairing)=>result??,
        };
        let (details, _) = security::details(tls.get_ref().1)?;
        self.events
            .send(Event::Peer {
                fingerprint: peer.to_string(),
                local: fingerprint,
                security: details,
                technician: None,
                sharing: false,
                control: false,
            })
            .await?;
        if !matches!(
            timeout(Duration::from_secs(90), self.commands.recv()).await?,
            Some(Message::View)
        ) {
            return Ok(());
        }
        // Only an approved local preview is published to source.
        let session = async {
            tls.write_u32(0).await?;
            tls.flush().await?;
            timeout(Duration::from_secs(10), tls.read_u8()).await??;
            let (width, height) = {
                let source = timeout(
                    Duration::from_secs(5),
                    self.source.wait_for(Option::is_some),
                )
                .await??;
                let (p, _) = source.as_ref().context("Missing display")?;
                (u16::try_from(p.width)?, u16::try_from(p.height)?)
            };
            tls.write_u16(width).await?;
            tls.write_u16(height).await?;
            tls.write_all(&FORMAT).await?;
            tls.write_u32(7).await?;
            tls.write_all(b"Horizon").await?;
            tls.flush().await?;
            let mut stats = Stats::default();
            let mut format = FORMAT;
            let mut rate = (tokio::time::Instant::now(), 0);
            loop {
                let kind = tls.read_u8().await?;
                if rate.0.elapsed() >= Duration::from_secs(1) {
                    rate = (tokio::time::Instant::now(), 0);
                }
                rate.1 += 1;
                ensure!(rate.1 <= 500, "VNC message rate exceeded");
                match kind {
                    0 => {
                        tls.read_exact(&mut [0; 3]).await?;
                        tls.read_exact(&mut format).await?;
                        ensure!(
                            format[..10] == FORMAT[..10]
                                && (format[10..13] == [16, 8, 0] || format[10..13] == [0, 8, 16]),
                            "Select full colour in the VNC viewer"
                        );
                    }
                    2 => {
                        tls.read_u8().await?;
                        let n = tls.read_u16().await?;
                        ensure!(n <= 256, "Too many encodings");
                        tls.read_exact(&mut vec![0; n as usize * 4]).await?;
                    }
                    3 => {
                        tls.read_u8().await?;
                        let region = [
                            tls.read_u16().await?,
                            tls.read_u16().await?,
                            tls.read_u16().await?,
                            tls.read_u16().await?,
                        ];
                        let packet = {
                            let src = self.source.borrow();
                            let (p, _) = src.as_ref().context("Capture stopped")?;
                            ensure!(
                                p.width == u32::from(width) && p.height == u32::from(height),
                                "Display changed, create a new invitation"
                            );
                            raw(p, region, format[10] == 16)?
                        };
                        timeout(Duration::from_secs(6), async {
                            tls.write_all(&packet).await?;
                            tls.flush().await
                        })
                        .await??;
                        stats.sequence += 1;
                        stats.bytes += packet.len() as u64;
                        self.stats.send_replace(stats.clone());
                        sleep(Duration::from_millis(200)).await;
                    }
                    // Ignore key and pointer traffic even from an interactive viewer.
                    4 => {
                        tls.read_exact(&mut [0; 7]).await?;
                    }
                    5 => {
                        tls.read_exact(&mut [0; 5]).await?;
                    }
                    6 => {
                        tls.read_exact(&mut [0; 3]).await?;
                        let len = tls.read_u32().await?;
                        ensure!(len <= 65536, "Disable VNC clipboard sync");
                        tls.read_exact(&mut vec![0; len as usize]).await?;
                    }
                    _ => bail!("Unsupported VNC message"),
                }
            }
        };
        tokio::select! {
            biased;
            _=self.commands.recv()=>Ok(()),
            result=timeout(SESSION_TIME,session)=>result.context("VNC session expired")?,
        }
    }
}

fn raw(p: &Pixels, region: [u16; 4], bgr: bool) -> Result<Vec<u8>> {
    let [x, y, w, h] = region.map(usize::from);
    let stride = p.width as usize;
    ensure!(
        w > 0
            && h > 0
            && x + w <= stride
            && y + h <= p.height as usize
            && w * h <= crate::video::MAX_PIXELS as usize,
        "Invalid VNC rectangle"
    );
    ensure!(
        p.rgb.len() == stride * p.height as usize * 3,
        "Invalid frame"
    );
    let mut out = Vec::with_capacity(16 + 4 * w * h);
    out.extend([0, 0, 0, 1]);
    for n in region {
        out.extend(n.to_be_bytes());
    }
    out.extend([0; 4]);
    for row in y..y + h {
        let offset = (row * stride + x) * 3;
        for &[r, g, b] in p.rgb[offset..offset + 3 * w].as_chunks::<3>().0 {
            out.extend(if bgr { [b, g, r, 0] } else { [r, g, b, 0] });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{session::Link, transport::Route, video::Profile};
    fn config() -> Config {
        Config {
            route: Route {
                address: "127.0.0.1:0".into(),
                relay_cert: String::new(),
            },
            input_available: false,
            strict: false,
            company: None,
            device: 0,
        }
    }
    async fn invite() -> (Link, String, Vec<u8>, TcpStream) {
        let mut host = Link::vnc_host(config());
        let Some(Event::VncInvitation {
            secret,
            address,
            certificate,
            ..
        }) = host.events.recv().await
        else {
            panic!()
        };
        let tcp = TcpStream::connect(address).await.unwrap();
        (host, secret, certificate, tcp)
    }
    #[tokio::test]
    async fn rejects_insecure_viewer() -> Result<()> {
        let (mut host, _, _, mut tcp) = invite().await;
        tcp.write_all(VERSION).await?;
        tcp.write_u8(1).await?;
        assert!(matches!(
            timeout(Duration::from_secs(3), host.events.recv()).await?,
            Some(Event::Closed(_))
        ));
        Ok(())
    }
    #[tokio::test]
    async fn vnc_requires_approval_and_only_returns_requested_pixels() -> Result<()> {
        timeout(Duration::from_secs(10), async {
            let (mut host, secret, cert, mut tcp) = invite().await;
            let mut version = [0; 12];
            tcp.read_exact(&mut version).await?;
            assert_eq!(&version, VERSION);
            tcp.write_all(VERSION).await?;
            assert_eq!(tcp.read_u16().await?, 0x0113);
            tcp.write_u8(19).await?;
            assert_eq!(tcp.read_u16().await?, 2);
            tcp.write_u16(2).await?;
            assert_eq!(tcp.read_u16().await?, 1);
            assert_eq!(tcp.read_u32().await?, 262);
            tcp.write_u32(262).await?;
            assert_eq!(tcp.read_u8().await?, 1);
            let mut tls = security::connector(&cert, None, false)?
                .connect("127.0.0.1".try_into()?, tcp)
                .await?;
            security::check_pin(tls.get_ref().1, &cert)?;
            tls.write_u32(7).await?;
            tls.write_u32(43).await?;
            tls.write_all(b"horizon").await?;
            tls.write_all(secret.as_bytes()).await?;
            tls.flush().await?;
            assert!(matches!(
                host.events.recv().await,
                Some(Event::Peer {
                    control: false,
                    sharing: false,
                    ..
                })
            ));
            let p = Profile::BALANCED;
            let pixels = Pixels::scale(3, 2, p, |n| [n as u8, 9, 10]);
            assert!(raw(&pixels, [2, 0, 2, 2], false).is_err());
            host.source.send_replace(Some((pixels, p)));
            assert!(timeout(Duration::from_millis(100), tls.read_u8())
                .await
                .is_err());
            host.commands.send(Message::View).await?;
            assert_eq!(tls.read_u32().await?, 0);
            tls.write_u8(1).await?;
            tls.flush().await?;
            let mut init = [0; 31];
            tls.read_exact(&mut init).await?;
            assert_eq!(&init[..4], &[0, 3, 0, 2]);
            assert_eq!(&init[24..], b"Horizon");
            tls.write_all(&[2, 0, 0, 1, 0, 0, 0, 0]).await?;
            tls.write_all(&[5, 0, 0, 0, 0, 0]).await?;
            tls.write_all(&[3, 0, 0, 1, 0, 1, 0, 2, 0, 1]).await?;
            tls.flush().await?;
            let mut update = [0; 24];
            tls.read_exact(&mut update).await?;
            assert_eq!(&update[16..], &[10, 9, 4, 0, 10, 9, 5, 0]);
            host.commands.send(Message::End).await?;
            assert!(matches!(host.events.recv().await, Some(Event::Closed(_))));
            Ok(())
        })
        .await?
    }
}
