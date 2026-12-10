//! The farming loop, ported from Natro Macro (GPL-3.0, Natro Team):
//!   nm_GoGather (submacros/natro_macro.ahk)   -> `cycle` (one trip) and `gather` (the gather loop)
//!   nm_gather's pattern sizes                  -> `size_factor`
//!   patterns/*.ahk                             -> run as written by `pattern.rs`
//!   nm_setSprinkler / nm_JumpSprinkler         -> `set_sprinkler`
//!   FieldDefault, FacingFieldCorner            -> `field_default`, `facing_corner`
//!   DisconnectCheck                            -> `disconnected` (by the top bar, not the dialog)
//!
//! Left out for now: drift compensation (off in Natro's own field defaults), boosts, quests, mobs,
//! planters and the micro-converter. One deliberate difference: a full bag ends the gather only
//! once the pattern pass is over (as Natro does for patterns marked `;@NoInterrupt`).

use crate::nav::{text_moved, Nav};
use anyhow::{anyhow, bail, Context, Result};
use bss_path::Action;
use bss_wl::keys;
use std::time::{Duration, Instant};

/// Natro's pattern sizes (`nm_gather`).
pub fn size_factor(s: &str) -> Result<f64> {
    Ok(match s.to_ascii_uppercase().as_str() {
        "XS" => 0.25,
        "S" => 0.5,
        "M" => 1.0,
        "L" => 1.5,
        "XL" => 2.0,
        _ => bail!("size must be XS, S, M, L or XL"),
    })
}

/// Natro's sprinkler types (`SprinklerType`). Basic and Supreme place one sprinkler with a key
/// press; Silver, Golden and Diamond place 2, 3 and 4 with jumps (`nm_JumpSprinkler`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sprinkler {
    None,
    Basic,
    Silver,
    Golden,
    Diamond,
    Supreme,
}

impl Sprinkler {
    pub fn parse(s: &str) -> Result<Sprinkler> {
        Ok(match s.to_ascii_lowercase().as_str() {
            "none" | "" => Sprinkler::None,
            "basic" => Sprinkler::Basic,
            "silver" => Sprinkler::Silver,
            "golden" | "gold" => Sprinkler::Golden,
            "diamond" => Sprinkler::Diamond,
            "supreme" | "saturator" => Sprinkler::Supreme,
            other => bail!("sprinkler must be none, basic, silver, golden, diamond or supreme (not {other})"),
        })
    }
}

fn field_key(field: &str) -> String {
    field.to_ascii_lowercase().replace([' ', '-', '_'], "")
}

/// Natro's `nm_setSprinkler` field sizes: how long (ms, at distance 10) it holds forward/back
/// (flen) and left/right (fwid) from where the way out ends.
pub fn field_size(field: &str) -> Option<(f64, f64)> {
    Some(match field_key(field).as_str() {
        "sunflower" => (1250.0, 2000.0),
        "dandelion" => (2500.0, 1000.0),
        "mushroom" => (1250.0, 1750.0),
        "blueflower" => (2750.0, 750.0),
        "clover" => (2000.0, 1500.0),
        "spider" => (2000.0, 2000.0),
        "strawberry" => (1500.0, 2000.0),
        "bamboo" => (3000.0, 1250.0),
        "pineapple" => (1750.0, 3000.0),
        "stump" => (1500.0, 1500.0),
        "cactus" | "pumpkin" => (1500.0, 2500.0),
        "pinetree" => (2500.0, 1750.0),
        "rose" => (2500.0, 1500.0),
        "mountaintop" => (2250.0, 1500.0),
        "pepper" | "coconut" => (1500.0, 2250.0),
        _ => return None,
    })
}

/// Natro's settings for a field (`FieldDefault` in natro_macro.ahk), the ones this port uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldDefault {
    pub pattern: &'static str,
    pub size: &'static str,
    pub width: u32,
    /// camera: none, left, right
    pub rotate: &'static str,
    pub turns: u32,
    pub spot: &'static str,
    pub dist: f64,
    pub pack: u8,
    pub minutes: f64,
    pub invert_fb: bool,
    pub invert_lr: bool,
}

