//! Natro Macro's Collect tab, machines and dispensers (`nm_Collect`, `nm_Clock`, `nm_Ant`,
//! `nm_RoboPass`, `nm_HoneyDis`, `nm_TreatDis`, `nm_BlueberryDis`, `nm_StrawberryDis`,
//! `nm_CoconutDis`, `nm_RoyalJellyDis`, `nm_Honeystorm` in submacros/natro_macro.ahk, GPL-3.0,
//! Natro Team).
//!
//! Per item, as Natro: when its cooldown is over, reset, Natro's `gtc-` path, press E, note the
//! time (also when it failed, so a broken item does not hold up every round); two tries.
//!
//! Ours differs in one place: Natro presses E on any E prompt. We press it only on the item's own
//! learned label (`masks/collect_<item>.mask`), as for the red cannon and the planters: next to
//! another alt the prompt is "Send Trade Request". An item without a learned label is visited in
//! learning mode: no E; the label and a picture of the prompt are saved to `~/.config/bss/learn/`
//! for a person to check and install (`assets/masks/`).
//!
//! Not ported: the blender, glue (needs gumdrops from the inventory), ant challenge, the pass
//! counts ("passfull"/"passcooldown"), Beesmas items, memory match, sticker printer, honey
//! leaderboard. Cannon approaches require their own positive item-label route test at this
//! account's speed; other approaches walk. Royal jelly is cannon-only, as in Natro.

use crate::kill::{run_moves, Mv};
use crate::nav::{AltConf, Nav};
use anyhow::Result;
use bss_path::Action;
use bss_vision::hud;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub struct Item {
    pub key: &'static str,
    pub name: &'static str,
    /// Natro's cooldown, seconds
    pub cooldown: u64,
}

/// Natro's order (machines, then dispensers, then "other").
pub const ITEMS: [Item; 10] = [
    Item { key: "clock", name: "Wealth Clock", cooldown: 3600 },
    Item { key: "antpass", name: "Ant Pass", cooldown: 7200 },
    Item { key: "robopass", name: "Robo Pass", cooldown: 79200 },
    Item { key: "honeydis", name: "Honey Dispenser", cooldown: 3600 },
    Item { key: "treatdis", name: "Treat Dispenser", cooldown: 3600 },
    Item { key: "blueberrydis", name: "Blueberry Dispenser", cooldown: 14400 },
    Item { key: "strawberrydis", name: "Strawberry Dispenser", cooldown: 14400 },
    Item { key: "coconutdis", name: "Coconut Dispenser", cooldown: 14400 },
    Item { key: "royaljellydis", name: "Royal Jelly Dispenser", cooldown: 79200 },
    Item { key: "honeystorm", name: "Honeystorm", cooldown: 14400 },
];

pub fn known(key: &str) -> bool {
    ITEMS.iter().any(|i| i.key == key)
}

/// Natro collects royal jelly only by cannon.
pub fn needs_cannon(key: &str) -> bool {
    key == "royaljellydis"
}

/// Separate evidence for gtc paths: field-route tests do not certify dispensers.
pub fn cannon_items(cfg: &AltConf) -> Vec<String> {
    let Some(v)=std::fs::read(AltConf::file().with_file_name("collect-cannon-verified.json")).ok().and_then(|b|serde_json::from_slice::<serde_json::Value>(&b).ok()) else {return vec![]};
    if cfg.bees<25 || v["speed"].as_f64().is_none_or(|s|(s-cfg.speed).abs()>0.001) {return vec![];}
    v["items"].as_array().into_iter().flatten().filter_map(|v|v.as_str()).filter(|k|known(k)).map(String::from).collect()
}

fn record_cannon(cfg:&AltConf,key:&str)->Result<()> {
    let mut items=cannon_items(cfg);
    if !items.iter().any(|k|k==key) {items.push(key.into());}
    let path=AltConf::file().with_file_name("collect-cannon-verified.json");
    let tmp=path.with_extension("tmp");
    std::fs::write(&tmp,serde_json::to_vec(&serde_json::json!({"speed":cfg.speed,"items":items,"evidence":"Natro gtc cannon route reached positively recognized item label"}))?)?;
    std::fs::rename(tmp,path)?;
    Ok(())
}

fn home_dir() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()))
}

fn timers_file() -> PathBuf {
    home_dir().join(".config/bss/collect")
}

/// Last visit (unix seconds) per item (Natro's LastClock, LastHoneyDis, ...).
pub fn load_timers() -> BTreeMap<String, u64> {
    std::fs::read_to_string(timers_file())
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('=').and_then(|(k, v)| Some((k.trim().to_string(), v.trim().parse().ok()?))))
        .collect()
}

pub(crate) fn save_timers(t: &BTreeMap<String, u64>) -> Result<()> {
    let p = timers_file();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(p, t.iter().map(|(k, v)| format!("{k}={v}\n")).collect::<String>())?;
    Ok(())
}

