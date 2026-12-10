#!/usr/bin/env python3
"""Patch Cordial v0.34.1 for issue #151: a join link is dropped on a signed-in profile.

What was measured on 2026-11-13 (restored sign-in, GTX 960, headless sway), one change at a time:
  1. Stock: the link is published at cold start, the app shell looks at it 350-450 ms before
     DID_LOG_IN, nothing joins (12 of 12).
  2. Publishing the same link again after the sign-in: ignored (build 1).
  3. Holding the link and publishing it first after the sign-in: ignored (build 2).
  4. A client started with NO link, then `Linking.detectURL` with the link plus
     `joinAttemptId` and `joinAttemptOrigin`: joined in under a second.
  5. Build 4 = (3) + the join attempt fields, sent 1.5 s or 15 s after the sign-in: ignored.
     The same publish by hand into that same client: ignored too.
So two things are needed on a signed-in profile:
  a. the link must carry a join attempt id (the Servers-list path always did), and
  b. the cold-start natives (`JNIBaseUrlProtocol.init` / `maybeHandleColdStartProtocolLaunch`)
     must not have been driven with the link first: after them the engine ignores game links.

Fix: when a saved sign-in was restored, do nothing with the link at cold start. Hold it, and
publish it with a fresh join attempt id once DID_LOG_IN has landed. It is sent again (up to
CORDIAL_DEEPLINK_SENDS times, 3 s apart) only while the client is not in an experience.

Knobs: CORDIAL_DEEPLINK_RETRY_MS (default 2000), CORDIAL_DEEPLINK_SENDS (default 3),
CORDIAL_DEEPLINK_NO_HOLD=1 (old cold-start flow), CORDIAL_DEEPLINK_NO_ATTEMPT=1 (no join attempt id).
Also adds `publish <id> <json>` and `lastraw <id>` to the development control socket.

Usage: patch-151.py /path/to/cordial   (the repo root; fails loudly if the source has changed)
"""
import re
import sys

root = sys.argv[1].rstrip("/")


def edit(path, fn):
    with open(path, encoding="utf-8") as f:
        src = f.read()
    out = fn(src)
    assert out != src, f"{path}: nothing changed"
    with open(path, "w", encoding="utf-8") as f:
        f.write(out)
    print("patched", path)


def once(src, pattern, repl, flags=0):
    new, n = re.subn(pattern, repl, src, flags=flags)
    assert n == 1, f"expected exactly one match for {pattern[:60]!r}, got {n}"
    return new


HOLD_BLOCK = r'''    // Issue #151. On a profile whose saved sign-in is being restored, nothing below this
    // point may see the link yet: the app shell evaluates a cold-start link before
    // `DID_LOG_IN` lands and drops it (12 runs of 12), and once the cold-start natives have
    // been driven with a link the engine ignores every later game link as well (measured:
    // the same publish that joins in under a second on a client started without a link does
    // nothing on one started with it). So the link is held, untouched, until the sign-in
    // lands; `send_after_sign_in` publishes it then.
    if crate::identity::restored() && std::env::var_os("CORDIAL_DEEPLINK_NO_HOLD").is_none() {
        println!("[deeplink] a saved sign-in is being restored; holding the link until it lands");
        hold(lib, url);
        return Outcome::Published;
    }

'''

STAMP_BLOCK = r'''    // A signed-in app shell ignores a game link that names no join attempt (issue #151).
    let stamped = with_join_attempt(url);
    let url = &stamped;
'''

