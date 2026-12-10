//! bssctl: drive one alt's headless sway from the command line.
//! Run it as the alt's user with WAYLAND_DISPLAY and XDG_RUNTIME_DIR set, e.g.
//!   sudo -u bss1 env XDG_RUNTIME_DIR=/run/user/1002 WAYLAND_DISPLAY=wayland-1 bssctl info

mod ant;
mod auto;
mod boost;
mod collect;
mod farm;
mod kill;
mod nav;
mod pattern;
mod planter;
mod ghost;
mod quest;
mod requests;
mod presence;
mod tad;
mod stats;

use anyhow::{anyhow, bail, Context, Result};
use bss_vision::{hex, hud, Mask};
use bss_wl::{keys, Session};
use std::time::{Duration, Instant};

#[cfg(test)] mod recovery_tests {
    #[test] fn pineapple_walking_return_never_opens_a_glider() {
        let src=include_str!("../../../paths/natro/wf-pineapple.path");
        let ast=bss_path::parse(src).unwrap();
        for bees in [1,12,50] { for slot in 1..=6 {
            let actions=bss_path::expand(&ast,&bss_path::Ctx{slot,bees,method:bss_path::Method::Walk}).unwrap();
            assert!(!actions.iter().any(|a|matches!(a,bss_path::Action::Down(k)|bss_path::Action::Tap(k,_) if k=="e")));
        }}
    }
}

const USAGE: &str = "usage:
  bssctl info
  bssctl shot OUT.png [X Y W H]
  bssctl bench [--region X,Y,W,H] [--hz N] [--secs N]      (experiment 6)
  bssctl top                                               (read the BSS top bar)
  bssctl thumb [SCALE]          (dashboard: HUD json line + PPM thumbnail on stdout)
  bssctl key NAME [MS]          bssctl hold KEYS MS        (KEYS like w+a)
  bssctl click X Y              bssctl look DX DY          bssctl scroll N
  bssctl seat-hold              (service: keeps a keyboard + pointer on the seat; see the sway config)
  bssctl learn NAME DIR         (save the current E-prompt label as DIR/NAME.mask)
  bssctl run STEP...            (w:1.5  w+a:2:j  tap:e  click:X:Y  sleep:S  gather:S  shot:PATH  top)
  bssctl path check DIR|FILE    bssctl path show FILE [opts]    bssctl path run FILE [opts]
      opts: --slot N (1-6)  --method walk|cannon  --bees N  --speed STUDS_PER_S (default 28)
            --flip-lr --flip-fb   (mirror the path if the camera faces the other way)";

struct PathOpts {
    file: String,
    ctx: bss_path::Ctx,
    speed: f64,
    flip_lr: bool,
    flip_fb: bool,
}

impl PathOpts {
    fn parse(a: &[String]) -> Result<PathOpts> {
        let file = a.first().ok_or_else(|| anyhow!("path needs a FILE"))?.clone();
        let mut o = PathOpts {
            file,
            ctx: bss_path::Ctx { slot: 1, method: bss_path::Method::Walk, bees: 1 },
            speed: 28.0,
            flip_lr: false,
            flip_fb: false,
        };
        let mut i = 1;
        while i < a.len() {
            let v = a.get(i + 1);
            match a[i].as_str() {
                "--slot" => o.ctx.slot = v.ok_or_else(|| anyhow!("--slot N"))?.parse()?,
                "--bees" => o.ctx.bees = v.ok_or_else(|| anyhow!("--bees N"))?.parse()?,
                "--speed" => o.speed = v.ok_or_else(|| anyhow!("--speed S"))?.parse()?,
                "--method" => {
                    o.ctx.method = match v.map(String::as_str) {
                        Some("walk") => bss_path::Method::Walk,
                        Some("cannon") => bss_path::Method::Cannon,
                        _ => bail!("--method walk|cannon"),
                    }
                }
                "--flip-lr" => {
                    o.flip_lr = true;
                    i += 1;
                    continue;
                }
                "--flip-fb" => {
                    o.flip_fb = true;
                    i += 1;
                    continue;
                }
                other => bail!("unknown option {other}"),
            }
            i += 2;
        }
        if !(1..=6).contains(&o.ctx.slot) {
            bail!("--slot must be 1..6");
        }
        Ok(o)
    }

    fn load(&self) -> Result<Vec<bss_path::Action>> {
        let src = std::fs::read_to_string(&self.file).with_context(|| format!("reading {}", self.file))?;
        let stmts = bss_path::parse(&src).with_context(|| format!("parsing {}", self.file))?;
        bss_path::expand(&stmts, &self.ctx)
    }

    /// Map a path key to an evdev code, mirroring if asked.
    fn code(&self, k: &str) -> Result<u32> {
        let k = match k {
            "a" if self.flip_lr => "d",
            "d" if self.flip_lr => "a",
            "," if self.flip_lr => ".",
            "." if self.flip_lr => ",",
            "w" if self.flip_fb => "s",
            "s" if self.flip_fb => "w",
            other => other,
        };
        key(k)
    }
}

/// Which way home was verified for a field (2026-11-13, both alts). Natro's own return path is
/// the default. Dandelion's passes beside the ramp at the end of the hive row and our character
/// climbs it to a shop instead, so that field comes home along its way out, walked backwards
/// (6 of 6 on alt 1, 3 of 3 on alt 2). The backwards route does NOT work for clover (0 of 2).
fn return_by_reverse(field: &str) -> bool {
    matches!(field, "dandelion")
}

/// The way home always takes a path's walking branch: Natro's cannon/glider branches on the
/// way home (e.g. wf-pinetree's) toggle shift lock and press E on prompts we have not read.
fn walk_home(cfg: &nav::AltConf) -> nav::AltConf {
    let mut c = cfg.clone();
    c.method = bss_path::Method::Walk;
    c
}

/// The way out for a kill run: the verified ways, whatever the alt's move method: walking (all
/// the kill fields were walked out to on 2026-11-14), except pine tree, whose verified way is the
/// red cannon. The other fields' cannon branches are untested: with alt 2 on "cannon" the kill
/// runs reached the field and reset at once without a fight (the user, 2026-11-14).
/// The planter trips (`gtp-` paths) use the same rule.
fn kill_way(cfg: &nav::AltConf, field: &str) -> nav::AltConf {
    let mut c = cfg.clone();
    c.method = if cfg.bees>=25 && (field == "pinetree" || (cfg.method==bss_path::Method::Cannon && nav::cannon_fields(cfg).iter().any(|f|f==field))) { bss_path::Method::Cannon } else { bss_path::Method::Walk };
    c
}

// Planter approaches are different paths; a gtf test cannot certify a gtp cannon branch.
fn planter_way(cfg:&nav::AltConf,field:&str)->nav::AltConf {
    let mut c=cfg.clone();c.method=if field=="pinetree"&&cfg.bees>=25 {bss_path::Method::Cannon}else{bss_path::Method::Walk};c
}

/// Use Natro's cannon branch only after its own gtc label check passed at this speed.
fn collect_way(cfg: &nav::AltConf, item: &str) -> nav::AltConf {
    let mut c = cfg.clone();
    c.method=if cfg.bees>=25 && cfg.method==bss_path::Method::Cannon && (collect::needs_cannon(item)||collect::cannon_items(cfg).iter().any(|k|k==item)) {bss_path::Method::Cannon}else{bss_path::Method::Walk};
    c
}

