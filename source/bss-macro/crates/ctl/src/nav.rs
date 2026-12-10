//! Navigation core, ported from Natro Macro (GPL-3.0, Natro Team):
//!   lib/Walk.ahk                    -> `buffs`, `speed_from`, `walk_wait`  (movespeed correction)
//!   nm_Reset / atHive / nm_DetectSpawn / nm_SetHiveCameraDirection -> `reset`, `home`, `detect_spawn`, `face_hive`
//!   nm_detectHiveSlots / nm_claimHiveSlot / slotMove               -> `detect_hive_slots`, `claim_hive`
//!   nm_gotoRamp / nm_findHiveSlot / nm_convert                     -> `Action::Ramp`, `find_hive`, `convert`
//! Natro's own bitmaps are used as-is: they match the Linux client pixel for pixel (checked 2026-11-13).
//! One `Nav` = one long-lived input session for one alt.

use anyhow::{anyhow, bail, Context, Result};
use bss_path::{Action, Method};
use bss_vision::search::{self, Region, Template};
use bss_vision::{hud, natro, near, Frame, Mask};
use bss_wl::{keys, Session};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Studs per tile (Natro's unit).
pub const TILE: f64 = 4.0;
/// Hive pads are 9.2 tiles apart (Natro's `nm_gotoRamp` and claim code).
pub const HIVE_GAP: f64 = 9.2 * TILE;

/// Natro's `slotMove`: from the spawn pad, facing the hives, to each hive slot. (tiles, keys)
const SLOT_MOVE: [&[(f64, &str)]; 6] = [
    &[(4.0, "d"), (20.0, "d+w")],
    &[(13.0, "w+d"), (6.0, "w")],
    &[(20.0, "w"), (4.0, "s")],
    &[(13.0, "a+w"), (6.0, "w")],
    &[(4.0, "a"), (20.0, "a+w")],
    &[(12.0, "a+w"), (13.0, "a"), (10.0, "a+w")],
];

/// Did the pollen counter's text change between two `pollen_text` masks?
pub(crate) fn text_moved(a: &[bool], b: &[bool]) -> bool {
    a.iter().zip(b).filter(|(x, y)| x != y).count() >= 6
}

/// The pollen counter strip as a mask of its white text (every channel ≥ 215).
fn pollen_mask(f: &Frame) -> Vec<bool> {
    let mut m = Vec::with_capacity((f.width * f.height) as usize);
    for yy in f.y0..f.y0 + f.height as i32 {
        for xx in f.x0..f.x0 + f.width as i32 {
            m.push(f.rgb(xx, yy).is_some_and(|c| c.iter().all(|v| *v >= 215)));
        }
    }
    m
}

fn code(name: &str) -> Result<u32> {
    keys::by_name(name).ok_or_else(|| anyhow!("unknown key {name:?}"))
}

fn sleep_ms(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

// ------------------------------------------------------------------ per-alt settings

#[derive(Clone, Debug)]
pub struct AltConf {
    /// The in-game Movespeed stat without buffs (studs per second).
    pub speed: f64,
    pub auto_speed: bool,
    pub slot: u32,
    pub bees: u32,
    pub method: Method,
    /// Natro's SprinklerType: none, basic, silver, golden, diamond or supreme.
    pub sprinkler: String,
    /// The hotbar slot (number key) the sprinkler is in; always 1 on our alts.
    pub sprinkler_slot: u32,
    /// Gather settings, as in Natro's Gather tab (field 1): what `nav farm` and the hub use.
    pub field: String,
    pub pattern: String,
    /// pattern length: XS, S, M, L, XL
    pub size: String,
    /// pattern width (Natro's FieldPatternReps)
    pub width: u32,
    pub invert_fb: bool,
    pub invert_lr: bool,
    /// Natro's Rotate Camera: none, left, right, and how many turns (1..4)
    pub rotate: String,
    pub turns: u32,
    /// gather until this many minutes ...
    pub minutes: f64,
    /// ... or the bag is this full (percent)
    pub pack: u8,
    /// sprinkler start location ("auto" = Natro's default for the field)
    pub spot: String,
    /// sprinkler distance 1..10 (0 = Natro's default for the field)
    pub dist: f64,
    /// monsters to kill between trips (Natro's Collect/Kill tab): spider, ladybugs, ...
    pub kill: Vec<String>,
    /// machines and dispensers to collect between trips (Natro's Collect tab): clock, honeydis, ...
    pub collect: Vec<String>,
    /// quest givers to do (Natro's Quests tab): polar, black, brown, bucko, riley, honey
    pub quests: Vec<String>,
    /// gumdrops for goo quests: off, or the hotbar slot and seconds between uses ("3:10")
    pub gumdrops: String,
    /// Natro's free field-booster rotation, spacing in minutes, and boosted-field override.
    pub boosters: Vec<String>,
    pub booster_minutes: f64,
    pub boost_chase: bool,
    /// Empty = every accessible field (Natro's boosted-field selection).
    pub boost_fields: Vec<String>,
    /// Follow this hub instance's boosted field; 0 = off.
    pub tad_source: u32,
    /// Explicit account role, never inferred from an account number or its followers.
    pub tad_role: String,
    /// fields holding the user's own planters: never place or harvest there
    pub planter_avoid: Vec<String>,
    /// planters the account owns (Natro's names, e.g. PlasticPlanter)
    pub planters_owned: Vec<String>,
    /// up to 3 slots, "PlasticPlanter@mushroom" (empty = no planters)
    pub planters: Vec<String>,
    /// when to harvest: "full" (Natro's grow time, No to "harvest early?"), every N hours, or
    /// "auto" (Natro's automatic interval, automatic mode only)
    pub planter_harvest: String,
    /// "manual" (the 3 slots) or "auto" (Natro's Planters+: by nectar)
    pub planter_mode: String,
    /// automatic mode: nectars in priority order with their minimum %, "comforting:70,..."
    pub nectars: Vec<String>,
    /// automatic mode: fields it may use (empty = all, minus planter_avoid)
    pub planter_fields: Vec<String>,
    /// automatic mode: most planters it keeps down (the user's own count towards the game's 3)
    pub planter_max: u32,
    path: PathBuf,
}

/// The settings `nav set` / `nav get` and the hub's Gather page know, in file order.
pub const CONF_KEYS: [&str; 38] = [
    "speed", "slot", "bees", "method", "sprinkler", "sprinkler_slot", "field", "pattern", "size", "width", "invert_fb", "invert_lr",
    "rotate", "turns", "minutes", "pack", "spot", "dist", "return", "kill", "planter_avoid", "planters_owned", "planters", "planter_harvest",
    "planter_mode", "nectars", "planter_fields", "planter_max", "collect", "quests", "gumdrops",
    "boosters", "booster_minutes", "boost_chase", "boost_fields", "tad_source",
    "auto_speed", "tad_role",
];

/// Natro's fields that have a way out converted (`paths/natro/gtf-*.path`), in Natro's order.
pub const FIELDS: [&str; 17] = [
    "sunflower", "dandelion", "mushroom", "blueflower", "clover", "strawberry", "spider", "bamboo", "pineapple", "stump", "cactus", "pumpkin",
    "pinetree", "rose", "mountaintop", "pepper", "coconut",
];

/// Natro's sprinkler start locations.
pub const SPOTS: [&str; 10] = ["auto", "center", "upper left", "upper", "upper right", "right", "lower right", "lower", "lower left", "left"];

/// Routes promoted only after this account's cannon out/return test passed at its base speed.
pub fn cannon_fields(cfg:&AltConf)->Vec<String> {
    let Some(v)=std::fs::read(AltConf::file().with_file_name("cannon-verified.json")).ok().and_then(|b|serde_json::from_slice::<serde_json::Value>(&b).ok()) else {return vec![]};
    if cfg.bees<25 || v["speed"].as_f64().is_none_or(|s|(s-cfg.speed).abs()>0.001) {return vec![];}
    v["fields"].as_array().into_iter().flatten().filter_map(|s|s.as_str()).filter(|s|FIELDS.contains(s)).map(String::from).collect()
}

impl AltConf {
    pub fn speed_ready(&self)->bool {
        if !self.auto_speed {return true;}
        std::fs::read(Self::file().with_file_name("speed-auto.json")).ok()
            .and_then(|b|serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|v|v["speed"].as_f64()).is_some_and(|s|(s-self.speed).abs()<0.001)
    }
    pub fn file() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        PathBuf::from(home).join(".config/bss/alt.conf")
    }

    pub fn load() -> AltConf {
        let path = Self::file();
        let mut c = AltConf {
            speed: 28.0,
            auto_speed: false,
            slot: 3,
            bees: 1,
            method: Method::Walk,
            sprinkler: "none".into(),
            sprinkler_slot: 1,
            field: "sunflower".into(),
            pattern: "Squares".into(),
            size: "S".into(),
            width: 3,
            invert_fb: false,
            invert_lr: false,
            rotate: "none".into(),
            turns: 1,
            minutes: 10.0,
            pack: 95,
            spot: "auto".into(),
            dist: 0.0,
            kill: vec![],
            collect: vec![],
            quests: vec![],
            gumdrops: "off".into(),
            boosters: vec![],
            booster_minutes: 15.0,
            boost_chase: false,
            boost_fields: vec![],
            tad_source: 0,
            tad_role: "off".into(),
            planter_avoid: vec![],
            planters_owned: vec![],
            planters: vec![],
            planter_harvest: "full".into(),
            planter_mode: "manual".into(),
            nectars: vec![],
            planter_fields: vec![],
            planter_max: 3,
            path: path.clone(),
        };
        if let Ok(text) = std::fs::read_to_string(&path) {
            for line in text.lines() {
                if let Some((k, v)) = line.split_once('=') {
                    // a bad line keeps the default rather than stopping the alt
                    let _ = c.apply(k.trim(), v.trim());
                }
            }
        }
        c
    }

    /// Set one setting from text, checking it (`nav set`, command-line overrides, the hub).
    pub fn apply(&mut self, k: &str, v: &str) -> Result<()> {
        let flag = |v: &str| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on");
        match k {
            "auto_speed" => self.auto_speed = match v { "true"|"1"=>true,"false"|"0"=>false,_=>bail!("auto_speed must be true or false") },
            "speed" => self.speed = v.parse()?,
            "slot" => {
                let s: u32 = v.parse()?;
                if !(1..=6).contains(&s) {
                    bail!("hive slot must be 1..6");
                }
                self.slot = s;
            }
            "bees" => self.bees = v.parse()?,
            "method" => self.method = if v == "cannon" { Method::Cannon } else { Method::Walk },
            "sprinkler" => {
                crate::farm::Sprinkler::parse(v)?;
                self.sprinkler = v.to_ascii_lowercase();
            }
            "sprinkler_slot" => {
                let s: u32 = v.parse()?;
                if !(1..=7).contains(&s) {
                    bail!("hotbar slot must be 1..7");
                }
                self.sprinkler_slot = s;
            }
            "field" => {
                let f = v.to_ascii_lowercase().replace([' ', '-', '_'], "");
                if !FIELDS.contains(&f.as_str()) {
                    bail!("unknown field {v} (one of {})", FIELDS.join(", "));
                }
                self.field = f;
            }
            "pattern" => {
                let p = crate::pattern::canonical(v).ok_or_else(|| anyhow!("pattern must be one of {}", crate::pattern::NAMES.join(", ")))?;
                self.pattern = p.to_string();
            }
            "rotate" => {
                let r = v.to_ascii_lowercase();
                if !["none", "left", "right"].contains(&r.as_str()) {
                    bail!("rotate must be none, left or right");
                }
                self.rotate = r;
            }
            "turns" => {
                let t: u32 = v.parse()?;
                if !(1..=4).contains(&t) {
                    bail!("turns must be 1..4");
                }
                self.turns = t;
            }
            "size" => {
                crate::farm::size_factor(v)?;
                self.size = v.to_ascii_uppercase();
            }
            "width" => {
                let w: u32 = v.parse()?;
                if !(1..=9).contains(&w) {
                    bail!("width must be 1..9");
                }
                self.width = w;
            }
            "invert_fb" => self.invert_fb = flag(v),
            "invert_lr" => self.invert_lr = flag(v),
            "minutes" => {
                let m: f64 = v.parse()?;
                if !(0.1..=1440.0).contains(&m) {
                    bail!("minutes must be 0.1..1440");
                }
                self.minutes = m;
            }
            "pack" => {
                let p: u8 = v.parse()?;
                if !(5..=100).contains(&p) {
                    bail!("pack must be 5..100");
                }
                self.pack = p;
            }
            "spot" => {
                let s = v.to_ascii_lowercase().replace(['-', '_'], " ");
                if !SPOTS.contains(&s.as_str()) {
                    bail!("spot must be one of {}", SPOTS.join(", "));
                }
                self.spot = s;
            }
            "dist" => {
                let d: f64 = v.parse()?;
                if !(0.0..=10.0).contains(&d) {
                    bail!("distance must be 1..10 (0 = the field's default)");
                }
                self.dist = d;
            }
            "kill" => {
                let list: Vec<String> =
                    v.split([',', ' ']).map(|s| s.trim().to_ascii_lowercase().replace([' ', '_', '-'], "")).filter(|s| !s.is_empty() && s != "none").collect();
                if let Some(bad) = list.iter().find(|m| !crate::kill::known(m)) {
                    bail!("unknown monster {bad}");
                }
                self.kill = list;
            }
            "collect" => {
                let list: Vec<String> = v.split([',', ' ']).map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty() && s != "none").collect();
                if let Some(bad) = list.iter().find(|m| !crate::collect::known(m)) {
                    bail!("unknown collect item {bad}");
                }
                self.collect = list;
            }
            "gumdrops" => {
                let v = v.trim().to_ascii_lowercase();
                if v != "off" {
                    let (slot, secs) = v.split_once(':').unwrap_or((v.as_str(), "10"));
                    let (slot, secs): (u32, u32) = (slot.parse()?, secs.parse()?);
                    if !(1..=7).contains(&slot) || !(3..=600).contains(&secs) {
                        bail!("gumdrops is off or SLOT:SECONDS (slot 1..7, 3..600 s)");
                    }
                }
                self.gumdrops = v;
            }
            "boosters" => {
                let mut keys = Vec::new();
                for key in v.split(',').map(str::trim).filter(|s| !s.is_empty() && *s != "none") {
                    if !crate::boost::BOOSTERS.contains(&key) { bail!("unknown booster {key} (blue, red, mountain)"); }
                    if !keys.iter().any(|k| k == key) { keys.push(key.to_string()); }
                }
                self.boosters = keys;
            }
            "booster_minutes" => {
                let m: f64 = v.parse()?;
                if !m.is_finite() || !(0.0..=60.0).contains(&m) { bail!("booster_minutes must be 0..60"); }
                self.booster_minutes = m;
            }
            "boost_chase" => self.boost_chase = match v { "1" | "true" => true, "0" | "false" => false, _ => bail!("boost_chase must be true or false") },
            "boost_fields" => {
                let fields: Vec<String> = v.split(',').map(str::trim).filter(|s| !s.is_empty() && *s != "none").map(String::from).collect();
                if let Some(bad) = fields.iter().find(|f| !FIELDS.contains(&f.as_str())) { bail!("unknown boost field {bad}"); }
                self.boost_fields = fields;
            }
            "tad_role" => {
                if !["off", "main", "follower"].contains(&v) { bail!("tad_role must be off, main or follower"); }
                self.tad_role = v.into();
            }
            "tad_source" => {
                let source: u32 = v.parse()?;
                if source > 32 { bail!("tad_source must be an instance number, or 0 (off)"); }
                if source != 0 && std::env::var("USER").is_ok_and(|u| u == format!("bss{source}")) { bail!("an alt cannot follow itself"); }
                self.tad_source = source;
            }
            "quests" => {
                let list: Vec<String> = v.split([',', ' ']).map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty() && s != "none").collect();
                if let Some(bad) = list.iter().find(|m| !crate::quest::known(m)) {
                    bail!("unknown quest giver {bad} (polar, black, brown, bucko, riley, honey)");
                }
                self.quests = list;
            }
            "planter_avoid" => {
                let list: Vec<String> =
                    v.split([',', ' ']).map(|s| s.trim().to_ascii_lowercase().replace(['_', '-'], "")).filter(|s| !s.is_empty() && s != "none").collect();
                if let Some(bad) = list.iter().find(|f| !FIELDS.contains(&f.as_str())) {
                    bail!("unknown field {bad}");
                }
                self.planter_avoid = list;
            }
            "planters_owned" => {
                let mut list = vec![];
                for p in v.split(',').map(str::trim).filter(|s| !s.is_empty() && *s != "none") {
                    list.push(crate::planter::canonical(p).ok_or_else(|| anyhow!("unknown planter {p}"))?.to_string());
                }
                self.planters_owned = list;
            }
            "planters" => {
                let mut list = vec![];
                for s in v.split(',').map(str::trim).filter(|s| !s.is_empty() && *s != "none") {
                    let (p, f) = s.split_once('@').ok_or_else(|| anyhow!("a planter slot is PLANTER@FIELD, not {s}"))?;
                    let p = crate::planter::canonical(p).ok_or_else(|| anyhow!("unknown planter {p}"))?;
                    let f = f.trim().to_ascii_lowercase().replace([' ', '_', '-'], "");
                    if !FIELDS.contains(&f.as_str()) {
                        bail!("unknown field {f}");
                    }
                    list.push(format!("{p}@{f}"));
                }
                if list.len() > 3 {
                    bail!("at most 3 planters");
                }
                self.planters = list;
            }
            "planter_harvest" => {
                let ok = v == "full" || v == "auto" || v.parse::<f64>().is_ok_and(|h| (0.5..=24.0).contains(&h));
                if !ok {
                    bail!("planter_harvest is full, auto or hours (0.5..24)");
                }
                self.planter_harvest = v.into();
            }
            "planter_mode" => {
                if v != "manual" && v != "auto" {
                    bail!("planter_mode is manual or auto");
                }
                self.planter_mode = v.into();
            }
            "nectars" => {
                let mut list = vec![];
                for s in v.split(',').map(str::trim).filter(|s| !s.is_empty() && *s != "none") {
                    let (nm, min) = s.split_once(':').unwrap_or((s, "0"));
                    let nm = nm.trim().to_ascii_lowercase();
                    if crate::auto::NECTARS.iter().all(|(n, _, _)| *n != nm) {
                        bail!("unknown nectar {nm}");
                    }
                    let min: f64 = min.trim().parse()?;
                    if !(0.0..=100.0).contains(&min) {
                        bail!("a nectar minimum is 0..100");
                    }
                    if list.iter().any(|l: &String| l.starts_with(&format!("{nm}:"))) {
                        bail!("{nm} is listed twice");
                    }
                    list.push(format!("{nm}:{min}"));
                }
                self.nectars = list;
            }
            "planter_fields" => {
                let list: Vec<String> =
                    v.split([',', ' ']).map(|s| s.trim().to_ascii_lowercase().replace(['_', '-'], "")).filter(|s| !s.is_empty() && s != "none").collect();
                if let Some(bad) = list.iter().find(|f| !FIELDS.contains(&f.as_str())) {
                    bail!("unknown field {bad}");
                }
                self.planter_fields = list;
            }
            "planter_max" => {
                let m: u32 = v.parse()?;
                if !(1..=3).contains(&m) {
                    bail!("planter_max is 1..3");
                }
                self.planter_max = m;
            }
            // only walking home is ported (Natro's other choice, reset, would throw the pollen away)
            "return" => {
                if v != "walk" {
                    bail!("return must be walk");
                }
            }
            _ => bail!("unknown setting {k}"),
        }
        Ok(())
    }

    /// One setting as text (the same form `apply` takes).
    pub fn get(&self, k: &str) -> String {
        match k {
            "auto_speed" => self.auto_speed.to_string(),
            "speed" => self.speed.to_string(),
            "slot" => self.slot.to_string(),
            "bees" => self.bees.to_string(),
            "method" => (if self.method == Method::Cannon { "cannon" } else { "walk" }).into(),
            "sprinkler" => self.sprinkler.clone(),
            "sprinkler_slot" => self.sprinkler_slot.to_string(),
            "field" => self.field.clone(),
            "pattern" => self.pattern.clone(),
            "size" => self.size.clone(),
            "width" => self.width.to_string(),
            "invert_fb" => self.invert_fb.to_string(),
            "invert_lr" => self.invert_lr.to_string(),
            "rotate" => self.rotate.clone(),
            "turns" => self.turns.to_string(),
            "minutes" => self.minutes.to_string(),
            "pack" => self.pack.to_string(),
            "spot" => self.spot.clone(),
            "dist" => self.dist.to_string(),
            "return" => "walk".into(),
            "kill" => self.kill.join(","),
            "collect" => self.collect.join(","),
            "quests" => self.quests.join(","),
            "gumdrops" => self.gumdrops.clone(),
            "boosters" => self.boosters.join(","),
            "booster_minutes" => self.booster_minutes.to_string(),
            "boost_chase" => self.boost_chase.to_string(),
            "boost_fields" => self.boost_fields.join(","),
            "tad_source" => self.tad_source.to_string(),
            "tad_role" => self.tad_role.clone(),
            "planter_avoid" => self.planter_avoid.join(","),
            "planters_owned" => self.planters_owned.join(","),
            "planters" => self.planters.join(","),
            "planter_harvest" => self.planter_harvest.clone(),
            "planter_mode" => self.planter_mode.clone(),
            "nectars" => self.nectars.join(","),
            "planter_fields" => self.planter_fields.join(","),
            "planter_max" => self.planter_max.to_string(),
            _ => String::new(),
        }
    }

    /// All settings as one JSON object of strings (for the hub).
    pub fn to_json(&self) -> String {
        let body: Vec<String> = CONF_KEYS.iter().map(|k| format!("{:?}:{:?}", k, self.get(k))).collect();
        format!("{{{}}}", body.join(","))
    }

    pub fn save(&self) -> Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text: String = CONF_KEYS.iter().map(|k| format!("{k}={}\n", self.get(k))).collect();
        std::fs::write(&self.path, text)?;
        Ok(())
    }
}

