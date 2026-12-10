//! Image search with the semantics Natro Macro relies on (Gdip_ImageSearch): every
//! non-transparent needle pixel must be within `var` of the screen pixel, per channel.
//! Plus the fast special case Natro uses for orientation checks: counting where a solid
//! WxH block of one colour fits.

use crate::{Frame, Rgb};
use anyhow::{bail, Result};
use std::collections::HashMap;
use std::fs::File;
use std::path::Path;

pub type Region = (i32, i32, i32, i32);

/// Captured UI masks: retain flat interiors, ignoring anti-aliased boundary pixels.
/// The predicate defines foreground/background; template matching remains exact.
pub fn binary_core(t:&Template,on:fn(Rgb)->bool)->Template {
    let bit=|x:i32,y:i32|{let p=t.rgba[(y*t.w+x) as usize];on([p[0],p[1],p[2]])};
    let mut out=Template::solid(t.w,t.h,[0,0,0]);
    for y in 0..t.h {for x in 0..t.w {
        let b=bit(x,y);
        let flat=x>0 && y>0 && x<t.w-1 && y<t.h-1 && (-1..=1).all(|dy|(-1..=1).all(|dx|bit(x+dx,y+dy)==b && t.rgba[((y+dy)*t.w+x+dx) as usize][3]!=0));
        let v=if b {255}else{0};out.rgba[(y*t.w+x) as usize]=[v,v,v,if flat {255}else{0}];
    }}
    out
}

pub fn binary_region(f:&Frame,r:Region,on:fn(Rgb)->bool)->Option<Frame> {
    let (x0,y0,w,h)=clamp_region(f,Some(r));
    if w<=0 || h<=0 {return None;}
    let mut out=Frame{x0,y0,width:w as u32,height:h as u32,stride:w as u32*4,order:crate::Order::Rgbx,y_invert:false,data:Vec::with_capacity((w*h*4) as usize)};
    for y in y0..y0+h {for x in x0..x0+w {
        let v=if on(f.rgb(x,y)?) {255}else{0};out.data.extend_from_slice(&[v,v,v,255]);
    }}
    Some(out)
}

/// A needle image. Pixels with alpha 0 are "don't care".
#[derive(Clone, Debug)]
pub struct Template {
    pub w: i32,
    pub h: i32,
    pub rgba: Vec<[u8; 4]>,
}

impl Template {
    pub fn solid(w: i32, h: i32, c: Rgb) -> Template {
        Template { w, h, rgba: vec![[c[0], c[1], c[2], 255]; (w * h) as usize] }
    }

    /// Any PNG (palette, grey, 1-16 bit, tRNS) as RGBA8.
    pub fn load_png(path: impl AsRef<Path>) -> Result<Template> {
        Self::from_png_bytes(&std::fs::read(path.as_ref())?)
    }

    pub fn from_png_bytes(bytes: &[u8]) -> Result<Template> {
        let mut dec = png::Decoder::new(bytes);
        dec.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = dec.read_info()?;
        let mut buf = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf)?;
        let n = (info.width * info.height) as usize;
        let rgba: Vec<[u8; 4]> = match info.color_type {
            png::ColorType::Rgba => buf[..n * 4].chunks(4).map(|p| [p[0], p[1], p[2], p[3]]).collect(),
            png::ColorType::Rgb => buf[..n * 3].chunks(3).map(|p| [p[0], p[1], p[2], 255]).collect(),
            png::ColorType::GrayscaleAlpha => buf[..n * 2].chunks(2).map(|p| [p[0], p[0], p[0], p[1]]).collect(),
            png::ColorType::Grayscale => buf[..n].iter().map(|&g| [g, g, g, 255]).collect(),
            other => bail!("unsupported PNG colour type {other:?}"),
        };
        Ok(Template { w: info.width as i32, h: info.height as i32, rgba })
    }

    pub fn opaque_pixels(&self) -> usize {
        self.rgba.iter().filter(|p| p[3] != 0).count()
    }

    /// Keep only dark pixels (every channel <= `max`), the rest transparent: a text reference
    /// that does not depend on what shows through a see-through panel (Natro's own pictures are
    /// made like this).
    pub fn text_only(&self, max: u8) -> Template {
        let rgba = self.rgba.iter().map(|p| if p[0] <= max && p[1] <= max && p[2] <= max { [p[0], p[1], p[2], 255] } else { [0, 0, 0, 0] }).collect();
        Template { w: self.w, h: self.h, rgba }
    }

    pub fn save_png(&self, path: impl AsRef<Path>) -> Result<()> {
        let f = std::fs::File::create(path.as_ref())?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), self.w as u32, self.h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header()?;
        w.write_image_data(&self.rgba.iter().flatten().copied().collect::<Vec<u8>>())?;
        Ok(())
    }
}

fn clamp_region(f: &Frame, region: Option<Region>) -> Region {
    let (fx, fy, fw, fh) = (f.x0, f.y0, f.width as i32, f.height as i32);
    match region {
        None => (fx, fy, fw, fh),
        Some((x, y, w, h)) => {
            let x1 = x.max(fx);
            let y1 = y.max(fy);
            let x2 = (x + w).min(fx + fw);
            let y2 = (y + h).min(fy + fh);
            (x1, y1, (x2 - x1).max(0), (y2 - y1).max(0))
        }
    }
}

#[inline]
fn close(a: Rgb, b: &[u8; 4], var: u8) -> bool {
    a[0].abs_diff(b[0]) <= var && a[1].abs_diff(b[1]) <= var && a[2].abs_diff(b[2]) <= var
}

