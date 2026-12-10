//! Planters, ported from Natro Macro's manual planters (`mp_Planter`, `mp_PlantPlanter`,
//! `mp_HarvestPlanter`, `nm_OpenMenu`, `nm_InventorySearch` and the `%field%Planters` tables in
//! submacros/natro_macro.ahk and lib/, GPL-3.0, Natro Team).
//!
//! Game rules (BSS wiki, and the user): at most 3 planters down; one planter per field; one of
//! each type at a time; a planter can be collected once it has grown at least 0.1%; Paper,
//! Ticket, Festive and Sticker are used up, the rest come back to the inventory.
//!
//! Safety: E is pressed only on a planter prompt that names the slot's planter (OCR, or its
//! label captured on our client, `masks/planter_<name>.mask`), and only for a planter in one of
//! the three slots (the state file). A slot is the macro's own placement or one the user entered
//! on the dashboard; a planter in no slot is never harvested. `planter_avoid` only keeps the
//! macro from choosing a field itself.

use crate::nav::{Label, Nav};
use anyhow::{anyhow, bail, Result};
use bss_path::Action;
use bss_vision::search::{self, Template};
use bss_wl::keys;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Natro's planter names (`planternames`), file names of `natro-png/inventory/<Name>.png`.
pub const PLANTERS: [&str; 12] = [
    "PlasticPlanter", "CandyPlanter", "BlueClayPlanter", "RedClayPlanter", "TackyPlanter", "PesticidePlanter", "HeatTreatedPlanter",
    "HydroponicPlanter", "PetalPlanter", "PlanterOfPlenty", "PaperPlanter", "TicketPlanter",
];

/// Used up when collected (wiki): the macro never plants these unless told to.
pub const ONE_TIME: [&str; 2] = ["PaperPlanter", "TicketPlanter"];

/// "plastic", "Plastic Planter", "PlasticPlanter" -> "PlasticPlanter"
pub fn canonical(name: &str) -> Option<&'static str> {
    let k = name.to_ascii_lowercase().replace([' ', '-', '_'], "");
    PLANTERS.iter().copied().find(|p| {
        let pl = p.to_ascii_lowercase();
        pl == k || pl.trim_end_matches("planter") == k
    })
}

/// Natro's grow time (hours) for a planter in a field: its `%field%Planters` tables (4th column).
pub fn grow_hours(planter: &str, field: &str) -> Option<f64> {
    let row: &[(&str, f64)] = match field {
        "bamboo" => &[("HydroponicPlanter", 8.73), ("PetalPlanter", 12.45), ("PesticidePlanter", 6.25), ("PlanterOfPlenty", 16.0), ("BlueClayPlanter", 5.06), ("TackyPlanter", 8.0), ("CandyPlanter", 4.0), ("RedClayPlanter", 6.0), ("HeatTreatedPlanter", 12.0)],
        "blueflower" => &[("HydroponicPlanter", 8.93), ("PlanterOfPlenty", 16.0), ("TackyPlanter", 5.34), ("BlueClayPlanter", 5.12), ("PetalPlanter", 12.13), ("CandyPlanter", 4.0), ("RedClayPlanter", 6.0), ("PesticidePlanter", 10.0), ("HeatTreatedPlanter", 12.0)],
        "cactus" => &[("HeatTreatedPlanter", 9.88), ("PlanterOfPlenty", 16.0), ("RedClayPlanter", 5.42), ("HydroponicPlanter", 9.6), ("BlueClayPlanter", 5.34), ("PetalPlanter", 13.53), ("CandyPlanter", 4.0), ("TackyPlanter", 8.0), ("PesticidePlanter", 10.0)],
        "clover" => &[("HeatTreatedPlanter", 10.26), ("TackyPlanter", 5.34), ("PlanterOfPlenty", 16.0), ("RedClayPlanter", 5.53), ("HydroponicPlanter", 10.57), ("PetalPlanter", 12.07), ("BlueClayPlanter", 5.53), ("CandyPlanter", 4.0), ("PesticidePlanter", 10.0)],
        "coconut" => &[("PlanterOfPlenty", 10.67), ("CandyPlanter", 2.67), ("PetalPlanter", 9.68), ("HydroponicPlanter", 11.74), ("BlueClayPlanter", 5.94), ("HeatTreatedPlanter", 11.66), ("RedClayPlanter", 5.92), ("TackyPlanter", 8.0), ("PesticidePlanter", 10.0)],
        "dandelion" => &[("PetalPlanter", 9.84), ("TackyPlanter", 5.33), ("PlanterOfPlenty", 16.0), ("HydroponicPlanter", 11.45), ("BlueClayPlanter", 5.86), ("HeatTreatedPlanter", 11.68), ("RedClayPlanter", 5.92), ("CandyPlanter", 4.0), ("PesticidePlanter", 10.0)],
        "mountaintop" => &[("PlanterOfPlenty", 10.67), ("HeatTreatedPlanter", 9.6), ("RedClayPlanter", 5.34), ("HydroponicPlanter", 9.6), ("BlueClayPlanter", 5.34), ("CandyPlanter", 4.0), ("TackyPlanter", 8.0), ("PesticidePlanter", 10.0), ("PetalPlanter", 14.0)],
        "mushroom" => &[("HeatTreatedPlanter", 8.94), ("TackyPlanter", 5.34), ("PlanterOfPlenty", 16.0), ("PesticidePlanter", 10.0), ("CandyPlanter", 4.0), ("RedClayPlanter", 5.12), ("PetalPlanter", 12.1), ("BlueClayPlanter", 6.0), ("HydroponicPlanter", 12.0)],
        "pepper" => &[("PlanterOfPlenty", 10.67), ("HeatTreatedPlanter", 8.22), ("RedClayPlanter", 4.88), ("PetalPlanter", 13.47), ("CandyPlanter", 4.0), ("BlueClayPlanter", 6.0), ("TackyPlanter", 8.0), ("PesticidePlanter", 10.0), ("HydroponicPlanter", 12.0)],
        "pinetree" => &[("HydroponicPlanter", 8.46), ("PetalPlanter", 12.97), ("PlanterOfPlenty", 16.0), ("BlueClayPlanter", 4.96), ("TackyPlanter", 8.0), ("CandyPlanter", 4.0), ("RedClayPlanter", 6.0), ("PesticidePlanter", 10.0), ("HeatTreatedPlanter", 12.0)],
        "pineapple" => &[("PetalPlanter", 9.69), ("CandyPlanter", 2.67), ("PlanterOfPlenty", 16.0), ("PesticidePlanter", 10.0), ("TackyPlanter", 8.0), ("RedClayPlanter", 5.92), ("HeatTreatedPlanter", 11.66), ("HydroponicPlanter", 11.71), ("BlueClayPlanter", 5.93)],
        "pumpkin" => &[("PetalPlanter", 10.9), ("PlanterOfPlenty", 16.0), ("PesticidePlanter", 10.0), ("RedClayPlanter", 5.69), ("TackyPlanter", 8.0), ("HeatTreatedPlanter", 10.82), ("HydroponicPlanter", 10.86), ("BlueClayPlanter", 5.71), ("CandyPlanter", 4.0)],
        "rose" => &[("HeatTreatedPlanter", 8.52), ("PlanterOfPlenty", 16.0), ("PesticidePlanter", 10.0), ("RedClayPlanter", 4.98), ("CandyPlanter", 4.0), ("PetalPlanter", 12.85), ("BlueClayPlanter", 6.0), ("TackyPlanter", 8.0), ("HydroponicPlanter", 12.0)],
        "spider" => &[("PesticidePlanter", 6.25), ("PetalPlanter", 9.33), ("PlanterOfPlenty", 16.0), ("HeatTreatedPlanter", 12.0), ("CandyPlanter", 4.0), ("BlueClayPlanter", 6.0), ("RedClayPlanter", 6.0), ("TackyPlanter", 8.0), ("HydroponicPlanter", 12.0)],
        "strawberry" => &[("PesticidePlanter", 6.25), ("CandyPlanter", 2.67), ("PlanterOfPlenty", 16.0), ("HydroponicPlanter", 12.0), ("HeatTreatedPlanter", 8.93), ("BlueClayPlanter", 6.0), ("RedClayPlanter", 5.12), ("PetalPlanter", 12.13), ("TackyPlanter", 8.0)],
        "stump" => &[("PlanterOfPlenty", 10.67), ("HeatTreatedPlanter", 11.65), ("HydroponicPlanter", 8.73), ("PesticidePlanter", 10.0), ("CandyPlanter", 4.0), ("BlueClayPlanter", 5.06), ("PetalPlanter", 12.79), ("RedClayPlanter", 5.92), ("TackyPlanter", 8.0)],
        "sunflower" => &[("PetalPlanter", 10.44), ("TackyPlanter", 5.34), ("PlanterOfPlenty", 16.0), ("PesticidePlanter", 10.0), ("RedClayPlanter", 5.76), ("HeatTreatedPlanter", 11.08), ("HydroponicPlanter", 11.17), ("BlueClayPlanter", 5.79), ("CandyPlanter", 4.0)],
        _ => return None,
    };
    // the same in every field: Plastic 2 h, Paper 1 h, Ticket 2 h
    match planter {
        "PlasticPlanter" => Some(2.0),
        "PaperPlanter" => Some(1.0),
        "TicketPlanter" => Some(2.0),
        p => row.iter().find(|(n, _)| *n == p).map(|(_, h)| *h),
    }
}

