//! The path language (see tools/natro2path.py for the full description):
//!
//! ```text
//! ramp | cannon                 building blocks
//! walk TILES KEYS               TILES may use `slot`, e.g. 9.2*(7-slot)+10; KEYS like w or s+d
//! held TILES                    keep the currently held keys down for TILES more tiles
//! down KEY | up KEY | tap KEY [N] | sleep MS | keydelay MS
//! if COND / elif COND / else / end      COND: walk, cannon, bees<25, slot=3 ... with and / or
//! repeat N ... end | switch slot / case 3,4 / default / end | jump ... end
//! ```
//! 1 tile = 4 studs. `expand` resolves every condition for one alt and returns a flat action list.

use anyhow::{anyhow, bail, Context, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Walk,
    Cannon,
}

#[derive(Clone, Copy, Debug)]
pub struct Ctx {
    pub slot: u32,
    pub method: Method,
    pub bees: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cond {
    Walk,
    Cannon,
    Bees(String, u32),
    Slot(u32),
    And(Box<Cond>, Box<Cond>),
    Or(Box<Cond>, Box<Cond>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Ramp,
    Cannon,
    Walk { tiles: String, keys: Vec<String> },
    Held(f64),
    Down(String),
    Up(String),
    Tap(String, u32),
    Sleep(u64),
    KeyDelay(u64),
    If { branches: Vec<(Cond, Vec<Stmt>)>, otherwise: Vec<Stmt> },
    Repeat(u32, Vec<Stmt>),
    Switch { cases: Vec<(Vec<u32>, Vec<Stmt>)>, default: Vec<Stmt> },
    Jump(Vec<Stmt>),
    Todo(String),
}

/// What an agent actually executes, after conditions and expressions are resolved.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Ramp,
    Cannon,
    Walk { tiles: f64, keys: Vec<String> },
    Held(f64),
    Down(String),
    Up(String),
    Tap(String, u32),
    Sleep(u64),
    KeyDelay(u64),
    /// Space for 100 ms, the inner actions, then wait until 1.4 s after the jump started.
    Jump(Vec<Action>),
}

const KEYS: [&str; 17] = ["w", "a", "s", "d", "e", "space", "shift", ",", ".", "pgup", "pgdn", "i", "o", "esc", "enter", "r", "1"];

fn check_key(k: &str) -> Result<String> {
    if KEYS.contains(&k) {
        Ok(k.to_string())
    } else {
        bail!("unknown key {k:?}")
    }
}

fn parse_cond(s: &str) -> Result<Cond> {
    let or: Vec<&str> = s.split(" or ").collect();
    if or.len() > 1 {
        let mut it = or.into_iter().map(parse_cond);
        let first = it.next().unwrap()?;
        return it.try_fold(first, |a, b| Ok(Cond::Or(Box::new(a), Box::new(b?))));
    }
    let and: Vec<&str> = s.split(" and ").collect();
    if and.len() > 1 {
        let mut it = and.into_iter().map(parse_cond);
        let first = it.next().unwrap()?;
        return it.try_fold(first, |a, b| Ok(Cond::And(Box::new(a), Box::new(b?))));
    }
    let a = s.trim();
    match a {
        "walk" => return Ok(Cond::Walk),
        "cannon" => return Ok(Cond::Cannon),
        _ => {}
    }
    if let Some(rest) = a.strip_prefix("slot=") {
        return Ok(Cond::Slot(rest.parse()?));
    }
    if let Some(rest) = a.strip_prefix("bees") {
        for op in ["<=", ">=", "<", ">", "="] {
            if let Some(n) = rest.strip_prefix(op) {
                return Ok(Cond::Bees(op.into(), n.parse()?));
            }
        }
    }
    bail!("unknown condition {a:?}")
}

impl Cond {
    pub fn eval(&self, c: &Ctx) -> bool {
        match self {
            Cond::Walk => c.method == Method::Walk,
            Cond::Cannon => c.method == Method::Cannon,
            Cond::Slot(n) => c.slot == *n,
            Cond::Bees(op, n) => match op.as_str() {
                "<" => c.bees < *n,
                "<=" => c.bees <= *n,
                ">" => c.bees > *n,
                ">=" => c.bees >= *n,
                _ => c.bees == *n,
            },
            Cond::And(a, b) => a.eval(c) && b.eval(c),
            Cond::Or(a, b) => a.eval(c) || b.eval(c),
        }
    }
}

enum Frame {
    If { branches: Vec<(Cond, Vec<Stmt>)>, otherwise: Option<Vec<Stmt>> },
    Repeat(u32, Vec<Stmt>),
    Switch { cases: Vec<(Vec<u32>, Vec<Stmt>)>, default: Option<Vec<Stmt>> },
    Jump(Vec<Stmt>),
}

impl Frame {
    fn body(&mut self) -> Result<&mut Vec<Stmt>> {
        Ok(match self {
            Frame::If { otherwise: Some(b), .. } => b,
            Frame::If { branches, .. } => &mut branches.last_mut().unwrap().1,
            Frame::Repeat(_, b) | Frame::Jump(b) => b,
            Frame::Switch { default: Some(b), .. } => b,
            Frame::Switch { cases, .. } => &mut cases.last_mut().ok_or_else(|| anyhow!("statement before the first case"))?.1,
        })
    }
}

pub fn parse(src: &str) -> Result<Vec<Stmt>> {
    let mut top: Vec<Stmt> = vec![];
    let mut stack: Vec<Frame> = vec![];
    for (no, raw) in src.lines().enumerate() {
        let line = match raw.find(" #") {
            Some(i) if !raw.trim_start().starts_with("todo") => &raw[..i],
            _ => raw,
        }
        .trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let res = (|| -> Result<()> {
            let (word, rest) = line.split_once(' ').map(|(a, b)| (a, b.trim())).unwrap_or((line, ""));
            let simple = match word {
                "if" => {
                    stack.push(Frame::If { branches: vec![(parse_cond(rest)?, vec![])], otherwise: None });
                    return Ok(());
                }
                "elif" => {
                    match stack.last_mut() {
                        Some(Frame::If { branches, otherwise: None }) => branches.push((parse_cond(rest)?, vec![])),
                        _ => bail!("elif without if"),
                    }
                    return Ok(());
                }
                "else" => {
                    match stack.last_mut() {
                        Some(Frame::If { otherwise: o @ None, .. }) => *o = Some(vec![]),
                        _ => bail!("else without if"),
                    }
                    return Ok(());
                }
                "repeat" => {
                    stack.push(Frame::Repeat(rest.parse()?, vec![]));
                    return Ok(());
                }
                "switch" => {
                    if rest != "slot" {
                        bail!("only `switch slot` is supported");
                    }
                    stack.push(Frame::Switch { cases: vec![], default: None });
                    return Ok(());
                }
                "case" => {
                    let ns = rest.split(',').map(|n| n.trim().parse::<u32>()).collect::<Result<Vec<_>, _>>()?;
                    match stack.last_mut() {
                        Some(Frame::Switch { cases, default: None }) => cases.push((ns, vec![])),
                        _ => bail!("case outside switch"),
                    }
                    return Ok(());
                }
                "default" => {
                    match stack.last_mut() {
                        Some(Frame::Switch { default: d @ None, .. }) => *d = Some(vec![]),
                        _ => bail!("default outside switch"),
                    }
                    return Ok(());
                }
                "jump" => {
                    stack.push(Frame::Jump(vec![]));
                    return Ok(());
                }
                "end" => {
                    let f = stack.pop().ok_or_else(|| anyhow!("end without a block"))?;
                    let st = match f {
                        Frame::If { branches, otherwise } => Stmt::If { branches, otherwise: otherwise.unwrap_or_default() },
                        Frame::Repeat(n, b) => Stmt::Repeat(n, b),
                        Frame::Switch { cases, default } => Stmt::Switch { cases, default: default.unwrap_or_default() },
                        Frame::Jump(b) => Stmt::Jump(b),
                    };
                    match stack.last_mut() {
                        Some(p) => p.body()?.push(st),
                        None => top.push(st),
                    }
                    return Ok(());
                }
                "ramp" => Stmt::Ramp,
                "cannon" => Stmt::Cannon,
                "walk" => {
                    let (tiles, keys) = rest.split_once(' ').ok_or_else(|| anyhow!("walk TILES KEYS"))?;
                    eval_tiles(tiles, 1)?; // syntax check
                    Stmt::Walk { tiles: tiles.to_string(), keys: keys.split('+').map(check_key).collect::<Result<_>>()? }
                }
                "held" => Stmt::Held(rest.parse()?),
                "down" => Stmt::Down(check_key(rest)?),
                "up" => Stmt::Up(check_key(rest)?),
                "tap" => {
                    let mut p = rest.split_whitespace();
                    let k = check_key(p.next().ok_or_else(|| anyhow!("tap KEY [N]"))?)?;
                    Stmt::Tap(k, p.next().map(|n| n.parse()).transpose()?.unwrap_or(1))
                }
                "sleep" => Stmt::Sleep(rest.parse()?),
                "keydelay" => Stmt::KeyDelay(rest.parse()?),
                "todo" => Stmt::Todo(rest.to_string()),
                other => bail!("unknown statement {other:?}"),
            };
            match stack.last_mut() {
                Some(f) => f.body()?.push(simple),
                None => top.push(simple),
            }
            Ok(())
        })();
        res.with_context(|| format!("line {}: {line}", no + 1))?;
    }
    if !stack.is_empty() {
        bail!("{} block(s) not closed with `end`", stack.len());
    }
    Ok(top)
}

/// Evaluate a tile expression: numbers, `slot`, + - * / and parentheses.
pub fn eval_tiles(expr: &str, slot: u32) -> Result<f64> {
    struct P<'a> {
        s: &'a [u8],
        i: usize,
        slot: f64,
    }
    impl P<'_> {
        fn expr(&mut self) -> Result<f64> {
            let mut v = self.term()?;
            while self.i < self.s.len() && (self.s[self.i] == b'+' || self.s[self.i] == b'-') {
                let op = self.s[self.i];
                self.i += 1;
                let r = self.term()?;
                v = if op == b'+' { v + r } else { v - r };
            }
            Ok(v)
        }
        fn term(&mut self) -> Result<f64> {
            let mut v = self.atom()?;
            while self.i < self.s.len() && (self.s[self.i] == b'*' || self.s[self.i] == b'/') {
                let op = self.s[self.i];
                self.i += 1;
                let r = self.atom()?;
                v = if op == b'*' { v * r } else { v / r };
            }
            Ok(v)
        }
        fn atom(&mut self) -> Result<f64> {
            if self.s[self.i..].starts_with(b"slot") {
                self.i += 4;
                return Ok(self.slot);
            }
            if self.s.get(self.i) == Some(&b'(') {
                self.i += 1;
                let v = self.expr()?;
                if self.s.get(self.i) != Some(&b')') {
                    bail!("missing )");
                }
                self.i += 1;
                return Ok(v);
            }
            let start = self.i;
            while self.i < self.s.len() && (self.s[self.i].is_ascii_digit() || self.s[self.i] == b'.') {
                self.i += 1;
            }
            std::str::from_utf8(&self.s[start..self.i])?.parse::<f64>().map_err(|_| anyhow!("bad number in {:?}", std::str::from_utf8(self.s)))
        }
    }
    let mut p = P { s: expr.as_bytes(), i: 0, slot: slot as f64 };
    let v = p.expr()?;
    if p.i != p.s.len() {
        bail!("trailing text in {expr:?}");
    }
    Ok(v)
}