/// Navigation with Natro's checks and movespeed correction (see nav.rs).
///   nav set KEY=VALUE...      speed, slot, bees, method (saved in ~/.config/bss/alt.conf)
///   nav info                  what the checks read right now
///   nav calibrate             measure the base move speed (on the spawn pad, before claiming a hive)
///   nav slots                 which hive slots are free (on the spawn pad)
///   nav claim [SLOT]          claim a hive (on the spawn pad)
///   nav reset                 reset the character and end on our hive pad, facing the hive
///   nav path FILE             run one path file
///   nav find-hive | convert
///   nav test FIELD... [--runs N] [--return]    reset -> go to field -> gather check [-> walk home -> convert]
///   nav farm FIELD [--cycles N] [--minutes M] [--pack P] [--pattern squares|lines] [--size S] [--reps N]
///                             the farming loop (farm.rs); one JSON line per trip; exit 3 = disconnected
fn nav_cmd(a: &[String]) -> Result<()> {
    use nav::{AltConf, Nav};
    let sub = a.first().map(String::as_str).unwrap_or("");
    let mut cfg = AltConf::load();
    // settings: no nav lock, so the hub can read and change them while the alt is farming
    if sub == "set" {
        for kv in &a[1..] {
            let (k, v) = kv.split_once('=').ok_or_else(|| anyhow!("KEY=VALUE"))?;
            cfg.apply(k.trim(), v.trim()).with_context(|| format!("{k}={v}"))?;
        }
        cfg.save()?;
        println!("{}", cfg.to_json());
        return Ok(());
    }
    if sub == "get" {
        println!("{}", cfg.to_json());
        return Ok(());
    }
    if sub == "farm" && !cfg.speed_ready() {bail!("Complete automatic movespeed setup using Join BSS before farming");}
    // Natro's settings for a field (FieldDefault), as `nav set` keys
    if sub == "defaults" {
        let field = a.get(1).ok_or_else(|| anyhow!("nav defaults FIELD"))?;
        println!("{}", farm::field_default_json(field).ok_or_else(|| anyhow!("no defaults for {field}"))?);
        return Ok(());
    }
    let paths_dir = std::env::var("BSS_PATHS").unwrap_or_else(|_| "/usr/local/share/bss/paths/natro".into());
    let load_path = |name: &str, cfg: &AltConf| -> Result<Vec<bss_path::Action>> {
        let file = if name.contains('/') { name.to_string() } else { format!("{paths_dir}/{name}.path") };
        let src = std::fs::read_to_string(&file).with_context(|| format!("reading {file}"))?;
        let ctx = bss_path::Ctx { slot: cfg.slot, method: cfg.method, bees: cfg.bees };
        bss_path::expand(&bss_path::parse(&src)?, &ctx)
    };
    let mut n = Nav::new(cfg)?;
    let res = (|| -> Result<()> {
        match sub {
            "info" => {
                let in_game = n.in_game()?;
                println!("offset_y={} in_game={in_game} conf={:?}", n.off_y, n.cfg);
                let p = n.prompts()?;
                println!("prompts={p:?}");
                let b = n.buffs()?;
                let (v, pack, facing, shift) = (n.movespeed()?, n.backpack()?, n.facing_hives()?, n.shift_lock()?);
                println!("buffs={b:?} movespeed={v:.2} backpack={pack:?} facing_hives={facing} shift_lock={shift}");
            }
            "calibrate" => {
                let passes = a.get(1).map(|v| v.parse()).transpose()?.unwrap_or(10);
                let v = n.calibrate(passes)?;
                println!("speed={v}");
            }
            "speed-stat" => {
                let base=nav::BaseSpeed::from_stat(n.cfg.speed);
                let before=n.buffs()?;
                let displayed=stats::read(&mut n)?;
                let after=n.buffs()?;
                println!("{}",serde_json::json!({"displayed_movespeed":displayed,"predicted_before":base.with(&before),"predicted_after":base.with(&after),"buffs_before":before,"buffs_after":after,"saved_speed":n.cfg.speed}));
            }
            "slots" => println!("free={:?}", n.detect_hive_slots()?),
            "claim" => {
                let want = a.get(1).map(|v| v.parse()).transpose()?;
                println!("claimed slot {}", n.claim_hive(want)?);
            }
            "arrive" => {
                let want = a.get(1).map(|v| v.parse()).transpose()?.or(Some(n.cfg.slot));
                println!("claimed slot {}", n.arrive(want)?);
            }
            "wait" => {
                // `wait hop`: after an in-place hop (cordial-hop) the old server's picture, top bar
                // included, can stay up for seconds (EXPERIMENTS 12-05): first let it go (at most 15 s)
                if a.get(1).map(String::as_str) == Some("hop") {
                    let t0 = std::time::Instant::now();
                    while n.in_game()? && t0.elapsed().as_secs() < 15 {
                        std::thread::sleep(std::time::Duration::from_millis(300));
                    }
                }
                n.wait_in_game(120)?;
                println!("in game");
            }
            "watch" => {
                let secs = a.get(1).map(|v| v.parse()).transpose()?.unwrap_or(30);
                n.gather_watch(secs)?;
            }
            "reset" => println!("home: {}", n.go_home()?),
            "respawn" => {
                n.reset()?;
                let spawn = n.detect_spawn()?;
                println!("respawned; on the spawn pad facing the hives: {spawn}");
            }
            "home" => println!("home: {}", n.home()?),
            "find-hive" => println!("found={}", n.find_hive()?),
            "convert" => println!("converted={}", n.convert(120)?),
            "path" => {
                let actions = load_path(a.get(1).ok_or_else(|| anyhow!("nav path FILE"))?, &n.cfg)?;
                n.run_actions(&actions)?;
            }
            "test" => {
                let mut fields = vec![];
                let (mut runs, mut ret) = (3u32, false);
                // None = the way home that was verified for the field (see `return_by_reverse`)
                let mut force_reverse: Option<bool> = None;
                let mut i = 1;
                while i < a.len() {
                    match a[i].as_str() {
                        "--runs" => {
                            runs = a.get(i + 1).ok_or_else(|| anyhow!("--runs N"))?.parse()?;
                            i += 1;
                        }
                        "--return" => ret = true,
                        // come home along the way out, walked backwards, instead of Natro's wf- path
                        "--reverse" => (ret, force_reverse) = (true, Some(true)),
                        "--natro" => (ret, force_reverse) = (true, Some(false)),
                        f => fields.push(f.to_string()),
                    }
                    i += 1;
                }
                // BSS_NAV_LOG=1 keeps the step-by-step notes on (for finding out why a run failed)
                n.log = std::env::var_os("BSS_NAV_LOG").is_some();
                for field in &fields {
                    let reverse = force_reverse.unwrap_or_else(|| return_by_reverse(field));
                    let (mut ok_field, mut ok_hive) = (0, 0);
                    for run in 1..=runs {
                        let t0 = Instant::now();
                        let home = match n.go_home() {
                            Ok(h) => h.to_string(),
                            Err(e) => {
                                println!("{{\"field\":\"{field}\",\"run\":{run},\"error\":\"{e}\"}}");
                                continue;
                            }
                        };
                        n.key_delay = 0;
                        let out = load_path(&format!("gtf-{field}"), &n.cfg)?;
                        n.run_actions(&out)?;
                        n.release();
                        let t_field = t0.elapsed().as_secs_f64();
                        let field_ok = n.gather_probe(3.0)?;
                        ok_field += field_ok as u32;
                        let mut hive = String::from("null");
                        if ret && field_ok {
                            let back = if reverse {
                                bss_path::reverse(&out).ok_or_else(|| anyhow!("gtf-{field} cannot be walked backwards (it jumps or uses a cannon)"))?
                            } else {
                                load_path(&format!("wf-{field}"), &walk_home(&n.cfg))?
                            };
                            n.run_actions(&back)?;
                            n.release();
                            let found = n.find_hive()?;
                            let conv = found && n.convert(90)?;
                            ok_hive += conv as u32;
                            hive = format!("{{\"found\":{found},\"converted\":{conv}}}");
                        }
                        println!(
                            "{{\"field\":\"{field}\",\"run\":{run},\"home\":\"{home}\",\"field_ok\":{field_ok},\"to_field_s\":{t_field:.1},\"hive\":{hive},\"total_s\":{:.1}}}",
                            t0.elapsed().as_secs_f64()
                        );
                    }
                    let way = if !ret {
                        "none"
                    } else if reverse {
                        "reverse"
                    } else {
                        "natro"
                    };
                    println!("{{\"summary\":\"{field}\",\"field_ok\":\"{ok_field}/{runs}\",\"hive_ok\":\"{ok_hive}/{runs}\",\"return\":\"{way}\"}}");
                }
            }
            "kill" => {
                // nav kill [MONSTER...]: kill now (default: the alt's `kill` setting), ignoring timers
                n.log = std::env::var_os("BSS_NAV_LOG").is_some();
                let want: Vec<String> = if a.len() > 1 { a[1..].iter().map(|s| s.to_ascii_lowercase()).collect() } else { n.cfg.kill.clone() };
                let ms: Vec<&kill::Monster> = kill::BUGS.iter().filter(|m| want.iter().any(|w| w == m.key)).collect();
                let kc = n.cfg.clone();
                for l in kill::run(&mut n, &ms, &|f| load_path(&format!("gtf-{f}"), &kill_way(&kc, f)))? {
                    println!("{l}");
                }
            }
            "collect" => {
                // nav collect [ITEM...]: collect now (default: the alt's `collect` setting), ignoring cooldowns
                n.log = std::env::var_os("BSS_NAV_LOG").is_some();
                let want: Vec<String> = if a.len() > 1 { a[1..].iter().map(|s| s.to_ascii_lowercase()).collect() } else { n.cfg.collect.clone() };
                let items: Vec<&collect::Item> = collect::ITEMS.iter().filter(|i| want.iter().any(|w| w == i.key)).collect();
                let cc = n.cfg.clone();
                let cannon_test=a.iter().any(|s|s=="--cannon");
                let dry=a.iter().any(|s|s=="--dry");
                if cannon_test && cc.bees<25 {bail!("red cannon requires 25 bees");}
                if cc.bees<25 && items.iter().any(|i|collect::needs_cannon(i.key)) {bail!("this dispenser requires the red cannon (25 bees)");}
                collect::run_checked(&mut n, &items, &|k| {
                    let mut route=collect_way(&cc,k);
                    if cannon_test {route.method=bss_path::Method::Cannon;}
                    load_path(&format!("gtc-{k}"), &route)
                },dry,cannon_test)?;
            }
            "ant" => {
                // nav ant [--dry]: Ant Pass dispenser, then the Ant Challenge now (dry: read the
                // prompts, press nothing)
                n.log = std::env::var_os("BSS_NAV_LOG").is_some();
                if n.cfg.bees < 20 { bail!("the Ant Gate needs 20 bees"); }
                let ac = n.cfg.clone();
                for l in ant::run(&mut n, &|k| load_path(&format!("gtc-{k}"), &collect_way(&ac, k)), a.iter().any(|x| x == "--dry"))? {
                    println!("{l}");
                }
            }
            "booster" => {
                n.log = std::env::var_os("BSS_NAV_LOG").is_some();
                let key = a.get(1).ok_or_else(|| anyhow!("nav booster blue|red|mountain [--dry]"))?;
                let cfg = walk_home(&n.cfg);
                let out = load_path(&format!("gtb-{key}"), &cfg)?;
                boost::visit(&mut n, key, &out, a.iter().any(|a| a == "--dry"))?;
            }
            "quests" => {
                // nav quests [GIVER...]: read the quest log and print each quest and the plan (no hand-in)
                n.log = std::env::var_os("BSS_NAV_LOG").is_some();
                let want: Vec<String> = if a.len() > 1 { a[1..].iter().map(|s| s.to_ascii_lowercase()).collect() } else { n.cfg.quests.clone() };
                let g: Vec<&str> = want.iter().map(String::as_str).collect();
                let qs = quest::read(&mut n, &g)?;
                for q in &qs {
                    println!("{}", q.json());
                }
                let p = quest::plan(&qs, n.cfg.bees, true);
                quest::save(&qs, &p)?;
                println!("{p:?}");
            }
            "quest-watch" => {
                // nav quest-watch GIVER [SECS] [FIELD]: the quest check of a quest trip, standing
                // still: open the log at the quest, look every 5 s, print, close (no gathering)
                n.log = std::env::var_os("BSS_NAV_LOG").is_some();
                let giver = a.get(1).ok_or_else(|| anyhow!("nav quest-watch GIVER [SECS] [FIELD]"))?.to_ascii_lowercase();
                let secs: u64 = a.get(2).map(|s| s.parse()).transpose()?.unwrap_or(30);
                let field = a.get(3).cloned().unwrap_or_else(|| "none".into());
                match quest::watch_start(&mut n, &giver, &field)? {
                    None => println!("{{\"quest_watch\":\"{giver}\",\"found\":false}}"),
                    Some(mut w) => {
                        let t0 = std::time::Instant::now();
                        while t0.elapsed().as_secs() < secs {
                            std::thread::sleep(std::time::Duration::from_secs(5));
                            let stop = w.check(&mut n)?;
                            println!("{}", serde_json::json!({"t": t0.elapsed().as_secs(), "log_open": quest::log_open(&mut n)?, "bars": w.bars(), "colours": w.last.iter().map(|b| format!("{b:?}")).collect::<Vec<_>>(), "stop": stop}));
                            if stop.is_some() { break; }
                        }
                        quest::watch_end(&mut n)?;
                    }
                }
            }
            "requests" => {
                // do what the dashboard queued now (the hub runs this when the alt is not farming)
                n.log = std::env::var_os("BSS_NAV_LOG").is_some();
                let rc = n.cfg.clone();
                let qc = walk_home(&n.cfg);
                requests::run(&mut n, &|f| load_path(&format!("gtp-{f}"), &planter_way(&rc, f)), &|g| load_path(&format!("gtq-{g}"), &qc))?;
            }
            "quest-talk" => {
                // nav quest-talk GIVER: walk to the giver and hand in / take a quest
                n.log = std::env::var_os("BSS_NAV_LOG").is_some();
                let giver = a.get(1).ok_or_else(|| anyhow!("nav quest-talk GIVER"))?.to_ascii_lowercase();
                let out = load_path(&format!("gtq-{giver}"), &walk_home(&n.cfg))?;
                println!("{{\"quest\":\"{giver}\",\"talk\":{}}}", quest::talk(&mut n, &giver, &out)?);
            }
            "bars" => println!("health_bars={:?}", n.health_bar_spots(10)?),
            "labels" => {
                for (name, s) in n.label_scores()? {
                    println!("{s:.3} {name}");
                }
            }
            // ---- planters (planter.rs)
            "planter-count" => {
                // nav planter-count PLANTER: its "available/owned" count in the item list (read only)
                n.log = true;
                let p = planter::canonical(a.get(1).ok_or_else(|| anyhow!("nav planter-count PLANTER"))?).ok_or_else(|| anyhow!("unknown planter"))?;
                println!("{p}: {:?}", planter::inventory_count(&mut n, p)?);
            }
            "items" => {
                let p = planter::canonical(a.get(1).ok_or_else(|| anyhow!("nav items PLANTER"))?).ok_or_else(|| anyhow!("unknown planter"))?;
                let at = planter::find_item(&mut n, p)?;
                println!("{p} at {at:?}");
                if !a.iter().any(|x| x == "--keep-open") {
                    planter::close_items(&mut n)?;
                }
            }
            "tend" => {
                // one round of the planter step, as the farm does it (manual or automatic)
                n.log = std::env::var_os("BSS_NAV_LOG").is_some();
                let pc = n.cfg.clone();
                let lines = if pc.planter_mode == "auto" {
                    auto::tend(&mut n, &|f| load_path(&format!("gtp-{f}"), &planter_way(&pc, f)))?
                } else {
                    planter::tend(&mut n, &|f| load_path(&format!("gtp-{f}"), &planter_way(&pc, f)))?
                };
                for l in lines {
                    println!("{l}");
                }
            }
            "planter-scan" => {
                let pc=n.cfg.clone();
                if a.len()>1 {
                    for field in &a[1..] {
                        if !nav::FIELDS.contains(&field.as_str()) {bail!("unknown field");}
                        ghost::check(&mut n,field,&load_path(&format!("gtp-{field}"),&planter_way(&pc,field))?)?;
                    }
                } else {for line in ghost::reconcile(&mut n,&|f|load_path(&format!("gtp-{f}"),&planter_way(&pc,f)),true)? {println!("{line}");}}
            }
            "planter-way" => {
                // nav planter-way FIELD... [--runs N]: walk the planter way (`gtp-FIELD`) from the
                // hive and read where it ended from the game's honey notice. Saved per field: a way
                // that ended in another field is not planted by the macro until a run arrives.
                let (mut runs, mut fields) = (1u32, vec![]);
                let mut i = 1;
                while i < a.len() {
                    if a[i] == "--runs" {
                        runs = a.get(i + 1).ok_or_else(|| anyhow!("--runs N"))?.parse()?;
                        i += 1;
                    } else {
                        fields.push(a[i].clone());
                    }
                    i += 1;
                }
                n.log = std::env::var_os("BSS_NAV_LOG").is_some();
                let pc = n.cfg.clone();
                for field in &fields {
                    if !nav::FIELDS.contains(&field.as_str()) {
                        bail!("unknown field {field}");
                    }
                    let out = load_path(&format!("gtp-{field}"), &planter_way(&pc, field))?;
                    let mut landed: Vec<Option<String>> = vec![];
                    for run in 1..=runs {
                        let t0 = Instant::now();
                        let home = n.go_home()?.to_string();
                        n.shift_lock_off()?;
                        n.key_delay = 0;
                        n.run_actions(&out)?;
                        n.release();
                        let walk_s = t0.elapsed().as_secs_f64();
                        // a picture of where the way ended (the honey notice is rare on weak alts)
                        let dir = std::path::PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".cache/bss/planter-way");
                        std::fs::create_dir_all(&dir)?;
                        let shot = dir.join(format!("{field}-{run}.png"));
                        n.s.capture(None)?.save_png(shot.display().to_string())?;
                        // no pollen: not in a field (swinging at the hive opens bee panels)
                        let in_field = n.gather_probe(2.0)?;
                        let here = if in_field { ghost::field_here(&mut n, field)? } else { None };
                        println!("{}", serde_json::json!({"planter_way": field, "run": run, "home": home, "walk_s": (walk_s * 10.0).round() / 10.0, "in_field": in_field, "landed": here, "shot": shot}));
                        landed.push(here);
                    }
                    let wrong = landed.iter().flatten().find(|l| *l != field).cloned();
                    if let Some(other) = &wrong {
                        planter::save_way(field, other)?;
                    } else if landed.iter().all(|l| l.as_deref() == Some(field.as_str())) {
                        planter::save_way(field, field)?;
                    }
                    let arrived = landed.iter().filter(|l| l.as_deref() == Some(field.as_str())).count();
                    println!("{}", serde_json::json!({"summary": field, "arrived": format!("{arrived}/{runs}"), "elsewhere": wrong, "saved": planter::load_ways().get(field.as_str()).map(|w| &w.0)}));
                }
            }
            "planter-recover" => {
                let field=a.get(1).ok_or_else(||anyhow!("nav planter-recover FIELD"))?;
                let pc=n.cfg.clone();let path=load_path(&format!("gtp-{field}"),&planter_way(&pc,field))?;
                println!("{}",ghost::recover(&mut n,field,&path,true)?);
            }
            "nectar" => {
                // Natro's nectar reading, all five
                let all: Vec<String> = auto::NECTARS.iter().map(|(k, _, _)| k.to_string()).collect();
                for (nectar, p) in auto::levels(&mut n, &all)? {
                    println!("{nectar}: {p}%");
                }
            }
            "planters" => {
                for (slot, p) in planter::load_state() {
                    let left = p.harvest_at as i64 - planter::unix_now() as i64;
                    println!("slot {slot}: {} in {}, full in {:.1} h", p.planter, p.field, left as f64 / 3600.0);
                }
            }
            "plant" => {
                let p = planter::canonical(a.get(1).ok_or_else(|| anyhow!("nav plant PLANTER FIELD"))?).ok_or_else(|| anyhow!("unknown planter"))?;
                let field = a.get(2).ok_or_else(|| anyhow!("nav plant PLANTER FIELD"))?.to_ascii_lowercase().replace(' ', "");
                let hours = planter::grow_hours(p, &field).ok_or_else(|| anyhow!("no grow time for {p} in {field}"))?;
                if n.cfg.planter_avoid.contains(&field) {
                    bail!("{field} holds one of the user's own planters (planter_avoid); not placing there");
                }
                let state = planter::load_state();
                if state.values().any(|s| s.field == field || s.planter == p) {
                    bail!("a slot already has a planter in {field} or a {p}");
                }
                if state.len() >= 3 {bail!("all 3 slots are taken");}
                n.log = std::env::var_os("BSS_NAV_LOG").is_some();
                let out = load_path(&format!("gtp-{field}"), &n.cfg)?;
                let r = planter::place(&mut n, p, &field, &out, hours)?;
                println!("{{\"plant\":\"{p}\",\"field\":\"{field}\",\"result\":\"{r:?}\"}}");
                if matches!(r, planter::Placing::Placed) {
                    let at = planter::unix_now();
                    planter::record_placed(planter::Placed { planter: p.into(), field, placed_at: at, harvest_at: at + (hours * 3600.0) as u64, nectar: None, est: 0.0, user: false })?;
                } else if let planter::Placing::Landed(here) = &r {
                    planter::record_landed(p, here, planter::unix_now())?;
                }
            }
            "harvest" => {
                let field = a.get(1).ok_or_else(|| anyhow!("nav harvest FIELD [--early]"))?.to_ascii_lowercase().replace(' ', "");
                let early = a.iter().any(|x| x == "--early");
                // only a planter in one of the slots (the macro's own or one the user entered)
                let (slot, placed) = planter::load_state().iter().find(|(_, p)| p.field == field).map(|(s, p)| (*s, p.clone())).ok_or_else(|| anyhow!("no slot has a planter in {field}"))?;
                n.log = std::env::var_os("BSS_NAV_LOG").is_some();
                let out = load_path(&format!("gtp-{field}"), &n.cfg)?;
                let r = planter::harvest(&mut n, &placed.planter, &field, &out, early)?;
                println!("{{\"harvest\":\"{}\",\"field\":\"{field}\",\"result\":\"{r:?}\"}}", placed.planter);
                if matches!(r, planter::Harvest::Harvested) {
                    planter::record_gone(slot, &placed)?;
                    ghost::harvested(&field)?;
                }
            }
            "farm" => {
                // The alt's saved settings (alt.conf, the hub's Gather page) are read again at the
                // start of every trip, so a change applies from the next trip. Options given here
                // override them for this run only.
                let mut over: Vec<(&str, String)> = vec![];
                let (mut cycles, mut force_reverse) = (1u32, None);
                let mut i = 1;
                while i < a.len() {
                    let v = a.get(i + 1).cloned().ok_or_else(|| anyhow!("{} needs a value", a[i]));
                    let key = match a[i].as_str() {
                        "--cycles" => {
                            cycles = v?.parse()?;
                            i += 2;
                            continue;
                        }
                        "--sprinkler" => "sprinkler",
                        "--method" => "method",
                        "--spot" => "spot",
                        "--dist" => "dist",
                        "--minutes" => "minutes",
                        "--pack" => "pack",
                        "--pattern" => "pattern",
                        "--size" => "size",
                        "--reps" | "--width" => "width",
                        "--rotate" => "rotate",
                        "--turns" => "turns",
                        flag => {
                            match flag {
                                // Natro's settings for the field (FieldDefault), for this run
                                "--natro-defaults" => over.push(("natro_defaults", String::new())),
                                "--invert-fb" => over.push(("invert_fb", "1".into())),
                                "--invert-lr" => over.push(("invert_lr", "1".into())),
                                "--reverse" => force_reverse = Some(true),
                                "--natro" => force_reverse = Some(false),
                                f if !f.starts_with("--") => over.push(("field", f.to_string())),
                                other => bail!("unknown option {other} (nav farm [FIELD] [--cycles N (0 = until stopped)] [--minutes M] [--pack P] [--pattern squares|lines] [--size XS..XL] [--width N] [--sprinkler TYPE] [--spot upper-left|center|...] [--dist 1..10])"),
                            }
                            i += 1;
                            continue;
                        }
                    };
                    over.push((key, v?));
                    i += 2;
                }
                n.log = std::env::var_os("BSS_NAV_LOG").is_some();
                let settings = |over: &[(&str, String)]| -> Result<AltConf> {
                    let mut c = AltConf::load();
                    for (k, v) in over {
                        if *k == "natro_defaults" {
                            continue;
                        }
                        c.apply(k, v).with_context(|| format!("{k}={v}"))?;
                    }
                    // --natro-defaults: the field's FieldDefault on top (after FIELD is known)
                    if over.iter().any(|(k, _)| *k == "natro_defaults") {
                        let d = farm::field_default(&c.field).ok_or_else(|| anyhow!("no Natro defaults for {}", c.field))?;
                        for (k, v) in [
                            ("pattern", d.pattern.to_string()),
                            ("size", d.size.to_string()),
                            ("width", d.width.to_string()),
                            ("rotate", d.rotate.to_string()),
                            ("turns", d.turns.to_string()),
                            ("spot", d.spot.to_string()),
                            ("dist", d.dist.to_string()),
                            ("invert_fb", d.invert_fb.to_string()),
                            ("invert_lr", d.invert_lr.to_string()),
                        ] {
                            c.apply(k, &v)?;
                        }
                    }
                    Ok(c)
                };
                settings(&over)?; // check the options before the first trip
                let (mut done, mut ok, mut failed_in_a_row) = (0u32, 0u32, 0u32);
                let mut blocked = std::collections::HashMap::<String,u64>::new();
                while cycles == 0 || done < cycles {
                    done += 1;
                    n.cfg = settings(&over)?;
                    // A disconnect between trips: only the gather trip looked for one, so on
                    // 2026-11-15 alt 2 (disconnected at 04:16) failed every round "after the
                    // reset" with an ordinary error until morning and the hub never rejoined.
                    // Now: look first, and an error with the game out of view is a disconnect
                    // (exit 3, the hub rejoins).
                    if farm::disconnected(&mut n)? {
                        return Err(anyhow!(farm::Disconnected));
                    }
                    // what the dashboard asked for comes first
                    if !requests::pending().is_empty() {
                        let rc = n.cfg.clone();
                        let qc = walk_home(&n.cfg);
                        if let Err(e) = requests::run(&mut n, &|f| load_path(&format!("gtp-{f}"), &planter_way(&rc, f)), &|g| load_path(&format!("gtq-{g}"), &qc)) {
                            farm::recover_step(&mut n, e)?;
                        }
                    }
                    // Natro's main loop order: planters, then the bug run, then a gather trip
                    let pc = n.cfg.clone();
                    // a slot the user entered is harvested on time even with no planters set up
                    let slots = !planter::load_state().is_empty();
                    if pc.planter_mode == "auto" || !pc.planters.is_empty() || slots {
                        farm::status("Planters");
                    }
                    let lines = if pc.planter_mode == "auto" {
                        auto::tend(&mut n, &|f| load_path(&format!("gtp-{f}"), &planter_way(&pc, f)))
                    } else if !pc.planters.is_empty() || slots {
                        planter::tend(&mut n, &|f| load_path(&format!("gtp-{f}"), &planter_way(&pc, f)))
                    } else {
                        Ok(vec![])
                    };
                    let lines = match lines {
                        Ok(l) => l,
                        Err(e) => { farm::recover_step(&mut n, e)?; vec![] },
                    };
                    for l in lines {
                        println!("{l}");
                    }
                    // Natro's quests (its QuestRotate): read the log, hand in what is done; the
                    // open objectives add monsters to this round's bug run and pick its field
                    let mut qplan = quest::Plan::default();
                    if !n.cfg.quests.is_empty() {
                        let qc = walk_home(&n.cfg);
                        let givers = n.cfg.quests.clone();
                        match quest::round(&mut n, &givers, &|g| load_path(&format!("gtq-{g}"), &qc)) {
                            Ok(p) => qplan = p,
                            Err(e) => farm::recover_step(&mut n, e)?,
                        }
                    }
                    let mut kcfg = n.cfg.clone();
                    for m in &qplan.kill {
                        if !kcfg.kill.iter().any(|k| k == m) {
                            kcfg.kill.push(m.to_string());
                        }
                    }
                    let due = kill::due(&kcfg, &kill::load_timers(), kill::unix_now());
                    if !due.is_empty() {
                        let kc = n.cfg.clone();
                        match kill::run(&mut n, &due, &|f| load_path(&format!("gtf-{f}"), &kill_way(&kc, f))) {
                            Ok(ls) => ls.iter().for_each(|l| println!("{l}")),
                            Err(e) => farm::recover_step(&mut n, e)?,
                        }
                    }
                    // Natro's Collect comes after the bug run
                    let items = collect::due(&n.cfg, &collect::load_timers(), kill::unix_now());
                    if !items.is_empty() {
                        let cc = n.cfg.clone();
                        if let Err(e) = collect::run(&mut n, &items, &|k| load_path(&format!("gtc-{k}"), &collect_way(&cc, k))) {
                            farm::recover_step(&mut n, e)?;
                        }
                    }
                    // Natro's nm_Ant (part of its Collect): a Bucko/Riley ant objective
                    if qplan.ant && ant::due(n.cfg.bees, collect::load_timers().get("antpass").copied().unwrap_or(0), ant::load_none(), kill::unix_now()) {
                        let ac = n.cfg.clone();
                        match ant::run(&mut n, &|k| load_path(&format!("gtc-{k}"), &collect_way(&ac, k)), false) {
                            Ok(ls) => ls.iter().for_each(|l| println!("{l}")),
                            Err(e) => farm::recover_step(&mut n, e)?,
                        }
                    }
                    // nm_toAnyBooster, then Natro's Boost-before-Quest gather override.
                    let bc = walk_home(&n.cfg);
                    let following = tad::assignment(&n.cfg);
                    let boosted = if following.is_none() && (!n.cfg.boosters.is_empty() || n.cfg.boost_chase || !qplan.boost.is_empty()) {
                        match boost::round(&mut n, &qplan.boost, &|k| load_path(&format!("gtb-{k}"), &bc)) {
                            Ok(f) => f,
                            Err(e) => { farm::recover_step(&mut n, e)?; None },
                        }
                    } else { None };
                    let quest_field = qplan.gather.filter(|f| *f != n.cfg.field.as_str());
                    let override_field = following.as_ref().map(|l| l.field.clone()).or(boosted.clone()).or_else(|| quest_field.map(String::from))
                        .filter(|f| blocked.get(f).copied().unwrap_or(0) <= kill::unix_now());
                    if let Some(field) = &override_field {
                        farm::apply_defaults(&mut n.cfg, field, if boosted.is_some() || following.is_some() { None } else { Some(5.0) })?;
                        println!("{}", serde_json::json!({"override":if following.is_some() {"tad"} else if boosted.is_some() {"boost"} else {"quest"},"field":field}));
                    }
                    let mut g = farm::Gather::from_conf(&n.cfg)?;
                    g.boost_field = boosted.clone().filter(|_| override_field.is_some());
                    g.follow_source = following.as_ref().map(|l| l.source).filter(|_| override_field.is_some());
                    g.waiting_for_tad = n.cfg.tad_role == "follower" && following.is_none();
                    // a quest trip: Natro's quest check while gathering (the log stays open)
                    g.quest = qplan.gather_for.filter(|_| override_field.is_some() && following.is_none() && boosted.is_none() && quest_field.is_some());
                    // test: BSS_QUEST_WATCH=GIVER watches that quest on any trip (only its whole quest ends it)
                    if g.quest.is_none() {
                        g.quest = std::env::var("BSS_QUEST_WATCH").ok().and_then(|v| quest::GIVERS.iter().map(|g| g.0).find(|g| *g == v));
                    }
                    // gumdrops on a goo objective (for alts without Gummy Boots)
                    if following.is_none() && boosted.is_none() && qplan.gather.is_some() && qplan.goo && n.cfg.gumdrops != "off" {
                        let (slot, secs) = n.cfg.gumdrops.split_once(':').unwrap_or((n.cfg.gumdrops.as_str(), "10"));
                        g.hotbar = Some((slot.parse().unwrap_or(0), secs.parse().unwrap_or(10.0)));
                        println!("{{\"gumdrops\":\"slot {slot} every {secs} s\"}}");
                    }
                    let field = n.cfg.field.clone();
                    match (following.as_ref(), boosted.as_deref(), quest_field, qplan.gather_for) {
                        _ if override_field.is_none() => farm::status(format!("Gathering: {field} (saved settings)")),
                        (Some(l), _, _, _) => farm::status(format!("Tad sync (alt {}): gathering {field}", l.source)),
                        (_, Some(_), _, _) => farm::status(format!("Boost: gathering {field}")),
                        (_, _, Some(_), Some(giver)) => farm::status(format!("Quest {giver}: gathering {field}")),
                        _ => farm::status(format!("Gathering: {field}")),
                    }
                    let out = if override_field.is_some() { load_path(&format!("gtf-{field}"), &kill_way(&n.cfg, &field))? } else { load_path(&format!("gtf-{field}"), &n.cfg)? };
                    // walking the way out backwards only works from where it ends, i.e. after a
                    // pattern that comes back to its start; after one that does not (Natro's
                    // corner patterns) Natro's own way home is the one that works (dandelion
                    // 2026-11-14: found the hive from the corner, never from the middle)
                    let closed = farm::pattern_closed(&g, &field)?;
                    let back = if force_reverse.unwrap_or_else(|| return_by_reverse(&field) && closed) {
                        bss_path::reverse(&out).ok_or_else(|| anyhow!("gtf-{field} cannot be walked backwards (it jumps or uses a cannon)"))?
                    } else {
                        load_path(&format!("wf-{field}"), &walk_home(&n.cfg))?
                    };
                    let (converted, line) = match farm::cycle(&mut n, &field, &out, &back, &g) {
                        Ok(r) => r,
                        Err(e) => { farm::recover_step(&mut n,e)?; (false,format!("\"field\":\"{field}\",\"failed\":\"navigation\"")) },
                    };
                    if !converted && override_field.is_some() {
                        blocked.insert(field.clone(), kill::unix_now()+600);
                        farm::status(format!("Route failed for {field}; using saved field on following trips (retry in 10 min)"));
                    }
                    println!("{{\"cycle\":{done},{line}}}");
                    ok += converted as u32;
                    failed_in_a_row = if converted { 0 } else { failed_in_a_row + 1 };
                    if failed_in_a_row >= 5 {
                        farm::status("Repeated gather failures; other routines remain enabled; retry in 30 s");
                        std::thread::sleep(Duration::from_secs(30));
                        failed_in_a_row = 0;
                    }
                }
                println!("{{\"summary\":\"farm\",\"converted\":\"{ok}/{done}\"}}");
            }
            _ => bail!("nav set|info|calibrate|slots|claim|reset|home|path|find-hive|convert|test|farm"),
        }
        Ok(())
    })();
    n.release();
    res
}