/// The items the alt collects whose cooldown is over (walking alts skip royal jelly, as Natro).
pub fn due<'a>(cfg: &AltConf, timers: &BTreeMap<String, u64>, at: u64) -> Vec<&'a Item> {
    ITEMS
        .iter()
        .filter(|i| cfg.collect.iter().any(|k| k == i.key))
        .filter(|i| !(needs_cannon(i.key) && (cfg.method == bss_path::Method::Walk || cfg.bees<25)))
        .filter(|i| at.saturating_sub(timers.get(i.key).copied().unwrap_or(0)) > i.cooldown)
        .collect()
}

/// Natro's walk after collecting the honeystorm, tool held, for at most 35 s.
fn honeystorm_walk() -> Vec<Mv> {
    let mut v = vec![Mv::Walk(11.0, "w")];
    for _ in 0..2 {
        for _ in 0..3 {
            v.extend([Mv::Walk(20.0, "a"), Mv::Walk(3.0, "w"), Mv::Walk(20.0, "d"), Mv::Walk(3.0, "w")]);
        }
        v.push(Mv::Walk(1.5, "w"));
        for _ in 0..3 {
            v.extend([Mv::Walk(20.0, "a"), Mv::Walk(3.0, "s"), Mv::Walk(20.0, "d"), Mv::Walk(3.0, "s")]);
        }
    }
    v
}

#[derive(Debug, PartialEq)]
pub enum Visit {
    /// Correct label reached in a read-only route test; E was not pressed.
    Ready,
    /// The item's complete name and a cooldown timer were read; no E is allowed.
    Cooldown,
    /// Named pass-capacity notice, with no E prompt or interaction.
    Full,
    Collected,
    /// no E prompt where Natro's path ends (on cooldown, or the path missed)
    NoPrompt,
    /// an E prompt, but not this item's learned label
    OtherLabel,
    /// no label learned yet: candidate saved, E not pressed
    Learning,
}

fn mask_path(key: &str) -> PathBuf {
    crate::nav::Assets::dir().parent().unwrap_or(std::path::Path::new("/")).join("masks").join(format!("collect_{key}.mask"))
}

/// Our client's cooldown replaces the blue E prompt with a red named timer. Natro treats
/// cooldown as a completed visit. Use OCR because its old pictures do not match this banner.
fn named_cooldown(key:&str,text:&str)->bool {
    text.lines().any(|line|cooldown_line(key,line))
}

fn cooldown_line(key:&str,text:&str)->bool {
    let Some(item)=ITEMS.iter().find(|i|i.key==key) else {return false};
    let lower=text.to_ascii_lowercase();
    let Some((label,timer))=lower.split_once('(') else {return false};
    let label=label.trim();
    if label!=format!("use the {}",item.name.to_ascii_lowercase()) && label!=format!("use {}",item.name.to_ascii_lowercase()) {return false;}
    let Some(timer)=timer.trim().strip_suffix(')') else {return false};
    let parts:Vec<&str>=timer.split(':').collect();
    (2..=3).contains(&parts.len()) && parts.iter().all(|p|!p.is_empty()&&p.chars().all(|c|c.is_ascii_digit()))
}

