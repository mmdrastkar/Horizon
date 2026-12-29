//! CPU baseline. Deltas always reference the last frame written to this stream.
use anyhow::{ensure, Context, Result};
use image::{
    codecs::jpeg::{JpegDecoder, JpegEncoder},
    ExtendedColorType, ImageDecoder,
};
use serde::{Deserialize, Serialize};
use std::{
    io::Cursor,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const MAX_JPEG: usize = 6 * 1024 * 1024;
pub const MAX_SIDE: u32 = 1920;
pub const MAX_PIXELS: u32 = 1920 * 1080;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profile {
    pub height: u32,
    pub fps: u32,
    pub quality: u8,
    pub regions: bool,
}
impl Profile {
    pub const LOW: Self = Self {
        height: 480,
        fps: 6,
        quality: 45,
        regions: false,
    };
    pub const BALANCED: Self = Self {
        height: 720,
        fps: 10,
        quality: 72,
        regions: false,
    };
    pub const HIGH: Self = Self {
        height: 1080,
        fps: 15,
        quality: 88,
        regions: false,
    };
    pub fn interval(self) -> Duration {
        Duration::from_secs_f64(1.0 / self.fps.clamp(1, 30) as f64)
    }
}

#[derive(Clone)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
    pub timestamp: u64,
}
pub fn milliseconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
impl Pixels {
    pub fn snapshot(&self) -> Result<Vec<u8>> {
        ensure!(
            self.width > 0
                && self.height > 0
                && self.width <= MAX_SIDE
                && self.height <= MAX_SIDE
                && self.width * self.height <= MAX_PIXELS
                && self.rgb.len() == (self.width * self.height * 3) as usize,
            "invalid snapshot"
        );
        let mut bytes = Vec::new();
        JpegEncoder::new_with_quality(&mut bytes, 95).encode(
            &self.rgb,
            self.width,
            self.height,
            ExtendedColorType::Rgb8,
        )?;
        Ok(bytes)
    }
    pub fn scale(
        width: usize,
        height: usize,
        profile: Profile,
        mut pixel: impl FnMut(usize) -> [u8; 3],
    ) -> Self {
        let target = profile.height.clamp(180, 1080) as f64;
        let factor = (target / height as f64)
            .min((target * 16.0 / 9.0) / width as f64)
            .min(1.0);
        let w = ((width as f64 * factor).round() as usize).max(1);
        let h = ((height as f64 * factor).round() as usize).max(1);
        let mut rgb = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            let row = y * height / h * width;
            for x in 0..w {
                rgb.extend_from_slice(&pixel(row + x * width / w));
            }
        }
        Self {
            width: w as u32,
            height: h as u32,
            rgb,
            timestamp: milliseconds(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Header {
    pub sequence: u64,
    pub timestamp: u64,
    pub width: u32,
    pub height: u32,
    pub region: Region,
    pub bytes: u32,
    pub encode_us: u64,
}
impl Header {
    pub fn validate(&self) -> Result<()> {
        let r = self.region;
        ensure!(
            self.width > 0
                && self.height > 0
                && self.width <= MAX_SIDE
                && self.height <= MAX_SIDE
                && self.width * self.height <= MAX_PIXELS,
            "invalid canvas"
        );
        ensure!(
            r.w > 0
                && r.h > 0
                && r.w <= self.width
                && r.h <= self.height
                && r.x <= self.width - r.w
                && r.y <= self.height - r.h,
            "invalid region"
        );
        ensure!(
            self.sequence > 0 && (1..=MAX_JPEG).contains(&(self.bytes as usize)),
            "invalid frame length or sequence"
        );
        Ok(())
    }
}

fn changed(current: &Pixels, previous: &Pixels) -> Option<Region> {
    let (mut left, mut top, mut right, mut bottom) = (current.width, current.height, 0, 0);
    let stride = current.width as usize * 3;
    for (y, (a, b)) in current
        .rgb
        .chunks_exact(stride)
        .zip(previous.rgb.chunks_exact(stride))
        .enumerate()
    {
        if a == b {
            continue;
        }
        let start = a.iter().zip(b).position(|(a, b)| a != b)? as u32 / 3;
        let end = a.iter().zip(b).rposition(|(a, b)| a != b)? as u32 / 3 + 1;
        left = left.min(start);
        right = right.max(end);
        top = top.min(y as u32);
        bottom = y as u32 + 1;
    }
    if right == 0 {
        return None;
    }
    Some(Region {
        x: left,
        y: top,
        w: right - left,
        h: bottom - top,
    })
}

#[derive(Default)]
pub struct Encoder {
    sequence: u64,
    previous: Option<Pixels>,
    last_quality: u8,
}
impl Encoder {
    pub fn force_keyframe(&mut self) {
        self.previous = None;
    }
    pub fn encode(
        &mut self,
        pixels: Pixels,
        profile: Profile,
    ) -> Result<Option<(Header, Vec<u8>)>> {
        let started = Instant::now();
        let (width, height) = (pixels.width, pixels.height);
        ensure!(
            width > 0
                && height > 0
                && width <= MAX_SIDE
                && height <= MAX_SIDE
                && width * height <= MAX_PIXELS
                && pixels.rgb.len() == (width * height * 3) as usize,
            "invalid source size"
        );
        let full = Region {
            x: 0,
            y: 0,
            w: width,
            h: height,
        };
        let region = match &self.previous {
            Some(old)
                if profile.regions
                    && old.width == width
                    && old.height == height
                    && self.last_quality == profile.quality
                    && !self.sequence.is_multiple_of(100) =>
            {
                let Some(rect) = changed(&pixels, old) else {
                    return Ok(None);
                };
                rect
            }
            _ => full,
        };
        let mut patch = Vec::new();
        let data = if region == full {
            &pixels.rgb
        } else {
            patch.reserve((region.w * region.h * 3) as usize);
            for y in region.y..region.y + region.h {
                let start = ((y * width + region.x) * 3) as usize;
                patch.extend_from_slice(&pixels.rgb[start..start + region.w as usize * 3]);
            }
            &patch
        };
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, profile.quality.clamp(10, 95)).encode(
            data,
            region.w,
            region.h,
            ExtendedColorType::Rgb8,
        )?;
        self.sequence += 1;
        let header = Header {
            sequence: self.sequence,
            timestamp: pixels.timestamp,
            width,
            height,
            region,
            bytes: jpeg.len() as u32,
            encode_us: started.elapsed().as_micros() as u64,
        };
        header.validate()?;
        self.last_quality = profile.quality;
        self.previous = profile.regions.then_some(pixels);
        Ok(Some((header, jpeg)))
    }
}

#[derive(Default)]
pub struct Decoder {
    canvas: Option<Pixels>,
    sequence: u64,
}
impl Decoder {
    pub fn clear_canvas(&mut self) {
        self.canvas = None;
    }
    pub fn decode(&mut self, h: &Header, bytes: &[u8]) -> Result<&Pixels> {
        h.validate()?;
        ensure!(
            h.sequence == self.sequence + 1 && bytes.len() == h.bytes as usize,
            "frame out of order or truncated"
        );
        let r = h.region;
        let decoder = JpegDecoder::new(Cursor::new(bytes))?;
        ensure!(
            decoder.dimensions() == (r.w, r.h) && decoder.color_type() == image::ColorType::Rgb8,
            "unexpected JPEG format"
        );
        let mut rgb = vec![0; (r.w * r.h * 3) as usize];
        decoder.read_image(&mut rgb)?;
        if r.w == h.width && r.h == h.height {
            self.canvas = Some(Pixels {
                width: h.width,
                height: h.height,
                rgb,
                timestamp: h.timestamp,
            });
        } else {
            let dst = self.canvas.as_mut().context("missing keyframe")?;
            ensure!(
                (dst.width, dst.height) == (h.width, h.height),
                "canvas mismatch"
            );
            for (i, row) in rgb.chunks_exact(r.w as usize * 3).enumerate() {
                let offset = (((r.y + i as u32) * h.width + r.x) * 3) as usize;
                dst.rgb[offset..offset + row.len()].copy_from_slice(row);
            }
            dst.timestamp = h.timestamp;
        }
        self.sequence = h.sequence;
        self.canvas.as_ref().context("missing frame")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_overflowing_regions_and_oversized_frames() {
        let mut h = Header {
            sequence: 1,
            timestamp: 0,
            width: 1920,
            height: 1080,
            region: Region {
                x: 0,
                y: 0,
                w: 1920,
                h: 1080,
            },
            bytes: MAX_JPEG as u32,
            encode_us: 0,
        };
        assert!(h.validate().is_ok());
        h.region.x = u32::MAX;
        assert!(h.validate().is_err());
        h.region.x = 0;
        h.bytes += 1;
        assert!(h.validate().is_err());
        h.bytes = 42;
        h.height = 1920;
        assert!(h.validate().is_err());
        h.width = u32::MAX;
        assert!(h.validate().is_err());
    }
    #[test]
    fn snapshot_can_be_decoded() {
        let pixels = Pixels::scale(48, 24, Profile::BALANCED, |_| [40, 60, 80]);
        let image = image::load_from_memory(&pixels.snapshot().unwrap()).unwrap();
        assert_eq!((image.width(), image.height()), (48, 24));
    }
    #[test]
    fn scale_and_patch_roundtrip() -> Result<()> {
        let p = Profile {
            regions: true,
            ..Profile::BALANCED
        };
        let mut e = Encoder::default();
        let mut d = Decoder::default();
        let mut frame = Pixels::scale(2560, 1600, p, |_| [40, 40, 40]);
        assert_eq!((frame.width, frame.height), (1152, 720));
        let (h, b) = e.encode(frame.clone(), p)?.unwrap();
        assert!(d.decode(&h, &b[..7]).is_err());
        d.decode(&h, &b)?;
        assert!(e.encode(frame.clone(), p)?.is_none());
        frame.rgb[3] = 220;
        let (h, b) = e.encode(frame, p)?.unwrap();
        assert_eq!(
            h.region,
            Region {
                x: 1,
                y: 0,
                w: 1,
                h: 1
            }
        );
        assert!(Decoder::default().decode(&h, &b).is_err());
        assert!(d.decode(&h, &b)?.rgb[3] > 170);
        assert!(d.decode(&h, &b).is_err());
        Ok(())
    }
}