/// Screen measurements as numbers. FILE is a PNG screenshot, or `@live` to capture now.
///   img px FILE X,Y...                      colours at points
///   img hist FILE X,Y,W,H|full [QUANT TOP]  most common colours in a region
///   img blocks FILE X,Y,W,H|full RRGGBB VAR [BW BH]   Natro-style solid-block count
///   img find NEEDLE.png FILE [X,Y,W,H|full] [VAR]     template search
///   img orient FILE                         Natro's hive/spawn colour counts + free hive slots
fn img_cmd(a: &[String]) -> Result<()> {
    use bss_vision::{natro, search};
    let sub = a.first().map(String::as_str).unwrap_or("");
    let load = |file: &str| -> Result<bss_vision::Frame> {
        if file == "@live" {
            Session::connect()?.capture(None)
        } else {
            bss_vision::Frame::load_png(file)
        }
    };
    let region = |s: Option<&String>| -> Result<Option<search::Region>> {
        match s.map(String::as_str) {
            None | Some("full") => Ok(None),
            Some(v) => {
                let p: Vec<String> = v.split(',').map(String::from).collect();
                Ok(Some(parse4(&p)?))
            }
        }
    };
    let rgb = |s: &str| -> Result<[u8; 3]> {
        let v = u32::from_str_radix(s.trim_start_matches('#'), 16)?;
        Ok([(v >> 16) as u8, (v >> 8) as u8, v as u8])
    };
    match sub {
        // img textref IN.png OUT.png [MAX]: keep the dark text, make the rest transparent
        "textref" => {
            let max: u8 = a.get(3).map(|v| v.parse()).transpose()?.unwrap_or(100);
            let t = search::Template::load_png(&a[1])?.text_only(max);
            t.save_png(&a[2])?;
            println!("{}: {} text pixels of {}", a[2], t.opaque_pixels(), t.w * t.h);
        }
        "px" => {
            let f = load(&a[1])?;
            for p in &a[2..] {
                let (x, y) = p.split_once(',').ok_or_else(|| anyhow!("X,Y"))?;
                let c = f.rgb(x.parse()?, y.parse()?).ok_or_else(|| anyhow!("{p} is off screen"))?;
                print!("({p})={} ", hex(c));
            }
            println!();
        }
        "hist" => {
            let f = load(&a[1])?;
            let quant = a.get(3).map(|v| v.parse()).transpose()?.unwrap_or(1);
            let top = a.get(4).map(|v| v.parse()).transpose()?.unwrap_or(8);
            for (c, n) in search::histogram(&f, region(a.get(2))?, quant, top) {
                print!("{}:{n} ", hex(c));
            }
            println!();
        }
        "blocks" => {
            let f = load(&a[1])?;
            let c = rgb(&a[3])?;
            let var: u8 = a[4].parse()?;
            let (bw, bh) = (a.get(5).map(|v| v.parse()).transpose()?.unwrap_or(22), a.get(6).map(|v| v.parse()).transpose()?.unwrap_or(4));
            let r = region(a.get(2))?;
            println!("blocks={} pixels={}", search::count_blocks(&f, r, c, var, bw, bh), search::count_color(&f, r, c, var));
        }
        "find" => {
            let t = search::Template::load_png(&a[1])?;
            let f = load(&a[2])?;
            let var: u8 = a.get(4).map(|v| v.parse()).transpose()?.unwrap_or(0);
            let hits = search::find_all(&f, &t, region(a.get(3))?, var, 50);
            println!("{}x{} needle ({} opaque px), var {var}: {} hit(s) {:?}", t.w, t.h, t.opaque_pixels(), hits.len(), &hits[..hits.len().min(6)]);
        }
        "orient" => {
            let f = load(&a[1])?;
            let (w, h) = (f.width as i32, f.height as i32);
            let hv = natro::best_blocks(&f, natro::bottom_quarter(w, h), &natro::HIVE_COLORS, 4);
            let sp = natro::best_blocks(&f, natro::top_quarter(w, h), &natro::SPAWN_COLORS, 5);
            let free = natro::free_hive_slots(&f, w, h).unwrap_or([false; 6]);
            let pts: Vec<String> = natro::hive_slot_points(w, h).iter().map(|p| hex(f.rgb(p.0, p.1).unwrap_or([0, 0, 0]))).collect();
            println!("hive(bottom) {}={}  spawn(top) {}={}  need>={}  free_slots={:?}  slot_px={}", hv.0, hv.1, sp.0, sp.1, natro::sconf(w), free, pts.join(","));
        }
        _ => bail!("img px|hist|blocks|find|orient ..."),
    }
    Ok(())
}

