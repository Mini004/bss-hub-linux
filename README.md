<div align="center">

<img src="./docs/logo.svg" alt="BSS Hub logo" width="160">

# BSS Hub for Linux

**Run several Bee Swarm Simulator accounts on one Linux PC, each on its own screen, driven by Aurex or Revolution Macro.**

[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue.svg)](./LICENSE)
[![Platform: Linux](https://img.shields.io/badge/platform-Debian%20%7C%20Ubuntu%20%7C%20Mint-lightgrey.svg)](#supported-systems)
[![Release](https://img.shields.io/github/v/release/Mini004/bss-hub-linux?include_prereleases&label=release)](https://github.com/Mini004/bss-hub-linux/releases)
[![Support me on Patreon](https://img.shields.io/badge/Support%20me-Patreon-FF424D?logo=patreon&logoColor=white)](https://www.patreon.com/ATaddyjourney)

[Website](https://mini004.github.io/bss-hub-linux/) · [Beginner guide](https://mini004.github.io/bss-hub-linux/guide.html) · [Features](#features) · [Requirements](#requirements) · [Install](#download-and-install) · [Use](#using-the-hub) · [Support](#support)

</div>

BSS Hub is a web page at `http://localhost:8090` on your Linux PC. Every Roblox account gets its own
Linux user with its own headless desktop, so the accounts never fight over one mouse and keyboard. You
watch them all as live thumbnails, click one to control it in the browser, and pick the macro that
plays them: **Aurex** or **Revolution Macro**.

It is a keyboard and mouse macro setup, not a cheat: it reads screen pixels and client logs and never
reads or changes game memory. It is early software and can be buggy. Use accounts you are comfortable
automating.

## Features

- **One page for every account**: live thumbnails, in-game status, RAM use, and the PC's RAM, load and
  NVIDIA GPU.
- **A full screen per account in the browser** (noVNC): sign in, play, or set up the macro, with a
  **Macro** button to put the macro over the game and back.
- **Pick your macro on the page**: Aurex (free, open source, downloaded and checksum-checked for you)
  or Revolution Macro (upload the Linux Flatpak you downloaded). Change it any time for new accounts.
- **Revolution Macro on Cordial, several accounts at once.** Revo does not officially support Cordial
  yet. BSS Hub builds its own Cordial and lets Revo drive it, so every account runs its own Cordial
  with its own Revo.
- **Up to six accounts**, each with its own Linux user, Roblox sign-in and macro settings.
- **Private servers**: give each account its own private server link; **Rejoin** puts it back in.
  Links are write-only on the page and never shown again (Copy link copies an account's own link).
- **Aurex auto-rejoin** can reopen Roblox after about 30 seconds. On Revo, use **Rejoin** if the macro cannot recover.
- **Our own Cordial build**, compiled on your PC from Cordial v0.34.2 with our private-server join fix:
  the Roblox client every account uses.
- **Clean uninstall**: `sudo bash uninstall.sh` removes the hub, its accounts and their local data.

## Supported systems

| System | Status |
|---|---|
| Ubuntu 26.04 | v0.5.0 installed on a home server (GTX 960, driver 580). Both macros started. Recommended on NVIDIA. |
| Debian 13 | An earlier version ran on a real PC (RTX 3060 Ti). |
| Linux Mint 22 | v0.5.0 installed on Mint 22.3 in a test container without a graphics card. Both macros opened. No real Mint PC yet. |
| Debian 12, Ubuntu 24.04 | Offline coverage only. No real v0.5.0 install yet. |

The installer checks the OS version. See [VALIDATION.md](VALIDATION.md) for what each test covered.

### Other systemd distributions (experimental)

On x86-64 Linux with systemd, you can supply the native dependencies yourself.
The normal installer still uses APT on the supported systems above. On Arch, start
with an up-to-date system and a working graphics driver including Vulkan. To
install the host tools and check them before changing any hub state, run

```bash
mapfile -t packages < packages-arch.txt
sudo pacman -S --needed "${packages[@]}"
bash install.sh --check-preinstalled
```

On other distributions, use equivalent packages. The check looks for commands,
fixed executable paths, development files, Python modules and English OCR data.
It cannot test the graphics stack, portals, systemd user sessions or game login.
For NVIDIA, install driver 555 or newer and enable DRM modesetting through your
distribution. The driver installer here is only for the APT systems above.

To install after checking, use `sudo bash install.sh --preinstalled`. This still
creates Linux users, grants the hub access to sudo helpers, installs Flatpaks,
downloads build inputs and starts system services. Use a trusted machine where
all local users and processes can be trusted with the account screens. The hub
serves noVNC through its built-in bridge, so no standalone websockify is needed.
Reruns keep this choice. Uninstall leaves native packages to your package manager.
The Arch package list and Rust build have been checked, but a complete game
session on Arch has not been tested.

## Requirements

- A 64-bit (amd64) PC with a supported system or the experimental setup above, its desktop and graphics driver working, and
  systemd. AMD and Intel graphics need nothing extra.
- Any NVIDIA card needs driver **555 or newer**, even with integrated graphics. On supported APT systems, if needed, run
  `sudo bash nvidia-driver.sh` and reboot first. For older cards, see the [NVIDIA setup](GUIDE.md#2-prepare-the-pc).
- About **1.8 GB RAM per account**, macro included, plus the system. With an NVIDIA or AMD card and at least **2 GB of swap**,
  each account is held to 1.8 GB and the rest goes to swap. Without swap or on integrated graphics (no limit
  there: the game keeps its textures in RAM), allow about 2.5 GB per account.
- At least **25 GB free disk space** for sources, Flatpak SDKs and builds, and an internet connection.

## Download and install

1. Download **`bss-hub-linux.tar.gz`** from the [Releases page](https://github.com/Mini004/bss-hub-linux/releases)
   and extract it.
2. Open a terminal in the extracted folder and run:

   ```bash
   sudo bash install.sh
   ```

   On Debian without sudo: `su -c 'bash install.sh'`. The installer builds Cordial and the hub on your
   PC, so the first run takes a while. If it stops, fix the error it names and run it again.
3. Open **http://localhost:8090** and pick your macro:
   - **Use Aurex**: the hub downloads it from [Aurex's release](https://github.com/fenixJK/Aurex/releases).
   - **Use Revolution Macro**: download Revo's Linux Flatpak yourself, choose the file, click the button.
     After that the hub installs new Revo releases by itself, once a day.

Follow the [beginner guide](https://mini004.github.io/bss-hub-linux/guide.html) or use the
[full reference](GUIDE.md) for Debian and troubleshooting.

### Over SSH

1. On your own computer, connect to the Linux PC with the hub's page forwarded (put in your own `USER`
   and `IP`):

   ```bash
   ssh -L 8090:localhost:8090 USER@IP
   ```

2. In that session, download and install:

   ```bash
   wget https://github.com/Mini004/bss-hub-linux/releases/latest/download/bss-hub-linux.tar.gz
   tar -xzf bss-hub-linux.tar.gz
   cd bss-hub-linux && sudo bash install.sh
   ```

   If the connection drops during the build, reconnect and run the installer again.
3. Keep the session open and go to **http://localhost:8090** on your own computer. The hub accepts
   connections only from its own PC, so the page needs the open session. The accounts keep running
   without it.

A server without a desktop and a rented VPS without a graphics card are untested.

### From work, school or your phone

Want the hub at work or at school? [Tailscale](https://tailscale.com) opens it on your own phone or
laptop over a private network, with no open ports. Steps: [guide section 11](GUIDE.md#11-use-the-hub-away-from-home-tailscale)
or the [beginner guide](https://mini004.github.io/bss-hub-linux/guide.html#away). Never use
`tailscale funnel` for the hub: it has no password.

## Using the hub

1. Click **+ Add Cordial account** once per Roblox account. Each gets its own Linux user
   (`bss1`, `bss2`, ...) with the picked macro installed.
2. Click the account's thumbnail to open its **Screen**. In Cordial, click the Roblox button,
   **Download Roblox** if offered, and sign in yourself. Nothing copies a login between accounts.
3. Optional: **Server link** on the card sets its private server. Put the same link in the macro's settings.
4. **Rejoin** puts the account into Bee Swarm Simulator.
5. **Start Aurex** (or **Start Revo**) opens the macro. Set it up in Screen, press **Start** in it, and
   use **Macro** (or Ctrl+Alt+Backspace) to put the game back in front. Aurex types into the game only
   while the game has focus.

## Update, logs and uninstall

- **Update**: extract the new release and run `sudo bash install.sh` in it. Accounts, sign-ins, links
  and macro settings stay.
- **Logs**: install output is `/var/log/bss-debian-revo-install.log`; the hub's is
  `sudo journalctl -u bss-hub`; Aurex's auto-rejoin is `sudo journalctl -u aurex-keep`. For account N,
  find its UID with `id -u bssN`, then `sudo journalctl _UID=UID`. Keep logs and sign-in files private.
- **After an NVIDIA driver update**: reboot, then run `sudo bash gpu-setup.sh`.
- **Uninstall**: `sudo bash uninstall.sh` and type REMOVE once. It deletes the accounts it created and
  their homes, services, bundles and builds. Added packages are removed if safe to remove. Delete
  the unpacked folder yourself.

## Technical notes

The hub (`bss-hub`, Rust) runs as `bsshub` and listens only on `127.0.0.1:8090`. It calls fixed root
helpers through sudo (`bss-ctl`, `account-new`, `macro-pick`); thumbnails run as the account's own user.
Every POST needs the header `X-BSS: 1`, so another website cannot press the buttons. Each account has
linger, a headless 1280x720 sway session, wayvnc on loopback (plus websockify on APT installs); the hub bridges noVNC to
wayvnc. noVNC 1.6 is downloaded with its recorded checksum.

`macro-pick` keeps the choice in `/etc/bss/macro`. Aurex 0.5.2's Flatpak is downloaded from its GitHub
release and checked against its published SHA-256; an uploaded Revo file is streamed to `macro-pick`,
which stores it only if every byte arrived and it starts with Flatpak's bundle signature.

Both macros run the game on Xwayland with Sober's window class, which they recognise (`sober-window`).
For Revo, `revo-shim` answers Revo's Sober commands. For Aurex (X11 only), `aurex-openuri` stands in for
the desktop portal's OpenURI so Aurex's joins reach Cordial, `aurex-qurl.so` fixes the `roblox://` links
Qt refuses in Aurex 0.5.2, `aurex-close` closes the game when Aurex asks (sway ignores that request),
and `aurex-keep` rejoins a closed game. `cordial-arrive` moves the pointer while the game loads;
`seat-hold` keeps input devices present. One game per Linux user: the client's lock is kept.

With a render node, sway tries Vulkan first. If the screen fails to start, it retries with OpenGL.
Without a render node, it uses pixman. NVIDIA gets the loaded driver's matching Flatpak GL extension.
Cordial **v0.34.2** is built from upstream source with
`patch-151.py` and installed as a **master** Flatpak.

The BSS sources come from **0ca4ad4** with the changes in [PROVENANCE.md](PROVENANCE.md). That commit has
no Cargo.lock: the first install resolves dependencies and keeps the lock in
`/var/lib/bss/debian-revo/Cargo.lock` for reruns. See [CALLERS.md](CALLERS.md) and
[PACKAGE-CHECKS.md](PACKAGE-CHECKS.md).

## Support

BSS Hub is free. If it saves you time, you can support its development on
[Patreon](https://www.patreon.com/ATaddyjourney). Bugs and ideas go to
[Issues](https://github.com/Mini004/bss-hub-linux/issues).

## License

BSS Hub is free software under the **GNU General Public License v3.0** ([LICENSE](LICENSE)). It contains
code and data ported from Natro Macro (GPL-3.0), so anyone you give it to must also get its source under
the same license.

## Acknowledgements

- [Cordial](https://github.com/luohoa97/cordial) (GPL-3.0), the Roblox client each account runs.
- [Aurex](https://github.com/fenixJK/Aurex) (GPL-3.0), downloaded from its own release when you pick it.
- [Revolution Macro](https://github.com/nosyliam/revolution-macro), which you download yourself; it is
  not bundled or redistributed.
- [Natro Macro](https://github.com/NatroTeam/NatroMacro) (GPL-3.0), whose paths, patterns and pictures
  the hub's tools are ported from.
- [noVNC](https://github.com/novnc/noVNC), [wayvnc](https://github.com/any1/wayvnc) and
  [sway](https://github.com/swaywm/sway).

BSS Hub is not affiliated with Roblox, Onett or the authors of Aurex, Revolution Macro or Cordial.
