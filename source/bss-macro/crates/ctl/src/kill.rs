//! Killing monsters, ported from Natro Macro's bug run (`nm_Bugrun`, `nm_BugrunInterrupt` and
//! `nm_HealthDetection` in submacros/natro_macro.ahk, GPL-3.0, Natro Team).
//!
//! Per field, as Natro: reset and way out (or Natro's walk over from the previous bug field),
//! look for health bars for 3 s; if there are some, tilt the camera up, hold the tool, and wait
//! until no bar has been seen for a while (Natro's "wait to kill" loops); turn the camera back.
//! Nothing found: one more try, from a reset. Then Natro's loot walk for that field (tool held),
//! which ends where Natro's walk to the next bug field starts. Each monster's respawn timer
//! (Natro's, without the Monster Respawn Time stat) starts when its fields are done.
//!
//! Not ported yet: the werewolf's and scorpions' dodging square during the fight (we stand
//! still, so their loot walks skip Natro's first two legs, which only come back from that
//! square), the bosses (King Beetle, Tunnel Bear, Stump Snail, Coconut Crab, Commando Chick),
//! quests' kill steps, and the token-link early stop of `nm_loot`.

use crate::nav::{AltConf, Nav};
use anyhow::{bail, Result};
use bss_path::Action;
use bss_wl::keys;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub struct Monster {
    pub key: &'static str,
    pub name: &'static str,
    /// Natro's fields for it, in its order
    pub fields: &'static [&'static str],
    /// Natro's respawn wait, seconds
    pub respawn: u64,
}

/// Natro's bug run, in Natro's order.
pub const BUGS: [Monster; 6] = [
    Monster { key: "spider", name: "Spider", fields: &["spider"], respawn: 1830 },
    Monster { key: "ladybugs", name: "Ladybugs", fields: &["strawberry", "mushroom", "clover"], respawn: 330 },
    Monster { key: "rhinobeetles", name: "Rhino Beetles", fields: &["clover", "blueflower", "bamboo", "pineapple"], respawn: 330 },
    Monster { key: "mantis", name: "Mantis", fields: &["pineapple", "pinetree"], respawn: 1230 },
    Monster { key: "werewolf", name: "Werewolf", fields: &["pumpkin"], respawn: 3630 },
    Monster { key: "scorpions", name: "Scorpions", fields: &["rose"], respawn: 1230 },
];

/// Natro's bosses: settings only for now.
pub const BOSSES: [(&str, &str); 5] = [
    ("kingbeetle", "King Beetle"),
    ("tunnelbear", "Tunnel Bear"),
    ("stumpsnail", "Stump Snail"),
    ("coconutcrab", "Coconut Crab"),
    ("commandochick", "Commando Chick"),
];

pub fn known(key: &str) -> bool {
    BUGS.iter().any(|m| m.key == key) || BOSSES.iter().any(|(k, _)| *k == key)
}

/// Natro's per-field rules: fewest bees (HiveBees) it goes there with, and its "wait to kill" loops.
fn field_rule(field: &str) -> (u32, u32) {
    match field {
        "spider" => (5, 30),
        "strawberry" => (5, 10),
        "mushroom" | "clover" => (0, 10),
        "blueflower" => (0, 12),
        "bamboo" => (5, 15),
        "pineapple" => (10, 20),
        "pinetree" => (15, 20),
        "pumpkin" => (15, 25),
        "rose" => (15, 17),
        _ => (0, 10),
    }
}

// ------------------------------------------------------------------ timers

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn timers_file() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".config/bss/kills")
}

/// Last kill (unix seconds) per monster, in `~/.config/bss/kills` (Natro's LastBugrun*).
pub fn load_timers() -> BTreeMap<String, u64> {
    std::fs::read_to_string(timers_file())
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('=').and_then(|(k, v)| Some((k.trim().to_string(), v.trim().parse().ok()?))))
        .collect()
}

fn save_timers(t: &BTreeMap<String, u64>) -> Result<()> {
    let p = timers_file();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(p, t.iter().map(|(k, v)| format!("{k}={v}\n")).collect::<String>())?;
    Ok(())
}

/// The monsters the alt kills (its `kill` setting) whose respawn time is over.
pub fn due<'a>(cfg: &AltConf, timers: &BTreeMap<String, u64>, at: u64) -> Vec<&'a Monster> {
    BUGS.iter()
        .filter(|m| cfg.kill.iter().any(|k| k == m.key))
        .filter(|m| at.saturating_sub(timers.get(m.key).copied().unwrap_or(0)) > m.respawn)
        .collect()
}

