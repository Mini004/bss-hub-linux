//! Things asked for on the dashboard (not Natro's): harvest a planter now, plant one somewhere,
//! hand in a quest now, read the quest log now. The hub writes them with `bssctl request LINE`
//! (no nav lock, so it works while the alt farms) into `~/.config/bss/requests`; the farm loop
//! does them at the start of its next round, or `bssctl nav requests` does them at once when the
//! alt is not farming. `bssctl state` prints what the dashboard shows (planters, the latest quest
//! reading, what is queued) as one JSON object.

use crate::nav::Nav;
use crate::planter::{self, Harvest, Placed, Placing};
use anyhow::{anyhow, bail, Result};
use bss_path::Action;
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".config/bss")
}

fn file() -> PathBuf {
    dir().join("requests")
}

/// Check a request line and give it back in its canonical form.
pub fn parse(line: &str) -> Result<String> {
    let w: Vec<&str> = line.split_whitespace().collect();
    Ok(match w.as_slice() {
        ["planter-scan"] => "planter-scan".into(),
        ["ghost-report",n] if n.parse::<u32>().is_ok_and(|v|v<=3) => format!("ghost-report {n}"),
        ["ghost-manage",f] if crate::nav::FIELDS.contains(f) => format!("ghost-manage {f}"),
        ["ghost-recover",f] if crate::nav::FIELDS.contains(f) => format!("ghost-recover {f}"),
        ["ghost-forget",f] if crate::nav::FIELDS.contains(f) => format!("ghost-forget {f}"),
        ["ghost-confirm",f] if crate::nav::FIELDS.contains(f) => format!("ghost-confirm {f}"),
        ["planter-forget",slot,field,placed] if slot.parse::<u32>().is_ok_and(|v|(1..=3).contains(&v)) && crate::nav::FIELDS.contains(field) && placed.parse::<u64>().is_ok() => format!("planter-forget {slot} {field} {placed}"),
        ["harvest", slot] => {
            let s: u32 = slot.parse()?;
            if !(1..=3).contains(&s) {
                bail!("slot is 1..3");
            }
            format!("harvest {s}")
        }
        ["place", p, field] => {
            let p = planter::canonical(p).ok_or_else(|| anyhow!("unknown planter {p}"))?;
            if !crate::nav::FIELDS.contains(field) {
                bail!("unknown field {field}");
            }
            format!("place {p} {field}")
        }
        ["quest-talk", g] if crate::quest::known(g) && *g != "honey" => format!("quest-talk {g}"),
        ["quest-read"] => "quest-read".to_string(),
        _ => bail!("requests: harvest SLOT | place PLANTER FIELD | quest-talk GIVER | quest-read"),
    })
}

pub fn add(line: &str) -> Result<()> {
    let l = parse(line)?;
    std::fs::create_dir_all(dir())?;
    let mut all = std::fs::read_to_string(file()).unwrap_or_default();
    if !all.lines().any(|x| x == l) {
        all.push_str(&l);
        all.push('\n');
    }
    std::fs::write(file(), all)?;
    Ok(())
}

pub fn pending() -> Vec<String> {
    std::fs::read_to_string(file()).unwrap_or_default().lines().map(String::from).filter(|l| !l.is_empty()).collect()
}

