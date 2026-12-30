#!/usr/bin/env bash
set -euo pipefail
# Ubuntu 26.04's uutils sort and comm disagree on the order in other locales; comm then fails.
export LC_ALL=C.UTF-8
[ "$EUID" = 0 ] || { echo 'Run: sudo bash uninstall.sh' >&2; exit 1; }
STATE=/var/lib/bss/debian-revo
if [ ! -e "$STATE/owned" ]; then echo 'This bundle is not installed (or was already removed).'; exit 0; fi
exec 9>/run/lock/bss-debian-revo.lock
flock -n 9 || { echo 'Install or uninstall is running.' >&2; exit 1; }
read -r -p 'Remove this BSS install, its created accounts/homes, Revo and Aurex data, Cordial, builds and added packages? Type REMOVE: ' answer
[ "$answer" = REMOVE ] || { echo 'Cancelled.'; exit 0; }
export DEBIAN_FRONTEND=noninteractive NEEDRESTART_MODE=l
systemctl disable --now bss-hub.service aurex-keep.service bss-revo-update.timer 2>/dev/null || true
for unit in bss-revo-rust-build bss-revo-cordial-build bss-revo-wlroots-build; do systemctl stop "$unit.service" 2>/dev/null || true; done
# Only accounts with our recorded UID and expected home may be deleted.
for mark in "$STATE"/accounts/bss[1-6]; do
  [ -f "$mark" ] || continue
  u=${mark##*/}; uid=$(cat "$mark")
  if id "$u" >/dev/null 2>&1; then
    [ "$(id -u "$u")" = "$uid" ] && [ "$(getent passwd "$u" | cut -d: -f6)" = "/home/$u" ] || { echo "Ownership mismatch: $u; stopped." >&2; exit 1; }
    loginctl disable-linger "$u"
    loginctl terminate-user "$u" 2>/dev/null || true
    systemctl stop "user@$uid.service" 2>/dev/null || true
    userdel --remove "$u"
  fi
done
rm -f /etc/systemd/system/bss-hub.service /etc/systemd/system/aurex-keep.service /etc/systemd/system/bss-revo-update.{service,timer} /etc/sudoers.d/bsshub
systemctl daemon-reload
# Only recorded additions, never apps the owner installed later.
if command -v flatpak >/dev/null && [ -f "$STATE/flatpak-added" ]; then
  while IFS= read -r ref; do
    if [ -n "$ref" ] && flatpak info --system "$ref" >/dev/null 2>&1; then flatpak uninstall --system --noninteractive -y "$ref"; fi
  done < <(grep -vxFf "$STATE/flatpak-before" "$STATE/flatpak-added" | sort -u)
  if [ -e "$STATE/flathub-created" ]; then
    if [ -z "$(flatpak list --system --columns=origin | grep -x flathub || true)" ]; then flatpak remote-delete --system flathub; fi
  fi
fi
for u in bssbuild bsshub; do
  [ -f "$STATE/$u.uid" ] || continue
  if id "$u" >/dev/null 2>&1; then
    [ "$(id -u "$u")" = "$(cat "$STATE/$u.uid")" ] && [ "$(getent passwd "$u" | cut -d: -f6)" = "/var/lib/$u" ] || { echo "Ownership mismatch: $u" >&2; exit 1; }
    loginctl terminate-user "$u" 2>/dev/null || true
    userdel --remove "$u"
  fi
done
getent group bssalts >/dev/null && groupdel bssalts || true
for group in render video; do
  if [ -f "$STATE/$group.gid" ] && getent group "$group" >/dev/null; then
    if [ "$(getent group "$group" | cut -d: -f3)" = "$(cat "$STATE/$group.gid")" ] && [ -z "$(getent group "$group" | cut -d: -f4)" ]; then groupdel "$group"; fi
  fi
done
rm -f /usr/local/bin/bss-hub /usr/local/bin/bssctl /usr/local/sbin/revo-alt[1-6] /usr/local/sbin/aurex-alt[1-6] /run/aurex-stopped-[1-6]
rm -rf /usr/local/lib/bss /usr/local/share/bss /etc/bss
rm -f /var/lib/bss/RevolutionMacro.flatpak /var/lib/bss/revo-github.sha256 /var/lib/bss/revo-applied.sha256 /var/log/bss-debian-revo-install.log
rm -rf /var/lib/bss/aurex /var/lib/bss/update
# NVIDIA modesetting, only if gpu-setup.sh turned it on (takes effect after the next reboot).
if [ -e "$STATE/modeset-created" ]; then
  rm -f /etc/modprobe.d/bss-nvidia-drm-modeset.conf
  update-initramfs -u || true
fi
# Purge only packages that were absent before installation. No autoremove.
added=()
if [ ! -e "$STATE/preinstalled" ] && [ -s "$STATE/apt-added" ]; then
  # apt-before too: installs before v0.5.0 on Ubuntu 26.04 could record packages that were already there.
  [ -s "$STATE/apt-before" ] || { echo 'No list of the packages from before the install; purging none.' >&2; : > "$STATE/apt-added"; }
  mapfile -t added < <(grep -vxFf "$STATE/apt-before" "$STATE/apt-added" | sort -u)
fi
if [ "${#added[@]}" -gt 0 ]; then
  # A package installed later that depends on one of ours would be purged too: then purge nothing.
  extra=$(comm -23 <(apt-get -s purge "${added[@]}" | awk '/^Purg /{sub(/:.*/,"",$2); print $2}' | sort -u) \
    <(printf '%s\n' "${added[@]}" | sed 's/:.*//' | sort -u))
  if [ -n "$extra" ]; then
    echo "Packages kept: purging them would also remove $(echo $extra). Remove by hand if wanted: ${added[*]}" >&2
  else
    apt-get -o DPkg::Lock::Timeout=900 purge -y "${added[@]}"
  fi
fi
rm -rf /var/lib/bss/debian-revo
rmdir /var/lib/bss 2>/dev/null || true
echo 'BSS removed. The unpacked installer bundle is yours to delete.'