pub fn expand(stmts: &[Stmt], c: &Ctx) -> Result<Vec<Action>> {
    let mut out = vec![];
    for s in stmts {
        match s {
            Stmt::Ramp => out.push(Action::Ramp),
            Stmt::Cannon => out.push(Action::Cannon),
            Stmt::Walk { tiles, keys } => out.push(Action::Walk { tiles: eval_tiles(tiles, c.slot)?, keys: keys.clone() }),
            Stmt::Held(t) => out.push(Action::Held(*t)),
            Stmt::Down(k) => out.push(Action::Down(k.clone())),
            Stmt::Up(k) => out.push(Action::Up(k.clone())),
            Stmt::Tap(k, n) => out.push(Action::Tap(k.clone(), *n)),
            Stmt::Sleep(ms) => out.push(Action::Sleep(*ms)),
            Stmt::KeyDelay(ms) => out.push(Action::KeyDelay(*ms)),
            Stmt::If { branches, otherwise } => {
                let chosen = branches.iter().find(|(cond, _)| cond.eval(c)).map(|(_, b)| b).unwrap_or(otherwise);
                out.extend(expand(chosen, c)?);
            }
            Stmt::Repeat(n, body) => {
                for _ in 0..*n {
                    out.extend(expand(body, c)?);
                }
            }
            Stmt::Switch { cases, default } => {
                let chosen = cases.iter().find(|(ns, _)| ns.contains(&c.slot)).map(|(_, b)| b).unwrap_or(default);
                out.extend(expand(chosen, c)?);
            }
            Stmt::Jump(body) => out.push(Action::Jump(expand(body, c)?)),
            Stmt::Todo(t) => bail!("path still has an unconverted line: {t}"),
        }
    }
    Ok(out)
}

