//! Pinned HTTPS health probe. No account or registration secret required.
use anyhow::{ensure, Context, Result};
use horizon::{security, transport::HANDSHAKE};
use std::{env, fs, path::PathBuf};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let path = env::var_os("HORIZON_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| "horizon-data".into());
    let pin = security::decode(&fs::read_to_string(path.join("certificate.txt"))?)?;
    let address = env::var("HORIZON_API").unwrap_or_else(|_| "127.0.0.1:7443".into());
    timeout(HANDSHAKE, async {
        let tcp = TcpStream::connect(address).await?;
        let mut tls = security::connector(&pin, None, false)?
            .connect(security::name(), tcp)
            .await?;
        security::check_pin(tls.get_ref().1, &pin)?;
        tls.write_all(
            b"GET /health HTTP/1.1\r\nHost: horizon.invalid\r\nConnection: close\r\n\r\n",
        )
        .await?;
        tls.flush().await?;
        let mut data = String::new();
        tls.take(8192).read_to_string(&mut data).await?;
        let (header, body) = data.split_once("\r\n\r\n").context("missing HTTP header")?;
        ensure!(header.starts_with("HTTP/1.1 200 "), "health request failed");
        let metrics: serde_json::Value = serde_json::from_str(body)?;
        ensure!(metrics["status"] == "ok", "unexpected status");
        println!("{metrics}");
        Ok(())
    })
    .await?
}