// ------------------------------------------------------------------ Natro's bitmaps

pub struct Assets {
    e_button: Template,
    makehoney: Template,
    collectpollen: Template,
    claimhive: Template,
    colhey: Template,
    redcannon: Template,
    toppollen: Template,
    /// the blue shift-lock button, bottom left, shown while shift lock is on
    shiftlock: Template,
    /// sprinkler notices (Natro's nm_JumpSprinkler): jumped too high / not high enough
    standing: Template,
    thisclose: Template,
    /// the Supreme Saturator's neon part (Natro's field drift compensation looks for it)
    saturator: Template,
    digits: Vec<Template>,
    oil: Template,
    smoothie: Template,
    bears: Vec<Template>,
    bear_masks: Vec<Template>,
    melody: Template,
    haste_plus: Template,
    /// Whole-label references captured on our own client (`bssctl learn`), for the E-press gate.
    label_make_honey: Mask,
    label_claim_hive: Mask,
    label_trade: Mask,
    /// optional until it has been captured (`bssctl learn red_cannon DIR` at the cannon)
    label_red_cannon: Option<Mask>,
}

impl Assets {
    /// Diagnostic only: search Natro's bear signatures over the entire buff icon height,
    /// to distinguish an incorrect vertical search band from genuinely changed pictures.
    pub fn bear_candidates(&self,f:&Frame,w:i32,off_y:i32)->Vec<serde_json::Value> {
        let mut found:Vec<_>=["Brown","Black","Panda","Polar","Gummy","Science","Mother"].iter().zip(&self.bears).filter_map(|(name,t)| {
            search::find(f,t,Some((0,off_y+30,w,60)),8).map(|(x,y)|serde_json::json!({"variant":name,"x":x,"y":y,"width":t.w}))
        }).collect();
        if let Some((x,y))=captured_bear(f,&self.bear_masks,w,off_y) {found.push(serde_json::json!({"variant":"Panda (captured)","x":x,"y":y,"width":28}));}
        found
    }
    pub fn dir() -> PathBuf {
        std::env::var_os("BSS_ASSETS").map(PathBuf::from).unwrap_or_else(|| "/usr/local/share/bss/natro-png".into())
    }

