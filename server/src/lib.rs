#[cfg(windows)]
mod dpapi;
pub mod relay;
mod storage;
#[cfg(test)]
mod tests;

use anyhow::{Context, Result};
use axum::{
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Json, Router,
};
use horizon::{
    security::{acceptor, encode, token, Identity},
    transport::HANDSHAKE,
};
use hyper_util::{rt::TokioIo, service::TowerToHyperService};
use relay::Relay;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    env, fs,
    net::IpAddr,
    path::Path,
    sync::{atomic::Ordering::Relaxed, Arc, Mutex},
    time::{Duration, Instant},
};
use storage::Store;
use tokio::{net::TcpListener, sync::Semaphore, task::JoinSet, time::timeout};
use tokio_rustls::TlsAcceptor;

#[derive(Clone)]
pub struct App {
    db: Arc<Mutex<Store>>,
    bootstrap: Arc<String>,
    relay: Arc<Relay>,
}
impl App {
    pub fn lab() -> Result<Self> {
        Ok(Self {
            db: Arc::new(Mutex::new(Store::open(":memory:")?)),
            bootstrap: Arc::new(token()?),
            relay: Arc::default(),
        })
    }
    pub fn metrics(&self) -> Arc<Relay> {
        self.relay.clone()
    }
}
async fn manage(
    State(app): State<App>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
    let key = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .unwrap_or("")
        .to_owned();
    let result = tokio::task::spawn_blocking(move || {
        app.db.lock().unwrap().execute(&key, &app.bootstrap, &body)
    })
    .await;
    match result {
        Ok(Ok(response)) => (StatusCode::OK, Json(response)),
        _ => (
            StatusCode::FORBIDDEN,
            Json(json!({"error":"Request refused. Check your credential, role and record IDs."})),
        ),
    }
}
async fn health(State(app): State<App>) -> Json<Value> {
    let relay = app.relay;
    Json(
        json!({"status":"ok","active":relay.active.load(Relaxed),"waiting":relay.waiting(),
    "completed":relay.completed.load(Relaxed),"errors":relay.errors.load(Relaxed),"completed_bytes":relay.bytes.load(Relaxed)}),
    )
}
pub async fn serve(
    api: TcpListener,
    relay: TcpListener,
    accept: TlsAcceptor,
    app: App,
    shutdown: impl std::future::Future<Output = ()>,
) -> Result<()> {
    let router = Router::new()
        .route("/health", get(health))
        .route("/v1/manage", post(manage))
        .layer(DefaultBodyLimit::max(8192))
        .with_state(app.clone());
    let limits = [Arc::new(Semaphore::new(48)), Arc::new(Semaphore::new(160))];
    let mut callers: HashMap<IpAddr, u32> = HashMap::new();
    let mut reset = Instant::now();
    let mut workers = JoinSet::new();
    tokio::pin!(shutdown);
    loop {
        let ((socket, addr), is_relay) = tokio::select! {
            _=&mut shutdown=>break,
            Some(_)=workers.join_next()=>continue,
            incoming=api.accept()=>(incoming?,false),
            incoming=relay.accept()=>(incoming?,true)
        };
        if reset.elapsed() >= Duration::from_secs(10) {
            callers.clear();
            reset = Instant::now();
        }
        if callers.len() >= 2048 && !callers.contains_key(&addr.ip()) {
            continue;
        }
        let attempts = callers.entry(addr.ip()).or_default();
        if *attempts >= 100 {
            continue;
        }
        *attempts += 1;
        let Ok(permit) = limits[is_relay as usize].clone().try_acquire_owned() else {
            continue;
        };
        let accept = accept.clone();
        let router = router.clone();
        let relay = app.relay.clone();
        workers.spawn(async move {
            let _permit = permit;
            let _ = socket.set_nodelay(true);
            let Ok(Ok(stream)) = timeout(HANDSHAKE, accept.accept(socket)).await else {
                return;
            };
            if is_relay {
                if let Err(_error) = relay.clone().handle(Box::new(stream)).await {
                    #[cfg(test)]
                    eprintln!("test relay closed with {_error:#}");
                    relay.errors.fetch_add(1, Relaxed);
                }
            } else {
                let mut http = hyper::server::conn::http1::Builder::new();
                http.keep_alive(false).max_buf_size(16384);
                let _ = timeout(
                    Duration::from_secs(10),
                    http.serve_connection(TokioIo::new(stream), TowerToHyperService::new(router)),
                )
                .await;
            }
        });
    }
    let _ = timeout(Duration::from_secs(3), async {
        while workers.join_next().await.is_some() {}
    })
    .await;
    workers.shutdown().await;
    Ok(())
}
fn create_secret(path: &Path, contents: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut f = options.open(path)?;
    f.write_all(contents)?;
    f.sync_all()?;
    Ok(())
}
fn identity(dir: &Path) -> Result<Identity> {
    let cert = dir.join("service.der");
    #[cfg(not(windows))]
    let key = dir.join("service.p8");
    #[cfg(windows)]
    let key = dir.join("service.dpapi");
    if cert.exists() || key.exists() {
        let data = fs::read(key).context("missing server private key in HORIZON_DATA")?;
        #[cfg(windows)]
        let data =
            dpapi::protect(&data, false).context("use the original Windows server account")?;
        return Ok(Identity::restore(fs::read(cert)?, data));
    }
    let id = Identity::new()?;
    #[cfg(not(windows))]
    create_secret(&key, id.private_key())?;
    #[cfg(windows)]
    create_secret(&key, &dpapi::protect(id.private_key(), true)?)?;
    fs::write(cert, &id.cert)?;
    Ok(id)
}

