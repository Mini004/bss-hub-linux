//! Frames and cheap pixel checks. No Wayland here, so everything can be tested on saved PNGs.

pub mod hud;
pub mod natro;
pub mod search;

use anyhow::{bail, Context, Result};
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

/// Byte order of one 4-byte pixel in `Frame::data`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// wl_shm XRGB8888 / ARGB8888 on little-endian: bytes B, G, R, X
    Bgrx,
    /// wl_shm XBGR8888 / ABGR8888 on little-endian: bytes R, G, B, X
    Rgbx,
}

/// A captured region of the screen. `x0, y0` is where its top-left pixel sits on screen,
/// so lookups use absolute screen coordinates.
#[derive(Clone, Debug)]
pub struct Frame {
    pub x0: i32,
    pub y0: i32,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub order: Order,
    pub y_invert: bool,
    pub data: Vec<u8>,
}

pub type Rgb = [u8; 3];

impl Frame {
    /// Colour at absolute screen position (x, y), or None if outside this frame.
    pub fn rgb(&self, x: i32, y: i32) -> Option<Rgb> {
        let (lx, ly) = (x - self.x0, y - self.y0);
        if lx < 0 || ly < 0 || lx >= self.width as i32 || ly >= self.height as i32 {
            return None;
        }
        let row = if self.y_invert { self.height as i32 - 1 - ly } else { ly };
        let o = row as usize * self.stride as usize + lx as usize * 4;
        let d = &self.data[o..o + 3];
        Some(match self.order {
            Order::Bgrx => [d[2], d[1], d[0]],
            Order::Rgbx => [d[0], d[1], d[2]],
        })
    }

    pub fn contains(&self, x: i32, y: i32, w: i32, h: i32) -> bool {
        x >= self.x0 && y >= self.y0 && x + w <= self.x0 + self.width as i32 && y + h <= self.y0 + self.height as i32
    }

    pub fn save_png(&self, path: impl AsRef<Path>) -> Result<()> {
        let f = File::create(path.as_ref()).with_context(|| format!("create {}", path.as_ref().display()))?;
        let mut enc = png::Encoder::new(BufWriter::new(f), self.width, self.height);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header()?;
        let mut rgb = Vec::with_capacity((self.width * self.height * 3) as usize);
        for y in 0..self.height as i32 {
            for x in 0..self.width as i32 {
                rgb.extend_from_slice(&self.rgb(self.x0 + x, self.y0 + y).unwrap());
            }
        }
        w.write_image_data(&rgb)?;
        Ok(())
    }

    /// Load a PNG screenshot (RGB or RGBA, 8-bit) as a full-screen frame at (0, 0).
    pub fn load_png(path: impl AsRef<Path>) -> Result<Frame> {
        let dec = png::Decoder::new(File::open(path.as_ref())?);
        let mut reader = dec.read_info()?;
        let mut buf = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf)?;
        if info.bit_depth != png::BitDepth::Eight {
            bail!("only 8-bit PNGs are supported");
        }
        let ch = match info.color_type {
            png::ColorType::Rgb => 3,
            png::ColorType::Rgba => 4,
            other => bail!("unsupported PNG colour type {other:?}"),
        };
        let mut data = Vec::with_capacity((info.width * info.height * 4) as usize);
        for px in buf[..(info.width * info.height) as usize * ch].chunks(ch) {
            data.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
        Ok(Frame { x0: 0, y0: 0, width: info.width, height: info.height, stride: info.width * 4, order: Order::Rgbx, y_invert: false, data })
    }
}

/// Every channel within `tol` of the reference.
pub fn near(c: Rgb, r: Rgb, tol: u8) -> bool {
    c.iter().zip(r.iter()).all(|(a, b)| a.abs_diff(*b) <= tol)
}

pub fn hex(c: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// A 1-bit mask over a rectangle, sampled every `step` pixels: is the pixel "ink" (bright text)?
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mask {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub step: i32,
    pub bits: Vec<bool>,
}

impl Mask {
    /// White-text mask: a sample is ink when its darkest channel is above `min_level`.
    pub fn white_text(f: &Frame, x: i32, y: i32, w: i32, h: i32, step: i32, min_level: u8) -> Option<Mask> {
        if !f.contains(x, y, w, h) {
            return None;
        }
        let mut bits = Vec::with_capacity(((w / step + 1) * (h / step + 1)) as usize);
        let mut yy = y;
        while yy < y + h {
            let mut xx = x;
            while xx < x + w {
                let c = f.rgb(xx, yy)?;
                bits.push(*c.iter().min().unwrap() > min_level);
                xx += step;
            }
            yy += step;
        }
        Some(Mask { x, y, w, h, step, bits })
    }

    /// Fraction of samples that agree (1.0 = identical).
    pub fn agreement(&self, other: &Mask) -> f32 {
        if self.bits.len() != other.bits.len() || self.bits.is_empty() {
            return 0.0;
        }
        let same = self.bits.iter().zip(&other.bits).filter(|(a, b)| a == b).count();
        same as f32 / self.bits.len() as f32
    }

    pub fn to_string_bits(&self) -> String {
        self.bits.iter().map(|b| if *b { '1' } else { '0' }).collect()
    }

    pub fn from_string_bits(x: i32, y: i32, w: i32, h: i32, step: i32, s: &str) -> Mask {
        Mask { x, y, w, h, step, bits: s.trim().chars().map(|c| c == '1').collect() }
    }
}
