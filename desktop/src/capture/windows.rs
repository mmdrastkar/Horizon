mod readback;

use self::readback::Readback;
use super::{Mailbox, ResultSlot};
use ::windows::{
    core::{Error, Interface, Result},
    Foundation::{AsyncStatus, EventRegistrationToken, IAsyncOperation, TypedEventHandler},
    Graphics::{
        Capture::{
            Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCapturePicker,
            GraphicsCaptureSession,
        },
        DirectX::DirectXPixelFormat,
    },
    Win32::{
        Foundation::{E_FAIL, HWND},
        System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_SINGLETHREADED},
        UI::Shell::IInitializeWithWindow,
    },
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    marker::PhantomData,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc, Mutex,
    },
};

pub(super) const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;
pub(super) const BUFFER_COUNT: i32 = 2;

// Rc makes the guard thread-affine. WinRT and the picker run on eframe's UI thread.
pub struct UiApartment(PhantomData<Rc<()>>);

impl UiApartment {
    pub fn enter() -> Result<Self> {
        // SAFETY: main calls this before eframe starts, and Drop balances success on this thread.
        unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
        Ok(Self(PhantomData))
    }
}

impl Drop for UiApartment {
    fn drop(&mut self) {
        // SAFETY: the guard exists only after successful initialization.
        unsafe { RoUninitialize() };
    }
}

pub struct Picker {
    operation: IAsyncOperation<GraphicsCaptureItem>,
    _picker: GraphicsCapturePicker,
}

pub enum Pick {
    Pending,
    Cancelled,
    Selected(Session),
}

impl Picker {
    pub fn open(owner: &impl HasWindowHandle) -> std::result::Result<Self, String> {
        let handle = owner
            .window_handle()
            .map_err(|e| format!("Could not get the app window ({e})."))?;
        let RawWindowHandle::Win32(handle) = handle.as_raw() else {
            return Err("The picker needs a Windows desktop window.".into());
        };
        (|| -> Result<Self> {
            if !GraphicsCaptureSession::IsSupported()? {
                return Err(Error::new(
                    E_FAIL,
                    "Windows reports that screen capture is unavailable on this device.",
                ));
            }
            let picker = GraphicsCapturePicker::new()?;
            let interop: IInitializeWithWindow = picker.cast()?;
            // SAFETY: this HWND belongs to the live eframe window that called us on its UI thread.
            unsafe { interop.Initialize(HWND(handle.hwnd.get() as *mut _))? };
            Ok(Self {
                operation: picker.PickSingleItemAsync()?,
                _picker: picker,
            })
        })()
        .map_err(|e| format!("Could not open the Windows picker. {e}"))
    }

    pub fn poll(&self) -> std::result::Result<Pick, String> {
        let status = self
            .operation
            .Status()
            .map_err(|e| format!("Could not read the picker status. {e}"))?;
        if status == AsyncStatus::Started {
            return Ok(Pick::Pending);
        }
        if status == AsyncStatus::Canceled {
            return Ok(Pick::Cancelled);
        }
        match self.operation.GetResults() {
            Ok(item) => Session::start(item).map(Pick::Selected).map_err(|e| {
                format!("Could not start the preview. Try choosing the display again. {e}")
            }),
            // The native picker completes successfully with a null item when dismissed.
            // windows 0.58 projects a null COM interface as Error::empty().
            Err(e) if status == AsyncStatus::Completed && e.code() == Error::empty().code() => {
                Ok(Pick::Cancelled)
            }
            Err(e) => Err(format!("Windows could not finish the selection. {e}")),
        }
    }
}

impl Drop for Picker {
    fn drop(&mut self) {
        if self.operation.Status() == Ok(AsyncStatus::Started) {
            let _ = self.operation.Cancel();
        }
    }
}

pub struct Session {
    name: String,
    item: GraphicsCaptureItem,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    arrived: Option<EventRegistrationToken>,
    closed: Option<EventRegistrationToken>,
    running: Arc<AtomicBool>,
    fps: Arc<AtomicU32>,
    processing_us: Arc<AtomicU32>,
    mailbox: Arc<Mailbox>,
}

impl Session {
    pub fn start(item: GraphicsCaptureItem) -> Result<Self> {
        let name = item.DisplayName()?.to_string();
        let size = item.Size()?;
        let reader = Readback::new(size)?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &reader.capture_device()?,
            FORMAT,
            BUFFER_COUNT,
            size,
        )?;
        let session = pool.CreateCaptureSession(&item)?;
        let mut active = Self {
            name,
            item,
            pool,
            session,
            arrived: None,
            closed: None,
            running: Arc::new(AtomicBool::new(true)),
            fps: Arc::new(AtomicU32::new(10)),
            processing_us: Arc::default(),
            mailbox: Arc::default(),
        };

        let output = active.mailbox.clone();
        active.closed = Some(active.item.Closed(&TypedEventHandler::new(move |_, _| {
            output.publish(ResultSlot::Failed("The selected display disconnected or its capture target closed. Choose a display again.".into()));
            Ok(())
        }))?);
        let output = active.mailbox.clone();
        let running = active.running.clone();
        let fps = active.fps.clone();
        let processing_us = active.processing_us.clone();
        let reader = Mutex::new(reader);
        active.arrived = Some(active.pool.FrameArrived(&TypedEventHandler::new(
            move |pool: &Option<Direct3D11CaptureFramePool>, _| {
                if let Some(pool) = pool {
                    let mut reader = reader.lock().unwrap();
                    if running.load(Ordering::Acquire) {
                        let start=std::time::Instant::now();
                        match reader.next(pool,fps.load(Ordering::Relaxed)) {
                            Ok(Some(image)) => {
                                processing_us.store(start.elapsed().as_micros() as u32,Ordering::Relaxed);
                                output.publish(ResultSlot::Frame(image))
                            },
                            Ok(None) => {}
                            Err(e) => {
                                running.store(false, Ordering::Release);
                                output.publish(ResultSlot::Failed(format!("Windows stopped delivering preview frames. Choose the display again. {e}")));
                            }
                        }
                    }
                }
                Ok(())
            },
        ))?);
        active.session.StartCapture()?;
        Ok(active)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn set_fps(&self, fps: u32) {
        self.fps.store(fps.clamp(1, 30), Ordering::Relaxed)
    }
    pub fn processing_ms(&self) -> f32 {
        self.processing_us.load(Ordering::Relaxed) as f32 / 1000.0
    }

    pub fn take_latest(&self) -> std::result::Result<Option<eframe::egui::ColorImage>, String> {
        self.mailbox.take()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Release);
        if let Some(token) = self.arrived.take() {
            let _ = self.pool.RemoveFrameArrived(token);
        }
        if let Some(token) = self.closed.take() {
            let _ = self.item.RemoveClosed(token);
        }
        // No callback captures Session or the UI. An already-running callback owns
        // its COM references and can publish only to this retired session's mailbox.
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