pub async fn run() -> Result<()> {
    let dir = env::var_os("HORIZON_DATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("horizon-data"));
    fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        anyhow::ensure!(
            fs::metadata(&dir)?.permissions().mode() & 0o022 == 0,
            "use a server data directory writable only by the service account"
        );
    }
    let id = identity(&dir)?;
    fs::write(dir.join("certificate.txt"), encode(&id.cert))?;
    let bootstrap = dir.join("registration.key");
    if !bootstrap.exists() {
        create_secret(&bootstrap, token()?.as_bytes())?;
    }
    let app = App {
        db: Arc::new(Mutex::new(Store::open(dir.join("horizon.db"))?)),
        bootstrap: Arc::new(fs::read_to_string(bootstrap)?.trim().to_string()),
        relay: Arc::default(),
    };
    let api =
        TcpListener::bind(env::var("HORIZON_API").unwrap_or_else(|_| "127.0.0.1:7443".into()))
            .await
            .context("HTTPS bind")?;
    let relay =
        TcpListener::bind(env::var("HORIZON_RELAY").unwrap_or_else(|_| "127.0.0.1:7444".into()))
            .await
            .context("relay bind")?;
    println!(
        "Horizon  |  HTTPS {}  |  Relay {}  |  Public certificate in {}/certificate.txt",
        api.local_addr()?,
        relay.local_addr()?,
        dir.display()
    );
    serve(
        api,
        relay,
        acceptor(&id, None, false)?,
        app,
        shutdown_signal(),
    )
    .await
}

async fn shutdown_signal() {
    if !env::args().any(|arg| arg == "--console") {
        let _ = tokio::signal::ctrl_c().await;
        return;
    }
    println!("Type stop and press Enter to shut down.");
    let (tx, rx) = tokio::sync::oneshot::channel();
    // A blocked console read must never prevent the Tokio runtime exiting
    // after Ctrl+C. This dedicated reader lives only for this process.
    std::thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            if line.trim() == "stop" {
                let _ = tx.send(());
                break;
            }
        }
    });
    tokio::select! {
        _=tokio::signal::ctrl_c()=>{},
        _=rx=>{},
    }
}
