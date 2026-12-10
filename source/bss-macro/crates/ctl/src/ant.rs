//! Natro Macro's `nm_Ant` (submacros/natro_macro.ahk; GPL-3.0, Natro Team), for the Bucko and
//! Riley quests whose objectives are ants ("Get Ant" in Natro's tables: "Defeat 30 Ants").
//!
//! As Natro: reset, the `gtc-antpass` path to the free Ant Pass dispenser, E there (a pass, or
//! its cooldown), walk 12 forward-right and 4 forward to the Ant Challenge, E, the sprinkler,
//! walk 9 back, 3 right-forward, 1 forward, then hold the tool until the amulet box shows (five
//! minutes at most) and keep the old amulet. Without a pass the challenge is skipped until the
//! dispenser has one again (Natro's `AntPassNum`; buying passes with tickets, off by default in
//! Natro, is not ported).
//!
//! Ours differs in how the screen is read: E only when OCR of the prompt names the Ant Pass or
//! the Ant Challenge (Natro takes any E prompt; ours reads "Spend 1 Ant Pass to Play the Ant
//! Challenge"), and the amulet box's Keep button is found by OCR (Natro's `keep` picture was not
//! made on our client; ours is a red "Keep Old" button left of a green "Replace", white text).

use crate::nav::Nav;
use anyhow::{anyhow, Result};
use bss_path::Action;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The game's challenge is five minutes; Natro waits 300 checks of a second each.
const CHALLENGE_SECS: u64 = 330;

fn sleep_ms(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()))
}

/// When the alt was last found without an Ant Pass (0: it may have one).
fn none_file() -> PathBuf {
    home().join(".config/bss/ant_none")
}

pub fn load_none() -> u64 {
    std::fs::read_to_string(none_file()).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}

fn save_none(at: u64) -> Result<()> {
    std::fs::write(none_file(), format!("{at}\n"))?;
    Ok(())
}

/// Natro's condition: an ant objective is open and the alt has a pass, or the dispenser has a
/// new one (every two hours). The Ant Gate needs 20 bees (wiki).
pub fn due(bees: u32, dispenser_at: u64, none_at: u64, now: u64) -> bool {
    bees >= 20 && (none_at == 0 || now.saturating_sub(dispenser_at) > 7200)
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect()
}

fn other_prompt(n: &str) -> bool {
    ["trade", "buy", "ticket"].iter().any(|w| n.contains(w))
}

/// The dispenser's E prompt (it names the Ant Pass; never another alt's trade prompt or the
/// ticket dispenser next to it).
pub fn pass_prompt(text: &str) -> bool {
    let n = norm(text);
    n.contains("antpass") && !other_prompt(&n)
}

/// The challenge's E prompt names the Ant Challenge.
pub fn challenge_prompt(text: &str) -> bool {
    let n = norm(text);
    n.contains("antchallenge") && !other_prompt(&n)
}

/// What a hint box without E says about passes: "full" (10 or more), "cooldown" (a named timer),
/// "none" (the alt has no pass).
pub fn pass_banner(text: &str) -> Option<&'static str> {
    let n = norm(text);
    let timer = text.split(|c: char| !(c.is_ascii_digit() || c == ':')).any(|t| {
        let p: Vec<&str> = t.split(':').collect();
        (2..=3).contains(&p.len()) && p.iter().all(|x| !x.is_empty())
    });
    if n.contains("10ormore") && n.contains("antpass") {
        Some("full")
    } else if n.contains("antpass") && timer {
        Some("cooldown")
    } else if n.contains("antpass") && ["need", "dont", "donot", "nopass", "noant", "outof", "haveno"].iter().any(|w| n.contains(w)) {
        Some("none")
    } else {
        None
    }
}

fn learn(n: &mut Nav, name: &str) -> Result<()> {
    let dir = home().join(".config/bss/learn");
    std::fs::create_dir_all(&dir)?;
    n.s.capture(None)?.save_png(dir.join(format!("{name}.png")))?;
    Ok(())
}

/// Wait up to `ms` for an E prompt.
fn e_within(n: &mut Nav, ms: u64) -> Result<bool> {
    let t0 = Instant::now();
    loop {
        if n.prompts()?.e {
            return Ok(true);
        }
        if t0.elapsed() >= Duration::from_millis(ms) {
            return Ok(false);
        }
        sleep_ms(200);
    }
}

