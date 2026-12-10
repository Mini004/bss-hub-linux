//! Automatic planters by nectar, ported from Natro Macro's Planters+ (`ba_planter`,
//! `ba_GetNectarPercent`, `ba_getLastField`, `ba_getNextPlanter`, `ba_SavePlacedPlanter` and the
//! `%field%Planters` tables in submacros/natro_macro.ahk, GPL-3.0, Natro Team).
//!
//! Each round: read the five nectar levels from the buff row; with automatic harvest, harvest a
//! nectar's planters early when it would overflow; harvest planters whose time is up; then
//! place: stage 1 gives every nectar below its minimum a planter (in priority order), stage 2
//! tops up the lowest nectar (level + what its planters will add) first, stage 3 places in
//! priority order. Fields rotate within a nectar's fields; each field gets the best owned
//! planter from Natro's table for it. Placing and harvesting are `planter.rs`'s.

use crate::nav::{AltConf, Nav};
use crate::planter::{self, Placed, Placing};
use anyhow::Result;
use bss_path::Action;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Natro's nectars: (name, buff colour, its fields in Natro's order).
pub const NECTARS: [(&str, [u8; 3], &[&str]); 5] = [
    ("comforting", [0x7E, 0x9E, 0xB3], &["dandelion", "bamboo", "pinetree"]),
    ("refreshing", [0x78, 0xB3, 0x75], &["coconut", "strawberry", "blueflower"]),
    ("satisfying", [0xB3, 0x98, 0xA7], &["pineapple", "sunflower", "pumpkin"]),
    ("motivating", [0x93, 0x7D, 0xB3], &["stump", "spider", "mushroom", "rose"]),
    ("invigorating", [0xB3, 0x59, 0x51], &["pepper", "mountaintop", "clover", "cactus"]),
];

pub fn nectar_of(field: &str) -> Option<&'static str> {
    NECTARS.iter().find(|(_, _, fs)| fs.contains(&field)).map(|(n, _, _)| *n)
}

fn fields_of(nectar: &str) -> &'static [&'static str] {
    NECTARS.iter().find(|(n, _, _)| *n == nectar).map(|(_, _, f)| *f).unwrap_or(&[])
}

