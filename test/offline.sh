#!/usr/bin/env bash
# Offline check of the bundle in a disposable container of a supported system (no systemd, GPU, Cordial
# or Revo), e.g. debian:trixie, linuxmintd/mint22.3-amd64 or ubuntu:26.04:
#   docker run --rm -m 2g -v BUNDLE:/b:ro debian:trixie bash /b/test/offline.sh
set -euo pipefail
[ "$EUID" = 0 ] || { echo 'Run as root inside a disposable container.' >&2; exit 1; }
B=$(cd -- "$(dirname -- "$0")/.." && pwd)
export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends build-essential pkg-config libwayland-dev libxkbcommon-dev \
  curl ca-certificates python3 nodejs sudo git

echo '== Supported systems (distro.sh, as install.sh uses it) and the packages of this one'
os=$(mktemp)
gate() {  # os-release lines -> "ok", "ok old-wlroots" or "refused"
  printf '%s\n' "$@" > "$os"
  ( OS_RELEASE=$os; . "$B/distro.sh" 2>/dev/null && echo "ok${old_wlroots:+ old-wlroots}" ) || echo refused
}
[ "$(gate ID=linuxmint VERSION_ID=22.3 UBUNTU_CODENAME=noble PRETTY_NAME=Mint)" = ok ]
[ "$(gate ID=ubuntu VERSION_ID=26.04 UBUNTU_CODENAME=resolute PRETTY_NAME=Ubuntu)" = ok ]
[ "$(gate ID=ubuntu VERSION_ID=24.04 UBUNTU_CODENAME=noble PRETTY_NAME=Ubuntu)" = ok ]
[ "$(gate ID=debian VERSION_ID=13 PRETTY_NAME=Debian)" = ok ]
[ "$(gate ID=debian VERSION_ID=12 PRETTY_NAME=Debian)" = 'ok old-wlroots' ]
[ "$(gate ID=ubuntu VERSION_ID=22.04 UBUNTU_CODENAME=jammy PRETTY_NAME=Ubuntu)" = refused ]
[ "$(gate ID=debian VERSION_ID=11 PRETTY_NAME=Debian)" = refused ]
[ "$(gate ID=fedora VERSION_ID=41 PRETTY_NAME=Fedora)" = refused ]
rm -f "$os"
. "$B/distro.sh"
apt-get install -s "${packages[@]}" >/dev/null
echo "Packages: all ${#packages[@]} of install.sh's resolve on $distro"

echo '== Bundle checks: shell syntax, page and Revo button module syntax, helpers, checksums, privacy'
visudo -cf "$B/system/sudoers"
python3 "$B/check-bundle.py"

tmp=$(mktemp -d)
pid=
cleanup() {
  if [ -n "$pid" ]; then kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true; fi
  rm -rf -- "$tmp"
}
trap cleanup EXIT
export HOME="$tmp/home" PATH="$tmp/home/.cargo/bin:$PATH"
mkdir -p "$HOME" "$tmp/hub"
cp -a "$B/source/bss-macro" "$tmp/"
cd "$tmp/bss-macro"
echo '== Rust toolchain (same minimum as install.sh)'
curl --fail --location --proto '=https' --tlsv1.2 https://sh.rustup.rs -o "$tmp/rustup-init.sh"
RUSTUP_INIT_SKIP_PATH_CHECK=yes RUSTUP_INIT_SKIP_SUDO_CHECK=yes sh "$tmp/rustup-init.sh" -y --profile minimal --default-toolchain stable --no-modify-path
[ -f Cargo.lock ] || cargo generate-lockfile
echo '== Build bss-hub and bssctl'
cargo build --locked --release -j 2 -p bss-hub -p bssctl
echo '== Unit tests'
# Five replay tests read assets/speed-tests (game screenshots), which this bundle does not ship.
cargo test --locked --release -j 2 -p bss-hub -p bssctl -p bss-wl -p bss-vision -p bss-path -- \
  --skip current_sunflower_boost_is_read_on_a_different_background --skip native_rose_has_an_independent_holdout \
  --skip captured_rows_select_only_the_tooltip_confirmed_boost --skip captured_panda_survives_background_changes \
  --skip covered_buff_icons_cannot_verify_unbuffed_setup

echo '== Hub smoke test on loopback'
hub="$PWD/target/release/bss-hub"
( cd "$tmp/hub"; export HOME="$tmp/hub" BSS_HUB_LISTEN=127.0.0.1:8090; exec "$hub" ) >"$tmp/hub.log" 2>&1 &
pid=$!
ok=
for _ in $(seq 40); do
  if curl --fail --silent --max-time 1 http://127.0.0.1:8090/api/instances > "$tmp/instances.json"; then ok=1; break; fi
  kill -0 "$pid" 2>/dev/null || break
  sleep 0.5