pub fn field_default(field: &str) -> Option<FieldDefault> {
    let d = |pattern, size, width, rotate, turns, spot, dist: f64, invert_lr| FieldDefault {
        pattern,
        size,
        width,
        rotate,
        turns,
        spot,
        dist,
        pack: 95,
        minutes: 10.0,
        invert_fb: false,
        invert_lr,
    };
    // copied from Natro's FieldDefault (all fields: percent 95, gathertime 10, invertFB 0)
    Some(match field_key(field).as_str() {
        "sunflower" => d("CornerXSnake", "M", 4, "none", 1, "upper left", 8.0, true),
        "dandelion" => d("CornerXSnake", "M", 6, "none", 1, "upper left", 10.0, true),
        "mushroom" => d("CornerXSnake", "M", 2, "none", 1, "upper left", 8.0, true),
        "blueflower" => d("CornerXSnake", "M", 7, "right", 2, "center", 1.0, false),
        "clover" => d("Stationary", "S", 1, "none", 1, "center", 1.0, false),
        "spider" => d("CornerXSnake", "M", 1, "none", 1, "upper left", 6.0, true),
        "strawberry" => d("CornerXSnake", "M", 1, "right", 2, "upper right", 6.0, true),
        "bamboo" => d("CornerXSnake", "M", 3, "left", 2, "upper left", 4.0, true),
        "pineapple" => d("CornerXSnake", "M", 1, "none", 1, "upper left", 8.0, true),
        "stump" => d("Stationary", "S", 1, "none", 1, "center", 1.0, false),
        "cactus" => d("Stationary", "S", 1, "none", 1, "center", 1.0, false),
        "pumpkin" => d("CornerXSnake", "M", 5, "right", 2, "right", 8.0, true),
        "pinetree" => d("CornerXSnake", "M", 3, "left", 2, "upper left", 7.0, false),
        "rose" => d("CornerXSnake", "M", 1, "left", 4, "lower right", 10.0, true),
        "mountaintop" => d("CornerXSnake", "M", 3, "left", 4, "lower left", 5.0, false),
        "coconut" => d("CornerXSnake", "M", 3, "right", 2, "right", 6.0, true),
        "pepper" => d("CornerXSnake", "M", 5, "none", 1, "upper right", 7.0, false),
        _ => return None,
    })
}

/// The field's default sprinkler spot and distance.
pub fn default_spot(field: &str) -> (&'static str, f64) {
    field_default(field).map(|d| (d.spot, d.dist)).unwrap_or(("center", 1.0))
}

/// `nav defaults FIELD`: Natro's settings as `nav set` keys, in JSON.
pub fn field_default_json(field: &str) -> Option<String> {
    let d = field_default(field)?;
    Some(format!(
        "{{\"pattern\":{:?},\"size\":{:?},\"width\":\"{}\",\"rotate\":{:?},\"turns\":\"{}\",\"spot\":{:?},\"dist\":\"{}\",\"pack\":\"{}\",\"minutes\":\"{}\",\"invert_fb\":\"{}\",\"invert_lr\":\"{}\"}}",
        d.pattern, d.size, d.width, d.rotate, d.turns, d.spot, d.dist, d.pack, d.minutes, d.invert_fb, d.invert_lr
    ))
}

/// Natro's gather override uses the field's complete defaults; quests shorten it to 5 minutes.
pub fn apply_defaults(c: &mut crate::nav::AltConf, field: &str, minutes: Option<f64>) -> Result<()> {
    let d = field_default(field).ok_or_else(|| anyhow!("no Natro defaults for {field}"))?;
    c.apply("field", field)?;
    for (key, value) in [
        ("pattern", d.pattern.to_string()), ("size", d.size.to_string()), ("width", d.width.to_string()),
        ("rotate", d.rotate.to_string()), ("turns", d.turns.to_string()), ("spot", d.spot.to_string()),
        ("dist", d.dist.to_string()), ("invert_fb", d.invert_fb.to_string()), ("invert_lr", d.invert_lr.to_string()),
        ("pack", d.pack.to_string()), ("minutes", minutes.unwrap_or(d.minutes).to_string()),
    ] { c.apply(key, &value)?; }
    Ok(())
}