// ------------------------------------------------------------------ state

fn now() -> u64 {
    crate::presence::load().time(crate::kill::unix_now())
}

/// The three planter slots (Natro's PlanterName/Field/HarvestTime 1..3), in
/// `~/.config/bss/planters`: one line per slot,
/// `slot=Planter field placed_at harvest_at nectar est user`. The slots are the one record of
/// what is down, whoever placed it: the macro's own placements and the ones the user enters on
/// the dashboard (`bssctl slot`, `user`) follow the same rules, so every slot is harvested when
/// its time is up and the freed slot is planted again by the macro's own choice.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub planter: String,
    pub field: String,
    pub placed_at: u64,
    pub harvest_at: u64,
    /// automatic mode: the nectar it was placed for and the % it is expected to add
    pub nectar: Option<String>,
    pub est: f64,
    /// entered (or its time changed) by the user: harvested at its time, early or not
    pub user: bool,
}

impl Placed {
    /// The same placement (a slot edited meanwhile is another one).
    pub fn same(&self, o: &Placed) -> bool {
        self.planter == o.planter && self.field == o.field && self.placed_at == o.placed_at
    }
}

/// Every planter a slot can hold: Natro's list and the two event planters (their prompts read
/// "Festive Planter" / "Sticker Planter"; the macro never places those itself).
pub const SLOT_PLANTERS: [&str; 14] = [
    "PlasticPlanter", "CandyPlanter", "BlueClayPlanter", "RedClayPlanter", "TackyPlanter", "PesticidePlanter", "HeatTreatedPlanter",
    "HydroponicPlanter", "PetalPlanter", "PlanterOfPlenty", "PaperPlanter", "TicketPlanter", "FestivePlanter", "StickerPlanter",
];

fn slot_planter(name: &str) -> Option<&'static str> {
    let k = name.to_ascii_lowercase().replace([' ', '-', '_'], "");
    SLOT_PLANTERS.iter().copied().find(|p| {
        let pl = p.to_ascii_lowercase();
        pl == k || pl.trim_end_matches("planter") == k
    })
}

/// Load the slots, change them and save them at once, so a long farm step (a walk, a harvest)
/// never writes back a copy older than an edit the user made meanwhile. Returns the new slots.
pub fn update_state(f: impl FnOnce(&mut BTreeMap<u32, Placed>)) -> Result<BTreeMap<u32, Placed>> {
    let mut s = load_state();
    let before = s.clone();
    f(&mut s);
    if s != before {
        save_state(&s)?;
    }
    Ok(s)
}