done
[ -n "$ok" ] || { echo 'Hub did not answer /api/instances:' >&2; cat "$tmp/hub.log" >&2; exit 1; }
python3 -c 'import json,sys; json.load(open(sys.argv[1]))' "$tmp/instances.json"
curl --fail --silent http://127.0.0.1:8090/ > "$tmp/page.html"
grep -q '<script>' "$tmp/page.html"
# Actions need the X-BSS header, so another website cannot press the buttons.
status=$(curl --silent --output /dev/null --write-out '%{http_code}' -X POST http://127.0.0.1:8090/api/instances/1/join)
[ "$status" = 403 ] || { echo "POST without X-BSS returned $status, expected 403" >&2; exit 1; }

echo '== Macro picker: macro-pick through the hub (this container is disposable: it writes /etc/bss, /var/lib/bss)'
install -D -m 755 "$B/server/macro-pick" /usr/local/lib/bss/macro-pick
rm -f /etc/bss/macro /var/lib/bss/RevolutionMacro.flatpak /var/lib/bss/aurex/Aurex.flatpak
api() { curl --silent --show-error --max-time 900 -H 'X-BSS: 1' "$@"; }
macro() { curl --fail --silent http://127.0.0.1:8090/api/macro | python3 -c 'import json,sys; print(json.load(sys.stdin)[sys.argv[1]])' "$1"; }
[ "$(macro macro)" = "" ] || { echo 'a fresh install should have no macro picked' >&2; exit 1; }
status=$(curl --silent --output /dev/null --write-out '%{http_code}' -X POST --data-binary @/dev/null http://127.0.0.1:8090/api/macro/revo)
[ "$status" = 403 ] || { echo "macro POST without X-BSS returned $status, expected 403" >&2; exit 1; }
# a fake Revo upload: Flatpak's 8-byte signature and 5 MB more (over axum's default 2 MB body limit)
{ printf 'flatpak\0'; head -c 5000000 /dev/urandom; } > "$tmp/fake.flatpak"
head -c 5000008 /dev/urandom > "$tmp/not.flatpak"
status=$(api --output "$tmp/out" --write-out '%{http_code}' -X POST --data-binary @"$tmp/not.flatpak" http://127.0.0.1:8090/api/macro/revo-bundle)
[ "$status" = 400 ] && [ ! -e /var/lib/bss/RevolutionMacro.flatpak ] || { echo "a non-Flatpak upload was not refused ($status)" >&2; exit 1; }
api --fail -X POST --data-binary @"$tmp/fake.flatpak" http://127.0.0.1:8090/api/macro/revo-bundle; echo
cmp "$tmp/fake.flatpak" /var/lib/bss/RevolutionMacro.flatpak
[ "$(macro macro)" = revo ] && [ "$(macro revo_bundle)" = True ]
api --fail -X POST http://127.0.0.1:8090/api/macro/aurex; echo
[ "$(macro macro)" = aurex ] && [ "$(macro aurex_bundle)" = True ]
# The update check and the console: the version field, and admin verbs behind X-BSS and a fixed list
python3 -c 'import json,sys; assert "version" in json.load(open(sys.argv[1]))' "$tmp/instances.json"
status=$(curl --silent --output /dev/null --write-out '%{http_code}' -X POST http://127.0.0.1:8090/api/admin/update)
[ "$status" = 403 ] || { echo "admin POST without X-BSS returned $status, expected 403" >&2; exit 1; }
status=$(api --output /dev/null --write-out '%{http_code}' -X POST http://127.0.0.1:8090/api/admin/reboot)
[ "$status" = 400 ] || { echo "unknown admin verb returned $status, expected 400" >&2; exit 1; }
status=$(api --output /dev/null --write-out '%{http_code}' -X POST http://127.0.0.1:8090/api/instances/1/rm-rf)
[ "$status" = 400 ] || { echo "unknown instance verb returned $status, expected 400" >&2; exit 1; }
grep -q 'id="console"' "$tmp/page.html"
status=$(curl --silent --output /dev/null --write-out '%{http_code}' -X POST -H 'Content-Type: application/json' -d '{"fps":"20"}' http://127.0.0.1:8090/api/instances/1/fps)
[ "$status" = 403 ] || { echo "fps POST without X-BSS returned $status, expected 403" >&2; exit 1; }
echo 'Admin and console guards: PASS'

echo '== Frame limit: bss-ctl fps keeps the other flags and refuses anything but 10 to 60'
. "$B/server/cordial-env"
install -D -m 644 "$B/server/cordial-env" /usr/local/lib/bss/cordial-env
useradd -m bss99; echo cordial > /etc/bss/runtime-99
flags="/home/bss99/$CORDIAL_PROFILES/default/flags.json"
runuser -u bss99 -- mkdir -p "${flags%/*}"
fps() { printf '%s\n' "$1" | bash "$B/server/bss-ctl" fps 99; }
limit() { python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); print(d["DFIntTaskSchedulerTargetFps"], d.get("FFlagKeep"))' "$flags"; }
fps 20; [ "$(limit)" = '20 None' ]
runuser -u bss99 -- sh -c 'echo "{\"FFlagKeep\":true,\"DFIntTaskSchedulerTargetFps\":30}" > "$1"' sh "$flags"
fps 15; [ "$(limit)" = '15 True' ] && [ "$(stat -c %U "$flags")" = bss99 ]
# and the same through the hub, as the card's button sends it
install -D -m 755 "$B/server/bss-ctl" /usr/local/lib/bss/bss-ctl
api --fail -X POST -H 'Content-Type: application/json' -d '{"fps":"25"}' http://127.0.0.1:8090/api/instances/99/fps; echo
[ "$(limit)" = '25 True' ]
for bad in '' 9 61 200 1.5 abc '20;id'; do
  if fps "$bad" 2>/dev/null; then echo "fps took '$bad'" >&2; exit 1; fi
done
runuser -u bss99 -- sh -c 'echo "{broken" > "$1"' sh "$flags"
if fps 20 2>/dev/null; then echo 'fps overwrote a broken flags.json' >&2; exit 1; fi
[ "$(cat "$flags")" = '{broken' ]
echo 'Frame limit: PASS'
echo 'Macro picker: PASS (none at first, X-BSS guard, non-Flatpak refused, 5 MB upload stored whole, Aurex downloaded and checksum-checked)'
echo "PASSED on $distro: supported-system check, package resolution, bundle checks, build, unit tests, hub API, page, X-BSS guard and macro picker."
echo 'SKIPPED: 5 screenshot replay tests (no captures shipped), systemd install/uninstall, Cordial build, Flatpak installs, sway/wayvnc/noVNC/GPU, Revo and Aurex running, Roblox sign-in.'
