//! Natro's nm_toAnyBooster, nm_toBooster, nm_fieldBoostCheck and BoostChaser override.
//! Reference: NatroTeam/NatroMacro 094f9c7 (GPL-3.0, Natro Team).
//! Free field boosters only. No dice, glitter, shrine donations or inventory spending.
//! E differs from Natro: require OCR naming this booster, and reject trade/cooldown prompts.

use crate::nav::{AltConf, Nav};
use anyhow::{bail, Result};
use bss_path::Action;
use bss_vision::{hud, search::{self, Template}, Frame};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf, time::Duration};

pub const BOOSTERS: [&str; 3] = ["blue", "red", "mountain"];
const GROUPS: [&[&str]; 4] = [
    &["pinetree", "bamboo", "blueflower", "stump"],
    &["cactus", "pumpkin", "pineapple", "spider", "clover", "dandelion", "sunflower"],
    &["rose", "strawberry", "mushroom", "pepper"],
    &["coconut"],
];

pub fn accessible(field: &str, bees: u32) -> bool {
    let min = match field {
        "strawberry" | "spider" | "bamboo" => 5,
        "pineapple" => 10,
        "stump" | "cactus" | "pumpkin" | "pinetree" | "rose" => 15,
        "mountaintop" => 25,
        "pepper" | "coconut" => 35,
        "sunflower" | "dandelion" | "mushroom" | "blueflower" | "clover" => 0,
        _ => return false,
    };
    bees >= min
}

/// Natro's BoostChaser order: first eligible field in each group; later groups take priority.
/// Mountain Top is checked only if no group matched. An empty allow-list means all fields.
pub fn choose<'a>(fields: &'a [String], allowed: &[String], bees: u32) -> Option<&'a str> {
    let allowed = |f: &str| accessible(f, bees) && (allowed.is_empty() || allowed.iter().any(|a| a == f));
    let mut chosen = None;
    for group in GROUPS {
        if let Some(f) = group.iter().find_map(|key| fields.iter().find(|f| f.as_str() == *key && allowed(f))) {
            chosen = Some(f.as_str());
        }
    }
    chosen.or_else(|| fields.iter().find(|f| f.as_str() == "mountaintop" && allowed(f)).map(String::as_str))
}

fn assets() -> PathBuf {
    crate::nav::Assets::dir().parent().unwrap_or(std::path::Path::new("/")).join("boost")
}

/// nm_fieldBoostCheck's bottom pixel distinguishes gold field boosts from grey winds.
fn gold(c: [u8; 3]) -> bool {
    (0xb8..=0xe1).contains(&c[0]) && (0xa4..=0xcd).contains(&c[1]) && (0x3a..=0x63).contains(&c[2])
}

fn matches(f: &Frame, off_y: i32, t: &Template) -> bool {
    for x in (0..f.width as i32 / 38).map(|i| i * 38) {
        if f.rgb(x, off_y + 73).is_some_and(gold)
            && search::find(f, t, Some((x, off_y + 36, 38, 38)), 35).is_some() {
            return true;
        }
    }
    false
}

// Current Sunflower icon is outlined and translucent, unlike Natro's copied stripe.
// Captured reference uses the 200-level luminance mask. Rose instead uses a native RGBA
// reference with its changing background masked out. Gold timer remains mandatory.
fn sunflower_light(c:[u8;3])->bool {c[0] as u32*54+c[1] as u32*183+c[2] as u32*19>=200*256}
fn current_field_icon(f:&Frame,off_y:i32,t:&Template,on:fn([u8;3])->bool)->bool {
    let mask=search::binary_core(t,on);
    // A dark-only mask can mistake unrelated timed buffs for a field icon.
    if !mask.rgba.iter().any(|p|p[3]!=0 && p[0]==255)
        || !mask.rgba.iter().any(|p|p[3]!=0 && p[0]==0) {return false;}
    (0..f.width as i32/38).map(|i|i*38).any(|x| {
        f.rgb(x,off_y+73).is_some_and(gold) && search::binary_region(f,(x,off_y+36,38,38),on)
            .is_some_and(|b|search::find(&b,&mask,None,0).is_some())
    })
}

