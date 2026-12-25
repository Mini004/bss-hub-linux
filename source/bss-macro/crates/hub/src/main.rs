//! bss-hub: a light viewer for every alt.
//!   GET  /                       the page: one live thumbnail per alt; a click opens its viewer
//!   GET  /api/instances          status JSON (client running, its memory, the host)
//!   POST /api/instances/{n}/{v}  join | stop | restart | revo (restart its macro) and the dev-mode
//!                                console's verbs (ACTIONS) via `bss-ctl`
//!                                (needs header `X-BSS: 1`, so other websites can't trigger it)
//!   POST /api/admin/{v}          update | uninstall | status | stats | close via `hub-admin` (needs `X-BSS: 1`)
//!   GET|POST /api/instances/{n}/server-link   the alt's private server link, write-only
//!   POST /api/instances/{n}/graphics      Roblox graphics level {"level": "0".."10"}, kept across kills
//!   POST /api/instances/{n}/fps           the game's frame limit {"fps": "10".."60"}, no restart
//!   POST /api/instances/{n}/label         the alt's name on the page {"label": "..."} (dev mode's Rename)
//!   GET  /api/link/{n}           the alt's own link for the Copy link button
//!                                (needs `X-BSS: 1`: another site's page cannot read it)
//!   POST /api/accounts           add an account slot (`account-new`) with the picked macro
//!   GET  /api/macro              which macro new accounts get (`macro-pick status`)
//!   POST /api/macro/{m}          pick it: aurex (downloaded), revo, or revo-bundle (the body is Revo's
//!                                Flatpak, streamed to `macro-pick revo-bundle`; needs `X-BSS: 1`)
//!   GET  /thumb/{n}              live JPEG thumbnail (screencopy via `bssctl thumb`; creates no input devices)
//!   WS   /vnc/{n}                WebSocket <-> wayvnc bridge for noVNC (replaces websockify)
//!   GET  /novnc/...              noVNC from /usr/local/share/bss/novnc
//! Nothing runs in the background: work happens only when the page asks.
//! The macro (farming, settings, planters, quests, Tad) was removed on 2026-12-05 at the user's word
//! (Revolution Macro replaces it); it is in git history.
//! Listens on 127.0.0.1:8090 by default (BSS_HUB_LISTEN). Reach it through http://localhost:8090.

use anyhow::{anyhow, bail, Context, Result};
use axum::body::{Body, Bytes};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::process::Command;
use tokio::sync::Mutex;
use tower_http::services::ServeDir;

const CTL: &str = "/usr/local/lib/bss/bss-ctl";
const PICK: &str = "/usr/local/lib/bss/macro-pick";
const ADMIN: &str = "/usr/local/lib/bss/hub-admin";
/// The card buttons' and the dev-mode console's `bss-ctl` verbs
const ACTIONS: [&str; 10] = ["join", "stop", "restart", "revo", "macro-stop", "log", "roblox-reinstall", "macro-install", "macro-remove", "account-remove"];
/// An uploaded Revo Flatpak's limit, as macro-pick's (Revo 2026-12 is about 50 MB)
const BUNDLE_MAX: usize = 300 * 1024 * 1024;

#[derive(Clone)]
struct Instance {
    n: u32,
    uid: u32,
    runtime: String,
    label: String,
}

struct Thumb {
    jpeg: Bytes,
    at: Instant,
    info: Value,
}

struct App {
    account_add: Mutex<()>,
    macro_pick: Mutex<()>,
    thumbs: Mutex<HashMap<u32, Arc<Mutex<Option<Thumb>>>>>,
}

fn guarded(headers: &HeaderMap) -> bool {
    headers.get("x-bss").map(|v| v.as_bytes()) == Some(b"1".as_slice())
}

