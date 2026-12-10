//! Screen checks ported from Natro Macro (GPL-3.0, Natro Team): submacros/natro_macro.ahk
//! (`nm_SetHiveCameraDirection`, `nm_DetectSpawn`, `nm_detectHiveSlots`) and
//! nm_image_assets/reset/bitmaps.ahk. Coordinates follow Natro's formulas, so they work at
//! any window size; `w`/`h` are the game window's size.

use crate::search::{count_blocks, Region};
use crate::{Frame, Rgb};

/// Natro's one-colour 22x4 "hive" bitmaps: the hive seen from behind, in the bottom quarter
/// of the screen, when the camera faces AWAY from the hive.
pub const HIVE_COLORS: [(&str, Rgb); 10] = [
    ("day", [0xD2, 0x8F, 0x0C]),
    ("night", [0xC0, 0x82, 0x00]),
    ("day-altUI", [0x91, 0x65, 0x07]),
    ("night-altUI", [0x84, 0x5C, 0x00]),
    ("day-gifted", [0xB9, 0x7E, 0x03]),
    ("night-gifted", [0xAA, 0x74, 0x00]),
    ("noshadow-day", [0xFF, 0xB3, 0x25]),
    ("noshadow-night", [0x69, 0x4A, 0x00]),
    ("noshadow-gifted", [0xE3, 0x9D, 0x1F]),
    ("wing", [0xA2, 0x86, 0x45]),
];

/// Natro's "spawn" bitmaps: seen in the top quarter of the screen from the spawn pad.
pub const SPAWN_COLORS: [(&str, Rgb); 6] = [
    ("day", [0x93, 0x7B, 0x1F]),
    ("night", [0x79, 0x66, 0x15]),
    ("day-honey", [0xC1, 0xAE, 0x55]),
    ("day-meteor", [0x95, 0x7A, 0x70]),
    ("day-snow", [0x98, 0x8A, 0x55]),
    ("day-snow-storm", [0xC3, 0xBC, 0xA5]),
];

pub const BLOCK: (i32, i32) = (22, 4);

/// Natro's `sconf := windowWidth**2//3200`: how many block positions count as "seen".
pub fn sconf(w: i32) -> usize {
    (w as i64 * w as i64 / 3200) as usize
}

pub fn bottom_quarter(w: i32, h: i32) -> Region {
    (0, 3 * h / 4, w, h / 4)
}

pub fn top_quarter(w: i32, h: i32) -> Region {
    (0, 0, w, h / 4)
}

/// Best (name, count) over a colour list in a region.
pub fn best_blocks(f: &Frame, region: Region, colors: &[(&'static str, Rgb)], var: u8) -> (&'static str, usize) {
    colors
        .iter()
        .map(|(n, c)| (*n, count_blocks(f, Some(region), *c, var, BLOCK.0, BLOCK.1)))
        .max_by_key(|(_, n)| *n)
        .unwrap_or(("", 0))
}

/// `nm_SetHiveCameraDirection`'s test: is the hive filling the bottom quarter?
pub fn hive_behind(f: &Frame, w: i32, h: i32) -> bool {
    best_blocks(f, bottom_quarter(w, h), &HIVE_COLORS, 4).1 >= sconf(w)
}

/// `nm_DetectSpawn`'s test (after RotDown 11, RotUp 5, ZoomIn 5).
pub fn at_spawn(f: &Frame, w: i32, h: i32) -> bool {
    best_blocks(f, top_quarter(w, h), &SPAWN_COLORS, 5).1 >= sconf(w)
}

/// `nm_detectHiveSlots`: after `RotUp`+`ZoomIn` x5 at the spawn pad, six sample points sit on
/// the red markers of unclaimed hives. Returns `free[slot-1]`.
pub fn hive_slot_points(w: i32, h: i32) -> [(i32, i32); 6] {
    const OX: [f64; 6] = [0.9013, 0.7007, 0.4954, 0.3046, 0.1021, 0.0561];
    const OY: [f64; 6] = [0.0, 0.0, 0.0, 0.0, 0.0, 0.6985];
    let (rw, rh) = (h as f64 * 0.8, h as f64 * 0.1);
    let (x0, y0) = (w / 2 - (h as f64 * 0.4) as i32, h / 2 - (h as f64 * 0.25) as i32);
    let mut out = [(0, 0); 6];
    for i in 0..6 {
        out[i] = (x0 + (rw * OX[i]) as i32, y0 + (rh * OY[i]) as i32);
    }
    out
}

/// Natro's `isUnclaimed`: a red tint (R > G+7 and R > B+7).
pub fn is_unclaimed(c: Rgb) -> bool {
    c[0] as i32 > c[1] as i32 + 7 && c[0] as i32 > c[2] as i32 + 7
}

pub fn free_hive_slots(f: &Frame, w: i32, h: i32) -> Option<[bool; 6]> {
    let pts = hive_slot_points(w, h);
    let mut out = [false; 6];
    for i in 0..6 {
        out[i] = is_unclaimed(f.rgb(pts[i].0, pts[i].1)?);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_points_at_720p() {
        let p = hive_slot_points(1280, 720);
        assert_eq!(p[0], (352 + 519, 180));
        assert_eq!(p[2].0, 352 + 285);
        assert_eq!(p[5], (352 + 32, 180 + 50));
        assert_eq!(sconf(1280), 512);
    }
}