/// Natro's `%field%Planters`: (planter, nectar ×, growth ×, grow hours), best first.
pub fn table(field: &str) -> &'static [(&'static str, f64, f64, f64)] {
    match field {
        "bamboo" => &[("HydroponicPlanter", 1.4, 1.375, 8.73), ("PetalPlanter", 1.5, 1.125, 12.45), ("PesticidePlanter", 1.0, 1.6, 6.25), ("PlanterOfPlenty", 1.5, 1.0, 16.0), ("BlueClayPlanter", 1.2, 1.1875, 5.06), ("TackyPlanter", 1.25, 1.0, 8.0), ("PlasticPlanter", 1.0, 1.0, 2.0), ("CandyPlanter", 1.0, 1.0, 4.0), ("RedClayPlanter", 1.0, 1.0, 6.0), ("HeatTreatedPlanter", 1.0, 1.0, 12.0), ("PaperPlanter", 0.75, 1.0, 1.0), ("TicketPlanter", 2.0, 1.0, 2.0)],
        "blueflower" => &[("HydroponicPlanter", 1.4, 1.345, 8.93), ("PlanterOfPlenty", 1.5, 1.0, 16.0), ("TackyPlanter", 1.0, 1.5, 5.34), ("BlueClayPlanter", 1.2, 1.1725, 5.12), ("PetalPlanter", 1.0, 1.155, 12.13), ("PlasticPlanter", 1.0, 1.0, 2.0), ("CandyPlanter", 1.0, 1.0, 4.0), ("RedClayPlanter", 1.0, 1.0, 6.0), ("PesticidePlanter", 1.0, 1.0, 10.0), ("HeatTreatedPlanter", 1.0, 1.0, 12.0), ("PaperPlanter", 0.75, 1.0, 1.0), ("TicketPlanter", 2.0, 1.0, 2.0)],
        "cactus" => &[("HeatTreatedPlanter", 1.4, 1.215, 9.88), ("PlanterOfPlenty", 1.5, 1.0, 16.0), ("RedClayPlanter", 1.2, 1.1075, 5.42), ("HydroponicPlanter", 1.0, 1.25, 9.6), ("BlueClayPlanter", 1.0, 1.125, 5.34), ("PetalPlanter", 1.0, 1.035, 13.53), ("PlasticPlanter", 1.0, 1.0, 2.0), ("CandyPlanter", 1.0, 1.0, 4.0), ("TackyPlanter", 1.0, 1.0, 8.0), ("PesticidePlanter", 1.0, 1.0, 10.0), ("PaperPlanter", 0.75, 1.0, 1.0), ("TicketPlanter", 2.0, 1.0, 2.0)],
        "clover" => &[("HeatTreatedPlanter", 1.4, 1.17, 10.26), ("TackyPlanter", 1.0, 1.5, 5.34), ("PlanterOfPlenty", 1.5, 1.0, 16.0), ("RedClayPlanter", 1.2, 1.085, 5.53), ("HydroponicPlanter", 1.0, 1.17, 10.57), ("PetalPlanter", 1.0, 1.16, 12.07), ("BlueClayPlanter", 1.0, 1.085, 5.53), ("PlasticPlanter", 1.0, 1.0, 2.0), ("CandyPlanter", 1.0, 1.0, 4.0), ("PesticidePlanter", 1.0, 1.0, 10.0), ("PaperPlanter", 0.75, 1.0, 1.0), ("TicketPlanter", 2.0, 1.0, 2.0)],
        "coconut" => &[("PlanterOfPlenty", 1.5, 1.5, 10.67), ("CandyPlanter", 1.0, 1.5, 2.67), ("PetalPlanter", 1.0, 1.447, 9.68), ("HydroponicPlanter", 1.4, 1.023, 11.74), ("BlueClayPlanter", 1.2, 1.0115, 5.94), ("HeatTreatedPlanter", 1.0, 1.03, 11.66), ("RedClayPlanter", 1.0, 1.015, 5.92), ("PlasticPlanter", 1.0, 1.0, 2.0), ("TackyPlanter", 1.0, 1.0, 8.0), ("PesticidePlanter", 1.0, 1.0, 10.0), ("PaperPlanter", 0.75, 1.0, 1.0), ("TicketPlanter", 2.0, 1.0, 2.0)],
        "dandelion" => &[("PetalPlanter", 1.5, 1.4235, 9.84), ("TackyPlanter", 1.25, 1.5, 5.33), ("PlanterOfPlenty", 1.5, 1.0, 16.0), ("HydroponicPlanter", 1.4, 1.0485, 11.45), ("BlueClayPlanter", 1.2, 1.02425, 5.86), ("HeatTreatedPlanter", 1.0, 1.028, 11.68), ("RedClayPlanter", 1.0, 1.014, 5.92), ("PlasticPlanter", 1.0, 1.0, 2.0), ("CandyPlanter", 1.0, 1.0, 4.0), ("PesticidePlanter", 1.0, 1.0, 10.0), ("PaperPlanter", 0.75, 1.0, 1.0), ("TicketPlanter", 2.0, 1.0, 2.0)],
        "mountaintop" => &[("PlanterOfPlenty", 1.5, 1.5, 10.67), ("HeatTreatedPlanter", 1.4, 1.25, 9.6), ("RedClayPlanter", 1.2, 1.125, 5.34), ("HydroponicPlanter", 1.0, 1.25, 9.6), ("BlueClayPlanter", 1.0, 1.125, 5.34), ("PlasticPlanter", 1.0, 1.0, 2.0), ("CandyPlanter", 1.0, 1.0, 4.0), ("TackyPlanter", 1.0, 1.0, 8.0), ("PesticidePlanter", 1.0, 1.0, 10.0), ("PetalPlanter", 1.0, 1.0, 14.0), ("PaperPlanter", 0.75, 1.0, 1.0), ("TicketPlanter", 2.0, 1.0, 2.0)],
        "mushroom" => &[("HeatTreatedPlanter", 1.4, 1.3425, 8.94), ("TackyPlanter", 1.0, 1.5, 5.34), ("PlanterOfPlenty", 1.5, 1.0, 16.0), ("PesticidePlanter", 1.3, 1.0, 10.0), ("CandyPlanter", 1.2, 1.0, 4.0), ("RedClayPlanter", 1.0, 1.17125, 5.12), ("PetalPlanter", 1.0, 1.1575, 12.1), ("PlasticPlanter", 1.0, 1.0, 2.0), ("BlueClayPlanter", 1.0, 1.0, 6.0), ("HydroponicPlanter", 1.0, 1.0, 12.0), ("PaperPlanter", 0.75, 1.0, 1.0), ("TicketPlanter", 2.0, 1.0, 2.0)],
        "pepper" => &[("PlanterOfPlenty", 1.5, 1.5, 10.67), ("HeatTreatedPlanter", 1.4, 1.46, 8.22), ("RedClayPlanter", 1.2, 1.23, 4.88), ("PetalPlanter", 1.0, 1.04, 13.47), ("PlasticPlanter", 1.0, 1.0, 2.0), ("CandyPlanter", 1.0, 1.0, 4.0), ("BlueClayPlanter", 1.0, 1.0, 6.0), ("TackyPlanter", 1.0, 1.0, 8.0), ("PesticidePlanter", 1.0, 1.0, 10.0), ("HydroponicPlanter", 1.0, 1.0, 12.0), ("PaperPlanter", 0.75, 1.0, 1.0), ("TicketPlanter", 2.0, 1.0, 2.0)],
        "pinetree" => &[("HydroponicPlanter", 1.4, 1.42, 8.46), ("PetalPlanter", 1.5, 1.08, 12.97), ("PlanterOfPlenty", 1.5, 1.0, 16.0), ("BlueClayPlanter", 1.2, 1.21, 4.96), ("TackyPlanter", 1.25, 1.0, 8.0), ("PlasticPlanter", 1.0, 1.0, 2.0), ("CandyPlanter", 1.0, 1.0, 4.0), ("RedClayPlanter", 1.0, 1.0, 6.0), ("PesticidePlanter", 1.0, 1.0, 10.0), ("HeatTreatedPlanter", 1.0, 1.0, 12.0), ("PaperPlanter", 0.75, 1.0, 1.0), ("TicketPlanter", 2.0, 1.0, 2.0)],
        "pineapple" => &[("PetalPlanter", 1.5, 1.445, 9.69), ("CandyPlanter", 1.0, 1.5, 2.67), ("PlanterOfPlenty", 1.5, 1.0, 16.0), ("PesticidePlanter", 1.3, 1.0, 10.0), ("TackyPlanter", 1.25, 1.0, 8.0), ("RedClayPlanter", 1.2, 1.015, 5.92), ("HeatTreatedPlanter", 1.0, 1.03, 11.66), ("HydroponicPlanter", 1.0, 1.025, 11.71), ("BlueClayPlanter", 1.0, 1.0125, 5.93), ("PlasticPlanter", 1.0, 1.0, 2.0), ("PaperPlanter", 0.75, 1.0, 1.0), ("TicketPlanter", 2.0, 1.0, 2.0)],
        "pumpkin" => &[("PetalPlanter", 1.5, 1.285, 10.9), ("PlanterOfPlenty", 1.5, 1.0, 16.0), ("PesticidePlanter", 1.3, 1.0, 10.0), ("RedClayPlanter", 1.2, 1.055, 5.69), ("TackyPlanter", 1.25, 1.0, 8.0), ("HeatTreatedPlanter", 1.0, 1.11, 10.82), ("HydroponicPlanter", 1.0, 1.105, 10.86), ("BlueClayPlanter", 1.0, 1.0525, 5.71), ("PlasticPlanter", 1.0, 1.0, 2.0), ("CandyPlanter", 1.0, 1.0, 4.0), ("PaperPlanter", 0.75, 1.0, 1.0), ("TicketPlanter", 2.0, 1.0, 2.0)],
        "rose" => &[("HeatTreatedPlanter", 1.4, 1.41, 8.52), ("PlanterOfPlenty", 1.5, 1.0, 16.0), ("PesticidePlanter", 1.3, 1.0, 10.0), ("RedClayPlanter", 1.0, 1.205, 4.98), ("CandyPlanter", 1.2, 1.0, 4.0), ("PetalPlanter", 1.0, 1.09, 12.85), ("PlasticPlanter", 1.0, 1.0, 2.0), ("BlueClayPlanter", 1.0, 1.0, 6.0), ("TackyPlanter", 1.0, 1.0, 8.0), ("HydroponicPlanter", 1.0, 1.0, 12.0), ("PaperPlanter", 0.75, 1.0, 1.0), ("TicketPlanter", 2.0, 1.0, 2.0)],
        "spider" => &[("PesticidePlanter", 1.3, 1.6, 6.25), ("PetalPlanter", 1.0, 1.5, 9.33), ("PlanterOfPlenty", 1.5, 1.0, 16.0), ("HeatTreatedPlanter", 1.4, 1.0, 12.0), ("CandyPlanter", 1.2, 1.0, 4.0), ("PlasticPlanter", 1.0, 1.0, 2.0), ("BlueClayPlanter", 1.0, 1.0, 6.0), ("RedClayPlanter", 1.0, 1.0, 6.0), ("TackyPlanter", 1.0, 1.0, 8.0), ("HydroponicPlanter", 1.0, 1.0, 12.0), ("PaperPlanter", 0.75, 1.0, 1.0), ("TicketPlanter", 2.0, 1.0, 2.0)],
        "strawberry" => &[("PesticidePlanter", 1.0, 1.6, 6.25), ("CandyPlanter", 1.0, 1.5, 2.67), ("PlanterOfPlenty", 1.5, 1.0, 16.0), ("HydroponicPlanter", 1.4, 1.0, 12.0), ("HeatTreatedPlanter", 1.0, 1.345, 8.93), ("BlueClayPlanter", 1.2, 1.0, 6.0), ("RedClayPlanter", 1.0, 1.1725, 5.12), ("PetalPlanter", 1.0, 1.155, 12.13), ("PlasticPlanter", 1.0, 1.0, 2.0), ("TackyPlanter", 1.0, 1.0, 8.0), ("PaperPlanter", 0.75, 1.0, 1.0), ("TicketPlanter", 2.0, 1.0, 2.0)],
        "stump" => &[("PlanterOfPlenty", 1.5, 1.5, 10.67), ("HeatTreatedPlanter", 1.4, 1.03, 11.65), ("HydroponicPlanter", 1.0, 1.375, 8.73), ("PesticidePlanter", 1.3, 1.0, 10.0), ("CandyPlanter", 1.2, 1.0, 4.0), ("BlueClayPlanter", 1.0, 1.1875, 5.06), ("PetalPlanter", 1.0, 1.095, 12.79), ("RedClayPlanter", 1.0, 1.015, 5.92), ("PlasticPlanter", 1.0, 1.0, 2.0), ("TackyPlanter", 1.0, 1.0, 8.0), ("PaperPlanter", 0.75, 1.0, 1.0), ("TicketPlanter", 2.0, 1.0, 2.0)],
        "sunflower" => &[("PetalPlanter", 1.5, 1.3415, 10.44), ("TackyPlanter", 1.25, 1.5, 5.34), ("PlanterOfPlenty", 1.5, 1.0, 16.0), ("PesticidePlanter", 1.3, 1.0, 10.0), ("RedClayPlanter", 1.2, 1.04175, 5.76), ("HeatTreatedPlanter", 1.0, 1.0835, 11.08), ("HydroponicPlanter", 1.0, 1.075, 11.17), ("BlueClayPlanter", 1.0, 1.0375, 5.79), ("PlasticPlanter", 1.0, 1.0, 2.0), ("CandyPlanter", 1.0, 1.0, 4.0), ("PaperPlanter", 0.75, 1.0, 1.0), ("TicketPlanter", 2.0, 1.0, 2.0)],
        _ => &[],
    }
}