/// Every `bssN` user is an instance; its runtime comes from /etc/bss/runtime-N (default sober).
fn discover() -> Vec<Instance> {
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    let mut v: Vec<Instance> = passwd
        .lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split(':').collect();
            let n: u32 = f.first()?.strip_prefix("bss")?.parse().ok()?;
            let uid: u32 = f.get(2)?.parse().ok()?;
            let runtime = std::fs::read_to_string(format!("/etc/bss/runtime-{n}")).map(|s| s.trim().to_string()).unwrap_or_else(|_| "sober".into());
            let label = std::fs::read_to_string(format!("/etc/bss/label-{n}")).map(|s| s.trim().to_string()).unwrap_or_else(|_| format!("Alt {n}"));
            Some(Instance { n, uid, runtime, label })
        })
        .collect();
    v.sort_by_key(|i| i.n);
    v
}

// ------------------------------------------------------------------ host + instance status

fn meminfo() -> (u64, u64) {
    let s = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let get = |k: &str| {
        s.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0) / 1024
    };
    (get("MemTotal:"), get("MemAvailable:"))
}

async fn host() -> Value {
    let (total, avail) = meminfo();
    let load1: f64 = std::fs::read_to_string("/proc/loadavg").ok().and_then(|s| s.split_whitespace().next().and_then(|v| v.parse().ok())).unwrap_or(0.0);
    let gpu = Command::new("nvidia-smi")
        .args(["--query-gpu=utilization.gpu,memory.used,memory.total,temperature.gpu", "--format=csv,noheader,nounits"])
        .output()
        .await
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            let s = String::from_utf8_lossy(&o.stdout).to_string();
            let f: Vec<&str> = s.trim().split(',').map(str::trim).collect();
            (f.len() == 4).then(|| format!("GPU {}% · VRAM {}/{} MiB · {}°C", f[0], f[1], f[2], f[3]))
        });
    json!({"mem_total_mb": total, "mem_avail_mb": avail, "load1": load1, "gpu": gpu})
}

/// Is the Roblox client (Sober/Cordial Flatpak scope) running, and how much memory does it use?
fn client_status(uid: u32) -> (bool, u64) {
    let dir = format!("/sys/fs/cgroup/user.slice/user-{uid}.slice/user@{uid}.service/app.slice");
    let (mut running, mut mem) = (false, 0u64);
    let mut game_unit = None;
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("app-flatpak-") && name.ends_with(".scope") && (name.contains("Sober") || name.contains("Cordial")) {
                running = true;
                if let Ok(m) = std::fs::read_to_string(e.path().join("memory.current")) {
                    mem += m.trim().parse::<u64>().unwrap_or(0);
                }
            } else if name == "game.service" {
                game_unit = Some(e.path());
            }
        }
    }
    // Cordial's .deb (the Hyper-V tester VM) has no Flatpak scope: the client is the game unit itself
    // (bss-ctl / account-new start it as "game"). With a Flatpak the unit only holds the wrapper.
    if !running {
        if let Some(p) = game_unit {
            running = std::fs::read_to_string(p.join("cgroup.procs")).is_ok_and(|s| !s.trim().is_empty());
            mem = std::fs::read_to_string(p.join("memory.current")).ok().and_then(|m| m.trim().parse().ok()).unwrap_or(0);
        }
    }
    (running, mem / (1024 * 1024))
}

async fn port_open(port: u16) -> bool {
    matches!(tokio::time::timeout(Duration::from_millis(300), TcpStream::connect(("127.0.0.1", port))).await, Ok(Ok(_)))
}

