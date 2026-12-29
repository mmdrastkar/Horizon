//! Session tools never name a local path on the wire. A receiver must opt in
//! before accepting data and request each successive offset explicitly.
use anyhow::{ensure, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};

pub const MAX_FILE: usize = 4 * 1024 * 1024;
const CHUNK: usize = 24 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum Tool {
    Chat(String),
    Clipboard(String),
    SnapshotRequest,
    SnapshotDecision(bool),
    Offer {
        id: u64,
        name: String,
        size: usize,
    },
    Pull {
        id: u64,
        offset: usize,
    },
    Data {
        id: u64,
        offset: usize,
        content: String,
    },
    Decline(u64),
    Cancel(u64),
}

impl Tool {
    pub fn permitted(&self, sender_is_host: bool, sharing: bool) -> bool {
        match self {
            Self::Chat(_) => true,
            Self::SnapshotRequest => sharing && !sender_is_host,
            Self::SnapshotDecision(_) => sharing && sender_is_host,
            _ => sharing,
        }
    }
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Chat(s) | Self::Clipboard(s) => ensure!(
                !s.trim().is_empty()
                    && s.len() <= 1800
                    && s.chars()
                        .all(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r')),
                "Use 1–1800 bytes of plain text"
            ),
            Self::Offer { name, size, .. } => {
                ensure!(
                    (1..=MAX_FILE).contains(size),
                    "Select a nonempty file up to 4 MiB"
                );
                ensure!(!name.trim().is_empty() && name.len() <= 180 && name != "." && name != ".."
                    && !name.chars().any(|c| c.is_control() || matches!(c, '/'|'\\'|':'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')), "Invalid display name");
            }
            Self::Pull { offset, .. } => ensure!(*offset <= MAX_FILE, "invalid pull"),
            Self::Data {
                offset, content, ..
            } => ensure!(
                *offset < MAX_FILE && !content.is_empty() && content.len() <= CHUNK * 4 / 3,
                "invalid chunk"
            ),
            _ => {}
        }
        Ok(())
    }
}

pub struct Outgoing {
    pub id: u64,
    pub sent: usize,
    bytes: Vec<u8>,
}
impl Outgoing {
    pub fn offer(id: u64, name: String, bytes: Vec<u8>) -> Result<(Self, Tool)> {
        let offer = Tool::Offer {
            id,
            name,
            size: bytes.len(),
        };
        offer.validate()?;
        Ok((Self { id, sent: 0, bytes }, offer))
    }
    pub fn pull(&mut self, id: u64, offset: usize) -> Result<Option<Tool>> {
        ensure!(
            self.id == id && self.sent == offset,
            "unexpected file offset"
        );
        if offset == self.bytes.len() {
            return Ok(None);
        }
        self.sent = (offset + CHUNK).min(self.bytes.len());
        Ok(Some(Tool::Data {
            id,
            offset,
            content: STANDARD.encode(&self.bytes[offset..self.sent]),
        }))
    }
}

pub struct Incoming {
    pub id: u64,
    pub name: String,
    pub size: usize,
    received: Option<Vec<u8>>,
}
impl Incoming {
    pub fn new(id: u64, name: String, size: usize) -> Result<Self> {
        Tool::Offer {
            id,
            name: name.clone(),
            size,
        }
        .validate()?;
        Ok(Self {
            id,
            name,
            size,
            received: None,
        })
    }
    pub fn accept(&mut self) -> Result<Tool> {
        ensure!(self.received.is_none(), "already accepted");
        self.received = Some(Vec::new());
        Ok(Tool::Pull {
            id: self.id,
            offset: 0,
        })
    }
    pub fn progress(&self) -> Option<usize> {
        self.received.as_ref().map(Vec::len)
    }
    pub fn data(&mut self, id: u64, offset: usize, content: &str) -> Result<Tool> {
        let bytes = self
            .received
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("not accepted"))?;
        ensure!(
            self.id == id
                && offset == bytes.len()
                && offset < self.size
                && content.len() <= CHUNK * 4 / 3,
            "unexpected chunk"
        );
        let chunk = STANDARD.decode(content)?;
        ensure!(
            chunk.len() == (self.size - offset).min(CHUNK),
            "wrong chunk length"
        );
        bytes.extend(chunk);
        Ok(Tool::Pull {
            id,
            offset: bytes.len(),
        })
    }
    pub fn complete(&self) -> Option<&[u8]> {
        self.received.as_deref().filter(|b| b.len() == self.size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{read, send, Message};
    #[tokio::test]
    async fn approval_and_chunk_boundary_round_trip() -> Result<()> {
        let payload = (0..CHUNK * 2 + 1).map(|i| i as u8).collect::<Vec<_>>();
        let (mut sender, _) = Outgoing::offer(42, "report.pdf".into(), payload.clone())?;
        let mut receiver = Incoming::new(42, "report.pdf".into(), payload.len())?;
        assert!(receiver.data(42, 0, "QQ==").is_err());
        assert!(sender.pull(42, 1).is_err());
        let mut next = receiver.accept()?;
        assert!(receiver.accept().is_err());
        assert!(receiver.data(42, 0, "QQ==").is_err());
        assert!(receiver.data(43, 0, "QQ==").is_err());
        while let Tool::Pull { id, offset } = next {
            let Some(chunk) = sender.pull(id, offset)? else {
                break;
            };
            let mut buf = vec![];
            send(&mut buf, &Message::Tool(chunk)).await?;
            let Message::Tool(Tool::Data {
                id,
                offset,
                content,
            }) = read(&mut buf.as_slice()).await?
            else {
                panic!()
            };
            next = receiver.data(id, offset, &content)?;
            assert!(receiver.data(id, offset, &content).is_err());
        }
        assert_eq!(receiver.complete(), Some(payload.as_slice()));
        Ok(())
    }
    #[test]
    fn validate_limits_and_roles() {
        for name in ["..", "../test", "C:\\test", "a:b", "x\u{202e}txt"] {
            assert!(Incoming::new(0, name.into(), 1).is_err());
        }
        assert!(Incoming::new(0, "x".into(), MAX_FILE + 1).is_err());
        assert!(Tool::Chat("a".repeat(1801)).validate().is_err());
        assert!(!Tool::Clipboard("paste".into()).permitted(true, false));
        assert!(!Tool::SnapshotDecision(true).permitted(false, true));
        assert!(Tool::Chat("hi".into()).permitted(false, false));
    }
}