fn field_matches(f:&Frame,off_y:i32,field:&str,t:&Template)->bool {
    matches(f,off_y,t) || match field {
        "sunflower"=>current_field_icon(f,off_y,t,sunflower_light),
        _=>false,
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Observation {
    pub t: u64,
    pub in_game: bool,
    pub occluded: bool,
    pub fields: Vec<String>,
    pub chosen: Option<String>,
    pub nectars: Option<BTreeMap<String, f64>>,
}

/// Screen only: also used by the hub without attaching input devices or taking the nav lock.
pub fn observe(f: &Frame, off_y: i32, cfg: &AltConf) -> Result<Observation> {
    let mut o = Observation { t: crate::kill::unix_now(), in_game: hud::in_bss(f),
        occluded: hud::read_top(f).is_some_and(|t| t.prompt || t.banner), ..Default::default() };
    if o.in_game {
        if !o.occluded {
            o.nectars=Some(crate::auto::NECTARS.iter().map(|(name,_,_)|
                (name.to_string(),crate::auto::nectar_in(f,off_y,name))).collect());
        }
        for field in crate::nav::FIELDS {
            let t = Template::load_png(assets().join(format!("{field}.png")))?;
            if field_matches(f, off_y, field, &t) { o.fields.push(field.to_string()); }
        }
        o.chosen = choose(&o.fields, &cfg.boost_fields, cfg.bees).map(String::from);
    }
    Ok(o)
}

pub fn still_boosted(n: &mut Nav, field: &str) -> Result<Option<bool>> {
    let f = n.s.capture(Some((0, 20, n.w, 120)))?;
    if !hud::in_bss(&f) || hud::read_top(&f).is_some_and(|t| t.prompt || t.banner) { return Ok(None); }
    let t = Template::load_png(assets().join(format!("{field}.png")))?;
    Ok(Some(field_matches(&f, n.off_y, field, &t)))
}

#[derive(Default, Serialize, Deserialize)]
pub struct Timers {
    pub visits: BTreeMap<String, u64>,
    pub last: String,
}

fn timer_file() -> PathBuf {
    crate::nav::AltConf::file().with_file_name("boosters.json")
}

fn load() -> Timers {
    std::fs::read(timer_file()).ok().and_then(|s| serde_json::from_slice(&s).ok()).unwrap_or_default()
}

/// nm_toAnyBooster: 45 min per booster, the user's interval since any visit, then rotate.
pub fn due<'a>(cfg: &'a AltConf, extra: &[&str], t: &Timers, now: u64) -> Option<&'a str> {
    let mut eligible: Vec<&str> = cfg.boosters.iter().map(String::as_str).collect();
    for key in BOOSTERS { if extra.contains(&key) && !eligible.contains(&key) { eligible.push(key); } }
    if t.visits.values().max().is_some_and(|last| now.saturating_sub(*last) <= (cfg.booster_minutes * 60.0) as u64) { return None; }
    let start = eligible.iter().position(|k| *k == t.last).map_or(0, |i| (i + 1) % eligible.len());
    (0..eligible.len()).map(|i| eligible[(start + i) % eligible.len()]).find(|k| {
        cfg.bees >= if *k == "mountain" { 25 } else { 15 }
            && now.saturating_sub(t.visits.get(*k).copied().unwrap_or(0)) > 2700
    })
}

pub fn prompt_ok(key: &str, text: &str) -> bool {
    let s = text.to_ascii_lowercase();
    let words: Vec<_> = s.split(|c: char| !c.is_ascii_alphabetic()).filter(|s|!s.is_empty()).collect();
    let target = match key { "blue" => "blue", "red" => "red", "mountain" => "mountain", _ => return false };
    // This client's mountain machine is named simply "Field Booster" (live OCR,
    // 2026-11-18). Require the complete observed label; coloured machines stay distinct.
    let label=words.strip_prefix(&["e"]).unwrap_or(&words);
    let mountain_label=key=="mountain" && (label==["use","the","field","booster"] || label==["activate","the","field","booster"]);
    (words.contains(&target) || mountain_label) && words.contains(&"booster") && (words.contains(&"use") || words.contains(&"activate"))
        && !s.contains("trade") && !s.contains("cooldown") && !text.chars().any(|c| c.is_ascii_digit())
}