/// Natro's `FacingFieldCorner` (nm_GoGather): a few fields' patterns start facing the corner.
pub fn facing_corner(field: &str, spot: &str, rotate: &str, turns: u32) -> bool {
    let up = spot == "upper" || spot == "upper left";
    let left1 = rotate == "left" && turns == 1;
    match field_key(field).as_str() {
        "pinetree" | "spider" => up && left1,
        "pineapple" => spot == "upper left" && left1,
        _ => false,
    }
}

/// `nm_Move` holds a key for `ms * 18 / speed` ms, which is `ms * 18 / 1000` studs at any speed.
fn natro_move_tiles(ms: f64) -> f64 {
    ms * 18.0 / 1000.0 / crate::nav::TILE
}

fn walk_signed(n: &mut Nav, tiles: f64, pos: &str, neg: &str) -> Result<()> {
    if tiles > 0.0 {
        n.walk(tiles, &[pos])
    } else if tiles < 0.0 {
        n.walk(-tiles, &[neg])
    } else {
        Ok(())
    }
}

/// Natro's `nm_setSprinkler`: walk from where the way out ends to the field's sprinkler spot and
/// place the sprinkler(s) from hotbar slot `sprinkler_slot`. Returns the (forward, left) tiles
/// walked, so the trip can walk them back before the way home. No sprinkler: no move, as in Natro.
pub fn set_sprinkler(n: &mut Nav, field: &str, g: &Gather) -> Result<(f64, f64)> {
    if g.sprinkler == Sprinkler::None {
        return Ok((0.0, 0.0));
    }
    let (flen, fwid) = field_size(field).unwrap_or((0.0, 0.0));
    let loc = g.spot.to_ascii_lowercase();
    let (upper, left) = (loc.contains("upper"), loc.contains("left"));
    let k = g.dist / 10.0;
    let fwd = if upper { natro_move_tiles(flen * k) } else if loc.contains("lower") { -natro_move_tiles(flen * k) } else { 0.0 };
    let side = if left { natro_move_tiles(fwid * k) } else if loc.contains("right") { -natro_move_tiles(fwid * k) } else { 0.0 };
    walk_signed(n, fwd, "w", "s")?;
    walk_signed(n, side, "a", "d")?;
    if loc == "center" {
        std::thread::sleep(Duration::from_millis(1000));
    }
    let key = g.sprinkler_slot.to_string();
    let step = natro_move_tiles(1000.0);
    let half = Duration::from_millis(500);
    let (to_back, to_front) = if upper { ("s", "w") } else { ("w", "s") };
    let (to_in, to_out) = if left { ("d", "a") } else { ("a", "d") };
    match g.sprinkler {
        Sprinkler::None => {}
        Sprinkler::Basic | Sprinkler::Supreme => n.tap(&key)?,
        multi => {
            let mut delay = 200;
            let mut placed=0;
            let mut drop=|n:&mut Nav|->Result<()> {
                if !n.jump_sprinkler(&key,&mut delay)? {bail!("Sprinkler {} placement rejected after Natro's three attempts",placed+1);}
                placed+=1;Ok(())
            };
            drop(n)?;
            n.walk(step, &[to_back])?;
            std::thread::sleep(half);
            drop(n)?;
            if multi == Sprinkler::Silver {
                n.walk(step, &[to_front])?;
            } else {
                n.walk(step, &[to_in])?;
                std::thread::sleep(half);
                drop(n)?;
                if multi == Sprinkler::Golden {
                    n.walk(natro_move_tiles(1400.0), &[to_front, to_out])?;
                } else {
                    n.walk(step, &[to_front])?;
                    std::thread::sleep(half);
                    drop(n)?;
                    n.walk(step, &[to_out])?;
                }
            }
            println!("{}",serde_json::json!({"sprinklers":placed,"field":field,"type":format!("{multi:?}"),"evidence":"Natro placement sequence; no rejection notice"}));
        }
    }
    if let Some(path)=std::env::var_os("BSS_SPRINKLER_SHOT") {
        n.s.capture(Some((330,n.off_y+145,650,(n.h-n.off_y-170).max(1))))?.save_png(path)?;
    }
    Ok((fwd, side))
}

