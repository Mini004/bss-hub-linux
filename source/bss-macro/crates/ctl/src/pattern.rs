//! Natro Macro's gather patterns (`patterns/*.ahk`, GPL-3.0, Natro Team), run as written.
//!
//! A small interpreter for the part of AutoHotkey v2 the pattern files use: `name := expr`,
//! `loop expr { }`, `if (expr) { } [else { }]`, `send "{" Key " down}{" Key " up}"`,
//! `Walk(tiles[, max])`, `Sleep ms`, `HyperSleep(ms)` and `; comments`. Expressions: numbers,
//! variables, `+ - * / // **`, comparisons, `&& || !` (and/or/not), and sqrt, round, abs, floor,
//! ceil, mod, min, max. `A_Index` is the innermost loop's count, as in AutoHotkey.
//! Natro hands a pattern `size`, `reps` and `facingcorner` plus the key names (`nm_gather`,
//! `nm_KeyVars`); the TC/AFC keys follow the invert settings (`nm_GoGather`).
//! One pass expands to a list of steps; nothing in a pattern reads the screen.

use anyhow::{anyhow, bail, Context, Result};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Down(String),
    Up(String),
    /// Natro's `Walk(n)`: with the keys already down, cover n tiles at the live move speed
    Walk(f64),
    Sleep(u64),
}

/// Natro's pattern files, as named there.
pub const NAMES: [&str; 12] = [
    "Auryn", "CornerXSnake", "Diamonds", "e_lol", "Fork", "Lines", "Slimline", "Snake", "Squares", "Stationary", "SuperCat", "XSnake",
];

/// Natro's file name for a pattern name in any case.
pub fn canonical(name: &str) -> Option<&'static str> {
    NAMES.iter().copied().find(|n| n.eq_ignore_ascii_case(name))
}

pub fn dir() -> PathBuf {
    std::env::var_os("BSS_PATTERNS").map(PathBuf::from).unwrap_or_else(|| "/usr/local/share/bss/patterns".into())
}

pub fn load(name: &str) -> Result<String> {
    let n = canonical(name).ok_or_else(|| anyhow!("unknown pattern {name}"))?;
    let p = dir().join(format!("{n}.ahk"));
    std::fs::read_to_string(&p).with_context(|| format!("reading {}", p.display()))
}

pub struct Params {
    pub size: f64,
    pub reps: u32,
    pub facingcorner: bool,
    pub invert_fb: bool,
    pub invert_lr: bool,
}

/// One pass of a pattern.
pub fn expand(src: &str, p: &Params) -> Result<Vec<Step>> {
    // Natro's files start with a UTF-8 byte-order mark
    let lines: Vec<String> = src.trim_start_matches('\u{feff}').lines().map(strip_comment).collect();
    let mut i = 0;
    let body = parse_block(&lines, &mut i, false)?;
    let mut keys = HashMap::new();
    let (tcfb, afcfb) = if p.invert_fb { ("s", "w") } else { ("w", "s") };
    let (tclr, afclr) = if p.invert_lr { ("d", "a") } else { ("a", "d") };
    for (k, v) in [
        ("TCFBKey", tcfb), ("AFCFBKey", afcfb), ("TCLRKey", tclr), ("AFCLRKey", afclr),
        ("FwdKey", "w"), ("BackKey", "s"), ("LeftKey", "a"), ("RightKey", "d"),
        ("RotLeft", ","), ("RotRight", "."), ("RotUp", "pageup"), ("RotDown", "pagedown"), ("ZoomIn", "i"), ("ZoomOut", "o"),
        ("SC_E", "e"), ("SC_Space", "space"), ("SC_LShift", "shift"), ("SC_1", "1"),
    ] {
        keys.insert(k.to_ascii_lowercase(), v.to_string());
    }
    let mut env = Env { nums: HashMap::new(), keys, index: vec![], out: vec![] };
    env.nums.insert("size".into(), p.size);
    env.nums.insert("reps".into(), p.reps as f64);
    env.nums.insert("facingcorner".into(), if p.facingcorner { 1.0 } else { 0.0 });
    env.run(&body)?;
    Ok(env.out)
}

