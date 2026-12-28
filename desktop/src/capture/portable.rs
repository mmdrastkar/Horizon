//! Native screen capture on macOS and Linux. The OS library owns the platform
//! stream. We own selection, scheduling, conversion and the latest-frame slot.
use super::{Mailbox, ResultSlot};
use eframe::egui::{self, Color32, ColorImage};
use pinray::{
    CaptureEvent, CaptureSession, CaptureSource, FrameData, PinrayError, PixelFormat, SourceId,
    VideoCaptureTarget, VideoFrame,
};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
        Arc,
    },
    time::{Duration, Instant},
};
use tokio::sync::oneshot;

type Displays = Result<Vec<(String, SourceId)>, String>;
#[derive(Default)]
pub struct Sources {
    pending: Option<oneshot::Receiver<Displays>>,
    displays: Vec<(String, SourceId)>,
}

fn displays() -> Displays {
    if cfg!(target_os = "linux")
        && (std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland"))
    {
        // A portal chooses the actual source interactively. Never reuse its token.
        return Ok(vec![(
            "Choose a screen in the desktop portal".into(),
            SourceId::new("auto"),
        )]);
    }
    let sources = pinray::enumerate_sources().map_err(|e| e.to_string())?;
    let list: Vec<_> = sources
        .into_iter()
        .filter_map(|s| match s {
            CaptureSource::Display(d) => {
                Some((format!("{}  ·  {} × {}", d.name, d.width, d.height), d.id))
            }
            _ => None,
        })
        .collect();
    if list.is_empty() {
        return Err("No displays available. Check screen recording permission.".into());
    }
    Ok(list)
}
impl Sources {
    pub fn select(&mut self, ui: &mut egui::Ui, fps: u32) -> Result<Option<Session>, String> {
        ui.label("View only. Select a display and approve the system prompt if requested.");
        if let Some(rx) = &mut self.pending {
            match rx.try_recv() {
                Ok(list) => {
                    self.pending = None;
                    self.displays = list?;
                }
                Err(oneshot::error::TryRecvError::Closed) => {
                    self.pending = None;
                    return Err("Display discovery failed.".into());
                }
                Err(_) => {
                    ui.spinner();
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                    return Ok(None);
                }
            }
        }
        if ui.button("Find displays").clicked() {
            let (tx, rx) = oneshot::channel();
            self.displays.clear();
            self.pending = Some(rx);
            tokio::task::spawn_blocking(move || {
                let _ = tx.send(displays());
            });
            ui.ctx().request_repaint();
        }
        for (label, id) in &self.displays {
            if ui.button(label).clicked() {
                return Session::start(label.clone(), id.clone(), fps).map(Some);
            }
        }
        Ok(None)
    }
}
#[derive(Default)]
struct State {
    mailbox: Mailbox,
    stopped: AtomicBool,
    micros: AtomicU32,
}

pub struct Session {
    name: String,
    state: Arc<State>,
}
impl Session {
    fn start(name: String, id: SourceId, fps: u32) -> Result<Self, String> {
        let state = Arc::<State>::default();
        let worker = state.clone();
        std::thread::Builder::new()
            .name("screen capture".into())
            .spawn(move || {
                if let Err(error) = capture(&worker, id, fps) {
                    worker.mailbox.publish(ResultSlot::Failed(error));
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { name, state })
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn take_latest(&self) -> Result<Option<ColorImage>, String> {
        self.state.mailbox.take()
    }
    pub fn processing_ms(&self) -> f32 {
        self.state.micros.load(Relaxed) as f32 / 1000.
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.state.stopped.store(true, Relaxed);
    }
}

fn capture(state: &State, id: SourceId, fps: u32) -> Result<(), String> {
    let mut session = CaptureSession::builder()
        .video_target(VideoCaptureTarget::Display(id))
        .pixel_format(PixelFormat::Bgra8888)
        .frame_rate(Some(fps.clamp(1, 30)))
        .queue_depth(2)
        .build()
        .map_err(|e| e.to_string())?;
    // The user may have stopped while the OS permission sheet was open.
    if state.stopped.load(Relaxed) {
        return Ok(());
    }
    session.start().map_err(|e| e.to_string())?;
    while !state.stopped.load(Relaxed) {
        match session.next_event(Some(Duration::from_millis(100))) {
            Ok(CaptureEvent::Video(frame)) => {
                let start = Instant::now();
                let image = convert(frame)?;
                state
                    .micros
                    .store(start.elapsed().as_micros() as u32, Relaxed);
                state.mailbox.publish(ResultSlot::Frame(image));
            }
            Ok(CaptureEvent::End) => {
                return Err("The display stream ended. Choose a display again.".into())
            }
            Ok(_) | Err(PinrayError::Timeout(_)) => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    session.stop().map_err(|e| e.to_string())
}
fn convert(frame: VideoFrame) -> Result<ColorImage, String> {
    let (w, h, stride) = (
        frame.width as usize,
        frame.height as usize,
        frame.stride as usize,
    );
    let FrameData::Host(bytes) = frame.data else {
        return Err("The display returned an unsupported surface.".into());
    };
    if frame.pixel_format != PixelFormat::Bgra8888
        || w == 0
        || h == 0
        || w > 16384
        || h > 16384
        || w * h > 33_554_432
        || stride < w * 4
        || bytes.len() / stride < h
    {
        return Err("Invalid display size or pixel format.".into());
    }
    let mut image = ColorImage::new([w, h], Color32::BLACK);
    for (row, dst) in bytes
        .chunks_exact(stride)
        .zip(image.pixels.chunks_exact_mut(w))
    {
        for (pixel, color) in row.chunks_exact(4).zip(dst) {
            *color = Color32::from_rgb(pixel[2], pixel[1], pixel[0]);
        }
    }
    Ok(image)
}
