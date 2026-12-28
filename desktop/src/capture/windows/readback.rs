use super::{BUFFER_COUNT, FORMAT};
use eframe::egui::{Color32, ColorImage};
use windows::{
    core::{Error, Interface, Result},
    Graphics::{
        Capture::Direct3D11CaptureFramePool, DirectX::Direct3D11::IDirect3DDevice, SizeInt32,
    },
    Win32::{
        Foundation::{E_FAIL, HMODULE},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            Dxgi::{
                Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
                IDXGIDevice,
            },
        },
        System::WinRT::Direct3D11::{
            CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
        },
    },
};

// Owned by the frame handler. Its mutex serializes access to the immediate context.
pub(super) struct Readback {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    staging: ID3D11Texture2D,
    size: SizeInt32,
    due: std::time::Instant,
}

impl Readback {
    pub(super) fn new(size: SizeInt32) -> Result<Self> {
        let mut device = None;
        let mut context = None;
        // SAFETY: D3D chooses the default adapter and feature level. Output slots
        // are initialized Options and no single-threaded device flag is supplied.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        let device = device.ok_or_else(Error::empty)?;
        let context = context.ok_or_else(Error::empty)?;
        let multithread: ID3D11Multithread = context.cast()?;
        // SAFETY: Windows capture shares this live D3D device. Enable driver
        // synchronization before passing the device to the free-threaded pool.
        let _previous_setting = unsafe { multithread.SetMultithreadProtected(true) };
        let staging = Self::make_staging(&device, size)?;
        Ok(Self {
            device,
            context,
            staging,
            size,
            due: std::time::Instant::now(),
        })
    }

    pub(super) fn capture_device(&self) -> Result<IDirect3DDevice> {
        let dxgi: IDXGIDevice = self.device.cast()?;
        // SAFETY: dxgi is a live D3D11 device. Construct its WinRT wrapper in
        // the apartment that needs it, including when the callback resizes the pool.
        unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast()
    }

    fn make_staging(device: &ID3D11Device, size: SizeInt32) -> Result<ID3D11Texture2D> {
        if size.Width <= 0 || size.Height <= 0 {
            return Err(Error::new(
                E_FAIL,
                "The selected display has no drawable area.",
            ));
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size.Width as u32,
            Height: size.Height as u32,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..Default::default()
        };
        let mut staging = None;
        // SAFETY: a staging texture needs no initial data and the output lives through the call.
        unsafe { device.CreateTexture2D(&desc, None, Some(&mut staging))? };
        staging.ok_or_else(Error::empty)
    }

    pub(super) fn next(
        &mut self,
        pool: &Direct3D11CaptureFramePool,
        fps: u32,
    ) -> Result<Option<ColorImage>> {
        let frame = match pool.TryGetNextFrame() {
            Ok(frame) => frame,
            // No frame is available for this notification.
            Err(e) if e.code() == Error::empty().code() => return Ok(None),
            Err(e) => return Err(e),
        };
        let size = frame.ContentSize()?;
        if size != self.size {
            // A transition frame can be clipped or padded. Release it and all
            // surface references before recreating the pool at the new size.
            frame.Close()?;
            drop(frame);
            self.staging = Self::make_staging(&self.device, size)?;
            pool.Recreate(&self.capture_device()?, FORMAT, BUFFER_COUNT, size)?;
            self.size = size;
            self.due = std::time::Instant::now();
            return Ok(None);
        }
        let now = std::time::Instant::now();
        if now < self.due {
            frame.Close()?;
            return Ok(None);
        }
        let interval = std::time::Duration::from_secs_f64(1.0 / fps as f64);
        self.due = if now.duration_since(self.due) > interval {
            now + interval
        } else {
            self.due + interval
        };
        {
            let surface: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
            // SAFETY: this pool was created on our D3D device with BGRA8 and
            // self.size. The staging texture matches its size, format and samples.
            unsafe {
                let texture: ID3D11Texture2D = surface.GetInterface()?;
                self.context.CopyResource(&self.staging, &texture);
            }
        }
        frame.Close()?;
        self.read_pixels().map(Some)
    }

    fn read_pixels(&self) -> Result<ColorImage> {
        let width = self.size.Width as usize;
        let height = self.size.Height as usize;
        let mut pixels = Vec::with_capacity(width * height);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: subresource 0 is a CPU-readable staging texture. Successful Map
        // waits for CopyResource. Each row contains width BGRA pixels and may
        // have trailing padding. The slices do not outlive Unmap.
        unsafe {
            self.context
                .Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            for y in 0..height {
                let start = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
                let row = std::slice::from_raw_parts(start, width * 4);
                pixels.extend(
                    row.as_chunks::<4>()
                        .0
                        .iter()
                        .map(|p| Color32::from_rgb(p[2], p[1], p[0])),
                );
            }
            self.context.Unmap(&self.staging, 0);
        }
        Ok(ColorImage {
            size: [width, height],
            pixels,
        })
    }
}