/// Net (right, forward) tiles a list of steps walks, from the keys held during each walk
/// (diagonals at full speed along the diagonal). Walls in the game can stop a pattern short;
/// this is the open-field figure.
pub fn net(steps: &[Step]) -> (f64, f64) {
    let mut held: Vec<&str> = vec![];
    let (mut x, mut y) = (0.0, 0.0);
    for s in steps {
        match s {
            Step::Down(k) => held.push(k),
            Step::Up(k) => held.retain(|h| h != k),
            Step::Walk(t) => {
                let (mut dx, mut dy) = (0.0f64, 0.0f64);
                for k in &held {
                    match *k {
                        "w" => dy += 1.0,
                        "s" => dy -= 1.0,
                        "a" => dx -= 1.0,
                        "d" => dx += 1.0,
                        _ => {}
                    }
                }
                let l = (dx * dx + dy * dy).sqrt();
                if l > 0.0 {
                    x += dx / l * t;
                    y += dy / l * t;
                }
            }
            Step::Sleep(_) => {}
        }
    }
    (x, y)
}

// ------------------------------------------------------------------ parsing

#[derive(Debug, Clone)]
enum Stmt {
    Assign(String, Expr),
    Loop(Expr, Vec<Stmt>),
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    Send(Vec<Part>),
    Walk(Expr),
    Sleep(Expr),
}

#[derive(Debug, Clone)]
enum Part {
    Lit(String),
    Var(String),
}

/// Drop a `;` comment: AutoHotkey needs whitespace (or the line start) before it; never inside "".
fn strip_comment(line: &str) -> String {
    let mut in_str = false;
    let mut prev_space = true;
    for (i, c) in line.char_indices() {
        match c {
            '"' => in_str = !in_str,
            ';' if !in_str && prev_space => return line[..i].trim().to_string(),
            _ => {}
        }
        prev_space = c.is_whitespace();
    }
    line.trim().to_string()
}

/// Statements up to the closing `}` (or the end of the file at the top level).
fn parse_block(lines: &[String], i: &mut usize, nested: bool) -> Result<Vec<Stmt>> {
    let mut out = vec![];
    while *i < lines.len() {
        let line = lines[*i].clone();
        let ln = *i + 1;
        *i += 1;
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if t == "}" {
            if nested {
                return Ok(out);
            }
            bail!("line {ln}: }} without a block");
        }
        out.push(parse_stmt(t, lines, i).with_context(|| format!("line {ln}: {t}"))?);
    }
    if nested {
        bail!("a block is not closed");
    }
    Ok(out)
}

/// The body after a `loop`/`if` head: `{` on the same line or alone on the next one.
fn parse_body(head_rest: &str, lines: &[String], i: &mut usize) -> Result<(String, Vec<Stmt>)> {
    let r = head_rest.trim();
    let cond = if let Some(c) = r.strip_suffix('{') {
        c.trim().to_string()
    } else {
        while *i < lines.len() && lines[*i].trim().is_empty() {
            *i += 1;
        }
        if *i < lines.len() && lines[*i].trim() == "{" {
            *i += 1;
            r.to_string()
        } else {
            bail!("a block without {{ }} (not used by Natro's patterns)");
        }
    };
    Ok((cond, parse_block(lines, i, true)?))
}

fn word(t: &str, w: &str) -> Option<String> {
    let (head, rest) = (t.get(..w.len())?, t.get(w.len()..)?);
    if head.eq_ignore_ascii_case(w) && rest.starts_with(|c: char| c.is_whitespace() || c == '(' || c == '"' || c == '{') {
        Some(rest.to_string())
    } else {
        None
    }
}