    pub fn load(dir: &Path) -> Result<Assets> {
        let t = |rel: &str| Template::load_png(dir.join(rel)).with_context(|| format!("loading {}", dir.join(rel).display()));
        // label masks live next to the Natro bitmaps: <dir>/../masks/NAME.mask
        let masks = dir.parent().unwrap_or(dir).join("masks");
        let m = |name: &str| -> Result<Mask> {
            let p = masks.join(format!("{name}.mask"));
            let text = std::fs::read_to_string(&p).with_context(|| format!("loading {}", p.display()))?;
            let (x, y, w, h) = hud::LABEL_RECT;
            Ok(Mask::from_string_bits(x, y, w, h, 2, &text))
        };
        Ok(Assets {
            label_make_honey: m("make_honey")?,
            label_claim_hive: m("claim_hive")?,
            label_trade: m("trade")?,
            label_red_cannon: m("red_cannon").ok(),
            e_button: t("general/e_button.png")?,
            makehoney: t("convert/makehoney.png")?,
            collectpollen: t("convert/collectpollen.png")?,
            claimhive: t("reconnect/claimhive.png")?,
            colhey: t("general/colhey.png")?,
            redcannon: t("general/redcannon.png")?,
            toppollen: t("offset/toppollen.png")?,
            shiftlock: t("general/shiftlock.png")?,
            standing: t("sprinkler/standing.png")?,
            thisclose: t("sprinkler/thisclose.png")?,
            saturator: t("fdc/saturator.png")?,
            digits: (0..10).map(|d| t(&format!("walk/buff_characters-{d}.png"))).collect::<Result<_>>()?,
            oil: t("walk/pBMOil.png")?,
            smoothie: t("walk/pBMSmoothie.png")?,
            bears: ["Brown", "Black", "Panda", "Polar", "Gummy", "Science", "Mother"]
                .iter()
                .map(|b| t(&format!("walk/pBMBear{b}.png")))
                .collect::<Result<_>>()?,
            bear_masks: {
                let path=dir.parent().unwrap_or(dir).join("speed/bear-panda.png");
                if path.exists() {vec![bear_mask(&Template::load_png(path)?)]} else {vec![]}
            },
            melody: Template::solid(3, 2, [0x24, 0x24, 0x24]),
            haste_plus: Template::solid(20, 1, [0xED, 0xDB, 0x4C]),
        })
    }
}

// ------------------------------------------------------------------ what is on screen

/// What the "E" prompt says, read by comparing its WHOLE label with references captured on our
/// own client. Natro's bitmaps are a few letter strokes each; that is enough to know where we
/// are, but not to press E on: next to another player the same box says "Send Trade Request to
/// <name>", and E there opens a trade with them.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Label {
    /// No E prompt on screen.
    #[default]
    None,
    MakeHoney,
    ClaimHive,
    /// "Send Trade Request to <name>": shown on another player's hive pad. Never press E on it.
    Trade,
    /// The red cannon's prompt (whole label captured on our client, `masks/red_cannon.mask`).
    RedCannon,
    /// An E prompt whose label is none of the above (a portal, a cannon, a shop...).
    Unknown,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct Prompts {
    pub e: bool,
    pub make_honey: bool,
    pub collect_pollen: bool,
    pub claim_hive: bool,
    pub red_cannon: bool,
    pub banner_hive: bool,
    /// The blue hint box with no key box ("To Make Honey, Collect Pollen From Flower Fields").
    pub banner_box: bool,
    pub label: Label,
}

impl Prompts {
    /// Natro's `atHive()` or `nm_ConfirmAtHive()`: standing on our own hive pad. Stricter than
    /// Natro: the hint texts only count while no E prompt is up (so never inside a trade prompt's
    /// label), and "Make Honey" must be the whole label.
    /// (`banner_box` is not used here: the hint box is see-through, and on an account with a long
    /// buff row the icons behind it change its colour.)
    pub fn at_hive(&self) -> bool {
        (self.label == Label::None && (self.banner_hive || self.collect_pollen)) || self.label == Label::MakeHoney
    }
}

/// Share of the text pixels two labels have in common (1.0 = the same text). Background samples
/// are left out, so two different short labels do not look alike just for being mostly empty.
fn ink_overlap(a: &[bool], b: &[bool]) -> f32 {
    if a.len() != b.len() {
        return 0.0;
    }
    let (mut both, mut either) = (0u32, 0u32);
    for (x, y) in a.iter().zip(b) {
        both += (*x && *y) as u32;
        either += (*x || *y) as u32;
    }
    if either < 40 {
        0.0
    } else {
        both as f32 / either as f32
    }
}

fn label_overlap(a: &Mask, b: &Mask) -> f32 {
    ink_overlap(&a.bits, &b.bits)
}

/// The same over the label's first line only. The trade prompt has two lines, "Send Trade
/// Request to" and then a player name, and only the first is the same for everyone.
fn first_line_overlap(a: &Mask, b: &Mask) -> f32 {
    let cols = ((a.w + a.step - 1) / a.step) as usize;
    let rows = ((a.h + a.step - 1) / a.step) as usize / 2;
    let n = (rows * cols).min(a.bits.len()).min(b.bits.len());
    ink_overlap(&a.bits[..n], &b.bits[..n])
}

#[derive(Debug, Default, Clone, Copy, PartialEq, serde::Serialize)]
pub struct Buffs {
    /// Haste stacks (0 = none, 1..=10).
    pub haste: u32,
    pub coconut_haste: bool,
    pub haste_plus: bool,
    pub oil: bool,
    pub smoothie: bool,
    pub bear: bool,
}

/// Natro's reading of the Movespeed stat: an integer base times the Hasty Guard (x1.1) and
/// Gifted Hasty Bee (x1.15) bonuses.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct BaseSpeed {
    pub base: f64,
    pub hasty_guard: bool,
    pub gifted_hasty: bool,
}

impl BaseSpeed {
    pub fn from_stat(ms: f64) -> BaseSpeed {
        // The game's stats list shows two decimals (29 x 1.265 = 36.685 reads "36.68"), so a whole
        // base times a bonus counts as a match when it is within that rounding.
        let multiple = |k: f64| ((ms / k).round() * k - ms).abs() < 0.0051;
        let both = multiple(1.265);
        let hasty_guard = both || multiple(1.1);
        let gifted_hasty = both || multiple(1.15);
        let div = if both {
            1.265
        } else if hasty_guard {
            1.1
        } else if gifted_hasty {
            1.15
        } else {
            1.0
        };
        // Natro rounds the base to a whole number; keep a measured (non-integer) speed as it is.
        let base = ms / div;
        let base = if div > 1.0 || (base - base.round()).abs() < 0.05 { base.round() } else { base };
        BaseSpeed { base, hasty_guard, gifted_hasty }
    }

    /// Natro's movespeed formula (lib/Walk.ahk).
    pub fn with(&self, b: &Buffs) -> f64 {
        (self.base + if b.coconut_haste { 10.0 } else { 0.0 } + if b.bear { 4.0 } else { 0.0 })
            * if self.hasty_guard { 1.1 } else { 1.0 }
            * if self.gifted_hasty { 1.15 } else { 1.0 }
            * (1.0 + b.haste as f64 * 0.1)
            * if b.haste_plus { 2.0 } else { 1.0 }
            * if b.oil { 1.2 } else { 1.0 }
            * if b.smoothie { 1.25 } else { 1.0 }
    }
}

/// Tidy a measured speed: a whole number when one is within 0.5%, else two decimals. (The stat the
/// game shows can be any of base x 1.1 / 1.15 / 1.265 too, and those lie too close together for a
/// measurement to pick between; type the game's own number with `nav set speed=` when it is known.)
pub fn snap_speed(measured: f64) -> f64 {
    let whole = measured.round();
    if (whole - measured).abs() <= 0.005 * measured {
        whole
    } else {
        (measured * 100.0).round() / 100.0
    }
}

/// Use the integer base and permanent multipliers supported by Natro's DetectMovespeed.
/// Nearby ambiguous stats (e.g. 31.9 vs 32) must not be rounded blindly to an integer.
fn auto_snap_speed(measured:f64)->Result<f64> {
    if !measured.is_finite() || !(10.0..=90.0).contains(&measured) {bail!("Speed measurement outside supported range");}
    let mut values=vec![];
    for base in 10..=70 {for factor in [1.0,1.1,1.15,1.265] {values.push((base as f64*factor*100.0).round()/100.0);}}
    values.sort_by(|a,b|a.partial_cmp(b).unwrap());values.dedup_by(|a,b|(*a-*b).abs()<0.001);
    values.sort_by(|a,b|(a-measured).abs().partial_cmp(&(b-measured).abs()).unwrap());
    let first=(values[0]-measured).abs();let second=(values[1]-measured).abs();
    if first>measured*0.004 || second-first<measured*0.001 {bail!("Measured speed is ambiguous; enter the unbuffed Character Stats value manually");}
    Ok(values[0])
}

/// Least-squares slope of the second value against the first.
fn slope(pts: &[(f64, f64)]) -> Option<f64> {
    if pts.len() < 2 {
        return None;
    }
    let n = pts.len() as f64;
    let (mx, my) = (pts.iter().map(|p| p.0).sum::<f64>() / n, pts.iter().map(|p| p.1).sum::<f64>() / n);
    let den: f64 = pts.iter().map(|p| (p.0 - mx).powi(2)).sum();
    if den == 0.0 {
        return None;
    }
    Some(pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>() / den)
}

/// Read the buff row. `f` must cover the strip `(0, off_y + 48, w, 30)` (Natro's `DetectMovespeed`).
pub fn read_buffs(f: &Frame, a: &Assets, w: i32, off_y: i32) -> Buffs {
    let y0 = off_y + 48;
    let strip = |x1: i32, y1: i32, x2: i32, y2: i32| -> Option<Region> { Some((x1, y0 + y1, (x2 - x1).max(0), (y2 - y1).max(0))) };
    // Leftmost (then lowest) 10x1 run of exactly #F0F0F0 from strip row 14 down: the bottom of a
    // haste-style icon. Natro's SearchDirection 6.
    let haste_run = |x_from: i32| -> Option<(i32, i32)> {
        for sx in x_from.max(0)..=(w - 10) {
            for sy in (14..30).rev() {
                if (0..10).all(|k| f.rgb(sx + k, y0 + sy) == Some([0xF0, 0xF0, 0xF0])) {
                    return Some((sx, sy));
                }
            }
        }
        None
    };
    let mut b = Buffs::default();
    let (mut x, mut count, mut first) = (0, 0u32, None);
    for _ in 0..3 {
        // melody, haste, coconut haste all carry this light bar
        let Some((hx, hy)) = haste_run(x) else { break };
        // Not on Natro's list: ignore runs that are not at an icon's bottom edge (icons are ~38 px,
        // so the run sits near strip row 26). Keeps stray world pixels from reading as haste.
        if !(22..=29).contains(&hy) {
            x = hx + 10;
            continue;
        }
        let melody = search::find(f, &a.melody, strip(hx + 2, 0, hx + (2 * hy - 24).max(16), hy), 12).is_some();
        if !melody {
            count += 1;
            if first.is_none() {
                first = Some((hx, hy));
            }
        }
        x = hx + 2 * hy - 14;
    }
    b.coconut_haste = count == 2;
    if let Some((x1, y1)) = first {
        b.haste = 1;
        let r = strip(x1 + 2 * y1 - 44, (y1 - 18).max(0), x1 + 2 * y1 - 14, y1 - 1);
        for d in (1..=9).rev() {
            if search::find(f, &a.digits[d], r, 0).is_some() {
                b.haste = if d == 1 { 10 } else { d as u32 };
                break;
            }
        }
    }
    let row = strip(0, 25, w, 27);
    b.haste_plus = search::find(f, &a.haste_plus, row, 0).is_some();
    b.oil = search::find(f, &a.oil, row, 4).is_some();
    b.smoothie = search::find(f, &a.smoothie, row, 4).is_some();
    b.bear = a.bears.iter().any(|t| search::find(f, t, row, 8).is_some()) || captured_bear(f,&a.bear_masks,w,off_y).is_some();
    b
}