NEW_ITEMS = r'''
/// A fresh version-4 UUID from the kernel, or one made from the clock if that cannot be read.
fn fresh_uuid() -> String {
    if let Ok(s) = std::fs::read_to_string("/proc/sys/kernel/random/uuid") {
        let s = s.trim();
        if s.len() == 36 && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
            return s.to_string();
        }
    }
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
        ^ ((std::process::id() as u128) << 64);
    format!(
        "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
        (n >> 96) as u32,
        (n >> 80) as u16,
        (n >> 68) & 0xfff,
        (n >> 56) & 0xfff,
        n & 0xffff_ffff_ffff
    )
}

/// The link with `joinAttemptId` and `joinAttemptOrigin` added when it names neither.
///
/// A signed-in app shell ignores a game link without them: measured with a restored sign-in on
/// the home page, `placeId` + `linkCode` alone did nothing, and the same link with both added
/// joined within a second. The Servers-list path (`publish_hybrid_game_launch`) always carried
/// both. `CORDIAL_DEEPLINK_NO_ATTEMPT=1` is the control. Falls back to the link as given if
/// the longer one does not validate (for instance at the length cap).
fn with_join_attempt(url: &JoinUrl) -> JoinUrl {
    let raw = url.expose();
    let lower = raw.to_ascii_lowercase();
    if url.scheme() != "roblox"
        || lower.contains("joinattemptid=")
        || std::env::var_os("CORDIAL_DEEPLINK_NO_ATTEMPT").is_some()
    {
        return url.clone();
    }
    let origin = if lower.contains("linkcode=") || lower.contains("accesscode=") {
        "privateServerListJoin"
    } else {
        "publicServerListJoin"
    };
    let sep = if raw.contains('?') { '&' } else { '?' };
    let longer = format!("{raw}{sep}joinAttemptId={}&joinAttemptOrigin={origin}", fresh_uuid());
    match validate(&longer) {
        Ok(stamped) => stamped,
        Err(_) => url.clone(),
    }
}

/// A link waiting for the sign-in: the engine, the link, publishes left, and when the next one is due.
static RETRY: std::sync::Mutex<Option<(linker::Library, JoinUrl, u32, u64)>> = std::sync::Mutex::new(None);

/// When the engine reported `DID_LOG_IN`, on [`uptime_ms`]'s clock; 0 = not yet.
static SIGNED_IN_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn uptime_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1
}

fn env_number(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(default)
}

/// Keep a link for [`send_after_sign_in`]. Does nothing if one is already waiting.
fn hold(lib: linker::Library, url: &JoinUrl) {
    let mut slot = RETRY.lock().expect("no other thread panics holding this");
    if slot.is_none() {
        let sends = env_number("CORDIAL_DEEPLINK_SENDS", 3) as u32;
        *slot = Some((lib, url.clone(), sends, 0));
    }
}

/// Called from `identity::observe_login`, on whichever thread the engine used:
/// it raises a flag and does nothing else. Every JNI call stays on the looper.
pub fn note_signed_in() {
    SIGNED_IN_AT.store(uptime_ms(), std::sync::atomic::Ordering::Release);
}

/// Publish a held link once the restored sign-in has landed. Runs on the looper thread.
///
/// The first publish waits `CORDIAL_DEEPLINK_RETRY_MS` after `DID_LOG_IN`
/// (`HOME_PAGE_INTERACTIVE` follows it by about 0.2 s). Later ones, 3 s apart and each with a
/// fresh join attempt id, happen only while the client is not in an experience, so one click
/// cannot become two joins.
fn send_after_sign_in() {
    let at = SIGNED_IN_AT.load(std::sync::atomic::Ordering::Acquire);
    if at == 0 {
        return;
    }
    let now = uptime_ms();
    let mut slot = RETRY.lock().expect("no other thread panics holding this");
    let Some((lib, url, left, next_at)) = slot.as_mut() else { return };
    let due = if *next_at == 0 { at.saturating_add(env_number("CORDIAL_DEEPLINK_RETRY_MS", 2000)) } else { *next_at };
    if now < due {
        return;
    }
    let engine: linker::Library = *lib;
    // `Game.launch` is not readable from the bus on this path (measured: none, ten seconds
    // into a join that worked), so the session's own record of being in a place is the signal.
    let launched = crate::game_log::session_state().place_id.is_some()
        || crate::game_launch::arrived()
        || engine
            .symbol("Java_com_roblox_universalapp_messagebus_MessageBus_getLastRaw")
            .and_then(|f| read_last(f, GAME_LAUNCH))
            .is_some();
    if launched {
        println!("[deeplink] the link reached the engine; an experience is starting");
        *slot = None;
        return;
    }
    if *left == 0 {
        println!(
            "[deeplink] the link was sent after the sign-in landed and nothing asked to launch an \
             experience"
        );
        *slot = None;
        return;
    }
    *left -= 1;
    *next_at = now + 3000;
    let link = with_join_attempt(url);
    println!(
        "[deeplink] the sign-in has landed; sending {} ({} more tries after this)",
        link.describe(),
        *left
    );
    drop(slot);
    publish_url(engine, &link, "after sign-in");
}

/// Development control surface (`CORDIAL_DEV_CONTROL`): raw message-bus publishes
/// (`Some(payload)`) and read-backs (`None`), queued by the socket thread and run on the looper.
static DEV_QUEUE: std::sync::Mutex<Vec<(String, Option<String>)>> = std::sync::Mutex::new(Vec::new());

/// `devctl publish <messageId> <json>`.
pub fn request_publish(id: String, payload: String) {
    DEV_QUEUE.lock().expect("no other thread panics holding this").push((id, Some(payload)));
}

/// `devctl lastraw <messageId>`.
pub fn request_last_raw(id: String) {
    DEV_QUEUE.lock().expect("no other thread panics holding this").push((id, None));
}

fn drain_dev_queue() {
    let items = std::mem::take(&mut *DEV_QUEUE.lock().expect("no other thread panics holding this"));
    if items.is_empty() {
        return;
    }
    let Some(lib) = *LIVE_LIB.lock().expect("no other thread panics holding this") else {
        println!("[deeplink] devctl: no engine library armed yet");
        return;
    };
    for (id, payload) in items {
        match payload {
            Some(p) => {
                let Some(publish) = lib.symbol("Java_com_roblox_universalapp_messagebus_MessageBus_publishRaw") else {
                    println!("[deeplink] devctl: MessageBus.publishRaw is not exported by this build");
                    continue;
                };
                // SAFETY: `publish` is a native resolved via a symbol lookup against the loaded libroblox.so, which is never unloaded.
                match unsafe { linker::game_activity::call_static_strings(publish, BUS, &[id.as_str(), p.as_str()]) } {
                    Ok(()) => println!("[deeplink] devctl: published on {id} ({} bytes)", p.len()),
                    Err(e) => println!("[deeplink] devctl: publishing on {id} failed: {e}"),
                }
            }
            None => {
                let last = lib
                    .symbol("Java_com_roblox_universalapp_messagebus_MessageBus_getLastRaw")
                    .and_then(|f| read_last(f, &id));
                match last {
                    Some(s) => println!(
                        "[deeplink] devctl: last on {id}: {} bytes: {}",
                        s.len(),
                        s.chars().take(400).collect::<String>()
                    ),
                    None => println!("[deeplink] devctl: last on {id}: none"),
                }
            }
        }
    }
}
'''