fn parse_stmt(t: &str, lines: &[String], i: &mut usize) -> Result<Stmt> {
    if let Some(rest) = word(t, "loop") {
        let (count, body) = parse_body(&rest, lines, i)?;
        return Ok(Stmt::Loop(parse_expr(&count)?, body));
    }
    if let Some(rest) = word(t, "if") {
        let (cond, body) = parse_body(&rest, lines, i)?;
        // an `else` right after the block, on the closing line's follow-up
        let mut other = vec![];
        let mut j = *i;
        while j < lines.len() && lines[j].trim().is_empty() {
            j += 1;
        }
        if j < lines.len() {
            if let Some(rest) = word(lines[j].trim(), "else") {
                *i = j + 1;
                let r = rest.trim();
                if let Some(r) = word(r, "if") {
                    other.push(parse_stmt(&format!("if {r}"), lines, i)?);
                } else {
                    let (_, b) = parse_body(r, lines, i)?;
                    other = b;
                }
            }
        }
        return Ok(Stmt::If(parse_expr(&cond)?, body, other));
    }
    if let Some(rest) = word(t, "send") {
        return Ok(Stmt::Send(parse_send(&rest)?));
    }
    if let Some(rest) = word(t, "sleep") {
        let r = rest.trim().trim_start_matches('(').trim_end_matches(')');
        return Ok(Stmt::Sleep(parse_expr(r)?));
    }
    if let Some(rest) = word(t, "hypersleep") {
        let r = rest.trim().trim_start_matches('(').trim_end_matches(')');
        return Ok(Stmt::Sleep(parse_expr(r)?));
    }
    if let Some(rest) = word(t, "walk") {
        // Walk(n) or Walk(n, max): the second argument (a cap in Natro's Walk.ahk) is not needed here
        let inner = rest.trim().strip_prefix('(').and_then(|s| s.strip_suffix(')')).ok_or_else(|| anyhow!("Walk(...) expected"))?;
        let first = split_top_comma(inner).into_iter().next().unwrap_or_default();
        return Ok(Stmt::Walk(parse_expr(&first)?));
    }
    if let Some((name, expr)) = t.split_once(":=") {
        let name = name.trim();
        if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Ok(Stmt::Assign(name.to_ascii_lowercase(), parse_expr(expr)?));
        }
    }
    bail!("not something Natro's patterns do")
}

fn split_top_comma(s: &str) -> Vec<String> {
    let (mut depth, mut cur, mut out) = (0, String::new(), vec![]);
    for c in s.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    out.push(cur);
    out
}

/// `"{" TCLRKey " up}{" TCFBKey " down}"`: string literals and variables, joined.
fn parse_send(s: &str) -> Result<Vec<Part>> {
    let mut parts = vec![];
    let mut it = s.trim().chars().peekable();
    while let Some(&c) = it.peek() {
        if c.is_whitespace() {
            it.next();
        } else if c == '"' {
            it.next();
            let mut lit = String::new();
            loop {
                match it.next() {
                    Some('"') => break,
                    Some(ch) => lit.push(ch),
                    None => bail!("unclosed string"),
                }
            }
            parts.push(Part::Lit(lit));
        } else if c.is_ascii_alphanumeric() || c == '_' {
            let mut id = String::new();
            while let Some(&ch) = it.peek() {
                if ch.is_ascii_alphanumeric() || ch == '_' {
                    id.push(ch);
                    it.next();
                } else {
                    break;
                }
            }
            parts.push(Part::Var(id.to_ascii_lowercase()));
        } else {
            bail!("unexpected {c:?} in send");
        }
    }
    Ok(parts)
}

// ------------------------------------------------------------------ expressions

#[derive(Debug, Clone)]
enum Expr {
    Num(f64),
    Var(String),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    Bin(String, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

fn tokens(s: &str) -> Result<Vec<String>> {
    let cs: Vec<char> = s.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || (c == '.' && cs.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let st = i;
            while i < cs.len() && (cs[i].is_ascii_digit() || cs[i] == '.') {
                i += 1;
            }
            out.push(cs[st..i].iter().collect());
        } else if c.is_ascii_alphabetic() || c == '_' {
            let st = i;
            while i < cs.len() && (cs[i].is_ascii_alphanumeric() || cs[i] == '_') {
                i += 1;
            }
            out.push(cs[st..i].iter().collect());
        } else {
            let two: String = cs[i..(i + 2).min(cs.len())].iter().collect();
            if ["**", "//", "&&", "||", "<=", ">=", "!=", "==", "<>"].contains(&two.as_str()) {
                out.push(two);
                i += 2;
            } else if "+-*/()<>=!,".contains(c) {
                out.push(c.to_string());
                i += 1;
            } else {
                bail!("unexpected {c:?} in an expression");
            }
        }
    }
    Ok(out)
}

fn parse_expr(s: &str) -> Result<Expr> {
    let t = tokens(s)?;
    let mut p = 0;
    let e = or_expr(&t, &mut p)?;
    if p != t.len() {
        bail!("cannot read the expression {s:?}");
    }
    Ok(e)
}

fn peek<'a>(t: &'a [String], p: usize) -> &'a str {
    t.get(p).map(String::as_str).unwrap_or("")
}

