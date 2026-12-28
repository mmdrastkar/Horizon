//! The native picker doesn't expose the chosen monitor's desktop coordinates.
//! Only an explicitly selected physical monitor can be used for control.
use horizon::protocol::Input;
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;

#[cfg(not(windows))]
#[derive(Default)]
pub struct Controller;
#[cfg(not(windows))]
impl Controller {
    pub fn clear(&mut self) {}
    pub fn apply(&mut self, _input: Input) -> Result<(), String> {
        Err("Host control requires Windows".into())
    }
    pub fn available(&self) -> bool {
        false
    }
    pub fn emergency(&self) -> bool {
        false
    }
}

#[cfg(any(windows, test))]
fn coordinate(value: u16, origin: i32, size: i32, desktop_origin: i32, desktop_size: i32) -> i32 {
    let pixel = i64::from(origin - desktop_origin)
        + (i64::from(value) * i64::from(size - 1) + 32767) / 65535;
    ((pixel * 65535) / (desktop_size - 1).max(1) as i64).clamp(0, 65535) as i32
}
#[test]
fn left_monitor_mapping() {
    assert_eq!(coordinate(0, -1920, 1920, -1920, 3840), 0);
    assert_eq!(coordinate(u16::MAX, 0, 1920, -1920, 3840), 65535);
    assert!(coordinate(u16::MAX, -1920, 1920, -1920, 3840) < 32768);
}
