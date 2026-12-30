#!/usr/bin/env bash
# NVIDIA only. Installs a driver the hub works with, before install.sh:
#   sudo bash nvidia-driver.sh            install it (or say the loaded one is fine), then reboot
#   sudo bash nvidia-driver.sh --dry-run  show what it would install, change nothing
#   bash nvidia-driver.sh --check         install.sh: exit 1 if an NVIDIA card has no driver or one below 555
# A right driver is 555 or newer (older ones freeze the game on Xwayland, which Revo and Aurex need;
# Debian 13 + RTX 3060 Ti, 2026-12-08), has its org.freedesktop.Platform.GL.nvidia extension on
# Flathub (the games are Flatpaks), and has DRM modesetting on (each account's sway renders with Vulkan).
# Debian 13 ships 550 and Debian 12 535, so on Debian this takes NVIDIA's own repository, pinned to one
# version so an apt upgrade cannot swap the driver under running games (2026-12-07). Ubuntu and Mint
# get ubuntu-drivers' recommended driver.
# NVIDIA_VERSION_FILE (another /proc/driver/nvidia/version) and NVIDIA_CARDS (device IDs): offline test only.
set -euo pipefail
B=$(cd -- "$(dirname -- "$0")" && pwd)
mode=${1:-install}
case "$mode" in install|--dry-run|--check|--check-system) ;; *) echo 'Usage: sudo bash nvidia-driver.sh [--dry-run]' >&2; exit 2 ;; esac