/// Visit one free booster. Dry mode validates the route and prompt without pressing E or
/// altering timers. Failure follows Natro's retry in 20 min (now - 1500 + 2700).
pub fn visit(n: &mut Nav, key: &str, out: &[Action], dry: bool) -> Result<Observation> {
    if !BOOSTERS.contains(&key) { bail!("booster must be blue, red or mountain"); }
    crate::farm::status(format!("Booster: {key}"));
    let mut activated = false;
    for _ in 0..2 {
        if n.go_home().is_err() { continue; }
        n.shift_lock_off()?;
        n.key_delay = 0;
        n.run_actions(out)?;
        n.release();
        std::thread::sleep(Duration::from_millis(700));
        if !n.prompts()?.e { continue; }
        let text = crate::quest::booster_prompt_text(n)?;
        let safe = if text.to_ascii_lowercase().contains("trade") { "trade prompt" } else { text.as_str() };
        println!("{}", serde_json::json!({"booster":key,"prompt":safe,"recognised":prompt_ok(key, &text),"dry":dry}));
        if !prompt_ok(key, &text) { break; }
        if dry { break; }
        n.tap_ms("e", 100)?;
        activated = true;
        std::thread::sleep(Duration::from_secs(1));
        // nm_toBooster's exact nudge, to uncover the icons (red also avoids the leaderboard).
        n.walk(8.0, &[match key { "mountain" => "a", "red" => "s", _ => "d" }])?;
        if key == "red" { n.walk(9.0, &["w", "d"])?; }
        break;
    }
    if !dry {
        let mut t = load();
        t.last = key.to_string();
        let at = crate::kill::unix_now();
        t.visits.insert(key.to_string(), if activated { at } else { at.saturating_sub(1500) });
        std::fs::write(timer_file(), serde_json::to_vec(&t)?)?;
    }
    let mut o = Observation::default();
    for _ in 0..if activated { 10 } else { 1 } {
        let f = n.s.capture(Some((0, 20, n.w, 120)))?;
        o = observe(&f, n.off_y, &n.cfg)?;
        if !o.fields.is_empty() { break; }
        std::thread::sleep(Duration::from_millis(200));
    }
    println!("{}", serde_json::json!({"booster":key,"activated":activated,"dry":dry,"fields":o.fields}));
    Ok(o)
}

