#!/usr/bin/env bash
# Run again after changing the host NVIDIA driver (and rebooting).
set -euo pipefail
[ "$EUID" = 0 ] || { echo 'Run with sudo.' >&2; exit 1; }
if [ -r /proc/driver/nvidia/version ]; then
  version=$(awk 'NR==1 {for(i=1;i<=NF;i++) if($i ~ /^[0-9]+\.[0-9]+(\.[0-9]+)?$/) {print $i; exit}}' /proc/driver/nvidia/version)
  [[ "$version" =~ ^[0-9]+\.[0-9]+(\.[0-9]+)?$ ]] || { echo 'Cannot read loaded NVIDIA driver version.' >&2; exit 1; }
  extension=org.freedesktop.Platform.GL.nvidia-${version//./-}
  # NVIDIA GL extensions use branch 1.4 even with the GNOME runtime.
  had_extension=no
  flatpak info --system "$extension//1.4" >/dev/null 2>&1 && had_extension=yes
  flatpak install --system --noninteractive -y flathub "$extension//1.4" || {
    echo "Missing matching Flatpak extension for loaded driver $version. Check Flathub or use a supported host driver, reboot, then rerun." >&2
    exit 1
  }
  flatpak info --system "$extension//1.4" >/dev/null
  if [ "$had_extension" = no ] && [ -e /var/lib/bss/debian-revo/owned ]; then
    flatpak info --system --show-ref "$extension//1.4" >> /var/lib/bss/debian-revo/flatpak-added
  fi
  echo "NVIDIA: system Flatpak extension $extension installed for Cordial."
  # Revo needs the game on Xwayland. Below 555 (no explicit sync) the game there floods the kernel log
  # with nv_drm_revoke_modeset_permission warnings and freezes when its window changes, which the Revo
  # button does. 620.70.10 from NVIDIA's repository fixed both (Debian 13 + RTX 3060 Ti, 2026-12-08).
  if [ "${version%%.*}" -lt 555 ]; then
    echo "WARNING: NVIDIA driver $version is older than 555. With Revo the game freezes. GUIDE.md section 2 shows the upgrade." >&2
  fi
  # Each alt's headless sway uses wlroots' Vulkan renderer, which needs VK_EXT_external_memory_dma_buf.
  # NVIDIA only offers it with DRM modesetting, which driver 550 leaves off: sway then exits with
  # "Failed to create renderer" and the card says "session down" (Debian 13 + RTX 3060 Ti, 2026-12-08).
  if [ "$(cat /sys/module/nvidia_drm/parameters/modeset 2>/dev/null || echo N)" != Y ]; then
    if [ -e /var/lib/bss/debian-revo/preinstalled ]; then
      echo 'Enable NVIDIA DRM modesetting using your distribution and reboot first.' >&2
      exit 1
    fi
    if ! grep -rqsE '^\s*options\s+nvidia[-_]drm\b.*\bmodeset=1' /etc/modprobe.d; then
      echo 'options nvidia-drm modeset=1' > /etc/modprobe.d/bss-nvidia-drm-modeset.conf
      if [ -e /var/lib/bss/debian-revo/owned ]; then touch /var/lib/bss/debian-revo/modeset-created; fi
    fi
    if command -v update-initramfs >/dev/null; then update-initramfs -u; fi
    touch /run/bss-reboot-needed
    echo 'NVIDIA: turned on DRM modesetting (nvidia-drm modeset=1). Reboot before adding accounts.' >&2
  fi
elif grep -q '^nouveau ' /proc/modules; then
  echo 'WARNING: nouveau detected. The old Vulkan sway setup may fail; install a supported NVIDIA proprietary driver using Debian tools and reboot.' >&2
else
  echo 'AMD/Intel/Mesa: no extra Flatpak driver extension required.'
fi
