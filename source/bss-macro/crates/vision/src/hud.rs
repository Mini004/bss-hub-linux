//! Bee Swarm Simulator HUD at 1280x720 (Sober / Cordial, fullscreen in a headless sway).
//! Positions and colours measured 2026-11-12 on our own client; see docs/research/02-screen-detection.md.

use crate::{near, Frame, Mask, Rgb};

/// Region that covers the top bar and the E-prompt area. One small capture answers most questions.
pub const TOP: (i32, i32, i32, i32) = (340, 20, 600, 110);

/// Left end of the pollen bar's fill. Empty is a translucent grey; filled runs green -> red.
pub const POLLEN_PX: (i32, i32) = (702, 40);
pub const POLLEN_EMPTY: Rgb = [0x6E, 0x6F, 0x6B];

/// "E" prompt: light key box, dark E glyph, blue label whose bottom-right corner is clear of text.
pub const PROMPT_BOX_PX: (i32, i32) = (470, 70);
pub const PROMPT_BOX: Rgb = [0xEE, 0xEE, 0xF2];
pub const PROMPT_GLYPH_PX: (i32, i32) = (488, 92);
pub const PROMPT_LABEL_PX: (i32, i32) = (812, 116);
pub const PROMPT_LABEL: Rgb = [0x3A, 0x74, 0xC3];
/// Hint banner (same blue box, no key box): e.g. "To Make Honey, Collect Pollen From Flower Fields".
pub const BANNER: Rgb = [0x4B, 0x82, 0xC7];
/// Prompt label text area, sampled every 2 px for masks.
pub const LABEL_RECT: (i32, i32, i32, i32) = (536, 64, 278, 54);

/// Light label backgrounds of the "Honey" and "Pollen" boxes: present only in Bee Swarm's HUD.
pub const HONEY_LABEL_PX: (i32, i32) = (345, 40);
pub const HONEY_LABEL: Rgb = [0xE0, 0xDE, 0xDD];
pub const POLLEN_LABEL_PX: (i32, i32) = (640, 40);
pub const POLLEN_LABEL: Rgb = [0xEB, 0xEE, 0xE4];
/// The bar's own dark background, just right of the "Honey" label (#1B2A35 on both alts).
pub const BAR_BG_PX: (i32, i32) = (360, 40);