/// Natro's per-field gather settings (the ones this port uses).
#[derive(Clone, Debug)]
pub struct Gather {
    pub sprinkler: Sprinkler,
    /// hotbar slot (number key) of the sprinkler
    pub sprinkler_slot: u32,
    /// FieldSprinklerLoc: center, upper, lower, left, right, upper left, ...
    pub spot: String,
    /// FieldSprinklerDist, 1..10
    pub dist: f64,
    /// Natro's pattern name (`patterns/NAME.ahk`)
    pub pattern: String,
    /// FieldRotateDirection: none, left, right; FieldRotateTimes
    pub rotate: String,
    pub turns: u32,
    pub size: f64,
    /// FieldPatternReps
    pub reps: u32,
    pub invert_fb: bool,
    pub invert_lr: bool,
    /// FieldUntilMins
    pub minutes: f64,
    /// FieldUntilPack, percent
    pub pack: u8,
    /// a hotbar slot pressed every so many seconds while gathering (gumdrops for goo quests)
    pub hotbar: Option<(u32, f64)>,
    /// A boost-chasing trip finishes at a pattern boundary after its field boost disappears.
    pub boost_field: Option<String>,
    /// A fallback trip can receive its first Tad assignment after gathering starts.
    pub waiting_for_tad: bool,
    pub follow_source: Option<u32>,
    /// a quest trip: the giver whose quest is watched in the open quest log (Natro's quest check)
    pub quest: Option<&'static str>,
}

impl Gather {
    /// The gather settings from an alt's saved settings; "auto" sprinkler spot = Natro's default
    /// for the field (`FieldDefault`), distance 0 = the field's default distance.
    pub fn from_conf(c: &crate::nav::AltConf) -> Result<Gather> {
        let (def_spot, def_dist) = default_spot(&c.field);
        let auto = c.spot == "auto";
        Ok(Gather {
            sprinkler: Sprinkler::parse(&c.sprinkler)?,
            sprinkler_slot: c.sprinkler_slot,
            spot: if auto { def_spot.to_string() } else { c.spot.clone() },
            dist: if auto || c.dist <= 0.0 { def_dist } else { c.dist },
            pattern: crate::pattern::canonical(&c.pattern).ok_or_else(|| anyhow!("unknown pattern {}", c.pattern))?.to_string(),
            rotate: c.rotate.clone(),
            turns: c.turns,
            size: size_factor(&c.size)?,
            reps: c.width,
            invert_fb: c.invert_fb,
            invert_lr: c.invert_lr,
            minutes: c.minutes,
            pack: c.pack,
            hotbar: None,
            boost_field: None,
            waiting_for_tad: false,
            follow_source: None,
            quest: None,
        })
    }
}

/// Why a gather ended (Natro's `interruptReason`, or its time limit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// "Backpack exceeds N percent"
    BagFull,
    /// FieldUntilMins ran out
    TimeLimit,
    /// "Inactive Honey": no pollen for 30 s (not in the field, or the game froze)
    NoPollen,
    /// "Disconnect"
    Disconnected,
    BoostEnded,
    SyncChanged,
    /// Natro's "Next Quest Step": the quest is done, or this field's objective is
    QuestDone,
}

impl Stop {
    pub fn name(self) -> &'static str {
        match self {
            Stop::BagFull => "bag_full",
            Stop::TimeLimit => "time",
            Stop::NoPollen => "no_pollen",
            Stop::Disconnected => "disconnected",
            Stop::BoostEnded => "boost_ended",
            Stop::SyncChanged => "sync_changed",
            Stop::QuestDone => "quest_done",
        }
    }

    /// Natro's `bypass`: the others skip the walk home (the next trip starts with a reset).
    pub fn walk_home(self) -> bool {
        matches!(self, Stop::BagFull | Stop::TimeLimit | Stop::BoostEnded | Stop::SyncChanged | Stop::QuestDone)
    }
    pub fn return_with_pollen(self,pack:Option<u8>)->bool {
        self.walk_home() || (matches!(self,Stop::NoPollen)&&pack.is_some_and(|p|p>0))
    }
}

/// The game is gone (kicked, or the client closed). `bssctl nav farm` exits with status 3 on it,
/// so whoever started it (the hub) can rejoin with `bss-ctl join N` and start it again.
#[derive(Debug)]
pub struct Disconnected;

impl std::fmt::Display for Disconnected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "disconnected: Bee Swarm's top bar is gone (kicked, or the client closed)")
    }
}