/// Put a placement into the first free slot (unless the user filled them meanwhile).
pub fn record_placed(p: Placed) -> Result<BTreeMap<u32, Placed>> {
    update_state(|s| {
        if s.values().any(|v| v.planter == p.planter || v.field == p.field) {
            return;
        }
        if let Some(slot) = (1..=3).find(|i| !s.contains_key(i)) {
            s.insert(slot, p);
        }
    })
}

/// A planter that landed in another field than meant (`Placing::Landed`): record it where it is,
/// harvested when full by Natro's table for that field.
pub fn record_landed(planter: &str, field: &str, placed_at: u64) -> Result<BTreeMap<u32, Placed>> {
    let row = crate::auto::table(field).iter().find(|t| t.0 == planter);
    let hours = grow_hours(planter, field).or(row.map(|t| t.3)).unwrap_or(12.0);
    let nm = row.map_or(1.0, |t| t.1);
    let secs = (hours * 3600.0) as u64;
    let est = ((secs as f64 * nm) / 864.0 * 10.0).round() / 10.0;
    let nectar = crate::auto::nectar_of(field).map(String::from);
    record_placed(Placed { planter: planter.into(), field: field.into(), placed_at, harvest_at: placed_at + secs, nectar, est, user: false })
}

/// `~/.config/bss/planter-ways`: where each field's planter way (`gtp-FIELD`) last ended, read from
/// the game's honey notice (`FIELD LANDED UNIX`; LANDED = FIELD when it arrived). Written by each
/// checked placement and by `bssctl nav planter-way FIELD`.
fn ways_file() -> PathBuf {
    state_file().with_file_name("planter-ways")
}

pub fn load_ways() -> BTreeMap<String, (String, u64)> {
    std::fs::read_to_string(ways_file())
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let v: Vec<&str> = l.split_whitespace().collect();
            Some((v.first()?.to_string(), (v.get(1)?.to_string(), v.get(2)?.parse().ok()?)))
        })
        .collect()
}

pub fn save_way(field: &str, landed: &str) -> Result<()> {
    let mut w = load_ways();
    w.insert(field.into(), (landed.into(), crate::kill::unix_now()));
    std::fs::create_dir_all(ways_file().parent().unwrap())?;
    std::fs::write(ways_file(), w.iter().map(|(f, (l, t))| format!("{f} {l} {t}\n")).collect::<String>())?;
    Ok(())
}

/// The field this field's planter way ended in within the last 24 h, when that was another field:
/// the macro does not plant there for a day (or until `bssctl nav planter-way FIELD` arrives).
/// Not for good: a lag spike can throw one walk off, and the record stays honest either way.
pub fn way_bad(field: &str) -> Option<String> {
    let now = crate::kill::unix_now();
    load_ways().get(field).filter(|(l, t)| l != field && t + 86_400 > now).map(|(l, _)| l.clone())
}

/// Drop a slot's record if it still holds this placement.
pub fn record_gone(slot: u32, p: &Placed) -> Result<BTreeMap<u32, Placed>> {
    update_state(|s| {
        if s.get(&slot).is_some_and(|v| v.same(p)) {
            s.remove(&slot);
        }
    })
}

/// Move a slot's harvest time if it still holds this placement.
pub fn record_retry(slot: u32, p: &Placed, at: u64) -> Result<BTreeMap<u32, Placed>> {
    update_state(|s| {
        if let Some(v) = s.get_mut(&slot).filter(|v| v.same(p)) {
            v.harvest_at = at;
        }
    })
}

/// The dashboard's slot editor (`bssctl slot N PLANTER FIELD HOURS`): the user says what is in
/// slot N and when to harvest it. Any planter, any field, as long as no other slot has the same
/// planter or field (the game's rules). Nothing in the game moves.
pub fn set_slot(slot: u32, planter: &str, field: &str, hours: f64) -> Result<Placed> {
    if !(1..=3).contains(&slot) {
        bail!("slot is 1..3");
    }
    let planter = slot_planter(planter).ok_or_else(|| anyhow!("unknown planter {planter}"))?;
    if !crate::nav::FIELDS.contains(&field) {
        bail!("unknown field {field}");
    }
    if !(0.0..=48.0).contains(&hours) {
        bail!("harvest time is 0..48 hours");
    }
    let old = load_state();
    if let Some((s, _)) = old.iter().find(|(s, v)| **s != slot && v.planter == planter) {
        bail!("{planter} is already in slot {s}");
    }
    if let Some((s, _)) = old.iter().find(|(s, v)| **s != slot && v.field == field) {
        bail!("slot {s} is already in {field}");
    }
    let now = unix_now();
    let secs = (hours * 3600.0).round() as u64;
    // the nectar it adds, from Natro's tables (`ba_SavePlacedPlanter`), so the automatic mode
    // counts it like its own
    let nectar = crate::auto::nectar_of(field).map(String::from);
    let nm = crate::auto::table(field).iter().find(|t| t.0 == planter).map_or(1.0, |t| t.1);
    let est = ((secs as f64 * nm) / 864.0 * 10.0).round() / 10.0;
    // the same planter in the same field keeps its placement time (only the time changed)
    let placed_at = old.get(&slot).filter(|v| v.planter == planter && v.field == field).map_or(now, |v| v.placed_at.min(now));
    let p = Placed { planter: planter.into(), field: field.into(), placed_at, harvest_at: now + secs, nectar, est, user: true };
    let s = update_state(|s| {
        s.insert(slot, p.clone());
    })?;
    crate::ghost::user_slots(&s)?;
    Ok(p)
}

/// The dashboard's "empty": the user says slot N holds nothing (harvested or picked up by hand).
pub fn clear_slot(slot: u32) -> Result<()> {
    if !(1..=3).contains(&slot) {
        bail!("slot is 1..3");
    }
    let s = update_state(|s| {
        s.remove(&slot);
    })?;
    crate::ghost::user_slots(&s)
}

fn state_file() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".config/bss/planters")
}

