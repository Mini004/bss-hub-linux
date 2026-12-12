#!/usr/bin/env bash
# Root entry point. Build upstream v0.34.2 plus patch-151 as a local master Flatpak.
set -euo pipefail
[ "$EUID" = 0 ] || { echo 'Run with sudo, after install.sh.' >&2; exit 1; }
STATE=/var/lib/bss/debian-revo
BUILD=/var/lib/bssbuild
[ -e "$STATE/owned" ] || { echo 'Run install.sh first.' >&2; exit 1; }
PATCH=$BUILD/bundle/cordial/patch-151.py
W=$BUILD/cordial-0.34.2
app=io.github.luohoa97.Cordial
patch_sha=$(sha256sum "$PATCH" | cut -d' ' -f1)
if [ -e "$STATE/cordial-patch.sha256" ] && [ "$(cat "$STATE/cordial-patch.sha256")" = "$patch_sha" ] \
    && flatpak info --system "$app//master" >/dev/null 2>&1; then
  echo 'Cordial 0.34.2 + patch-151 already installed.'; exit 0
fi
# env: Flatpak refuses --user when sudo runs it directly (Mint 22, Ubuntu 24.04)
as_build() { sudo -H -u bssbuild env "$@"; }
if [ ! -d "$W/.git" ]; then
  as_build git clone --depth 1 --branch v0.34.2 --recurse-submodules --shallow-submodules https://github.com/luohoa97/cordial.git "$W"
fi
# Use a clean, disposable worktree every time; an interrupted patch is never patched twice.
# No application profiles live here. Reset only this exact, installer-owned checkout.
[ "$(realpath "$W")" = /var/lib/bssbuild/cordial-0.34.2 ] && [ ! -L "$W" ]
as_build git -C "$W" reset --hard refs/tags/v0.34.2
as_build git -C "$W" submodule update --init --recursive
as_build python3 "$PATCH" "$W"
# Keep the release version calculation at v0.34.2 without moving its upstream tag.
# The upstream manifest copies the patched working directory (type: dir, path: ..).
as_build python3 - "$W" "$(flatpak --version | awk '{print $2}')" <<'PY'
import pathlib,sys,yaml
w=pathlib.Path(sys.argv[1]); manifest=w/'packaging/io.github.luohoa97.Cordial.yml'
doc=yaml.safe_load(manifest.read_text())
assert doc['app-id']=='io.github.luohoa97.Cordial'
module=next(m for m in doc['modules'] if isinstance(m,dict) and m.get('name')=='cordial')
assert any(isinstance(s,dict) and s.get('type')=='dir' and s.get('path')=='..' for s in module['sources']), 'Unexpected upstream source layout'
# flatpak build-finish 1.14 rejects --device=input. Revo's X11 keyboard/mouse do
# not use the gamepad permission, so omit only that permission on Debian 12.
version=tuple(map(int,sys.argv[2].split('.')[:2]))
if version < (1,15):
    doc['finish-args']=[a for a in doc['finish-args'] if a!='--device=input']
    manifest.write_text(yaml.safe_dump(doc,sort_keys=False))
PY
# Read the runtime and SDK extension versions from this release's own manifest.
mapfile -t refs < <(python3 - "$W/packaging/io.github.luohoa97.Cordial.yml" <<'PY'
import pathlib,re,sys,yaml
text=pathlib.Path(sys.argv[1]).read_text(); d=yaml.safe_load(text)
print(d['runtime']+'//'+str(d['runtime-version']))
print(d['sdk']+'//'+str(d['runtime-version']))
# The extension version comment is lost if YAML was reserialized. For GNOME 50
# the upstream manifest's freedesktop base is 25.08; assert that runtime below.
m=re.search(r"sdk-extension-version:\s*['\"]?([\d.]+)",text)
if m: ext=m[1]
else:
    assert str(d['runtime-version'])=='50', 'Unrecognised SDK base'
    ext='25.08'
for name in d.get('sdk-extensions',[]): print(name+'//'+ext)
PY
)
[ "${#refs[@]}" -ge 3 ] || { echo 'Could not read runtime/SDK refs.' >&2; exit 1; }
flatpak install --system --noninteractive -y flathub "${refs[@]}"
as_build flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
systemd-run --quiet --wait --pipe --collect --unit=bss-revo-cordial-build -p MemoryMax=4G -p CPUWeight=20 \
  --uid=bssbuild --setenv=HOME="$BUILD" --setenv=CARGO_BUILD_JOBS=4 --working-directory="$W" \
  flatpak-builder --user --jobs=4 --disable-rofiles-fuse --force-clean --default-branch=master \
  --repo="$BUILD/cordial-repo" "$BUILD/cordial-build" packaging/io.github.luohoa97.Cordial.yml
as_build flatpak build-bundle "$BUILD/cordial-repo" "$BUILD/Cordial-patched.flatpak" "$app" master
flatpak install --system --noninteractive -y --reinstall "$BUILD/Cordial-patched.flatpak"
printf '%s\n' "$patch_sha" > "$STATE/cordial-patch.sha256"
printf 'master\n' > /etc/bss/cordial-branch
echo 'Built and installed Cordial 0.34.2 + patch-151, branch master.'