fn or_expr(t: &[String], p: &mut usize) -> Result<Expr> {
    let mut l = and_expr(t, p)?;
    while peek(t, *p) == "||" || peek(t, *p).eq_ignore_ascii_case("or") {
        *p += 1;
        l = Expr::Bin("||".into(), Box::new(l), Box::new(and_expr(t, p)?));
    }
    Ok(l)
}

fn and_expr(t: &[String], p: &mut usize) -> Result<Expr> {
    let mut l = not_expr(t, p)?;
    while peek(t, *p) == "&&" || peek(t, *p).eq_ignore_ascii_case("and") {
        *p += 1;
        l = Expr::Bin("&&".into(), Box::new(l), Box::new(not_expr(t, p)?));
    }
    Ok(l)
}

fn not_expr(t: &[String], p: &mut usize) -> Result<Expr> {
    if peek(t, *p) == "!" || peek(t, *p).eq_ignore_ascii_case("not") {
        *p += 1;
        return Ok(Expr::Not(Box::new(not_expr(t, p)?)));
    }
    cmp_expr(t, p)
}

fn cmp_expr(t: &[String], p: &mut usize) -> Result<Expr> {
    let l = add_expr(t, p)?;
    let op = peek(t, *p).to_string();
    if ["=", "==", "!=", "<>", "<", "<=", ">", ">="].contains(&op.as_str()) {
        *p += 1;
        return Ok(Expr::Bin(op, Box::new(l), Box::new(add_expr(t, p)?)));
    }
    Ok(l)
}

fn add_expr(t: &[String], p: &mut usize) -> Result<Expr> {
    let mut l = mul_expr(t, p)?;
    while matches!(peek(t, *p), "+" | "-") {
        let op = peek(t, *p).to_string();
        *p += 1;
        l = Expr::Bin(op, Box::new(l), Box::new(mul_expr(t, p)?));
    }
    Ok(l)
}

fn mul_expr(t: &[String], p: &mut usize) -> Result<Expr> {
    let mut l = unary(t, p)?;
    while matches!(peek(t, *p), "*" | "/" | "//") {
        let op = peek(t, *p).to_string();
        *p += 1;
        l = Expr::Bin(op, Box::new(l), Box::new(unary(t, p)?));
    }
    Ok(l)
}

fn unary(t: &[String], p: &mut usize) -> Result<Expr> {
    match peek(t, *p) {
        "-" => {
            *p += 1;
            Ok(Expr::Neg(Box::new(unary(t, p)?)))
        }
        "+" => {
            *p += 1;
            unary(t, p)
        }
        _ => pow(t, p),
    }
}

fn pow(t: &[String], p: &mut usize) -> Result<Expr> {
    let base = primary(t, p)?;
    if peek(t, *p) == "**" {
        *p += 1;
        return Ok(Expr::Bin("**".into(), Box::new(base), Box::new(unary(t, p)?)));
    }
    Ok(base)
}

fn primary(t: &[String], p: &mut usize) -> Result<Expr> {
    let tok = peek(t, *p).to_string();
    *p += 1;
    if tok == "(" {
        let e = or_expr(t, p)?;
        if peek(t, *p) != ")" {
            bail!("missing )");
        }
        *p += 1;
        return Ok(e);
    }
    if let Ok(v) = tok.parse::<f64>() {
        return Ok(Expr::Num(v));
    }
    if tok.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
        if peek(t, *p) == "(" {
            *p += 1;
            let mut args = vec![];
            if peek(t, *p) != ")" {
                loop {
                    args.push(or_expr(t, p)?);
                    if peek(t, *p) == "," {
                        *p += 1;
                    } else {
                        break;
                    }
                }
            }
            if peek(t, *p) != ")" {
                bail!("missing ) after {tok}(");
            }
            *p += 1;
            return Ok(Expr::Call(tok.to_ascii_lowercase(), args));
        }
        return Ok(Expr::Var(tok.to_ascii_lowercase()));
    }
    bail!("unexpected {tok:?}")
}

// ------------------------------------------------------------------ running

struct Env {
    nums: HashMap<String, f64>,
    keys: HashMap<String, String>,
    /// A_Index of each open loop, innermost last
    index: Vec<f64>,
    out: Vec<Step>,
}

