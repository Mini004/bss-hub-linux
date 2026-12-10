# BSS Hub for Linux (Revo / Vic Hop)

This is the old BSS hub: a local screen viewer, with Revolution Macro (Revo)
driving each account through Cordial.
It is a keyboard/mouse macro, not a cheat. It can be buggy. Use accounts you are
comfortable automating. This bundle contains no Revo, Roblox build or login.
See the [step-by-step guide](GUIDE.md) for setup, daily use and troubleshooting.

1. Boot **64-bit Debian 12 or 13, Ubuntu 24.04 or 26.04, or Linux Mint 22**
   on the PC, with its desktop and graphics driver working. On NVIDIA, Revo needs
   driver 555 or newer (Debian ships 550, see GUIDE.md section 2 step 7; Ubuntu and
   Mint offer newer ones in their driver tool). Allow about **2.5 GB RAM per
   account**, plus system and build space.
   Revo can use additional RAM (its limit here is 1.8 GB). Allow at least 25 GB
   free disk space for sources, Flatpak SDKs and builds. Internet is needed.
2. Open a terminal in this folder and run `sudo bash install.sh`. On Debian
   without sudo, use `su -c 'bash install.sh'` from this folder. Installation
   downloads dependencies and builds Cordial and the two BSS binaries locally.
   It may take a while. If it stops, fix the reported error and run it again.
3. Download **Revolution Macro's Linux Flatpak** yourself from its official
   download page. The free version is enough for the Vic Hop relay; you do not
   need to log in to Revo. Put the file here before adding accounts:

   ```sh
   sudo install -m 644 /path/to/your/download.flatpak /var/lib/bss/RevolutionMacro.flatpak
   ```

4. Open **http://localhost:8090** on this PC. Click **+ Add Cordial account**
   once per Roblox account (up to six). Each gets its own Linux user, `bss1`,
   `bss2`, etc. Click its screen thumbnail to open **Screen**.
5. In each Screen, click Cordial's Roblox button and **Download Roblox** if
   offered. Sign in yourself and finish any verification. Nothing copies a login
   from another account. Set its **Server link** on the hub if needed.
6. Click **Start Revo** on that account's card. Use **Revo** in the Screen's
   side panel to show/hide it (also Ctrl+Alt+Backspace). Set Revo up separately
   on each alt: configure **Vic Hop**, its Main/Searcher role and relay settings,
   then press Start in Revo.

Logs: install output is `/var/log/bss-debian-revo-install.log`; hub output is
`sudo journalctl -u bss-hub`. For alt N, find its UID with `id -u bssN`, then
`sudo journalctl _UID=UID` (substitute the number). Join/relay notes are
`/run/user/UID/bss-revo-shim.log`. Keep logs and sign-in files private.

If accounts were added before Revo was supplied, run
`sudo /usr/local/lib/bss/revo-setup N` for each one, then Rejoin.
After updating an NVIDIA driver, reboot and run `sudo bash gpu-setup.sh`.

To remove the installation, run **`sudo bash uninstall.sh`** and type REMOVE
once. This deletes the created accounts and their homes, units, helpers, assets,
Cordial, Revo's copied bundle and per-user installations, build sources and
toolchain, and packages/Flatpak refs recorded as added by this installer.
Pre-existing packages are kept. Delete this unpacked folder yourself afterward.

## Technical notes

The hub runs as `bsshub`, listening only on `127.0.0.1:8090`. It calls fixed
root helpers through sudo; thumbnails run as the relevant alt. Each alt has
linger, a headless 1280x720 sway session, wayvnc and websockify on loopback.
The hub bridges noVNC directly to wayvnc. noVNC 1.6 is downloaded with its
recorded checksum into the private BSS asset tree.

The old renderer settings are retained: `WLR_BACKENDS=headless`,
`WLR_LIBINPUT_NO_DEVICES=1`, `WLR_HEADLESS_OUTPUTS=1`. With
`/dev/dri/renderD128`, sway uses `WLR_RENDERER=vulkan`,
`WLR_RENDER_DRM_DEVICE=/dev/dri/renderD128` and `--unsupported-gpu`.
Without it, sway uses `WLR_RENDERER=pixman`. AMD/Intel need no extra Flatpak
extension; NVIDIA gets the loaded driver's matching system GL extension.
Multiple GPUs still use that first render node, as the original did.
Debian 12 needs an isolated ABI-compatible wlroots 0.15.1 build with Vulkan;
its alt units alone get that library path. Its older wayvnc omits the unsupported
log-level argument. Debian 13, Ubuntu 24.04/26.04 and Mint 22 use their
distro stack (`distro.sh` lists what the installer accepts).

Revo setup enables Xwayland, puts the game on X11, renames Cordial's game window
to the class Revo recognises and puts `revo-shim` first in each alt's host PATH.
The shim sends ordinary launch/deep-link commands to Cordial, including in-place
hops. `cordial-arrive` moves the pointer while loading; `seat-hold` keeps input
devices present. The game keeps its single-instance lock: one game per Linux
user. The macro reads screen pixels and client logs, not game memory.

Cordial **v0.34.2**, built from upstream source with `patch-151.py`, is installed
as a **master** Flatpak. Its release manifest supplies SDK/runtime versions.
On Flatpak 1.14 only its unsupported gamepad permission is omitted; keyboard and
mouse do not require it. No alternate graphics patch is applied.

The BSS sources and helper scripts come from **0ca4ad4**, with the portability
changes recorded in `PROVENANCE.md`. That commit contains **no Cargo.lock**;
the first install resolves dependencies and saves the lock in
`/var/lib/bss/debian-revo/Cargo.lock` for reruns. This is not a reproducible
dependency snapshot of the old machine. Debian builds, GPU behaviour and sign-in
still need a real-PC test. See `CALLERS.md` and `PACKAGE-CHECKS.md`.