/// Natro's `ba_GetNectarPercent`: the first pixel of the nectar's exact colour in the buff row
/// (0, off_y+30)–(860, off_y+150), then the height of that colour's column below it, out of 38.
///
/// Two changes for our screens (2026-11-15, alt 2 with ~12 h of satisfying nectar read 0% at the
/// hive and 50% two steps away): the hint box ("E Make Honey") covers the middle of the buff row,
/// so `levels` steps off the hive pad first; and alt 2's buff row is long, so the search spans
/// the whole width, but only the icon row (45 px) for the column's top pixel.
pub fn nectar_percent(n: &mut Nav, nectar: &str) -> Result<f64> {
    let f = n.s.capture(Some((0, n.off_y + 30, n.w, 90)))?;
    Ok(nectar_in(&f, n.off_y, nectar))
}

/// All the levels for these nectars, read with the hint box out of the way.
pub fn levels(n: &mut Nav, nectars: &[String]) -> Result<BTreeMap<String, f64>> {
    // Any hint box or banner hides the middle of the buff row: next to a planter just placed, one
    // step back still read 0% for a nectar at 47%, and so did the wealth clock's red cooldown
    // banner (2026-11-15). So read from the hive: reset unless we are there (after a trip's convert
    // we are), then step off the pad until no prompt is up.
    if !n.prompts()?.at_hive() {
        n.go_home()?;
    }
    for _ in 0..4 {
        if !n.prompts()?.e {
            break;
        }
        n.walk(1.5, &["s"])?;
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    let mut out = BTreeMap::new();
    for nectar in nectars {
        out.insert(nectar.clone(), nectar_percent(n, nectar)?);
    }
    Ok(out)
}

/// The same on a frame that covers the buff row (also used by `bssctl nectar`, which reads the
/// screen without taking the alt's nav lock, so it works while the alt farms).
pub fn nectar_in(f: &bss_vision::Frame, off_y: i32, nectar: &str) -> f64 {
    let Some((_, colour, _)) = NECTARS.iter().find(|(name, _, _)| *name == nectar) else { return 0.0 };
    let r = (0, off_y + 30, f.width as i32, 45);
    for y in r.1..r.1 + r.3 {
        for x in r.0..r.0 + r.2 {
            if f.rgb(x, y) == Some(*colour) {
                let mut px = 1;
                while px < 38 && f.rgb(x, y + px) == Some(*colour) {
                    px += 1;
                }
                let p = (px as f64 / 38.0 * 100.0).round();
                return if p >= 100.0 { 99.99 } else { p };
            }
        }
    }
    0.0
}

// ------------------------------------------------------------------ settings and decisions

/// The alt's nectar priorities, in order: (nectar, minimum %), from `nectars=comforting:70,...`.
pub fn priorities(cfg: &AltConf) -> Vec<(String, f64)> {
    cfg.nectars
        .iter()
        .filter_map(|s| {
            let (n, m) = s.split_once(':')?;
            Some((n.to_string(), m.parse().ok()?))
        })
        .collect()
}

/// Fields the automatic mode may use: `planter_fields` (empty = every field), minus the user's own.
fn allowed_field(cfg: &AltConf, field: &str) -> bool {
    (cfg.planter_fields.is_empty() || cfg.planter_fields.iter().any(|f| f == field)) && !cfg.planter_avoid.iter().any(|f| f == field)
        // ours: a field whose planter way last ended elsewhere waits for `nav planter-way FIELD`
        && planter::way_bad(field).is_none()
}

/// Natro's `ba_getLastField`: the next allowed field of this nectar after the last one used,
/// skipping fields that hold a planter.
pub fn next_field(cfg: &AltConf, nectar: &str, last: Option<&str>, taken: &[String]) -> Option<&'static str> {
    let avail: Vec<&'static str> = fields_of(nectar).iter().copied().filter(|f| allowed_field(cfg, f) && !taken.iter().any(|t| t == f)).collect();
    if avail.is_empty() {
        return None;
    }
    if let Some(i) = last.and_then(|l| avail.iter().position(|f| *f == l)) {
        return Some(avail[(i + 1) % avail.len()]);
    }
    // Natro: when the last field is not available, the second available one (or the first)
    Some(*avail.get(1).unwrap_or(&avail[0]))
}