/// Our captured Panda icon is translucent; copied RGB scanlines miss it as the world behind
/// it changes. Use the same white threshold as our learned prompt masks (200). Keep only
/// flat 3x3 interiors so anti-aliased edges are don't-care, rather than tuning colour tolerance.
fn bear_mask(t:&Template)->Template {
    search::binary_core(t,|c|c.iter().all(|v|*v>=200))
}

fn captured_bear(f:&Frame,refs:&[Template],w:i32,off_y:i32)->Option<(i32,i32)> {
    if refs.is_empty() {return None;}
    let binary=search::binary_region(f,(0,off_y+30,w,60),|c|c.iter().all(|v|*v>=200))?;
    refs.iter().find_map(|t|search::find(&binary,t,None,0))
}

/// A covered buff bar cannot establish that speed buffs are absent. Our client's large
/// Make Honey prompt hides these icons, just as it hides nectar readings.
pub fn speed_bar_clear(f:&Frame)->bool {
    hud::in_bss(f) && hud::read_top(f).is_some_and(|t|!t.prompt && !t.banner)
}

// ------------------------------------------------------------------ the navigator

/// One driver per alt at a time: two programs pressing keys in the same game ruin each other's
/// walk. The lock is a pid file in the alt's runtime dir; a dead owner's lock is taken over.
pub struct NavLock(PathBuf);

impl NavLock {
    pub fn take() -> Result<NavLock> {
        let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
        let path = PathBuf::from(dir).join("bssctl-nav.lock");
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(pid) = text.trim().parse::<u32>() {
                if pid != std::process::id() && Path::new(&format!("/proc/{pid}")).exists() {
                    bail!("another bssctl nav (pid {pid}) is already driving this alt; wait for it or stop it");
                }
            }
        }
        std::fs::write(&path, std::process::id().to_string())?;
        Ok(NavLock(path))
    }
}

impl Drop for NavLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub struct Nav {
    _lock: NavLock,
    pub s: Session,
    pub a: Assets,
    pub w: i32,
    pub h: i32,
    pub off_y: i32,
    pub cfg: AltConf,
    pub key_delay: u64,
    pub last_buffs: Buffs,
    pub log: bool,
}

impl Nav {
    pub fn new(cfg: AltConf) -> Result<Nav> {
        let lock = NavLock::take()?;
        let a = Assets::load(&Assets::dir())?;
        let mut s = Session::connect()?;
        let settle: u64 = std::env::var("BSS_SETTLE_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(1500);
        s.attach_devices(Duration::from_millis(settle))?;
        let (w, h) = s.output_size().unwrap_or((1280, 720));
        let mut n = Nav { _lock: lock, s, a, w, h, off_y: 22, cfg, key_delay: 0, last_buffs: Buffs::default(), log: true };
        if let Some(off) = n.find_offset()? {
            // 22 on today's client; anything far from that is a false match on some other screen
            if (10..=40).contains(&off) {
                n.off_y = off;
            }
        }
        Ok(n)
    }

    pub(crate) fn say(&self, msg: impl AsRef<str>) {
        if self.log {
            println!("{}", msg.as_ref());
        }
    }

    /// Natro's `GetYOffset`: the top bar's "Pollen" label sits 14 px below the offset.
    pub fn find_offset(&mut self) -> Result<Option<i32>> {
        let f = self.s.capture(Some((self.w / 2, 0, 60, 100)))?;
        // The needle is the label's dark text on a transparent background, so a plain dark patch of
        // the 3D world matches it too. Natro's `toppollenfill` test throws those out.
        let fill = Template::solid(41, 10, [0x12, 0x15, 0x17]);
        for (x, y) in search::find_all(&f, &self.a.toppollen, None, 20, 0) {
            if y >= 14 && search::find(&f, &fill, Some((x, y, 41, 10)), 20).is_none() {
                return Ok(Some(y - 14));
            }
        }
        Ok(None)
    }

    /// Is Bee Swarm's top bar showing at full brightness? False on a loading screen, under the
    /// Roblox menu, behind a disconnect dialog and behind the tutorial popup (all of them dim it).
    pub fn in_game(&mut self) -> Result<bool> {
        let f = self.s.capture(Some(hud::TOP))?;
        Ok(hud::in_bss(&f))
    }

    /// New accounts get a "Tutorial: Welcome!" popup on every join. Close it if it is up.
    pub fn close_tutorial(&mut self) -> Result<bool> {
        let f = self.s.capture(Some((380, 140, 300, 40)))?;
        let red_x = f.rgb(420, 160).is_some_and(|c| near(c, [0xC9, 0x27, 0x1C], 24));
        let title = f.rgb(640, 160).is_some_and(|c| near(c, [0x28, 0x68, 0xCC], 24));
        if red_x && title {
            self.s.click(393, 158)?;
            sleep_ms(800);
            return Ok(true);
        }
        Ok(false)
    }

    /// After a join: wait for the game, close the tutorial popup, claim a hive (Natro's reconnect tail).
    pub fn arrive(&mut self, preferred: Option<u32>) -> Result<u32> {
        self.wait_in_game(120)?;
        if self.cfg.auto_speed && !self.cfg.speed_ready() {
            crate::farm::status("Setup: reading Movespeed from Character Stats before claiming hive");
            self.require_no_speed_buffs()?;
            let speed=crate::stats::read(self)?;
            self.require_no_speed_buffs()?;
            self.cfg.speed=speed;
            self.cfg.save()?;
            self.reset()?;
            if !self.detect_spawn()? { bail!("Cannot return to spawn after speed setup"); }
            std::fs::write(AltConf::file().with_file_name("speed-auto.json"),serde_json::to_vec(&serde_json::json!({"speed":speed,"method":"character_stats_ocr","measured_at":crate::kill::unix_now()}))?)?;
            crate::farm::status(format!("Setup: Character Stats Movespeed {speed} verified; claiming hive"));
        }
        self.claim_hive(preferred)
    }

    fn require_no_speed_buffs(&mut self)->Result<()> {
        // Right after a join the bar can be covered for a moment: in the tester VM (2026-11-22)
        // three setups failed 1 s after "in game" while the same bar read clear later. So wait up
        // to 20 s for three clear samples in a row; if it stays covered, keep the frame and say why.
        let t0=Instant::now();
        let mut clear=0;
        while clear<3 {
            let f=self.s.capture(Some((0,20,self.w,120)))?;
            if !speed_bar_clear(&f) {
                clear=0;
                if t0.elapsed()>Duration::from_secs(20) {
                    let why=if !hud::in_bss(&f) {"Bee Swarm's Honey/Pollen bar not visible"} else {match hud::read_top(&f) {
                        Some(t) if t.prompt => "an E prompt over the bar",
                        Some(t) if t.banner => "a banner over the bar",
                        _ => "top bar unreadable",
                    }};
                    let png=AltConf::file().with_file_name("speed-gate.png");
                    let kept=f.save_png(&png).map(|_|format!("; frame kept in {}",png.display())).unwrap_or_default();
                    bail!("The buff bar is covered or the game is not visible ({why}{kept}); cannot verify unbuffed speed");
                }
                sleep_ms(700);
                continue;
            }
            if read_buffs(&f,&self.a,self.w,self.off_y)!=Buffs::default() {bail!("Speed buffs are active; wait for them to expire before automatic setup");}
            clear+=1;
            sleep_ms(500);
        }
        if t0.elapsed()>Duration::from_secs(3) {self.say(format!("  buff bar clear after {:.0}s",t0.elapsed().as_secs_f64()));}
        Ok(())
    }

    /// Wait for Bee Swarm's top bar, keeping the pointer moving the whole time.
    ///
    /// The moving pointer matters on Cordial: until the client has seen a mouse move it does not
    /// report one, and Bee Swarm's control script then starts down a touch-screen path, throws
    /// (`MasterControl:121: attempt to index nil with 'Current'`) and the game sits on its own
    /// "Loading" screen for good. Measured 2026-11-13: stuck 6 of 6 without motion, in game in
    /// 15-18 s with it.
    pub fn wait_in_game(&mut self, max_secs: u64) -> Result<()> {
        let t0 = Instant::now();
        let mut i = 0u32;
        while !self.in_game()? {
            i += 1;
            let (dx, dy) = if i % 2 == 0 { (-60, 0) } else { (60, 24) };
            self.s.move_to((self.w / 2 + dx) as u32, (self.h / 2 + 40 + dy) as u32)?;
            if self.close_tutorial()? {
                self.say("  closed the tutorial popup");
            }
            if t0.elapsed() > Duration::from_secs(max_secs) {
                bail!("Bee Swarm's top bar did not appear within {max_secs} s of joining");
            }
            sleep_ms(700);
        }
        // A new arrival ignores input for a moment (one early hive detection was wrong, and the
        // walk that followed did not happen).
        sleep_ms(4000);
        // Nav can be created while Cordial is still on its launcher/loading screen.
        // Natro's GetYOffset belongs to the actual game HUD, not that earlier screen.
        if let Some(offset)=self.find_offset()? {
            if (10..=40).contains(&offset) {
                self.say(format!("  game HUD offset {} -> {offset}",self.off_y));
                self.off_y=offset;
            }
        }
        self.close_tutorial()?;
        self.say(format!("  in game after {:.0}s", t0.elapsed().as_secs_f64()));
        Ok(())
    }

    /// Swing the tool for `secs` and print what the buff row reads once a second (for checking
    /// the movespeed correction against a screenshot).
    pub fn gather_watch(&mut self, secs: u64) -> Result<()> {
        let (x, y) = self.gather_point();
        self.s.move_to(x, y)?;
        self.s.button(keys::BTN_LEFT, true)?;
        let base = BaseSpeed::from_stat(self.cfg.speed);
        // BSS_WATCH_DIR: also save the buff row as a picture each time the reading changes
        let dir = std::env::var("BSS_WATCH_DIR").ok();
        let mut last = None;
        for s in 0..secs {
            let f = self.s.capture(Some((0, self.off_y + 30, self.w, 50)))?;
            let b = read_buffs(&f, &self.a, self.w, self.off_y);
            if last != Some(b) {
                println!("t={s:>3}s speed={:.2} {b:?}", base.with(&b));
                if let Some(d) = &dir {
                    f.save_png(&format!("{d}/watch-{s:03}.png"))?;
                }
                last = Some(b);
            }
            sleep_ms(1000);
        }
        self.s.button(keys::BTN_LEFT, false)?;
        println!("backpack={:?}", self.backpack()?);
        Ok(())
    }

    // ---- input helpers

    pub fn tap_ms(&mut self, key: &str, ms: u64) -> Result<()> {
        self.s.tap(code(key)?, Duration::from_millis(ms))
    }

    pub fn tap(&mut self, key: &str) -> Result<()> {
        self.tap_ms(key, 60)
    }

    pub fn taps(&mut self, key: &str, n: u32) -> Result<()> {
        for _ in 0..n {
            self.tap(key)?;
            sleep_ms(45 + self.key_delay);
        }
        Ok(())
    }

    pub(crate) fn keys_down(&mut self, keys: &[&str], down: bool) -> Result<()> {
        let codes = keys.iter().map(|k| code(k)).collect::<Result<Vec<_>>>()?;
        if down {
            for c in codes {
                self.s.key(c, true)?;
            }
        } else {
            for c in codes.into_iter().rev() {
                self.s.key(c, false)?;
            }
        }
        Ok(())
    }

    pub fn hold_secs(&mut self, keys: &[&str], secs: f64) -> Result<()> {
        self.keys_down(keys, true)?;
        std::thread::sleep(Duration::from_secs_f64(secs));
        self.keys_down(keys, false)
    }

    // ---- reading the screen

    pub fn prompts(&mut self) -> Result<Prompts> {
        let x = self.w / 2 - 200;
        let f = self.s.capture(Some((x, self.off_y, 400, 160)))?;
        let top = Some((x, self.off_y, 400, 125));
        let ebox = Some((x, self.off_y + 36, 400, 120));
        let banner = Some((self.w / 2 - 150, self.off_y + 40, 350, 60));
        // the box itself (key box or plain hint box), then the whole label against our references
        let top_bar = hud::read_top(&f);
        let key_box = top_bar.as_ref().is_some_and(|t| t.prompt);
        let label = if !key_box {
            Label::None
        } else {
            match hud::label_mask(&f) {
                Some(m) if label_overlap(&m, &self.a.label_make_honey) >= 0.8 => Label::MakeHoney,
                Some(m) if label_overlap(&m, &self.a.label_claim_hive) >= 0.8 => Label::ClaimHive,
                Some(m) if first_line_overlap(&m, &self.a.label_trade) >= 0.8 => Label::Trade,
                Some(m) if self.a.label_red_cannon.as_ref().is_some_and(|r| label_overlap(&m, r) >= 0.8) => Label::RedCannon,
                _ => Label::Unknown,
            }
        };
        Ok(Prompts {
            banner_box: top_bar.as_ref().is_some_and(|t| t.banner),
            label,
            e: search::find(&f, &self.a.e_button, ebox, 2).is_some(),
            make_honey: search::find(&f, &self.a.makehoney, top, 2).is_some(),
            collect_pollen: search::find(&f, &self.a.collectpollen, top, 2).is_some(),
            claim_hive: search::find(&f, &self.a.claimhive, top, 2).is_some(),
            red_cannon: search::find(&f, &self.a.redcannon, top, 2).is_some(),
            banner_hive: search::find(&f, &self.a.colhey, banner, 5).is_some(),
        })
    }

    /// Does the E prompt's whole label match the reference `masks/NAME.mask` (captured on our
    /// client with `bssctl learn NAME DIR`)? False when there is no prompt or no reference.
    pub fn label_is(&mut self, name: &str) -> Result<bool> {
        let p = Assets::dir().parent().unwrap_or(Path::new("/")).join("masks").join(format!("{name}.mask"));
        let Ok(text) = std::fs::read_to_string(&p) else { return Ok(false) };
        let (x, y, w, h) = hud::LABEL_RECT;
        let reference = Mask::from_string_bits(x, y, w, h, 2, &text);
        let f = self.s.capture(Some((self.w / 2 - 200, self.off_y, 400, 160)))?;
        let key_box = hud::read_top(&f).is_some_and(|t| t.prompt);
        Ok(key_box && hud::label_mask(&f).is_some_and(|m| label_overlap(&m, &reference) >= 0.8))
    }

    /// Is the prompt this planter's ("Harvest the <Name> Planter ...")? The planter prompts are
    /// close to each other (Candy and Tacky: 0.861 on the whole label, 0.706 on the first line;
    /// 2026-11-14), so: the score (best of whole label and first line) against this planter's
    /// reference is at least 0.9 and beats every other planter's by 0.05. The first line counts
    /// on its own so that a full-grown planter, whose second line no longer says "(It's still
    /// growing)", is still recognised.
    pub fn planter_label(&mut self, planter: &str) -> Result<bool> {
        let dir = Assets::dir().parent().unwrap_or(Path::new("/")).join("masks");
        let f = self.s.capture(Some((self.w / 2 - 200, self.off_y, 400, 160)))?;
        if !hud::read_top(&f).is_some_and(|t| t.prompt) {
            return Ok(false);
        }
        let Some(m) = hud::label_mask(&f) else { return Ok(false) };
        let (x, y, w, h) = hud::LABEL_RECT;
        let (mut mine, mut best_other) = (None, 0f32);
        for e in std::fs::read_dir(dir)?.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let Some(p) = name.strip_prefix("planter_").and_then(|n| n.strip_suffix(".mask")) else { continue };
            let Ok(text) = std::fs::read_to_string(e.path()) else { continue };
            let r = Mask::from_string_bits(x, y, w, h, 2, &text);
            let s = label_overlap(&m, &r).max(first_line_overlap(&m, &r));
            if p == planter {
                mine = Some(s);
            } else {
                best_other = best_other.max(s);
            }
        }
        Ok(mine.is_some_and(|s| s >= 0.9 && s >= best_other + 0.05))
    }

