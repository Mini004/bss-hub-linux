#!/usr/bin/env bash
# Debian 12's wlroots ABI 10 lacks Vulkan. Rebuild that ABI in an isolated prefix.
set -euo pipefail
[ "$EUID" = 0 ] || { echo 'Run with sudo, after install.sh.' >&2; exit 1; }
PREFIX=/usr/local/lib/bss/wlroots
BUILD=/var/lib/bssbuild
[ -e /var/lib/bss/debian-revo/owned ] || exit 1
if [ -f "$PREFIX/built-0.15.1-vulkan" ]; then exit 0; fi
W=$BUILD/wlroots-0.15.1
install -d "$W"
url=https://deb.debian.org/debian/pool/main/w/wlroots
curl --fail --location "$url/wlroots_0.15.1-6.dsc" -o "$BUILD/wlroots.dsc"
curl --fail --location "$url/wlroots_0.15.1.orig.tar.xz" -o "$BUILD/wlroots.tar.xz"
python3 - "$BUILD" <<'PY'
import hashlib,pathlib,re,sys
b=pathlib.Path(sys.argv[1]); dsc=(b/'wlroots.dsc').read_text()
part=dsc.split('Checksums-Sha256:',1)[1]
m=re.search(r'^ ([0-9a-f]{64})\s+\d+\s+wlroots_0\.15\.1\.orig\.tar\.xz$',part,re.M)
assert m and hashlib.sha256((b/'wlroots.tar.xz').read_bytes()).hexdigest()==m[1], 'wlroots archive checksum failed'
PY
tar -xf "$BUILD/wlroots.tar.xz" --strip-components=1 -C "$W"
chown -R bssbuild:bssbuild "$W"
# Keep the distro sway and desktop untouched: only alt units load this library.
if [ -d "$W/build" ]; then
  sudo -H -u bssbuild meson setup --reconfigure "$W/build" "$W" --prefix="$PREFIX" --libdir=lib \
    -Drenderers=gles2,vulkan -Dxwayland=enabled -Dxcb-errors=disabled -Dexamples=false
else
  sudo -H -u bssbuild meson setup "$W/build" "$W" --prefix="$PREFIX" --libdir=lib \
    -Drenderers=gles2,vulkan -Dxwayland=enabled -Dxcb-errors=disabled -Dexamples=false
fi
systemd-run --quiet --wait --pipe --collect --unit=bss-revo-wlroots-build -p MemoryMax=4G -p CPUWeight=20 \
  --uid=bssbuild --setenv=HOME="$BUILD" ninja -C "$W/build" -j 4
meson install -C "$W/build" --no-rebuild
test -e "$PREFIX/lib/libwlroots.so.10"
touch "$PREFIX/built-0.15.1-vulkan"