/// Natro's `ba_getNextPlanter`: the first planter in the field's table that the alt owns and
/// that is not down already (and has not failed this round).
pub fn next_planter(cfg: &AltConf, field: &str, down: &[String], lost: &[String]) -> Option<(&'static str, f64, f64, f64)> {
    table(field)
        .iter()
        .copied()
        .find(|(p, ..)| cfg.planters_owned.iter().any(|o| o == p) && !down.iter().any(|d| d == p) && !lost.iter().any(|l| l == p) && !planter::ONE_TIME.contains(p))
}

/// Natro's `ba_SavePlacedPlanter`: when to harvest (seconds from now) and how much nectar % the
/// planter is expected to add. `projected` = nectar % now + what its other planters will add.
pub fn harvest_plan(mode: &str, planter: (&str, f64, f64, f64), projected: f64, min_percent: f64) -> (u64, f64) {
    let (_, nm, gm, hours) = planter;
    let min_p = min_percent.max(projected);
    let time_to_cap = 0.25f64.max(((0f64.max(100.0 - projected) / nm) * 0.24) / gm);
    let auto = if nm * gm < 1.2 {
        time_to_cap.min(0.5)
    } else if min_p > projected && projected <= 90.0 {
        if projected > 0.0 {
            let bonus = (100.0 / projected) * nm * gm;
            (((min_p - projected + bonus) / nm) * 0.24) / gm
        } else {
            hours
        }
    } else {
        time_to_cap
    };
    let secs = match mode {
        "auto" => (hours.min(auto + auto / (nm * gm)).min(time_to_cap + time_to_cap / (nm * gm)) * 3600.0).floor(),
        "full" => (hours * 3600.0).floor(),
        h => (hours.min(h.parse::<f64>().unwrap_or(hours)) * 3600.0).floor(),
    };
    (secs as u64, ((secs * nm) / 864.0 * 10.0).round() / 10.0)
}