    /// How well the current prompt's label matches every saved reference (`masks/*.mask`).
    pub fn label_scores(&mut self) -> Result<Vec<(String, f32)>> {
        let dir = Assets::dir().parent().unwrap_or(Path::new("/")).join("masks");
        let f = self.s.capture(Some((self.w / 2 - 200, self.off_y, 400, 160)))?;
        let Some(m) = hud::label_mask(&f) else { return Ok(vec![]) };
        let (x, y, w, h) = hud::LABEL_RECT;
        let mut out = vec![];
        for e in std::fs::read_dir(dir)?.flatten() {
            let name = e.file_name().to_string_lossy().trim_end_matches(".mask").to_string();
            if let Ok(text) = std::fs::read_to_string(e.path()) {
                out.push((name, label_overlap(&m, &Mask::from_string_bits(x, y, w, h, 2, &text))));
            }
        }
        out.sort_by(|a, b| b.1.total_cmp(&a.1));
        Ok(out)
    }

    pub fn buffs(&mut self) -> Result<Buffs> {
        let f = self.s.capture(Some((0, self.off_y + 30, self.w, 60)))?;
        let b = read_buffs(&f, &self.a, self.w, self.off_y);
        self.last_buffs = b;
        Ok(b)
    }

    /// Current move speed in studs per second (Natro's `DetectMovespeed`).
    pub fn movespeed(&mut self) -> Result<f64> {
        let b = self.buffs()?;
        Ok(BaseSpeed::from_stat(self.cfg.speed).with(&b))
    }

    pub fn backpack(&mut self) -> Result<Option<u8>> {
        let f = self.s.capture(Some(hud::TOP))?;
        Ok(hud::read_top(&f).and_then(|t| t.backpack))
    }

    /// Is the hive wall filling the top quarter of the screen? (Natro's "spawn" colours are the
    /// honeycomb's.) True from the spawn pad and from a hive pad when the camera faces the hives.
    pub fn facing_hives(&mut self) -> Result<bool> {
        let r = natro::top_quarter(self.w, self.h);
        let f = self.s.capture(Some(r))?;
        Ok(natro::best_blocks(&f, r, &natro::SPAWN_COLORS, 5).1 >= natro::sconf(self.w))
    }

    // ---- walking with movespeed correction

    /// Natro's `Walk(n)`: with the keys already down, wait until `tiles` tiles have been covered
    /// at the live move speed (re-read from the buff row all the time).
    pub fn walk_wait(&mut self, tiles: f64, t0: Instant) -> Result<()> {
        self.walk_wait_check(tiles,t0,None).map(|_|())
    }

    fn walk_wait_check(&mut self, tiles:f64,t0:Instant,search:Option<Instant>)->Result<bool> {
        let target = tiles * TILE;
        let base = BaseSpeed::from_stat(self.cfg.speed);
        let mut v_prev = base.with(&self.last_buffs);
        let mut t_prev = t0;
        let mut d = 0.125; // Natro starts with freq//8
        loop {
            if let Some(limit)=search {
                if self.prompts()?.e {return Ok(true);}
                if Instant::now()>=limit {return Ok(false);}
            }
            let left = (target - d) / v_prev;
            if left <= 0.0 {
                break;
            }
            if left < 0.045 {
                std::thread::sleep(Duration::from_secs_f64(left));
                break;
            }
            let v = base.with(&self.buffs()?);
            let now = Instant::now();
            d += (v_prev + v) / 2.0 * (now - t_prev).as_secs_f64();
            t_prev = now;
            v_prev = v;
        }
        Ok(false)
    }

    pub fn walk_find_e(&mut self,tiles:f64,limit:Instant)->Result<bool> {
        self.keys_down(&["w"],true)?;
        let r=self.walk_wait_check(tiles,Instant::now(),Some(limit));
        self.keys_down(&["w"],false)?;r
    }

    /// Natro's `nm_Walk(tiles, key1, key2)`.
    pub fn walk(&mut self, tiles: f64, keys: &[&str]) -> Result<()> {
        if tiles <= 0.0 {
            return Ok(());
        }
        self.keys_down(keys, true)?;
        let r = self.walk_wait(tiles, Instant::now());
        self.keys_down(keys, false)?;
        r
    }

    // ---- shift lock

    /// Is shift lock on? Natro's `nm_setShiftLock` looks for the blue shift-lock button in the
    /// bottom-left 50x50 corner (on our client: at (15,678) when on, absent when off; 2026-11-14).
    pub fn shift_lock(&mut self) -> Result<bool> {
        let r = (5, self.h - 54, 50, 50);
        let f = self.s.capture(Some(r))?;
        Ok(search::find(&f, &self.a.shiftlock, Some(r), 2).is_some())
    }

    /// Natro's `nm_setShiftLock(0)`: if shift lock is on, press Left Shift once to turn it off.
    /// Returns whether it was on. (A person pressing Shift in the viewer turns it on, and every
    /// path and pattern then goes wrong.)
    pub fn shift_lock_off(&mut self) -> Result<bool> {
        if !self.shift_lock()? {
            return Ok(false);
        }
        self.tap("shift")?;
        sleep_ms(300);
        if self.shift_lock()? {
            self.say("  shift lock still on after Left Shift");
        } else {
            self.say("  shift lock was on; turned it off");
        }
        Ok(true)
    }

    // ---- sprinklers

    /// Is a Supreme Saturator in view? Natro's `nm_LocateSprinkler` search: the neon bitmap below
    /// the top bar, variation 50. (Used as evidence that the saturator went down, not to steer.)
    pub fn saturator_visible(&mut self) -> Result<bool> {
        let r = (0, self.off_y + 75, self.w, self.h - self.off_y - 75);
        let f = self.s.capture(Some(r))?;
        Ok(search::find(&f, &self.a.saturator, Some(r), 50).is_some())
    }

    /// Natro's `nm_JumpSprinkler`: jump, press the sprinkler key in the air, and read the notice
    /// area (bottom right) to tune the jump for the next one: "standing" = jumped too high,
    /// "thisclose" = not high enough. Up to 3 tries. `delay` is Natro's static JumpDelay (ms).
    pub fn jump_sprinkler(&mut self, key: &str, delay: &mut u64) -> Result<bool> {
        let r = (self.w - 356, self.h - 326, 340, 300);
        for _ in 0..3 {
            self.keys_down(&["space"], true)?;
            sleep_ms(*delay);
            self.tap(key)?;
            self.keys_down(&["space"], false)?;
            sleep_ms(500);
            let f = self.s.capture(Some(r))?;
            let ok = if search::find(&f, &self.a.standing, Some(r), 20).is_some() {
                *delay = delay.saturating_sub(50).max(100);
                false
            } else if search::find(&f, &self.a.thisclose, Some(r), 20).is_some() {
                *delay = (*delay + 50).min(500);
                false
            } else {
                true
            };
            sleep_ms(600u64.saturating_sub(*delay));
            if ok {
                return Ok(true);
            }
        }
        Ok(false)
    }

    // ---- reset, spawn and hive

    /// Natro's `nm_OpenMenu()` with no tab, which `nm_Reset` runs first: close any open game menu
    /// (items, quest log, bees, badges, settings, shop). Each menu's title picture in the strip under
    /// the menu row; click its icon until the title is gone. 2026-12-02: a planter step that failed
    /// halfway left alt 4's item menu open (a Ticket Voucher's panel) through resets and trips.
    pub fn close_menus(&mut self) -> Result<()> {
        const MENUS: [(&str, u32); 6] = [("itemmenu", 30), ("questlog", 85), ("beemenu", 140), ("badgelist", 195), ("settingsmenu", 250), ("shopmenu", 305)];
        let r = (0, self.off_y + 72, 350, 80);
        for (name, x) in MENUS {
            let t = Template::load_png(Assets::dir().join(format!("general/{name}.png")))?;
            for _ in 0..10 {
                let f = self.s.capture(Some(r))?;
                if search::find(&f, &t, Some(r), 2).is_none() {
                    break;
                }
                self.s.click(x, (self.off_y + 120) as u32)?;
                self.s.move_to(350, (self.off_y + 100) as u32)?;
                sleep_ms(500);
            }
        }
        Ok(())
    }