pub fn load_state() -> BTreeMap<u32, Placed> {
    std::fs::read_to_string(state_file())
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let (slot, rest) = l.split_once('=')?;
            let v: Vec<&str> = rest.split_whitespace().collect();
            Some((
                slot.trim().parse().ok()?,
                Placed {
                    planter: v.first()?.to_string(),
                    field: v.get(1)?.to_string(),
                    placed_at: v.get(2)?.parse().ok()?,
                    harvest_at: v.get(3)?.parse().ok()?,
                    nectar: v.get(4).filter(|s| **s != "-").map(|s| s.to_string()),
                    est: v.get(5).and_then(|s| s.parse().ok()).unwrap_or(0.0),
                    user: v.get(6) == Some(&"user"),
                },
            ))
        })
        .collect()
}

pub fn save_state(s: &BTreeMap<u32, Placed>) -> Result<()> {
    crate::ghost::remember(&load_state())?;
    crate::ghost::remember(s)?;
    let p = state_file();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp=p.with_extension(format!("{}.tmp",std::process::id()));
    std::fs::write(
        &tmp,
        s.iter()
            .map(|(k, v)| format!("{k}={} {} {} {} {} {} {}\n", v.planter, v.field, v.placed_at, v.harvest_at, v.nectar.as_deref().unwrap_or("-"), v.est, if v.user { "user" } else { "-" }))
            .collect::<String>(),
    )?;
    std::fs::rename(tmp,p)?;
    crate::ghost::committed(s)?;
    Ok(())
}

// ------------------------------------------------------------------ the item menu

fn png(rel: &str) -> Result<Template> {
    let dir = crate::nav::Assets::dir();
    // Natro's own file names are not all CamelCase: its Planter of Plenty picture is
    // inventory/planterofplenty.png, so every planter round failed on alt 4 (2026-11-30).
    let p = [dir.join(rel), dir.join(rel.to_ascii_lowercase())].into_iter().find(|p| p.exists()).unwrap_or_else(|| dir.join(rel));
    Template::load_png(p).map_err(|e| anyhow!("loading {rel}: {e}"))
}

fn ms(n: u64) {
    std::thread::sleep(Duration::from_millis(n));
}

/// The item list (Natro's `bitmaps["item"]` in the left column) is on screen.
pub fn items_open(n: &mut Nav) -> Result<bool> {
    let item = png("inventory/item.png")?;
    let r = (0, n.off_y + 150, 306, n.h - n.off_y - 150);
    let f = n.s.capture(Some(r))?;
    Ok(search::find(&f, &item, Some(r), 2).is_some())
}

/// Natro's `nm_OpenMenu("itemmenu")`: click the item menu's icon until the list shows.
pub fn open_items(n: &mut Nav) -> Result<bool> {
    for _ in 0..10 {
        if items_open(n)? {
            return Ok(true);
        }
        n.s.click(30, (n.off_y + 120) as u32)?;
        n.s.move_to(350, (n.off_y + 100) as u32)?;
        ms(500);
    }
    Ok(false)
}

/// Close the item menu (Natro's `nm_OpenMenu()`).
pub fn close_items(n: &mut Nav) -> Result<()> {
    for _ in 0..10 {
        if !items_open(n)? {
            return Ok(());
        }
        n.s.click(30, (n.off_y + 120) as u32)?;
        n.s.move_to(350, (n.off_y + 100) as u32)?;
        ms(500);
    }
    Ok(())
}

/// The planter's count in the item list, "available/owned" (e.g. "1/1"), read by OCR from the
/// white digits over its icon. Ours, not Natro's: when every copy is in the inventory, none is
/// planted. 2026-11-20: alt 2 kept three records (Pesticide/strawberry, Blue Clay/bamboo,
/// Plastic/blue flower) while all its planters showed 1/1, so it never planted again and walked
/// to empty spots every round ("NoPrompt"). Leaves the item list closed. None when unreadable.
pub fn inventory_count(n: &mut Nav, planter: &str) -> Result<Option<(u32, u32)>> {
    let Some((_, mut y)) = find_item(n, planter)? else {
        close_items(n)?;
        return Ok(None);
    };
    // the count is ~80 px below the title: near the bottom of the list it is cut off, so move
    // the list up one notch and find the title again
    if y + 90 > n.h - 20 {
        n.s.move_to(30, (n.off_y + 200) as u32)?;
        n.s.scroll(1)?;
        ms(400);
        match find_item(n, planter)? {
            Some((_, y2)) => y = y2,
            None => {
                close_items(n)?;
                return Ok(None);
            }
        }
    }
    // the digits sit over the icon's lower part: x 45..90, 50..75 px below the title's top
    // (measured on alt 2's Blue Clay, 2026-11-20); a little margin, no more of the icon. The
    // icon's cell ends at x 95: from x 96 the light description panel (#EAEEED) passes the
    // white test too, and with it Candy's "1/1" read "14" or "/1" (2026-11-27), so its record
    // never went stale. 57 px (x 38..94) reads "1/1".
    let (x0, y0, w, h) = (38, y + 44, 57, 38);
    let f = n.s.capture(Some((x0, y0, w, h)))?;
    close_items(n)?;
    let mut pgm = format!("P5\n{} {}\n255\n", w * 2, h * 2).into_bytes();
    for yy in 0..h * 2 {
        for xx in 0..w * 2 {
            let white = f.rgb(x0 + xx / 2, y0 + yy / 2).is_some_and(|c| c.iter().all(|v| *v >= 0xE0));
            pgm.push(if white { 0 } else { 255 });
        }
    }
    let p = std::env::temp_dir().join(format!("bss-count-{}-{planter}.pgm", std::process::id()));
    std::fs::write(&p, pgm)?;
    let out = std::process::Command::new("tesseract")
        .arg(&p)
        .arg("stdout")
        .args(["--psm", "7", "-c", "tessedit_char_whitelist=0123456789/"])
        .output();
    let _ = std::fs::remove_file(&p);
    let text = String::from_utf8_lossy(&out?.stdout).trim().to_string();
    n.say(format!("  {planter} in the item list: {text:?}"));
    Ok(parse_count(&text))
}