/// Natro's automatic early harvest: the nectar would overflow.
pub fn would_overflow(level: f64, expected: f64) -> bool {
    level > 99.0 || (level > 90.0 && level + expected > 110.0) || level + expected > 120.0
}

// ------------------------------------------------------------------ the last field per nectar

fn last_file() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".config/bss/planter_last")
}

fn load_last() -> BTreeMap<String, String> {
    std::fs::read_to_string(last_file())
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('=').map(|(a, b)| (a.to_string(), b.to_string())))
        .collect()
}

fn save_last(m: &BTreeMap<String, String>) -> Result<()> {
    std::fs::write(last_file(), m.iter().map(|(k, v)| format!("{k}={v}\n")).collect::<String>())?;
    Ok(())
}

/// `~/.config/bss/planter_cap`: "COUNT UNTIL" after a placement that did not take.
fn cap_file() -> std::path::PathBuf {
    last_file().with_file_name("planter_cap")
}

fn load_cap(now: u64) -> Option<usize> {
    let t = std::fs::read_to_string(cap_file()).ok()?;
    let (c, until) = t.trim().split_once(' ')?;
    (now < until.parse::<u64>().ok()?).then(|| c.parse().ok()).flatten()
}

fn save_cap(count: usize, until: u64) -> Result<()> {
    std::fs::write(cap_file(), format!("{count} {until}\n"))?;
    Ok(())
}