/// Do the queued requests (and empty the queue first, so a failing one is not retried forever).
/// One JSON line each.
pub fn run(
    n: &mut Nav,
    load_gtp: &dyn Fn(&str) -> Result<Vec<Action>>,
    load_gtq: &dyn Fn(&str) -> Result<Vec<Action>>,
) -> Result<()> {
    let todo = pending();
    if todo.is_empty() {
        return Ok(());
    }
    std::fs::write(file(), "")?;
    for line in todo {
        crate::farm::status(format!("Request: {line}"));
        let w: Vec<&str> = line.split_whitespace().collect();
        let result = match w.as_slice() {
            ["ghost-report",count] => {crate::ghost::report(count.parse()?)?;"ghost count recorded".into()},
            ["ghost-manage",field] => {crate::ghost::adopt(field,&n.cfg)?;"tracking recovered planter; full-grown check required".into()},
            ["ghost-recover",field] => {let line=crate::ghost::recover(n,field,&load_gtp(field)?,true)?;println!("{line}");"recovered planter checked; normal planter routine refills free slots".into()},
            ["ghost-forget",field] => {crate::ghost::forget(field)?;"manual removal confirmed; recovery record cleared".into()},
            ["ghost-confirm",field] => {crate::ghost::confirm(field)?;"location confirmed by user; no harvest performed".into()},
            ["planter-forget",slot,field,placed] => {
                let slot:u32=slot.parse()?;let placed:u64=placed.parse()?;let mut state=planter::load_state();
                if state.get(&slot).is_some_and(|p|p.field==*field && p.placed_at==placed) {
                    state.remove(&slot);planter::save_state(&state)?;crate::ghost::harvested(field)?;
                    "manual removal confirmed; record cleared without game interaction".into()
                } else {"record changed; nothing cleared".into()}
            },
            ["planter-scan"] => {
                crate::ghost::request_scan()?;
                for line in crate::ghost::reconcile(n,load_gtp,true)? {println!("{line}");}
                "inspection completed; missing prompts remain unconfirmed".into()
            },
            ["harvest", slot] => {
                let slot: u32 = slot.parse()?;
                match planter::load_state().get(&slot).cloned() {
                    None => "no planter in that slot".to_string(),
                    Some(p) => {
                        let r = planter::harvest(n, &p.planter, &p.field, &load_gtp(&p.field)?, true)?;
                        planter::close_items(n)?;
                        if matches!(r, Harvest::Harvested) {
                            planter::record_gone(slot, &p)?;
                            crate::ghost::harvested(&p.field)?;
                        }
                        format!("{r:?}")
                    }
                }
            }
            ["place", p, field] => {
                let state = planter::load_state();
                let free = (1..=3).find(|s| !state.contains_key(s));
                if n.cfg.planter_avoid.iter().any(|f| f == field) {
                    format!("{field} is a keep-away field")
                } else if state.values().any(|x| x.field == *field) {
                    format!("a planter is already down in {field}")
                } else if state.values().any(|x| x.planter == *p) {
                    format!("{p} is already down")
                } else if free.is_some() {
                    let hours = planter::grow_hours(p, field).unwrap_or(6.0);
                    let r = planter::place(n, p, field, &load_gtp(field)?, hours)?;
                    if matches!(r, Placing::Placed) {
                        let now = planter::unix_now();
                        // what Natro's tables say it adds (for the automatic mode's sums)
                        let nectar = crate::auto::nectar_of(field).map(String::from);
                        let nm = crate::auto::table(field).iter().find(|t| t.0 == *p).map_or(1.0, |t| t.1);
                        let secs = (hours * 3600.0) as u64;
                        let est = ((secs as f64 * nm) / 864.0 * 10.0).round() / 10.0;
                        planter::record_placed(Placed { planter: p.to_string(), field: field.to_string(), placed_at: now, harvest_at: now + secs, nectar, est, user: false })?;
                    }
                    if let Placing::Landed(here) = &r {
                        planter::record_landed(p, here, planter::unix_now())?;
                    }
                    format!("{r:?}")
                } else {
                    "three planters are down already".to_string()
                }
            }
            ["quest-talk", g] => {
                let ok = crate::quest::talk(n, g, &load_gtq(g)?)?;
                if ok { "handed in / talked".to_string() } else { "no prompt for the giver".to_string() }
            }
            ["quest-read"] => {
                let givers: Vec<&str> = crate::quest::GIVERS.iter().map(|g| g.0).filter(|g| *g != "honey").collect();
                let qs = crate::quest::read(n, &givers)?;
                let p = crate::quest::plan(&qs, n.cfg.bees, true);
                crate::quest::save(&qs, &p)?;
                format!("{} quests read", qs.len())
            }
            _ => "unknown request".to_string(),
        };
        println!("{{\"request\":\"{line}\",\"result\":\"{}\"}}", result.replace('"', ""));
    }
    Ok(())
}

