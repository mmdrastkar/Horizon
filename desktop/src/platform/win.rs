use super::{coordinate, Input};
use crate::capture::Session;
use windows::{
    core::factory,
    Graphics::Capture::GraphicsCaptureItem,
    Win32::{
        Foundation::{BOOL, HWND, LPARAM, POINT, RECT},
        Graphics::Gdi::{
            EnumDisplayMonitors, MonitorFromWindow, HDC, HMONITOR, MONITOR_DEFAULTTONULL,
        },
        System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

#[derive(Clone, Copy)]
pub struct Monitor {
    handle: HMONITOR,
    pub rect: RECT,
}
pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn collect(
        handle: HMONITOR,
        _: HDC,
        rect: *mut RECT,
        param: LPARAM,
    ) -> BOOL {
        // SAFETY: EnumDisplayMonitors calls this synchronously with our unique
        // vector pointer and a monitor rectangle valid for this invocation.
        unsafe {
            (*(param.0 as *mut Vec<Monitor>)).push(Monitor {
                handle,
                rect: *rect,
            });
        }
        BOOL(1)
    }
    let mut displays = Vec::<Monitor>::new();
    // SAFETY: the callback and borrowed vector live for this synchronous call.
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM(&mut displays as *mut _ as isize),
        );
    }
    displays
}
impl Monitor {
    pub fn start(self) -> Result<Session, String> {
        let interop: IGraphicsCaptureItemInterop =
            factory::<GraphicsCaptureItem, _>().map_err(|e| e.to_string())?;
        // SAFETY: the HMONITOR is from the local selection. Windows validates
        // it and reports a failure if the display disappeared.
        let item: GraphicsCaptureItem =
            unsafe { interop.CreateForMonitor(self.handle) }.map_err(|e| e.to_string())?;
        Session::start(item).map_err(|e| e.to_string())
    }
}
fn mouse(flags: MOUSE_EVENT_FLAGS, x: i32, y: i32, data: u32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: x,
                dy: y,
                mouseData: data,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}
fn key(code: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(code),
                wScan: scan,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}
fn send(inputs: &[INPUT]) -> Result<(), String> {
    // SAFETY: the slice contains initialized INPUT unions with matching tags.
    let count = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    if count as usize == inputs.len() {
        Ok(())
    } else {
        Err("Windows blocked input. Control was revoked.".into())
    }
}
const BUTTONS: [(MOUSE_EVENT_FLAGS, MOUSE_EVENT_FLAGS); 3] = [
    (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
    (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
    (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
];
#[derive(Default)]
pub struct Controller {
    pub monitor: Option<Monitor>,
    buttons: [bool; 3],
    keys: Vec<u8>,
}
impl Controller {
    pub fn emergency(&self) -> bool {
        // SAFETY: querying only the current state of the local emergency key.
        unsafe { GetAsyncKeyState(VK_F12.0 as i32) < 0 }
    }
    pub fn available(&self) -> bool {
        self.monitor.is_some()
    }
    pub fn clear(&mut self) {
        for (i, held) in self.buttons.iter_mut().enumerate() {
            if std::mem::take(held) {
                let _ = send(&[mouse(BUTTONS[i].1, 0, 0, 0)]);
            }
        }
        for code in self.keys.drain(..) {
            let _ = send(&[key(code.into(), 0, KEYEVENTF_KEYUP)]);
        }
    }
    pub fn apply(&mut self, input: Input) -> Result<(), String> {
        let display = self.monitor.ok_or("Select an entire monitor first")?;
        let r = display.rect;
        if !input.valid()
            || !monitors()
                .iter()
                .any(|m| m.handle == display.handle && m.rect == r)
        {
            return Err("Display layout changed. Select the monitor again.".into());
        }
        match input {
            Input::Move { x, y } => {
                // SAFETY: virtual desktop metrics are read-only Win32 values.
                let (dx, dy) = unsafe {
                    (
                        coordinate(
                            x,
                            r.left,
                            r.right - r.left,
                            GetSystemMetrics(SM_XVIRTUALSCREEN),
                            GetSystemMetrics(SM_CXVIRTUALSCREEN),
                        ),
                        coordinate(
                            y,
                            r.top,
                            r.bottom - r.top,
                            GetSystemMetrics(SM_YVIRTUALSCREEN),
                            GetSystemMetrics(SM_CYVIRTUALSCREEN),
                        ),
                    )
                };
                send(&[mouse(
                    MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                    dx,
                    dy,
                    0,
                )])
            }
            Input::Button { button, down } => {
                let i = button as usize;
                if down == self.buttons[i] {
                    return Ok(());
                }
                if down && !inside(r) {
                    return Ok(());
                }
                send(&[mouse(
                    if down { BUTTONS[i].0 } else { BUTTONS[i].1 },
                    0,
                    0,
                    0,
                )])?;
                self.buttons[i] = down;
                Ok(())
            }
            Input::Scroll(delta) => {
                if inside(r) {
                    send(&[mouse(MOUSEEVENTF_WHEEL, 0, 0, delta as u32)])?
                }
                Ok(())
            }
            Input::Text(text) => {
                if !keyboard_target(display) {
                    return Ok(());
                }
                let mut inputs = Vec::new();
                for unit in text.encode_utf16() {
                    inputs.push(key(0, unit, KEYEVENTF_UNICODE));
                    inputs.push(key(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
                }
                send(&inputs)
            }
            Input::Key { key: code, down } => {
                if down && !keyboard_target(display) {
                    return Ok(());
                }
                if self.keys.contains(&code) == down {
                    return Ok(());
                }
                send(&[key(
                    code.into(),
                    0,
                    if down {
                        KEYBD_EVENT_FLAGS(0)
                    } else {
                        KEYEVENTF_KEYUP
                    },
                )])?;
                if down {
                    self.keys.push(code)
                } else {
                    self.keys.retain(|k| *k != code)
                }
                Ok(())
            }
        }
    }
}
fn other_process(window: HWND) -> bool {
    let mut pid = 0;
    // SAFETY: Win32 validates the transient HWND and writes a single process ID.
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) != 0 && pid != std::process::id() }
}
fn keyboard_target(display: Monitor) -> bool {
    // SAFETY: Both handles are used only for immediate Win32 identity queries.
    unsafe {
        let foreground = GetForegroundWindow();
        other_process(foreground)
            && MonitorFromWindow(foreground, MONITOR_DEFAULTTONULL) == display.handle
    }
}
fn inside(r: RECT) -> bool {
    let mut p = POINT::default();
    // SAFETY: p is a valid writable POINT for the call.
    unsafe {
        GetCursorPos(&mut p).is_ok()
            && p.x >= r.left
            && p.x < r.right
            && p.y >= r.top
            && p.y < r.bottom
            && other_process(WindowFromPoint(p))
    }
}
impl Drop for Controller {
    fn drop(&mut self) {
        self.clear()
    }
}