// ------------------------------------------------------------------ one round

/// One round of Natro's Planters+ (see the module notes). One JSON line per action.
pub fn tend(n: &mut Nav, load_gtp: &dyn Fn(&str) -> Result<Vec<Action>>) -> Result<Vec<String>> {
    let cfg = n.cfg.clone();
    let prio = priorities(&cfg);
    let mut lines = vec![];
    // with no nectar targets the macro plants nothing, but the slots are still harvested on time
    if prio.is_empty() && planter::load_state().is_empty() {
        return Ok(lines);
    }
    // Natro has nothing but its slots: no searching for planters outside them. The 30-min
    // inventory check still drops a slot whose planter is back in the inventory.
    let (look, more) = crate::ghost::inventory_sweep(n, load_gtp)?;
    lines.extend(more);
    let mut state = planter::load_state();
    let mut last = load_last();
    let names: Vec<String> = prio.iter().map(|(k, _)| k.clone()).collect();
    let mut level = levels(n, &names)?;
    save_levels(&level);
    lines.push(format!("{{\"nectars\":{{{}}}}}", level.iter().map(|(k, v)| format!("\"{k}\":{v}")).collect::<Vec<_>>().join(",")));
    let expected =|state: &BTreeMap<u32, Placed>, nectar: &str| -> f64 { state.values().filter(|p| p.nectar.as_deref() == Some(nectar)).map(|p| p.est).sum() };

    // automatic harvest: a nectar that would overflow gets the macro's planters for it harvested
    // now (a slot the user timed keeps the user's time)
    let at = planter::unix_now();
    if cfg.planter_harvest == "auto" {
        for (nectar, _) in &prio {
            if would_overflow(level[nectar], expected(&state, nectar)) {
                for p in state.values_mut().filter(|p| p.nectar.as_deref() == Some(nectar.as_str()) && !p.user) {
                    if !crate::presence::uncertain(p.placed_at) {p.harvest_at = at;}
                }
            }
        }
    }
    // harvest what is due (every slot, whoever placed it), and look at records whose planter the
    // inventory sweep found back
    let harvested = planter::harvest_due(n, load_gtp, &state, &look, true, &mut lines)?;
    if prio.is_empty() {
        return Ok(lines);
    }
    // Natro reads the nectar again when it places (`ba_GetNectarPercent` in the placing loop), so
    // a harvest just done counts (2026-11-15: three comforting planters harvested, comforting
    // 0 % -> 76 %, but placed three comforting again from the old reading)
    if harvested > 0 {
        level = levels(n, &names)?;
        lines.push(format!("{{\"nectars\":{{{}}}}}", level.iter().map(|(k, v)| format!("\"{k}\":{v}")).collect::<Vec<_>>().join(",")));
    }

    // place: stage 1 (below minimum, priority order), stage 2 (lowest first), stage 3 (priority order)
    save_levels(&level);
    let max = round_max(&cfg, at);
    let mut lost: Vec<String> = vec![];
    for stage in 1..=3 {
        loop {
            state = planter::load_state();
            if state.len() >= max {
                break;
            }
            let Some((nectar, min, field, pl)) = pick(&cfg, &prio, &level, &state, &last, &lost, stage) else { break };
            let r = planter::place(n, pl.0, field, &load_gtp(field)?, pl.3)?;
            lines.push(format!("{{\"planter\":\"{}\",\"field\":\"{field}\",\"nectar\":\"{nectar}\",\"place\":\"{r:?}\"}}", pl.0));
            last.insert(nectar.clone(), field.to_string());
            save_last(&last)?;
            match r {
                Placing::Placed => {
                    let projected = level[&nectar] + expected(&state, &nectar);
                    let (secs, est) = harvest_plan(&cfg.planter_harvest, pl, projected, min);
                    let now = planter::unix_now();
                    planter::record_placed(Placed { planter: pl.0.into(), field: field.into(), placed_at: now, harvest_at: now + secs, nectar: Some(nectar.clone()), est, user: false })?;
                }
                // placed, but elsewhere: recorded where it is; the way is marked and not used again
                Placing::Landed(here) => {
                    planter::record_landed(pl.0, &here, planter::unix_now())?;
                }
                Placing::NotInInventory => {lost.push(pl.0.to_string());break;}
                // field taken: the rotation moves on next time
                Placing::SpotTaken(_) => break,
                // not confirmed: hold at this count for an hour
                _ => {
                    save_cap(state.len(), planter::unix_now() + 3600)?;
                    lines.push(format!("{{\"planter_cap\":{},\"for_s\":3600}}", state.len()));
                    break;
                }
            }
        }
    }
    Ok(lines)
}