/// tesseract's words (text, left, top, width, height) in an image, sparse-text mode.
fn ocr_words(path: &PathBuf) -> Result<Vec<(String, i32, i32, i32, i32)>> {
    let out = std::process::Command::new("tesseract").arg(path).arg("stdout").args(["--psm", "11", "tsv"]).output()?;
    if !out.status.success() {
        return Err(anyhow!("tesseract: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .skip(1)
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            if c.len() < 12 || c[0] != "5" || c[11].trim().is_empty() {
                return None;
            }
            let num = |i: usize| c[i].parse::<i32>().unwrap_or(0);
            Some((c[11].trim().to_string(), num(6), num(7), num(8), num(9)))
        })
        .collect())
}

/// A Keep button word ("Keep", "Keep Old").
pub fn keep_word(w: &str) -> bool {
    let n = norm(w);
    n == "keep" || n == "keepold"
}

/// Natro's `nm_AmuletPrompt`: the Keep button in the middle 500 px, where to click it. Read as
/// light text and as dark text, since the button's colours on our client were not measured.
fn amulet_keep(n: &mut Nav) -> Result<Option<(u32, u32)>> {
    let (x, y, w, h) = (n.w / 2 - 250, n.off_y, 500, n.h - n.off_y);
    let f = n.s.capture(Some((x, y, w, h)))?;
    for dark in [false, true] {
        let mut pgm = format!("P5\n{w} {h}\n255\n").into_bytes();
        for yy in y..y + h {
            for xx in x..x + w {
                let ink = f.rgb(xx, yy).is_some_and(|c| if dark { c.iter().all(|v| *v < 0x50) } else { c.iter().all(|v| *v >= 0xD8) });
                pgm.push(if ink { 0 } else { 255 });
            }
        }
        let p = std::env::temp_dir().join(format!("bss-ant-{}.pgm", std::process::id()));
        std::fs::write(&p, pgm)?;
        let words = ocr_words(&p);
        let _ = std::fs::remove_file(&p);
        if let Some((_, l, t, ww, hh)) = words?.into_iter().find(|w| keep_word(&w.0)) {
            return Ok(Some(((x + l + ww / 2) as u32, (y + t + hh / 2) as u32)));
        }
    }
    Ok(None)
}

