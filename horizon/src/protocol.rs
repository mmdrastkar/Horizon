use crate::video::Header;
use anyhow::{bail, ensure, Result};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const VERSION: u8 = 2;
pub const MAX_CONTROL: usize = 4096;
const MAX_RECORD: usize = 34 * 1024;
pub const MAGIC: [u8; 3] = *b"HZN";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum Input {
    Move { x: u16, y: u16 },
    Button { button: u8, down: bool },
    Scroll(i16),
    Text(String),
    Key { key: u8, down: bool },
}
impl Input {
    pub fn valid(&self) -> bool {
        match self {
            Self::Move { .. } => true,
            Self::Button { button, .. } => *button < 3,
            Self::Scroll(delta) => (-1200..=1200).contains(delta),
            Self::Text(s) => !s.is_empty() && s.len() <= 128 && !s.chars().any(char::is_control),
            Self::Key { key, .. } => matches!(key, 8 | 9 | 13 | 27 | 33..=40 | 46),
        }
    }
}
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub enum Message {
    Hello {
        jpeg: bool,
        regions: bool,
    },
    Request {
        secret: String,
        ticket: String,
    },
    Display {
        width: u32,
        height: u32,
        control: bool,
        sharing: bool,
    },
    View,
    AskControl,
    Grant {
        epoch: u64,
    },
    Revoke,
    Pause,
    Input {
        epoch: u64,
        event: Input,
    },
    Tool(crate::tools::Tool),
    Frame(Header),
    Ping(u64),
    Pong(u64),
    End,
    Error(String),
}
impl Message {
    fn validate(&self) -> Result<()> {
        match self {
            Self::Hello { jpeg: false, .. } => bail!("JPEG required"),
            Self::Request { secret, ticket } => ensure!(
                secret.len() == 43 && ticket.len() <= 64,
                "bad pairing format"
            ),
            Self::Tool(tool) => tool.validate()?,
            Self::Frame(h) => h.validate()?,
            Self::Input { event, .. } => ensure!(event.valid(), "invalid input"),
            Self::Display { width, height, .. } => ensure!(
                (1..=32768).contains(width) && (1..=32768).contains(height),
                "invalid display"
            ),
            Self::Error(text) => ensure!(text.len() <= 256, "error too long"),
            _ => {}
        }
        Ok(())
    }
}
fn limit(msg: &Message) -> usize {
    if matches!(msg, Message::Tool(crate::tools::Tool::Data { .. })) {
        MAX_RECORD
    } else {
        MAX_CONTROL
    }
}
pub async fn send(w: &mut (impl AsyncWrite + Unpin), msg: &Message) -> Result<()> {
    msg.validate()?;
    let data = serde_json::to_vec(msg)?;
    ensure!(data.len() <= limit(msg), "message too large");
    w.write_all(&MAGIC).await?;
    w.write_u8(VERSION).await?;
    w.write_u32(data.len() as u32).await?;
    w.write_all(&data).await?;
    w.flush().await?;
    Ok(())
}
pub async fn read(r: &mut (impl AsyncRead + Unpin)) -> Result<Message> {
    let mut prefix = [0; 4];
    r.read_exact(&mut prefix).await?;
    ensure!(
        prefix[..3] == MAGIC && prefix[3] == VERSION,
        "incompatible Horizon protocol"
    );
    let len = r.read_u32().await? as usize;
    ensure!((1..=MAX_RECORD).contains(&len), "invalid message length");
    let mut data = vec![0; len];
    r.read_exact(&mut data).await?;
    let msg: Message = serde_json::from_slice(&data)?;
    ensure!(len <= limit(&msg), "oversized control message");
    msg.validate()?;
    Ok(msg)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn tiny_partial_reads_and_boundaries() {
        let (mut w, mut r) = tokio::io::duplex(1);
        let writer = tokio::spawn(async move {
            send(&mut w, &Message::Ping(9)).await.unwrap();
            send(&mut w, &Message::End).await.unwrap();
        });
        assert!(matches!(read(&mut r).await.unwrap(), Message::Ping(9)));
        assert!(matches!(read(&mut r).await.unwrap(), Message::End));
        writer.await.unwrap();
    }
    #[tokio::test]
    async fn rejects_bad_data() {
        for raw in [
            b"HZN\x01\0\0\0\x05\"End\"".as_slice(),
            b"HZN\x02\xff\xff\xff\xff",
            b"HZN\x02\0\0\0\x02[]",
            b"HZN\x02\0\0\0\x04a",
        ] {
            assert!(read(&mut &raw[..]).await.is_err());
        }
        assert!(!Input::Text("\n".into()).valid());
        assert!(!Input::Key {
            key: 91,
            down: true
        }
        .valid());
    }
}
