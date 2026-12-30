#!/usr/bin/env bash
# By default use distro.sh and APT. Other x86-64 systemd hosts can supply their own packages.
set -euo pipefail
B=$(cd -- "$(dirname -- "$0")" && pwd)
case "$#:${1:-}" in
  0:) preinstalled=no ;;
  1:--preinstalled|1:--check-preinstalled) preinstalled=yes ;;
  *) echo 'Usage: bash install.sh [--check-preinstalled | --preinstalled]' >&2; exit 2 ;;
esac
if [ "${1:-}" != --check-preinstalled ] && [ "$EUID" != 0 ]; then
  echo 'Run install.sh with sudo, or use --check-preinstalled to check without root.' >&2
  exit 1
fi
# Fail before installation if any shipped shell script is malformed.
for script in "$B"/*.sh "$B"/server/{account-new,instance-new.sh,bss-ctl,hub-admin,macro-pick,revo-setup,revo-shim,revo-alt1,sober-window,cordial-env,cordial-join,cordial-hop,cordial-arrive,seat-hold,mem-cap,revo-update} \
    "$B"/server/aurex/{aurex-setup,aurex-alt,aurex-ctl,aurex-keep,cordial-hop,cordial-join}; do
  bash -n "$script"
done
STATE=/var/lib/bss/debian-revo
BUILD=/var/lib/bssbuild
export DEBIAN_FRONTEND=noninteractive NEEDRESTART_MODE=l
# Keep the same package ownership model on reruns, including hub-admin updates.
if [ -e "$STATE/preinstalled" ]; then preinstalled=yes; fi
if [ "$preinstalled" = yes ]; then
  distro="Linux (preinstalled dependencies)"
  old_wlroots=
  [ "$(uname -m)" = x86_64 ] && [ "$(getconf LONG_BIT)" = 64 ] || { echo 'Requires x86-64 Linux.' >&2; exit 1; }
  bash "$B/preinstalled.sh"
  bash "$B/nvidia-driver.sh" --check-system
  if [ "${1:-}" = --check-preinstalled ]; then exit 0; fi
  if [ -e "$STATE/owned" ] && [ ! -e "$STATE/preinstalled" ]; then
    echo 'Existing APT-managed install. Rerun without --preinstalled.' >&2
    exit 1
  fi
else
  . "$B/distro.sh"
  bash "$B/nvidia-driver.sh" --check
  [ "$(dpkg --print-architecture)" = amd64 ] || { echo 'Requires an x86-64 PC (Revo Linux Flatpak).' >&2; exit 1; }
fi
[ -d /run/systemd/system ] || { echo 'Boot normally with systemd.' >&2; exit 1; }
exec 9>/run/lock/bss-debian-revo.lock
flock -n 9 || { echo 'Install or uninstall is already running.' >&2; exit 1; }
if [ ! -e "$STATE/owned" ]; then
  for p in /usr/local/lib/bss /usr/local/share/bss /etc/bss /usr/local/bin/bss-hub /usr/local/bin/bssctl /etc/systemd/system/bss-hub.service /etc/sudoers.d/bsshub /var/lib/bssbuild /var/lib/bsshub /usr/local/sbin/revo-alt{1,2,3,4,5,6}; do
    [ ! -e "$p" ] || { echo "Existing BSS installation at $p; refusing to overwrite it." >&2; exit 1; }
  done
  for u in bsshub bssbuild bss1 bss2 bss3 bss4 bss5 bss6; do
    ! id "$u" >/dev/null 2>&1 || { echo "User $u already exists; use a clean BSS installation." >&2; exit 1; }
  done
  ! getent group bssalts >/dev/null || { echo 'Group bssalts already exists.' >&2; exit 1; }
  install -d -m 700 "$STATE" "$STATE/accounts"
  if [ "$preinstalled" = yes ]; then
    touch "$STATE/preinstalled"
  else
    dpkg-query -W -f='${binary:Package}\t${db:Status-Status}\n' | awk '$2=="installed" {print $1}' | sort -u > "$STATE/apt-before"
  fi
  touch "$STATE/owned"
fi
exec > >(tee -a /var/log/bss-debian-revo-install.log) 2>&1
# grep, not comm: Ubuntu 26.04's sort and comm disagree on the order, and comm then listed packages
# that were there before (grub-pc, libc-bin) as added.
record_added() {
  if [ "$preinstalled" = no ] && [ -f "$STATE/apt-transaction" ]; then
    dpkg-query -W -f='${binary:Package}\t${db:Status-Status}\n' | awk '$2=="installed" {print $1}' | sort -u > "$STATE/apt-after"
    grep -vxFf "$STATE/apt-transaction" "$STATE/apt-after" >> "$STATE/apt-added" || true
    sort -u -o "$STATE/apt-added" "$STATE/apt-added"
    rm -f "$STATE/apt-transaction"
  fi
  if [ -f "$STATE/flatpak-transaction" ]; then
    flatpak list --system --columns=ref | sort -u > "$STATE/flatpak-after"
    grep -vxFf "$STATE/flatpak-transaction" "$STATE/flatpak-after" >> "$STATE/flatpak-added" || true
    sort -u -o "$STATE/flatpak-added" "$STATE/flatpak-added"
    rm -f "$STATE/flatpak-transaction"
  fi
}
trap 'record_added; echo "Installation stopped. Fix the error and rerun install.sh." >&2' ERR
echo "Installing on $distro; free disk space:"
df -h / /var/lib
if [ "$preinstalled" = no ]; then
  apt-get -o DPkg::Lock::Timeout=900 update
  # Check candidates on the actual release before making changes.
  for p in "${packages[@]}"; do
    apt-cache show "$p" >/dev/null 2>&1 || { echo "Package unavailable: $p" >&2; exit 1; }
  done
  record_added
  dpkg-query -W -f='${binary:Package}\t${db:Status-Status}\n' | awk '$2=="installed" {print $1}' | sort -u > "$STATE/apt-transaction"
  apt-get -o DPkg::Lock::Timeout=900 install -y "${packages[@]}"
  record_added
fi

getent group bssalts >/dev/null || groupadd --system bssalts
for u in bssbuild bsshub; do
  if ! id "$u" >/dev/null 2>&1; then
    useradd --system --create-home --home-dir "/var/lib/$u" --shell /usr/sbin/nologin "$u"
    id -u "$u" > "$STATE/$u.uid"
  fi
  [ "$(id -u "$u")" = "$(cat "$STATE/$u.uid")" ] || { echo "Ownership mismatch: $u" >&2; exit 1; }
done
for dir in /usr/local/bin /usr/local/sbin; do [ -d "$dir" ] || install -d "$dir"; done
# Root helpers are installed from the bundle; no source checkout on this PC is needed.
install -d /usr/local/lib/bss /etc/bss /usr/local/share/bss /var/lib/bss
install -m 755 "$B"/server/{account-new,instance-new.sh,bss-ctl,hub-admin,macro-pick,revo-setup,revo-shim,sober-window,cordial-join,cordial-hop,cordial-arrive,seat-hold,mem-cap,revo-update} /usr/local/lib/bss/
# Aurex's scripts (the macro picked on the page decides which setup new accounts get)
install -d /usr/local/lib/bss/aurex
install -m 755 "$B"/server/aurex/{aurex-setup,aurex-alt,aurex-ctl,aurex-keep,aurex-openuri,aurex-close,cordial-hop,cordial-join} /usr/local/lib/bss/aurex/
install -m 644 "$B/server/aurex/aurex-qurl.c" /usr/local/lib/bss/aurex/
install -m 644 "$B/server/cordial-env" /usr/local/lib/bss/
# The dev-mode console's /uninstall runs this copy (hub-admin).
install -m 755 "$B/uninstall.sh" /usr/local/lib/bss/uninstall.sh
install -m 755 "$B/server/revo-alt1" /usr/local/sbin/revo-alt1
install -d /usr/local/lib/bss/revo-bin
for cmd in flatpak xdg-open pgrep pkill; do ln -sfn ../revo-shim "/usr/local/lib/bss/revo-bin/$cmd"; done
printf 'master\n' > /etc/bss/cordial-branch

if ! flatpak remotes --system --columns=name | grep -qx flathub; then
  touch "$STATE/flathub-created"
  flatpak remote-add --system --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
fi
if [ ! -e "$STATE/flatpak-before" ]; then flatpak list --system --columns=ref | sort -u > "$STATE/flatpak-before"; fi
flatpak list --system --columns=ref | sort -u > "$STATE/flatpak-transaction"
if flatpak info --system io.github.luohoa97.Cordial//master >/dev/null 2>&1 && [ ! -e "$STATE/cordial-owned" ]; then
  echo 'Cordial master already exists; refusing to replace an unrelated installation.' >&2; exit 1
fi
install -d "$BUILD/bundle"
cp -a "$B/source/bss-macro" "$BUILD/bundle/"
cp -a "$B/server/cordial" "$BUILD/bundle/"
chown -R bssbuild:bssbuild "$BUILD"
if [ -n "$old_wlroots" ]; then bash "$B/build-wlroots.sh"; fi
# env: Flatpak refuses --user when sudo runs it directly (Mint 22, Ubuntu 24.04)
as_build() { sudo -H -u bssbuild env "$@"; }
BUILD_PATH=$BUILD/.cargo/bin:/usr/local/bin:/usr/bin:/bin
# Use distro Rust only if both compiler and Cargo are sufficiently recent.
if ! as_build env PATH="$BUILD_PATH" python3 -c '
import re,subprocess
for name in ("cargo","rustc"):
    text=subprocess.check_output([name,"--version"],text=True)
    assert tuple(map(int,re.search(r"(\d+)\.(\d+)\.(\d+)",text).groups())) >= (1,97,0)
' 2>/dev/null; then
  if [ ! -x "$BUILD/.cargo/bin/rustup" ]; then
    curl --fail --location --proto '=https' --tlsv1.2 https://sh.rustup.rs -o "$BUILD/rustup-init.sh"
    as_build sh "$BUILD/rustup-init.sh" -y --profile minimal --default-toolchain stable --no-modify-path
  else
    as_build "$BUILD/.cargo/bin/rustup" toolchain install stable --profile minimal
    as_build "$BUILD/.cargo/bin/rustup" default stable
  fi
fi
WS=$BUILD/bundle/bss-macro
# Revision 0ca4ad4 has no Cargo.lock. Preserve the first successful resolution on reruns.
if [ -f "$STATE/Cargo.lock" ]; then install -o bssbuild -g bssbuild -m 644 "$STATE/Cargo.lock" "$WS/Cargo.lock"; fi
if [ ! -f "$WS/Cargo.lock" ]; then as_build env PATH="$BUILD_PATH" cargo generate-lockfile --manifest-path "$WS/Cargo.toml"; fi
install -m 600 "$WS/Cargo.lock" "$STATE/Cargo.lock"
systemd-run --quiet --wait --pipe --collect --unit=bss-revo-rust-build -p MemoryMax=4G -p CPUWeight=20 \
  --uid=bssbuild --setenv=HOME="$BUILD" --setenv=PATH="$BUILD_PATH" --working-directory="$WS" \
  /usr/bin/env cargo build --locked --release -j 4 -p bss-hub -p bssctl
python3 "$B/check-bundle.py" --page-only
install -m 755 "$WS/target/release/bss-hub" "$WS/target/release/bssctl" /usr/local/bin/
S=/usr/local/share/bss
for pair in masks:assets/masks patterns:patterns/natro paths/natro:paths/natro inventory:assets/inventory \
    questgivers:assets/questgivers boost:assets/boost planter-notices:assets/planter-notices nectar:assets/nectar speed:assets/speed; do
  install -d "$S/${pair%%:*}"
  cp -a "$WS/${pair#*:}/." "$S/${pair%%:*}/"
done
if [ ! -s "$S/natro-png/solid.txt" ]; then
  if [ ! -d "$BUILD/natro/.git" ]; then as_build git clone --depth 1 --branch v1.1.2 https://github.com/NatroTeam/NatroMacro.git "$BUILD/natro"; fi
  python3 "$WS/tools/natro_bitmaps.py" "$BUILD/natro" "$S/natro-png"
fi
if [ ! -f "$STATE/novnc-1.6.ready" ]; then
  curl --fail --location https://github.com/novnc/noVNC/archive/refs/tags/v1.6.0.tar.gz -o "$STATE/novnc.tgz"
  echo "5066103959ef4e9b10f37e5a148627360dd8414e4cf8a7db92bdbd022e728aaa  $STATE/novnc.tgz" | sha256sum -c -
  install -d "$S/novnc"
  tar -xzf "$STATE/novnc.tgz" --strip-components=1 -C "$S/novnc"
  test -s "$S/novnc/vnc.html"
  touch "$STATE/novnc-1.6.ready"
fi
install -m 644 "$B/server/novnc/bss-revo.js" "$S/novnc/bss-revo.js"
if ! grep -q 'src="bss-revo.js"' "$S/novnc/vnc.html"; then
  sed -i '/<\/head>/i <script type="module" src="bss-revo.js"></script>' "$S/novnc/vnc.html"
fi
touch "$STATE/cordial-owned"
bash "$B/build-cordial.sh"
bash "$B/gpu-setup.sh"
record_added
visudo -cf "$B/system/sudoers"
install -m 440 "$B/system/sudoers" /etc/sudoers.d/bsshub
install -m 644 "$B/system/bss-hub.service" "$B/system/aurex-keep.service" "$B/system/bss-revo-update.service" "$B/system/bss-revo-update.timer" /etc/systemd/system/
# Every account gets the limit instance-new.sh gives new ones (mem-cap: 1.8 GB with swap and a graphics card
# with its own memory, else none). This also lifts v0.5.1-0.5.4's 1.5 GB, which froze games on integrated graphics.
cap=$(/usr/local/lib/bss/mem-cap)
for mark in "$STATE"/accounts/bss[1-6]; do
  [ -e "$mark" ] || continue
  systemctl --user -M "${mark##*/}@" set-property app.slice MemoryHigh="$cap" || true
done
systemctl daemon-reload
systemctl enable bss-hub.service aurex-keep.service
systemctl restart bss-hub.service aurex-keep.service
# daily: Revolution Macro's newest Linux release for the alts that have Revo (server/revo-update)
systemctl enable --now bss-revo-update.timer
for _ in $(seq 30); do
  if curl --fail --silent http://127.0.0.1:8090/api/instances >/dev/null; then break; fi
  sleep 0.5
done
curl --fail --silent http://127.0.0.1:8090/api/instances >/dev/null
# Last, once the new hub answers: the page's "Up to date!" reads it. Written before the build, it said so
# while the old hub still ran for 5 to 15 minutes, or for good when the build failed (a tester, 2026-12-25).
install -m 644 "$B/VERSION" /usr/local/share/bss/version
echo 'Ready: open http://localhost:8090 on this PC, pick Aurex or Revolution Macro, then add accounts.'
if [ -e /run/bss-reboot-needed ]; then
  echo 'REBOOT FIRST: NVIDIA modesetting was just turned on. Until you reboot, account screens stay black.'
fi