/// One go: dispenser, challenge, amulet. One JSON line per step. `dry`: walk and read the
/// prompts, press nothing.
pub fn run(n: &mut Nav, load_gtc: &dyn Fn(&str) -> Result<Vec<Action>>, dry: bool) -> Result<Vec<String>> {
    let mut lines = vec![];
    let now = crate::kill::unix_now();
    crate::farm::status("Ant Challenge: Ant Pass dispenser");
    let out = load_gtc("antpass")?;
    // Natro's Loop 2 at the dispenser
    let mut at_dispenser = false;
    for _ in 0..2 {
        if n.go_home().is_err() {
            continue;
        }
        n.shift_lock_off()?;
        n.key_delay = 0;
        n.run_actions(&out)?;
        n.release();
        sleep_ms(500);
        if e_within(n, 2000)? {
            let text = crate::quest::prompt_text(n)?;
            if !pass_prompt(&text) {
                let safe = if norm(&text).contains("trade") { "trade prompt".to_string() } else { text.replace('"', "") };
                lines.push(format!("{{\"ant\":\"dispenser\",\"result\":\"other prompt\",\"prompt\":\"{safe}\"}}"));
                at_dispenser = true;
                break;
            }
            if dry {
                lines.push(format!("{{\"ant\":\"dispenser\",\"result\":\"ready (dry)\",\"prompt\":\"{}\"}}", text.replace('"', "")));
            } else {
                n.tap_ms("e", 100)?;
                sleep_ms(500);
                save_none(0)?;
                lines.push("{\"ant\":\"dispenser\",\"result\":\"collected\"}".into());
            }
            at_dispenser = true;
            break;
        }
        let text = crate::quest::banner_text(n)?;
        if let Some(b) = pass_banner(&text) {
            lines.push(format!("{{\"ant\":\"dispenser\",\"result\":\"{b}\"}}"));
            if b == "full" && !dry {
                save_none(0)?;
            }
            at_dispenser = true;
            break;
        }
        learn(n, "ant-dispenser-noprompt")?;
        lines.push(format!("{{\"ant\":\"dispenser\",\"result\":\"no prompt\",\"banner\":\"{}\"}}", text.replace(['"', '\n'], " ")));
    }
    if !dry {
        let mut t = crate::collect::load_timers();
        t.insert("antpass".into(), now);
        crate::collect::save_timers(&t)?;
    }
    if !at_dispenser {
        return Ok(lines);
    }
    // to the challenge
    crate::farm::status("Ant Challenge: walking in");
    n.walk(12.0, &["w", "d"])?;
    n.walk(4.0, &["w"])?;
    sleep_ms(500);
    for _ in 0..2 {
        if !e_within(n, 1500)? {
            let text = crate::quest::banner_text(n)?;
            if pass_banner(&text) == Some("none") {
                if !dry {
                    save_none(now)?;
                }
                lines.push("{\"ant\":\"challenge\",\"result\":\"no ant pass\"}".into());
                return Ok(lines);
            }
            continue;
        }
        let text = crate::quest::prompt_text(n)?;
        if !challenge_prompt(&text) {
            let safe = if norm(&text).contains("trade") { "trade prompt".to_string() } else { text.replace('"', "") };
            learn(n, "ant-challenge-prompt")?;
            // not recognised: try again when the dispenser has the next pass, not every round
            if !dry {
                save_none(now)?;
            }
            lines.push(format!("{{\"ant\":\"challenge\",\"result\":\"other prompt\",\"prompt\":\"{safe}\"}}"));
            return Ok(lines);
        }
        if dry {
            lines.push(format!("{{\"ant\":\"challenge\",\"result\":\"ready (dry)\",\"prompt\":\"{}\"}}", text.replace('"', "")));
            return Ok(lines);
        }
        let t0 = Instant::now();
        n.tap_ms("e", 100)?;
        crate::farm::status("Ant Challenge: attacking");
        sleep_ms(500);
        let slot = n.cfg.sprinkler_slot.clamp(1, 7).to_string();
        n.tap(&slot)?;
        n.walk(9.0, &["s"])?;
        n.walk(3.0, &["d", "w"])?;
        n.walk(1.0, &["w"])?;
        let (x, y) = n.gather_point();
        n.s.move_to(x, y)?;
        n.s.button(bss_wl::keys::BTN_LEFT, true)?;
        let mut keep = None;
        while t0.elapsed() < Duration::from_secs(CHALLENGE_SECS) {
            sleep_ms(1000);
            if let Some(p) = amulet_keep(n)? {
                keep = Some(p);
                break;
            }
        }
        n.s.button(bss_wl::keys::BTN_LEFT, false)?;
        n.release();
        let amulet = match keep {
            Some((kx, ky)) => {
                learn(n, "ant-amulet")?;
                // Natro: click Keep, then up to ten times: mouse away, click Keep again while it shows
                n.s.click(kx, ky)?;
                for _ in 0..10 {
                    n.s.move_to(350, (n.off_y + 100) as u32)?;
                    sleep_ms(300);
                    match amulet_keep(n)? {
                        Some((kx, ky)) => n.s.click(kx, ky)?,
                        None => break,
                    }
                }
                "kept the old amulet"
            }
            None => {
                learn(n, "ant-end")?;
                "no amulet box"
            }
        };
        lines.push(format!("{{\"ant\":\"challenge\",\"result\":\"played\",\"amulet\":\"{amulet}\",\"secs\":{:.0}}}", t0.elapsed().as_secs_f64()));
        return Ok(lines);
    }
    learn(n, "ant-challenge-noprompt")?;
    lines.push("{\"ant\":\"challenge\",\"result\":\"no prompt\"}".into());
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn due_needs_twenty_bees_and_a_pass() {
        assert!(due(50, 0, 0, 10_000));
        assert!(!due(19, 0, 0, 10_000));
        // no pass seen at 9000; the dispenser was used at 8000: wait for its next pass
        assert!(!due(50, 8000, 9000, 10_000));
        assert!(due(50, 8000, 9000, 8000 + 7201));
    }

    #[test]
    fn prompts_name_the_pass_or_the_challenge() {
        assert!(pass_prompt("Collect Ant Pass"));
        assert!(pass_prompt("Use the Free Ant Pass Dispenser"));
        assert!(!pass_prompt("Send Trade Request"));
        assert!(!pass_prompt("Buy Ant Pass (10 Tickets)"));
        // alt 2's prompt at the challenge, 2026-11-21
        assert!(challenge_prompt("Spend 1 Ant Pass to Play the Ant Challenge"));
        assert!(!challenge_prompt("Collect Ant Pass"));
        assert!(!challenge_prompt("Send Trade Request"));
        assert_eq!(pass_banner("You Already Have 10 or More\nAnt Passes"), Some("full"));
        assert_eq!(pass_banner("Free Ant Pass (1:02:03)"), Some("cooldown"));
        assert_eq!(pass_banner("You need an Ant Pass"), Some("none"));
        assert_eq!(pass_banner("Send Trade Request"), None);
        assert!(keep_word("Keep") && keep_word("Keep,") && !keep_word("Replace"));
    }
}