impl std::error::Error for Disconnected {}

/// Not in game three times, a second apart. (Natro looks for the disconnect dialog; our
/// `in_game` reads the top bar, which that dialog, a loading screen and the Roblox menu all dim.)
/// What the farm is doing now, for the hub's status line and console: `{"status":"..."}`.
pub fn status(s: impl AsRef<str>) {
    println!("{{\"status\":\"{}\"}}", s.as_ref().replace(['"', '\\'], ""));
}

/// An error from a step between trips (planters, kills, collect): when the game is out of view,
/// it is a disconnect (the hub rejoins on exit 3), else the error as it was.
pub fn or_disconnected(n: &mut Nav, e: anyhow::Error) -> anyhow::Error {
    match disconnected(n) {
        Ok(true) => anyhow!(Disconnected),
        _ => e,
    }
}

/// A routine failure must not disable every other routine; only a real disconnect exits.
pub fn recover_step(n: &mut Nav, e: anyhow::Error) -> Result<()> {
    n.release();
    let e = or_disconnected(n, e);
    if e.downcast_ref::<Disconnected>().is_some() { return Err(e); }
    println!("{}", serde_json::json!({"routine_error":e.to_string(),"recovery":"skipping this routine; other routines continue"}));
    Ok(())
}

pub fn disconnected(n: &mut Nav) -> Result<bool> {
    for i in 0..3 {
        if n.in_game()? {
            return Ok(false);
        }
        if i < 2 {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    Ok(true)
}

pub struct Gathered {
    pub stop: Stop,
    pub secs: f64,
    pub passes: u32,
    pub pack: Option<u8>,
    /// one pass of the pattern ends where it started (in open ground)
    pub closed: bool,
}

/// Does one pass of the trip's pattern end where it started (in open ground)?
pub fn pattern_closed(g: &Gather, field: &str) -> Result<bool> {
    let facing = facing_corner(field, &g.spot, &g.rotate, g.turns);
    let p = crate::pattern::Params { size: g.size, reps: g.reps, facingcorner: facing, invert_fb: g.invert_fb, invert_lr: g.invert_lr };
    let (x, y) = crate::pattern::net(&crate::pattern::expand(&crate::pattern::load(&g.pattern)?, &p)?);
    Ok(x.hypot(y) < 0.75)
}

/// Natro's gather loop in `nm_GoGather`: hold the tool and run passes of Natro's pattern
/// (`pattern.rs`) until the time limit, checking about once a second for a full bag, pollen that
/// stopped coming, and the game going away.
pub fn gather(n: &mut Nav, g: &Gather, facingcorner: bool) -> Result<Gathered> {
    gather_watching(n, g, facingcorner, None)
}

fn gather_watching(n: &mut Nav, g: &Gather, facingcorner: bool, watch: Option<&mut crate::quest::Watch>) -> Result<Gathered> {
    let p = crate::pattern::Params { size: g.size, reps: g.reps, facingcorner, invert_fb: g.invert_fb, invert_lr: g.invert_lr };
    let steps = crate::pattern::expand(&crate::pattern::load(&g.pattern)?, &p).with_context(|| format!("pattern {}", g.pattern))?;
    let (x, y) = crate::pattern::net(&steps);
    let closed = x.hypot(y) < 0.75;
    let r = gather_passes(n, g, &steps, watch).map(|mut got| {
        got.closed = closed;
        got
    });
    let _ = n.s.button(keys::BTN_LEFT, false);
    n.release();
    r
}

fn gather_passes(n: &mut Nav, g: &Gather, steps: &[crate::pattern::Step], mut watch: Option<&mut crate::quest::Watch>) -> Result<Gathered> {
    use crate::pattern::Step;
    let t0 = Instant::now();
    let limit = Duration::from_secs_f64(g.minutes * 60.0);
    // Natro: BackpackPercentFiltered >= FieldUntilPack - 2. Two readings in a row stand in for its filter.
    let full_at = g.pack.saturating_sub(2);
    let (mut full_reads, mut out_reads, mut passes) = (0u32, 0u32, 0u32);
    let mut text = n.pollen_text()?;
    let mut active = Instant::now();
    let mut checked = Instant::now();
    let mut pack = None;
    let (x, y) = n.gather_point();
    n.s.move_to(x, y)?;
    n.s.button(keys::BTN_LEFT, true)?;
    let mut used = Instant::now() - Duration::from_secs(3600);
    let mut boost_checked = Instant::now();
    let mut boost_misses = 0;
    let mut boost_ended = false;
    let mut sync_changed = false;
    let mut quest_checked = Instant::now();
    let mut quest_done = false;
    let stop = 'run: loop {
        let mut full = false;
        for step in steps {
            match step {
                Step::Down(k) => {
                    n.keys_down(&[k.as_str()], true)?;
                    continue;
                }
                Step::Up(k) => {
                    n.keys_down(&[k.as_str()], false)?;
                    continue;
                }
                Step::Walk(t) => n.walk_wait(*t, Instant::now())?,
                Step::Sleep(ms) => std::thread::sleep(Duration::from_millis(*ms)),
            }
            if checked.elapsed() < Duration::from_secs(1) {
                continue;
            }
            checked = Instant::now();
            if let Some((slot, every)) = g.hotbar {
                if used.elapsed().as_secs_f64() >= every {
                    n.tap(&slot.to_string())?;
                    used = Instant::now();
                }
            }
            if !n.in_game()? {
                out_reads += 1;
                if out_reads >= 3 {
                    n.release();
                    break 'run Stop::Disconnected;
                }
                continue;
            }
            out_reads = 0;
            if let Some(source) = g.follow_source { sync_changed |= crate::tad::changed(source, &n.cfg.field); }
            if g.waiting_for_tad { sync_changed |= crate::tad::arrived(&n.cfg.field); }
            if let Some(field) = &g.boost_field {
                if boost_checked.elapsed() >= Duration::from_secs(5) {
                    boost_checked = Instant::now();
                    match crate::boost::still_boosted(n, field)? {
                        Some(true) => boost_misses = 0,
                        Some(false) => boost_misses += 1,
                        None => {},
                    }
                    boost_ended |= boost_misses >= 3;
                }
            }
            // Natro: every 5 s while gathering for a quest, look at its objectives
            if let Some(w) = watch.as_deref_mut() {
                if !quest_done && quest_checked.elapsed() >= Duration::from_secs(5) {
                    quest_checked = Instant::now();
                    if let Some(why) = w.check(n)? {
                        println!("{}", serde_json::json!({"quest_watch_stop": why}));
                        quest_done = true;
                    }
                }
            }
            pack = n.backpack()?;
            full_reads = if pack.unwrap_or(0) >= full_at { full_reads + 1 } else { 0 };
            full |= full_reads >= 2;
            // "active" = the pollen counter changed, or Natro's nm_activeHoney sees honey coming in
            let t = n.pollen_text()?;
            if text_moved(&text, &t) {
                text = t;
                active = Instant::now();
            } else if n.active_honey()? {
                active = Instant::now();
            } else if !full && active.elapsed() > Duration::from_secs(30) {
                n.release();
                break 'run Stop::NoPollen;
            }
        }
        passes += 1;
        if sync_changed { break Stop::SyncChanged; }
        // Natro breaks at once ("Next Quest Step"); at the end of the pass the way home works
        if quest_done { break Stop::QuestDone; }
        if boost_ended { break Stop::BoostEnded; }
        if full {
            break Stop::BagFull;
        }
        if t0.elapsed() >= limit {
            break Stop::TimeLimit;
        }
    };
    Ok(Gathered { stop, secs: t0.elapsed().as_secs_f64(), passes, pack, closed: false })
}

/// `BSS_FARM_SHOTS=DIR`: save the pollen counter (a 340x40 strip of the top bar) at a step, as
/// evidence of what convert left behind.
fn counter_shot(n: &mut Nav, field: &str, tag: &str) -> Result<()> {
    let Some(dir) = std::env::var_os("BSS_FARM_SHOTS") else { return Ok(()) };
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let f = n.s.capture(Some((n.w / 2 - 40, n.off_y, 340, 40)))?;
    f.save_png(&format!("{}/{stamp}-{field}-{tag}.png", dir.to_string_lossy()))
}

/// One trip of `nm_GoGather`: reset home, walk to the field, check pollen arrives, gather, walk
/// home, find the hive, convert. Returns whether the pollen was converted, and one JSON line.
/// A disconnect anywhere comes back as the `Disconnected` error.
pub fn cycle(n: &mut Nav, field: &str, out: &[Action], back: &[Action], g: &Gather) -> Result<(bool, String)> {
    let t0 = Instant::now();
    let fail = |n: &mut Nav, step: &str, why: String| -> Result<(bool, String)> {
        if disconnected(n)? {
            return Err(anyhow!(Disconnected));
        }
        Ok((false, format!("\"field\":\"{field}\",\"failed\":\"{step}\",\"why\":{why:?},\"total_s\":{:.1}", t0.elapsed().as_secs_f64())))
    };
    if !n.in_game()? && disconnected(n)? {
        return Err(anyhow!(Disconnected));
    }
    let home = match n.go_home() {
        Ok(h) => h,
        Err(e) => return fail(n, "home", e.to_string()),
    };
    n.key_delay = 0;
    // Natro's nm_gotoField / nm_walkFrom start with nm_setShiftLock(0)
    let mut shift_lock = n.shift_lock_off()?;
    n.run_actions(out)?;
    n.release();
    let to_field = t0.elapsed().as_secs_f64();
    // Natro has no arrival check: nm_GoGather starts gathering, and only its 30 s "inactive
    // honey" interrupt (Stop::NoPollen here) ends a trip that gets nothing. Our 3 s probe reads
    // the white counter text, which a mob's hits tint pink (a ladybug in strawberry, 2026-11-20:
    // 731 -> 1,506 pollen read as "no change"), so a failed probe no longer ends the trip.
    let probe_ok = n.gather_probe(3.0)?;
    if probe_ok {
        println!("{}",serde_json::json!({"gather_confirmed":field,"source":g.follow_source,"evidence":"pollen detected after field route"}));
    } else {
        println!("{}",serde_json::json!({"gather_unconfirmed":field,"started_from":home,"next":"gathering; the 30 s inactivity check decides"}));
    }
    // nm_GoGather: sprinkler at the field's spot, turn the camera, gather from there
    let saturator_before = g.sprinkler == Sprinkler::Supreme && n.saturator_visible()?;
    let (spot_fwd, spot_left) = set_sprinkler(n, field, g)?;
    let saturator_after = if g.sprinkler == Sprinkler::Supreme {
        std::thread::sleep(Duration::from_millis(1500));
        Some(n.saturator_visible()?)
    } else {
        None
    };
    let (turn, back_turn) = match g.rotate.as_str() {
        "left" => (",", "."),
        "right" => (".", ","),
        _ => ("", ""),
    };
    if !turn.is_empty() {
        n.taps(turn, g.turns)?;
    }
    let facing = facing_corner(field, &g.spot, &g.rotate, g.turns);
    // a quest trip: the quest log open at the quest, looked at while gathering
    let mut watch = match g.quest {
        Some(giver) => match crate::quest::watch_start(n, giver, field) {
            Ok(w) => w,
            Err(e) => {
                println!("{}", serde_json::json!({"quest_watch": giver, "error": e.to_string()}));
                let _ = crate::quest::watch_end(n);
                None
            }
        },
        None => None,
    };
    let got = gather_watching(n, g, facing, watch.as_mut());
    if watch.is_some() {
        let _ = crate::quest::watch_end(n);
    }
    let got = got?;
    status(format!("Returning from {field} ({})",got.stop.name()));
    if got.stop == Stop::Disconnected {
        return Err(anyhow!(Disconnected));
    }
    // Natro turns the camera back before the way home
    if !back_turn.is_empty() {
        n.taps(back_turn, g.turns)?;
    }
    let mut j = format!(
        "\"field\":\"{field}\",\"home\":\"{home}\",\"to_field_s\":{to_field:.1},\"pattern\":\"{} {} x{}\",\"sprinkler\":\"{:?} at {}\",\"stop\":\"{}\",\"passes\":{},\"gather_s\":{:.1},\"pack\":{}",
        g.pattern,
        g.size,
        g.reps,
        g.sprinkler,
        if g.sprinkler == Sprinkler::None { "-" } else { g.spot.as_str() },
        got.stop.name(),
        got.passes,
        got.secs,
        got.pack.map_or("null".to_string(), |p| p.to_string())
    );
    if let Some(seen) = saturator_after {
        j += &format!(",\"saturator_seen\":{{\"before\":{saturator_before},\"after\":{seen}}}");
    }
    if !probe_ok {
        j += ",\"arrival_probe\":false";
    }
    // Natro bypasses returning on inactive honey. Preserve a visibly nonempty bag by
    // attempting the existing return/conversion before any reset; no path timings change.
    if !got.stop.return_with_pollen(got.pack) {
        return Ok((false, format!("{j},\"total_s\":{:.1}", t0.elapsed().as_secs_f64())));
    }
    let t1 = Instant::now();
    shift_lock |= n.shift_lock_off()?;
    if shift_lock {
        j += ",\"shift_lock_fixed\":true";
    }
    // A pattern that ends where it started: walk the sprinkler move back to where the way out
    // ended (the ways home were verified from there). One that does not (CornerXSnake leans on
    // the field's corner): straight onto the way home from wherever it is, as Natro does.
    if got.closed {
        walk_signed(n, -spot_left, "a", "d")?;
        walk_signed(n, -spot_fwd, "w", "s")?;
    } else {
        j += ",\"home_from\":\"where the pattern ended\"";
    }
    n.run_actions(back)?;
    n.release();
    let found = n.find_hive()?;
    let to_hive = t1.elapsed().as_secs_f64();
    if !found {
        if disconnected(n)? {
            return Err(anyhow!(Disconnected));
        }
        j += &format!(",\"to_hive_s\":{to_hive:.1},\"found\":false,\"converted\":false");
        return Ok((false, format!("{j},\"total_s\":{:.1}", t0.elapsed().as_secs_f64())));
    }
    let t2 = Instant::now();
    counter_shot(n, field, "before-convert")?;
    let converted = n.convert(300)?;
    counter_shot(n, field, "after-convert")?;
    if !converted && disconnected(n)? {
        return Err(anyhow!(Disconnected));
    }
    j += &format!(
        ",\"to_hive_s\":{to_hive:.1},\"found\":true,\"converted\":{converted},\"convert_s\":{:.1},\"total_s\":{:.1}",
        t2.elapsed().as_secs_f64(),
        t0.elapsed().as_secs_f64()
    );
    Ok((converted, j))
}

#[cfg(test)]
mod tests {
    #[test] fn inactive_gathering_preserves_a_nonempty_bag_but_disconnect_never_walks() {
        use super::Stop;
        assert!(Stop::NoPollen.return_with_pollen(Some(50)));
        assert!(!Stop::NoPollen.return_with_pollen(None));
        assert!(!Stop::Disconnected.return_with_pollen(Some(50)));
        assert!(Stop::TimeLimit.return_with_pollen(None));
    }
    use super::*;

    #[test]
    fn natro_field_defaults() {
        let s = field_default("Sunflower").unwrap();
        assert_eq!((s.pattern, s.size, s.width, s.spot, s.dist, s.invert_lr), ("CornerXSnake", "M", 4, "upper left", 8.0, true));
        let p = field_default("pinetree").unwrap();
        assert_eq!((p.rotate, p.turns, p.spot, p.dist), ("left", 2, "upper left", 7.0));
        assert!(crate::pattern::canonical(p.pattern).is_some());
        assert!(!facing_corner("pinetree", "upper left", "left", 2));
        assert!(facing_corner("pinetree", "upper left", "left", 1));
        assert_eq!(size_factor("s").unwrap(), 0.5);
        assert!(field_default_json("clover").unwrap().contains("\"pattern\":\"Stationary\""));
    }

    #[test]
    fn natro_sprinkler_spots() {
        // sunflower, upper left at distance 8: flen 1250 and fwid 2000 ms at distance 10
        let (flen, fwid) = field_size("sunflower").unwrap();
        assert!((natro_move_tiles(flen * 0.8) - 4.5).abs() < 1e-9);
        assert!((natro_move_tiles(fwid * 0.8) - 7.2).abs() < 1e-9);
        assert_eq!(default_spot("Blue Flower"), ("center", 1.0));
        assert_eq!(Sprinkler::parse("Supreme").unwrap(), Sprinkler::Supreme);
    }
}
