//! One task per connection. Read futures live across writes, so a partially
//! received message is never discarded by a timer or UI command.
mod vnc;
use crate::{
    api::Service,
    protocol::{read, send, Message},
    security::Identity,
    transport::{self, Connection, Offer, Route, SecureWire, SESSION_TIME},
    video::{Decoder, Encoder, Pixels, Profile},
};
use anyhow::{bail, ensure, Context, Result};
use serde_json::json;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::{mpsc, watch},
    task::JoinHandle,
    time::{interval, timeout},
};

pub enum Event {
    Invitation(String),
    VncInvitation {
        secret: String,
        address: String,
        certificate: Vec<u8>,
        fingerprint: String,
    },
    Peer {
        fingerprint: String,
        local: String,
        security: String,
        technician: Option<String>,
        sharing: bool,
        control: bool,
    },
    Control(Message),
    Closed(String),
}
#[derive(Clone, Default)]
pub struct Stats {
    pub sequence: u64,
    pub bytes: u64,
    pub encode_us: u64,
    pub rtt_ms: u64,
}
pub struct Link {
    pub commands: mpsc::Sender<Message>,
    pub events: mpsc::Receiver<Event>,
    pub source: watch::Sender<Option<(Pixels, Profile)>>,
    pub remote: watch::Receiver<Option<Arc<Pixels>>>,
    pub stats: watch::Receiver<Stats>,
    task: JoinHandle<()>,
    disconnected: Arc<AtomicBool>,
}
struct Worker {
    disconnected: Arc<AtomicBool>,
    commands: mpsc::Receiver<Message>,
    events: mpsc::Sender<Event>,
    source: watch::Receiver<Option<(Pixels, Profile)>>,
    remote: watch::Sender<Option<Arc<Pixels>>>,
    stats: watch::Sender<Stats>,
}
pub struct Config {
    pub route: Route,
    pub input_available: bool,
    pub strict: bool,
    pub company: Option<Service>,
    pub device: i64,
}
impl Link {
    pub fn start(config: Config, invitation: Option<String>) -> Self {
        Self::launch(config, invitation, false)
    }
    pub fn vnc_host(config: Config) -> Self {
        Self::launch(config, None, true)
    }
    fn launch(config: Config, invitation: Option<String>, vnc: bool) -> Self {
        let (commands, rx) = mpsc::channel(64);
        let (tx, events) = mpsc::channel(64);
        let (source, raw) = watch::channel(None);
        let (images, remote) = watch::channel(None);
        let (metrics, stats) = watch::channel(Stats::default());
        let disconnected = Arc::new(AtomicBool::new(false));
        let done = disconnected.clone();
        let task = tokio::spawn(async move {
            let mut worker = Worker {
                disconnected: done,
                commands: rx,
                events: tx.clone(),
                source: raw,
                remote: images,
                stats: metrics,
            };
            let result = if vnc {
                worker.vnc(config).await
            } else {
                worker.run(config, invitation).await
            };
            worker.disconnected.store(true, Ordering::Release);
            let message = match result {
                Ok(()) => "Disconnected".into(),
                Err(e) => format!("{e:#}"),
            };
            let _ = tx.send(Event::Closed(message)).await;
        });
        Self {
            commands,
            events,
            source,
            remote,
            stats,
            task,
            disconnected,
        }
    }
    pub fn closed(&self) -> bool {
        self.disconnected.load(Ordering::Acquire) || self.task.is_finished()
    }
}
impl Drop for Link {
    fn drop(&mut self) {
        self.source.send_replace(None);
        // During pairing there is no active stream to close. Once connected the
        // writer notices channel closure and sends End before dropping the socket.
        if self.commands.try_send(Message::End).is_err() {
            self.task.abort();
        }
    }
}

