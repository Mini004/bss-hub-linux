//! Natro Macro's quests (`nm_QuestRotate`, `nm_PolarQuestProg`, `nm_BlackQuestProg`,
//! `nm_BuckoQuestProg`, `nm_RileyQuestProg`, `nm_HoneyQuest`, `nm_gotoQuestgiver` in
//! submacros/natro_macro.ahk, and its quest tables; GPL-3.0, Natro Team).
//!
//! As Natro: open the quest log, scroll through it, find each giver's quest, work out which quest
//! it is, then read every objective bar's colour at x = 26 (red #F46C55 or the green progress
//! fill #6EFF60: not done; the border, title-bar white or text black: unknown; anything else,
//! e.g. #6AD186: done). Natro's table says what each objective is (kill a monster, collect in a
//! field or a colour), which becomes the round's plan: monsters for the bug run, one field for
//! the gather trip. A finished quest is handed in at its giver (`gtq-` path, E, click through the
//! dialog, twice: hand in, take the next).
//!
//! Ours differs in how text is read: Natro's quest-name pictures match our client for Polar Bear
//! but not for Bucko Bee (an older, smaller font), so titles are read with tesseract (OCR) as
//! "Giver: Quest Name", and the first objective bar is found by its colour under the title
//! instead of Natro's `questbargap` picture. E at a giver only when OCR of the prompt names that
//! giver (next to another alt the prompt is "Send Trade Request").
//!
//! Brown Bear uses Natro's four-bar reader and field-before-colour preference; our existing OCR
//! replaces its font-size-specific objective pictures. Unknown or clipped lines stay unknown.
//! Not ported: feeding,
//! the gather-field "sipping" and quest-specific gather settings (we use Natro's field defaults
//! and Natro's 5 minutes).

use crate::nav::Nav;
use anyhow::{anyhow, bail, Result};
use bss_path::Action;
use bss_vision::search::{self, Template};
use std::path::PathBuf;
use std::time::Duration;

type Steps = &'static [(u32, &'static str, &'static str)];

/// Natro's `PolarBear` map.
pub const POLAR: &[(&str, Steps)] = &[
    ("Aromatic Pie", &[(3, "Kill", "Mantis"), (4, "Kill", "Ladybugs"), (1, "Collect", "Rose"), (2, "Collect", "Pine Tree")]),
    ("Beetle Brew", &[(3, "Kill", "Ladybugs"), (4, "Kill", "RhinoBeetles"), (1, "Collect", "Pineapple"), (2, "Collect", "Dandelion")]),
    ("Candied Beetles", &[(3, "Kill", "RhinoBeetles"), (1, "Collect", "Strawberry"), (2, "Collect", "Blue Flower")]),
    ("Exotic Salad", &[(1, "Collect", "Cactus"), (2, "Collect", "Rose"), (3, "Collect", "Blue Flower"), (4, "Collect", "Clover")]),
    ("Extreme Stir-Fry", &[(6, "Kill", "Werewolf"), (5, "Kill", "Scorpions"), (4, "Kill", "Spider"), (1, "Collect", "Cactus"), (2, "Collect", "Bamboo"), (3, "Collect", "Dandelion")]),
    // Natro: "High Protein"; the game's (and the wiki's) full title, which OCR reads
    ("High Protein Bug Bar", &[(4, "Kill", "Spider"), (3, "Kill", "Scorpions"), (2, "Kill", "Mantis"), (1, "Collect", "Sunflower")]),
    ("Ladybug Poppers", &[(2, "Kill", "Ladybugs"), (1, "Collect", "Blue Flower")]),
    ("Mantis Meatballs", &[(2, "Kill", "Mantis"), (1, "Collect", "Pine Tree")]),
    ("Prickly Pears", &[(1, "Collect", "Cactus")]),
    ("Pumpkin Pie", &[(3, "Kill", "Mantis"), (1, "Collect", "Pumpkin"), (2, "Collect", "Sunflower")]),
    ("Scorpion Salad", &[(2, "Kill", "Scorpions"), (1, "Collect", "Rose")]),
    ("Spiced Kebab", &[(3, "Kill", "Werewolf"), (1, "Collect", "Clover"), (2, "Collect", "Bamboo")]),
    ("Spider Pot-Pie", &[(2, "Kill", "Spider"), (1, "Collect", "Mushroom")]),
    ("Spooky Stew", &[(4, "Kill", "Werewolf"), (3, "Kill", "Spider"), (1, "Collect", "Spider"), (2, "Collect", "Mushroom")]),
    ("Strawberry Skewers", &[(3, "Kill", "Scorpions"), (1, "Collect", "Strawberry"), (2, "Collect", "Bamboo")]),
    ("Teriyaki Jerky", &[(3, "Kill", "Werewolf"), (1, "Collect", "Pineapple"), (2, "Collect", "Spider")]),
    ("Thick Smoothie", &[(1, "Collect", "Strawberry"), (2, "Collect", "Pumpkin")]),
    ("Trail Mix", &[(1, "Collect", "Sunflower"), (2, "Collect", "Pineapple")]),
    ("Petal Tabbouleh", &[(1, "Collect", "Pineapple"), (2, "Collect", "Strawberry"), (3, "Kill", "RhinoBeetles")]),
    ("Mashed Blooms", &[(1, "Collect", "Pumpkin"), (2, "Collect", "Spider"), (3, "Collect", "Bamboo"), (4, "Kill", "Spider")]),
];

/// Natro's `BlackBear` map.
pub const BLACK: &[(&str, Steps)] = &[
    ("Just White", &[(1, "Collect", "White")]),
    ("Just Red", &[(1, "Collect", "Red")]),
    ("Just Blue", &[(1, "Collect", "Blue")]),
    ("A Bit Of Both", &[(1, "Collect", "Red"), (2, "Collect", "Blue")]),
    ("Any Pollen", &[(1, "Collect", "Any")]),
    ("The Whole Lot", &[(1, "Collect", "Red"), (2, "Collect", "Blue"), (3, "Collect", "White")]),
    ("Between The Bamboo", &[(2, "Collect", "Bamboo"), (1, "Collect", "Blue")]),
    ("Play In The Pumpkins", &[(2, "Collect", "Pumpkin"), (1, "Collect", "White")]),
    ("Plundering Pineapples", &[(2, "Collect", "Pineapple"), (1, "Collect", "Any")]),
    ("Stroll In The Strawberries", &[(2, "Collect", "Strawberry"), (1, "Collect", "Red")]),
    ("Mid-Level Mission", &[(1, "Collect", "Spider"), (2, "Collect", "Strawberry"), (3, "Collect", "Bamboo")]),
    ("Blue Flower Bliss", &[(1, "Collect", "Blue Flower")]),
    ("Delve Into Dandelions", &[(1, "Collect", "Dandelion")]),
    ("Fun In The Sunflowers", &[(1, "Collect", "Sunflower")]),
    ("Mission For Mushrooms", &[(1, "Collect", "Mushroom")]),
    ("Leisurely Lowlands", &[(1, "Collect", "Sunflower"), (2, "Collect", "Dandelion"), (3, "Collect", "Mushroom"), (4, "Collect", "Blue Flower")]),
    ("Triple Trek", &[(1, "Collect", "Mountain Top"), (2, "Collect", "Pepper"), (3, "Collect", "Coconut")]),
    ("Pepper Patrol", &[(1, "Collect", "Pepper")]),
];

/// Black Bear's 75 story-line quests (wiki, 2026-11-21), in order. Ours: in the quest log their
/// titles are the name alone ("Cobweb Sweeper"), without the "Black Bear:" the repeatable quests
/// carry, so a title is recognised by its name. Their objectives are read from the text.
pub const BLACK_STORY: [&str; 75] = [
    // to the Silver Egg
    "Sunflower Start", "Dandelion Deed", "Pollen Fetcher", "Red Request", "Into The Blue", "Variety Fetcher",
    // to the Gold Egg
    "Bamboo Boogie", "Red Request 2", "Cobweb Sweeper", "Leisure Loot", "White Pollen Wrangler", "Pineapple Picking",
    "Pollen Fetcher 2", "Weed Wacker", "Red + Blue = Gold",
    // to the Diamond Egg
    "Colorless Collection", "Spirit Of Springtime", "Weed Wacker 2", "Pollen Fetcher 3", "Lucky Landscaping",
    "Azure Adventure", "Pink Pineapples", "Blue Mushrooms", "Cobweb Sweeper 2", "Rojo-A-Go-Go", "Pumpkin Plower",
    "Pollen Fetcher 4", "Bouncing Around Biomes", "Blue Pineapples", "Rose Request", "Search For The White Clover",
    "Stomping Grounds", "Collecting Cliffside", "Mountain Meandering", "Quest Of Legends",
    // to the Star Jelly
    "High Altitude", "Blissfully Blue", "Rouge Round-up", "White As Snow", "Solo On The Stump", "Colorful Craving",
    "Pumpkins, Please!", "Smorgasbord", "Pollen Fetcher 5", "White Clover Redux", "Strawberry Field Forever",
    "Tasting The Sky", "Whispy and Crispy", "Walk Through The Woods", "Get Red-y", "One Stop On The Tip Top",
    "Blue Mushrooms 2", "Pretty Pumpkins", "Black Bear, Why?", "Bee A Star",
    // to the Mythic Egg
    "Bamboo Boogie 2: Bamboo Boogaloo", "Rocky Red Mountain", "Can't Without Ants", "The 15 Bee Zone", "Bubble Trouble",
    "Sweet And Sour", "Rare Red Clover", "Low Tier Treck", "Okey-Pokey", "Pollen Fetcher 6", "Capsaicin Collector",
    "Mountain Mix", "You Blue It", "Variety Fetcher 2", "Getting Stumped", "Weed Wacker 3", "All-Whitey Then",
    "Red Delicacy", "Boss Battles", "Myth In The Making",
];