/// A way home made from a go-to-field path: the same legs in reverse order with every direction
/// swapped, ending on the line of the hive pads near the ramp. That is where Natro's own return
/// paths end, ready for the slide along the row that finds our hive.
/// The route is known to be walkable because the way out just walked it.
///
/// The last leg stops 1.5 tiles short of the hive wall: the way out starts in the corner between
/// hive 1 and the ramp, and a character pushed into that corner gets stuck there (Natro's paths
/// carry the same warning, "after 2024-01-12 BSS update"; ours stuck 2 times in 6 before this).
///
/// Only plain walking can be undone: `None` when the path jumps, fires a cannon or holds keys.
pub fn reverse(actions: &[Action]) -> Option<Vec<Action>> {
    let flip = |k: &String| -> String {
        match k.as_str() {
            "w" => "s",
            "s" => "w",
            "a" => "d",
            "d" => "a",
            other => other,
        }
        .to_string()
    };
    let mut out = vec![];
    for a in actions.iter().rev() {
        match a {
            Action::Walk { tiles, keys } => out.push(Action::Walk { tiles: *tiles, keys: keys.iter().map(flip).collect() }),
            Action::Tap(k, n) if k == "," => out.push(Action::Tap(".".into(), *n)),
            Action::Tap(k, n) if k == "." => out.push(Action::Tap(",".into(), *n)),
            Action::Sleep(ms) => out.push(Action::Sleep(*ms)),
            Action::KeyDelay(_) => {}
            Action::Ramp => {
                const CLEAR: f64 = 1.5;
                if let Some(Action::Walk { tiles, keys }) = out.last_mut() {
                    if keys.iter().any(|k| k == "w") {
                        // a diagonal covers 1/sqrt(2) tiles towards the wall per tile walked
                        let cut = if keys.len() > 1 { CLEAR * std::f64::consts::SQRT_2 } else { CLEAR };
                        if *tiles > cut + 1.0 {
                            *tiles -= cut;
                        }
                    }
                }
                out.push(Action::Walk { tiles: 2.7, keys: vec!["s".into()] });
            }
            _ => return None,
        }
    }
    Some(out)
}

