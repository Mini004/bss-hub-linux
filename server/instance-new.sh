#!/usr/bin/env bash
# Create Roblox instance N: user bssN with a lingering systemd user session that runs a headless sway
# on the render node (wlroots Vulkan renderer, 1280x720), plus wayvnc on 127.0.0.1:5899+N (view through the hub).
# APT installs also serve standalone noVNC on 127.0.0.1:6079+N. Idempotent; rerun to repair.
# Dependencies are installed by install.sh; GPU drivers belong to the desktop installation.
# Usage: sudo bash instance-new.sh N
set -euo pipefail
N=${1:?usage: instance-new.sh N}
[[ "$N" =~ ^[1-6]$ ]] || { echo 'Instance must be 1..6' >&2; exit 2; }
STATE=/var/lib/bss/debian-revo
[ -e "$STATE/owned" ] || { echo 'Run install.sh first' >&2; exit 1; }
U=bss$N
VNC=$((5899 + N))
# The hub serves noVNC and bridges directly to wayvnc. Keep the extra standalone
# listener for existing APT setups without requiring websockify on other systems.
standalone=
if [ ! -e "$STATE/preinstalled" ]; then
  standalone="exec websockify --web /usr/local/share/bss/novnc 127.0.0.1:$((6079 + N)) 127.0.0.1:$VNC"
fi

if id "$U" >/dev/null 2>&1; then
  [ -f "$STATE/accounts/$U" ] && [ "$(cat "$STATE/accounts/$U")" = "$(id -u "$U")" ] \
    && [ "$(getent passwd "$U" | cut -d: -f6)" = "/home/$U" ] || { echo 'Unmanaged account; refusing to change it' >&2; exit 1; }
else
  useradd -m -s /bin/bash "$U"
  id -u "$U" > "$STATE/accounts/$U"
fi
# Debian's render group may not exist until a graphics device is present.
for group in render video; do
  if ! getent group "$group" >/dev/null; then
    groupadd --system "$group"
    getent group "$group" | cut -d: -f3 > "$STATE/$group.gid"
  fi
done
usermod -p '*' "$U"                 # no password; nobody logs in as it
usermod -aG render,video "$U"       # GPU access for sway and the Roblox runtime
# The hub may run thumbnails as members of bssalts (/etc/sudoers.d/bsshub).
if getent group bssalts >/dev/null; then usermod -aG bssalts "$U"; fi
loginctl enable-linger "$U"
H=/home/$U
uid=$(id -u "$U")
VNC_LOG=
if wayvnc --help 2>&1 | grep -q -- --log-level; then VNC_LOG=--log-level=warning; fi
WLROOTS_ENV=
if [ -f /usr/local/lib/bss/wlroots/built-0.15.1-vulkan ]; then
  WLROOTS_ENV=Environment=LD_LIBRARY_PATH=/usr/local/lib/bss/wlroots/lib
fi
install -d -o "$U" -g "$U" "$H/.config" "$H/.config/sway" "$H/.config/systemd" "$H/.config/systemd/user"

if [ ! -s "$H/.config/sway/config" ]; then
cat > "$H/.config/sway/config" <<EOF
# Headless sway for Roblox instance $N. The game client is the only window.
# 1280x720, not 800x600: at 4:3 BSS's widescreen top bar (honey, pollen) gets squeezed.
output HEADLESS-1 mode --custom 1280x720@60Hz position 0 0
output * bg #000000 solid_color
default_border none
default_floating_border none
focus_follows_mouse no
xwayland disable
# Game windows fill the screen with no title bar, so every instance has identical pixel coordinates.
# Cordial's game window is app_id "Cordial"; its launcher ("io.github.luohoa97.Cordial") is left alone.
for_window [app_id="^(Cordial|org\.vinegarhq\.Sober)$"] fullscreen enable
# Tell this user's systemd services which display this is. Cordial's GTK waits at startup for the desktop
# portal; where xdg-desktop-portal-gtk is installed (the tester VM) it failed with "cannot open display"
# and each start lost two 25 s timeouts (portal call 120 s+ -> 0.09 s, 2026-11-22).
exec systemctl --user import-environment WAYLAND_DISPLAY
# Remote view for sign-in and debugging, localhost only.
exec wayvnc $VNC_LOG 127.0.0.1 $VNC
$standalone
# Always keep a virtual keyboard + pointer on the seat: Cordial's keys die for good when the last
# keyboard leaves the seat (see /usr/local/lib/bss/seat-hold).
exec /usr/local/lib/bss/seat-hold
EOF
fi

if [ -e /dev/dri/renderD128 ]; then
  # Not gles2: on NVIDIA 580 the gles2 path makes wayvnc 0.9.1's ext-image-copy-capture die with
  # "Invalid stride (3200)" and VNC shows only grey. The Vulkan renderer captures correctly.
  RENDER="Environment=WLR_RENDERER=vulkan
Environment=WLR_RENDER_DRM_DEVICE=/dev/dri/renderD128"
  WHAT="GPU: Vulkan renderer on the render node"
else
  # No render node: keep the original software-compositor fallback.
  RENDER="Environment=WLR_RENDERER=pixman"
  WHAT="no DRM device: pixman renderer"
fi
cat > "$H/.config/systemd/user/bss-sway.service" <<EOF
[Unit]
Description=Headless sway for a Roblox instance ($WHAT)

[Service]
Environment=WLR_BACKENDS=headless
$WLROOTS_ENV
$RENDER
Environment=WLR_LIBINPUT_NO_DEVICES=1
Environment=WLR_HEADLESS_OUTPUTS=1
ExecStart=/usr/bin/sway --unsupported-gpu
Restart=on-failure

[Install]
WantedBy=default.target
EOF
chown -R "$U:$U" "$H/.config"

for _ in $(seq 1 30); do systemctl --user -M "$U@" is-system-running >/dev/null 2>&1 && break; sleep 0.5; done
systemctl --user -M "$U@" daemon-reload
# RAM above the limit for the whole account (game, macro, screen) goes to swap; MemoryHigh never kills.
# mem-cap: 1.8 GB only with swap and a graphics card with its own memory, else none. Same in install.sh.
systemctl --user -M "$U@" set-property app.slice MemoryHigh="$(/usr/local/lib/bss/mem-cap)"
systemctl --user -M "$U@" enable bss-sway.service >/dev/null 2>&1
systemctl --user -M "$U@" restart bss-sway.service
vnc_up() { for _ in $(seq 1 20); do ss -ltn | grep -q "127.0.0.1:$VNC " && return; sleep 0.5; done; return 1; }
if ! vnc_up && [ -e /dev/dri/renderD128 ]; then
  # Old Intel and AMD chips have no Vulkan that sway can use
  echo "Vulkan screen did not start for $U: trying OpenGL" >&2
  sed -i 's/WLR_RENDERER=vulkan/WLR_RENDERER=gles2/' "$H/.config/systemd/user/bss-sway.service"
  systemctl --user -M "$U@" daemon-reload
  systemctl --user -M "$U@" reset-failed bss-sway.service 2>/dev/null || true
  systemctl --user -M "$U@" restart bss-sway.service
  vnc_up || true
fi
echo "instance $N: user $U (uid $uid), sway $(systemctl --user -M "$U@" is-active bss-sway.service), groups: $(id -nG "$U")"
ss -ltn | grep -F "127.0.0.1:$VNC " || echo "wayvnc not listening yet"