/// A quest-log line that is one of Black Bear's story quest titles (OCR slips allowed).
pub fn black_story(line: &str) -> Option<&'static str> {
    let n = norm(line);
    BLACK_STORY
        .iter()
        .map(|k| (edit_distance(&norm(k), &n), *k))
        .filter(|(d, k)| *d <= (norm(k).len() / 6).max(1))
        .min_by_key(|(d, _)| *d)
        .map(|(_, k)| k)
}

/// Natro's `BuckoBee` map.
pub const BUCKO: &[(&str, Steps)] = &[
    ("Abilities", &[(1, "Collect", "Any")]),
    ("Bamboo", &[(1, "Collect", "Bamboo")]),
    ("Bombard", &[(4, "Get", "Ant"), (3, "Get", "Ant"), (2, "Kill", "RhinoBeetles"), (1, "Collect", "Any")]),
    ("Booster", &[(2, "Get", "BlueBoost"), (1, "Collect", "Any")]),
    ("Clean-Up", &[(1, "Collect", "Blue Flower"), (2, "Collect", "Bamboo"), (3, "Collect", "Pine Tree")]),
    ("Extraction", &[(1, "Collect", "Clover"), (2, "Collect", "Cactus"), (3, "Collect", "Pumpkin")]),
    ("Flowers", &[(1, "Collect", "Blue Flower")]),
    ("Goo", &[(1, "Collect", "Blue")]),
    ("Medley", &[(2, "Collect", "Bamboo"), (3, "Collect", "Pine Tree"), (1, "Collect", "Any")]),
    ("Picnic", &[(5, "Get", "Ant"), (4, "Get", "Ant"), (3, "Feed", "Blueberry"), (1, "Collect", "Blue Flower"), (2, "Collect", "Blue")]),
    ("Pine Trees", &[(1, "Collect", "Pine Tree")]),
    ("Pollen", &[(1, "Collect", "Blue")]),
    ("Scavenge", &[(1, "Collect", "Blue"), (3, "Collect", "Blue"), (2, "Collect", "Any")]),
    ("Skirmish", &[(2, "Kill", "RhinoBeetles"), (1, "Collect", "Blue Flower")]),
    ("Tango", &[(3, "Kill", "Mantis"), (1, "Collect", "Blue"), (2, "Collect", "Any")]),
    ("Tour", &[(5, "Kill", "Mantis"), (4, "Kill", "RhinoBeetles"), (1, "Collect", "Blue Flower"), (2, "Collect", "Bamboo"), (3, "Collect", "Pine Tree")]),
    ("Petals", &[(1, "Collect", "Pine Tree"), (2, "Collect", "Clover"), (3, "Collect", "Pineapple")]),
];

/// Natro's `RileyBee` map.
pub const RILEY: &[(&str, Steps)] = &[
    ("Abilities", &[(1, "Collect", "Any")]),
    ("Booster", &[(2, "Get", "RedBoost"), (1, "Collect", "Any")]),
    ("Clean-Up", &[(1, "Collect", "Mushroom"), (2, "Collect", "Strawberry"), (3, "Collect", "Rose")]),
    ("Extraction", &[(1, "Collect", "Clover"), (2, "Collect", "Cactus"), (3, "Collect", "Pumpkin")]),
    ("Goo", &[(1, "Collect", "Red")]),
    ("Medley", &[(2, "Collect", "Strawberry"), (3, "Collect", "Rose"), (1, "Collect", "Any")]),
    ("Mushrooms", &[(1, "Collect", "Mushroom")]),
    ("Picnic", &[(4, "Get", "Ant"), (3, "Feed", "Strawberry"), (1, "Collect", "Mushroom"), (2, "Collect", "Strawberry")]),
    ("Pollen", &[(1, "Collect", "Red")]),
    ("Rampage", &[(3, "Get", "Ant"), (2, "Kill", "Ladybugs"), (1, "Kill", "All")]),
    ("Roses", &[(1, "Collect", "Rose")]),
    ("Scavenge", &[(1, "Collect", "Red"), (3, "Collect", "Strawberry"), (2, "Collect", "Any")]),
    ("Skirmish", &[(2, "Kill", "Ladybugs"), (1, "Collect", "Mushroom")]),
    ("Strawberries", &[(1, "Collect", "Strawberry")]),
    ("Tango", &[(3, "Kill", "Scorpions"), (1, "Collect", "Red"), (2, "Collect", "Any")]),
    ("Tour", &[(5, "Kill", "Scorpions"), (4, "Kill", "Ladybugs"), (1, "Collect", "Mushroom"), (2, "Collect", "Strawberry"), (3, "Collect", "Rose")]),
    ("Petals", &[(1, "Collect", "Strawberry"), (2, "Collect", "Clover"), (3, "Collect", "Spider")]),
];

/// The honey bee's quest: one bar (Natro only checks whether it is done).
const HONEY: Steps = &[(1, "Honey", "Tokens")];

/// (setting key, title prefix in the log, the giver's word in its E prompt), Natro's order.
pub const GIVERS: [(&str, &str, &str); 6] =
    [("polar", "Polar Bear", "Polar"), ("black", "Black Bear", "Black"), ("brown", "Brown Bear", "Brown"), ("bucko", "Bucko Bee", "Bucko"), ("riley", "Riley Bee", "Riley"), ("honey", "Honey Bee", "Honey")];

pub fn known(key: &str) -> bool {
    GIVERS.iter().any(|g| g.0 == key)
}

fn tables(giver: &str) -> &'static [(&'static str, Steps)] {
    match giver {
        "polar" => POLAR,
        "black" => BLACK,
        "bucko" => BUCKO,
        "riley" => RILEY,
        _ => &[],
    }
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect()
}

fn edit_distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + usize::from(a[i - 1] != b[j - 1]));
        }
        prev = cur;
    }
    prev[b.len()]
}

/// The giver's quest table entry for an OCR'd quest name (OCR may miss a letter or two).
pub fn lookup(giver: &str, name: &str) -> Option<(&'static str, Steps)> {
    if giver == "honey" {
        return Some(("Honey", HONEY));
    }
    let n = norm(name);
    tables(giver)
        .iter()
        .map(|(k, s)| (edit_distance(&norm(k), &n), *k, *s))
        .filter(|(d, k, _)| *d <= (norm(k).len() / 6).max(1))
        .min_by_key(|(d, ..)| *d)
        .map(|(_, k, s)| (k, s))
}

/// Natro's colour rule for one objective bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bar {
    Open,
    Done,
    Unknown,
}

fn near(c: [u8; 3], r: u32, tol: i32) -> bool {
    let t = [(r >> 16) as u8, (r >> 8) as u8, r as u8];
    c.iter().zip(t).all(|(a, b)| (*a as i32 - b as i32).abs() <= tol)
}

pub fn bar(c: [u8; 3]) -> Bar {
    if near(c, 0xF46C55, 8) || near(c, 0x6EFF60, 8) {
        Bar::Open
    } else if [0x96C3DE, 0xE5F0F7, 0x1B2A35, 0x7BA0B7].iter().any(|r| near(c, *r, 24)) {
        // border, title bar, text, and the log's own background (the bar is not there)
        Bar::Unknown
    } else {
        Bar::Done
    }
}

#[derive(Clone)]
pub struct Quest {
    pub giver: &'static str,
    pub name: String,
    pub steps: Vec<(u32, &'static str, &'static str)>,
    /// Brown's variable-length quest must have a visible end before it can be handed in.
    pub fully_read: bool,
    /// by position in the log (step index - 1)
    pub bars: Vec<Bar>,
    /// each bar's own text, OCR'd ("Collect 1,300,000 Pollen from the Spider Field. 245,000/1,300,000")
    pub texts: Vec<String>,
    /// each bar's top on screen where the log stopped scrolling (for the check while gathering)
    pub tops: Vec<i32>,
}

