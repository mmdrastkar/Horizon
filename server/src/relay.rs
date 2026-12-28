use anyhow::{bail, ensure, Result};
use horizon::transport::{Wire, HANDSHAKE, PAIR_TIME, SESSION_TIME};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed},
        Arc, Mutex,
    },
};
use tokio::{
    io::{copy_bidirectional, AsyncReadExt, AsyncWriteExt},
    sync::oneshot,
    time::timeout,
};

#[derive(Default)]
pub struct Relay {
    slots: Mutex<HashMap<[u8; 43], Option<oneshot::Sender<Wire>>>>,
    pub active: AtomicUsize,
    pub completed: AtomicUsize,
    pub bytes: AtomicU64,
    pub errors: AtomicUsize,
}
struct Active<'a>(&'a AtomicUsize);
impl Drop for Active<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Relaxed);
    }
}
struct Waiting<'a>(&'a Relay, [u8; 43]);
impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.slots.lock().unwrap().remove(&self.1);
    }
}
impl Relay {
    pub fn waiting(&self) -> usize {
        self.slots.lock().unwrap().len()
    }
    pub async fn handle(self: Arc<Self>, mut socket: Wire) -> Result<()> {
        let mut hello = [0; 44];
        timeout(HANDSHAKE, socket.read_exact(&mut hello)).await??;
        let slot: [u8; 43] = hello[1..].try_into()?;
        ensure!(
            slot.iter()
                .all(|b| b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_'),
            "invalid slot"
        );
        match hello[0] {
            b'V' => {
                let mut slots = self.slots.lock().unwrap();
                let Some(waiting) = slots.get_mut(&slot).and_then(Option::take) else {
                    bail!("invitation unavailable")
                };
                waiting
                    .send(socket)
                    .map_err(|_| anyhow::anyhow!("host gone"))?;
                return Ok(());
            }
            b'H' => {}
            _ => bail!("unknown endpoint"),
        }
        let (sender, receiver) = oneshot::channel();
        {
            let mut slots = self.slots.lock().unwrap();
            ensure!(
                slots.len() < 64 && !slots.contains_key(&slot),
                "slot unavailable"
            );
            slots.insert(slot, Some(sender));
        }
        let waiting = Waiting(&self, slot);
        let mut guest = tokio::select! {
            result=timeout(PAIR_TIME,receiver)=>result??,
            _=socket.read_u8()=>bail!("host disconnected"),
        };
        drop(waiting);
        self.active.fetch_add(1, Relaxed);
        let _active = Active(&self.active);
        timeout(HANDSHAKE, async {
            socket.write_u8(1).await?;
            socket.flush().await?;
            guest.write_u8(1).await?;
            guest.flush().await
        })
        .await??;
        let (up, down) =
            timeout(SESSION_TIME, copy_bidirectional(&mut socket, &mut guest)).await??;
        self.completed.fetch_add(1, Relaxed);
        self.bytes.fetch_add(up + down, Relaxed);
        Ok(())
    }
}
