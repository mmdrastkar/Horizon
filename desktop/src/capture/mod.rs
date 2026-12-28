#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{Pick, Picker, Session, UiApartment};
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod portable;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub use portable::{Session, Sources};

use eframe::egui::ColorImage;
use std::sync::Mutex;

// A slow UI can leave at most one image waiting. A terminal error takes priority
// over both a waiting image and any late callback for this session.
#[derive(Default)]
struct Mailbox(Mutex<ResultSlot>);

#[derive(Default)]
enum ResultSlot {
    #[default]
    Empty,
    Frame(ColorImage),
    Failed(String),
}

impl Mailbox {
    fn publish(&self, next: ResultSlot) {
        let mut slot = self.0.lock().unwrap();
        if !matches!(*slot, ResultSlot::Failed(_)) {
            *slot = next;
        }
    }

    fn take(&self) -> Result<Option<ColorImage>, String> {
        let mut slot = self.0.lock().unwrap();
        if let ResultSlot::Failed(message) = &*slot {
            return Err(message.clone());
        }
        match std::mem::take(&mut *slot) {
            ResultSlot::Frame(frame) => Ok(Some(frame)),
            _ => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Color32;

    fn frame(color: Color32) -> ResultSlot {
        ResultSlot::Frame(ColorImage::new([1, 1], color))
    }

    #[test]
    fn slow_consumer_sees_only_the_latest_frame() {
        let mailbox = Mailbox::default();
        mailbox.publish(frame(Color32::RED));
        mailbox.publish(frame(Color32::BLUE));
        assert_eq!(mailbox.take().unwrap().unwrap().pixels, [Color32::BLUE]);
        assert!(mailbox.take().unwrap().is_none());
    }

    #[test]
    fn disconnect_survives_an_in_flight_frame() {
        let mailbox = Mailbox::default();
        mailbox.publish(frame(Color32::RED));
        mailbox.publish(ResultSlot::Failed("disconnected".into()));
        mailbox.publish(frame(Color32::BLUE));
        assert_eq!(mailbox.take().unwrap_err(), "disconnected");
    }
}