/// Top-left corners (absolute screen coordinates) where the template matches, scanning
/// top-to-bottom, left-to-right, up to `limit` results (0 = no limit).
pub fn find_all(f: &Frame, t: &Template, region: Option<Region>, var: u8, limit: usize) -> Vec<(i32, i32)> {
    let (rx, ry, rw, rh) = clamp_region(f, region);
    let mut out = vec![];
    if t.w > rw || t.h > rh {
        return out;
    }
    // Check the first opaque pixel first: it rejects almost every position.
    let Some(first) = t.rgba.iter().position(|p| p[3] != 0) else { return out };
    let (fx, fy) = ((first as i32) % t.w, (first as i32) / t.w);
    for y in ry..=(ry + rh - t.h) {
        for x in rx..=(rx + rw - t.w) {
            let Some(c) = f.rgb(x + fx, y + fy) else { continue };
            if !close(c, &t.rgba[first], var) {
                continue;
            }
            let mut ok = true;
            'px: for ty in 0..t.h {
                for tx in 0..t.w {
                    let p = &t.rgba[(ty * t.w + tx) as usize];
                    if p[3] == 0 {
                        continue;
                    }
                    match f.rgb(x + tx, y + ty) {
                        Some(c) if close(c, p, var) => {}
                        _ => {
                            ok = false;
                            break 'px;
                        }
                    }
                }
            }
            if ok {
                out.push((x, y));
                if limit != 0 && out.len() >= limit {
                    return out;
                }
            }
        }
    }
    out
}

pub fn find(f: &Frame, t: &Template, region: Option<Region>, var: u8) -> Option<(i32, i32)> {
    find_all(f, t, region, var, 1).into_iter().next()
}

/// How many pixels in the region are within `var` of `c`.
pub fn count_color(f: &Frame, region: Option<Region>, c: Rgb, var: u8) -> usize {
    let (rx, ry, rw, rh) = clamp_region(f, region);
    let needle = [c[0], c[1], c[2], 255];
    let mut n = 0;
    for y in ry..ry + rh {
        for x in rx..rx + rw {
            if f.rgb(x, y).is_some_and(|p| close(p, &needle, var)) {
                n += 1;
            }
        }
    }
    n
}

/// How many positions a solid `bw` x `bh` block of colour `c` (within `var`) fits at.
/// This is what Natro's `Gdip_ImageSearch(..., sconf)` counts with its 22x4 one-colour bitmaps.
pub fn count_blocks(f: &Frame, region: Option<Region>, c: Rgb, var: u8, bw: i32, bh: i32) -> usize {
    let (rx, ry, rw, rh) = clamp_region(f, region);
    if bw > rw || bh > rh {
        return 0;
    }
    let needle = [c[0], c[1], c[2], 255];
    // run[x] = how many consecutive matching rows end at the current row, per column
    let mut col_run = vec![0i32; rw as usize];
    let mut total = 0;
    for y in 0..rh {
        let mut streak = 0; // consecutive columns whose run >= bh
        for x in 0..rw {
            let m = f.rgb(rx + x, ry + y).is_some_and(|p| close(p, &needle, var));
            let r = &mut col_run[x as usize];
            *r = if m { *r + 1 } else { 0 };
            streak = if *r >= bh { streak + 1 } else { 0 };
            if streak >= bw {
                total += 1;
            }
        }
    }
    total
}

/// The most common colours in a region (each channel rounded down to a multiple of `quant`).
pub fn histogram(f: &Frame, region: Option<Region>, quant: u8, top: usize) -> Vec<(Rgb, usize)> {
    let (rx, ry, rw, rh) = clamp_region(f, region);
    let q = quant.max(1);
    let mut map: HashMap<Rgb, usize> = HashMap::new();
    for y in ry..ry + rh {
        for x in rx..rx + rw {
            if let Some(p) = f.rgb(x, y) {
                *map.entry([p[0] / q * q, p[1] / q * q, p[2] / q * q]).or_default() += 1;
            }
        }
    }
    let mut v: Vec<_> = map.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v.truncate(top);
    v
}

/// Load a full-screen PNG screenshot as a frame (for offline tests).
pub fn load_screenshot(path: impl AsRef<Path>) -> Result<Frame> {
    let _ = File::open(path.as_ref())?;
    Frame::load_png(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Order;

    fn frame(w: u32, h: u32, fill: Rgb) -> Frame {
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..w * h {
            data.extend_from_slice(&[fill[0], fill[1], fill[2], 255]);
        }
        Frame { x0: 0, y0: 0, width: w, height: h, stride: w * 4, order: Order::Rgbx, y_invert: false, data }
    }

    fn put(f: &mut Frame, x: u32, y: u32, c: Rgb) {
        let o = (y * f.stride + x * 4) as usize;
        f.data[o..o + 3].copy_from_slice(&c);
    }

    #[test]
    fn blocks_count_positions() {
        let mut f = frame(40, 10, [0, 0, 0]);
        for y in 2..7 {
            for x in 5..30 {
                put(&mut f, x, y, [210, 143, 12]);
            }
        }
        // a 25x5 patch holds (25-22+1) * (5-4+1) = 8 positions of a 22x4 block
        assert_eq!(count_blocks(&f, None, [0xD2, 0x8F, 0x0C], 4, 22, 4), 8);
        assert_eq!(count_color(&f, None, [0xD2, 0x8F, 0x0C], 4), 125);
    }

    #[test]
    fn template_with_transparency() {
        let mut f = frame(20, 20, [10, 10, 10]);
        put(&mut f, 7, 5, [200, 0, 0]);
        put(&mut f, 9, 5, [200, 0, 0]);
        let t = Template { w: 3, h: 1, rgba: vec![[200, 0, 0, 255], [0, 0, 0, 0], [203, 2, 0, 255]] };
        assert_eq!(find(&f, &t, None, 5), Some((7, 5)));
        assert_eq!(find(&f, &t, None, 1), None);
    }
}
