//! All routes carry the same inner, mutually authenticated TLS stream.
use crate::{
    protocol::{read, send, Message},
    security::{self, Identity},
    video::milliseconds,
};
use anyhow::{bail, ensure, Context, Result};
use std::{net::SocketAddr, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::timeout,
};
pub trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}
pub type Wire = Box<dyn Stream>;
pub type SecureWire = tokio_rustls::TlsStream<Wire>;
pub const PAIR_TIME: Duration = Duration::from_secs(300);
pub const SESSION_TIME: Duration = Duration::from_secs(3600);
pub const HANDSHAKE: Duration = Duration::from_secs(8);

#[derive(Clone, Default)]
pub struct Route {
    pub address: String,
    pub relay_cert: String,
}
impl Route {
    async fn relay(&self, host: bool, slot: &str) -> Result<Wire> {
        let mut tls = timeout(HANDSHAKE, async {
            let tcp = TcpStream::connect(&self.address).await?;
            tcp.set_nodelay(true)?;
            let pin = security::decode(&self.relay_cert)?;
            let mut stream = security::connector(&pin, None, false)?
                .connect(security::name(), tcp)
                .await?;
            security::check_pin(stream.get_ref().1, &pin)?;
            stream.write_u8(if host { b'H' } else { b'V' }).await?;
            stream.write_all(slot.as_bytes()).await?;
            stream.flush().await?;
            Ok::<_, anyhow::Error>(stream)
        })
        .await??;
        ensure!(tls.read_u8().await? == 1, "relay refused or expired");
        Ok(Box::new(tls))
    }
}
pub struct Offer {
    pub invitation: String,
    pub address: Option<SocketAddr>,
    route: Route,
    slot: String,
    secret: String,
    identity: Identity,
    listener: Option<TcpListener>,
    strict: bool,
    expires: tokio::time::Instant,
}
pub struct Connection {
    pub io: SecureWire,
    pub peer: String,
    pub local: String,
    pub hybrid: bool,
    pub details: String,
    pub ticket: String,
}

impl Offer {
    pub async fn bind(route: Route, strict: bool) -> Result<Self> {
        let identity = Identity::new()?;
        let secret = security::token()?;
        let (listener, slot) = if route.relay_cert.is_empty() {
            (
                Some(TcpListener::bind(&route.address).await?),
                "lan".to_owned(),
            )
        } else {
            (None, security::token()?)
        };
        let address = listener.as_ref().map(|s| s.local_addr()).transpose()?;
        let invitation = format!(
            "H2.{}.{}.{}.{}",
            milliseconds() + PAIR_TIME.as_millis() as u64,
            slot,
            secret,
            security::encode(&identity.cert)
        );
        Ok(Self {
            route,
            listener,
            identity,
            address,
            strict,
            secret,
            slot,
            invitation,
            expires: tokio::time::Instant::now() + PAIR_TIME,
        })
    }
    pub async fn accept(self) -> Result<Connection> {
        tokio::time::timeout_at(self.expires, async {
            if let Some(listener) = &self.listener {
                for attempt in 1..=5 {
                    let (socket, _) = listener.accept().await?;
                    socket.set_nodelay(true)?;
                    if let Ok(Ok(conn)) =
                        timeout(HANDSHAKE, self.authenticate(Box::new(socket))).await
                    {
                        return Ok(conn);
                    }
                    tokio::time::sleep(Duration::from_millis(250 * attempt)).await;
                }
                bail!("too many unsuccessful pairing attempts")
            }
            let stream = self.route.relay(true, &self.slot).await?;
            timeout(HANDSHAKE, self.authenticate(stream)).await?
        })
        .await
        .context("invitation expired")?
    }
    async fn authenticate(&self, mut socket: Wire) -> Result<Connection> {
        // The public preface selects a single trust anchor. No identity claim is
        // accepted until TLS proves possession AND the one-use invitation matches.
        let len = socket.read_u16().await? as usize;
        ensure!((128..=2048).contains(&len), "bad client identity");
        let mut cert = vec![0; len];
        socket.read_exact(&mut cert).await?;
        let mut tls = security::acceptor(&self.identity, Some(&cert), self.strict)?
            .accept(socket)
            .await?;
        let state = tls.get_ref().1;
        ensure!(
            state
                .peer_certificates()
                .and_then(|c| c.first())
                .is_some_and(|c| c.as_ref() == cert),
            "client identity changed"
        );
        let (details, hybrid) = security::details(state)?;
        ensure!(
            matches!(
                read(&mut tls).await?,
                Message::Hello {
                    jpeg: true,
                    regions: true
                }
            ),
            "incompatible client"
        );
        send(
            &mut tls,
            &Message::Hello {
                jpeg: true,
                regions: true,
            },
        )
        .await?;
        let Message::Request { secret, ticket } = read(&mut tls).await? else {
            bail!("expected request")
        };
        ensure!(
            security::hash(secret) == security::hash(&self.secret),
            "invalid pairing"
        );
        Ok(Connection {
            io: tls.into(),
            peer: security::hash(cert),
            local: self.identity.fingerprint(),
            hybrid,
            details,
            ticket,
        })
    }
}