pub fn round(n: &mut Nav, extra: &[&str], load_gtb: &dyn Fn(&str) -> Result<Vec<Action>>) -> Result<Option<String>> {
    let key = due(&n.cfg, extra, &load(), crate::kill::unix_now()).map(String::from);
    if let Some(key) = key { visit(n, &key, &load_gtb(&key)?, false)?; }
    if !n.cfg.boost_chase { return Ok(None); }
    // Like nectar reading, an E banner can hide a field icon. Reset to a known place before
    // stepping away, so a prompt at a dispenser or quest giver cannot send us over an edge.
    n.go_home()?;
    for _ in 0..4 {
        if !n.prompts()?.e { break; }
        n.walk(1.5, &["s"])?;
        std::thread::sleep(Duration::from_millis(500));
    }
    let f = n.s.capture(Some((0, 20, n.w, 120)))?;
    Ok(observe(&f, n.off_y, &n.cfg)?.chosen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natro_icons_require_a_boost_timer_and_exclude_winds() {
        for field in crate::nav::FIELDS {
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../assets/boost/{field}.png"));
            let t = Template::load_png(path).unwrap();
            let mut f = Frame { x0: 0, y0: 0, width: 1280, height: 140, stride: 1280 * 4,
                order: bss_vision::Order::Rgbx, y_invert: false, data: vec![0; 1280*140*4] };
            let set = |f: &mut Frame, x: i32, y: i32, c: [u8;3]| {
                let i = (y as usize * 1280 + x as usize) * 4; f.data[i..i+3].copy_from_slice(&c);
            };
            for y in 0..t.h { for x in 0..t.w {
                let c = t.rgba[(y*t.w+x) as usize];
                if c[3] != 0 { set(&mut f, 40+x, 60+y, [c[0],c[1],c[2]]); }
            } }
            assert!(!matches(&f, 22, &t), "{field}: icon without timer");
            set(&mut f, 38, 95, [0xa6,0xb2,0xb8]);
            assert!(!matches(&f, 22, &t), "{field}: winds");
            set(&mut f, 38, 95, [0xb8,0xa4,0x3a]);
            assert!(matches(&f, 22, &t), "{field}: boost");
        }
    }

    #[test]
    fn current_sunflower_boost_is_read_on_a_different_background() {
        let dir=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let t=Template::load_png(dir.join("boost/sunflower.png")).unwrap();
        let mut f=Frame::load_png(dir.join("speed-tests/sunflower-boost-active.png")).unwrap();f.y0=20;
        assert!(field_matches(&f,22,"sunflower",&t));
        for file in ["panda-active.png","panda-ended.png","field-clear.png"] {
            let mut f=Frame::load_png(dir.join("speed-tests").join(file)).unwrap();f.y0=20;
            assert!(!field_matches(&f,22,"sunflower",&t),"{file}");
        }
    }

    #[test]
    fn native_rose_has_an_independent_holdout_and_no_sunflower_match() {
        let dir=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let t=Template::load_png(dir.join("boost/rose.png")).unwrap();
        let mut f=Frame::load_png(dir.join("speed-tests/rose-boost-active.png")).unwrap();f.y0=20;
        assert!(field_matches(&f,22,"rose",&t));
        let mut independent=Frame::load_png(dir.join("speed-tests/rose-boost-before.png")).unwrap();independent.y0=20;
        assert!(field_matches(&independent,22,"rose",&t));
        // The old luminance mask contained no foreground and must be rejected.
        assert!(!current_field_icon(&independent,22,&t,sunflower_light));
        for file in ["rose-boost-ended.png","sunflower-boost-active.png","panda-active.png","panda-ended.png","field-clear.png"] {
            let mut f=Frame::load_png(dir.join("speed-tests").join(file)).unwrap();f.y0=20;
            assert!(!field_matches(&f,22,"rose",&t),"{file}");
        }
    }

    #[test]
    fn captured_rows_select_only_the_tooltip_confirmed_boost() {
        let dir=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let refs:Vec<_>=crate::nav::FIELDS.iter().map(|field| {
            (*field,Template::load_png(dir.join(format!("boost/{field}.png"))).unwrap())
        }).collect();
        for (file,expected) in [("rose-boost-active.png",vec!["rose"]),("rose-boost-before.png",vec!["rose"]),
            ("rose-boost-ended.png",vec![]),
            ("sunflower-boost-active.png",vec!["sunflower"]),("field-clear.png",vec![]),
            ("panda-active.png",vec![]),("panda-ended.png",vec![])] {
            let mut f=Frame::load_png(dir.join("speed-tests").join(file)).unwrap();f.y0=20;
            let actual:Vec<_>=refs.iter().filter(|(name,t)|field_matches(&f,22,name,t)).map(|(name,_)|*name).collect();
            assert_eq!(actual,expected,"{file}");
        }
    }

    #[test]
    fn rotation_cooldowns_and_failed_retry() {
        let mut cfg = AltConf::load(); cfg.bees = 50;
        cfg.boosters = vec!["blue".into(), "red".into(), "mountain".into()];
        let mut t = Timers::default();
        assert_eq!(due(&cfg, &[], &t, 10000), Some("blue"));
        t.last = "blue".into(); t.visits.insert("blue".into(), 10000);
        assert_eq!(due(&cfg, &[], &t, 10900), None);
        assert_eq!(due(&cfg, &[], &t, 10901), Some("red"));
        t.last = "red".into(); t.visits.insert("red".into(), 10901 - 1500);
        assert_eq!(due(&cfg, &["blue"], &t, 12102), Some("mountain"));
        cfg.boosters.clear(); cfg.bees = 1;
        assert_eq!(due(&cfg, &["blue"], &Timers::default(), 10000), None);
    }

    #[test]
    fn chase_selection_and_prompt_gate() {
        let fields = vec!["pinetree".into(), "bamboo".into(), "sunflower".into(), "rose".into()];
        assert_eq!(choose(&fields, &[], 50), Some("rose"));
        assert_eq!(choose(&fields, &["pinetree".into()], 50), Some("pinetree"));
        assert_eq!(choose(&fields, &["pinetree".into()], 1), None);
        assert!(prompt_ok("blue", "Use the Blue Field Booster"));
        assert!(prompt_ok("mountain", "Use the Mountain Top Field Booster"));
        assert!(prompt_ok("mountain", "Use the Field Booster"));
        assert!(prompt_ok("mountain", "E Use the Field Booster"));
        assert!(!prompt_ok("blue", "Use the Field Booster"));
        assert!(!prompt_ok("red", "Use the Field Booster"));
        for s in ["Use the Field Booster (12:43)","Use the Field Booster Send Trade Request","Use the Red Field Booster","Field Booster"] {assert!(!prompt_ok("mountain",s));}
        for s in ["Send Trade Request to Blue", "Use the Red Field Booster", "Use the Blue Field Booster (12:43)", "Blue Field Booster", "Use the Blueberry Dispenser"] {
            assert!(!prompt_ok("blue", s), "{s}");
        }
        assert!(gold([0xb8,0xa4,0x3a]));
        assert!(!gold([0xa6,0xb2,0xb8])); // winds
    }
}