/// Ours (Natro assumes every planter is its own): Some((have, owned)) when every copy of this
/// permanent planter is in the inventory, so none is planted anywhere. A record is dropped only
/// on this AND no prompt in its field: the count cannot say where a copy is, and a missing
/// prompt alone is no proof (the search can miss). Replaces the dashboard's "I removed it".
/// One-time planters are used up when placed, so the inventory says nothing about them.
pub fn all_in_inventory(n: &mut Nav, planter: &str) -> Result<Option<(u32, u32)>> {
    if !PLANTERS.contains(&planter) || ONE_TIME.contains(&planter) {
        return Ok(None);
    }
    Ok(inventory_count(n, planter)?.filter(|(have, owned)| have >= owned))
}

/// "1/1" → (1, 1); OCR often drops the thin slash, so two bare digits "11" also mean 1/1.
/// Anything else → None.
pub fn parse_count(text: &str) -> Option<(u32, u32)> {
    let t = text.trim();
    if t.len() == 2 && t.chars().all(|c| c.is_ascii_digit()) {
        let (a, b) = (t[..1].parse::<u32>().ok()?, t[1..].parse::<u32>().ok()?);
        return (b > 0 && a <= b).then_some((a, b));
    }
    let (a, b) = t.split_once('/')?;
    let (a, b): (u32, u32) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    (b > 0 && a <= b).then_some((a, b))
}

/// Natro's `nm_InventorySearch(item, "up", 4)`: look, a few notches up, then from the bottom
/// of the list one notch up at a time (70 looks at most). Returns the top of the item's title.
///
/// Reference: our own capture of the title (`/usr/local/share/bss/inventory/<Name>.png`, a
/// 210x28 crop starting 4 px above the title; Natro's Candy, Red Clay and Pesticide pictures do
/// not match our client at any tolerance), else Natro's picture (Plastic, Blue Clay, Tacky match).
pub fn find_item(n: &mut Nav, name: &str) -> Result<Option<(i32, i32)>> {
    let own = crate::nav::Assets::dir().parent().map(|d| d.join("inventory").join(format!("{name}.png")));
    let (t, dy) = match own.and_then(|p| Template::load_png(p).ok()) {
        Some(t) => (t, 4),
        None => (png(&format!("inventory/{name}.png"))?, 0),
    };
    if !open_items(n)? {
        bail!("the item menu did not open");
    }
    let r = (0, n.off_y + 150, 306, n.h - n.off_y - 150);
    let wheel = |n: &mut Nav, notches: i32| -> Result<()> {
        n.s.move_to(30, (n.off_y + 200) as u32)?;
        for _ in 0..notches.abs() {
            n.s.scroll(notches.signum())?;
            ms(40);
        }
        Ok(())
    };
    for i in 1..=70 {
        let f = n.s.capture(Some(r))?;
        if let Some((x, y)) = search::find(&f, &t, Some(r), 10) {
            return Ok(Some((x, y + dy)));
        }
        match i {
            1..=4 => wheel(n, -1)?,
            5 => wheel(n, 100)?, // to the bottom
            _ => wheel(n, -1)?,
        }
        ms(450);
    }
    Ok(None)
}

/// Drag with the left button (Natro's `MouseClickDrag`).
fn drag(n: &mut Nav, from: (i32, i32), to: (i32, i32)) -> Result<()> {
    n.s.move_to(from.0 as u32, from.1 as u32)?;
    ms(80);
    n.s.button(keys::BTN_LEFT, true)?;
    for i in 1..=12 {
        ms(30);
        n.s.move_to((from.0 + (to.0 - from.0) * i / 12) as u32, (from.1 + (to.1 - from.1) * i / 12) as u32)?;
    }
    ms(120);
    n.s.button(keys::BTN_LEFT, false)
}

/// Click Natro's Yes/No button ("general/yes.png"/"no.png") in the middle of the screen, if it is
/// there. Returns whether it was.
fn click_button(n: &mut Nav, which: &str, tries: u32) -> Result<bool> {
    let t = png(&format!("general/{which}.png"))?;
    let r = (n.w / 2 - 250, n.h / 2 - 52, 500, 150);
    for _ in 0..tries {
        let f = n.s.capture(Some(r))?;
        if let Some((x, y)) = search::find(&f, &t, Some(r), 2) {
            n.s.move_to((x + t.w / 2) as u32, (y + t.h / 2) as u32)?;
            ms(150);
            n.s.click((x + t.w / 2) as u32, (y + t.h / 2) as u32)?;
            ms(100);
            n.s.move_to(350, (n.off_y + 100) as u32)?;
            return Ok(true);
        }
        ms(100);
    }
    Ok(false)
}

// ------------------------------------------------------------------ placing and harvesting

#[derive(Debug)]
pub enum Placing {
    LimitReached,
    GhostsPending,
    Placed,
    NotInInventory,
    NoConfirm,
    /// Yes was clicked but no planter prompt appeared: not recorded as placed
    Unconfirmed,
    /// a prompt is already up where the planter would go (a planter, e.g. the user's own)
    SpotTaken(Label),
    /// placed, but the game's honey notice names another field: the planter way ended there
    /// (alt 4's "rose" Heat-Treated stood in bamboo, 2026-11-30)
    Landed(String),
}

/// Natro's `mp_PlantPlanter`: reset, item menu, find the planter, walk to the field (`gtp-`),
/// drag the planter out, click Yes. `out` is the field's `gtp-` path.
pub fn place(n: &mut Nav, planter: &str, field:&str, out: &[Action], grow_hours: f64) -> Result<Placing> {
    place_checked(n,planter,field,out,grow_hours,false)
}

/// Natro's inventory-after-missed-planter check, verified by actual placement rather
/// than treating an inventory title as proof that an occupied slot was free.
pub fn retry_placement(n:&mut Nav,planter:&str,field:&str,out:&[Action],hours:f64)->Result<Placing> {
    if !crate::ghost::retry_allowed(&n.cfg,planter,field) {return Ok(Placing::GhostsPending);}
    place_checked(n,planter,field,out,hours,true)
}