fn named_full(key:&str,text:&str)->bool {
    let noun=match key {"robopass"=>"robopasses","antpass"=>"antpasses",_=>return false};
    let compact=|s:&str|s.chars().filter(|c|c.is_ascii_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let expected=format!("youalreadyhave10ormore{noun}");
    let lines:Vec<&str>=text.lines().collect();
    lines.iter().any(|s|compact(s)==expected) || lines.windows(2).any(|p|compact(&format!("{} {}",p[0],p[1]))==expected)
}

/// At the end of the item's path: E on its learned label, or save a candidate label.
fn at_item(n: &mut Nav, key: &str, dry:bool) -> Result<Visit> {
    std::thread::sleep(Duration::from_millis(500));
    let t0 = Instant::now();
    let mut prompt = false;
    while t0.elapsed() < Duration::from_secs(2) {
        if n.prompts()?.e {
            prompt = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    if !prompt {
        let text=crate::quest::banner_text(n)?;
        if named_cooldown(key,&text) {return Ok(Visit::Cooldown);}
        if named_full(key,&text) {return Ok(Visit::Full);}
        // what was there instead (a cooldown or "full" banner, or the path missed), for checking
        let dir = home_dir().join(".config/bss/learn");
        std::fs::create_dir_all(&dir)?;
        n.s.capture(None)?.save_png(dir.join(format!("collect_{key}-noprompt.png")))?;
        return Ok(Visit::NoPrompt);
    }
    if !mask_path(key).exists() {
        let f = n.s.capture(Some((n.w / 2 - 200, n.off_y, 400, 160)))?;
        if hud::read_top(&f).is_some_and(|t| t.prompt) {
            if let Some(m) = hud::label_mask(&f) {
                let dir = home_dir().join(".config/bss/learn");
                std::fs::create_dir_all(&dir)?;
                std::fs::write(dir.join(format!("collect_{key}.mask")), m.to_string_bits())?;
                f.save_png(dir.join(format!("collect_{key}.png")))?;
            }
        }
        return Ok(Visit::Learning);
    }
    // the label can still be appearing when the prompt is first seen
    let t1 = Instant::now();
    let mut ours = n.label_is(&format!("collect_{key}"))?;
    while !ours && t1.elapsed() < Duration::from_millis(1500) {
        std::thread::sleep(Duration::from_millis(200));
        ours = n.label_is(&format!("collect_{key}"))?;
    }
    if !ours {
        return Ok(Visit::OtherLabel);
    }
    if dry {return Ok(Visit::Ready);}
    n.tap_ms("e", 100)?;
    std::thread::sleep(Duration::from_millis(500));
    Ok(Visit::Collected)
}

/// Collect these items now. One JSON line per item.
pub fn run(n: &mut Nav, items: &[&Item], load_gtc: &dyn Fn(&str) -> Result<Vec<Action>>) -> Result<()> {
    run_checked(n,items,load_gtc,false,false)
}

/// Explicit cannon probe does not change settings or cooldowns and never presses the item E.
pub fn run_checked(n:&mut Nav,items:&[&Item],load_gtc:&dyn Fn(&str)->Result<Vec<Action>>,dry:bool,cannon_test:bool)->Result<()> {
    for item in items {
        let t0 = Instant::now();
        crate::farm::status(format!("Collect: {}", item.name));
        let out = load_gtc(item.key)?;
        let mut visit = Visit::NoPrompt;
        let mut tries = 0;
        while tries < 2 {
            tries += 1;
            if n.go_home().is_err() {
                continue;
            }
            n.shift_lock_off()?;
            n.key_delay = 0;
            n.run_actions(&out)?;
            n.release();
            visit = at_item(n, item.key,dry)?;
            // a missing prompt is worth a second try (Natro's Loop 2); a wrong one or learning is not
            if visit != Visit::NoPrompt {
                break;
            }
        }
        if visit == Visit::Collected {
            if item.key == "honeystorm" {
                let (x, y) = n.gather_point();
                n.s.move_to(x, y)?;
                n.s.button(bss_wl::keys::BTN_LEFT, true)?;
                let end = Instant::now() + Duration::from_secs(35);
                for m in honeystorm_walk() {
                    if Instant::now() >= end {
                        break;
                    }
                    run_moves(n, &[m])?;
                }
                n.s.button(bss_wl::keys::BTN_LEFT, false)?;
                n.release();
            }
            if item.key == "royaljellydis" {
                std::thread::sleep(Duration::from_secs(10));
            }
        }
        if cannon_test && out.iter().any(|a|matches!(a,Action::Cannon)) && matches!(visit,Visit::Ready|Visit::Collected|Visit::Cooldown|Visit::Full) {record_cannon(&n.cfg,item.key)?;}
        // Natro notes the time whatever happened (a learning visit too, so an item whose label is
        // not installed yet is not visited every round)
        if !dry {
            let mut t = load_timers();
            t.insert(item.key.to_string(), crate::kill::unix_now());
            save_timers(&t)?;
        }
        println!(
            "{{\"collect\":\"{}\",\"result\":\"{visit:?}\",\"tries\":{tries},\"secs\":{:.1}}}",
            item.key,
            t0.elapsed().as_secs_f64()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cooldown_requires_the_whole_correct_item_and_timer() {
        assert!(named_cooldown("clock","Use the Wealth Clock (52:06)"));
        assert!(named_cooldown("clock","Use the Wealth Clock (52:06)\n~ te,"));
        assert!(named_cooldown("treatdis","Use the Treat Dispenser (1:02:03)"));
        for text in ["Wealth Clock", "Use the Wealth Clock", "Use the Wealth Clock (ready)", "Send Trade Request (52:06)", "Use the Treat Dispenser (52:06)"] {assert!(!named_cooldown("clock",text));}
        assert!(named_full("robopass","You Already Have 10 or More\nRobo Passes"));
        assert!(named_full("robopass","You Already Have 10 or More\nRobo Passes\na"));
        assert!(!named_full("antpass","You Already Have 10 or More Robo Passes"));
        assert!(!named_full("robopass","Send Trade Request"));
    }

    #[test]
    fn due_items() {
        let mut c = AltConf::load();
        c.bees=50;
        c.collect = vec!["clock".into(), "royaljellydis".into(), "blueberrydis".into()];
        c.method = bss_path::Method::Walk;
        let mut t = BTreeMap::new();
        t.insert("clock".to_string(), 100_000 - 100);
        // clock collected 100 s ago: not due; royal jelly skipped when walking, as Natro
        let keys: Vec<&str> = due(&c, &t, 100_000).iter().map(|i| i.key).collect();
        assert_eq!(keys, vec!["blueberrydis"]);
        c.method = bss_path::Method::Cannon;
        let keys: Vec<&str> = due(&c, &t, 100_000).iter().map(|i| i.key).collect();
        assert_eq!(keys, vec!["blueberrydis", "royaljellydis"]);
        c.bees=22;
        let keys:Vec<&str>=due(&c,&t,100_000).iter().map(|i|i.key).collect();
        assert_eq!(keys,vec!["blueberrydis"]);
    }
}