    /// Esc, R, Enter, then wait out the respawn.
    pub fn reset(&mut self) -> Result<()> {
        self.close_menus()?;
        crate::stats::close_roblox_menu(self)?;
        self.tap("esc")?;
        sleep_ms(450);
        self.tap("r")?;
        sleep_ms(450);
        self.tap("enter")?;
        sleep_ms(7500);
        Ok(())
    }

    /// Reset until we really are home (Natro's `while !HiveConfirmed` loop). If a key was missed the
    /// Roblox menu can be left open, which hides the game's top bar: close it and try again.
    pub fn go_home(&mut self) -> Result<&'static str> {
        let mut last = anyhow!("no attempt made");
        for _ in 0..4 {
            self.release();
            self.shift_lock_off()?;
            self.reset()?;
            if !self.in_game()? {
                self.tap("esc")?;
                sleep_ms(800);
            }
            match self.home() {
                Ok(how) => return Ok(how),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// Natro's `nm_DetectSpawn`: are we on the spawn pad (hive wall ahead, no hive prompt)?
    pub fn detect_spawn(&mut self) -> Result<bool> {
        self.taps("pagedown", 11)?;
        self.taps("pageup", 5)?;
        self.taps("i", 5)?;
        let mut found = false;
        for _ in 0..4 {
            sleep_ms(250);
            if self.facing_hives()? {
                found = true;
                break;
            }
            self.taps(".", 4)?;
        }
        self.taps("pageup", 2)?;
        self.taps("o", 5)?;
        Ok(found)
    }

    /// Make the camera face the hive wall (Natro's paths all start that way): Natro's
    /// `nm_SetHiveCameraDirection(4)`. The hive's own colours fill the bottom quarter when the camera
    /// looks away from the hive; then turn round (RotRight 4), tilt back if tilted, zoom out 5.
    /// Two tries each way, the second pair tilted down (Natro's "2 full rotations").
    /// Until 12-02 this used `nm_DetectSpawn`'s test (spawn colours in the top quarter), which alt 4's
    /// scythe and bees cover after a reset (395 of 512 blocks): 76 failed trips home on 12-01..02.
    /// Natro keeps the tilt in a static between calls; we undo it when every try failed.
    pub fn face_hive(&mut self) -> Result<()> {
        let tries = 4; // `maxindex := 8/rotations*2`, rotations 4
        let mut down = false;
        for i in 1..=tries {
            sleep_ms(250);
            let r = natro::bottom_quarter(self.w, self.h);
            let f = self.s.capture(Some(r))?;
            if natro::hive_behind(&f, self.w, self.h) {
                self.taps(".", 4)?;
                if down {
                    self.tap("pageup")?;
                }
                self.taps("o", 5)?;
                sleep_ms(200);
                return Ok(());
            }
            self.taps(".", 4)?;
            if i == tries / 2 {
                down = true;
                self.tap("pagedown")?;
            }
        }
        if down {
            self.tap("pageup")?;
        }
        bail!("on the hive pad, but the hive is not behind the camera either way round (Natro's hive camera check)")
    }

    pub fn spawn_move_to(&mut self, slot: u32) -> Result<()> {
        let legs = SLOT_MOVE.get(slot as usize - 1).ok_or_else(|| anyhow!("slot must be 1..6"))?;
        for (tiles, keys) in legs.iter() {
            let k: Vec<&str> = keys.split('+').collect();
            self.walk(*tiles, &k)?;
        }
        Ok(())
    }

    /// After a reset or a join: end on our hive pad, camera facing the hive. Natro's `nm_Reset` tail.
    pub fn home(&mut self) -> Result<&'static str> {
        for attempt in 0..3 {
            // Give a slow respawn time to show the hive prompt before deciding we are on the spawn
            // pad. Without this, alt 2 (hive slot 1) read "not at hive" right after the reset that
            // follows a kill, took its hive pad for the spawn pad and walked the spawn pad's way
            // to slot 1 into the corner, then reset again (the user, 2026-11-15; Natro waits for
            // the death and respawn, then 3 s more, before its hive check).
            let waits = if attempt == 0 { 16 } else { 1 };
            let mut at = false;
            for i in 0..waits {
                if self.prompts()?.at_hive() {
                    at = true;
                    if i > 0 {
                        self.say(format!("  hive prompt after {:.1} s more", i as f64 * 0.3));
                    }
                    break;
                }
                if i + 1 < waits {
                    sleep_ms(300);
                }
            }
            if at {
                self.face_hive()?;
                return Ok("hive");
            }
            if self.detect_spawn()? {
                self.say("  spawned on the spawn pad; walking to the hive");
                self.spawn_move_to(self.cfg.slot)?;
                sleep_ms(500);
                let p = self.prompts()?;
                if p.at_hive() {
                    return Ok("spawn pad, walked to hive");
                }
                // Our slot offers "Claim Hive": the alt has no hive (it was rejoined some other
                // way; 2026-11-14, alt 2 failed every trip "at home" like this). Claim it again,
                // on the verified label only, as the join does.
                if p.label == Label::ClaimHive {
                    self.say("  our hive slot is unclaimed; claiming it");
                    self.tap_ms("e", 100)?;
                    sleep_ms(1500);
                    if self.prompts()?.at_hive() {
                        self.face_hive()?;
                        return Ok("spawn pad, hive was unclaimed: claimed it");
                    }
                }
            }
            sleep_ms(1000);
        }
        bail!("after the reset: not on our hive pad and not on the spawn pad")
    }

    /// Natro's `nm_detectHiveSlots` (from the spawn pad): which hives carry the red "unclaimed" marker.
    pub fn detect_hive_slots(&mut self) -> Result<[bool; 6]> {
        for _ in 0..5 {
            self.tap("pageup")?;
            sleep_ms(40);
            self.tap("i")?;
            sleep_ms(40);
        }
        let mut out = [false; 6];
        for _ in 0..4 {
            sleep_ms(200);
            let f = self.s.capture(None)?;
            if let Some(free) = natro::free_hive_slots(&f, self.w, self.h) {
                if free.iter().any(|b| *b) {
                    out = free;
                    break;
                }
            }
            self.taps(".", 4)?;
        }
        self.taps("pagedown", 4)?;
        self.taps("o", 5)?;
        Ok(out)
    }

    /// Natro's `nm_claimHiveSlot` (detect method). Start on the spawn pad without a hive.
    pub fn claim_hive(&mut self, preferred: Option<u32>) -> Result<u32> {
        let mut tried = [false; 6];
        for attempt in 0..4 {
            if attempt > 0 {
                self.reset()?;
            }
            let free = self.detect_hive_slots()?;
            self.say(format!("  free hive slots: {free:?}"));
            let ok = |i: &u32| free[(*i - 1) as usize] && !tried[(*i - 1) as usize];
            let Some(slot) = preferred.filter(|p| (1..=6).contains(p) && ok(p)).or_else(|| (1..=6).find(|i| ok(i))) else { continue };
            tried[(slot - 1) as usize] = true;
            self.spawn_move_to(slot)?;
            sleep_ms(500);
            if self.prompts()?.label == Label::ClaimHive {
                self.tap_ms("e", 100)?;
                sleep_ms(1500);
                self.cfg.slot = slot;
                self.cfg.save()?;
                return Ok(slot);
            }
            self.say(format!("  no Claim Hive prompt at slot {slot}"));
        }
        bail!("could not claim a hive")
    }

    /// Hold `key` for up to `secs` and stop as soon as our own hive answers. Returns the seconds walked.
    fn slide_to_hive(&mut self, key: &str, secs: u64) -> Result<Option<f64>> {
        self.keys_down(&[key], true)?;
        let t0 = Instant::now();
        let mut found = None;
        while t0.elapsed() < Duration::from_secs(secs) {
            if self.prompts()?.at_hive() {
                found = Some(t0.elapsed().as_secs_f64());
                break;
            }
        }
        self.keys_down(&[key], false)?;
        Ok(found)
    }

    /// Natro's `nm_findHiveSlot`: slide left along the hive row until our own hive answers.
    /// Not in Natro: if that finds nothing, slide back right as well (a path that stopped short
    /// of the ramp leaves us left of a low-numbered hive).
    pub fn find_hive(&mut self) -> Result<bool> {
        let mut back = "d";
        if !self.prompts()?.at_hive() {
            if let Some(t) = self.slide_to_hive("a", 15)? {
                self.say(format!("  hive found {t:.1}s to the left"));
            } else if let Some(t) = self.slide_to_hive("d", 30)? {
                self.say(format!("  hive found on the way back right, {t:.1}s from the left end"));
                back = "a";
            } else {
                return Ok(false);
            }
        }
        // overshoot check: step back until the prompt holds
        for _ in 0..9 {
            sleep_ms(500);
            if self.prompts()?.at_hive() {
                return Ok(true);
            }
            self.walk(1.5, &[back])?;
        }
        Ok(false)
    }

    /// Natro's `nm_convert`: press E on a verified "Make Honey" prompt, then wait (5 min at most)
    /// until the bag is empty, pressing E again on "Make Honey" while the bar still shows pollen.
    /// Not in Natro: "empty" also needs the pollen counter to have stopped changing for 4 s. A
    /// very large bag's bar reads empty long before the pollen is gone (alt 2), and the reset at
    /// the start of the next trip would throw the rest away.
    pub fn convert(&mut self, max_secs: u64) -> Result<bool> {
        // the prompt can take a moment to show after arriving on the pad
        for _ in 0..3 {
            if self.prompts()?.label == Label::MakeHoney {
                self.tap_ms("e", 100)?;
                break;
            }
            sleep_ms(500);
        }
        let end = Instant::now() + Duration::from_secs(max_secs);
        let mut text = self.pollen_text()?;
        let mut still = Instant::now();
        let mut out = 0;
        while Instant::now() < end {
            sleep_ms(1000);
            // the game went away (a stopped client shows a frozen or empty screen for good)
            out = if self.in_game()? { 0 } else { out + 1 };
            if out >= 3 {
                return Ok(false);
            }
            let t = self.pollen_text()?;
            if text_moved(&text, &t) {
                text = t;
                still = Instant::now();
            }
            let quiet = still.elapsed();
            let bar = self.backpack()?;
            if bar.is_none() && quiet >= Duration::from_secs(4) {
                return Ok(true);
            }
            if bar.is_some() && quiet >= Duration::from_secs(3) && self.prompts()?.label == Label::MakeHoney {
                self.say("  conversion stopped with pollen left; E again");
                self.tap_ms("e", 100)?;
                still = Instant::now();
            }
        }
        Ok(false)
    }

    /// Where to hold the mouse while gathering: open world, clear of the hotbar, the passives row
    /// above it (an endgame account has one at y ~ 600) and the menus.
    pub(crate) fn gather_point(&self) -> (u32, u32) {
        ((self.w / 2) as u32, (self.h * 45 / 100) as u32)
    }

    /// The pollen counter's white text as a mask. It changes whenever the pollen count does, which
    /// also works on a bag so large that the fill bar never visibly moves.
    pub(crate) fn pollen_text(&mut self) -> Result<Vec<bool>> {
        let f = self.pollen_strip()?;
        Ok(pollen_mask(&f))
    }

    fn pollen_strip(&mut self) -> Result<Frame> {
        self.s.capture(Some((700, self.off_y + 6, 136, 26)))
    }

    /// Natro's `nm_HealthDetection`: is a monster's health bar on screen? A bar is a column of 4
    /// pixels of health green #1FE744 or damage red #6B131A (Natro's 1x4 bitmaps, exact colours).
    pub fn health_bars(&mut self) -> Result<bool> {
        Ok(!self.health_bar_spots(1)?.is_empty())
    }

    /// Where bar columns are (top pixel), up to `max`, at least 20 px apart.
    pub fn health_bar_spots(&mut self, max: usize) -> Result<Vec<(i32, i32)>> {
        let f = self.s.capture(None)?;
        let bar = |c: [u8; 3]| c == [0x1F, 0xE7, 0x44] || c == [0x6B, 0x13, 0x1A];
        let mut out: Vec<(i32, i32)> = vec![];
        for y in 0..self.h - 3 {
            for x in 0..self.w {
                if f.rgb(x, y).is_some_and(bar)
                    && f.rgb(x, y + 1).is_some_and(bar)
                    && f.rgb(x, y + 2).is_some_and(bar)
                    && f.rgb(x, y + 3).is_some_and(bar)
                    && out.iter().all(|(ox, oy)| (ox - x).abs() > 20 || (oy - y).abs() > 20)
                {
                    out.push((x, y));
                    if out.len() >= max {
                        return Ok(out);
                    }
                }
            }
        }
        Ok(out)
    }

    /// Natro's `nm_activeHoney`: honey is coming in (the yellow #FFE280 "+honey" beside the honey
    /// counter), or, under 25 bees, pollen is (white beside the pollen counter). Alt 2 converts its
    /// pollen at once, so its pollen counter barely moves while honey pours in.
    pub fn active_honey(&mut self) -> Result<bool> {
        let near_any = |f: &Frame, r: (i32, i32, i32, i32), c: [u8; 3]| {
            (r.1..r.1 + r.3).any(|y| (r.0..r.0 + r.2).any(|x| f.rgb(x, y).is_some_and(|v| near(v, c, 20))))
        };
        let honey = (self.w / 2 - 90, self.off_y, 70, 34);
        let f = self.s.capture(Some(honey))?;
        if near_any(&f, honey, [0xFF, 0xE2, 0x80]) {
            return Ok(true);
        }
        if self.cfg.bees < 25 {
            let pollen = (self.w / 2 + 210, self.off_y, 70, 34);
            let f = self.s.capture(Some(pollen))?;
            return Ok(near_any(&f, pollen, [0xFF, 0xFF, 0xFF]));
        }
        Ok(false)
    }

    /// Swing the tool for a moment; true if pollen arrived (so we are standing in a field).
    pub fn gather_probe(&mut self, secs: f64) -> Result<bool> {
        let before = self.pollen_strip()?;
        let (x, y) = self.gather_point();
        self.s.move_to(x, y)?;
        self.s.button(keys::BTN_LEFT, true)?;
        std::thread::sleep(Duration::from_secs_f64(secs));
        self.s.button(keys::BTN_LEFT, false)?;
        sleep_ms(300);
        let after = self.pollen_strip()?;
        let moved = text_moved(&pollen_mask(&before), &pollen_mask(&after));
        if !moved {
            // Evidence for "no pollen arrived after the way out": the counter strip before and
            // after the probe and the whole screen. Only the newest few are kept.
            match self.probe_failure_shots(&before, &after) {
                Ok(stem) => println!("{}", serde_json::json!({"probe_failed_shots": stem})),
                Err(e) => println!("{}", serde_json::json!({"probe_failed_shots_error": e.to_string()})),
            }
        }
        Ok(moved)
    }

    fn probe_failure_shots(&mut self, before: &Frame, after: &Frame) -> Result<String> {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        let dir = PathBuf::from(home).join(".cache/bss/probe-fail");
        std::fs::create_dir_all(&dir)?;
        let mut old: Vec<PathBuf> = std::fs::read_dir(&dir)?.filter_map(|e| e.ok().map(|e| e.path())).collect();
        old.sort();
        // three files per failure: keep the newest 9 failures before adding this one
        for p in old.iter().take(old.len().saturating_sub(27)) {
            let _ = std::fs::remove_file(p);
        }
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let stem = dir.join(stamp.to_string());
        before.save_png(format!("{}-before.png", stem.display()))?;
        after.save_png(format!("{}-after.png", stem.display()))?;
        self.s.capture(None)?.save_png(format!("{}-screen.png", stem.display()))?;
        Ok(stem.display().to_string())
    }

    // ---- measuring the base move speed

    /// Hold `key` and time when the Claim Hive prompt is on screen. Returns complete (on, off) spans.
    /// Stops after `want` pads or at `max_secs`, whichever comes first.
    fn sweep(&mut self, key: &str, want: usize, max_secs: f64) -> Result<Vec<(f64, f64)>> {
        let region = (self.w / 2 - 200, self.off_y, 400, 125);
        let mut spans = vec![];
        let mut on_since: Option<(f64, bool)> = None;
        let mut first = true;
        self.keys_down(&[key], true)?;
        let t0 = Instant::now();
        loop {
            let f = self.s.capture(Some(region))?;
            let t = t0.elapsed().as_secs_f64();
            let on = search::find(&f, &self.a.claimhive, None, 2).is_some();
            match (on, on_since) {
                (true, None) => on_since = Some((t, !first)),
                (false, Some((since, complete))) => {
                    if complete {
                        spans.push((since, t));
                    }
                    on_since = None;
                }
                _ => {}
            }
            first = false;
            if spans.len() >= want || t > max_secs {
                break;
            }
        }
        self.keys_down(&[key], false)?;
        Ok(spans)
    }

    /// Measure the base move speed: hive pads are 9.2 tiles apart, and each unclaimed pad shows
    /// "Claim Hive" while we pass it. Start on the spawn pad WITHOUT a hive (a private server is best).
    ///
    /// The game only updates that prompt about every 0.27 s, so a single pass is good to a few
    /// percent at best. This walks the row back and forth, fits a line through each pass (prompt
    /// time against pad number) and averages the passes until they agree to `CAL_TARGET`.
    pub fn calibrate(&mut self, max_sweeps: usize) -> Result<f64> {
        const CAL_TARGET: f64 = 0.004;
        let target=if self.cfg.auto_speed {0.001} else {CAL_TARGET};
        self.say("  walking towards hive slot 3");
        let region = (self.w / 2 - 200, self.off_y, 400, 125);
        self.keys_down(&["w"], true)?;
        let t0 = Instant::now();
        let mut seen = None;
        while t0.elapsed() < Duration::from_secs(9) {
            let f = self.s.capture(Some(region))?;
            if search::find(&f, &self.a.claimhive, None, 2).is_some() {
                seen = Some(t0.elapsed().as_secs_f64());
                break;
            }
        }
        if seen.is_some() {
            sleep_ms(250);
        }
        self.keys_down(&["w"], false)?;
        let Some(walk_in) = seen else {
            bail!("walked forward from the spawn pad for 9 s and never saw \"Claim Hive\" (is slot 3 taken, or is the camera not facing the hives?)");
        };
        // Slot 3's prompt shows up about 55 studs from the spawn pad: a first guess at the seconds per pad.
        let mut gap = HIVE_GAP * walk_in / 55.0;
        self.say(format!("  slot 3's prompt appeared after {walk_in:.2}s (first guess {:.1} studs/s)", HIVE_GAP / gap));
        // Slots 1-5 stand in a straight row (slot 6 does not), and we are at slot 3: every pass
        // stays between slot 5 and slot 1, by pad count when the end pads are free and by time
        // when they are not. Out to slot 5 first; this half pass is not measured.
        self.sweep("a", 2, 2.6 * gap)?;
        let mut want = 5;
        let mut per_sweep: Vec<f64> = vec![];
        let mut key = "d";
        for i in 0..max_sweeps.max(2) {
            sleep_ms(300);
            let spans = self.sweep(key, want, 5.2 * gap)?;
            key = if key == "d" { "a" } else { "d" };
            if spans.len() < 2 {
                bail!("pass {}: saw {} unclaimed hive pad(s); need at least 2 in a row", i + 1, spans.len());
            }
            if i == 0 {
                want = spans.len();
            }
            // pad number of each span: neighbours are 1 apart, more when claimed hives sit between
            let mut pos = vec![0.0];
            for w in spans.windows(2) {
                let centre_gap = (w[1].0 + w[1].1 - w[0].0 - w[0].1) / 2.0;
                pos.push(pos[pos.len() - 1] + (centre_gap / gap).round().max(1.0));
            }
            let on: Vec<(f64, f64)> = pos.iter().zip(&spans).map(|(p, s)| (*p, s.0)).collect();
            let off: Vec<(f64, f64)> = pos.iter().zip(&spans).map(|(p, s)| (*p, s.1)).collect();
            let (Some(s_on), Some(s_off)) = (slope(&on), slope(&off)) else { bail!("pass {}: could not fit", i + 1) };
            let t = (s_on + s_off) / 2.0;
            per_sweep.push(t);
            let n = per_sweep.len() as f64;
            let mean = per_sweep.iter().sum::<f64>() / n;
            let sd = (per_sweep.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0).max(1.0)).sqrt();
            let se = sd / n.sqrt();
            self.say(format!(
                "  pass {}: {} pads, {:.3}s per pad -> {:.2} studs/s (running {:.2} +-{:.2}%)",
                i + 1,
                spans.len(),
                t,
                HIVE_GAP / t,
                HIVE_GAP / mean,
                100.0 * se / mean
            ));
            gap = mean;
            if per_sweep.len() >= 4 && se / mean < target {
                break;
            }
        }
        let mean = per_sweep.iter().sum::<f64>() / per_sweep.len() as f64;
        let variance=per_sweep.iter().map(|v|(v-mean).powi(2)).sum::<f64>()/(per_sweep.len().saturating_sub(1).max(1) as f64);
        if self.cfg.auto_speed && (per_sweep.len()<4 || (variance/per_sweep.len() as f64).sqrt()/mean>target) {
            bail!("Speed measurements were unstable; setup has not been verified");
        }
        let measured = HIVE_GAP / mean;
        let speed = if self.cfg.auto_speed {auto_snap_speed(measured)?} else {snap_speed(measured)};
        self.say(format!("  measured {measured:.3} studs/s over {} passes -> {speed}", per_sweep.len()));
        self.cfg.speed = speed;
        self.cfg.save()?;
        Ok(speed)
    }

