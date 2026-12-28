//! Loopback load experiment with real TLS, JPEG, relay, and synthetic pixels.
use anyhow::{ensure, Context, Result};
use horizon::{
    protocol::Message,
    security::{acceptor, encode, Identity},
    session::{Config, Event, Link},
    transport::{Route, HANDSHAKE},
    video::{Pixels, Profile},
};
use server::{serve, App};
use std::{
    sync::atomic::Ordering::Relaxed,
    time::{Duration, Instant},
};
use tokio::{
    net::TcpListener,
    sync::oneshot,
    task::JoinSet,
    time::{sleep, timeout},
};
const SECONDS: u32 = 6;

fn desktop(n: usize, p: Profile) -> Pixels {
    Pixels::scale(1920, 1080, p, |i| {
        let (x, y) = (i % 1920, i / 1920);
        let cursor = 310 + n * 9;
        if (cursor..cursor + 42).contains(&x) && (410..452).contains(&y) {
            [15, 151, 180]
        } else if x < 238 || y < 70 {
            [22, 44, 66]
        } else if y % 32 < 12 && x % 104 < 83 && x < 1630 {
            [76, 85, 107]
        } else {
            [245, 248, 250]
        }
    })
}

async fn run_pair(host: Link, mut viewer: Link, p: Profile) -> Result<(u64, u64, u64)> {
    host.commands.send(Message::View).await?;
    let mut encode = 0;
    let mut latency = 0;
    let start = Instant::now();
    for n in 0..p.fps * SECONDS {
        let sent = Instant::now();
        host.source.send_replace(Some((desktop(n as usize, p), p)));
        timeout(HANDSHAKE, viewer.remote.changed()).await??;
        ensure!(viewer.remote.borrow_and_update().is_some(), "image missing");
        latency += sent.elapsed().as_micros() as u64;
        let stats = viewer.stats.borrow().clone();
        ensure!(stats.sequence == u64::from(n) + 1, "sequence mismatch");
        encode += stats.encode_us;
        tokio::time::sleep_until((start + p.interval() * (n + 1)).into()).await;
    }
    let bytes = viewer.stats.borrow().bytes;
    host.commands.send(Message::End).await?;
    timeout(HANDSHAKE, async {
        while let Some(event) = viewer.events.recv().await {
            if let Event::Closed(reason) = event {
                ensure!(reason == "Disconnected", "{reason}");
                return Ok::<_, anyhow::Error>(());
            }
        }
        anyhow::bail!("missing close")
    })
    .await??;
    Ok((bytes, encode, latency))
}

#[tokio::main(worker_threads = 8)]
async fn main() -> Result<()> {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "balanced".into());
    let p = match mode.as_str() {
        "low" => Profile::LOW,
        "balanced" | "four" => Profile::BALANCED,
        "high" => Profile::HIGH,
        "regions" => Profile {
            regions: true,
            ..Profile::BALANCED
        },
        "q45" => Profile {
            quality: 45,
            ..Profile::BALANCED
        },
        _ => anyhow::bail!("choose low, balanced, regions, q45, high or four"),
    };
    let count = if mode == "four" { 4 } else { 1 };
    let api = TcpListener::bind("127.0.0.1:0").await?;
    let relay = TcpListener::bind("127.0.0.1:0").await?;
    let id = Identity::new()?;
    let route = Route {
        address: relay.local_addr()?.to_string(),
        relay_cert: encode(&id.cert),
    };
    let config = || Config {
        input_available: false,
        route: route.clone(),
        strict: true,
        company: None,
        device: 0,
    };
    let app = App::lab()?;
    let metrics = app.metrics();
    let (tx, rx) = oneshot::channel();
    let server = tokio::spawn(serve(api, relay, acceptor(&id, None, false)?, app, async {
        let _ = rx.await;
    }));
    let mut pairs = Vec::new();
    let setup = Instant::now();
    for _ in 0..count {
        let mut host = Link::start(config(), None);
        let Some(Event::Invitation(invite)) = timeout(HANDSHAKE, host.events.recv()).await? else {
            anyhow::bail!("offer failed")
        };
        timeout(HANDSHAKE, async {
            while metrics.waiting() == 0 {
                sleep(Duration::from_millis(1)).await;
            }
        })
        .await?;
        let mut viewer = Link::start(config(), Some(invite));
        for link in [&mut host, &mut viewer] {
            ensure!(
                matches!(
                    timeout(HANDSHAKE, link.events.recv()).await?,
                    Some(Event::Peer { .. })
                ),
                "pairing failed"
            );
        }
        pairs.push((host, viewer));
    }
    let setup_ms = setup.elapsed().as_secs_f64() * 1000. / count as f64;
    ensure!(metrics.active.load(Relaxed) == count, "sessions not active");
    let start = Instant::now();
    let mut tasks = JoinSet::new();
    for (h, v) in pairs {
        tasks.spawn(run_pair(h, v, p));
    }
    let (mut bytes, mut encode, mut latency) = (0, 0, 0);
    while let Some(result) = tasks.join_next().await {
        let (b, e, l) = result??;
        bytes += b;
        encode += e;
        latency += l;
    }
    let seconds = start.elapsed().as_secs_f64();
    timeout(HANDSHAKE, async {
        while metrics.active.load(Relaxed) != 0 || metrics.waiting() != 0 {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .context("relay cleanup")?;
    let frames = f64::from(p.fps * SECONDS) * count as f64;
    let _ = tx.send(());
    server.await??;
    println!("{mode} sessions={count} setup_ms={setup_ms:.2} fps_each={:.2} frames={frames} avg_bytes={:.0} jpeg_Mbps={:.3} encode_ms={:.2} latency_ms={:.2} forwarded={} completed={} errors={} active={} waiting={}",
        frames/seconds/count as f64,bytes as f64/frames,bytes as f64*8e-6/seconds,encode as f64/frames/1000.,latency as f64/frames/1000.,
        metrics.bytes.load(Relaxed),metrics.completed.load(Relaxed),metrics.errors.load(Relaxed),metrics.active.load(Relaxed),metrics.waiting());
    ensure!(
        metrics.completed.load(Relaxed) == count,
        "incomplete relay shutdown"
    );
    Ok(())
}