fn place_checked(n:&mut Nav,planter:&str,field:&str,out:&[Action],grow_hours:f64,retry:bool)->Result<Placing> {
    if n.cfg.planter_avoid.iter().any(|f|f==field) {bail!("protected field; planting refused");}
    let state=load_state();
    // the slots are the whole record (Natro): three down, one of each type, one per field
    if state.len()>=3 || state.values().any(|p|p.planter==planter || p.field==field) {return Ok(Placing::GhostsPending);}
    n.go_home()?;
    n.shift_lock_off()?;
    // look first, so a missing planter costs no walk
    if find_item(n, planter)?.is_none() {
        close_items(n)?;
        return Ok(Placing::NotInInventory);
    }
    n.key_delay = 0;
    n.run_actions(out)?;
    n.release();
    ms(500);
    let here = n.prompts()?.label;
    if here != Label::None {
        close_items(n)?;
        return Ok(Placing::SpotTaken(here));
    }
    let Some(pos) = find_item(n, planter)? else {
        close_items(n)?;
        return Ok(Placing::NotInInventory);
    };
    // Write the intended type/field before interacting, so a crash after Yes cannot
    // silently leave an unrecorded planter. Failed attempts remain explicitly uncertain.
    crate::ghost::uncertain_placement(planter,field)?;
    // Natro drags from the item's icon (left column, a little below the name) to the middle
    for _ in 0..10 {
        drag(n, (30, pos.1 + 40), (n.w / 2, n.h / 2))?;
        ms(200);
        if click_button(n, "yes", 10)? {
            close_items(n)?;
            // Natro's lower-right 3Planters.png notice, same variance 30. A failed
            // drag/Yes alone is not a confirmed full-capacity notice.
            let notice=crate::nav::Assets::dir().parent().unwrap().join("planter-notices/3Planters.png");
            if let Ok(t)=Template::load_png(notice) {
                for _ in 0..10 {
                    let r=(n.w-500,n.h-200,500,200);let f=n.s.capture(Some(r))?;
                    if search::find(&f,&t,Some(r),30).is_some() {if !retry {crate::ghost::rejected_placement(field)?;}crate::ghost::report(3)?;return Ok(Placing::LimitReached);}
                    ms(100);
                }
            }
            // Current-client text fallback when the copied Natro notice differs.
            if full_capacity_notice(&crate::ghost::notice_lines(n)?.join("\n")) {
                if !retry {crate::ghost::rejected_placement(field)?;}crate::ghost::report(3)?;return Ok(Placing::LimitReached);
            }
            // A "Yes" is not proof: in a field that already has a planter the game refuses
            // after it (a red flash; 2026-11-14, the user's Festive in sunflower). Only a
            // planter prompt showing up where we stand counts as placed. The prompt appears
            // once the planter has grown 0.1% (Red Clay in mushroom: ~18 s), so wait that long.
            let wait = Duration::from_secs_f64(grow_hours * 3.6 + 8.0).min(Duration::from_secs(90));
            let t0 = Instant::now();
            while t0.elapsed() < wait {
                let prompt=n.prompts()?;
                if prompt.e || prompt.label != Label::None {
                    let text=crate::quest::prompt_text(n)?;
                    if crate::ghost::prompt_name(&text).as_deref()==Some(planter) || n.planter_label(planter)? {
                        // Natro trusts its path. Ours reads where it ended: the game's
                        // "+Honey (from ... Field)" notice while swinging the tool, so a record
                        // never names a field the planter is not in.
                        return Ok(match crate::ghost::field_here(n, field)? {
                            Some(here) if here != field => {
                                save_way(field, &here)?;
                                Placing::Landed(here)
                            }
                            Some(_) => {
                                save_way(field, field)?;
                                Placing::Placed
                            }
                            None => Placing::Placed,
                        });
                    }
                }
                ms(300);
            }
            crate::ghost::uncertain_placement(planter,field)?;
            return Ok(Placing::Unconfirmed);
        }
    }
    close_items(n)?;
    Ok(Placing::NoConfirm)
}

#[derive(Debug)]
pub enum Harvest {
    Unconfirmed,
    Harvested,
    /// the game asked "not fully grown?" and we said No (waiting for full)
    NotFull,
    NoPrompt,
    /// a prompt is up but it is not this planter's (another planter, or its label is not learned)
    NotOurs(Label),
}

/// Natro's `mp_HarvestPlanter`: reset, walk to the field (`gtp-`), E on our planter's prompt,
/// then answer the "not fully grown" question: Yes when `early` (harvest now), No otherwise.
pub fn harvest(n: &mut Nav, planter: &str, field:&str, out: &[Action], early: bool) -> Result<Harvest> {
    n.go_home()?;
    n.shift_lock_off()?;
    n.key_delay = 0;
    n.run_actions(out)?;
    n.release();
    let t0 = Instant::now();
    // any E prompt: Natro's E-key picture or our box check (the see-through label box can fail
    // our "clearly blue" test over red flowers, e.g. strawberry: "NoPrompt" there, 2026-11-15)
    let mut seen = false;
    while t0.elapsed() < Duration::from_secs(3) {
        let p = n.prompts()?;
        if p.e || p.label != Label::None {
            seen = true;
            break;
        }
        ms(200);
    }
    let searched=!seen;
    if searched {seen=search_for_e(n)?;}
    if !seen {
        return Ok(Harvest::NoPrompt);
    }
    // the prompt can still be appearing when it is first seen: give the label time to settle
    // Ours: the prompt read by OCR must name this planter ("Candy Planter"). The learned masks
    // only know the growing prompt; a full-grown one ("NotOurs" for Candy at 132 %, 2026-11-15)
    // reads differently. The mask check stays as a second way in.
    let want: String = planter.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
    let t1 = Instant::now();
    let mut ours = false;
    while !ours && t1.elapsed() < Duration::from_millis(3000) {
        let text = crate::quest::prompt_text(n)?;
        let low: String = text.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
        let safe=if low.contains("trade") {"trade prompt"}else{text.as_str()};
        n.say(format!("  planter prompt: {safe:?}"));
        ours = (low.contains(&want) && !low.contains("trade")) || n.planter_label(planter)?;
        if !ours {
            ms(300);
        }
    }
    if !ours {
        return Ok(Harvest::NotOurs(n.prompts()?.label));
    }
    // Natro's expanding search may cross field edges. Never take a protected planter
    // just because its type matches a stale placement record in a neighbouring field.
    if searched {
        if !crate::ghost::verify_field(n,field)? {return Ok(Harvest::Unconfirmed);}
        let text=crate::quest::prompt_text(n)?;
        if crate::ghost::prompt_name(&text).as_deref()!=Some(planter) && !n.planter_label(planter)? {return Ok(Harvest::Unconfirmed);}
    }
    n.tap_ms("e", 100)?;
    ms(600);
    // a planter that is not full asks first (Natro: No when waiting for full, else Yes)
    if click_button(n, if early { "yes" } else { "no" }, 10)? && !early {
        return Ok(Harvest::NotFull);
    }
    // A recognised E press alone is not harvest proof. Require the nearby prompt to
    // disappear before forgetting the slot; an unread dialog keeps it tracked.
    let mut absent=0;
    for _ in 0..10 {
        if !view_back(n,planter,field)? {bail!("game not visible after planter interaction");}
        absent=if n.prompts()?.e {0}else{absent+1};
        if absent>=2 {break;}
        ms(300);
    }
    if absent<2 {return Ok(Harvest::Unconfirmed);}
    // Natro's loot after a harvest (GatherPlanterLoot): 1 s, 7 tiles back and right, then
    // nm_loot(9, 5, "left") (no tool click)
    ms(1000);
    let mut moves = vec![crate::kill::Mv::Walk(7.0, "s+d")];
    moves.extend(crate::kill::nm_loot(9.0, 5, "a"));
    let r = crate::kill::run_moves(n, &moves);
    n.release();
    r?;
    Ok(Harvest::Harvested)
}