/// What the dashboard shows for this alt, as one JSON object.
pub fn state_json() -> String {
    let now = crate::kill::unix_now();
    let growth_now = planter::unix_now();
    let growth_uncertain = planter::load_state().values().any(|p|!p.user && crate::presence::uncertain(p.placed_at));
    let planters: Vec<String> = planter::load_state()
        .iter()
        .map(|(slot, p)| {
            format!(
                "{{\"slot\":{slot},\"planter\":\"{}\",\"field\":\"{}\",\"placed_at\":{},\"harvest_at\":{},\"nectar\":{},\"est\":{},\"grow_hours\":{},\"growth_uncertain\":{},\"user\":{}}}",
                p.planter,
                p.field,
                p.placed_at,
                p.harvest_at,
                p.nectar.as_ref().map_or("null".into(), |x| format!("\"{x}\"")),
                p.est,
                planter::grow_hours(&p.planter, &p.field).unwrap_or(0.0), !p.user && crate::presence::uncertain(p.placed_at), p.user
            )
        })
        .collect();
    let quests = std::fs::read_to_string(dir().join("quests.json")).ok().map(|s| s.trim().to_string()).filter(|s| s.starts_with('{')).unwrap_or("null".into());
    let req: Vec<String> = pending().iter().map(|l| format!("\"{l}\"")).collect();
    let tad = serde_json::to_string(&crate::tad::assignment(&crate::nav::AltConf::load())).unwrap_or("null".into());
    let ghosts=crate::ghost::view();
    let plan=plan_json();
    format!("{{\"now\":{now},\"growth_now\":{growth_now},\"growth_uncertain\":{growth_uncertain},\"planters\":[{}],\"ghosts\":{ghosts},\"quests\":{quests},\"requests\":[{}],\"tad\":{tad},\"plan\":{plan}}}", planters.join(","), req.join(","))
}

/// For the planter map: each field's nectar and the best planter the alt owns there, the nectar
/// targets, and what the next round would plant (`auto::preview`, from the last levels read).
fn plan_json() -> serde_json::Value {
    let cfg=crate::nav::AltConf::load();
    let (levels_t,levels)=crate::auto::saved_levels().unwrap_or_default();
    let max=crate::auto::round_max(&cfg,planter::unix_now());
    let next=if cfg.planter_mode=="auto" {crate::auto::preview(&cfg,&levels,&planter::load_state(),max)} else {vec![]};
    let fields:serde_json::Map<String,serde_json::Value>=crate::nav::FIELDS.iter().map(|f|(f.to_string(),serde_json::json!({
        "nectar":crate::auto::nectar_of(f),
        "best":crate::auto::best_owned(&cfg,f).map(|(p,nm,gm,h)|serde_json::json!({"planter":p,"nectar_x":nm,"growth_x":gm,"hours":h})),
    }))).collect();
    serde_json::json!({
        "mode":cfg.planter_mode,"max":max,"levels_t":levels_t,"levels":levels,
        "targets":crate::auto::priorities(&cfg),
        "next":next.iter().map(|p|serde_json::json!({"planter":p.planter,"field":p.field,"nectar":p.nectar,"est":p.est,"hours":(p.harvest_at-p.placed_at) as f64/3600.0})).collect::<Vec<_>>(),
        "fields":fields,
        // the slot editor: every planter a slot can hold, and Natro's grow time in each field
        "slot_planters":planter::SLOT_PLANTERS,
        "grow":crate::nav::FIELDS.iter().map(|f|(f.to_string(),planter::SLOT_PLANTERS.iter().filter_map(|p|Some((p.to_string(),serde_json::json!(planter::grow_hours(p,f)?)))).collect::<serde_json::Map<_,_>>().into())).collect::<serde_json::Map<String,serde_json::Value>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_lines() {
        assert_eq!(parse("planter-scan").unwrap(),"planter-scan");
        assert_eq!(parse("ghost-report 3").unwrap(),"ghost-report 3");
        assert!(parse("ghost-report 4").is_err());
        assert!(parse("ghost-report -1").is_err());
        assert!(parse("ghost-manage nowhere").is_err());
        assert_eq!(parse("planter-forget 1 bamboo 100").unwrap(),"planter-forget 1 bamboo 100");
        assert!(parse("planter-forget 4 bamboo 100").is_err());
        assert_eq!(parse("harvest 2").unwrap(), "harvest 2");
        assert_eq!(parse("place pesticide bamboo").unwrap(), "place PesticidePlanter bamboo");
        assert!(parse("place pesticide nowhere").is_err());
        assert!(parse("quest-talk honey").is_err());
        assert_eq!(parse("quest-talk polar").unwrap(), "quest-talk polar");
        assert!(parse("harvest 4").is_err());
    }
}