/// The order of Natro's bug run: its walks from one field to the next depend on it (werewolf's
/// pumpkin comes between the two mantis fields).
const NATRO_ORDER: [&str; 10] = ["spider", "strawberry", "mushroom", "clover", "blueflower", "bamboo", "pineapple", "pumpkin", "pinetree", "rose"];

/// The fields to visit for these monsters: each once, in Natro's order, only those the alt has
/// enough bees for.
pub fn fields_for(monsters: &[&Monster], bees: u32) -> Vec<&'static str> {
    NATRO_ORDER
        .iter()
        .copied()
        .filter(|f| bees >= field_rule(f).0 && monsters.iter().any(|m| m.fields.contains(f)))
        .collect()
}

// ------------------------------------------------------------------ Natro's walks

/// One step of a Natro walk: `nm_Walk(tiles, keys)` (`nm_Move(ms)` is ms/1000*4.5 tiles: 18
/// studs a second at MoveSpeedFactor 18/speed), camera turns, a pause, or the bamboo-to-pineapple
/// hop (forward held, jump, forward released).
#[derive(Clone, Copy, Debug)]
pub enum Mv {
    Walk(f64, &'static str),
    Turn(&'static str, u32),
    Sleep(u64),
    Hop,
}
use Mv::*;

/// Natro's `nm_loot(length, reps, direction)`.
pub fn nm_loot(length: f64, reps: u32, dir: &'static str) -> Vec<Mv> {
    let mut v = vec![];
    for _ in 0..reps {
        v.extend([Walk(length, "w"), Walk(1.5, dir), Walk(length, "s"), Walk(1.5, dir)]);
    }
    v
}

/// `n` times these steps.
fn times(n: u32, steps: &[Mv]) -> Vec<Mv> {
    (0..n).flat_map(|_| steps.iter().copied()).collect()
}

/// Natro's loot walk after the kill at a field (`BugrunXLoot`), in nm_Bugrun's order.
pub fn loot(field: &str) -> Vec<Mv> {
    let mut v: Vec<Mv> = vec![];
    match field {
        "spider" => {
            v.push(Walk(3.0, "d"));
            v.extend(times(3, &[Walk(9.0, "w"), Walk(1.5, "a"), Walk(9.0, "s"), Walk(1.5, "a")]));
            v.push(Walk(6.0, "s"));
        }
        "strawberry" => {
            v.extend([Walk(2.0, "s"), Walk(8.0, "d+s")]);
            v.extend(times(2, &[Walk(14.0, "w"), Walk(1.5, "a"), Walk(14.0, "s"), Walk(1.5, "a")]));
            v.push(Walk(14.0, "w"));
        }
        "mushroom" => {
            v.extend([Walk(5.0, "d+s"), Walk(2.0, "d")]);
            v.extend(nm_loot(9.0, 4, "a"));
        }
        "clover" => {
            v.extend([Walk(4.0, "d"), Walk(8.0, "w"), Walk(1.5, "a"), Walk(8.0, "s"), Walk(1.5, "a"), Walk(8.0, "w"), Walk(1.5, "a"), Walk(16.0, "s")]);
            v.extend(times(2, &[Walk(1.5, "a"), Walk(8.0, "w"), Walk(1.5, "a"), Walk(8.0, "s")]));
        }
        "blueflower" => {
            v.extend([Walk(2.0, "s"), Walk(5.0, "d+s")]);
            v.extend(nm_loot(8.0, 3, "a"));
        }
        "bamboo" => {
            v.extend([Walk(9.0, "s"), Walk(1.5, "d")]);
            v.extend(times(2, &[Walk(18.0, "w"), Walk(1.5, "a"), Walk(18.0, "s"), Walk(1.5, "a")]));
            v.push(Walk(18.0, "w"));
        }
        "pineapple" => {
            v.push(Walk(4.5, "s+d"));
            v.extend(nm_loot(13.5, 5, "a"));
        }
        "pumpkin" => {
            v.extend([Walk(4.0, "s"), Walk(6.0, "s+a")]);
            v.extend(times(4, &[Walk(14.0, "w"), Walk(1.5, "d"), Walk(14.0, "s"), Walk(1.5, "d")]));
            v.push(Walk(14.0, "w"));
        }
        "pinetree" => {
            v.extend([Walk(10.0, "s"), Walk(1.5, "a")]);
            v.extend(times(3, &[Walk(10.0, "w"), Walk(1.5, "a"), Walk(10.0, "s"), Walk(1.5, "a")]));
            v.extend([Walk(20.0, "w"), Walk(1.5, "d"), Walk(10.0, "s")]);
            v.extend(times(3, &[Walk(1.5, "d"), Walk(10.0, "w"), Walk(1.5, "d"), Walk(10.0, "s")]));
        }
        "rose" => {
            v.extend([Walk(2.0, "w"), Walk(10.0, "w+a")]);
            v.extend(times(4, &[Walk(16.0, "s"), Walk(1.5, "d"), Walk(16.0, "w"), Walk(1.5, "d")]));
            v.extend([Walk(16.0, "s"), Walk(6.0, "w+a")]);
        }
        _ => {}
    }
    v
}

/// Natro's walk from one bug field to the next (its "bypass"), from where the previous field's
/// loot walk ends. `walk_method`: Natro walks pine tree to rose only for alts that walk.
pub fn between(prev: &str, next: &str, walk_method: bool) -> Option<Vec<Mv>> {
    Some(match (prev, next) {
        ("spider", "strawberry") => vec![Walk(30.0, "a"), Turn(",", 2)],
        ("strawberry", "mushroom") => vec![Walk(12.0, "a"), Walk(16.0, "s"), Walk(16.0, "s+a")],
        ("clover", "blueflower") => vec![Sleep(5000), Walk(22.0, "s"), Turn(",", 2), Walk(10.0, "s")],
        ("bamboo", "pineapple") => vec![Walk(4.5, "w+d"), Walk(38.25, "w"), Walk(11.25, "a"), Walk(24.75, "d"), Hop, Turn(",", 2), Walk(63.0, "w")],
        ("pumpkin", "pinetree") => vec![Walk(6.75, "w+a"), Walk(27.0, "a")],
        ("pinetree", "rose") if walk_method => vec![Turn(",", 4), Walk(18.0, "d"), Walk(9.0, "a"), Walk(78.75, "w"), Turn(".", 2)],
        _ => return None,
    })
}

/// Run a Natro walk.
pub fn run_moves(n: &mut Nav, moves: &[Mv]) -> Result<()> {
    for m in moves {
        match *m {
            Walk(tiles, keys) => {
                let k: Vec<&str> = keys.split('+').collect();
                n.walk(tiles, &k)?;
            }
            Turn(key, times) => n.taps(key, times)?,
            Sleep(ms) => std::thread::sleep(Duration::from_millis(ms)),
            Hop => {
                n.keys_down(&["w"], true)?;
                std::thread::sleep(Duration::from_millis(200));
                n.tap_ms("space", 100)?;
                std::thread::sleep(Duration::from_millis(800));
                n.keys_down(&["w"], false)?;
            }
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ one field

pub struct FieldKill {
    pub found: bool,
    pub cleared: bool,
    pub tries: u32,
    pub secs: f64,
    /// where a bar was last seen (screen pixel), for checking what was matched
    pub last_bar: Option<(i32, i32)>,
    /// we got to the field (by a way out or by Natro's walk from the previous field)
    pub at_field: bool,
    /// the first try was Natro's walk from the previous field
    pub walked_over: bool,
}

/// `BSS_KILL_SHOTS=DIR`: save a 240x120 crop around a bar that was matched.
fn bar_shot(n: &mut Nav, field: &str, at: (i32, i32)) -> Result<()> {
    let Some(dir) = std::env::var_os("BSS_KILL_SHOTS") else { return Ok(()) };
    let x = (at.0 - 120).clamp(0, n.w - 240);
    let y = (at.1 - 60).clamp(0, n.h - 120);
    let f = n.s.capture(Some((x, y, 240, 120)))?;
    f.save_png(&format!("{}/{}-{field}-{}-{}.png", dir.to_string_lossy(), now(), at.0, at.1))
}

/// Natro's kill step at one field (see the module notes).
pub fn kill_at(n: &mut Nav, field: &str, out: &[Action], walk_over: Option<&[Mv]>) -> Result<FieldKill> {
    let t0 = Instant::now();
    let loops = field_rule(field).1;
    let mut tries = 0;
    let mut at_field = false;
    while tries < 2 {
        tries += 1;
        n.key_delay = 0;
        match walk_over.filter(|_| tries == 1) {
            // Natro's "bypass": walked here from the previous bug field, no reset
            Some(w) => {
                n.shift_lock_off()?;
                run_moves(n, w)?;
                n.release();
            }
            None => {
                at_field = false;
                if n.go_home().is_err() {
                    continue;
                }
                n.shift_lock_off()?;
                n.run_actions(out)?;
                n.release();
                // Natro turns the camera after its way out to mushroom (not after the walk over)
                if field == "mushroom" {
                    n.taps(",", 2)?;
                }
            }
        }
        at_field = true;
        std::thread::sleep(Duration::from_millis(1000));
        if let Some(dir) = std::env::var_os("BSS_KILL_SHOTS") {
            n.s.capture(None)?.save_png(&format!("{}/{}-{field}-arrive{tries}.png", dir.to_string_lossy(), now()))?;
        }
        let mut found = false;
        for _ in 0..20 {
            if n.health_bars()? {
                found = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        if !found {
            continue;
        }
        n.taps("pageup", 4)?;
        // Natro's rose fight also turns the camera round (and never turns it back: its loot walk
        // is written for that view)
        if field == "rose" {
            n.taps(",", 4)?;
        }
        let (x, y) = n.gather_point();
        n.s.move_to(x, y)?;
        n.s.button(keys::BTN_LEFT, true)?;
        let mut turned = false;
        let mut cleared = false;
        let mut last_bar = None;
        let mut shots = 0;
        // Natro's "wait to kill" rounds end at once while a bar is in view, so with a bar in
        // view it only waits as long as its slow screen search takes. Ours is faster: wait by
        // time instead, about 1.5 s per Natro round (strawberry 15 s, spider 45 s), still ending
        // early once no bar has been seen for 1 s.
        let deadline = Instant::now() + Duration::from_secs_f64(loops as f64 * 1.5);
        'wait: while Instant::now() < deadline {
            for j in 1..=10 {
                if let Some(&at) = n.health_bar_spots(1)?.first() {
                    last_bar = Some(at);
                    if shots < 1 {
                        shots += 1;
                        bar_shot(n, field, at)?;
                    }
                    std::thread::sleep(Duration::from_millis(150));
                    break;
                }
                // Natro turns the camera a little after half a second without a bar in view
                if j == 5 && !turned {
                    n.taps(",", 2)?;
                    turned = true;
                }
                std::thread::sleep(Duration::from_millis(100));
                n.tap("o")?;
                if j == 10 {
                    cleared = true;
                    break 'wait;
                }
            }
        }
        if let Some(dir) = std::env::var_os("BSS_KILL_SHOTS") {
            n.s.capture(None)?.save_png(&format!("{}/{}-{field}-end.png", dir.to_string_lossy(), now()))?;
        }
        n.taps("pagedown", 4)?;
        if turned {
            n.taps(".", 2)?;
        }
        std::thread::sleep(Duration::from_millis(500));
        n.s.button(keys::BTN_LEFT, false)?;
        n.release();
        return Ok(FieldKill { found: true, cleared, tries, secs: t0.elapsed().as_secs_f64(), last_bar, at_field, walked_over: walk_over.is_some() });
    }
    Ok(FieldKill { found: false, cleared: false, tries, secs: t0.elapsed().as_secs_f64(), last_bar: None, at_field, walked_over: walk_over.is_some() })
}

/// Natro's loot walk at this field, tool held (it collects the tokens the monster dropped).
pub fn loot_at(n: &mut Nav, field: &str) -> Result<f64> {
    let t0 = Instant::now();
    let moves = loot(field);
    if moves.is_empty() {
        return Ok(0.0);
    }
    let (x, y) = n.gather_point();
    n.s.move_to(x, y)?;
    n.s.button(keys::BTN_LEFT, true)?;
    let r = run_moves(n, &moves);
    n.s.button(keys::BTN_LEFT, false)?;
    n.release();
    r?;
    Ok(t0.elapsed().as_secs_f64())
}

/// Kill these monsters now: visit their fields, then start their respawn timers. One JSON line
/// per field (`{"kill":"ladybugs,rhinobeetles","field":...}`).
pub fn run(n: &mut Nav, monsters: &[&Monster], load_out: &dyn Fn(&str) -> Result<Vec<Action>>) -> Result<Vec<String>> {
    if monsters.is_empty() {
        bail!("no monsters to kill");
    }
    let lines = vec![];
    let walks = n.cfg.method == bss_path::Method::Walk;
    // the field we just looted (Natro's walk to the next field starts where that loot walk ends)
    let mut looted: Option<&str> = None;
    for field in fields_for(monsters, n.cfg.bees) {
        let who: Vec<&str> = monsters.iter().filter(|m| m.fields.contains(&field)).map(|m| m.key).collect();
        let out = load_out(field)?;
        let over = looted.and_then(|p| between(p, field, walks));
        crate::farm::status(format!("Kill: {} at {field}", who.join(", ")));
        let k = kill_at(n, field, &out, over.as_deref())?;
        looted = None;
        let mut loot_s = 0.0;
        if k.at_field {
            loot_s = loot_at(n, field)?;
            looted = Some(field);
        }
        // reported per field as it finishes (the hub shows each one as it comes)
        println!(
            "{{\"kill\":\"{}\",\"field\":\"{field}\",\"found\":{},\"cleared\":{},\"tries\":{},\"walked_over\":{},\"secs\":{:.1},\"loot_s\":{loot_s:.1},\"last_bar\":{}}}",
            who.join(","),
            k.found,
            k.cleared,
            k.tries,
            k.walked_over,
            k.secs,
            k.last_bar.map_or("null".to_string(), |(x, y)| format!("[{x},{y}]"))
        );
    }
    let mut t = load_timers();
    let at = now();
    for m in monsters {
        t.insert(m.key.to_string(), at);
    }
    save_timers(&t)?;
    Ok(lines)
}

pub fn unix_now() -> u64 {
    now()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conf(kill: &[&str], bees: u32) -> AltConf {
        let mut c = AltConf::load();
        c.kill = kill.iter().map(|s| s.to_string()).collect();
        c.bees = bees;
        c
    }

    #[test]
    fn due_and_fields() {
        let c = conf(&["ladybugs", "rhinobeetles", "werewolf"], 50);
        let mut t = BTreeMap::new();
        t.insert("ladybugs".to_string(), 9_900);
        // ladybugs killed 100 s ago: not due; rhino and werewolf never killed: due
        let d = due(&c, &t, 10_000);
        let keys: Vec<&str> = d.iter().map(|m| m.key).collect();
        assert_eq!(keys, vec!["rhinobeetles", "werewolf"]);
        assert_eq!(fields_for(&d, 50), vec!["clover", "blueflower", "bamboo", "pineapple", "pumpkin"]);
        // a new account with 1 bee only goes where Natro would
        assert_eq!(fields_for(&d, 1), vec!["clover", "blueflower"]);
        // shared fields are visited once
        let both: Vec<&Monster> = BUGS.iter().filter(|m| m.key == "ladybugs" || m.key == "rhinobeetles").collect();
        assert_eq!(fields_for(&both, 50), vec!["strawberry", "mushroom", "clover", "blueflower", "bamboo", "pineapple"]);
        assert!(known("kingbeetle") && !known("bear"));
        // Natro's order puts werewolf's pumpkin between the two mantis fields
        let late: Vec<&Monster> = BUGS.iter().filter(|m| ["mantis", "werewolf", "scorpions"].contains(&m.key)).collect();
        assert_eq!(fields_for(&late, 50), vec!["pineapple", "pumpkin", "pinetree", "rose"]);
    }

    #[test]
    fn loot_and_walks() {
        let tiles = |v: &[Mv]| v.iter().map(|m| if let Mv::Walk(t, _) = m { *t } else { 0.0 }).sum::<f64>();
        // nm_loot(9, 4, "left") after mushroom's two legs: 5 + 2 + 4 * (9 + 1.5 + 9 + 1.5)
        assert_eq!(tiles(&loot("mushroom")), 91.0);
        assert_eq!(tiles(&loot("strawberry")), 2.0 + 8.0 + 2.0 * 31.0 + 14.0);
        for f in NATRO_ORDER {
            assert!(!loot(f).is_empty(), "{f} has no loot walk");
        }
        assert!(between("strawberry", "mushroom", false).is_some());
        assert!(between("mushroom", "clover", true).is_none());
        assert!(between("pinetree", "rose", false).is_none() && between("pinetree", "rose", true).is_some());
    }
}