pub async fn connect(
    route: Route,
    invitation: &str,
    identity: &Identity,
    ticket: String,
    strict: bool,
) -> Result<Connection> {
    ensure!(invitation.len() <= 4096, "invitation too long");
    let parts: Vec<_> = invitation.trim().split('.').collect();
    ensure!(
        parts.len() == 5 && parts[0] == "H2" && parts[3].len() == 43,
        "invalid invitation"
    );
    ensure!(
        parts[1].parse::<u64>()? > milliseconds(),
        "invitation expired"
    );
    let cert = security::decode(parts[4])?;
    let relay = !route.relay_cert.is_empty();
    ensure!(
        (!relay && parts[2] == "lan") || (relay && parts[2].len() == 43),
        "choose the invitation's connection route"
    );
    timeout(Duration::from_secs(15), async {
        let mut socket: Wire = if relay {
            route.relay(false, parts[2]).await?
        } else {
            let tcp = TcpStream::connect(&route.address).await?;
            tcp.set_nodelay(true)?;
            Box::new(tcp)
        };
        socket.write_u16(identity.cert.len() as u16).await?;
        socket.write_all(&identity.cert).await?;
        socket.flush().await?;
        let mut tls = security::connector(&cert, Some(identity), strict)?
            .connect(security::name(), socket)
            .await?;
        let state = tls.get_ref().1;
        ensure!(
            state
                .peer_certificates()
                .and_then(|c| c.first())
                .is_some_and(|c| c.as_ref() == cert),
            "host identity changed"
        );
        let (details, hybrid) = security::details(state)?;
        send(
            &mut tls,
            &Message::Hello {
                jpeg: true,
                regions: true,
            },
        )
        .await?;
        ensure!(
            matches!(
                read(&mut tls).await?,
                Message::Hello {
                    jpeg: true,
                    regions: true
                }
            ),
            "unsupported capabilities"
        );
        send(
            &mut tls,
            &Message::Request {
                secret: parts[3].to_owned(),
                ticket,
            },
        )
        .await?;
        Ok(Connection {
            io: tls.into(),
            peer: security::hash(cert),
            local: identity.fingerprint(),
            hybrid,
            details,
            ticket: String::new(),
        })
    })
    .await
    .context("connection timed out")?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn failed_secret_does_not_authorize_or_consume_valid_invite() -> Result<()> {
        let offer = Offer::bind(
            Route {
                address: "127.0.0.1:0".into(),
                ..Default::default()
            },
            true,
        )
        .await?;
        let route = Route {
            address: offer.address.unwrap().to_string(),
            ..Default::default()
        };
        let valid = offer.invitation.clone();
        let invalid = valid.replace(&offer.secret, &security::token()?);
        let accept = tokio::spawn(offer.accept());
        let mut wrong = connect(
            route.clone(),
            &invalid,
            &Identity::new()?,
            String::new(),
            true,
        )
        .await?;
        assert!(timeout(HANDSHAKE, read(&mut wrong.io)).await?.is_err());
        let id = Identity::new()?;
        let _verified = connect(route, &valid, &id, String::new(), true).await?;
        assert_eq!(accept.await??.peer, id.fingerprint());
        Ok(())
    }
    #[tokio::test]
    async fn tls_pair_and_consume_once() -> Result<()> {
        let offer = Offer::bind(
            Route {
                address: "127.0.0.1:0".into(),
                ..Default::default()
            },
            true,
        )
        .await?;
        let route = Route {
            address: offer.address.unwrap().to_string(),
            ..Default::default()
        };
        let code = offer.invitation.clone();
        let viewer = Identity::new()?;
        let accept = tokio::spawn(offer.accept());
        let mut c = connect(route.clone(), &code, &viewer, String::new(), true).await?;
        let mut s = accept.await??;
        assert!(s.hybrid && c.hybrid);
        assert_eq!(s.local, c.peer);
        assert_eq!(s.peer, c.local);
        assert_eq!(s.peer, viewer.fingerprint());
        send(&mut s.io, &Message::View).await?;
        assert!(matches!(read(&mut c.io).await?, Message::View));
        assert!(connect(route, &code, &viewer, String::new(), true)
            .await
            .is_err());
        Ok(())
    }
    #[tokio::test]
    async fn expires_and_wrong_root_fails() -> Result<()> {
        let mut offer = Offer::bind(
            Route {
                address: "127.0.0.1:0".into(),
                ..Default::default()
            },
            false,
        )
        .await?;
        let route = Route {
            address: offer.address.unwrap().to_string(),
            ..Default::default()
        };
        let code = offer.invitation.clone();
        let bad = format!(
            "{}.{}",
            code.rsplit_once('.').unwrap().0,
            security::encode(Identity::new()?.cert)
        );
        offer.expires = tokio::time::Instant::now() + Duration::from_millis(900);
        let accept = tokio::spawn(offer.accept());
        assert!(
            connect(route, &bad, &Identity::new()?, String::new(), false)
                .await
                .is_err()
        );
        assert!(accept.await?.is_err());
        Ok(())
    }
}
