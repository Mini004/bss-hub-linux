//! Linux evdev keycodes (linux/input-event-codes.h) by name. These are what Cordial reads directly,
//! and what our standard keymap translates for Sober.

pub const KEY_ESC: u32 = 1;
pub const KEY_ENTER: u32 = 28;
pub const KEY_LEFTCTRL: u32 = 29;
pub const KEY_LEFTSHIFT: u32 = 42;
pub const KEY_RIGHTSHIFT: u32 = 54;
pub const KEY_LEFTALT: u32 = 56;
pub const KEY_SPACE: u32 = 57;
pub const KEY_W: u32 = 17;
pub const KEY_A: u32 = 30;
pub const KEY_S: u32 = 31;
pub const KEY_D: u32 = 32;
pub const KEY_E: u32 = 18;

pub const BTN_LEFT: u32 = 0x110;
pub const BTN_RIGHT: u32 = 0x111;
pub const BTN_MIDDLE: u32 = 0x112;

/// Keys a walking agent may be holding; released on shutdown.
pub const MOVEMENT: [u32; 6] = [KEY_W, KEY_A, KEY_S, KEY_D, KEY_SPACE, KEY_LEFTSHIFT];

/// xkb modifier mask for modifier keys (Shift = 1, Control = 4, Mod1/Alt = 8).
pub fn modifier_mask(code: u32) -> Option<u32> {
    match code {
        KEY_LEFTSHIFT | KEY_RIGHTSHIFT => Some(1),
        KEY_LEFTCTRL | 97 => Some(4),
        KEY_LEFTALT | 100 => Some(8),
        _ => None,
    }
}

/// Look a key up by name: single characters ("w", "1", ",", "."), or names such as
/// "space", "esc", "enter", "shift", "ctrl", "alt", "tab", "pageup", "pagedown", "f5", "up".
pub fn by_name(name: &str) -> Option<u32> {
    let n = name.to_ascii_lowercase();
    let letters = "qwertyuiopasdfghjklzxcvbnm";
    let letter_codes = [16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 30, 31, 32, 33, 34, 35, 36, 37, 38, 44, 45, 46, 47, 48, 49, 50];
    if n.len() == 1 {
        let c = n.chars().next().unwrap();
        if let Some(i) = letters.find(c) {
            return Some(letter_codes[i]);
        }
        return match c {
            '1'..='9' => Some(2 + (c as u32 - '1' as u32)),
            '0' => Some(11),
            '-' => Some(12),
            '=' => Some(13),
            '[' => Some(26),
            ']' => Some(27),
            ';' => Some(39),
            '\'' => Some(40),
            '`' => Some(41),
            '\\' => Some(43),
            ',' => Some(51),
            '.' => Some(52),
            '/' => Some(53),
            ' ' => Some(KEY_SPACE),
            _ => None,
        };
    }
    if let Some(f) = n.strip_prefix('f') {
        if let Ok(k) = f.parse::<u32>() {
            return match k {
                1..=10 => Some(58 + k),
                11 => Some(87),
                12 => Some(88),
                _ => None,
            };
        }
    }
    Some(match n.as_str() {
        "esc" | "escape" => KEY_ESC,
        "enter" | "return" => KEY_ENTER,
        "space" => KEY_SPACE,
        "tab" => 15,
        "backspace" => 14,
        "shift" | "lshift" | "shift_l" => KEY_LEFTSHIFT,
        "rshift" => KEY_RIGHTSHIFT,
        "ctrl" | "control" | "lctrl" => KEY_LEFTCTRL,
        "alt" | "lalt" => KEY_LEFTALT,
        "comma" => 51,
        "period" | "dot" => 52,
        "slash" => 53,
        "minus" => 12,
        "equal" => 13,
        "pageup" | "pgup" | "prior" => 104,
        "pagedown" | "pgdn" | "next" => 109,
        "up" => 103,
        "down" => 108,
        "left" => 105,
        "right" => 106,
        "home" => 102,
        "end" => 107,
        "insert" => 110,
        "delete" => 111,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        assert_eq!(by_name("w"), Some(KEY_W));
        assert_eq!(by_name("E"), Some(KEY_E));
        assert_eq!(by_name(","), Some(51));
        assert_eq!(by_name("period"), Some(52));
        assert_eq!(by_name("pageup"), Some(104));
        assert_eq!(by_name("f5"), Some(63));
        assert_eq!(by_name("1"), Some(2));
        assert_eq!(by_name("0"), Some(11));
    }
}