fn esc(s: &str) -> String {
    s.replace(['"', '\\'], "").replace(['\n', '\t'], " ")
}

impl Quest {
    pub fn done(&self) -> bool {
        self.fully_read && !self.bars.is_empty() && self.bars.iter().all(|b| *b == Bar::Done)
    }
    fn state(&self, idx: u32) -> Bar {
        self.bars.get(idx as usize - 1).copied().unwrap_or(Bar::Unknown)
    }
    pub fn json(&self) -> String {
        let bars: String = self.bars.iter().map(|b| match b { Bar::Open => 'o', Bar::Done => 'd', Bar::Unknown => '?' }).collect();
        // each objective: what Natro's table says it is, its state, and its text
        let steps: Vec<String> = (1..=self.bars.len() as u32)
            .map(|i| {
                let does = self.steps.iter().find(|s| s.0 == i).map_or(String::new(), |s| format!("{} {}", s.1, s.2));
                let st = match self.state(i) { Bar::Open => "open", Bar::Done => "done", Bar::Unknown => "unknown" };
                let text = self.texts.get(i as usize - 1).map_or("", String::as_str);
                format!("{{\"n\":{i},\"does\":\"{}\",\"state\":\"{st}\",\"text\":\"{}\"}}", esc(&does), esc(text))
            })
            .collect();
        format!(
            "{{\"quest\":\"{}\",\"name\":\"{}\",\"bars\":\"{bars}\",\"done\":{},\"fully_read\":{},\"steps\":[{}]}}",
            self.giver,
            esc(&self.name),
            self.done(),
            self.fully_read,
            steps.join(",")
        )
    }
}

/// Natro's Brown objectiveList, with the shared quest monster vocabulary. OCR replaces the
/// s14..s18 objective pictures. A field in the line wins over a colour in that same line.
pub fn brown_objective(text: &str) -> Option<(&'static str, &'static str)> {
    let words: Vec<String> = text.split(|c: char| !c.is_ascii_alphabetic()).filter(|s| !s.is_empty()).map(str::to_ascii_lowercase).collect();
    let has = |w: &str| words.iter().any(|s| s == w);
    let compact = norm(text);
    if has("defeat") || has("kill") {
        let monster = [
            ("rhinobeetle", "rhinobeetles"), ("ladybug", "ladybugs"), ("mantis", "mantis"),
            ("werewolv", "werewolf"), ("werewolf", "werewolf"), ("scorpion", "scorpions"), ("spider", "spider"),
        ].into_iter().find(|(word, _)| compact.contains(word))?;
        return Some(("Kill", monster.1));
    }
    if !has("collect") || !(has("pollen") || has("goo")) {
        return None;
    }
    // Black Bear's late quests: the Ant Field (ant challenge) is not one we gather in; named so
    // it is not mistaken for "any pollen" (the plan finds no field for it and skips it)
    if compact.contains("antfield") {
        return Some(("Collect", "Ant"));
    }
    if let Some(field) = crate::nav::FIELDS.iter().copied().find(|field| compact.contains(field) && !(*field == "blueflower" && has("flowers") && !has("field"))) {
        return Some(("Collect", field));
    }
    for colour in ["Red", "Blue", "White"] {
        if has(&colour.to_ascii_lowercase()) {
            return Some(("Collect", colour));
        }
    }
    Some(("Collect", "Any"))
}

fn brown_steps(texts: &[String]) -> Vec<(u32, &'static str, &'static str)> {
    let mut steps: Vec<_> = texts.iter().enumerate().filter_map(|(i, t)| brown_objective(t).map(|(a, w)| (i as u32 + 1, a, w))).collect();
    // nm_BrownQuestProg: a specific field replaces a colour objective. Retain the original
    // bar index for progress and JSON, even though the execution order puts fields first.
    steps.sort_by_key(|(_, a, w)| if *a == "Collect" && field_key(w).is_some() { 0 } else { 1 });
    steps
}

// ------------------------------------------------------------------ screen

fn tmp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("bss-quest-{}-{name}", std::process::id()))
}