async fn list(State(app): State<Arc<App>>) -> Json<Value> {
    let slots = app.thumbs.lock().await.clone();
    let mut out = vec![];
    for inst in &discover() {
        let (client, mem_mb) = client_status(inst.uid);
        let vnc = port_open(5899 + inst.n as u16).await;
        // the alt's macro (aurex-setup marks Aurex alts; else Revo) runs in its own Flatpak scope in the
        // alt's app.slice, like the game's (Aurex's app id is still app.renova.desktop)
        let (macro_name, scope) = if std::path::Path::new(&format!("/etc/bss/aurex-{}", inst.n)).exists() {
            ("Aurex", "app-flatpak-app.renova.")
        } else {
            ("Revo", "app-flatpak-com.revolutionmacro.")
        };
        let revo_running = std::fs::read_dir(format!("/sys/fs/cgroup/user.slice/user-{0}.slice/user@{0}.service/app.slice", inst.uid))
            .is_ok_and(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().starts_with(scope)));
        // try_lock: a thumbnail being taken (up to 10 s) must not hold up the list
        let screen = slots.get(&inst.n).and_then(|s| s.try_lock().ok().and_then(|t| t.as_ref().map(|t| t.info.clone())));
        out.push(json!({
            "n": inst.n, "label": inst.label, "runtime": inst.runtime,
            "session_up": vnc, "client_running": client, "client_mem_mb": mem_mb, "screen": screen,
            // revo-alt1 is on every PC: a Revo alt is one revo-setup marked (x11-N)
            "revo": std::path::Path::new(&format!("/usr/local/sbin/{}-alt{}", macro_name.to_lowercase(), inst.n)).exists()
                && (macro_name == "Aurex" || std::path::Path::new(&format!("/etc/bss/x11-{}", inst.n)).exists()),
            "revo_running": revo_running, "macro": macro_name,
        }));
    }
    let version = std::fs::read_to_string("/usr/local/share/bss/version").map(|s| s.trim().to_string()).ok();
    Json(json!({ "host": host().await, "instances": out, "version": version }))
}

// ------------------------------------------------------------------ thumbnails

async fn fetch_thumb(inst: &Instance) -> Result<(Bytes, Value)> {
    let out = Command::new("sudo").args(["-n", CTL, "thumb", &inst.n.to_string()]).output().await.context("running bssctl thumb")?;
    if !out.status.success() {
        bail!("bssctl thumb: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    let data = out.stdout;
    let nl = data.iter().position(|&b| b == b'\n').ok_or_else(|| anyhow!("no header line"))?;
    let header = std::str::from_utf8(&data[..nl])?;
    let info: Value = serde_json::from_str(header.strip_prefix("BSSTHUMB ").ok_or_else(|| anyhow!("bad header"))?)?;
    let img = image::load_from_memory_with_format(&data[nl + 1..], image::ImageFormat::Pnm)?.to_rgb8();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 72).encode_image(&img)?;
    Ok((Bytes::from(jpeg), info))
}

async fn thumb(State(app): State<Arc<App>>, Path(n): Path<u32>) -> Response {
    let Some(inst) = discover().into_iter().find(|i| i.n == n) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let slot = app.thumbs.lock().await.entry(n).or_default().clone();
    let mut guard = slot.lock().await;
    let fresh = guard.as_ref().is_some_and(|t| t.at.elapsed() < Duration::from_millis(1500));
    if !fresh {
        match fetch_thumb(&inst).await {
            Ok((jpeg, info)) => *guard = Some(Thumb { jpeg, at: Instant::now(), info }),
            Err(e) => {
                if guard.is_none() {
                    return (StatusCode::SERVICE_UNAVAILABLE, e.to_string()).into_response();
                }
            }
        }
    }
    let t = guard.as_ref().unwrap();
    ([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "no-store")], t.jpeg.clone()).into_response()
}

// ------------------------------------------------------------------ actions

