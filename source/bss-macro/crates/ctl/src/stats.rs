//! First-join base speed from the game's Character Stats, without walking or claiming.
//! Menu navigation follows Natro's lib/nm_OpenMenu.ahk (settingsmenu x=250) and the
//! existing inventory scrolling. OCR is our Linux adaptation, using the quest reader.
use crate::nav::Nav;
use anyhow::{bail, Result};
use std::{path::PathBuf, time::Duration};

fn ms() { std::thread::sleep(Duration::from_millis(500)); }

fn resume_row(text:&str)->bool {
    let words:Vec<_>=text.split(|c:char|!c.is_ascii_alphabetic()).map(str::to_ascii_lowercase).collect();
    words.iter().any(|s|s=="leave") && words.iter().any(|s|s=="respawn")
}

/// Our client has Roblox's newer translucent People menu. Its HUD can remain bright;
/// read the Leave/Respawn action row before clicking its Resume button. This is our
/// captured 1280x720 menu layout, not an adjustment to a Natro walking path.
pub fn close_roblox_menu(n:&mut Nav)->Result<bool> {
    let f=n.s.capture(Some((220,n.h-140,n.w-440,100)))?;
    let path=PathBuf::from(format!("/tmp/bss-resume-{}.png",std::process::id()));
    f.save_png(&path)?;
    let text=crate::quest::ocr(&path,11);
    let _=std::fs::remove_file(path);
    if !resume_row(&text?.iter().map(|l|l.0.as_str()).collect::<Vec<_>>().join(" ")) {return Ok(false);}
    n.s.click((n.w/2+270) as u32,(n.h-90) as u32)?;ms();
    n.say("  closed recognised Roblox menu via Resume");Ok(true)
}

fn parse_speed(text: &str) -> Option<f64> {
    let (label, value) = text.split_once(':')?;
    if label.trim().to_ascii_lowercase().replace(' ', "") != "movespeed" { return None; }
    let value = value.trim();
    if value.is_empty() || !value.chars().all(|c|c.is_ascii_digit() || c=='.') { return None; }
    let speed: f64 = value.parse().ok()?;
    (speed.is_finite() && (10.0..=90.0).contains(&speed)).then_some(speed)
}

fn panel_lines(n: &mut Nav) -> Result<Vec<String>> {
    let (x,y,w,h)=(0,n.off_y+150,306,n.h-n.off_y-150);
    let f=n.s.capture(Some((x,y,w,h)))?;
    // Unlike quest bars, settings headings have outlined text. Thresholding destroys
    // those letters; use the original panel, verified on this client's Movespeed row.
    let path=PathBuf::from(format!("/tmp/bss-speed-{}.png",std::process::id()));
    f.save_png(&path)?;
    let lines=crate::quest::ocr(&path,6);
    let _=std::fs::remove_file(&path);
    Ok(lines?.into_iter().map(|l|l.0).collect())
}

fn settings_text(text: &str) -> bool {
    // Natro's selected-gear picture does not match this client. Recognise the actual
    // settings panel's text instead; only this menu contains these headings/stat rows.
    // "Options:" is an outlined heading over the see-through panel and OCR loses it now and then
    // (alt 4, 2026-11-30); the plain "Follow ... on Twitter for codes" line reads reliably.
    let lines=text.to_ascii_lowercase();
    (lines.contains("codes") && (lines.contains("options") || lines.contains("twitter"))) || lines.contains("character stats") ||
        ["honey per pollen","honey at hive","movespeed","jump power","bond from treats","bee attack"].iter().filter(|s|lines.contains(**s)).count()>=2
}

fn is_open(n: &mut Nav) -> Result<bool> {
    Ok(settings_text(&panel_lines(n)?.join(" ")))
}

fn panel_speed(n: &mut Nav) -> Result<Option<f64>> {
    let values:Vec<_>=panel_lines(n)?.iter().filter_map(|l|parse_speed(l)).collect();
    Ok(if values.len()==1 {Some(values[0])} else {None})
}