fn sleep_ms(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// tesseract's lines (text, top, bottom) for an image, page-segmentation mode `psm`.
pub(crate) fn ocr(path: &PathBuf, psm: u32) -> Result<Vec<(String, i32, i32)>> {
    let out = std::process::Command::new("tesseract").arg(path).arg("stdout").args(["--psm", &psm.to_string(), "tsv"]).output()?;
    if !out.status.success() {
        return Err(anyhow!("tesseract: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let mut lines: Vec<((i32, i32, i32), String, i32, i32)> = vec![];
    for l in String::from_utf8_lossy(&out.stdout).lines().skip(1) {
        let c: Vec<&str> = l.split('\t').collect();
        if c.len() < 12 || c[0] != "5" || c[11].trim().is_empty() {
            continue;
        }
        let num = |i: usize| c[i].parse::<i32>().unwrap_or(0);
        let key = (num(2), num(3), num(4));
        let (top, bottom) = (num(7), num(7) + num(9));
        match lines.iter_mut().find(|x| x.0 == key) {
            Some(x) => {
                x.1.push(' ');
                x.1.push_str(c[11]);
                x.2 = x.2.min(top);
                x.3 = x.3.max(bottom);
            }
            None => lines.push((key, c[11].to_string(), top, bottom)),
        }
    }
    Ok(lines.into_iter().map(|(_, t, a, b)| (t, a, b)).collect())
}

fn natro_png(rel: &str) -> Result<Template> {
    Template::load_png(crate::nav::Assets::dir().join(rel)).map_err(|e| anyhow!("loading {rel}: {e}"))
}

/// Natro's `nm_OpenMenu("questlog")`: its icon is the second in the menu row.
pub fn log_open(n: &mut Nav) -> Result<bool> {
    let t = natro_png("general/questlog.png")?;
    let r = (0, n.off_y + 72, 350, 80);
    let f = n.s.capture(Some(r))?;
    Ok(search::find(&f, &t, Some(r), 2).is_some())
}

fn toggle_log(n: &mut Nav, open: bool) -> Result<bool> {
    for _ in 0..10 {
        if log_open(n)? == open {
            return Ok(true);
        }
        n.s.click(85, (n.off_y + 120) as u32)?;
        n.s.move_to(350, (n.off_y + 100) as u32)?;
        sleep_ms(500);
    }
    Ok(false)
}

/// The log panel on screen (Natro's "quest" search area).
const PANEL: (i32, i32, i32, i32) = (0, 150, 310, 470);

/// Read the quests of these givers from the log (Natro's `nm_*QuestProg`, one pass for all).
pub fn read(n: &mut Nav, givers: &[&str]) -> Result<Vec<Quest>> {
    read_log(n, givers, false)
}

/// The same; `keep_open` leaves the log open where it stopped scrolling (at the last giver's quest).
fn read_log(n: &mut Nav, givers: &[&str], keep_open: bool) -> Result<Vec<Quest>> {
    let mut want: Vec<(&'static str, &'static str)> = GIVERS.iter().filter(|g| givers.contains(&g.0)).map(|g| (g.0, g.1)).collect();
    let mut found = vec![];
    if want.is_empty() {
        return Ok(found);
    }
    if !toggle_log(n, true)? {
        return Err(anyhow!("the quest log did not open"));
    }
    n.s.move_to(30, (n.off_y + 200) as u32)?;
    n.s.scroll(-50)?;
    sleep_ms(400);
    let png = tmp("log.png");
    for _page in 0..40 {
        n.s.move_to(350, (n.off_y + 100) as u32)?;
        sleep_ms(300);
        let f = n.s.capture(Some(PANEL))?;
        f.save_png(&png)?;
        let mut lines = ocr(&png, 4)?;
        // OCR of the whole page can drop a title (2026-11-15: Polar's quest at the top of the
        // log, objectives read, title not): find the giver by Natro's picture, then read that
        // title bar alone
        for (g, title) in &want {
            if lines.iter().any(|l| l.0.split_once(':').is_some_and(|(h, _)| norm(h).ends_with(&norm(title)))) {
                continue;
            }
            for pic in giver_pictures(g) {
                let Ok(t) = Template::load_png(crate::nav::Assets::dir().parent().unwrap_or(std::path::Path::new("/")).join("questgivers").join(pic)) else { continue };
                if let Some((_, y)) = search::find(&f, &t, Some(PANEL), 50) {
                    let text = title_text(&f, y).unwrap_or_default();
                    n.say(format!("  {g}: title by picture at y={y}: {text:?}"));
                    if text.contains(':') {
                        lines.push((text, y - PANEL.1, y - PANEL.1 + t.h));
                    }
                    break;
                }
            }
        }
        n.say(format!("  log page {_page}: {:?}", lines.iter().map(|l| (l.0.as_str(), l.1)).collect::<Vec<_>>()));
        for (text, _top, bottom) in lines {
            // "Giver: Quest Name", or the honey bee's "Honey Bee's Honey Hunt"
            // (Black Bear's story quests: the name alone, e.g. "Cobweb Sweeper", 2026-11-21)
            let (head, name) = match text.split_once(':') {
                Some((h, q)) if GIVERS.iter().any(|g| norm(h).ends_with(&norm(g.1))) => (h, q),
                _ if norm(&text).starts_with("honeybees") => ("Honey Bee", "Honey Hunt"),
                _ => match black_story(&text) {
                    Some(q) => ("Black Bear", q),
                    None => continue,
                },
            };
            let Some(i) = want.iter().position(|(_, title)| norm(head).ends_with(&norm(title))) else { continue };
            let giver = want[i].0;
            // Brown and Black are read from their objective text (Black: Natro's table only has
            // the repeatable quests, not the 75 of the story line, which are all "Collect ...")
            let by_text = matches!(giver, "brown" | "black");
            let entry = if by_text { Some((name.trim(), &[][..])) } else { lookup(giver, name.trim()) };
            let Some((qname, steps)) = entry else {
                // a quest Natro has no table for (or OCR too far off): report it, read nothing
                found.push(Quest { giver, name: name.trim().to_string(), steps: vec![], fully_read: false, bars: vec![], texts: vec![], tops: vec![] });
                want.remove(i);
                continue;
            };
            // the first objective bar under the title, found by its colour
            let y0 = PANEL.1 + bottom;
            // (Natro's rule: anything but the log's own colours; a finished bar shimmers through
            // greens, #6AD186 #74E67A #75FF8B #94D785 seen on 2026-11-15. Three pixels in a row
            // 3 apart, so a blended edge is not taken for a bar.)
            let is_bar = |y: i32| f.rgb(26, y).is_some_and(|c| bar(c) != Bar::Unknown);
            let Some(top) = (y0..y0 + 60).find(|y| is_bar(*y) && is_bar(*y + 3) && is_bar(*y + 6)) else {
                let seen: Vec<String> = (y0..y0 + 60).step_by(6).map(|y| f.rgb(26, y).map_or("-".into(), |c| format!("{y}:{:02X}{:02X}{:02X}", c[0], c[1], c[2]))).collect();
                n.say(format!("  {giver}: no objective bar under the title: {seen:?}"));
                continue;
            };
            let (count, fully_read) = if by_text {
                bar_count(&f, top, if giver == "brown" { 4 } else { 20 })?
            } else {
                (steps.iter().map(|s| s.0).max().unwrap_or(1) as i32, true)
            };
            if count == 0 { continue; }
            if top + 50 * (count - 1) + 30 > PANEL.1 + PANEL.3 {
                continue; // cut off at the bottom: read it on the next page
            }
            let texts: Vec<String> = (0..count).map(|k| {
                let t=bar_text(&f, top+50*k).unwrap_or_default();
                if readable_objective(&t) {t} else {String::new()}
            }).collect();
            let bars = (0..count).map(|k| {
                if texts[k as usize].is_empty() {return Bar::Unknown;}
                // Brown has no fixed table to rescue an OCR miss. Never turn an unread line
                // into a completed objective using only the colour of its background.
                let colour = f.rgb(26, top + 50 * k + 12).map_or(Bar::Unknown, bar);
                if by_text && brown_objective(&texts[k as usize]).is_none() { fully_done(text_state(&texts[k as usize]).unwrap_or(Bar::Unknown), colour) }
                else { fully_done(text_state(&texts[k as usize]).unwrap_or(colour), colour) }
            }).collect();
            let steps = if by_text { brown_steps(&texts) } else { steps.to_vec() };
            let tops = (0..count).map(|k| top + 50 * k).collect();
            let q = Quest { giver, name: qname.to_string(), steps, fully_read, bars, texts, tops };
            if let Some(old) = found.iter_mut().find(|q| q.giver == giver) { *old = q; }
            else { found.push(q); }
            if fully_read { want.remove(i); }
        }
        if want.is_empty() {
            break;
        }
        // one notch down; the end of the log when nothing moved (Natro's strip compare)
        let strip = (30, n.off_y + 180, 30, 400);
        let a = n.s.capture(Some(strip))?;
        n.s.move_to(30, (n.off_y + 200) as u32)?;
        n.s.scroll(1)?;
        // our captures include the pointer (Natro's do not): out of the strip first
        n.s.move_to(350, (n.off_y + 100) as u32)?;
        sleep_ms(500);
        let b = n.s.capture(Some(strip))?;
        // (within 50 per channel, as Natro's compare: finished bars shimmer while standing still)
        let close = |p: Option<[u8; 3]>, q: Option<[u8; 3]>| match (p, q) {
            (Some(p), Some(q)) => p.iter().zip(q).all(|(u, v)| (*u as i32 - v as i32).abs() <= 50),
            _ => p == q,
        };
        let same = (strip.1..strip.1 + strip.3).step_by(4).all(|y| (strip.0..strip.0 + strip.2).step_by(4).all(|x| close(a.rgb(x, y), b.rgb(x, y))));
        if same {
            break;
        }
    }
    let _ = std::fs::remove_file(&png);
    if !keep_open {
        toggle_log(n, false)?;
    }
    Ok(found)
}

// ------------------------------------------------------------------ while gathering for a quest

/// Natro's quest check in `nm_GoGather` while it gathers for a quest (fieldOverrideReason
/// "Quest"): the quest log stays open and every 5 s the quest's objective bars are looked at
/// again; the gather ends ("Next Quest Step") when the whole quest is done, or when this field's
/// objective is done and Natro's choice of field moves on. The hand-in is the next round's.
/// Ours: Natro scans the log again each time; we find the quest once (OCR, as `read`), keep the
/// log where it is and read only the bar colours (Natro's rule, x = 26). A bar counts as done only
/// when seen done twice in a row and its own text does not say otherwise (a bar at 0/120,000 once
/// read "done" by its colour, 2026-11-15).
pub struct Watch {
    q: Quest,
    field: String,
    /// this quest picked the trip's field, so a change of field also ends the trip
    picked_field: bool,
    seen_done: Vec<bool>,
    misses: u32,
    /// the last colour read at each bar (for `nav quest-watch`)
    pub last: Vec<Bar>,
}

/// Open the log at the giver's quest and leave it open (call when standing in the field, before
/// the tool is held). None (log closed) when the quest cannot be read.
pub fn watch_start(n: &mut Nav, giver: &str, field: &str) -> Result<Option<Watch>> {
    let Some(g) = GIVERS.iter().map(|g| g.0).find(|g| *g == giver) else { return Ok(None) };
    let q = read_log(n, &[g], true)?.into_iter().find(|q| q.giver == g && !q.bars.is_empty() && q.tops.len() == q.bars.len());
    let Some(q) = q else {
        toggle_log(n, false)?;
        return Ok(None);
    };
    n.s.move_to(350, (n.off_y + 100) as u32)?;
    let picked_field = plan(std::slice::from_ref(&q), n.cfg.bees, true).gather.is_some_and(|f| Some(f) == field_key(field));
    println!("{}", serde_json::json!({"quest_watch": g, "quest": q.name, "bars": q.bars.iter().map(|b| format!("{b:?}")).collect::<Vec<_>>(), "field": field, "picked_field": picked_field}));
    let n_bars = q.bars.len();
    Ok(Some(Watch { q, field: field.to_string(), picked_field, seen_done: vec![false; n_bars], misses: 0, last: vec![Bar::Unknown; n_bars] }))
}

impl Watch {
    /// What the watch holds now: each objective's state ("d" done, "o" open, "?" unknown).
    pub fn bars(&self) -> String {
        self.q.bars.iter().map(|b| match b { Bar::Open => 'o', Bar::Done => 'd', Bar::Unknown => '?' }).collect()
    }

    /// One look (every 5 s). Some(reason) ends the gather; an unreadable log three times in a row
    /// ends the watching (the gather goes on to its time limit as before).
    pub fn check(&mut self, n: &mut Nav) -> Result<Option<&'static str>> {
        if self.misses >= 3 {
            return Ok(None);
        }
        let f = n.s.capture(Some(PANEL))?;
        let mut readable = 0;
        for (k, top) in self.q.tops.clone().into_iter().enumerate() {
            if self.q.bars[k] == Bar::Done {
                continue;
            }
            let now = f.rgb(26, top + 12).map_or(Bar::Unknown, bar);
            self.last[k] = now;
            if now != Bar::Unknown {
                readable += 1;
            }
            match now {
                Bar::Done if self.seen_done[k] => {
                    // the bar's own text decides when it says "86/100"
                    let text = bar_text(&f, top).unwrap_or_default();
                    if text_state(&text) != Some(Bar::Open) {
                        self.q.bars[k] = Bar::Done;
                        println!("{}", serde_json::json!({"quest_watch": self.q.giver, "objective": k + 1, "done": true, "text": text}));
                    }
                }
                Bar::Done => self.seen_done[k] = true,
                _ => self.seen_done[k] = false,
            }
        }
        let open_left = self.q.bars.iter().any(|b| *b != Bar::Done);
        if open_left && readable == 0 {
            self.misses += 1;
            if self.misses >= 3 {
                println!("{}", serde_json::json!({"quest_watch": self.q.giver, "stopped": "the quest log cannot be read; gathering on"}));
            }
            return Ok(None);
        }
        self.misses = 0;
        Ok(watch_stop(&self.q, &self.field, self.picked_field, n.cfg.bees))
    }
}

/// Natro's two reasons to end a quest gather: every objective done, or (when this quest picked
/// the field) its next open objective wants another field.
fn watch_stop(q: &Quest, field: &str, picked_field: bool, bees: u32) -> Option<&'static str> {
    if q.bars.iter().all(|b| *b == Bar::Done) {
        return Some("quest_done");
    }
    if picked_field && plan(std::slice::from_ref(q), bees, true).gather != field_key(field) {
        return Some("quest_step_done");
    }
    None
}

/// Close the log after the gather (Natro's nm_OpenMenu() before the way home).
pub fn watch_end(n: &mut Nav) -> Result<()> {
    toggle_log(n, false).map(|_| ())
}

/// Natro's pictures of each giver's name in a quest title (they match our client for Polar Bear
/// and Bucko Bee; installed in /usr/local/share/bss/questgivers).
fn giver_pictures(giver: &str) -> &'static [&'static str] {
    match giver {
        "polar" => &["polar_bear.png", "polar_bear2.png", "polar_bear3.png"],
        "bucko" => &["bucko.png", "bucko2.png"],
        "riley" => &["riley.png", "riley2.png"],
        "black" => &["black_bear.png", "black_bear2.png", "black_bear3.png", "black_bear4.png", "black_bear5.png", "black_bear6.png"],
        "brown" => &["brown_bear1.png", "brown_bear2.png", "brown_bear3.png", "brown_bear4.png", "brown_bear5.png"],
        _ => &[],
    }
}

/// nm_BrownQuestProg: objective bars are 40 px high, 50 px apart, at most four.
/// Its 3x25 inset picture distinguishes an objective from the next title or log background.
/// If the next row is clipped, keep the reading partial and try again after scrolling.
/// Objective bars under a title, by Natro's bar inset picture. Brown: Natro's four at most.
/// Black: no table, so as many as the log shows (the wiki's longest has 19; one that runs past
/// the panel's bottom is not fully read, so it is never handed in from a partial reading).
fn bar_count(f: &bss_vision::Frame, top: i32, max: i32) -> Result<(i32, bool)> {
    let dir = crate::nav::Assets::dir();
    let t = Template::load_png(dir.parent().unwrap_or(std::path::Path::new("/")).join("questgivers/questbarinset.png"))?;
    Ok(bar_count_in(f, top, &t, max))
}

fn bar_count_in(f: &bss_vision::Frame, top: i32, t: &Template, max: i32) -> (i32, bool) {
    let mut count = 0;
    for k in 0..=max {
        let y = top + 50 * k;
        if y + 40 > PANEL.1 + PANEL.3 { return (count, false); }
        if search::find(f, t, Some((0, y, 9, 40)), 5).is_none() { return (count, count > 0); }
        if k == max { return (count, false); } // more than expected: do not hand in
        count += 1;
    }
    (count, false)
}

/// One quest title bar read alone (dark letters on the light bar), from the giver picture's top.
fn title_text(f: &bss_vision::Frame, y: i32) -> Result<String> {
    let (x0, y0, w, h) = (0, y - 6, 310, 34);
    let mut pgm = format!("P5\n{} {}\n255\n", w * 2, h * 2).into_bytes();
    for yy in 0..h * 2 {
        for xx in 0..w * 2 {
            let dark = f.rgb(x0 + xx / 2, y0 + yy / 2).is_some_and(|c| c.iter().all(|v| *v < 0x80));
            pgm.push(if dark { 0 } else { 255 });
        }
    }
    let p = tmp(&format!("title{y}.pgm"));
    std::fs::write(&p, pgm)?;
    let text = ocr(&p, 7)?.into_iter().map(|l| l.0).collect::<Vec<_>>().join(" ");
    let _ = std::fs::remove_file(&p);
    Ok(text)
}

/// The bar's state from its own text, when the text says: "Complete!" = done, "86/100" (less than
/// the target) = open. Ours, ahead of Natro's colour rule: a bar at 0/120,000 read as done by its
/// colour on 2026-11-15 (not the exact red), and the macro tried to hand the quest in.
/// A bar is done only when it is fully green: whatever its text says, a bar whose colour is still
/// Natro's red (#F46C55) or the progress fill's green (#6EFF60) is open. Alt 1, 2026-11-27..12-01:
/// "Defeat 8 Scorpions. 6/4" (OCR for 6/8) read done, and the macro walked to Polar Bear to hand
/// in Strawberry Skewers 674 times.
pub fn fully_done(state: Bar, colour: Bar) -> Bar {
    if state == Bar::Done && colour == Bar::Open { Bar::Open } else { state }
}

pub fn text_state(text: &str) -> Option<Bar> {
    let low = text.to_ascii_lowercase();
    if low.contains("complete") {
        return Some(Bar::Done);
    }
    // the last "a/b" in the text, digits only (OCR reads 120,000 as 120.000 or 120 000)
    let i = text.rfind('/')?;
    let num = |s: &str| -> Option<u64> {
        let d: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
        d.parse().ok()
    };
    let before: String = text[..i].chars().rev().take_while(|c| c.is_ascii_digit() || ",. ".contains(*c)).collect::<Vec<_>>().into_iter().rev().collect();
    let after: String = text[i + 1..].chars().take_while(|c| c.is_ascii_digit() || ",. ".contains(*c)).collect();
    let (a, b) = (num(before.trim())?, num(after.trim())?);
    if b == 0 {
        return None;
    }
    // the target in the sentence ("Defeat 8 Scorpions") must be the count's: "6/4" is a misread
    let head = &text[..i - before.len()];
    let target = head.split(|c: char| !(c.is_ascii_digit() || ",.".contains(c))).map(|w| w.trim_matches(|c: char| !c.is_ascii_digit())).find(|w| !w.is_empty());
    if let Some(t) = target.and_then(num) {
        if t != b {
            return None;
        }
    }
    Some(if a < b { Bar::Open } else { Bar::Done })
}

pub fn readable_objective(text:&str)->bool {
    let words:Vec<_>=text.split(|c:char|!c.is_ascii_alphabetic()).map(str::to_ascii_lowercase).collect();
    ["collect","catch","defeat","feed","use","donate","pop","complete"].iter().any(|w|words.iter().any(|s|s==w))
        && words.iter().filter(|w|w.len()>=4).count()>=2
}

/// An objective bar's text (dark letters on the red or green bar), doubled in size for tesseract.
fn bar_text(f: &bss_vision::Frame, top: i32) -> Result<String> {
    let (x0, w, h) = (16, 288, 40);
    let mut pgm = format!("P5\n{} {}\n255\n", w * 2, h * 2).into_bytes();
    for y in 0..h * 2 {
        for x in 0..w * 2 {
            let dark = f.rgb(x0 + x / 2, top + y / 2).is_some_and(|c| c.iter().all(|v| *v < 0x80));
            pgm.push(if dark { 0 } else { 255 });
        }
    }
    let p = tmp(&format!("bar{top}.pgm"));
    std::fs::write(&p, pgm)?;
    let text = ocr(&p, 6)?.into_iter().map(|l| l.0).collect::<Vec<_>>().join(" ");
    let _ = std::fs::remove_file(&p);
    Ok(text)
}

/// The latest reading, for the hub (`bssctl state`): `~/.config/bss/quests.json`.
pub fn save(quests: &[Quest], p: &Plan) -> Result<()> {
    let path = black_file().with_file_name("quests.json");
    let kill: Vec<String> = p.kill.iter().map(|k| format!("\"{k}\"")).collect();
    let body = format!(
        "{{\"t\":{},\"quests\":[{}],\"plan\":{{\"gather\":{},\"for\":{},\"kill\":[{}]}}}}\n",
        crate::kill::unix_now(),
        quests.iter().map(Quest::json).collect::<Vec<_>>().join(","),
        p.gather.map_or("null".into(), |g| format!("\"{g}\"")),
        p.gather_for.map_or("null".into(), |g| format!("\"{g}\"")),
        kill.join(",")
    );
    std::fs::write(path, body)?;
    Ok(())
}

/// The E prompt's label as text (white letters made black on white for tesseract).
pub fn prompt_text(n: &mut Nav) -> Result<String> {
    prompt_region(n,n.w / 2 - 110,300).map(|s|s.replace('\n'," "))
}

/// Booster labels use the existing HUD label height, excluding world text below the
/// blue box. Preserve the wider prompt width for the complete coloured booster names.
pub fn booster_prompt_text(n:&mut Nav)->Result<String> {
    prompt_crop(n,n.w/2-110,bss_vision::hud::LABEL_RECT.1,300,bss_vision::hud::LABEL_RECT.3)
        .map(|s|s.replace('\n'," "))
}

/// Collection cooldown/full banners centre their text over the whole prompt box rather
/// than beside an E key. Keep their wider OCR separate from quest/teleporter E recognition.
pub fn banner_text(n:&mut Nav)->Result<String> {
    prompt_region(n,n.w / 2 - 200,400)
}

fn prompt_region(n:&mut Nav,x:i32,w:i32)->Result<String> {
    let (y,h)=(n.off_y+40,80);
    prompt_crop(n,x,y,w,h)
}

fn prompt_crop(n:&mut Nav,x:i32,y:i32,w:i32,h:i32)->Result<String> {
    let f = n.s.capture(Some((x, y, w, h)))?;
    let mut pgm = format!("P5\n{w} {h}\n255\n").into_bytes();
    for yy in y..y + h {
        for xx in x..x + w {
            let white = f.rgb(xx, yy).is_some_and(|c| c.iter().all(|v| *v >= 0xD8));
            pgm.push(if white { 0 } else { 255 });
        }
    }
    let p = tmp("prompt.pgm");
    std::fs::write(&p, pgm)?;
    let text = ocr(&p, 6)?.into_iter().map(|l| l.0).collect::<Vec<_>>().join("\n");
    let _ = std::fs::remove_file(&p);
    Ok(text)
}

/// Natro's `nm_gotoQuestgiver`: reset, the giver's path, then twice: E (only on a prompt that
/// names the giver), click through the dialog. Returns whether E was pressed.
pub fn talk(n: &mut Nav, giver: &str, out: &[Action]) -> Result<bool> {
    if !known(giver) { bail!("unknown quest giver {giver}"); }
    if giver == "honey" && alt2() { bail!("Honey Bee quests are forbidden on alt 2"); }
    let word = GIVERS.iter().find(|g| g.0 == giver).map(|g| g.1).unwrap_or(giver);
    let dialog = natro_png("general/dialog.png")?;
    for _ in 0..2 {
        if n.go_home().is_err() {
            continue;
        }
        n.shift_lock_off()?;
        n.key_delay = 0;
        n.run_actions(out)?;
        n.release();
        let mut talked = false;
        for _ in 0..2 {
            sleep_ms(500);
            if !n.prompts()?.e {
                continue;
            }
            let text = prompt_text(n)?;
            if !text.to_ascii_lowercase().contains("talk") || !text.to_ascii_lowercase().contains(&word.to_ascii_lowercase()) || text.to_ascii_lowercase().contains("trade") {
                let safe = if text.to_ascii_lowercase().contains("trade") { "trade prompt" } else { text.as_str() };
                n.say(format!("  prompt is not {word}'s: {safe:?}"));
                continue;
            }
            println!("{{\"quest\":\"{giver}\",\"prompt\":\"{}\"}}", text.replace('"', ""));
            talked = true;
            // BSS_QUEST_DRY=1: walk and read the prompt, press nothing
            if std::env::var_os("BSS_QUEST_DRY").is_some() {
                break;
            }
            n.tap_ms("e", 100)?;
            sleep_ms(2000);
            let r = (n.w / 2 - 50, 2 * n.h / 3, 100, n.h / 3);
            for _ in 0..200 {
                let f = n.s.capture(Some(r))?;
                let Some((_, dy)) = search::find(&f, &dialog, Some(r), 10) else { break };
                n.s.click((n.w / 2) as u32, (dy - 15).max(0) as u32)?;
                sleep_ms(150);
            }
            n.s.move_to(350, (n.off_y + 100) as u32)?;
        }
        if talked {
            return Ok(true);
        }
    }
    Ok(false)
}

// ------------------------------------------------------------------ the plan

/// Natro's field for a colour (the same rule for every giver), by the hive's bee count.
pub fn colour_field(colour: &str, bees: u32) -> Option<&'static str> {
    Some(match colour {
        "Red" => match bees {
            35.. => "pepper",
            15.. => "rose",
            5.. => "strawberry",
            _ => "mushroom",
        },
        "Blue" => match bees {
            15.. => "pinetree",
            5.. => "bamboo",
            _ => "blueflower",
        },
        "White" => match bees {
            10.. => "pineapple",
            5.. => "spider",
            _ => "sunflower",
        },
        _ => return None,
    })
}