/// The game view after a planter's E (and Yes). The top bar can read dim for a moment there
/// (2026-11-29: ~25 times since 11-18, ~15 % of harvests). Each time the planter really was
/// harvested and its nectar came in, but bailing at once kept the record, so the next round
/// found no prompt and dropped it as stale (the "vanished" planters). So wait up to 10 s for
/// the view to come back; the first dim frame goes to ~/.cache/bss/planter-dim/ (newest 10)
/// and the wait is logged as one JSON line.
fn view_back(n:&mut Nav,planter:&str,field:&str)->Result<bool> {
    if n.in_game()? {return Ok(true);}
    let _=dim_shot(n);
    let t=Instant::now();
    let back=loop {
        ms(300);
        if n.in_game()? {break true;}
        if t.elapsed()>=Duration::from_secs(10) {break false;}
    };
    let secs=(t.elapsed().as_secs_f64()*10.0).round()/10.0;
    println!("{}",serde_json::json!({"planter_dim":{"planter":planter,"field":field,"secs":secs,"back":back}}));
    Ok(back)
}

fn dim_shot(n:&mut Nav)->Result<()> {
    let home=std::env::var("HOME").unwrap_or_else(|_|".".into());
    let dir=std::path::PathBuf::from(home).join(".cache/bss/planter-dim");
    std::fs::create_dir_all(&dir)?;
    let mut old:Vec<std::path::PathBuf>=std::fs::read_dir(&dir)?.filter_map(|e|e.ok().map(|e|e.path())).collect();
    old.sort();
    for p in old.iter().take(old.len().saturating_sub(9)) {let _=std::fs::remove_file(p);}
    n.s.capture(None)?.save_png(format!("{}/{}.png",dir.display(),now()))?;
    Ok(())
}

/// Natro nm_searchForE: expanding 3*i walks, two right rotations per leg, 90s maximum.
/// Stops on the E picture, then backs up 1.5 tiles if it overran. Never presses E.
pub fn search_for_e(n:&mut Nav)->Result<bool> {spiral_for_e(n,false)}

/// Ours, for the ghost search only (Natro has none): the same spiral, but it ends when a leg
/// has left the field (a 2 s tool swing brings no pollen). Natro searches where it placed the
/// planter, so it rarely gets past the first loops; on a field without a planter the spiral ran
/// all 16 legs, up to 24 tiles, far off narrow fields such as dandelion (alt 4, 2026-11-30).
/// When the first swing brings no pollen either (a full bag) it is Natro's search unchanged.
pub fn search_field_for_e(n:&mut Nav)->Result<bool> {spiral_for_e(n,true)}

fn spiral_for_e(n:&mut Nav,in_field:bool)->Result<bool> {
    if n.prompts()?.e {return Ok(true);}
    let bounded=in_field && n.gather_probe(2.0)?;
    let limit=Instant::now()+Duration::from_secs(90);
    for i in 1..=8 {for _ in 0..2 {
        if Instant::now()>=limit {return Ok(false);}
        if n.walk_find_e(3.0*i as f64,limit)? {
            for _ in 0..9 {ms(500);if n.prompts()?.e {return Ok(true);}n.walk(1.5,&["s"])?;}
            return Ok(false);
        }
        if bounded && !n.gather_probe(2.0)? {
            n.say(format!("  search left the field on a {}-tile leg",3*i));
            return Ok(false);
        }
        n.taps(".",2)?;
    }}
    Ok(false)
}

fn full_capacity_notice(text:&str)->bool {
    let s:String=text.chars().filter(|c|c.is_ascii_alphanumeric()).flat_map(char::to_lowercase).collect();
    s.contains("3planters") && !s.contains("trade") && (s=="3planters" || s.contains("canonly") || s.contains("already") || s.contains("maximum"))
}

pub fn unix_now() -> u64 {
    now()
}

/// The alt's planter slots from its settings: `planters=Name@field,...` (up to 3).
pub fn wanted(cfg: &crate::nav::AltConf) -> Vec<(u32, String, String)> {
    cfg.planters
        .iter()
        .take(3)
        .enumerate()
        .filter_map(|(i, s)| {
            let (p, f) = s.split_once('@')?;
            Some((i as u32 + 1, canonical(p)?.to_string(), f.to_string()))
        })
        .collect()
}