fn path_offline(a: &[String]) -> Result<()> {
    match a[0].as_str() {
        "check" => {
            let target = a.get(1).ok_or_else(|| anyhow!("path check DIR|FILE"))?;
            let files: Vec<std::path::PathBuf> = if std::path::Path::new(target).is_dir() {
                let mut v: Vec<_> = std::fs::read_dir(target)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "path")).collect();
                v.sort();
                v
            } else {
                vec![target.into()]
            };
            let mut bad = 0;
            for f in &files {
                let src = std::fs::read_to_string(f)?;
                let r = bss_path::parse(&src).and_then(|st| {
                    for slot in 1..=6 {
                        for method in [bss_path::Method::Walk, bss_path::Method::Cannon] {
                            bss_path::expand(&st, &bss_path::Ctx { slot, method, bees: 30 })?;
                        }
                    }
                    Ok(())
                });
                if let Err(e) = r {
                    bad += 1;
                    println!("FAIL {}: {e:#}", f.display());
                }
            }
            println!("{} of {} paths OK", files.len() - bad, files.len());
            if bad > 0 {
                bail!("{bad} path(s) failed");
            }
            Ok(())
        }
        "show" => {
            let o = PathOpts::parse(&a[1..])?;
            let actions = o.load()?;
            for act in &actions {
                println!("  {act:?}");
            }
            println!("{} actions, ~{:.1}s at speed {} (slot {}, {:?}, {} bees)", actions.len(), bss_path::estimate_secs(&actions, o.speed), o.speed, o.ctx.slot, o.ctx.method, o.ctx.bees);
            Ok(())
        }
        _ => bail!("path check|show|run"),
    }
}