fn field_key(what: &str) -> Option<&'static str> {
    let k = norm(what);
    crate::nav::FIELDS.iter().copied().find(|f| *f == k)
}

fn monster_keys(what: &str) -> Vec<&'static str> {
    match what {
        "All" => crate::kill::BUGS.iter().map(|m| m.key).collect(),
        w => crate::kill::BUGS.iter().find(|m| norm(m.key) == norm(w)).map(|m| vec![m.key]).unwrap_or_default(),
    }
}

#[derive(Default, Debug)]
pub struct Plan {
    /// monsters an open objective wants killed
    pub kill: Vec<&'static str>,
    /// quest-required free boosters (Natro's QuestBlueBoost / QuestRedBoost)
    pub boost: Vec<&'static str>,
    /// the field for this round's gather trip
    pub gather: Option<&'static str>,
    /// the giver whose objective picked it
    pub gather_for: Option<&'static str>,
    /// that objective wants goo (gumdrops help without Gummy Boots)
    pub goo: bool,
    /// givers whose quest is done (hand it in)
    pub talk: Vec<&'static str>,
    /// an open ant objective (Bucko, Riley): the Ant Challenge this round
    pub ant: bool,
}

/// Natro's `nm_QuestRotate` choices from what the log says. `black_ready`: an hour since the last
/// Black Bear quest was handed in (Natro waits that long before handing in the next).
pub fn plan(quests: &[Quest], bees: u32, black_ready: bool) -> Plan {
    let mut p = Plan::default();
    for giver in ["polar", "black", "brown", "bucko", "riley", "honey"] {
        let Some(q) = quests.iter().find(|q| q.giver == giver) else { continue };
        if q.done() {
            if giver != "black" || black_ready || !black_repeatable(q) {
                p.talk.push(giver);
            }
            continue;
        }
        // Natro: the black bear's quest goes first unless it waits; bucko and riley only
        // while no earlier quest has set a field
        for (idx, action, what) in &q.steps {
            if q.state(*idx) != Bar::Open {
                continue;
            }
            match *action {
                "Kill" => {
                    for m in monster_keys(what) {
                        if !p.kill.contains(&m) {
                            p.kill.push(m);
                        }
                    }
                }
                "Collect" if p.gather.is_none() => {
                    // a field the hive is too small for (Black Bear's Mountain Top/Pepper/Coconut
                    // objectives at 22 bees) is skipped: the next open objective decides
                    p.gather = field_key(what).filter(|f| crate::boost::accessible(f, bees)).or_else(|| colour_field(what, bees));
                    p.gather_for = p.gather.map(|_| giver);
                    p.goo = p.gather.is_some() && q.texts.get(*idx as usize - 1).is_some_and(|t| t.to_ascii_lowercase().contains("goo"));
                }
                // Natro's QuestAnt: the Ant Challenge (nm_Ant)
                "Get" if *what == "Ant" => p.ant = true,
                "Get" => {
                    let key = match *what { "BlueBoost" => Some("blue"), "RedBoost" => Some("red"), _ => None };
                    if let Some(key) = key { if !p.boost.contains(&key) { p.boost.push(key); } }
                }
                _ => {}
            }
        }
    }
    p
}

