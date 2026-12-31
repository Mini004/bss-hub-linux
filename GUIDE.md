# BSS Hub on Debian, Ubuntu or Linux Mint

New to Linux? Start with the [beginner guide](https://mini004.github.io/bss-hub-linux/guide.html).
Use this reference for Debian, NVIDIA and troubleshooting.

## 1. What this bundle does

1. **Get to know the hub.** BSS Hub is a web page at `http://localhost:8090`
   on your Linux PC. Each Roblox account gets a separate Linux user, from
   `bss1` to `bss6`. Each user has a headless sway session. That means it has
   its own desktop without needing another monitor. wayvnc sends that desktop
   to noVNC, the browser viewer called Screen in this guide.

   The installer builds Cordial, the Roblox client. On the hub page you pick
   the macro your accounts use: **Aurex** (free and open source; the hub
   downloads it) or **Revolution Macro** (Revo; you upload its Linux Flatpak).
   The macro drives the game with keyboard and mouse input. The bundle reads
   screen pixels and client logs. It does not read or modify game memory. The
   **Macro** button in Screen sends **Ctrl+Alt+Backspace** to bring the macro
   over the game or put it back underneath.

   **How to check it worked**

   After setup, you can see an account's thumbnail
   in the hub and operate its desktop in Screen. Ubuntu 26.04 ran v0.5.0 on
   a real PC. Debian 13 ran an earlier version. Mint 22.3 ran it in a test
   container. Debian 12 and Ubuntu 24.04 have only offline coverage.
   [Validation notes](VALIDATION.md)

2. **Check the PC before installing.** Use 64-bit Debian 12 or 13, Ubuntu
   24.04 or 26.04, or Linux Mint 22, with a working desktop and
   graphics driver. Allow about **1.8 GB RAM per account**, macro included,
   plus system and build space. With an NVIDIA or AMD graphics card and at
   least **2 GB of swap** (most installs have a swap file; `swapon --show`
   lists it), each account is held to 1.8 GB and the rest goes to swap.
   On integrated graphics (Intel, AMD laptop chips) the game keeps its
   textures in RAM, so accounts get no limit: allow about 2.5 GB per
   account, the same as without swap. Allow at least **25 GB of free disk space** for sources, Flatpak
   SDKs and builds. Installation may take a while because it builds software
   on your PC.

   The installer handles the differences between releases. On Debian 12 it
   builds an isolated Vulkan-enabled wlroots 0.15.1 for the account sessions
   and omits the logging option that the older wayvnc lacks. Your desktop keeps
   its own libraries. Debian 13 uses the sway and wayvnc packages as supplied
   by Debian. With Flatpak 1.14, the installer also drops Cordial's unsupported
   gamepad permission. Keyboard and mouse still work with that permission
   omitted. Ubuntu and Mint use their own sway and wayvnc packages.

   **On NVIDIA, prefer Ubuntu 26.04.** Ubuntu 24.04 and Mint 22
   have sway 1.9 and Xwayland 23.2, which lack explicit sync. There Revo may
   freeze the game the way NVIDIA driver 550 did (section 8.9). This is
   untested. Intel and AMD graphics are not affected.

   Check the versions and disk space in a terminal.

   ```bash
   cat /etc/os-release
   ```

   ```bash
   dpkg --print-architecture
   ```

   ```bash
   df -h / /var/lib
   ```

   **How to check it worked**

   The system reports Debian 12 or 13, Ubuntu 24.04
   or 26.04, or Linux Mint 22, and `amd64`. Check the available disk space for `/` and `/var/lib`, and
   budget RAM for the accounts you plan to use.

## 2. Prepare the PC

1. **Connect to the internet.** The installer needs it to fetch packages,
   Flatpak runtimes and sources. Cordial also needs it to download Roblox
   and sign in.

2. **Set up sudo on Debian if needed.** If your sign-in user lacks sudo
   access, switch to root with the root password.

   ```bash
   su -
   ```

   If the sudo command is missing, install it from the root shell.

   ```bash
   apt install sudo
   ```

   Replace `USERNAME` with your Linux sign-in name.

   ```bash
   usermod -aG sudo USERNAME
   ```

   ```bash
   exit
   ```

   Sign out and back in for the group change. Section 3.3 also shows how to
   install from your root account.

3. **Check for NVIDIA graphics.** Linux Mint includes `inxi`. On Debian
   or Ubuntu, install it first if needed.

   ```bash
   sudo apt install inxi
   ```

   ```bash
   inxi -G
   ```

   Intel and AMD graphics need no extra driver setup here. Any NVIDIA
   display controller needs a loaded driver of **555 or newer**. This
   includes laptops with integrated graphics and a separate NVIDIA chip.

4. **Run the NVIDIA driver tool.** Download and unpack the bundle first
   (section 3, steps 1 and 2). Run the tool from that folder before installing
   BSS Hub.

   ```bash
   sudo bash nvidia-driver.sh
   ```

   On Ubuntu and Mint, the tool checks the driver recommended by
   `ubuntu-drivers`. On Debian, it can add NVIDIA's repository and pin a
   compatible driver with a matching Flathub extension. On Debian 12, it
   selects the 580 series for supported older cards. On Debian 13, the tool
   needs a Turing-class card or newer to install a driver. It accepts a
   driver of 555 or newer if one is already loaded. The tool also enables
   NVIDIA DRM modesetting when needed.

   With Secure Boot, you may be asked for a one-time password to enroll the
   driver signing key. Restart after the tool finishes. If the blue MOK
   screen appears, choose **Enroll MOK**, **Continue**, then **Yes**. Enter
   the one-time password and select **Reboot**.

   **How to check it worked**

   After the reboot, check that the driver is 555 or newer and modesetting
   prints `Y`.

   ```bash
   cat /proc/driver/nvidia/version
   ```

   ```bash
   sudo cat /sys/module/nvidia_drm/parameters/modeset
   ```

   If the tool reports a missing Flathub extension, wait for the matching
   extension before retrying. If Secure Boot blocked the module, check the
   build with `sudo dkms status` and check whether you enrolled the key.
   [Debian's Secure Boot instructions](https://wiki.debian.org/SecureBoot)

   If BSS Hub is already installed, follow step 8.5 after changing drivers.
   If a driver change on Debian leaves the desktop blank, press Ctrl+Alt+F3
   to sign in at a text console. These commands return to Debian's driver.
   This rollback is untested.

   ```bash
   sudo apt purge '~i~nnvidia' cuda-keyring
   ```

   ```bash
   sudo apt update && sudo apt install nvidia-driver nvidia-kernel-dkms nvidia-vulkan-icd firmware-misc-nonfree
   ```

   ```bash
   sudo reboot
   ```

## 3. Download and install

1. **Get the bundle.** Download `bss-hub-linux.tar.gz`. Open the archive in
   your file manager (Files on GNOME, Nemo on Mint) and extract its contents
   into a folder.
   [Releases page](https://github.com/Mini004/bss-hub-linux/releases)

   If you use Git instead, install it first if needed, then clone the repo
   and open the resulting folder.

   ```bash
   sudo apt install git
   ```

   ```bash
   git clone https://github.com/Mini004/bss-hub-linux.git
   ```

   **How to check it worked**

   The unpacked or cloned folder contains
   `install.sh`, `README.md`, `server/` and `source/`.

2. **Open a terminal in the folder.** In your file manager, go into the folder
   that contains `install.sh`. Right-click the background and choose
   **Open in Terminal**. If your Files menu lacks that option, open the
   terminal app and change to the folder. Replace the example path with the
   actual folder path.

   ```bash
   cd -- "/path/to/the/extracted/folder"
   ```

   ```bash
   pwd
   ```

   **How to check it worked**

   The path printed by `pwd` is the folder
   containing `install.sh`.

3. **Run the installer.** It checks the system and its package lists, installs
   dependencies, builds the two BSS binaries and builds the patched Cordial
   v0.34.2 Flatpak from source. It sets up noVNC, handles the Flatpak graphics
   extension if required and starts the hub. Leave the terminal open while
   it works. The first install downloads and compiles software and may take
   a while.

   ```bash
   sudo bash install.sh
   ```

   If your Debian login lacks sudo access, the README gives this
   alternative. Run it from the same folder and use your root password when
   prompted.

   ```bash
   su -c 'bash install.sh'
   ```

   **How to check it worked**

   The installer prints this exact line.

   > Ready: open http://localhost:8090 on this PC, pick Aurex or Revolution Macro, then add accounts.

   If the next line says **REBOOT FIRST**, reboot before using account screens.

   If it stops, take note of the terminal error and
   `/var/log/bss-debian-revo-install.log`. Fix the error and rerun the same
   installer command to repair the installation.

## 4. Pick your macro

1. **Open BSS Hub.** On the Linux PC, open <http://localhost:8090>. A fresh
   install shows **Pick the macro your accounts use** at the top, and
   **+ Add Cordial account** stays greyed out until you pick one.

   **How to check it worked**

   You see two choices: **Aurex** and **Revolution Macro**.

2. **Either: click Use Aurex.** The hub downloads Aurex's Linux Flatpak
   (about 16 MB) from Aurex's GitHub release and checks it against the
   checksum Aurex publishes. Aurex is free and open source (GPL-3.0).

   **How to check it worked**

   The header reads **Macro: Aurex** and the picker closes.
   If the download fails, check the internet connection and click again.

3. **Or: upload Revolution Macro.** Download Revo's Linux Flatpak yourself
   from Revolution Macro's official download page (its Discord shares the
   Linux build). The free version is enough for the Vic Hop relay. On the
   hub, select the download under **Revo's .flatpak file**, then click
   **Use Revolution Macro**.

   After that the hub keeps Revo current: once a day it checks Revo's
   GitHub releases and installs a new Linux release on every account that
   has Revo (the file must match GitHub's checksum). A running Revo switches
   to it at its next **Restart Revo**. Uploading a file updates the accounts
   the same way. To turn the daily check off until the next hub update, run
   `sudo systemctl disable --now bss-revo-update.timer`.

   **How to check it worked**

   The header reads **Macro: Revolution Macro** and the picker closes.
   If the file is refused, check that it is the Linux Flatpak bundle.

4. **Change it later if you want.** **Change macro** in the header opens the
   picker again. The new choice applies to accounts you add afterwards.
   Accounts you already have keep their macro.

   **How to check it worked**

   The header names the new macro; existing cards still show their own
   **Start Aurex** or **Start Revo** button.

## 5. Add and use your first account

1. **Open BSS Hub.** On the Linux PC, open <http://localhost:8090>. The
   header shows available RAM, total RAM and system load. It can also show
   NVIDIA GPU usage, video memory and temperature if `nvidia-smi` reports
   them.

   **How to check it worked**

   You see **BSS Hub**, **Macro:** with the macro you picked in section 4,
   and **+ Add Cordial account**. A fresh install has no account cards yet.

2. **Click + Add Cordial account.** Wait for the account to finish setting up.
   The hub creates its Linux user, installs the picked macro for it and
   launches Cordial. Wait for the success message, even if a card appears
   earlier. The number next to the controls is the client's RAM use.

   **How to check it worked**

   The page says the alt was added and tells you to
   open its viewer and sign in. Its card appears.

3. **Open Screen and sign in.** Click the card's thumbnail to open Screen
   in a new browser tab. In the Cordial launcher, click Cordial's Roblox
   button. Click **Download Roblox** if offered and wait for it to finish.
   Sign in to Roblox yourself and complete any verification. Each account
   needs its own sign-in.

   **How to check it worked**

   You can see Cordial or Roblox in Screen, and
   Roblox opens signed in to the account you chose.

4. **Set Server link if you want a private server.** Back on the hub card,
   click **Server link**. The prompt tells you the current link type. Paste
   your own Bee Swarm Simulator private server link and submit it. A Roblox
   game link or server share link is accepted. Set the same link in the
   macro's own settings for its recovery.

   An empty value clears this card's link. Aurex then uses the link in its
   own settings, or a public server. Revo checks the hub's legacy shared
   link if one was configured, then uses a public server.

   **How to check it worked**

   The confirmation says the link was saved
   for that alt and will be used from its next join. **Copy link** copies
   its own link to the clipboard and briefly changes to **Copied**. Keep
   that link private.

   To lower an account's graphics, use the card's **Graphics** button, not
   Roblox's own menu. Roblox keeps a level from its menu only when it closes
   itself, and the hub's Rejoin, macro hops and restarts close it by force.
   Type 1 (lowest) to 10, or 0 for Automatic. A running game restarts with
   the new level, and every later start keeps it.

   To use less CPU, lower an account's frame limit with the card's **FPS
   limit** button. 30 is normal. In a test, 20 took about a third less CPU
   for the game than 30, and 15 about 40 % less. A running game follows
   within about 2 minutes, without a restart. The macro's own CPU use stays
   the same. Farming with a macro below 30 is not tested yet: try one
   account first, and go back to 30 if it walks or collects worse.

5. **Click Rejoin to enter Bee Swarm Simulator.** Confirm the prompt. The
   button opens Cordial's launcher if Roblox still needs downloading.
   Otherwise it starts or restarts Roblox into Bee Swarm with the applicable
   link. Open Screen to watch it load.

   **How to check it worked**

   You see the game in Screen and the hub card
   reads **in game**. The card can also show **game closed**, **not in game**
   or **session down**. If it stays there, see section 8.

6. **Click Start Aurex (or Start Revo).** This starts the account's macro.
   While it runs, the same button reads **Restart Aurex** (or **Restart
   Revo**) and asks before restarting it. A restart keeps the macro's
   settings and stops a running macro. Open Screen. Use **Macro** in the
   noVNC side panel to bring it over the game. Click **Macro** again to put
   it underneath. You can also send **Ctrl+Alt+Backspace** in Screen.

   **How to check it worked**

   You can see the macro's window and toggle between that window and the
   game. If the card has no Start button, or the macro does not open, see
   step 8.4.

7. **Set up the macro and click Start in it.** Do this separately for each
   account you want to automate. If you use **Vic Hop**, set up its Main or
   Searcher role inside the macro. **Aurex** types into the game only while
   the game has focus: after pressing Start in Aurex, click **Macro** once to
   put the game back in front.

   **How to check it worked**

   Watch the account in Screen and check that the macro has started the
   activity you configured. After a restart, click **Start** in the macro
   again.

## 6. Run more than one account

1. **Add accounts one at a time.** Repeat section 5 for each Roblox account.
   The bundle has six slots, `bss1` through `bss6`. Each one has its own
   Roblox sign-in and macro settings. Budget about **1.8 GB RAM per account**
   (2.5 GB without swap or on integrated graphics) and allow for the system and builds. The add-account
   check requires at least **2.2 GB of available RAM** at the time you click.

   **How to check it worked**

   Each account has a separate card and you can
   confirm the correct Roblox sign-in in each Screen.

2. **Watch the hub while the accounts run.** Keep the hub tab visible to
   see the thumbnails update together. Click a thumbnail when you want to
   control that account.

   **How to check it worked**

   The visible hub page shows each account's
   current status. Opening a thumbnail takes you to that account's Screen.

## 7. Daily use and reboots

1. **Use the hub to check on your accounts.** You can close the browser or
   Screen without closing the accounts. Open the hub again to see their
   current state. Use **Rejoin** to reopen a game. Use **Restart Aurex** (or
   **Restart Revo**) to recover a hung macro window and press **Start** in it
   to resume the macro.

   **How to check it worked**

   After reopening the page, the card and Screen
   show what the account is doing.

2. **After a reboot, open the hub again.** The hub and account screens start
   automatically. The hub tries to reopen Roblox for ready Aurex accounts.
   For Revo, click **Rejoin**. Open the macro on each card and press
   **Start** inside it. Accounts, links and settings stay saved.

   **How to check it worked**

   The page and cards are back. A working
   screen can show **game closed** until you start Roblox.

3. **Recover from a disconnect.** A running macro can use its own recovery
   link. A game link can join without closing Roblox. A share link restarts
   it. The hub's **Rejoin** restarts Roblox for either macro after download.

   The hub has an Aurex-only backup. It checks for a closed game twice,
   15 seconds apart. It needs a ready account, a running user session and
   at least 1.6 GB of available RAM. It waits three minutes between its
   own retries. It uses the card's **Server link**, then Aurex's settings,
   then a public server. Stopping Roblox through the helper in step 8.3
   pauses this backup until **Rejoin** or a PC reboot.

   If Revo's own recovery fails, click **Rejoin**. It uses the card's
   link or the legacy shared hub link, then a public server.

## 8. Troubleshooting

1. **Install stops.** A dependency download, package check or build may
   have failed. Read the terminal error and
   `/var/log/bss-debian-revo-install.log`. Errors before logging starts
   appear in the terminal. Check the free disk space shown near the top and
   make sure the internet connection works. Fix the specific error, then
   rerun the installer from its folder.

   ```bash
   sudo bash install.sh
   ```

   **How to check it worked**

   Look for the readiness message from
   step 3.3 and open the hub.

2. **Screen is blank.** If the card says **game closed**, Screen may be
   showing the account's empty desktop. Click **Rejoin** if the account is
   already signed in. **Rejoin** also reopens Cordial's launcher before the
   first Roblox download. If the card says **session down**, check the account
   journal using step 8.8. If you just updated NVIDIA, also see step 8.5.
   On NVIDIA, check sway's own log with the command below. If it says
   `VK_EXT_external_memory_dma_buf not found` or `Failed to create renderer`,
   NVIDIA modesetting is off: run `sudo bash gpu-setup.sh` from the extracted
   folder, reboot, and check again. Section 2 explains the setting.

   ```bash
   sudo journalctl _UID=$(id -u bss1) _SYSTEMD_USER_UNIT=bss-sway.service -n 30 --no-pager
   ```

   Replace `bss1` with `bssN` for another account.
   To restart the affected account's whole screen session, replace `N` with
   its card number and run the command below. It closes its game and macro.

   ```bash
   sudo /usr/local/lib/bss/bss-ctl restart N
   ```

   **How to check it worked**

   The card no longer says **session down**.
   Open Screen again and resume that account using step 7.2.

3. **Cordial won't download Roblox or sign in.** Check your internet
   connection. Use Cordial's Roblox button and **Download Roblox** if
   offered. Finish any verification yourself. Before Roblox is downloaded,
   **Rejoin** opens the launcher. Use the launcher for sign-in.

   If the launcher was closed before setup was finished, you can start it
   again for that account. Replace `N` in both commands with the card
   number. Run the first command only if the stuck client is still open.

   ```bash
   sudo /usr/local/lib/bss/bss-ctl stop N
   ```

   ```bash
   sudo systemd-run --quiet --user -M bssN@ --unit=game --collect --setenv=WAYLAND_DISPLAY=wayland-1 flatpak run --branch=master io.github.luohoa97.Cordial
   ```

   For an **Aurex** account use this single command instead. It closes the
   game and opens the launcher with the sign-in storage Aurex accounts use.

   ```bash
   sudo /usr/local/lib/bss/aurex/aurex-ctl signin N
   ```

   **How to check it worked**

   The launcher is visible in Screen and Roblox
   opens signed in after the download. If it still fails, read the account
   journal in step 8.8.

4. **The macro does not show.** A full-screen game can cover it. In Screen,
   use **Macro** or **Ctrl+Alt+Backspace** to bring it forward. Use the card's
   **Start** or **Restart** macro button if needed. To repair an incomplete
   setup, replace `N` with the card number and run the helper for its macro.
   Then click **Rejoin**.

   ```bash
   sudo /usr/local/lib/bss/aurex/aurex-setup N
   ```

   For Revo instead (its Flatpak must be uploaded first):

   ```bash
   sudo /usr/local/lib/bss/revo-setup N
   ```

   **How to check it worked**

   The macro's window opens in Screen. After
   restarting it, press **Start** again if you want the macro running.

5. **The screen or game fails after an NVIDIA driver update.** Reboot first
   to load the updated host driver. Then run the graphics setup script from
   the bundle folder. It installs the matching system Flatpak graphics
   extension for Cordial.

   ```bash
   sudo bash gpu-setup.sh
   ```

   **How to check it worked**

   Look for the message that the NVIDIA
   extension was installed for Cordial. Reopen Screen and check the game.
   If the script says the matching extension is missing, read its error
   before retrying.

6. **Adding an account fails or apps close when several accounts run.**
   Check the hub's free RAM display. If setup reports
   `Need at least 2.2 GB available RAM for another account`, free memory
   before retrying. Run fewer accounts if the PC keeps running low. Revo
   reaching its own 1.8 GB limit can also stop it. A card's client memory
   figure does not include Revo.

   **How to check it worked**

   The add-account operation completes, or the
   accounts you choose to run stay open and the hub shows free RAM.

7. **The hub does not open.** Use <http://localhost:8090> on the same
   PC. If that still fails, check whether the hub started. The journal
   shows startup or bind errors. If installation failed, use step 8.1.

   ```bash
   sudo journalctl -u bss-hub
   ```

   **How to check it worked**

   The journal shows the hub listening, and the
   page loads on that PC.

8. **Find the log for one account.** Replace `N` with the card number and get
   its Linux user ID.

   ```bash
   id -u bssN
   ```

   Replace `UID` with the number it prints.

   ```bash
   sudo journalctl _UID=UID
   ```

   Join and relay notes are in `/run/user/UID/bss-revo-shim.log`.
   Substitute the UID in the path too. Keep logs and sign-in files private.

   **How to check it worked**

   You can identify the account's journal
   entries. After a join or relay, look for its entries in the shim log.

9. **The game freezes when you press Macro.** Screen stops changing, the
   cursor and Esc do nothing, but the account still stands in the game
   when other players look. On NVIDIA, count the driver's warnings while
   the game runs:

   ```bash
   sudo journalctl -k --since "-15 sec" --no-pager | grep -c revoke_modeset
   ```

   **How to check it worked**

   A count near 0 is healthy. Hundreds mean the
   NVIDIA driver may be older than 555. Check it with section 2 step 4. With
   550 on Debian 13 it was about 60 warnings a second, and the freeze came
   with or without Revo running. Driver 620.70.10 fixed both.

10. **Every game freezes while joining and the hub shows a high load.**
    A load far above the number of accounts (for example 100) with RAM
    still free means the accounts sit at their memory limit and swap
    constantly. Hubs v0.5.1 to v0.5.4 held each account to 1.5 GB, too
    little, and on integrated graphics (an Intel laptop) even 1.8 GB is: the
    game keeps its textures in RAM. `/stats` in the dev-mode console shows
    each account against its limit. Update the hub, or remove the limit on
    every account now:

    ```bash
    for u in $(getent passwd | awk -F: '$1~/^bss[0-9]+$/{print $1}'); do sudo systemctl --user -M $u@ set-property app.slice MemoryHigh=infinity; done
    ```

    **How to check it worked**

    The load falls under about 10 within a minute. Press Rejoin on a game
    that stays frozen.

## 9. Update or uninstall

The top of the hub page shows the installed version. It says **Up to date!**,
or shows an **Update now** button when GitHub has a newer release. Update now
downloads that release and runs its installer in the background (5 to 15
minutes). Games keep running, and the page reloads when the hub is back.
`/updatelog` in the console shows how far it got. Hubs older than v0.5.3 have
no button: update them once with the command below.

**Dev mode** (top right) opens a console. Type `/help` for its commands.
`/alt1` picks alt 1; the commands after it act on that alt, for example
`/closeroblox`, `/openroblox`, `/graphics 2`, `/fps 20`, `/log` or `/screenshot`. One
command for one alt also works as `alt1/closeroblox`, and `/all` picks every
alt for the commands marked with `*`: `/all /setlink LINK` gives every alt the
same private server link, which the console neither shows nor keeps.
`/installmacro`, `/removemacro`,
`/reinstallroblox`, `/remove` (delete one account) and `/uninstall` (delete
everything) ask you to type a word first. The console keeps its history and
the picked alt in this browser.

`/stats` shows the PC's CPU, load, stalls and RAM, then each account's RAM
against its limit, swap and CPU over one second. An account at its limit
with a memory stall above a few percent is short of RAM.

In dev mode each card also has a **Rename** button (or `/alt1` then
`/rename Farm 1`). The name shows on the hub only. An empty name gives back
"Alt 1".

**Close hub** (top right) closes everything: the hub and every account's
game, macro and screen. The page then shows the command that starts it
again on that PC, and an `ssh` form for another computer:

```bash
sudo /usr/local/lib/bss/hub-admin start
```

It opens the hub, the screens, and the games that were open. Restarting the
PC also starts the hub and the screens, but not the games.

1. **Rerun the installer to apply a newer bundle or repair this one.**
   Open a terminal in the unpacked bundle you want to install. Use the
   same command as for the original installation. It rebuilds or reuses
   components as needed and restarts the hub. It keeps existing account homes
   and reuses the saved Rust dependency lock. Cordial comes from the source
   version specified by the installer. Existing per-account macro installations
   are separate. Revo is updated by its daily check or by uploading a new
   file, not by the installer.

   ```bash
   sudo bash install.sh
   ```

   **How to check it worked**

   The installer prints its readiness message
   and your existing account cards appear when you reopen the hub.

2. **Uninstall if you want to remove the bundle and its accounts.** This
   removes the accounts it created and their homes, including their Roblox
   sign-ins, downloads and macro settings. It removes the hub, units,
   helpers, assets, saved links, Cordial, the stored Aurex and Revo bundles and
   per-user macro installations, the build sources and toolchain, and the
   installation log. It removes recorded added system Flatpak refs and
   system packages. It checks the recorded user IDs and home paths before
   deleting accounts. Pre-existing packages and refs are kept. If removing
   the added packages would also remove other packages, the script keeps
   the system packages.

   From the bundle folder, run the command and type `REMOVE` when prompted.

   ```bash
   sudo bash uninstall.sh
   ```

   **How to check it worked**

   The script prints
   `BSS removed. The unpacked installer bundle is yours to delete.` The
   hub stops opening. The unpacked installer folder and your original
   downloads are yours to delete.

## 10. FAQ

**Are input macros allowed?** Bee Swarm Simulator permits macros that perform
ordinary player inputs. Use automation at your own risk.

**Does this read game memory?** No. The bundle uses screen pixels, keyboard and
mouse input, and client logs.

**Can I use Windows?** This installer targets 64-bit Debian 12 and 13,
Ubuntu 24.04 and 26.04, and Linux Mint 22.
The Windows Vic Hop kit is in a separate repo.
[bss-vichop](https://github.com/Mini004/bss-vichop)

**Do I need Sober?** No. The installer builds Cordial and creates Cordial
accounts. The compatibility helpers let Revo recognize and drive Cordial.
Each Linux user keeps one game instance.

## 11. Use the hub away from home (Tailscale)

Open the hub on your phone, or on a computer at work or school. You get the
same page as at home, with every card, button and **Screen**.

This uses Tailscale, a free app that links your own devices in a private
network. Only devices signed in to your Tailscale account can open the hub.
Nothing is opened to the internet and your router stays as it is.

Before you start:

- Do steps 1 to 4 at home, on the Linux PC that runs the hub.
- Check that the hub opens there at <http://localhost:8090>.
- Leave the PC on, awake and online when you go out.
- Follow your work's or school's rules. If you can't install apps on their
  computer, use your phone.

1. **Install Tailscale on the Linux PC.** In a terminal:

   ```bash
   curl -fsSL https://tailscale.com/install.sh | sh
   ```

   **How to check it worked**

   It ends with `Installation complete!`.

2. **Sign in on the Linux PC.**

   ```bash
   sudo tailscale up
   ```

   Open the link it prints under `To authenticate, visit:`. Sign in with
   Google, Microsoft, GitHub or Apple. The first sign-in makes your account
   (the free Personal plan is enough). Every device must use this same account.

   **How to check it worked**

   The terminal says `Success.` and `tailscale status` lists this PC.

3. **Get the hub's private address.** This step puts the PC's name in a public
   list of certificates. Nobody can get in with it. If the name includes your
   real name, change it first: on the
   [Machines page](https://login.tailscale.com/admin/machines), click the menu
   at the end of the PC's row, then **Edit machine name**.

   ```bash
   sudo tailscale serve --bg 8090
   ```

   The first time, it may print a link to turn this on. Open the link, allow
   HTTPS, then go back to the terminal. It carries on by itself. Copy the
   address that starts with `https://` and send it to yourself. The address
   stays the same after a restart.

   **How to check it worked**

   The address opens the hub in Firefox on this PC (the first time can take a
   few seconds). `tailscale serve status` shows the address again, with
   `(tailnet only)` and `proxy http://127.0.0.1:8090`.

4. **Stop the PC's sign-in from expiring.** Tailscale signs a device out after
   about six months. If that happens while you are away, you can't open the
   hub. Open <https://login.tailscale.com/admin/machines>, find the Linux PC,
   click the menu at the end of its row, then **Disable key expiry**.

   **How to check it worked**

   A note next to the PC says that its expiry is disabled.

5. **Set up your phone.** Install Tailscale from the App Store (iOS 16 or
   newer) or Google Play (Android 8 or newer). Open it, tap **Get Started**,
   allow the VPN and sign in with the same account. Turn off Wi-Fi on the
   phone, so that you test it as if you were away. Open the address from step 3.

   **How to check it worked**

   You see **BSS Hub** and your account cards. Tap a card's picture to open its
   **Screen**. Your browser's **Add to Home Screen** opens the hub like an app.

6. **Set up another computer (optional).** Get Tailscale for Windows, Mac or
   Linux at <https://tailscale.com/download>. Sign in with the same account,
   then open the address from step 3.

   **How to check it worked**

   You see the same hub page as on your phone.

### If the hub doesn't open

| What you see | What to do |
|---|---|
| The page never loads | The Tailscale app on your device must be connected and use the same account. Turn off any other VPN app. Check that the PC is on, awake and online. |
| It works on mobile data but not on the work or school Wi-Fi | That network blocks VPN apps. Use mobile data on your phone. |
| An error such as 502 | Tailscale works, but the hub isn't running. Open <http://localhost:8090> on the PC. If that fails too, restart the PC. |
| You lost the address, or it stopped working | Run `tailscale serve status` on the PC. If it says `No serve config`, do step 3 again. |
| It worked for months, then stopped | The PC's sign-in expired. Run `sudo tailscale up --force-reauth` on the PC and sign in again. Then do step 4. |

### Keep it private

- **The hub has no password.** Anyone who can open the address controls your
  accounts and can see their screens and server links. Don't sign in to
  Tailscale on a shared computer. Share the PC only with Tailscale users you
  trust with your accounts.
- **Never use `tailscale funnel` for the hub.** It puts the page on the public
  internet.
- **Lost a phone or laptop?** Remove it on the
  [Machines page](https://login.tailscale.com/admin/machines).
- **Don't click Close hub while you are away.** You have to start it again from
  the PC.

To stop sharing the hub, run `sudo tailscale serve reset`. It removes
everything you shared with `tailscale serve`.