    // ---- the red cannon

    /// Natro's `redcannon` bitmap in the prompt area: "we are at the red cannon" (where-am-I
    /// only; the E press itself needs the whole label, `Label::RedCannon`).
    pub fn red_cannon_here(&mut self) -> Result<bool> {
        let r = (self.w / 2 - 200, self.off_y, 400, 125);
        let f = self.s.capture(Some(r))?;
        Ok(search::find(&f, &self.a.redcannon, Some(r), 2).is_some())
    }

    /// Natro's `nm_gotoCannon`, from the end of the hive row (after `ramp`): jump right up the
    /// ramp, step forward, keep going right until the red cannon's prompt shows (20 s at most),
    /// then step back left until the prompt holds (we may have run past it). On a miss: reset,
    /// back to the ramp, again; 10 tries.
    pub fn goto_cannon(&mut self) -> Result<bool> {
        self.shift_lock_off()?;
        self.s.move_to(350, (self.off_y + 100) as u32)?;
        for attempt in 0..10 {
            if attempt > 0 {
                self.say(format!("  red cannon missed; reset and try again ({})", attempt + 1));
                self.go_home()?;
                self.walk(5.0, &["w"])?;
                self.walk(9.2 * self.cfg.slot as f64 - 4.0, &["d"])?;
            }
            let t0 = Instant::now();
            self.keys_down(&["space", "d"], true)?;
            sleep_ms(100);
            self.keys_down(&["space"], false)?;
            self.walk_wait(2.0, Instant::now())?;
            self.keys_down(&["w"], true)?;
            self.walk_wait(1.5, Instant::now())?;
            self.keys_down(&["w"], false)?;
            // right stays held until the prompt shows (as in Natro's walk script)
            let mut seen = false;
            while t0.elapsed() < Duration::from_secs(20) {
                if self.red_cannon_here()? {
                    seen = true;
                    break;
                }
            }
            self.keys_down(&["d"], false)?;
            if !seen {
                continue;
            }
            // Natro's overrun check; "here" is the whole label when we have it (the bitmap is a
            // few letter strokes and can match passing text)
            for _ in 0..9 {
                sleep_ms(500);
                if self.at_red_cannon()? {
                    return Ok(true);
                }
                self.walk(1.5, &["a"])?;
            }
        }
        Ok(false)
    }