fn exec_path(s: &mut Session, actions: &[bss_path::Action], o: &PathOpts, delay: &mut u64) -> Result<()> {
    use bss_path::Action;
    let secs = |tiles: f64| Duration::from_secs_f64((tiles * 4.0 / o.speed).max(0.0));
    for a in actions {
        match a {
            Action::Walk { tiles, keys } => {
                let codes = keys.iter().map(|k| o.code(k)).collect::<Result<Vec<_>>>()?;
                s.hold(&codes, secs(*tiles))?;
            }
            Action::Held(tiles) => std::thread::sleep(secs(*tiles)),
            Action::Down(k) => s.key(o.code(k)?, true)?,
            Action::Up(k) => s.key(o.code(k)?, false)?,
            Action::Tap(k, n) => {
                for _ in 0..*n {
                    s.tap(o.code(k)?, Duration::from_millis(60))?;
                    std::thread::sleep(Duration::from_millis(40 + *delay));
                }
            }
            Action::Sleep(ms) => std::thread::sleep(Duration::from_millis(*ms)),
            Action::KeyDelay(ms) => *delay = *ms,
            Action::Jump(inner) => {
                let t0 = Instant::now();
                s.tap(keys::KEY_SPACE, Duration::from_millis(100))?;
                exec_path(s, inner, o, delay)?;
                let left = Duration::from_millis(1400).saturating_sub(t0.elapsed());
                std::thread::sleep(left);
            }
            Action::Ramp => {
                // Natro's nm_gotoRamp: 5 tiles forward, then 9.2 * slot - 4 tiles right.
                s.hold(&[o.code("w")?], secs(5.0))?;
                s.hold(&[o.code("d")?], secs(9.2 * o.ctx.slot as f64 - 4.0))?;
            }
            Action::Cannon => bail!(
                "`cannon` needs the \"Fire Red Cannon\" prompt captured as a mask first (never press E on an unread prompt); run with --method walk"
            ),
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        println!("{USAGE}");
        return Ok(());
    };
    if cmd == "path" && matches!(args.get(1).map(String::as_str), Some("check") | Some("show")) {
        return path_offline(&args[1..]);
    }
    if cmd == "img" {
        return img_cmd(&args[1..]);
    }
    // for the dashboard, without the screen or the nav lock (they work while the alt farms)
    if cmd == "slot" {
        // bssctl slot N PLANTER FIELD HOURS | bssctl slot N clear: the dashboard's slot editor
        // (file only, no nav lock: works while the alt farms)
        let usage = || anyhow!("slot N PLANTER FIELD HOURS | slot N clear");
        let slot: u32 = args.get(1).ok_or_else(usage)?.parse()?;
        if args.get(2).map(String::as_str) == Some("clear") {
            planter::clear_slot(slot)?;
            println!("{}", serde_json::json!({"slot": slot, "cleared": true}));
        } else {
            let (p, f, h) = (args.get(2).ok_or_else(usage)?, args.get(3).ok_or_else(usage)?, args.get(4).ok_or_else(usage)?);
            let placed = planter::set_slot(slot, p, &f.to_ascii_lowercase().replace(' ', ""), h.parse()?)?;
            println!("{}", serde_json::json!({"slot": slot, "planter": placed.planter, "field": placed.field, "harvest_at": placed.harvest_at}));
        }
        return Ok(());
    }
    if cmd == "state" {
        println!("{}", requests::state_json());
        return Ok(());
    }
    if cmd == "request" {
        requests::add(&args[1..].join(" "))?;
        println!("queued");
        return Ok(());
    }
    if cmd == "sync" { return tad::receive(&args[1..]); }
    if cmd == "setup-status" {
        let c=nav::AltConf::load();
        println!("{}",serde_json::json!({"auto_speed":c.auto_speed,"speed_ready":c.speed_ready(),"speed":c.speed,"bees":c.bees,"tad_source":c.tad_source,"tad_role":c.tad_role,"cannon_fields":nav::cannon_fields(&c),"cannon_collect":collect::cannon_items(&c)}));
        return Ok(());
    }
    if cmd == "setup-reset" {
        let path=nav::AltConf::file().with_file_name("speed-auto.json");
        match std::fs::remove_file(path) {Err(e) if e.kind()!=std::io::ErrorKind::NotFound=>return Err(e.into()),_=>{}}
        println!("Speed measurement cleared; automatic setup runs on the next join if enabled");
        return Ok(());
    }
    if cmd == "presence" { return presence::tick(args.get(1).is_some_and(|s|s=="online")); }
    if cmd == "ghost-report" {return ghost::report(args.get(1).ok_or_else(||anyhow!("ghost-report TOTAL"))?.parse()?);}
    if cmd == "ghost-sync" {return ghost::sync();}
    if cmd == "ghost-confirm" {return ghost::confirm(args.get(1).ok_or_else(||anyhow!("ghost-confirm FIELD"))?);}
    if cmd == "speed-frame" {
        let path=args.get(1).ok_or_else(||anyhow!("speed-frame PNG [CAPTURE_Y_ORIGIN]"))?;
        let mut f=bss_vision::Frame::load_png(path)?;
        f.y0=args.get(2).map(|v|v.parse()).transpose()?.unwrap_or(0);
        let cfg=nav::AltConf::load();let assets=nav::Assets::load(&nav::Assets::dir())?;
        let buffs=nav::read_buffs(&f,&assets,f.width as i32,22);
        println!("{}",serde_json::json!({"offline":true,"buffs":buffs,"clear":nav::speed_bar_clear(&f),"predicted_speed":nav::BaseSpeed::from_stat(cfg.speed).with(&buffs),"bear_candidates":assets.bear_candidates(&f,f.width as i32,22)}));
        return Ok(());
    }
    if cmd == "nav" {
        return match nav_cmd(&args[1..]) {
            // exit status 3 = the game is gone; the hub rejoins (`bss-ctl join N`) and starts again
            Err(e) if e.downcast_ref::<farm::Disconnected>().is_some() => {
                eprintln!("{e}");
                std::process::exit(3)
            }
            r => r,
        };
    }
    let mut s = Session::connect()?;
    let rest = &args[1..];
    match cmd {
        "info" => info(&s),
        "boosts" => {
            let (w, _) = s.output_size().unwrap_or((1280, 720));
            let f = s.capture(Some((0, 20, w, 120)))?;
            let o = boost::observe(&f, 22, &nav::AltConf::load())?;
            // the planter map's plan starts from the latest clear reading
            if let Some(l) = &o.nectars { auto::save_levels(l); }
            println!("{}", serde_json::to_string(&o)?);
            Ok(())
        }
        // Screen-only diagnostics: no nav lock, menus, tool clicks or settings writes.
        "speed-watch" => {
            let secs:u64=rest.first().map(|v|v.parse()).transpose()?.unwrap_or(60);
            if !(1..=3600).contains(&secs) {bail!("speed-watch seconds must be 1..3600");}
            let assets=nav::Assets::load(&nav::Assets::dir())?;
            let cfg=nav::AltConf::load();
            let base=nav::BaseSpeed::from_stat(cfg.speed);
            let (w,_)=s.output_size().unwrap_or((1280,720));
            for tick in 0..secs {
                let f=s.capture(Some((0,20,w,120)))?;
                let buffs=nav::read_buffs(&f,&assets,w,22);
                let in_game=bss_vision::hud::in_bss(&f);
                let occluded=bss_vision::hud::read_top(&f).is_some_and(|t|t.prompt||t.banner);
                println!("{}",serde_json::json!({"t":kill::unix_now(),"sample":tick,"in_game":in_game,"occluded":occluded,"saved_speed":cfg.speed,"base":base,"buffs":buffs,"bear_candidates":assets.bear_candidates(&f,w,22),"predicted_speed":base.with(&buffs)}));
                if let Ok(dir)=std::env::var("BSS_SPEED_SHOTS") {
                    std::fs::create_dir_all(&dir)?;
                    f.save_png(std::path::Path::new(&dir).join(format!("speed-{tick:04}.png")))?;
                }
                std::thread::sleep(Duration::from_secs(1));
            }
            Ok(())
        }
        // the five nectar levels (Natro's reading), screen only: works while the alt farms
        "nectar" => {
            // the whole width: alt 2's buff row is long (the hint box at the hive still hides some)
            let f = s.capture(Some((0, 52, 1280, 90)))?;
            for (nectar, _, _) in auto::NECTARS {
                println!("{nectar}: {}%", auto::nectar_in(&f, 22, nectar));
            }
            Ok(())
        }
        "shot" => {
            let out = rest.first().ok_or_else(|| anyhow!("shot needs an output path"))?;
            let region = if rest.len() >= 5 { Some(parse4(&rest[1..5])?) } else { None };
            let f = s.capture(region)?;
            f.save_png(out)?;
            println!("{}x{} -> {out} ({:?})", f.width, f.height, s.last_timing);
            Ok(())
        }
        "bench" => bench(&mut s, rest),
        "thumb" => thumb(&mut s, rest),
        "top" => {
            let f = s.capture(Some(hud::TOP))?;
            println!("{:?}", hud::read_top(&f));
            Ok(())
        }
        "key" => {
            let code = key(rest.first().ok_or_else(|| anyhow!("key needs a name"))?)?;
            let ms = rest.get(1).map(|m| m.parse()).transpose()?.unwrap_or(50);
            focus(&mut s)?;
            s.tap(code, Duration::from_millis(ms))
        }
        "hold" => {
            let codes = rest.first().ok_or_else(|| anyhow!("hold needs keys"))?.split('+').map(key).collect::<Result<Vec<_>>>()?;
            let ms: u64 = rest.get(1).ok_or_else(|| anyhow!("hold needs milliseconds"))?.parse()?;
            focus(&mut s)?;
            s.hold(&codes, Duration::from_millis(ms))
        }
        "click" => {
            let (x, y) = (rest[0].parse()?, rest[1].parse()?);
            s.click(x, y)
        }
        "look" => s.move_by(rest[0].parse()?, rest[1].parse()?),
        "scroll" => s.scroll(rest[0].parse()?),
        // Keep one virtual keyboard and pointer on the seat for as long as sway runs. A client
        // binds the seat's keyboard when it starts; Cordial never binds again, so once the LAST
        // keyboard goes away (every time a bssctl command exits) its keys are dead until it is
        // restarted ("keyboard leave; keys are gated until the next enter" in its log). With this
        // holder the seat never loses the capability. Started from each alt's sway config.
        "seat-hold" => {
            s.attach_devices(Duration::from_millis(0))?;
            println!("holding a virtual keyboard and pointer on this seat");
            loop {
                std::thread::sleep(Duration::from_secs(20));
                s.roundtrip()?;
            }
        }
        "learn" => {
            let (name, dir) = (&rest[0], &rest[1]);
            let f = s.capture(Some(hud::TOP))?;
            let top = hud::read_top(&f).ok_or_else(|| anyhow!("top bar not readable"))?;
            if !top.prompt {
                bail!("no E prompt on screen");
            }
            let m = hud::label_mask(&f).unwrap();
            std::fs::write(format!("{dir}/{name}.mask"), m.to_string_bits())?;
            println!("learned {name}: {} ink samples of {}", m.bits.iter().filter(|b| **b).count(), m.bits.len());
            Ok(())
        }
        "run" => {
            focus(&mut s)?;
            for step in rest {
                run_step(&mut s, step)?;
            }
            s.release_all()
        }
        "path" if rest.first().map(String::as_str) == Some("run") => {
            let o = PathOpts::parse(&rest[1..])?;
            let actions = o.load()?;
            println!("running {} ({} actions, ~{:.1}s at speed {})", o.file, actions.len(), bss_path::estimate_secs(&actions, o.speed), o.speed);
            focus(&mut s)?;
            let mut delay = 0u64;
            let r = exec_path(&mut s, &actions, &o, &mut delay);
            s.release_all()?;
            r
        }
        _ => {
            println!("{USAGE}");
            bail!("unknown command {cmd}")
        }
    }
}

/// Attach keyboard + pointer together and let the client adopt them (BSS_SETTLE_MS, default 1500),
/// then optionally click somewhere harmless (BSS_FOCUS_CLICK=X,Y | off; default off).
fn focus(s: &mut Session) -> Result<()> {
    let settle: u64 = std::env::var("BSS_SETTLE_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(1500);
    s.attach_devices(Duration::from_millis(settle))?;
    let spot = std::env::var("BSS_FOCUS_CLICK").unwrap_or_else(|_| "off".into());
    if spot == "off" {
        return Ok(());
    }
    let (x, y) = spot.split_once(',').ok_or_else(|| anyhow!("BSS_FOCUS_CLICK must be X,Y or off"))?;
    s.click(x.trim().parse()?, y.trim().parse()?)?;
    std::thread::sleep(Duration::from_millis(250));
    Ok(())
}

/// For the dashboard: one full-frame capture (no input devices are created), a HUD read, and a
/// box-filtered thumbnail. Writes `BSSTHUMB {json}\n` then a binary PPM (P6) to stdout.
fn thumb(s: &mut Session, args: &[String]) -> Result<()> {
    use std::io::Write;
    let scale: u32 = args.first().map(|v| v.parse()).transpose()?.unwrap_or(4).clamp(1, 16);
    let f = s.capture(None)?;
    let in_game = hud::in_bss(&f);
    let top = if in_game { hud::read_top(&f) } else { None };
    let (tw, th) = (f.width / scale, f.height / scale);
    let mut px = Vec::with_capacity((tw * th * 3) as usize);
    for ty in 0..th {
        for tx in 0..tw {
            let mut acc = [0u32; 3];
            for dy in 0..scale {
                for dx in 0..scale {
                    let c = f.rgb((tx * scale + dx) as i32, (ty * scale + dy) as i32).unwrap_or([0, 0, 0]);
                    for k in 0..3 {
                        acc[k] += c[k] as u32;
                    }
                }
            }
            let n = scale * scale;
            px.extend_from_slice(&[(acc[0] / n) as u8, (acc[1] / n) as u8, (acc[2] / n) as u8]);
        }
    }
    let json = format!(
        "{{\"in_bss\":{},\"prompt\":{},\"backpack\":{},\"capture_ms\":{:.2}}}",
        in_game,
        top.as_ref().is_some_and(|t| t.prompt),
        top.as_ref().and_then(|t| t.backpack).map(|b| b.to_string()).unwrap_or_else(|| "null".into()),
        (s.last_timing.negotiate + s.last_timing.copy + s.last_timing.read).as_secs_f64() * 1e3
    );
    let mut out = std::io::stdout().lock();
    writeln!(out, "BSSTHUMB {json}")?;
    write!(out, "P6\n{tw} {th}\n255\n")?;
    out.write_all(&px)?;
    out.flush()?;
    Ok(())
}

fn key(name: &str) -> Result<u32> {
    keys::by_name(name).ok_or_else(|| anyhow!("unknown key {name:?}"))
}

fn parse4(v: &[String]) -> Result<(i32, i32, i32, i32)> {
    Ok((v[0].parse()?, v[1].parse()?, v[2].parse()?, v[3].parse()?))
}

fn info(s: &Session) -> Result<()> {
    println!("output size: {:?}", s.output_size());
    println!("screencopy version: {}", s.screencopy_version());
    println!("WAYLAND_DISPLAY={:?} XDG_RUNTIME_DIR={:?}", std::env::var("WAYLAND_DISPLAY").ok(), std::env::var("XDG_RUNTIME_DIR").ok());
    Ok(())
}

fn run_step(s: &mut Session, step: &str) -> Result<()> {
    let (kind, arg) = step.split_once(':').unwrap_or((step, ""));
    match kind {
        "tap" => s.tap(key(arg)?, Duration::from_millis(60))?,
        "click" => {
            let (x, y) = arg.split_once(':').ok_or_else(|| anyhow!("click:X:Y"))?;
            s.click(x.parse()?, y.parse()?)?
        }
        "sleep" => std::thread::sleep(Duration::from_secs_f64(arg.parse()?)),
        "gather" => {
            s.move_to(640, 600)?;
            s.button(keys::BTN_LEFT, true)?;
            std::thread::sleep(Duration::from_secs_f64(arg.parse()?));
            s.button(keys::BTN_LEFT, false)?;
        }
        "shot" => s.capture(None)?.save_png(arg)?,
        "move" => {
            let (x, y) = arg.split_once(':').ok_or_else(|| anyhow!("move:X:Y"))?;
            s.move_to(x.parse()?, y.parse()?)?
        }
        "rel" => {
            let (x, y) = arg.split_once(':').ok_or_else(|| anyhow!("rel:DX:DY"))?;
            s.move_by(x.parse()?, y.parse()?)?
        }
        // wheel notches one at a time (positive = down), the way a real wheel sends them
        "scroll" => {
            let n: i32 = arg.parse()?;
            for _ in 0..n.abs() {
                s.scroll(n.signum())?;
                std::thread::sleep(Duration::from_millis(40));
            }
        }
        "down" => s.button(keys::BTN_LEFT, true)?,
        "up" => s.button(keys::BTN_LEFT, false)?,
        // right button: Roblox turns the camera while it is held (with `rel:DX:DY`), no keys
        "rdown" => s.button(keys::BTN_RIGHT, true)?,
        "rup" => s.button(keys::BTN_RIGHT, false)?,
        // drag:X1:Y1:X2:Y2 with the left button, in small steps
        "drag" => {
            let v: Vec<i32> = arg.split(':').map(|p| p.parse()).collect::<std::result::Result<_, _>>()?;
            if v.len() != 4 {
                bail!("drag:X1:Y1:X2:Y2");
            }
            s.move_to(v[0] as u32, v[1] as u32)?;
            std::thread::sleep(Duration::from_millis(80));
            s.button(keys::BTN_LEFT, true)?;
            for i in 1..=12 {
                std::thread::sleep(Duration::from_millis(30));
                s.move_to((v[0] + (v[2] - v[0]) * i / 12) as u32, (v[1] + (v[3] - v[1]) * i / 12) as u32)?;
            }
            std::thread::sleep(Duration::from_millis(120));
            s.button(keys::BTN_LEFT, false)?;
        }
        "top" => {
            let f = s.capture(Some(hud::TOP))?;
            println!("top {:?}", hud::read_top(&f));
        }
        k if !k.is_empty() && k.chars().all(|c| "wasd+".contains(c)) => {
            let codes = k.split('+').map(key).collect::<Result<Vec<_>>>()?;
            let (secs, jump) = arg.split_once(':').map(|(a, b)| (a, b == "j")).unwrap_or((arg, false));
            let secs: f64 = secs.parse().context("hold time")?;
            if jump {
                for &c in &codes {
                    s.key(c, true)?;
                }
                let end = Instant::now() + Duration::from_secs_f64(secs);
                while Instant::now() < end {
                    s.tap(keys::KEY_SPACE, Duration::from_millis(50))?;
                    let left = end.saturating_duration_since(Instant::now());
                    std::thread::sleep(left.min(Duration::from_millis(400)));
                }
                for &c in codes.iter().rev() {
                    s.key(c, false)?;
                }
            } else {
                s.hold(&codes, Duration::from_secs_f64(secs))?;
            }
        }
        _ => bail!("unknown step {step:?}"),
    }
    Ok(())
}

// ------------------------------------------------------------------ experiment 6

/// utime + stime of a process in seconds, from /proc (clock ticks of 10 ms).
fn cpu_secs(pid: &str) -> Option<f64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let after = stat.rsplit_once(')')?.1;
    let f: Vec<&str> = after.split_whitespace().collect();
    let (ut, st): (f64, f64) = (f.get(11)?.parse().ok()?, f.get(12)?.parse().ok()?);
    Some((ut + st) / 100.0)
}

/// The sway process of this session (same user), so we can see the compositor-side cost.
fn sway_pid() -> Option<String> {
    let me = std::fs::read_to_string("/proc/self/status").ok()?;
    let uid = me.lines().find(|l| l.starts_with("Uid:"))?.split_whitespace().nth(1)?.to_string();
    for e in std::fs::read_dir("/proc").ok()?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let Ok(comm) = std::fs::read_to_string(format!("/proc/{name}/comm")) else { continue };
        if comm.trim() != "sway" {
            continue;
        }
        let Ok(st) = std::fs::read_to_string(format!("/proc/{name}/status")) else { continue };
        if st.lines().any(|l| l.starts_with("Uid:") && l.split_whitespace().nth(1) == Some(uid.as_str())) {
            return Some(name);
        }
    }
    None
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn bench(s: &mut Session, args: &[String]) -> Result<()> {
    let mut region = Some(hud::TOP);
    let (mut hz, mut secs) = (10.0f64, 10.0f64);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--region" => {
                let v: Vec<String> = args[i + 1].split(',').map(String::from).collect();
                region = if v[0] == "full" { None } else { Some(parse4(&v)?) };
                i += 2;
            }
            "--hz" => {
                hz = args[i + 1].parse()?;
                i += 2;
            }
            "--secs" => {
                secs = args[i + 1].parse()?;
                i += 2;
            }
            other => bail!("unknown bench option {other}"),
        }
    }
    let period = Duration::from_secs_f64(1.0 / hz);
    let sway = sway_pid();
    let (me0, sw0) = (cpu_secs("self"), sway.as_deref().and_then(cpu_secs));
    let t0 = Instant::now();
    let (mut total, mut neg, mut copy, mut read) = (vec![], vec![], vec![], vec![]);
    let (mut prompt_flips, mut last_prompt) = (0u32, None);
    let (mut lo, mut hi) = ([255u8; 3], [0u8; 3]);
    let mut misses = 0u32;
    let mut next = Instant::now();
    while t0.elapsed().as_secs_f64() < secs {
        let a = Instant::now();
        let f = s.capture(region)?;
        let ms = a.elapsed().as_secs_f64() * 1e3;
        total.push(ms);
        neg.push(s.last_timing.negotiate.as_secs_f64() * 1e3);
        copy.push(s.last_timing.copy.as_secs_f64() * 1e3);
        read.push(s.last_timing.read.as_secs_f64() * 1e3);
        if let Some(top) = hud::read_top(&f) {
            if last_prompt.is_some() && last_prompt != Some(top.prompt) {
                prompt_flips += 1;
            }
            last_prompt = Some(top.prompt);
            for c in 0..3 {
                lo[c] = lo[c].min(top.pollen_rgb[c]);
                hi[c] = hi[c].max(top.pollen_rgb[c]);
            }
        }
        next += period;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            misses += 1;
            next = now;
        }
    }
    let wall = t0.elapsed().as_secs_f64();
    let n = total.len();
    let me = me0.zip(cpu_secs("self")).map(|(a, b)| b - a);
    let sw = sw0.zip(sway.as_deref().and_then(cpu_secs)).map(|(a, b)| b - a);
    let size = match region {
        Some((_, _, w, h)) => format!("{w}x{h}"),
        None => format!("{:?}", s.output_size()),
    };
    println!("experiment 6: {n} captures of {size} in {wall:.1}s (target {hz} Hz, {misses} late)");
    println!(
        "  latency ms: p50 {:.2}  p95 {:.2}  max {:.2}  (negotiate p50 {:.2}, copy p50 {:.2}, read p50 {:.2})",
        pct(&mut total.clone(), 0.5),
        pct(&mut total.clone(), 0.95),
        pct(&mut total, 1.0),
        pct(&mut neg, 0.5),
        pct(&mut copy, 0.5),
        pct(&mut read, 0.5)
    );
    if let Some(me) = me {
        println!("  bssctl CPU: {:.1}% of one core ({:.2} ms per capture)", 100.0 * me / wall, 1e3 * me / n as f64);
    }
    match sw {
        Some(sw) => println!("  sway CPU during the run: {:.1}% of one core (includes rendering the game)", 100.0 * sw / wall),
        None => println!("  sway CPU: not found"),
    }
    println!("  HUD stability: prompt flag flips {prompt_flips}; pollen pixel range {}..{}", hex(lo), hex(hi));
    Ok(())
}

#[allow(dead_code)]
fn load_mask(path: &str) -> Result<Mask> {
    let (x, y, w, h) = hud::LABEL_RECT;
    Ok(Mask::from_string_bits(x, y, w, h, 2, &std::fs::read_to_string(path)?))
}