/// Rough duration at a base move speed (studs/s), ignoring ramp/cannon routines and haste.
pub fn estimate_secs(actions: &[Action], speed: f64) -> f64 {
    actions
        .iter()
        .map(|a| match a {
            Action::Walk { tiles, .. } | Action::Held(tiles) => tiles * 4.0 / speed,
            Action::Sleep(ms) => *ms as f64 / 1000.0,
            Action::Tap(_, n) => 0.06 * *n as f64,
            Action::Jump(inner) => estimate_secs(inner, speed).max(1.4),
            _ => 0.0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles() {
        assert_eq!(eval_tiles("9", 1).unwrap(), 9.0);
        assert!((eval_tiles("9.2*(7-slot)+10", 4).unwrap() - 37.6).abs() < 1e-9);
    }

    #[test]
    fn sample() {
        let src = "ramp\nif bees<25 or walk\n  walk 31 w\n  switch slot\n    case 3\n      walk 2.7 s\n    default\n      walk 1.5 s\n  end\nelse\n  tap . 2\nend\njump\n  walk 5 w\nend\n";
        let p = parse(src).unwrap();
        let a = expand(&p, &Ctx { slot: 3, method: Method::Cannon, bees: 10 }).unwrap();
        assert_eq!(a[0], Action::Ramp);
        assert_eq!(a[1], Action::Walk { tiles: 31.0, keys: vec!["w".into()] });
        assert_eq!(a[2], Action::Walk { tiles: 2.7, keys: vec!["s".into()] });
        let b = expand(&p, &Ctx { slot: 5, method: Method::Cannon, bees: 40 }).unwrap();
        assert_eq!(b[1], Action::Tap(".".into(), 2));
    }

    #[test]
    fn reversing() {
        let w = |t: f64, k: &[&str]| Action::Walk { tiles: t, keys: k.iter().map(|s| s.to_string()).collect() };
        // gtf-dandelion
        let out = vec![Action::Ramp, w(39.0, &["s", "a"]), w(14.0, &["a"]), Action::Tap(",".into(), 2)];
        let back = reverse(&out).unwrap();
        let diag = 39.0 - 1.5 * std::f64::consts::SQRT_2;
        assert_eq!(back, vec![Action::Tap(".".into(), 2), w(14.0, &["d"]), w(diag, &["w", "d"]), w(2.7, &["s"])]);
        assert!(reverse(&[Action::Ramp, Action::Cannon]).is_none());
        assert!(reverse(&[Action::Jump(vec![])]).is_none());
    }

    /// Every converted Natro path must parse and expand for every slot and method.
    #[test]
    fn all_natro_paths() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../paths/natro");
        let mut n = 0;
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            let src = std::fs::read_to_string(&p).unwrap();
            let stmts = parse(&src).unwrap_or_else(|e| panic!("{}: {e:#}", p.display()));
            for slot in 1..=6 {
                for method in [Method::Walk, Method::Cannon] {
                    for bees in [10, 30] {
                        expand(&stmts, &Ctx { slot, method, bees }).unwrap_or_else(|e| panic!("{}: {e:#}", p.display()));
                    }
                }
            }
            n += 1;
        }
        assert_eq!(n, 91);
    }
}
