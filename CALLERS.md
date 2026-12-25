# Old-system call closure

All repository files below were exported from 0ca4ad4, then adapted only in this
bundle. `server/NAME` installs as `/usr/local/lib/bss/NAME` unless noted.

| Caller | Required files / binaries | Supply |
|---|---|---|
| systemd hub unit | bss-hub | `source/bss-macro/crates/hub`, built by install.sh to `/usr/local/bin` |
| bss-hub | bss-ctl, account-new, macro-pick, bssctl thumb | `server/bss-ctl`, `server/account-new`, `server/macro-pick`, `crates/ctl` built to `/usr/local/bin/bssctl` |
| macro-pick | Aurex release download, sha256sum, cmp | `curl` package; Aurex 0.5.2's Linux Flatpak from github.com/fenixJK/Aurex, pinned SHA-256; coreutils, diffutils |
| bss-hub Screen | wayvnc; noVNC vnc.html + JS | `wayvnc` package; pinned noVNC 1.6 downloaded by install.sh, `server/novnc/bss-revo.js` |
| bss-hub GPU status | nvidia-smi | Optional host NVIDIA driver tool; absent on Mesa is handled by the hub |
| account-new | macro-pick, instance-new.sh, cordial-env, revo-setup or aurex-setup, Cordial | all in `server/` (`server/aurex/` installs as `/usr/local/lib/bss/aurex/`); Cordial built by build-cordial.sh |
| aurex-setup | Aurex bundle, aurex-altN, aurex-openuri, aurex-qurl.c, gcc, dbus-send | `/var/lib/bss/aurex/Aurex.flatpak` from macro-pick; `server/aurex/`; build-essential, dbus packages |
| aurex-altN | Aurex Flatpak, swaymsg, python3, aurex-close | Flatpak installed by aurex-setup; `/usr/local/sbin/aurex-altN` links made by aurex-setup to `server/aurex/aurex-alt` |
| aurex-openuri | python3-gi (GLib D-Bus), Aurex's cordial-hop and cordial-join | python3-gi package; `server/aurex/` |
| aurex-ctl, aurex-keep | Aurex's cordial-join, bss-ctl, aurex-altN | `server/aurex/`, `system/aurex-keep.service` |
| instance-new.sh | sway, wayvnc, websockify, seat-hold, mem-cap | Debian packages; `server/seat-hold`, `server/mem-cap`; Debian 12 isolated library from build-wlroots.sh |
| sway config | seat-hold; revo-altN toggle; dbus-update-activation-environment | `server/seat-hold`; `server/revo-alt1` installed in `/usr/local/sbin`, aliases created by revo-setup; dbus-x11 package |
| seat-hold | bssctl seat-hold | `crates/ctl`, built by install.sh |
| bss-ctl | cordial-env, Cordial, sober-window, bssctl nav arrive, revo-altN, aurex-ctl | `server/cordial-env`, `server/sober-window`, `server/revo-alt1`, `server/aurex/aurex-ctl`; local builds |
| revo-setup | Revo bundle, revo-altN, revo-bin aliases | Owner uploads it on the hub page (macro-pick stores `/var/lib/bss/RevolutionMacro.flatpak`); install.sh installs `server/revo-alt1` and aliases flatpak/xdg-open/pgrep/pkill to `server/revo-shim` |
| revo-update | GitHub API (nosyliam/revolution-macro latest release), curl, python3, flatpak | Daily by `system/bss-revo-update.timer`; macro-pick runs `revo-update apply` after an upload; stores `/var/lib/bss/RevolutionMacro.flatpak` only when it matches GitHub's sha256 |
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
lists the additional commands and build dependencies. Neither macro is shipped: Aurex
is downloaded from its own release when picked, and Revo, proprietary, is uploaded by
its owner.