impl Env {
    fn eval(&self, e: &Expr) -> Result<f64> {
        let b = |v: bool| if v { 1.0 } else { 0.0 };
        Ok(match e {
            Expr::Num(v) => *v,
            Expr::Var(n) if n == "a_index" => *self.index.last().ok_or_else(|| anyhow!("A_Index outside a loop"))?,
            Expr::Var(n) => *self.nums.get(n).ok_or_else(|| anyhow!("unknown variable {n}"))?,
            Expr::Neg(x) => -self.eval(x)?,
            Expr::Not(x) => b(self.eval(x)? == 0.0),
            Expr::Bin(op, l, r) => {
                let (a, c) = (self.eval(l)?, self.eval(r)?);
                match op.as_str() {
                    "+" => a + c,
                    "-" => a - c,
                    "*" => a * c,
                    "/" => a / c,
                    "//" => (a / c).floor(),
                    "**" => a.powf(c),
                    "=" | "==" => b(a == c),
                    "!=" | "<>" => b(a != c),
                    "<" => b(a < c),
                    "<=" => b(a <= c),
                    ">" => b(a > c),
                    ">=" => b(a >= c),
                    "&&" => b(a != 0.0 && c != 0.0),
                    "||" => b(a != 0.0 || c != 0.0),
                    _ => bail!("operator {op}"),
                }
            }
            Expr::Call(f, args) => {
                let v: Vec<f64> = args.iter().map(|a| self.eval(a)).collect::<Result<_>>()?;
                let one = || v.first().copied().ok_or_else(|| anyhow!("{f}() needs an argument"));
                match f.as_str() {
                    "sqrt" => one()?.sqrt(),
                    "abs" => one()?.abs(),
                    "floor" => one()?.floor(),
                    "ceil" => one()?.ceil(),
                    "round" => {
                        let d = v.get(1).copied().unwrap_or(0.0);
                        let m = 10f64.powf(d);
                        (one()? * m).round() / m
                    }
                    "mod" => one()? % v.get(1).copied().ok_or_else(|| anyhow!("mod() needs two arguments"))?,
                    "min" => v.iter().copied().fold(f64::INFINITY, f64::min),
                    "max" => v.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                    _ => bail!("function {f}() is not used by Natro's patterns"),
                }
            }
        })
    }

    fn run(&mut self, body: &[Stmt]) -> Result<()> {
        for s in body {
            match s {
                Stmt::Assign(n, e) => {
                    let v = self.eval(e)?;
                    self.nums.insert(n.clone(), v);
                }
                Stmt::Loop(n, b) => {
                    let count = self.eval(n)?.max(0.0) as u64;
                    if count > 10_000 {
                        bail!("a loop of {count}");
                    }
                    for k in 1..=count {
                        self.index.push(k as f64);
                        let r = self.run(b);
                        self.index.pop();
                        r?;
                    }
                }
                Stmt::If(c, yes, no) => {
                    if self.eval(c)? != 0.0 {
                        self.run(yes)?;
                    } else {
                        self.run(no)?;
                    }
                }
                Stmt::Walk(e) => {
                    let t = self.eval(e)?;
                    self.out.push(Step::Walk(t.max(0.0)));
                }
                Stmt::Sleep(e) => {
                    let ms = self.eval(e)?;
                    self.out.push(Step::Sleep(ms.max(0.0) as u64));
                }
                Stmt::Send(parts) => {
                    let mut text = String::new();
                    for p in parts {
                        match p {
                            Part::Lit(s) => text.push_str(s),
                            Part::Var(v) => text.push_str(self.keys.get(v).ok_or_else(|| anyhow!("unknown key variable {v}"))?),
                        }
                    }
                    self.send(&text)?;
                }
            }
        }
        Ok(())
    }