cards=()  # PCI device IDs of NVIDIA display controllers (class 0300 VGA, 0302 3D)
for d in /sys/bus/pci/devices/*; do
  [ "$(cat "$d/vendor" 2>/dev/null)" = 0x10de ] || continue
  case "$(cat "$d/class")" in 0x0300*|0x0302*) cards+=("$(cat "$d/device")") ;; esac
done
[ -z "${NVIDIA_CARDS:-}" ] || read -r -a cards <<< "$NVIDIA_CARDS"
vfile=${NVIDIA_VERSION_FILE:-/proc/driver/nvidia/version}
loaded=
if [ -r "$vfile" ]; then
  loaded=$(awk 'NR==1 {for(i=1;i<=NF;i++) if($i ~ /^[0-9]+\.[0-9]+(\.[0-9]+)?$/) {print $i; exit}}' "$vfile")
fi
fine() { [ -n "$loaded" ] && [ "${loaded%%.*}" -ge 555 ]; }

if [ "$mode" = --check ] || [ "$mode" = --check-system ]; then
  if [ ${#cards[@]} -gt 0 ] && ! fine; then
    echo "NVIDIA card found, but the loaded driver is ${loaded:-none}. The games need 555 or newer." >&2
    if [ "$mode" = --check-system ]; then
      echo 'Install a supported NVIDIA driver with your distribution, then reboot.' >&2
    else
      echo 'Run: sudo bash nvidia-driver.sh   then reboot and run install.sh again.' >&2
    fi
    exit 1
  fi
  # Some distributions restrict reads of the module parameter to root.
  if [ "$mode" = --check-system ] && [ -n "$loaded" ] && [ "$EUID" = 0 ] &&
      [ "$(cat /sys/module/nvidia_drm/parameters/modeset 2>/dev/null || echo N)" != Y ]; then
    echo 'Enable NVIDIA DRM modesetting using your distribution and reboot first.' >&2
    exit 1
  fi
  exit 0
fi
[ "$EUID" = 0 ] || { echo 'Run: sudo bash nvidia-driver.sh' >&2; exit 1; }
[ ${#cards[@]} -gt 0 ] || { echo 'No NVIDIA card found. AMD and Intel graphics need nothing from this script.'; exit 0; }
. "$B/distro.sh"
export DEBIAN_FRONTEND=noninteractive NEEDRESTART_MODE=l
apt_get() { apt-get -o DPkg::Lock::Timeout=900 "$@"; }
on_flathub() { curl -sf -o /dev/null "https://dl.flathub.org/repo/refs/heads/runtime/org.freedesktop.Platform.GL.nvidia-${1//./-}/x86_64/1.4"; }
# Only the old driver's packages may go. Anything else (the desktop, Xorg) means a conflict: stop first.
safe_install() {
  local gone
  gone=$(apt-get -s install "$@" | awk '/^Remv /{print $2}' | grep -vE 'nvidia|cuda|nvcuvid|nvoptix|xnvctrl|^glx-|update-glx' || true)
  if [ -n "$gone" ]; then
    echo "Stopped: installing the driver would also remove $(echo $gone). Ask for help." >&2
    exit 1
  fi
  apt_get install -y "$@"
}
modeset_conf() { grep -rqsE '^\s*options\s+nvidia[-_]drm\b.*\bmodeset=1' /etc/modprobe.d /usr/lib/modprobe.d /lib/modprobe.d; }

if fine; then
  echo "Loaded NVIDIA driver $loaded is 555 or newer: no driver change."
else
  echo "NVIDIA card found, loaded driver: ${loaded:-none}. Looking for 555 or newer on $distro."
  apt_get update
  command -v curl >/dev/null || apt_get install -y curl ca-certificates
  if [ -n "${UBUNTU_CODENAME:-}" ]; then
    command -v ubuntu-drivers >/dev/null || apt_get install -y ubuntu-drivers-common
    pkg=$(ubuntu-drivers devices 2>/dev/null | awk '/^driver/ && / recommended/ {print $3; exit}')
    [ -n "$pkg" ] || { echo 'ubuntu-drivers recommends no NVIDIA driver for this card.' >&2; exit 1; }
    ver=$(apt-cache policy "$pkg" | awk '/Candidate:/ {print $2}')
    ver=${ver#*:}; ver=${ver%%-*}
    [[ "$ver" =~ ^[0-9]+\.[0-9]+ ]] && [ "${ver%%.*}" -ge 555 ] || { echo "Recommended $pkg ($ver) is older than 555." >&2; exit 1; }
    on_flathub "$ver" || { echo "Flathub has no graphics extension for $pkg $ver yet. Try again in a few days." >&2; exit 1; }
    echo "Driver: $pkg $ver (ubuntu-drivers' recommendation; Flathub has its extension)."
    [ "$mode" = install ] || { echo 'Dry run: nothing changed.'; exit 0; }
    ubuntu-drivers install
  else
    # Turing (GTX 16, RTX 20) and newer have device IDs from 0x1e00 and run NVIDIA's open kernel
    # modules. Older cards need the closed ones, whose last branch, 580, is only in the Debian 12 repo.
    old=
    for c in "${cards[@]}"; do [ $((c)) -ge $((0x1e00)) ] || old=1; done
    if [ -n "$old" ]; then
      if [ "$VERSION_ID" != 12 ]; then
        echo 'This NVIDIA card is older than RTX 20 / GTX 16. NVIDIA has no driver 555+ for it on Debian 13.' >&2
        echo 'Use Ubuntu 26.04, Ubuntu 24.04 or Linux Mint 22 instead: their driver 580 supports it.' >&2
        exit 1
      fi
      pkgs=(nvidia-driver nvidia-kernel-dkms); branch='580\.'
    else
      pkgs=(nvidia-open); branch=
    fi
    if ! dpkg -s cuda-keyring >/dev/null 2>&1; then
      [ "$mode" = install ] || { echo "Dry run: would add NVIDIA's repository for debian$VERSION_ID, then install ${pkgs[*]}."; exit 0; }
      tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
      curl -fL --proto '=https' -o "$tmp/cuda-keyring.deb" \
        "https://developer.download.nvidia.com/compute/cuda/repos/debian$VERSION_ID/x86_64/cuda-keyring_1.1-1_all.deb"
      dpkg -i "$tmp/cuda-keyring.deb"
      apt_get update
    fi
    ver=
    for v in $(apt-cache madison "${pkgs[0]}" | awk '{print $3}' | sed 's/^[0-9]*://; s/-.*//' | grep -E "^${branch}" | sort -uVr); do
      if [ "${v%%.*}" -ge 555 ] && apt-cache show "nvidia-driver-pinning-$v" >/dev/null 2>&1 && on_flathub "$v"; then ver=$v; break; fi
    done
    [ -n "$ver" ] || { echo "No driver in NVIDIA's repository has its Flathub extension yet. Try again in a few days." >&2; exit 1; }
    echo "Driver: ${pkgs[*]} $ver from NVIDIA's repository, pinned to that version (Flathub has its extension)."
    [ "$mode" = install ] || { echo 'Dry run: nothing changed.'; exit 0; }
    safe_install "nvidia-driver-pinning-$ver"
    safe_install linux-headers-amd64 "${pkgs[@]}"
    # Replacing Debian's driver can leave NVIDIA's nouveau blacklist under its dpkg name.
    if [ ! -e /etc/modprobe.d/nvidia.conf ] && [ -e /etc/modprobe.d/nvidia.conf.dpkg-new ]; then
      mv /etc/modprobe.d/nvidia.conf.dpkg-new /etc/modprobe.d/nvidia.conf
    fi
    command -v mokutil >/dev/null || apt_get install -y mokutil
    dkms status | grep -q "$ver.*installed" || echo "WARNING: dkms does not list driver $ver as installed for a kernel. See: sudo dkms status" >&2
    # The dkms-built module only loads with Secure Boot on once its signing key is enrolled.
    if mokutil --sb-state 2>/dev/null | grep -q enabled && [ -e /var/lib/dkms/mok.pub ] \
        && ! mokutil --test-key /var/lib/dkms/mok.pub 2>/dev/null | grep -q 'already enrolled'; then
      echo 'Secure Boot is on. Choose a one-time password now. After the reboot a blue screen asks for it:'
      echo 'Enroll MOK, Continue, Yes, type the password, Reboot.'
      mokutil --import /var/lib/dkms/mok.pub
    fi
  fi
fi
[ "$mode" = install ] || { echo 'Dry run: nothing changed.'; exit 0; }
if [ "$(cat /sys/module/nvidia_drm/parameters/modeset 2>/dev/null || echo N)" != Y ] && ! modeset_conf; then
  echo 'options nvidia-drm modeset=1' > /etc/modprobe.d/bss-nvidia-drm-modeset.conf
  echo 'Turned on NVIDIA DRM modesetting (nvidia-drm modeset=1).'
  if command -v update-initramfs >/dev/null; then update-initramfs -u; fi
fi
if fine && [ "$(cat /sys/module/nvidia_drm/parameters/modeset 2>/dev/null || echo N)" = Y ]; then
  echo 'NVIDIA is ready. Next: sudo bash install.sh'
else
  echo 'Reboot now. Then check that this shows 555 or newer:  cat /proc/driver/nvidia/version'
  echo 'Then run: sudo bash install.sh'
fi
