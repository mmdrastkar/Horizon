use crate::security::{check_pin, connector, decode, name};
use anyhow::{ensure, Result};
use http_body_util::{BodyExt, Full, Limited};
use hyper::{body::Bytes, client::conn::http1, Request};
use hyper_util::rt::TokioIo;
use serde_json::Value;
use std::time::Duration;
use tokio::{net::TcpStream, time::timeout};

#[derive(Default, Clone)]
pub struct Service {
    pub address: String,
    pub certificate: String,
    pub credential: String,
}
impl Service {
    pub async fn call(&self, body: Value) -> Result<Value> {
        self.request(Some(body)).await
    }
    pub async fn health(&self) -> Result<Value> {
        self.request(None).await
    }
    async fn request(&self, body: Option<Value>) -> Result<Value> {
        timeout(Duration::from_secs(7), async {
            let socket = TcpStream::connect(&self.address).await?;
            let pin = decode(&self.certificate)?;
            let tls = connector(&pin, None, false)?
                .connect(name(), socket)
                .await?;
            check_pin(tls.get_ref().1, &pin)?;
            let (mut client, connection) = http1::handshake(TokioIo::new(tls)).await?;
            tokio::spawn(async move {
                let _ = timeout(Duration::from_secs(8), connection).await;
            });
            let req = if let Some(body) = body {
                Request::post("/v1/manage")
                    .header("host", "horizon.invalid")
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {}", self.credential))
                    .body(Full::new(Bytes::from(serde_json::to_vec(&body)?)))?
            } else {
                Request::get("/health")
                    .header("host", "horizon.invalid")
                    .body(Full::new(Bytes::new()))?
            };
            let response = client.send_request(req).await?;
            let status = response.status();
            let data = Limited::new(response.into_body(), 256 * 1024)
                .collect()
                .await
                .map_err(|_| anyhow::anyhow!("invalid management response"))?
                .to_bytes();
            let value: Value = serde_json::from_slice(&data)?;
            ensure!(
                status.is_success(),
                "{}",
                value["error"].as_str().unwrap_or("request refused")
            );
            Ok(value)
        })
        .await?
    }
}