    /// Standing at the red cannon: its whole label if the reference exists, else Natro's bitmap.
    pub fn at_red_cannon(&mut self) -> Result<bool> {
        if self.a.label_red_cannon.is_some() {
            Ok(self.prompts()?.label == Label::RedCannon)
        } else {
            self.red_cannon_here()
        }
    }

    // ---- running a path

    /// An E press written into a path is only sent on a prompt we have read: right after
    /// `cannon` it must be the red cannon's own label. Natro's HQ return paths use a free
    /// teleporter: require its complete OCR'd name. Unknown prompts are never permission.
    fn path_e_ok(&mut self, at_cannon: bool) -> Result<bool> {
        let mut label = self.prompts()?.label;
        // the prompt can take a moment to settle after stopping
        let t0 = Instant::now();
        while at_cannon && label != Label::RedCannon && t0.elapsed() < Duration::from_secs(2) {
            sleep_ms(100);
            label = self.prompts()?.label;
        }
        let ok = if at_cannon { label == Label::RedCannon } else {
            let text = crate::quest::prompt_text(self)?;
            let ok = teleporter_prompt(&text);
            if ok { println!("{}", serde_json::json!({"path_prompt":text,"recognised":"teleporter"})); }
            ok
        };
        if !ok {
            self.say(format!("  skipped an E press from the path: the prompt is {label:?}"));
            if let Some(path) = std::env::var_os("BSS_PATH_PROMPT_SHOT") {
                self.s.capture(Some((self.w / 2 - 200, self.off_y, 400, 160)))?.save_png(path)?;
            }
        }
        Ok(ok)
    }

    pub fn run_actions(&mut self, actions: &[Action]) -> Result<()> {
        let mut at_cannon = false;
        for a in actions {
            match a {
                Action::Walk { tiles, keys } => {
                    let k: Vec<&str> = keys.iter().map(String::as_str).collect();
                    self.walk(*tiles, &k)?;
                }
                Action::Held(tiles) => self.walk_wait(*tiles, Instant::now())?,
                Action::Down(k) => {
                    if k == "e" {
                        let ok = self.path_e_ok(at_cannon)?;
                        if !ok {
                            bail!("path E target was not positively recognised; not pressing E or continuing the route");
                        }
                        at_cannon = false;
                    }
                    self.s.key(code(k)?, true)?
                }
                Action::Up(k) => self.s.key(code(k)?, false)?,
                Action::Tap(k, n) => {
                    if k == "e" {
                        let ok = self.path_e_ok(at_cannon)?;
                        if !ok {
                            bail!("path E target was not positively recognised; not pressing E or continuing the route");
                        }
                        at_cannon = false;
                    }
                    self.taps(k, *n)?
                }
                Action::Sleep(ms) => sleep_ms(*ms),
                Action::KeyDelay(ms) => self.key_delay = *ms,
                Action::Jump(inner) => {
                    let t0 = Instant::now();
                    self.tap_ms("space", 100)?;
                    self.run_actions(inner)?;
                    std::thread::sleep(Duration::from_millis(1400).saturating_sub(t0.elapsed()));
                }
                Action::Ramp => {
                    // Natro's nm_gotoRamp: into the hive wall to line up, then along it.
                    self.walk(5.0, &["w"])?;
                    self.walk(9.2 * self.cfg.slot as f64 - 4.0, &["d"])?;
                }
                Action::Cannon => {
                    if !self.goto_cannon()? {
                        bail!("could not reach the red cannon in 10 tries");
                    }
                    at_cannon = true;
                }
            }
        }
        Ok(())
    }

    pub fn release(&mut self) {
        let _ = self.s.release_all();
    }
}

/// Free HQ teleporters used by Natro's wf-* routes. This is a complete named prompt, never
/// the old "unknown label" fallback. OCR may include a trailing key glyph or punctuation.
fn teleporter_prompt(text: &str) -> bool {
    let compact: String = text.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect();
    let named = if compact.starts_with("euse") || compact.starts_with("eenter") {&compact[1..]} else {&compact};
    // Our captured Blue HQ prompt says "Enter the Portal", rather than Natro's old name.
    !compact.contains("trade") && ["usetheblueteleporter", "usetheredteleporter", "usethewhiteteleporter",
        "usetheblueportal", "usetheredportal", "usethewhiteportal","entertheportal"].iter().any(|name| named.starts_with(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_speed_rejects_ambiguous_measurements() {
        assert_eq!(auto_snap_speed(20.0).unwrap(),20.0);
        assert_eq!(auto_snap_speed(31.91).unwrap(),31.9);
        assert_eq!(auto_snap_speed(32.0).unwrap(),32.0);
        assert!(auto_snap_speed(31.95).is_err());
        assert!(auto_snap_speed(f64::NAN).is_err());
    }

    #[test]
    fn return_portal_requires_its_named_prompt() {
        assert!(teleporter_prompt("Use the Blue Teleporter"));
        assert!(teleporter_prompt("E Use the Blue Teleporter"));
        assert!(teleporter_prompt("Use the Red Teleporter J"));
        assert!(teleporter_prompt("Use the Blue Portal"));
        assert!(teleporter_prompt("Enter the Portal"));
        assert!(teleporter_prompt("E Enter the Portal"));
        for text in ["Send Trade Request", "Use the Blue Field Booster", "Make Honey", "Blue Teleporter", "", "Use the Blue Teleporter Send Trade Request","Enter a Portal","Portal","Enter the Portal Send Trade Request"] {
            assert!(!teleporter_prompt(text), "{text}");
        }
    }

    #[test]
    fn natro_speed_decomposition() {
        let b = BaseSpeed::from_stat(33.0);
        assert!(b.hasty_guard && !b.gifted_hasty && b.base == 30.0);
        let b = BaseSpeed::from_stat(28.0);
        assert!(!b.hasty_guard && !b.gifted_hasty && b.base == 28.0);
        let b = BaseSpeed::from_stat(25.3);
        assert!(b.hasty_guard && b.gifted_hasty && b.base == 20.0);
        // as the game shows it on the endgame alt: 29 x 1.1 x 1.15 = 36.685
        let b = BaseSpeed::from_stat(36.68);
        assert!(b.hasty_guard && b.gifted_hasty && b.base == 29.0);
        // a measured speed that is no whole base times a bonus stays as it is
        let b = BaseSpeed::from_stat(19.73);
        assert!(!b.hasty_guard && !b.gifted_hasty && b.base == 19.73);
        // haste x3 with coconut haste and a bear morph on base 28
        let v = BaseSpeed::from_stat(28.0).with(&Buffs { haste: 3, coconut_haste: true, bear: true, ..Default::default() });
        assert!((v - 42.0 * 1.3).abs() < 1e-9);
    }

    #[test]
    fn covered_buff_icons_cannot_verify_unbuffed_setup() {
        let dir=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/speed-tests");
        let mut covered=Frame::load_png(dir.join("make-honey-covered.png")).unwrap();covered.y0=20;
        let mut clear=Frame::load_png(dir.join("field-clear.png")).unwrap();clear.y0=20;
        assert!(!speed_bar_clear(&covered));
        assert!(speed_bar_clear(&clear));
    }

    #[test]
    fn captured_panda_survives_background_changes_and_rejects_other_buffs() {
        let dir=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let refs=[bear_mask(&Template::load_png(dir.join("speed/bear-panda.png")).unwrap())];
        assert!(refs[0].opaque_pixels()>100);
        for (file,expected) in [("panda-active.png",true),("panda-ended.png",false),("field-clear.png",false)] {
            let mut f=Frame::load_png(dir.join("speed-tests").join(file)).unwrap();f.y0=20;
            assert_eq!(captured_bear(&f,&refs,1280,22).is_some(),expected,"{file}");
        }
        assert!((BaseSpeed::from_stat(31.9).with(&Buffs{bear:true,..Default::default()})-36.3).abs()<0.001);
    }

    #[test]
    fn snapping() {
        assert_eq!(snap_speed(20.05), 20.0);
        assert_eq!(snap_speed(36.78), 36.78);
        assert_eq!(snap_speed(19.73), 19.73);
        assert_eq!(snap_speed(32.95), 33.0);
    }

    /// The three reference labels must each match themselves and none of the others, or the
    /// E-press gate is worthless.
    #[test]
    fn label_references_are_distinct() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/masks");
        let (x, y, w, h) = hud::LABEL_RECT;
        let load = |n: &str| Mask::from_string_bits(x, y, w, h, 2, &std::fs::read_to_string(format!("{dir}/{n}.mask")).unwrap());
        let (honey, claim, trade) = (load("make_honey"), load("claim_hive"), load("trade"));
        for m in [&honey, &claim, &trade] {
            assert_eq!(m.bits.len(), 3753);
            assert!(label_overlap(m, m) > 0.99);
        }
        assert!(label_overlap(&honey, &claim) < 0.5);
        assert!(label_overlap(&honey, &trade) < 0.5);
        assert!(label_overlap(&claim, &trade) < 0.5);
        assert!(first_line_overlap(&trade, &trade) > 0.99);
        assert!(first_line_overlap(&honey, &trade) < 0.5);
        assert!(first_line_overlap(&claim, &trade) < 0.5);
    }

    /// The Collect prompts ("Use the <Name> Dispenser", "Summon a Honeystorm", learned on alt 2
    /// 2026-11-15) must stay far from the trade prompt; print how close they are to each other.
    #[test]
    fn collect_labels_are_distinct() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/masks");
        let (x, y, w, h) = hud::LABEL_RECT;
        let load = |n: &str| Mask::from_string_bits(x, y, w, h, 2, &std::fs::read_to_string(format!("{dir}/{n}.mask")).unwrap());
        let trade = load("trade");
        let names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".mask").filter(|n| n.starts_with("collect_")).map(String::from))
            .collect();
        assert!(names.len() >= 6, "{names:?}");
        let masks: Vec<Mask> = names.iter().map(|n| load(n)).collect();
        for (i, m) in masks.iter().enumerate() {
            assert!(label_overlap(m, &trade) < 0.5 && first_line_overlap(&trade, m) < 0.5, "{} looks like the trade prompt", names[i]);
            for (j, o) in masks.iter().enumerate().skip(i + 1) {
                eprintln!("{} vs {}: {:.3}", names[i], names[j], label_overlap(m, o));
            }
        }
    }

    /// The planter prompts ("Harvest the <Name> Planter (It's still growing)", captured on alt 2
    /// 2026-11-14) must not be taken for each other, on the whole label or on the first line.
    #[test]
    fn planter_labels_are_distinct() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/masks");
        let (x, y, w, h) = hud::LABEL_RECT;
        let names = ["PlasticPlanter", "CandyPlanter", "RedClayPlanter", "BlueClayPlanter", "TackyPlanter", "PesticidePlanter"];
        let masks: Vec<Mask> = names.iter().map(|n| Mask::from_string_bits(x, y, w, h, 2, &std::fs::read_to_string(format!("{dir}/planter_{n}.mask")).unwrap())).collect();
        let (mut worst_whole, mut worst_first) = (0f32, 0f32);
        for (i, a) in masks.iter().enumerate() {
            for (j, b) in masks.iter().enumerate() {
                let (whole, first) = (label_overlap(a, b), first_line_overlap(a, b));
                if i == j {
                    assert!(whole > 0.99 && first > 0.99);
                } else {
                    println!("{} vs {}: whole {whole:.3} first line {first:.3}", names[i], names[j]);
                    worst_whole = worst_whole.max(whole);
                    worst_first = worst_first.max(first);
                }
            }
        }
        println!("worst cross scores: whole {worst_whole:.3}, first line {worst_first:.3}");
        // `planter_label` needs 0.9 and a 0.05 lead over every other planter
        assert!(worst_whole < 0.9 && worst_first < 0.8);
    }

    #[test]
    fn line_fit() {
        let s = slope(&[(0.0, 1.0), (1.0, 3.1), (2.0, 4.9), (4.0, 9.0)]).unwrap();
        assert!((s - 2.0).abs() < 0.05);
        assert!(slope(&[(1.0, 1.0)]).is_none());
    }
}