async fn add_account(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if !guarded(&headers) {
        return (StatusCode::FORBIDDEN, "missing X-BSS header").into_response();
    }
    let Ok(_guard) = app.account_add.try_lock() else { return (StatusCode::CONFLICT, "An account is already being added").into_response() };
    match Command::new("sudo").args(["-n", "/usr/local/lib/bss/account-new"]).output().await {
        Ok(o) if o.status.success() => Json(serde_json::from_slice::<Value>(&o.stdout).unwrap_or(json!({}))).into_response(),
        Ok(o) => (StatusCode::BAD_REQUEST, String::from_utf8_lossy(&o.stderr).trim().to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// Which macro new accounts get: `macro-pick status` as JSON.
async fn macro_status() -> Response {
    match Command::new("sudo").args(["-n", PICK, "status"]).output().await {
        Ok(o) if o.status.success() => Json(serde_json::from_slice::<Value>(&o.stdout).unwrap_or(json!({}))).into_response(),
        Ok(o) => (StatusCode::INTERNAL_SERVER_ERROR, String::from_utf8_lossy(&o.stderr).trim().to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// The page's macro picker: `macro-pick aurex|revo`, or `revo-bundle SIZE` with the uploaded Flatpak
/// streamed to its stdin (never held whole: the hub's memory limit is 200 MB). SIZE is the upload's
/// Content-Length: macro-pick stores nothing unless exactly that much arrived.
async fn macro_pick(State(app): State<Arc<App>>, Path(name): Path<String>, headers: HeaderMap, body: Body) -> Response {
    if !guarded(&headers) {
        return (StatusCode::FORBIDDEN, "missing X-BSS header").into_response();
    }
    if !["aurex", "revo", "revo-bundle"].contains(&name.as_str()) {
        return (StatusCode::BAD_REQUEST, "macros: aurex, revo, revo-bundle").into_response();
    }
    let size = headers.get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    if name == "revo-bundle" && !(1..=BUNDLE_MAX).contains(&size) {
        return (StatusCode::BAD_REQUEST, "Pick Revolution Macro's Linux Flatpak (up to 300 MB).").into_response();
    }
    let Ok(_guard) = app.macro_pick.try_lock() else { return (StatusCode::CONFLICT, "A macro is already being set up").into_response() };
    let size_arg = size.to_string();
    let args: &[&str] = if name == "revo-bundle" { &["-n", PICK, "revo-bundle", &size_arg] } else { &["-n", PICK, &name] };
    let child = Command::new("sudo").args(args)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    // a broken upload, or one longer than it said, ends here: macro-pick then has the wrong size
    if let (true, Some(mut stdin)) = (name == "revo-bundle", child.stdin.take()) {
        let mut stream = body.into_data_stream();
        let mut total = 0usize;
        while let Some(Ok(chunk)) = stream.next().await {
            total += chunk.len();
            if total > size || stdin.write_all(&chunk).await.is_err() {
                break;
            }
        }
    }
    match child.wait_with_output().await {
        Ok(o) if o.status.success() => (StatusCode::OK, String::from_utf8_lossy(&o.stdout).trim().to_string()).into_response(),
        Ok(o) => (StatusCode::BAD_REQUEST, String::from_utf8_lossy(&o.stderr).trim().to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// The alt's private server link is write-only: GET says only which kind it joins with
/// (`bss-ctl link-status N`), never the link; POST {"link": "..."} hands it to
/// `bss-ctl link-set N` on stdin ("" removes the alt's own link, so the shared one applies).
async fn link_get(Path(n): Path<u32>) -> Response {
    if !discover().iter().any(|i| i.n == n) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match Command::new("sudo").args(["-n", CTL, "link-status", &n.to_string()]).output().await {
        Ok(o) if o.status.success() => (StatusCode::OK, String::from_utf8_lossy(&o.stdout).trim().to_string()).into_response(),
        Ok(o) => (StatusCode::INTERNAL_SERVER_ERROR, String::from_utf8_lossy(&o.stderr).trim().to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn link_set(Path(n): Path<u32>, headers: HeaderMap, Json(body): Json<HashMap<String, Value>>) -> Response {
    if !guarded(&headers) {
        return (StatusCode::FORBIDDEN, "missing X-BSS header").into_response();
    }
    if !discover().iter().any(|i| i.n == n) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let link = body.get("link").and_then(Value::as_str).unwrap_or("").trim();
    ctl_line(&["link-set", &n.to_string()], link).await.into_response()
}

/// The card's Graphics button: Roblox's graphics level, kept across kills (`bss-ctl graphics N`).
async fn graphics_set(Path(n): Path<u32>, headers: HeaderMap, Json(body): Json<HashMap<String, Value>>) -> Response {
    if !guarded(&headers) {
        return (StatusCode::FORBIDDEN, "missing X-BSS header").into_response();
    }
    if !discover().iter().any(|i| i.n == n) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let level = body.get("level").and_then(Value::as_str).unwrap_or("").trim();
    ctl_line(&["graphics", &n.to_string()], level).await.into_response()
}

/// The card's FPS limit button: the game's frame limit, without a restart (`bss-ctl fps N`).
async fn fps_set(Path(n): Path<u32>, headers: HeaderMap, Json(body): Json<HashMap<String, Value>>) -> Response {
    if !guarded(&headers) {
        return (StatusCode::FORBIDDEN, "missing X-BSS header").into_response();
    }
    if !discover().iter().any(|i| i.n == n) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let fps = body.get("fps").and_then(Value::as_str).unwrap_or("").trim();
    ctl_line(&["fps", &n.to_string()], fps).await.into_response()
}

/// Dev mode's Rename: the alt's name on the page (`bss-ctl label N`, /etc/bss/label-N; "" is "Alt N").
async fn label_set(Path(n): Path<u32>, headers: HeaderMap, Json(body): Json<HashMap<String, Value>>) -> Response {
    if !guarded(&headers) {
        return (StatusCode::FORBIDDEN, "missing X-BSS header").into_response();
    }
    if !discover().iter().any(|i| i.n == n) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let label = body.get("label").and_then(Value::as_str).unwrap_or("").trim();
    ctl_line(&["label", &n.to_string()], label).await.into_response()
}

/// The page's Copy link button (the user's wish, 12-05): an alt's own private server link
/// (`bss-ctl link-get N`, never the shared one). Only with `X-BSS: 1`: a custom header
/// makes another site's fetch need a CORS preflight this hub never grants, so only our page reads it.
async fn link_copy(Path(n): Path<u32>, headers: HeaderMap) -> Response {
    if !guarded(&headers) {
        return (StatusCode::FORBIDDEN, "missing X-BSS header").into_response();
    }
    match Command::new("sudo").args(["-n", CTL, "link-get", &n.to_string()]).output().await {
        Ok(o) if o.status.success() => ([(header::CACHE_CONTROL, "no-store")], String::from_utf8_lossy(&o.stdout).trim().to_string()).into_response(),
        Ok(o) => (StatusCode::NOT_FOUND, String::from_utf8_lossy(&o.stderr).trim().to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// `sudo bss-ctl ARGS` with one line on stdin (a private server link, never in argv, never echoed; a
/// graphics level; a frame limit; a name).
async fn ctl_line(args: &[&str], line: &str) -> (StatusCode, String) {
    if line.len() > 300 || line.contains(['\n', '\r']) {
        return (StatusCode::BAD_REQUEST, "one line, up to 300 characters".into());
    }
    let child = Command::new("sudo").arg("-n").arg(CTL).args(args)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(format!("{line}\n").as_bytes()).await;
    }
    match child.wait_with_output().await {
        Ok(o) if o.status.success() => (StatusCode::OK, String::from_utf8_lossy(&o.stdout).trim().to_string()),
        Ok(o) => (StatusCode::BAD_REQUEST, String::from_utf8_lossy(&o.stderr).trim().to_string()),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn action(Path((n, verb)): Path<(u32, String)>, headers: HeaderMap) -> Response {
    if !guarded(&headers) {
        return (StatusCode::FORBIDDEN, "missing X-BSS header").into_response();
    }
    if !ACTIONS.contains(&verb.as_str()) {
        return (StatusCode::BAD_REQUEST, format!("verbs: {}", ACTIONS.join(", "))).into_response();
    }
    if !discover().iter().any(|i| i.n == n) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match Command::new("sudo").args(["-n", CTL, &verb, &n.to_string()]).output().await {
        Ok(o) if o.status.success() => (StatusCode::OK, String::from_utf8_lossy(&o.stdout).to_string()).into_response(),
        Ok(o) => (StatusCode::INTERNAL_SERVER_ERROR, String::from_utf8_lossy(&o.stderr).to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// The Update now and Close hub buttons and the console's /update, /uninstall, /updatelog, /closehub: `hub-admin VERB`.
async fn admin(Path(verb): Path<String>, headers: HeaderMap) -> Response {
    if !guarded(&headers) {
        return (StatusCode::FORBIDDEN, "missing X-BSS header").into_response();
    }
    if !["update", "uninstall", "status", "stats", "close"].contains(&verb.as_str()) {
        return (StatusCode::BAD_REQUEST, "verbs: update, uninstall, status, stats, close").into_response();
    }
    match Command::new("sudo").args(["-n", ADMIN, &verb]).output().await {
        Ok(o) if o.status.success() => (StatusCode::OK, String::from_utf8_lossy(&o.stdout).to_string()).into_response(),
        Ok(o) => (StatusCode::INTERNAL_SERVER_ERROR, String::from_utf8_lossy(&o.stderr).to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

// ------------------------------------------------------------------ noVNC bridge

fn same_origin(h: &HeaderMap) -> bool {
    let Some(origin) = h.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else { return true };
    let Some(host) = h.get(header::HOST).and_then(|v| v.to_str().ok()) else { return false };
    origin.split_once("://").map(|(_, o)| o == host).unwrap_or(false)
}

async fn vnc(ws: WebSocketUpgrade, Path(n): Path<u32>, headers: HeaderMap) -> Response {
    if !same_origin(&headers) {
        return (StatusCode::FORBIDDEN, "cross-origin WebSocket refused").into_response();
    }
    if !discover().iter().any(|i| i.n == n) {
        return StatusCode::NOT_FOUND.into_response();
    }
    ws.protocols(["binary"]).on_upgrade(move |socket| bridge(socket, n))
}

async fn bridge(socket: WebSocket, n: u32) {
    let Ok(tcp) = TcpStream::connect(("127.0.0.1", 5899 + n as u16)).await else { return };
    let (mut rd, mut wr) = tcp.into_split();
    let (mut tx, mut rx) = socket.split();
    let to_vnc = async {
        while let Some(Ok(msg)) = rx.next().await {
            match msg {
                Message::Binary(b) => {
                    if wr.write_all(&b).await.is_err() {
                        break;
                    }
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
    };
    let to_browser = async {
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            match rd.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(k) => {
                    if tx.send(Message::Binary(Bytes::copy_from_slice(&buf[..k]))).await.is_err() {
                        break;
                    }
                }
            }
        }
    };
    tokio::select! { _ = to_vnc => {}, _ = to_browser => {} }
}

async fn index() -> impl IntoResponse {
    ([(header::CACHE_CONTROL, "no-store")], Html(include_str!("page.html")))
}

#[tokio::main]
async fn main() -> Result<()> {
    let listen = std::env::var("BSS_HUB_LISTEN").unwrap_or_else(|_| "127.0.0.1:8090".into());
    let app = Arc::new(App { account_add: Mutex::new(()), macro_pick: Mutex::new(()), thumbs: Mutex::new(HashMap::new()) });
    let router = Router::new()
        .route("/", get(index))
        .route("/api/instances", get(list))
        .route("/api/accounts", post(add_account))
        .route("/api/macro", get(macro_status))
        .route("/api/macro/{name}", post(macro_pick))
        .route("/api/instances/{n}/{verb}", post(action))
        .route("/api/instances/{n}/server-link", get(link_get).post(link_set))
        .route("/api/instances/{n}/graphics", post(graphics_set))
        .route("/api/instances/{n}/fps", post(fps_set))
        .route("/api/instances/{n}/label", post(label_set))
        .route("/api/admin/{verb}", post(admin))
        .route("/api/link/{n}", get(link_copy))
        .route("/thumb/{n}", get(thumb))
        .route("/vnc/{n}", get(vnc))
        .nest_service("/novnc", ServeDir::new("/usr/local/share/bss/novnc"))
        .with_state(app);
    let listener = tokio::net::TcpListener::bind(&listen).await.with_context(|| format!("binding {listen}"))?;
    println!("bss-hub listening on http://{listen}");
    axum::serve(listener, router).await?;
    Ok(())
}