/// Is Bee Swarm's top bar on screen at full brightness (in the game, not the Roblox app, a
/// loading screen, or under the Roblox menu, the tutorial popup or the disconnect dialog)?
///
/// The "Honey" and "Pollen" labels are white text on a see-through bar, so their colour drifts
/// with what is behind it: alt 2 at its hive read #EAD0CE against the #EBEEE4 reference, which
/// failed the old exact-colour test and made `go_home` press Esc into the menu. A dimming
/// overlay halves them instead (Roblox menu: #6E6D67..#757269, 2026-11-14, both alts), so the
/// test is brightness: both labels light in every channel and the bar background dark.
pub fn in_bss(f: &Frame) -> bool {
    let all = |p: (i32, i32), ok: fn(u8) -> bool| f.rgb(p.0, p.1).is_some_and(|v| v.iter().all(|c| ok(*c)));
    all(HONEY_LABEL_PX, |c| c >= 0xA0) && all(POLLEN_LABEL_PX, |c| c >= 0xA0) && all(BAR_BG_PX, |c| c <= 0x60)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Top {
    pub prompt: bool,
    pub banner: bool,
    pub pollen_rgb: Rgb,
    /// Backpack fill in Natro's 5% steps, or None when the bar reads empty.
    pub backpack: Option<u8>,
}

/// The prompt's label box is see-through, so its blue drifts with what is behind it: alt 2 on hive
/// slot 1, with its blue and purple comb behind the box, read #427BE7 against #3A74C3 (2026-11-15),
/// failed the old "within 24" test, and every reset ended in "not at the hive". So: clearly blue.
/// (Pressing E still needs the whole label to match a learned one.)
pub fn label_blue(c: Rgb) -> bool {
    let (r, g, b) = (c[0] as i32, c[1] as i32, c[2] as i32);
    near(c, PROMPT_LABEL, 24) || (b >= 0x90 && b - r >= 0x50 && b - g >= 0x30)
}

/// Read the top bar. `f` must cover `TOP`.
pub fn read_top(f: &Frame) -> Option<Top> {
    let get = |p: (i32, i32)| f.rgb(p.0, p.1);
    let (bx, gl, lb, pol) = (get(PROMPT_BOX_PX)?, get(PROMPT_GLYPH_PX)?, get(PROMPT_LABEL_PX)?, get(POLLEN_PX)?);
    let label_blue = label_blue(lb);
    let empty = near(pol, POLLEN_EMPTY, 14);
    Some(Top {
        prompt: near(bx, PROMPT_BOX, 18) && *gl.iter().max().unwrap() < 0x80 && label_blue,
        banner: near(bx, BANNER, 24) && label_blue,
        pollen_rgb: pol,
        backpack: if empty { None } else { Some(backpack_percent(pol)) },
    })
}

/// The prompt label as a white-text mask (compare with a learned one before pressing E:
/// standing next to another player shows "Send Trade Request to <name>" in the same box).
pub fn label_mask(f: &Frame) -> Option<Mask> {
    let (x, y, w, h) = LABEL_RECT;
    Mask::white_text(f, x, y, w, h, 2, 200)
}

/// Backpack fill from one pixel colour, ported from Natro Macro's `nm_backpackPercent`
/// (submacros/background.ahk, GPL-3.0, Natro Team). Verified on our client: 22/200 -> 10,
/// 42/200 -> 20, 46/200 -> 20, 66/200 -> 30, 200/200 -> 100.
pub fn backpack_percent(c: Rgb) -> u8 {
    let r = c[0] as u32;
    let gb = ((c[1] as u32) << 8) | c[2] as u32;
    if r == 0xF7 && gb == 0x0017 {
        return 100;
    }
    // (percent, r lower bound exclusive, r upper bound inclusive, gb lower exclusive, gb upper inclusive),
    // in Natro's evaluation order; the first match wins.
    const T: &[(u8, u32, u32, u32, u32)] = &[
        (5, 0x41, 0x42, 0xFC85, 0xFF80),
        (10, 0x42, 0x44, 0xF984, 0xFE85),
        (15, 0x44, 0x47, 0xF582, 0xFB84),
        (20, 0x47, 0x4B, 0xF080, 0xF782),
        (25, 0x4B, 0x4F, 0xEA7D, 0xF280),
        (30, 0x4B, 0x55, 0xE37A, 0xEC7D),
        (35, 0x55, 0x5B, 0xDA76, 0xE57A),
        (40, 0x5B, 0x62, 0xD072, 0xDC76),
        (45, 0x62, 0x69, 0xC66D, 0xD272),
        (50, 0x69, 0x72, 0xBA68, 0xC86D),
        (55, 0x72, 0x7B, 0xAD62, 0xBC68),
        (60, 0x7B, 0x85, 0x9E5C, 0xAF62),
        (65, 0x85, 0x90, 0x8F55, 0xA05C),
        (70, 0x90, 0x9C, 0x7E4E, 0x9155),
        (75, 0x9C, 0xA9, 0x6C46, 0x804E),
        (80, 0x9C, 0xB6, 0x5A3F, 0x6E46),
        (85, 0xB6, 0xC4, 0x4637, 0x5D3F),
        (90, 0xC4, 0xD3, 0x322E, 0x4A37),
    ];
    for &(p, rlo, rhi, glo, ghi) in T {
        if r > rlo && r <= rhi && gb > glo && gb <= ghi {
            return p;
        }
    }
    if r >= 0xE0 && gb > 0x1000 && gb <= 0x2427 {
        return 100;
    }
    if r > 0xC4 && gb <= 0x342E {
        return 95;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natro_table_matches_our_captures() {
        assert_eq!(backpack_percent([0x43, 0xFD, 0x85]), 10); // 22/200
        assert_eq!(backpack_percent([0x48, 0xF5, 0x82]), 20); // 42/200
        assert_eq!(backpack_percent([0x4B, 0xF1, 0x80]), 20); // 46/200
        assert_eq!(backpack_percent([0x53, 0xE6, 0x7B]), 30); // 66/200
        assert_eq!(backpack_percent([0xF7, 0x00, 0x17]), 100); // 200/200
        assert_eq!(backpack_percent([0x6E, 0x6F, 0x6B]), 0); // empty grey
    }
}