/// How many planters a round may have down: the alt's maximum (Natro's MaxAllowedPlanters); the
/// user's own planters are in the slots like the macro's. A placement that did not take (the
/// game's cap of 3 reached by a planter in no slot) holds the count where it is for an hour.
pub fn round_max(cfg: &AltConf, now: u64) -> usize {
    (cfg.planter_max.min(3) as usize).min(load_cap(now).unwrap_or(3))
}

/// One choice of Natro's placing loop: the first nectar in this stage's order (1: below its
/// minimum, in priority order; 2: lowest level + expected first; 3: priority order) that can take
/// a planter, its next field (`ba_getLastField`) and the best owned planter there.
fn pick(cfg: &AltConf, prio: &[(String, f64)], level: &BTreeMap<String, f64>, state: &BTreeMap<u32, Placed>, last: &BTreeMap<String, String>, lost: &[String], stage: u32)
    -> Option<(String, f64, &'static str, (&'static str, f64, f64, f64))> {
    let lv = |nc: &str| level.get(nc).copied().unwrap_or(0.0) + state.values().filter(|p| p.nectar.as_deref() == Some(nc)).map(|p| p.est).sum::<f64>();
    let order: Vec<(String, f64)> = match stage {
        1 => prio.iter().filter(|(nc, min)| lv(nc) < *min).cloned().collect(),
        2 => {
            let mut v = prio.to_vec();
            v.sort_by(|a, b| lv(&a.0).total_cmp(&lv(&b.0)));
            v
        }
        _ => prio.to_vec(),
    };
    let down: Vec<String> = state.values().map(|p| p.planter.clone()).collect();
    let taken: Vec<String> = state.values().map(|p| p.field.clone()).collect();
    for (nectar, min) in order {
        // one planter per field of the nectar at most (Natro's maxNectarPlanters)
        let nectar_down = state.values().filter(|p| p.nectar.as_deref() == Some(nectar.as_str())).count();
        if nectar_down >= fields_of(&nectar).iter().filter(|f| allowed_field(cfg, f)).count() {
            continue;
        }
        let Some(field) = next_field(cfg, &nectar, last.get(&nectar).map(String::as_str), &taken) else { continue };
        let Some(pl) = next_planter(cfg, field, &down, lost) else { continue };
        return Some((nectar, min, field, pl));
    }
    None
}

/// Ours, for the dashboard's planter map: what the next round would place into the free slots,
/// with the same choices as `tend` from these nectar levels, every placement assumed to take.
/// Nothing moves and nothing is saved.
pub fn preview(cfg: &AltConf, level: &BTreeMap<String, f64>, state: &BTreeMap<u32, Placed>, max: usize) -> Vec<Placed> {
    let prio = priorities(cfg);
    let (mut state, mut last, mut out) = (state.clone(), load_last(), vec![]);
    let now = planter::unix_now();
    for stage in 1..=3 {
        while state.len() < max {
            let Some((nectar, min, field, pl)) = pick(cfg, &prio, level, &state, &last, &[], stage) else { break };
            let projected = level.get(&nectar).copied().unwrap_or(0.0) + state.values().filter(|p| p.nectar.as_deref() == Some(nectar.as_str())).map(|p| p.est).sum::<f64>();
            let (secs, est) = harvest_plan(&cfg.planter_harvest, pl, projected, min);
            let p = Placed { planter: pl.0.into(), field: field.into(), placed_at: now, harvest_at: now + secs, nectar: Some(nectar.clone()), est, user: false };
            let slot = (1..=3).find(|s| !state.contains_key(s)).unwrap_or(3);
            state.insert(slot, p.clone());
            last.insert(nectar, field.into());
            out.push(p);
        }
    }
    out
}

/// The best planter the alt owns for a field (Natro's table order, one-time planters left out).
pub fn best_owned(cfg: &AltConf, field: &str) -> Option<(&'static str, f64, f64, f64)> {
    next_planter(cfg, field, &[], &[])
}

fn levels_file() -> PathBuf {
    last_file().with_file_name("nectar-levels.json")
}