fn black_file() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".config/bss/quest_black")
}

fn alt2() -> bool {
    std::env::var("USER").is_ok_and(|s| s == "bss2") || std::env::var("HOME").is_ok_and(|s| std::path::Path::new(&s).file_name().is_some_and(|n| n == "bss2"))
}

/// One of Black Bear's repeatable quests (Natro's table). Only those have the game's one-hour
/// wait (wiki, 2026-11-21); the 75 story-line quests are handed in at once.
fn black_repeatable(q: &Quest) -> bool {
    q.giver == "black" && lookup("black", &q.name).is_some()
}

fn talk_ready(giver: &str, now: u64) -> bool {
    if !["black", "brown"].contains(&giver) { return true; }
    let last: u64 = std::fs::read_to_string(black_file().with_file_name(format!("quest_{giver}"))).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    now.saturating_sub(last) > 3600
}

/// One round of quests, as the farm runs it: read, hand in what is done (then read those again),
/// plan. One JSON line per quest and per hand-in.
pub fn round(n: &mut Nav, givers: &[String], load_gtq: &dyn Fn(&str) -> Result<Vec<Action>>) -> Result<Plan> {
    let g: Vec<&str> = givers.iter().map(String::as_str).filter(|g| *g != "honey" || !alt2()).collect();
    let now = crate::kill::unix_now();
    crate::farm::status("Quests: reading the log");
    let mut quests = read(n, &g)?;
    for q in &quests {
        println!("{}", q.json());
    }
    let mut first = plan(&quests, n.cfg.bees, talk_ready("black", now));
    let black_story = quests.iter().any(|q| q.giver == "black" && !black_repeatable(q));
    first.talk.retain(|g| talk_ready(g, now) || (*g == "black" && black_story));
    if !first.talk.is_empty() {
        for giver in &first.talk {
            crate::farm::status(format!("Quest {giver}: handing in"));
            let ok = talk(n, giver, &load_gtq(giver)?)?;
            println!("{{\"quest\":\"{giver}\",\"talk\":{ok}}}");
            if ok && ["black", "brown"].contains(giver) {
                std::fs::write(black_file().with_file_name(format!("quest_{giver}")), format!("{now}\n"))?;
            }
        }
        quests = read(n, &first.talk)?.into_iter().chain(quests.into_iter().filter(|q| !first.talk.contains(&q.giver))).collect();
        for q in quests.iter().filter(|q| first.talk.contains(&q.giver)) {
            println!("{}", q.json());
        }
    }
    let last_black: u64 = std::fs::read_to_string(black_file()).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    let mut p = plan(&quests, n.cfg.bees, now.saturating_sub(last_black) > 3600);
    save(&quests, &p)?;
    p.talk.clear();
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quest_gather_ends_like_natro() {
        // Polar's Aromatic Pie: kill mantis, ladybugs; collect in rose (bar 1), pine tree (bar 2)
        let (_, ap) = lookup("polar", "Aromatic Pie").unwrap();
        let mut q = Quest { giver: "polar", name: "Aromatic Pie".into(), steps: ap.to_vec(), fully_read: true, bars: vec![Bar::Open; 4], texts: vec![], tops: vec![] };
        assert_eq!(plan(std::slice::from_ref(&q), 50, true).gather, Some("rose"));
        assert_eq!(watch_stop(&q, "rose", true, 50), None);
        // rose's objective done: the next one wants pine tree, so the rose trip ends
        q.bars[0] = Bar::Done;
        assert_eq!(watch_stop(&q, "rose", true, 50), Some("quest_step_done"));
        // pine tree done too, the kills still open: a pine tree trip ends (no field left)
        q.bars[1] = Bar::Done;
        assert_eq!(watch_stop(&q, "pinetree", true, 50), Some("quest_step_done"));
        // a trip this quest did not pick: only the whole quest ends it
        assert_eq!(watch_stop(&q, "pinetree", false, 50), None);
        q.bars = vec![Bar::Done; 4];
        assert_eq!(watch_stop(&q, "pinetree", false, 50), Some("quest_done"));
    }

    #[test]
    fn names_and_plan() {
        assert!(!readable_objective("aje eae ee 18/50"));
        assert!(!readable_objective("eee EE Complete!"));
        assert!(readable_objective("Catch 50 Green Bloom Petals. 18/50"));
        assert!(readable_objective("Defeat 4 Rhino Beetles. Complete!"));
        assert_eq!(lookup("polar", "Thick Smoothie").map(|x| x.0), Some("Thick Smoothie"));
        // OCR slips
        assert_eq!(lookup("polar", "Spider Pot—Pie").map(|x| x.0), Some("Spider Pot-Pie"));
        assert_eq!(lookup("bucko", "Medlev").map(|x| x.0), Some("Medley"));
        assert_eq!(lookup("polar", "High Protein Bug Bar").map(|x| x.0), Some("High Protein Bug Bar"));
        assert_eq!(lookup("bucko", "Clean-up").map(|x| x.0), Some("Clean-Up"));
        assert_eq!(lookup("bucko", "Something Else"), None);
        assert_eq!(bar([0xF4, 0x6C, 0x55]), Bar::Open);
        assert_eq!(bar([0x6A, 0xD1, 0x86]), Bar::Done);
        assert_eq!(bar([0x7B, 0xA0, 0xB7]), Bar::Unknown);
        // the text decides when it can (alt 2, 2026-11-15)
        assert_eq!(text_state("Collect 120,000 Pollen from the Rose Field. 0/120.000"), Some(Bar::Open));
        assert_eq!(text_state("Catch 100 White Bloom Petals, 86/100"), Some(Bar::Open));
        assert_eq!(text_state("Collect 120.000 Pollen from the Pine Tree Forest. Complete!"), Some(Bar::Done));
        assert_eq!(text_state("Collect 24.000.000 Goo from the Bamboo Field. 24.000.000/24.000.000"), Some(Bar::Done));
        assert_eq!(text_state("Cateh 10 Cyan Bloom Petals. AIO"), None);
        // alt 1, 2026-12-01: OCR read 6/8 as 6/4; the sentence's 8 says the count is misread
        assert_eq!(text_state("Defeat 8 Scorpions. 6/4"), None);
        assert_eq!(text_state("Defeat 8 Scorpions. 6/8"), Some(Bar::Open));
        assert_eq!(text_state("Defeat 8 Scorpions. 8/8"), Some(Bar::Done));
        // fully green only: red or the progress fill's green is open whatever the text says
        assert_eq!(fully_done(Bar::Done, Bar::Open), Bar::Open);
        assert_eq!(fully_done(Bar::Done, Bar::Done), Bar::Done);
        assert_eq!(fully_done(Bar::Done, Bar::Unknown), Bar::Done);
        assert_eq!(fully_done(Bar::Open, Bar::Done), Bar::Open);
        // what alt 2's log showed 2026-11-15: Polar's Thick Smoothie done, Bucko's Medley: goo
        // ("Any", done), bamboo open, pine tree open
        let (_, ts) = lookup("polar", "Thick Smoothie").unwrap();
        let (_, md) = lookup("bucko", "Medley").unwrap();
        let qs = vec![
            Quest { giver: "polar", name: "Thick Smoothie".into(), steps: ts.to_vec(), fully_read: true, bars: vec![Bar::Done, Bar::Done], texts: vec![], tops: vec![] },
            Quest { giver: "bucko", name: "Medley".into(), steps: md.to_vec(), fully_read: true, bars: vec![Bar::Done, Bar::Open, Bar::Open], texts: vec![], tops: vec![] },
        ];
        let p = plan(&qs, 50, true);
        assert_eq!(p.talk, vec!["polar"]);
        assert_eq!(p.gather, Some("bamboo"));
        // Polar's Aromatic Pie with everything open: kills mantis and ladybugs, gathers rose first
        let (_, ap) = lookup("polar", "Aromatic Pie").unwrap();
        let p = plan(&[Quest { giver: "polar", name: "Aromatic Pie".into(), steps: ap.to_vec(), fully_read: true, bars: vec![Bar::Open; 4], texts: vec![], tops: vec![] }], 50, true);
        assert_eq!((p.kill, p.gather), (vec!["mantis", "ladybugs"], Some("rose")));
        assert_eq!(colour_field("Blue", 50), Some("pinetree"));
        assert_eq!(colour_field("White", 3), Some("sunflower"));
        // alt 2, 2026-11-21: Bucko's Bombard with bomb tokens and rhino beetles done, 30 Ants and
        // 20 Army Ants open: the Ant Challenge, no field
        let (_, bb) = lookup("bucko", "Bombard").unwrap();
        let p = plan(&[Quest { giver: "bucko", name: "Bombard".into(), steps: bb.to_vec(), fully_read: true, bars: vec![Bar::Done, Bar::Done, Bar::Open, Bar::Open], texts: vec![], tops: vec![] }], 50, true);
        assert!(p.ant && p.gather.is_none() && p.kill.is_empty());
        let p = plan(&[Quest { giver: "bucko", name: "Bombard".into(), steps: bb.to_vec(), fully_read: true, bars: vec![Bar::Done, Bar::Open, Bar::Done, Bar::Done], texts: vec![], tops: vec![] }], 50, true);
        assert!(!p.ant);
        // Riley's last two (Natro's map, wiki 2026-11-21)
        assert_eq!(lookup("riley", "Tour").map(|x| x.1.len()), Some(5));
        assert_eq!(lookup("riley", "Petals").map(|x| x.1.len()), Some(3));
    }

    #[test]
    fn brown_random_objectives_and_priority() {
        let texts: Vec<String> = [
            "Collect 1,000,000 Blue Pollen. 0/1,000,000",
            "Collect 250,000 Pollen from the Spider Field. 0/250,000",
            "Defeat 5 Rhino Beetles. 2/5",
            "Collect 300,000 Goo from the Pine Tree Forest. Complete!",
        ].into_iter().map(String::from).collect();
        let q = Quest { giver: "brown", name: "Random".into(), steps: brown_steps(&texts), fully_read: true,
            bars: texts.iter().map(|t| text_state(t).unwrap()).collect(), texts, tops: vec![] };
        let p = plan(&[q], 50, true);
        assert_eq!(p.gather, Some("spider")); // specific field before blue pollen
        assert_eq!(p.kill, vec!["rhinobeetles"]);
        assert_eq!(brown_objective("Collect 50,000 Red Pollen from the Mushroom Field."), Some(("Collect", "mushroom")));
        assert_eq!(brown_objective("Collect 1,000,000 Pollen."), Some(("Collect", "Any")));
        assert_eq!(brown_objective("Collect 1,000,000 Pollen from Blue Flowers."), Some(("Collect", "Blue")));
        assert_eq!(brown_objective("Feed 50 Sunflower Seeds to your Bees."), None);
        assert_eq!(brown_objective("Collect 50 Tokens from Ladybugs."), None);
        assert_eq!(brown_objective("unreadable"), None);
        for (text, monster) in [("Defeat 5 Ladybugs", "ladybugs"), ("Defeat 2 Mantises", "mantis"), ("Defeat 3 Werewolves", "werewolf"), ("Defeat 2 Scorpions", "scorpions")] {
            assert_eq!(brown_objective(text), Some(("Kill", monster)));
        }
    }

    #[test]
    fn brown_partial_read_cannot_be_handed_in() {
        let mut q = Quest { giver: "brown", name: "Random".into(), steps: vec![(1, "Collect", "Red")], fully_read: false,
            bars: vec![Bar::Done], texts: vec!["Complete!".into()], tops: vec![] };
        assert!(!q.done());
        q.fully_read = true;
        assert!(q.done());
        q.bars.push(Bar::Unknown);
        assert!(!q.done());
        q.bars.clear();
        assert!(!q.done());
    }

    #[test]
    fn black_bear_objectives_from_the_wiki() {
        // every shape of objective in Black Bear's 75 story quests and his repeatables (wiki, 2026-11-21)
        for (text, want) in [
            ("Collect 100 Pollen from the Sunflower Field.", "sunflower"),
            ("Collect 250 Pollen from the Dandelion Field. 31/250", "dandelion"),
            ("Collect 1,000 Pollen from the Mushroom Field.", "mushroom"),
            ("Collect 1,000 Pollen from the Blue Flower Field.", "blueflower"),
            ("Collect 1,000 Pollen from the Clover Field.", "clover"),
            ("Collect 4,000 Pollen from the Bamboo Field. 0/4,000", "bamboo"),
            ("Collect 6,000 Pollen from the Spider Field.", "spider"),
            ("Collect 10,000 Pollen from the Strawberry Field.", "strawberry"),
            ("Collect 13,000 Pollen from Pineapple Patch.", "pineapple"),
            ("Collect 275,000 Pollen from the Pineapple Field.", "pineapple"),
            ("Collect 1,000,000 Pollen from the Stump Field.", "stump"),
            ("Collect 8 Pollen from the Cactus Field.", "cactus"),
            ("Collect 315,000 Pollen from the Pumpkin Patch.", "pumpkin"),
            ("Collect 180,000 Pollen from the Pine Tree Forest.", "pinetree"),
            ("Collect 450,000 Pollen from the Rose Field.", "rose"),
            ("Collect 750,000 Pollen from the Mountain Top Field.", "mountaintop"),
            ("Collect 120,000,000 Pollen from the Pepper Patch.", "pepper"),
            ("Collect 600,000,000 Pollen from the Coconut Field.", "coconut"),
            ("Collect 50,000 Blue Pollen from the Pineapple Patch.", "pineapple"),
            ("Collect 400,000 Red Pollen from the Cactus Field.", "cactus"),
            ("Collect 600 Red Pollen.", "Red"),
            ("Collect 1000 Blue Pollen. Complete!", "Blue"),
            ("Collect 10,000 White Pollen.", "White"),
            ("Collect 500 Pollen.", "Any"),
            ("Collect 2,500,000 Pollen from the Ant Field.", "Ant"),
        ] {
            assert_eq!(brown_objective(text), Some(("Collect", want)), "{text}");
        }
        let q = |name: &str, texts: &[&str], bars: Vec<Bar>| {
            let texts: Vec<String> = texts.iter().map(|s| s.to_string()).collect();
            Quest { giver: "black", name: name.into(), steps: brown_steps(&texts), fully_read: true, bars, texts, tops: vec![] }
        };
        // a story quest: its field; a field too big for the hive is skipped for the next objective
        let p = plan(&[q("Bamboo Boogie", &["Collect 4,000 Pollen from the Bamboo Field. 0/4,000"], vec![Bar::Open])], 22, false);
        assert_eq!((p.gather, p.gather_for), (Some("bamboo"), Some("black")));
        let p = plan(&[q("High Altitude", &["Collect 500,000 Pollen from the Clover Field.", "Collect 750,000 Pollen from the Mountain Top Field."], vec![Bar::Done, Bar::Open])], 22, false);
        assert_eq!(p.gather, None);
        let p = plan(&[q("Tasting The Sky", &["Collect 6,000,000 Blue Pollen.", "Collect 3,000,000 Pollen from the Mountain Top Field.", "Collect 1,000,000 Pollen from the Sunflower Field."], vec![Bar::Open, Bar::Open, Bar::Open])], 22, false);
        assert_eq!(p.gather, Some("sunflower"));
        // story quests are handed in at once; a repeatable one waits for Natro's hour
        let done = |name: &str| q(name, &["Collect 600 Red Pollen. Complete!"], vec![Bar::Done]);
        assert_eq!(plan(&[done("Red Request")], 22, false).talk, vec!["black"]);
        assert!(plan(&[done("Just Red")], 22, false).talk.is_empty());
        assert_eq!(plan(&[done("Just Red")], 22, true).talk, vec!["black"]);
        assert!(black_repeatable(&done("Triple Treck")) && !black_repeatable(&done("Red Request 2")) && !black_repeatable(&done("Blue Mushrooms")));
        // story titles are the name alone in the log (alt 1's log, 2026-11-21: "Cobweb Sweeper")
        assert_eq!(BLACK_STORY.len(), 75);
        assert_eq!(black_story("Cobweb Sweeper"), Some("Cobweb Sweeper"));
        assert_eq!(black_story("Cobweb Sweeper 2 |"), Some("Cobweb Sweeper 2"));
        assert_eq!(black_story("Bamboo Boogie 2: Bamboo Boogaloo"), Some("Bamboo Boogie 2: Bamboo Boogaloo"));
        assert_eq!(black_story("Black Bear, Why?"), Some("Black Bear, Why?"));
        assert_eq!(black_story("Red + Blue = Gold"), Some("Red + Blue = Gold"));
        assert_eq!(black_story("Pumpkins, Please!"), Some("Pumpkins, Please!"));
        assert_eq!(black_story("Bamboo Boogle"), Some("Bamboo Boogie"));
        // other lines of that log are not his
        for line in ["Rhino Rumble", "Eight To Eight", "Polar Bear: Strawberry Skewers", "Collect 6,000 Pollen from the", "4,041/6,000", "Field. Complete!", "Defeat 8 Scorpions."] {
            assert_eq!(black_story(line), None, "{line}");
        }
    }

    #[test]
    fn brown_bar_count_rejects_clipped_or_extra_objectives() {
        let t = Template::load_png(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/questgivers/questbarinset.png")).unwrap();
        let frame = |top: i32, count: i32| {
            let mut f = bss_vision::Frame { x0:0, y0:PANEL.1, width:310, height:PANEL.3 as u32, stride:310*4,
                order:bss_vision::Order::Rgbx, y_invert:false, data:vec![0;310*PANEL.3 as usize*4] };
            for k in 0..count { for y in 0..t.h { for x in 0..t.w {
                let yy = top + 50*k + 7 + y - PANEL.1;
                if !(0..PANEL.3).contains(&yy) { continue; }
                let i = (yy as usize*310+x as usize)*4;
                f.data[i..i+4].copy_from_slice(&t.rgba[(y*t.w+x) as usize]);
            } } }
            f
        };
        assert_eq!(bar_count_in(&frame(175, 1), 175, &t, 4), (1, true));
        assert_eq!(bar_count_in(&frame(175, 4), 175, &t, 4), (4, true));
        assert_eq!(bar_count_in(&frame(175, 5), 175, &t, 4), (4, false));
        assert_eq!(bar_count_in(&frame(450, 4), 450, &t, 4), (3, false));
        assert_eq!(bar_count_in(&frame(175, 0), 175, &t, 4), (0, false));
        // Black Bear: more than four, as long as they fit in the panel
        assert_eq!(bar_count_in(&frame(175, 7), 175, &t, 20), (7, true));
        assert_eq!(bar_count_in(&frame(175, 12), 175, &t, 20), (9, false));
    }
}