/// Harvest every slot whose time is up (Natro's `mp_HarvestPlanter` per slot), whoever put it
/// there, and look at slots the inventory sweep found back (`look`, waiting for full). `slots`
/// is the round's view of the slots (the automatic mode may have moved a harvest time forward).
/// Early harvest ("Yes" to "not fully grown?"): a slot the user timed always, the macro's own
/// when `macro_early` and its growth time is known. Returns how many slots it acted on.
pub fn harvest_due(n: &mut Nav, load_gtp: &dyn Fn(&str) -> Result<Vec<Action>>, slots: &BTreeMap<u32, Placed>, look: &BTreeMap<u32, (u32, u32)>, macro_early: bool, lines: &mut Vec<String>) -> Result<usize> {
    let at = now();
    let due: Vec<(u32, Placed)> = slots.iter().filter(|(s, p)| at >= p.harvest_at || look.contains_key(s)).map(|(s, p)| (*s, p.clone())).collect();
    let mut acted = 0;
    for (slot, p) in due {
        // edited or emptied on the dashboard since the round began
        if !load_state().get(&slot).is_some_and(|v| v.same(&p)) {
            continue;
        }
        // not due yet: only looking (the inventory sweep found it back), so wait for full
        let only_look = at < p.harvest_at;
        let early = !only_look && (p.user || (macro_early && !crate::presence::uncertain(p.placed_at)));
        let r = harvest(n, &p.planter, &p.field, &load_gtp(&p.field)?, early)?;
        lines.push(format!("{{\"planter\":\"{}\",\"field\":\"{}\",\"slot\":{slot},\"harvest\":\"{r:?}\"}}", p.planter, p.field));
        // no prompt and every copy back in the inventory: removed by hand, drop it
        let stale = match r {
            Harvest::NoPrompt => match look.get(&slot) {
                Some(c) => Some(*c),
                None => all_in_inventory(n, &p.planter)?,
            },
            _ => None,
        };
        if let Some((have, owned)) = stale {
            lines.push(format!("{{\"planter\":\"{}\",\"field\":\"{}\",\"stale\":\"all in the inventory ({have}/{owned})\"}}", p.planter, p.field));
        }
        close_items(n)?;
        if matches!(r, Harvest::Harvested) || stale.is_some() {
            record_gone(slot, &p)?;
            crate::ghost::harvested(&p.field)?;
            acted += 1;
        } else if !only_look {
            // A missed prompt is uncertain (the search can miss): keep the slot, look again in 10 min.
            record_retry(slot, &p, at + 600)?;
            acted += 1;
        }
    }
    Ok(acted)
}

/// Natro's `mp_Planter` for one round of the farm: harvest the slots whose time is up, then
/// plant the alt's planters (`planters=Name@field,...`) that are not down yet into free slots.
/// One JSON line per action.
pub fn tend(n: &mut Nav, load_gtp: &dyn Fn(&str) -> Result<Vec<Action>>) -> Result<Vec<String>> {
    let cfg = n.cfg.clone();
    let mut lines = vec![];
    let look = if cfg.planters.is_empty() {
        BTreeMap::new()
    } else {
        let (look, more) = crate::ghost::inventory_sweep(n, load_gtp)?;
        lines.extend(more);
        look
    };
    let early = cfg.planter_harvest != "full";
    let interval_h: f64 = cfg.planter_harvest.parse().unwrap_or(0.0);
    harvest_due(n, load_gtp, &load_state(), &look, early, &mut lines)?;
    for (_, p, field) in wanted(&cfg) {
        if cfg.planter_avoid.contains(&field) || !cfg.planters_owned.iter().any(|o| o == &p) {
            continue;
        }
        if let Some(other) = way_bad(&field) {
            lines.push(format!("{{\"planter\":\"{p}\",\"field\":\"{field}\",\"skip\":\"its planter way ended in {other}\"}}"));
            continue;
        }
        let state = load_state();
        // three down; one of each type, one per field (game rules)
        if state.len() >= 3 || state.values().any(|s| s.planter == p || s.field == field) {
            continue;
        }
        let Some(hours) = grow_hours(&p, &field) else { continue };
        let at = now();
        let r = place(n, &p, &field, &load_gtp(&field)?, hours)?;
        lines.push(format!("{{\"planter\":\"{p}\",\"field\":\"{field}\",\"place\":\"{r:?}\"}}"));
        match r {
            Placing::Placed => {
                let wait = if early { interval_h.min(hours) } else { hours };
                record_placed(Placed { planter: p.clone(), field: field.clone(), placed_at: at, harvest_at: at + (wait * 3600.0) as u64, nectar: None, est: 0.0, user: false })?;
            }
            Placing::Landed(here) => {
                record_landed(&p, &here, at)?;
            }
            _ => {}
        }
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_times() {
        assert_eq!(parse_count("1/1"), Some((1, 1)));
        assert_eq!(parse_count(" 0/1\n"), Some((0, 1)));
        assert_eq!(parse_count("2/3"), Some((2, 3)));
        assert_eq!(parse_count("11"), Some((1, 1)));
        assert_eq!(parse_count("01"), Some((0, 1)));
        assert_eq!(parse_count("111"), None);
        assert_eq!(parse_count("3/1"), None);
        assert!(full_capacity_notice("You can only have 3 Planters at a time."));
        assert!(full_capacity_notice("3 Planters already placed!"));
        assert!(!full_capacity_notice("You own 3 Planters"));
        assert!(!full_capacity_notice("3 Planters harvested"));
        assert_eq!(canonical("plastic"), Some("PlasticPlanter"));
        assert_eq!(canonical("Blue Clay Planter"), Some("BlueClayPlanter"));
        assert_eq!(canonical("Planter of Plenty"), Some("PlanterOfPlenty"));
        assert_eq!(canonical("festive"), None);
        assert_eq!(grow_hours("PlasticPlanter", "sunflower"), Some(2.0));
        assert_eq!(grow_hours("CandyPlanter", "strawberry"), Some(2.67));
        assert_eq!(grow_hours("TackyPlanter", "sunflower"), Some(5.34));
        assert!(ONE_TIME.iter().all(|p| PLANTERS.contains(p)));
    }
}