DEVCTL_ARMS = r'''        // `publish <messageId> <json>` and `lastraw <messageId>`: raw message-bus access for
        // experiments (issue #151). Both run on the looper; results go to the log.
        "publish" => match (it.next(), line.trim_start().splitn(3, char::is_whitespace).nth(2)) {
            (Some(id), Some(payload)) if !payload.trim().is_empty() => {
                crate::deeplink::request_publish(id.to_string(), payload.trim().to_string());
                "ok publish queued for the looper".into()
            }
            _ => "err publish <messageId> <json>".into(),
        },
        "lastraw" => match it.next() {
            Some(id) => {
                crate::deeplink::request_last_raw(id.to_string());
                "ok lastraw queued for the looper; see the log".into()
            }
            None => "err lastraw <messageId>".into(),
        },
'''


def deeplink(src):
    src = once(src, r"pub fn tick\(\) \{\n", "pub fn tick() {\n    drain_dev_queue();\n    send_after_sign_in();\n")
    src = once(src, r"let Some\(\(lib, _url\)\) = taken else \{ return \};", "let Some((lib, url)) = taken else { return };")
    # hold before any cold-start native sees the link
    src = once(
        src,
        r'(    if std::env::var_os\("CORDIAL_DEEPLINK_PROBE"\)\.is_some\(\) \{\n        probe\(lib\);\n    \}\n)',
        lambda m: HOLD_BLOCK + m.group(1),
    )
    # the cold-start publish (signed-out profiles, or CORDIAL_DEEPLINK_NO_HOLD) carries a join attempt too
    src = once(
        src,
        r'(    if publish_url\(lib, url, "cold start"\) \{\n        any_surface = true;\n    \}\n)',
        lambda m: STAMP_BLOCK + m.group(1),
    )
    pat = (r"        \(None, Some\(true\)\) => (println!\(\n.*?\n        \)),\n"
           r"        \(None, _\) => (println!\(\n.*?\n        \)),\n"
           r"    \}\n\}\n")
    m = re.search(pat, src, flags=re.S)
    assert m and len(re.findall(pat, src, flags=re.S)) == 1, "tick()'s match arms not found"
    arm = (
        "        (None, flag) => {\n"
        "            if flag == Some(true) {\n"
        f"                {m.group(1)};\n"
        "            } else {\n"
        f"                {m.group(2)};\n"
        "            }\n"
        "            // Not necessarily the end of it: if a sign-in lands later, try once more.\n"
        "            hold(lib, &url);\n"
        "        }\n"
        "    }\n}\n"
    )
    return src[:m.start()] + arm + NEW_ITEMS + src[m.end():]


def identity(src):
    src = once(
        src,
        r"(pub unsafe extern \"C\" fn observe_login\(data: \*const std::ffi::c_char\) \{\n)",
        r"\1    // The held deep link keys off this notification whether or not the\n"
        r"    // identity store is in use (issue #151).\n"
        r"    crate::deeplink::note_signed_in();\n",
    )
    assert "pub fn restore() -> bool {" in src and "static CURRENT: Mutex<Option<Identity>>" in src
    return src + (
        "\n/// Whether a saved sign-in was restored at startup (or a login has been seen since).\n"
        "pub fn restored() -> bool {\n"
        "    CURRENT.lock().map(|c| c.is_some()).unwrap_or(false)\n"
        "}\n"
    )


def devctl(src):
    return once(
        src,
        r'(        "move" => match \(num\(it\.next\(\)\), num\(it\.next\(\)\)\) \{\n)',
        lambda m: DEVCTL_ARMS + m.group(1),
    )


edit(f"{root}/crates/cordial-runtime/src/deeplink.rs", deeplink)
edit(f"{root}/crates/cordial-runtime/src/identity.rs", identity)
edit(f"{root}/crates/cordial-runtime/src/devctl.rs", devctl)