fn confirm(n: &mut Nav) -> Result<Option<f64>> {
    let Some(speed)=panel_speed(n)? else {return Ok(None)};
    for _ in 0..2 {ms();if panel_speed(n)?!=Some(speed) {return Ok(None)}}
    Ok(Some(speed))
}

pub fn read(n: &mut Nav) -> Result<f64> {
    close_roblox_menu(n)?;
    // Alt 4's first setup (2026-11-30) failed twice: four clicks 0.5 s apart toggled the panel open
    // and shut again whenever OCR missed it, and a panel recognised once was then missed by the
    // final OCR pass (it was open in the failure frame). So give each click 3 s to show the panel,
    // keep trying for 25 s, and once recognised count it as open: the Movespeed row below must
    // still read the same three times, so a wrong screen still fails.
    let t0=std::time::Instant::now();
    let mut open=is_open(n)?;
    while !open && t0.elapsed()<Duration::from_secs(25) {
        n.s.click(250,(n.off_y+120) as u32)?;
        n.s.move_to(350,(n.off_y+100) as u32)?;
        for _ in 0..6 {ms();if is_open(n)? {open=true;break;}}
    }
    if t0.elapsed()>Duration::from_secs(3) {n.say(format!("  settings panel {} after {:.0}s",if open {"open"} else {"not open"},t0.elapsed().as_secs_f64()));}
    if !open {
        n.s.capture(Some((0,0,320,400)))?.save_png(crate::nav::AltConf::file().with_file_name("speed-menu-failure.png"))?;
        bail!("Character Stats menu did not open at HUD offset {}; speed remains unverified",n.off_y);
    }
    let result=(|| {
        if let Some(speed)=confirm(n)? {return Ok(speed);}
        n.s.move_to(150,(n.off_y+250) as u32)?;
        for _ in 0..40 {n.s.scroll(-1)?;std::thread::sleep(Duration::from_millis(40));}
        ms();
        for _ in 0..40 {
            if let Some(speed)=confirm(n)? {return Ok(speed);}
            n.s.move_to(150,(n.off_y+250) as u32)?;
            n.s.scroll(1)?;
            ms();
        }
        bail!("Movespeed was not readable in Character Stats; speed remains unverified")
    })();
    // a speed that was just read three times means the panel is open, whatever a last OCR pass says
    if result.is_ok() || is_open(n)? {n.s.click(250,(n.off_y+120) as u32)?;n.s.move_to(350,(n.off_y+100) as u32)?;ms();}
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn only_accepts_an_exact_movespeed_row() {
        assert_eq!(parse_speed("Movespeed: 32.2"),Some(32.2));
        assert_eq!(parse_speed("Move Speed: 31.9"),Some(31.9));
        for s in ["Jump Power: 75","Movespeed: 32.2%","Movespeed: 32.2 75","Movespeed: NaN","Movespeed: 0","Movespeed: 32,2","Movespeed bonus: 32.2"] {assert_eq!(parse_speed(s),None,"{s}");}
    }
    #[test] fn recognises_settings_headings_without_relying_on_the_stylised_promo_title() {
        assert!(settings_text("Prome Codes Follow for codes Options"));
        assert!(settings_text("Character Stats: Convert Rate: 345%"));
        assert!(settings_text("Movespeed: 32.2 Jump Power: 75"));
        // alt 4's open panel when OCR lost the outlined "Options:" heading (2026-11-30)
        assert!(settings_text("Prome Codes a Follow @OnettDev on Twitter for codes ee"));
        assert!(!settings_text("Codes"));
        assert!(!settings_text("Twitter"));
        assert!(!settings_text("Movespeed: 32.2"));
    }
    #[test] fn resume_requires_both_actual_menu_action_labels() {
        assert!(resume_row("L Leave R Respawn ESC"));
        assert!(!resume_row("Please leave the field"));
        assert!(!resume_row("Respawn"));
    }
}
