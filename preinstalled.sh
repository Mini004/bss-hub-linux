#!/usr/bin/env bash
# Read-only host checks for install.sh --preinstalled. No package manager is run.
set -euo pipefail
# Check the system tools that service users can use, not a login user's PATH.
export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
missing=()
for tool in gcc make pkg-config git curl tar node sudo visudo flatpak-builder \
    systemctl systemd-run loginctl journalctl dbus-send dbus-update-activation-environment \
    swaymsg swaybg Xwayland wayvnc xdotool xdg-open tesseract ss ps pgrep pkill \
    runuser flock useradd usermod userdel groupadd groupdel getent; do
  command -v "$tool" >/dev/null || missing+=("$tool")
done
# Service files and helpers use these paths literally.
for path in /usr/bin/{python3,sway,flatpak} /usr/sbin/nologin; do
  [ -x "$path" ] || missing+=("$path")
done
if ! pkg-config --exists wayland-client xkbcommon 2>/dev/null; then
  missing+=("Wayland and xkbcommon development files")
fi
if ! /usr/bin/python3 -I -c 'import ctypes, yaml; from gi.repository import Gio, GLib; ctypes.CDLL("libX11.so.6")' 2>/dev/null; then
  missing+=("Python 3 with PyYAML, PyGObject (Gio/GLib) and libX11")
fi
if ! tesseract --list-langs 2>/dev/null | grep -qx eng; then missing+=("Tesseract English data"); fi
if [ "${#missing[@]}" -gt 0 ]; then
  printf 'Missing prerequisite: %s\n' "${missing[@]}" >&2
  exit 1
fi
echo 'Preinstalled tool checks passed. Verify graphics, portals and systemd user sessions separately.'
