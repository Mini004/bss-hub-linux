# Old-system call closure

All repository files below were exported from 0ca4ad4, then adapted only in this
bundle. `server/NAME` installs as `/usr/local/lib/bss/NAME` unless noted.

| Caller | Required files / binaries | Supply |
|---|---|---|
| systemd hub unit | bss-hub | `source/bss-macro/crates/hub`, built by install.sh to `/usr/local/bin` |
| bss-hub | bss-ctl, account-new, bssctl thumb | `server/bss-ctl`, `server/account-new`, `crates/ctl` built to `/usr/local/bin/bssctl` |
| bss-hub Screen | wayvnc; noVNC vnc.html + JS | `wayvnc` package; pinned noVNC 1.6 downloaded by install.sh, `server/novnc/bss-revo.js` |
| bss-hub GPU status | nvidia-smi | Optional host NVIDIA driver tool; absent on Mesa is handled by the hub |
| account-new | instance-new.sh, cordial-env, revo-setup, Cordial | all in `server/`; Cordial built by build-cordial.sh |
| instance-new.sh | sway, wayvnc, websockify, seat-hold | Debian packages; `server/seat-hold`; Debian 12 isolated library from build-wlroots.sh |
| sway config | seat-hold; revo-altN toggle; dbus-update-activation-environment | `server/seat-hold`; `server/revo-alt1` installed in `/usr/local/sbin`, aliases created by revo-setup; dbus-x11 package |
| seat-hold | bssctl seat-hold | `crates/ctl`, built by install.sh |
| bss-ctl | cordial-env, Cordial, sober-window, bssctl nav arrive, revo-altN | `server/cordial-env`, `server/sober-window`, `server/revo-alt1`; local builds |
| revo-setup | Revo bundle, revo-altN, revo-bin aliases | Owner supplies `/var/lib/bss/RevolutionMacro.flatpak`; install.sh installs `server/revo-alt1` and aliases flatpak/xdg-open/pgrep/pkill to `server/revo-shim` |
| revo-altN | RevolutionMacro Flatpak, swaymsg, python3, systemd-run | Owner-supplied Flatpak installed by revo-setup; Debian packages |
| revo-shim | cordial-join, cordial-hop, xdotool, real flatpak/xdg-open/pgrep/pkill | `server/cordial-join`, `server/cordial-hop`; packages |
| cordial-join | cordial-env, Cordial, sober-window, cordial-arrive | all supplied in `server/`, plus local Cordial build |
| cordial-hop | python3 socket helper, xdotool, cordial-arrive | Embedded Python; packages; `server/cordial-arrive` |
| cordial-arrive | bssctl nav wait, flatpak kill | `crates/ctl`; Flatpak package |
| bssctl | tesseract; Wayland protocols; reference assets | tesseract-ocr + eng; crates wl/vision/path; bundled assets, converted paths/patterns, Natro v1.1.2 pictures extracted during installation |
| build-cordial.sh | git/submodules, patch-151.py, Flatpak builder + release manifest/SDKs | Public Cordial v0.34.2 source downloaded on destination; `server/cordial/patch-151.py`; Debian/Flathub tools |

The old bss-ctl and revo helpers retain Sober compatibility branches. This bundle
creates **Cordial** accounts only and does not install Sober. Those branches
are unreachable for accounts created here unless an owner changes their runtime
files manually. No lock is changed or bypassed.

Standard utilities are supplied by bash/coreutils/grep/sed/gawk-or-mawk/findutils,
util-linux, procps, passwd, iproute2, sudo, systemd and systemd-container. The
base Debian installation supplies the essential packages; packages.txt explicitly
lists the additional commands and build dependencies. Revo itself is the one
required proprietary binary deliberately absent from the bundle.