/// The last nectar levels read (by a planter round or the dashboard's screen reading), merged.
pub fn save_levels(level: &BTreeMap<String, f64>) {
    let (_, mut all) = saved_levels().unwrap_or_default();
    all.extend(level.iter().map(|(k, v)| (k.clone(), *v)));
    let tmp = levels_file().with_extension(format!("{}.tmp", std::process::id()));
    let body = serde_json::json!({"t": crate::kill::unix_now(), "levels": all}).to_string();
    if std::fs::write(&tmp, body).is_ok() {
        let _ = std::fs::rename(&tmp, levels_file());
    }
}

pub fn saved_levels() -> Option<(u64, BTreeMap<String, f64>)> {
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(levels_file()).ok()?).ok()?;
    let levels = v["levels"].as_object()?.iter().filter_map(|(k, x)| Some((k.clone(), x.as_f64()?))).collect();
    Some((v["t"].as_u64().unwrap_or(0), levels))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> AltConf {
        let mut c = AltConf::load();
        c.planters_owned = ["PlasticPlanter", "CandyPlanter", "RedClayPlanter", "BlueClayPlanter", "TackyPlanter", "PesticidePlanter"].map(String::from).to_vec();
        c.planter_avoid = vec!["sunflower".into()];
        c.planter_fields = vec![];
        c
    }

    #[test]
    fn natro_choices() {
        let c = cfg();
        assert_eq!(nectar_of("pinetree"), Some("comforting"));
        // satisfying fields in Natro's order, sunflower avoided: pineapple, pumpkin
        assert_eq!(next_field(&c, "satisfying", Some("pineapple"), &[]), Some("pumpkin"));
        assert_eq!(next_field(&c, "satisfying", Some("pumpkin"), &[]), Some("pineapple"));
        // last field taken: Natro's quirk, the second available
        assert_eq!(next_field(&c, "motivating", None, &["spider".into()]), Some("mushroom"));
        // best owned planter for the field: Natro's table order
        assert_eq!(next_planter(&c, "strawberry", &[], &[]).map(|p| p.0), Some("PesticidePlanter"));
        assert_eq!(next_planter(&c, "strawberry", &["PesticidePlanter".into()], &[]).map(|p| p.0), Some("CandyPlanter"));
        assert_eq!(next_planter(&c, "dandelion", &[], &[]).map(|p| p.0), Some("TackyPlanter"));
    }

    #[test]
    fn preview_makes_the_rounds_choices() {
        // alt 4 (2026-11-30): Petal/Hydroponic/Heat-Treated, its POP's coconut and stump/mountaintop
        // kept away, satisfying then motivating at 80 %, two free slots
        let mut c = cfg();
        c.planters_owned = ["HeatTreatedPlanter", "HydroponicPlanter", "PetalPlanter"].map(String::from).to_vec();
        c.planter_avoid = ["stump", "mountaintop", "coconut"].map(String::from).to_vec();
        c.nectars = vec!["satisfying:80".into(), "motivating:80".into()];
        let level = BTreeMap::from([("satisfying".to_string(), 50.0), ("motivating".to_string(), 21.0)]);
        let next = preview(&c, &level, &BTreeMap::new(), 2);
        let got: Vec<(&str, &str)> = next.iter().map(|p| (p.planter.as_str(), p.field.as_str())).collect();
        // satisfying first: Natro's second available field, sunflower, best owned Petal; then
        // motivating: second available (spider, mushroom, rose) is mushroom, Heat-Treated
        if load_last().is_empty() {
            assert_eq!(got, vec![("PetalPlanter", "sunflower"), ("HeatTreatedPlanter", "mushroom")]);
        }
        assert!(next.iter().all(|p| p.nectar.is_some() && p.harvest_at > p.placed_at));
        // a full round places nothing more
        assert!(preview(&c, &level, &BTreeMap::new(), 0).is_empty());
        assert_eq!(best_owned(&c, "rose").map(|p| p.0), Some("HeatTreatedPlanter"));
    }

    #[test]
    fn natro_harvest_plan() {
        // full: the grow time; est = seconds × nectar× / 864
        let (s, e) = harvest_plan("full", ("TackyPlanter", 1.25, 1.5, 5.33), 20.0, 70.0);
        assert_eq!(s, (5.33f64 * 3600.0).floor() as u64);
        assert!((e - (s as f64 * 1.25 / 864.0 * 10.0).round() / 10.0).abs() < 1e-9);
        // a plain planter (bonus under 20%): at most half an hour in automatic mode
        let (s, _) = harvest_plan("auto", ("PlasticPlanter", 1.0, 1.0, 2.0), 50.0, 70.0);
        assert!(s <= 3600);
        assert!(would_overflow(100.0, 0.0) && would_overflow(95.0, 20.0) && !would_overflow(50.0, 40.0));
    }
}