    /// `{w down}{a up}{space}{, 4}` -> steps
    fn send(&mut self, text: &str) -> Result<()> {
        let mut rest = text;
        while let Some(st) = rest.find('{') {
            let en = rest[st..].find('}').ok_or_else(|| anyhow!("unclosed {{ in send"))? + st;
            let inner = rest[st + 1..en].trim();
            rest = &rest[en + 1..];
            let mut w = inner.split_whitespace();
            let key = key_name(w.next().ok_or_else(|| anyhow!("empty {{}} in send"))?);
            match w.next().map(|s| s.to_ascii_lowercase()) {
                Some(d) if d == "down" => self.out.push(Step::Down(key)),
                Some(u) if u == "up" => self.out.push(Step::Up(key)),
                Some(n) => {
                    let n: u32 = n.parse().map_err(|_| anyhow!("{{{inner}}} in send"))?;
                    for _ in 0..n {
                        self.out.push(Step::Down(key.clone()));
                        self.out.push(Step::Up(key.clone()));
                    }
                }
                None => {
                    self.out.push(Step::Down(key.clone()));
                    self.out.push(Step::Up(key));
                }
            }
        }
        Ok(())
    }
}

/// AutoHotkey key names to ours (the key variables already hold ours).
fn key_name(k: &str) -> String {
    match k.to_ascii_lowercase().as_str() {
        "lshift" => "shift".into(),
        "pgup" => "pageup".into(),
        "pgdn" => "pagedown".into(),
        other => other.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn natro(name: &str) -> String {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patterns/natro").join(format!("{name}.ahk"));
        std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
    }

    fn params(size: f64, reps: u32) -> Params {
        Params { size, reps, facingcorner: false, invert_fb: false, invert_lr: false }
    }

    #[test]
    fn every_natro_pattern_expands() {
        for n in NAMES {
            for fc in [false, true] {
                let p = Params { facingcorner: fc, ..params(1.0, 3) };
                let s = expand(&natro(n), &p).unwrap_or_else(|e| panic!("{n}: {e:#}"));
                assert!(!s.is_empty(), "{n}");
                // every key that goes down comes up again within the pass
                let mut held: Vec<&String> = vec![];
                for st in &s {
                    match st {
                        Step::Down(k) => held.push(k),
                        Step::Up(k) => held.retain(|h| *h != k),
                        _ => {}
                    }
                }
                assert!(held.is_empty(), "{n} leaves {held:?} held");
            }
        }
    }

    #[test]
    fn squares_as_before() {
        // Squares.ahk: Walk(5 * size + A_Index) on four sides, per rep
        let s = expand(&natro("Squares"), &params(0.5, 3)).unwrap();
        let walks: Vec<f64> = s.iter().filter_map(|x| if let Step::Walk(t) = x { Some(*t) } else { None }).collect();
        assert_eq!(walks, vec![3.5, 3.5, 3.5, 3.5, 4.5, 4.5, 4.5, 4.5, 5.5, 5.5, 5.5, 5.5]);
        assert_eq!(s[0], Step::Down("w".into()));
        let (x, y) = net(&s);
        assert!(x.abs() < 1e-9 && y.abs() < 1e-9);
    }

    #[test]
    fn closed_and_open_patterns() {
        for n in ["Squares", "Lines", "Snake", "Diamonds"] {
            let (x, y) = net(&expand(&natro(n), &params(1.0, 3)).unwrap());
            assert!(x.abs() < 1e-6 && y.abs() < 1e-6, "{n} ends at ({x:.2}, {y:.2})");
        }
        // CornerXSnake leans on the field's corner: in open ground it does not come back
        let (x, y) = net(&expand(&natro("CornerXSnake"), &params(1.0, 3)).unwrap());
        assert!((x.abs() + y.abs()) > 5.0, "({x}, {y})");
    }

    #[test]
    fn invert_swaps_tc_keys() {
        let p = Params { invert_lr: true, ..params(1.0, 1) };
        let s = expand(&natro("Snake"), &p).unwrap();
        assert_eq!(s[0], Step::Down("d".into()));
    }

    #[test]
    fn comments_and_expressions() {
        assert_eq!(strip_comment("spacingDelay:=274 ;183"), "spacingDelay:=274");
        let s = expand("x := (40-0.75*16-0.75*sqrt(2)*4)/6\nloop 2 {\nsend \"{\" FwdKey \" down}\" ; go\nWalk(x * A_Index, 10)\nsend \"{\" FwdKey \" up}\"\n}\nSleep 100", &params(1.0, 1)).unwrap();
        let x = (40.0 - 12.0 - 0.75 * 2f64.sqrt() * 4.0) / 6.0;
        assert_eq!(s[1], Step::Walk(x));
        assert_eq!(s[4], Step::Walk(2.0 * x));
        assert_eq!(*s.last().unwrap(), Step::Sleep(100));
    }
}