impl Worker {
    async fn run(&mut self, config: Config, invitation: Option<String>) -> Result<()> {
        let host = invitation.is_none();
        let company = config.company;
        let pairing = async {
            if let Some(code) = invitation {
                let id = Identity::new()?;
                let ticket = if let Some(api) = &company {
                    api.call(json!({"action":"ticket","device":config.device,"fingerprint":id.fingerprint()})).await?["ticket"].as_str().context("missing ticket")?.to_owned()
                } else {
                    String::new()
                };
                transport::connect(config.route, &code, &id, ticket, config.strict).await
            } else {
                let offer = Offer::bind(config.route, config.strict).await?;
                self.events
                    .send(Event::Invitation(offer.invitation.clone()))
                    .await?;
                offer.accept().await
            }
        };
        let connection = tokio::select! {
            result=pairing=>result?,
            _=self.commands.recv()=>return Ok(())
        };
        let mut session = None;
        let mut technician = None;
        let mut control = config.input_available;
        let mut sharing = host;
        let hybrid = connection.hybrid;
        if host {
            if let Some(api) = &company {
                let v=api.call(json!({"action":"verify","ticket":connection.ticket,"fingerprint":connection.peer})).await?;
                ensure!(
                    hybrid || v["hybrid"] == false,
                    "company requires hybrid key exchange"
                );
                control &= v["control"] == true;
                sharing = v["sharing"] == true;
                technician = Some(
                    v["technician"]
                        .as_str()
                        .context("invalid technician")?
                        .to_string(),
                );
                session = Some((api, v["session"].as_i64().context("missing session")?));
            } else {
                ensure!(
                    connection.ticket.is_empty(),
                    "company device credentials required"
                )
            }
        }
        self.events
            .send(Event::Peer {
                fingerprint: connection.peer.clone(),
                local: connection.local.clone(),
                security: connection.details.clone(),
                technician,
                sharing,
                control,
            })
            .await?;
        let result = timeout(
            SESSION_TIME,
            self.stream(connection, host, session, hybrid, control, sharing),
        )
        .await;
        self.disconnected.store(true, Ordering::Release);
        if let Some((api, id)) = session {
            let api = api.clone();
            tokio::spawn(async move {
                let _ = api.call(json!({"action":"finish","session":id})).await;
            });
        }
        result.context("session expired")?
    }
    async fn stream(
        &mut self,
        connection: Connection,
        host: bool,
        company: Option<(&Service, i64)>,
        hybrid: bool,
        control: bool,
        mut sharing: bool,
    ) -> Result<()> {
        let (mut reader, mut writer) = tokio::io::split(connection.io);
        let mut decoder = Decoder::default();
        let mut encoder = Encoder::default();
        let mut allowed = false;
        let mut approved = false;
        let mut requested = false;
        let mut granted = None;
        let mut tick = interval(Duration::from_secs(2));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let start = Instant::now();
        let mut stats = Stats::default();
        let mut rate = (Instant::now(), 0u32);
        let mut last_size = (0, 0);
        let mut last_check = Instant::now();
        let mut reading = Box::pin(timeout(Duration::from_secs(15), read(&mut reader)));
        enum Next {
            Local(Message),
            Heartbeat,
            Peer(Message),
            Image,
        }
        loop {
            let next = tokio::select! {
                biased;
                msg = self.commands.recv() => Next::Local(msg.unwrap_or(Message::End)),
                _ = tick.tick() => Next::Heartbeat,
                result = &mut reading => Next::Peer(result.context("peer timeout")??),
                result = self.source.changed(), if host && allowed => {result?; Next::Image}
            };
            let outgoing = match next {
                Next::Local(msg) => {
                    if let Message::Tool(tool) = &msg {
                        if !allowed || granted.is_some() || !tool.permitted(host, sharing) {
                            continue;
                        }
                    } else if host {
                        match msg {
                            Message::View => {
                                ensure!(!allowed, "view already active");
                                if !approved {
                                    if let Some((api, id)) = company {
                                        api.call(json!({"action":"approved","session":id})).await?;
                                    }
                                    approved = true;
                                }
                                allowed = true;
                                self.source.mark_changed();
                            }
                            Message::Pause => {
                                allowed = false;
                                requested = false;
                                granted = None;
                                encoder.force_keyframe();
                                self.source.borrow_and_update();
                            }
                            Message::Grant { epoch } => {
                                ensure!(allowed && control && requested, "control unavailable");
                                requested = false;
                                granted = Some(epoch);
                            }
                            Message::Revoke => {
                                requested = false;
                                granted = None;
                            }
                            Message::End => {}
                            _ => bail!("invalid host command"),
                        }
                    } else {
                        if matches!(msg, Message::AskControl) {
                            ensure!(allowed && !requested, "control request unavailable");
                            requested = true;
                        }
                        ensure!(
                            matches!(
                                msg,
                                Message::AskControl | Message::Input { .. } | Message::End
                            ),
                            "invalid viewer command"
                        );
                    }
                    msg
                }
                Next::Heartbeat => {
                    ensure!(
                        approved || start.elapsed() < Duration::from_secs(90),
                        "approval timed out"
                    );
                    if let Some((api, id)) = company {
                        if last_check.elapsed() >= Duration::from_secs(4) {
                            let policy = api.call(json!({"action":"check","session":id})).await?;
                            ensure!(
                                (hybrid || policy["hybrid"] == false)
                                    && (!control || policy["control"] == true)
                                    && (!sharing || policy["sharing"] == true),
                                "company policy changed"
                            );
                            last_check = Instant::now();
                        }
                    }
                    Message::Ping(start.elapsed().as_millis() as u64)
                }
                Next::Peer(msg) => {
                    drop(reading);
                    if rate.0.elapsed() >= Duration::from_secs(1) {
                        rate = (Instant::now(), 0)
                    }
                    rate.1 += 1;
                    ensure!(rate.1 <= 400, "peer message rate exceeded");
                    let reply = match msg {
                        Message::End => {
                            self.disconnected.store(true, Ordering::Release);
                            close(reader.unsplit(writer)).await;
                            return Ok(());
                        }
                        Message::Error(_) => bail!("peer reported an error"),
                        Message::Ping(n) => Some(Message::Pong(n)),
                        Message::Pong(n) => {
                            stats.rtt_ms = (start.elapsed().as_millis() as u64).saturating_sub(n);
                            self.stats.send_replace(stats.clone());
                            None
                        }
                        Message::Frame(h) if !host && allowed => {
                            let mut bytes = vec![0; h.bytes as usize];
                            timeout(Duration::from_secs(8), reader.read_exact(&mut bytes))
                                .await??;
                            let image = decoder.decode(&h, &bytes)?;
                            stats.sequence = h.sequence;
                            stats.bytes += h.bytes as u64;
                            stats.encode_us = h.encode_us;
                            self.stats.send_replace(stats.clone());
                            self.remote.send_replace(Some(Arc::new(image.clone())));
                            None
                        }
                        Message::Tool(ref tool) => {
                            if allowed && granted.is_none() && tool.permitted(!host, sharing) {
                                self.events
                                    .try_send(Event::Control(msg))
                                    .map_err(|_| anyhow::anyhow!("session tools backlog"))?;
                            }
                            None
                        }
                        Message::AskControl if host => {
                            if allowed && !requested && granted.is_none() {
                                requested = true;
                                self.events
                                    .try_send(Event::Control(msg))
                                    .map_err(|_| anyhow::anyhow!("control backlog"))?;
                            }
                            None
                        }
                        Message::Input { epoch, .. } if host => {
                            if allowed && granted == Some(epoch) {
                                self.events
                                    .try_send(Event::Control(msg))
                                    .map_err(|_| anyhow::anyhow!("input backlog"))?;
                            }
                            None
                        }
                        Message::View
                        | Message::Display { .. }
                        | Message::Grant { .. }
                        | Message::Revoke
                        | Message::Pause
                            if !host =>
                        {
                            match msg {
                                Message::View => {
                                    ensure!(!allowed, "duplicate viewing approval");
                                    allowed = true;
                                    approved = true;
                                }
                                Message::Display {
                                    sharing: enabled, ..
                                } => sharing = enabled,
                                Message::Grant { epoch } => {
                                    granted = Some(epoch);
                                    ensure!(
                                        requested && allowed && epoch > 0,
                                        "unsolicited control grant"
                                    );
                                    requested = false;
                                }
                                Message::Revoke => {
                                    requested = false;
                                    granted = None;
                                }
                                Message::Pause => {
                                    requested = false;
                                    allowed = false;
                                    granted = None;
                                    decoder.clear_canvas();
                                    self.remote.send_replace(None);
                                }
                                _ => {}
                            }
                            self.events
                                .try_send(Event::Control(msg))
                                .map_err(|_| anyhow::anyhow!("control backlog"))?;
                            None
                        }
                        _ => bail!("unexpected protocol message"),
                    };
                    reading = Box::pin(timeout(Duration::from_secs(15), read(&mut reader)));
                    let Some(reply) = reply else { continue };
                    reply
                }
                Next::Image => {
                    let latest = self.source.borrow_and_update().clone();
                    let Some((pixels, profile)) = latest else {
                        continue;
                    };
                    let Some((h, bytes)) = encoder.encode(pixels, profile)? else {
                        continue;
                    };
                    timeout(Duration::from_secs(6), async {
                        if last_size != (h.width, h.height) {
                            send(
                                &mut writer,
                                &Message::Display {
                                    width: h.width,
                                    height: h.height,
                                    control,
                                    sharing,
                                },
                            )
                            .await?;
                            last_size = (h.width, h.height);
                        }
                        send(&mut writer, &Message::Frame(h.clone())).await?;
                        writer.write_all(&bytes).await?;
                        writer.flush().await?;
                        Ok::<_, anyhow::Error>(())
                    })
                    .await??;
                    stats.sequence = h.sequence;
                    stats.bytes += bytes.len() as u64;
                    stats.encode_us = h.encode_us;
                    self.stats.send_replace(stats.clone());
                    continue;
                }
            };
            timeout(Duration::from_secs(5), send(&mut writer, &outgoing)).await??;
            if matches!(outgoing, Message::End) {
                drop(reading);
                close(reader.unsplit(writer)).await;
                return Ok(());
            }
        }
    }
}

// Let the peer's TLS close notification reach us before dropping the TCP socket.
// A reset here would also interrupt a relay still draining its last buffers.
async fn close(mut stream: SecureWire) {
    let _ = timeout(Duration::from_secs(1), async {
        stream.shutdown().await?;
        tokio::io::copy(
            &mut (&mut stream).take(7 * 1024 * 1024),
            &mut tokio::io::sink(),
        )
        .await?;
        // Inner close_notify can precede the relay's outer TLS close. Keep
        // the connection alive through both, without accepting more records.
        tokio::io::copy(&mut stream.get_mut().0.take(65536), &mut tokio::io::sink()).await
    })
    .await;
}
