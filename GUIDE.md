# BSS Hub on Debian, Ubuntu or Linux Mint

## 1. What this bundle does

1. **Get to know the hub.** BSS Hub is a web page at `http://localhost:8090`
   on your Linux PC. Each Roblox account gets a separate Linux user, from
   `bss1` to `bss6`. Each user has a headless sway session. That means it has
   its own desktop without needing another monitor. wayvnc sends that desktop
   to noVNC, the browser viewer called Screen in this guide.

   The installer builds Cordial, the Roblox client. You supply Revolution
   Macro (Revo) as a Linux Flatpak. Revo drives the game with keyboard and
   mouse input. The bundle reads screen pixels and client logs. It does not
   read or modify game memory. The **Revo** button in Screen sends
   **Ctrl+Alt+Backspace** to bring Revo over the game or put it back underneath.

   **How to check it worked**

   After setup, you can see an account's thumbnail
   in the hub and operate its desktop in Screen. This is an early bundle and
   can be buggy. Debian 13 has run on a real PC. Debian 12, Ubuntu and Mint
   have only passed the offline test so far.
   [Validation notes](VALIDATION.md)

2. **Check the PC before installing.** Use 64-bit Debian 12 or 13, Ubuntu
   24.04 or 26.04, or Linux Mint 22, with a working desktop and
   graphics driver. Allow about **2.5 GB RAM per account**, plus system and
   build space. Revo can use additional RAM and has a **1.8 GB**
   limit here. Allow at least **25 GB of free disk space** for sources, Flatpak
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

**On Ubuntu or Mint:** do steps 1 and 3 only, plus the modesetting check at
the end of step 6. Your sign-in user can already use sudo. For NVIDIA, skip
Debian's driver steps: open **Driver Manager** (Mint) or **Software &
Updates > Additional Drivers** (Ubuntu), choose the recommended
`nvidia-driver` with version 555 or newer, and restart. With Secure Boot on,
the driver tool asks for a password and the next start shows the blue MOK
screen described in step 6. AMD and Intel graphics need nothing extra.

1. **Connect to the internet.** The installer needs it to fetch Debian
   packages, Flatpak runtimes and sources. Cordial also needs it to download
   Roblox and sign in.

   **How to check it worked**

   Open a website in your browser on this PC.

2. **Set up sudo if needed.** Open a terminal in GNOME. If a sudo command says
   `user is not in the sudoers file`, switch to the root account. Use the root
   password you set when installing Debian, if you set one.

   ```bash
   su -
   ```

   If Debian says the sudo command is missing, install sudo from that root
   shell first.

   ```bash
   apt install sudo
   ```

   Replace `USERNAME` with the Linux username you use to sign in to GNOME.

   ```bash
   usermod -aG sudo USERNAME
   ```

   ```bash
   exit
   ```

   Log out of GNOME and sign in again so the group change takes effect.
   If you prefer to install the bundle from your root account, use the
   `su -c` route in step 3.3. The later setup commands here use sudo.

   **How to check it worked**

   A sudo command now runs as administrator after
   any password prompt. Use your own Linux password when sudo asks for it.

3. **Check your graphics driver.** Run the package refresh and then install
   `mesa-utils` to get `glxinfo`.

   ```bash
   sudo apt update
   ```

   ```bash
   sudo apt install mesa-utils
   ```

   ```bash
   glxinfo -B | grep renderer
   ```

   **How to check it worked**

   The output names the OpenGL renderer for your
   desktop. If you have an NVIDIA card and the renderer already says NVIDIA,
   skip the NVIDIA installation steps. If you have only AMD or Intel
   graphics, skip them too. The bundle needs no extra Flatpak graphics
   extension for AMD or Intel.

4. **Enable Debian's NVIDIA package sources if needed.** Use Debian's
   packaged driver if it supports your card. In GNOME Files, look in
   `/etc/apt/sources.list.d/` for `debian.sources`. If it is there, use
   the second command below. If your Debian entries are in `sources.list`,
   use the first.

   ```bash
   sudoedit /etc/apt/sources.list
   ```

   ```bash
   sudoedit /etc/apt/sources.list.d/debian.sources
   ```

   In `sources.list`, add any missing components to the end of the relevant
   Debian `deb` lines. In `debian.sources`, add them to the `Components:` lines
   for Debian. Keep `main` and add `contrib non-free non-free-firmware`. Keep
   your existing release names and avoid listing a component twice. Save the
   file and refresh the package lists.

   ```bash
   sudo apt update
   ```

   **How to check it worked**

   The relevant entries include all four
   components, and the refresh finishes without a repository error.
   [Debian's NVIDIA driver instructions](https://wiki.debian.org/NvidiaGraphicsDrivers)

5. **Install the NVIDIA driver if needed.** Here `amd64` means a 64-bit x86 PC
   with an Intel or AMD processor. Your graphics card can be NVIDIA.

   ```bash
   sudo apt install linux-headers-amd64 nvidia-driver firmware-misc-nonfree
   ```

   **How to check it worked**

   The package installation finishes successfully.
   Check Secure Boot before restarting.

6. **Enroll the driver signing key if Secure Boot is enabled.** If
   `mokutil` is missing, install it first.

   ```bash
   sudo apt install mokutil
   ```

   ```bash
   mokutil --sb-state
   ```

   If it reports `SecureBoot enabled` and you have yet to enroll Debian's
   DKMS key, request enrollment of its public key. Choose a one-time
   enrollment password when prompted.

   ```bash
   sudo mokutil --import /var/lib/dkms/mok.pub
   ```

   Reboot. In the blue MOK screen, choose **Enroll MOK**, then **Continue**,
   then **Yes**. Enter the one-time password you just chose. Select **Reboot**
   to continue. If Secure Boot is off or the key is already enrolled, just
   reboot after installing the driver.

   Sign in to GNOME again and run the renderer check.

   ```bash
   glxinfo -B | grep renderer
   ```

   **How to check it worked**

   Look for NVIDIA in the result. On a PC with
   both integrated and NVIDIA graphics this checks the GNOME desktop's
   renderer. The bundle's sway sessions use the first render node,
   `/dev/dri/renderD128`, if it exists.
   [Debian's Secure Boot instructions](https://wiki.debian.org/SecureBoot)

   **Turn on NVIDIA modesetting.** Each account's hidden sway desktop uses
   Vulkan, which needs NVIDIA's DRM modesetting. Driver 550 leaves it off.
   Without it, every account card says **session down** and Screen stays
   black. The installer turns it on for you and then asks you to reboot.
   To do it yourself first, run these four commands one at a time.

   ```bash
   sudo cat /sys/module/nvidia_drm/parameters/modeset
   ```

   ```bash
   echo 'options nvidia-drm modeset=1' | sudo tee /etc/modprobe.d/nvidia-drm-modeset.conf
   ```

   ```bash
   sudo update-initramfs -u
   ```

   ```bash
   sudo reboot
   ```

   **How to check it worked**

   After the reboot, the first command prints `Y`. If it already printed `Y`
   before, skip the other three. With modesetting on, GNOME may offer a
   Wayland session at sign-in. Either session works with the hub.

7. **NVIDIA only: upgrade to driver 555 or newer for Revo.** Revo needs each
   game on Xwayland. With an NVIDIA driver older than 555, the game there
   fills the kernel log with `nv_drm_revoke_modeset_permission` warnings and
   freezes when its window changes size, which the **Revo** button does.
   Debian 13 ships 550, so install NVIDIA's own packages instead. On Debian
   12, use `debian12` instead of `debian13` in the first command. If you did
   step 5, this replaces that driver. Skip this step on AMD or Intel, or if
   this command already shows 555 or newer:

   ```bash
   cat /proc/driver/nvidia/version
   ```

   Add NVIDIA's package repository. Run these one at a time.

   ```bash
   wget https://developer.download.nvidia.com/compute/cuda/repos/debian13/x86_64/cuda-keyring_1.1-1_all.deb
   ```

   ```bash
   sudo dpkg -i cuda-keyring_1.1-1_all.deb && sudo apt update
   ```

   See which version it would install:

   ```bash
   apt-cache policy nvidia-open | grep Candidate
   ```

   Each account's game needs a Flatpak graphics extension that matches the
   driver version exactly. Check Flathub has it before you install. Write
   the version with dashes instead of dots: `620.70.10-1` becomes
   `620-70-10`. Replace that part of the address with your version.

   ```bash
   wget -q --spider https://dl.flathub.org/repo/refs/heads/runtime/org.freedesktop.Platform.GL.nvidia-620-70-10/x86_64/1.4 && echo found
   ```

   If it does not print `found`, stop here and try again in a few days.
   Flathub adds new versions after NVIDIA releases them. Without the
   extension the game cannot use the graphics card.

   Install the driver. Before you answer `Y`, read the list under
   `REMOVING`. Only package names that contain `nvidia` belong there,
   because the old driver is replaced. If it lists anything else, such as
   `gnome` or `xserver-xorg-core`, answer `n` and ask for help.

   ```bash
   sudo apt -V install linux-headers-amd64 nvidia-open
   ```

   Check that the driver was built for your kernel. It lists the new version
   as `installed`.

   ```bash
   sudo dkms status
   ```

   Replacing Debian's driver can leave NVIDIA's settings file, which blocks
   the `nouveau` driver, under a temporary name. List the folder:

   ```bash
   ls /etc/modprobe.d/
   ```

   If you see `nvidia.conf.dpkg-new` and no `nvidia.conf`, put it in place:

   ```bash
   sudo mv /etc/modprobe.d/nvidia.conf.dpkg-new /etc/modprobe.d/nvidia.conf && sudo update-initramfs -u
   ```

   ```bash
   sudo reboot
   ```

   **How to check it worked**

   After the reboot, this shows the new version and `Y`:

   ```bash
   cat /proc/driver/nvidia/version && sudo cat /sys/module/nvidia_drm/parameters/modeset
   ```

   If the bundle is already installed, run `sudo bash gpu-setup.sh` from its
   folder to install the matching extension (step 8.5), then click
   **Rejoin**. From now on, `apt upgrade` can install newer NVIDIA drivers
   from this repository. After each one, reboot and run step 8.5 again.

   **If the desktop does not come back after the reboot.** Press
   Ctrl+Alt+F3, sign in, and run these one at a time to return to Debian's
   driver. This rollback has not been tested.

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

   > Ready: open http://localhost:8090 on this PC. Read README.md before adding accounts.

   If it stops, take note of the terminal error and
   `/var/log/bss-debian-revo-install.log`. Fix the error and rerun the same
   installer command to repair the installation.

## 4. Get Revolution Macro

1. **Download Revo yourself.** Get Revolution Macro's Linux Flatpak from
   Revolution Macro's official download page. The free version is enough for
   the Vic Hop relay. You can use that relay without signing in to Revo.

   **How to check it worked**

   You have a downloaded Linux `.flatpak` file.

2. **Copy the Flatpak into place before adding accounts.** Replace
   `/path/to/your/download.flatpak` with the location of your download. Put
   quotes around the path if it contains spaces.

   ```bash
   sudo install -m 644 /path/to/your/download.flatpak /var/lib/bss/RevolutionMacro.flatpak
   ```

   **How to check it worked**

   The command finishes without an error, and
   `RevolutionMacro.flatpak` is in `/var/lib/bss/`. The hub installs it for
   each account when you add that account.

3. **Set up Revo for any account you already added.** Replace `N` with the
   number on its card. Run this once per existing account. Setup may restart
   that account's screen session and close its game. If you have already
   downloaded Roblox and signed in on this account, click **Rejoin** once
   setup finishes. If you still need the Cordial launcher, follow step 8.3.

   ```bash
   sudo /usr/local/lib/bss/revo-setup N
   ```

   **How to check it worked**

   The terminal says the account is set up for
   Revo. The card shows **Start Revo** within a few seconds.

## 5. Add and use your first account

1. **Open BSS Hub.** On the Debian PC, open <http://localhost:8090>. The
   header shows available RAM, total RAM and system load. It can also show
   NVIDIA GPU usage, video memory and temperature if `nvidia-smi` reports
   them.

   **How to check it worked**

   You see **BSS Hub** and
   **+ Add Cordial account**. A fresh install has no account cards yet.

2. **Click + Add Cordial account.** Wait for the account to finish setting up.
   The hub creates its Linux user and launches Cordial on that account's own
   screen. Each card has a name such as **Alt 1**, a status and a thumbnail.
   The number next to the controls is the Roblox client's RAM use when it
   is running.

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
   game link or server share link is accepted.
   Submitting an empty value removes this account's own link. A join uses
   a shared link if one exists, or a public server if neither link is set.

   **How to check it worked**

   The confirmation says the link was saved
   for that alt and will be used from its next join. **Copy link** copies
   its own link to the clipboard and briefly changes to **Copied**. Keep
   that link private.

5. **Click Rejoin to enter Bee Swarm Simulator.** Confirm the prompt. The
   button starts or restarts Roblox into Bee Swarm Simulator with the link
   saved for that account, or a public server if no link applies. Open Screen
   to watch it load.

   **How to check it worked**

   You see the game in Screen and the hub card
   reads **in game**. The card can also show **game closed**, **not in game**
   or **session down**. If it stays there, see section 8.

6. **Click Start Revo.** This starts Revo for the account. While Revo runs,
   the same button reads **Restart Revo** and asks before restarting it. A
   restart keeps Revo's settings and stops a running macro. Open Screen. Use **Revo** in the noVNC side panel to bring it
   over the game. Click **Revo** again to put it underneath. You can also
   send **Ctrl+Alt+Backspace** in Screen.

   **How to check it worked**

   You can see the Revo window and toggle between
   that window and the game. If the card has no **Start Revo**, or Revo
   does not open, see step 8.4.

7. **Set up Revo and click Start in Revo.** Do this separately for each
   account you want to automate. If you use **Vic Hop**, set up its
   Main or Searcher role and relay settings inside Revo.

   **How to check it worked**

   Watch the account in Screen and check that
   Revo has started the activity you configured. After using
   **Restart Revo**, click **Start** in Revo again.

## 6. Run more than one account

1. **Add accounts one at a time.** Repeat section 5 for each Roblox account.
   The bundle has six slots, `bss1` through `bss6`. Each one has its own
   Roblox sign-in and Revo settings. Budget about **2.5 GB RAM per account**
   and allow for the system, builds and any extra Revo memory. The add-account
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
   current state. Use **Rejoin** to reopen a game. Use **Restart Revo** to
   recover a hung Revo window and press **Start** in Revo to resume the
   macro.

   **How to check it worked**

   After reopening the page, the card and Screen
   show what the account is doing.

2. **After a reboot, open the hub again.** The hub and each account's
   headless screen session start automatically. Roblox and Revo
   need to be started again. The saved accounts, links and Revo settings
   are still on disk.

   **How to check it worked**

   The page and cards are back. A working
   screen can show **game closed** until you start Roblox.

3. **Resume each account's role.** For a regular account or a searcher,
   click **Rejoin**, then **Start Revo**. Open Screen and press **Start** in
   Revo.

   **How to check it worked**

   Check that regular accounts and searchers
   are in game.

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
   already signed in. If you just added the account and have not signed in
   yet, Cordial's launcher closed: start it with step 8.3. Bundles before
   v0.2.2 did this to every account added after the Revo Flatpak was in
   place. If the card says **session down**, check the account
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
   its card number and run the command below. It closes the game and any
   Revo job for that account.

   ```bash
   sudo /usr/local/lib/bss/bss-ctl restart N
   ```

   **How to check it worked**

   The card no longer says **session down**.
   Open Screen again and resume that account using step 7.3.

3. **Cordial won't download Roblox or sign in.** Check your internet
   connection. Use Cordial's Roblox button and **Download Roblox** if
   offered. Finish any verification yourself. **Rejoin** tries to play
   directly, so use the launcher for the initial download.

   If the launcher was closed before setup was finished, you can start it
   again for that account. Replace `N` in both commands with the card
   number. Run the first command only if the stuck client is still open.

   ```bash
   sudo /usr/local/lib/bss/bss-ctl stop N
   ```

   ```bash
   sudo systemd-run --quiet --user -M bssN@ --unit=game --collect --setenv=WAYLAND_DISPLAY=wayland-1 flatpak run --branch=master io.github.luohoa97.Cordial
   ```

   **How to check it worked**

   The launcher is visible in Screen and Roblox
   opens signed in after the download. If it still fails, read the account
   journal in step 8.8.

4. **Revo does not show.** A full-screen game can cover Revo. In Screen,
   use **Revo** or **Ctrl+Alt+Backspace** to bring it forward. If Revo is
   hung or closed, click **Restart Revo** on the card. If the Flatpak was
   missing when you added the account, copy it into place and run
   `revo-setup` as in section 4. Use this check even if **Start Revo** is
   already visible on **Alt 1**. The installer places the first account's
   launcher helper before you supply the Revo Flatpak.

   **How to check it worked**

   The Revo window opens in Screen. After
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

9. **The game freezes when you press Revo.** Screen stops changing, the
   cursor and Esc do nothing, but the account still stands in the game
   when other players look. On NVIDIA, count the driver's warnings while
   the game runs:

   ```bash
   sudo journalctl -k --since "-15 sec" --no-pager | grep -c revoke_modeset
   ```

   **How to check it worked**

   A count near 0 is healthy. Hundreds mean the
   NVIDIA driver is older than 555: upgrade it with section 2 step 7. With
   550 on Debian 13 it was about 60 warnings a second, and the freeze came
   with or without Revo running. Driver 620.70.10 fixed both.

## 9. Update or uninstall

1. **Rerun the installer to apply a newer bundle or repair this one.**
   Open a terminal in the unpacked bundle you want to install. Use the
   same command as for the original installation. It rebuilds or reuses
   components as needed and restarts the hub. It keeps existing account homes
   and reuses the saved Rust dependency lock. Cordial comes from the source
   version specified by the installer. Existing per-account Revo installations
   are separate. Copying in another Revo Flatpak does not replace them.

   ```bash
   sudo bash install.sh
   ```

   **How to check it worked**

   The installer prints its readiness message
   and your existing account cards appear when you reopen the hub.

2. **Uninstall if you want to remove the bundle and its accounts.** This
   removes the accounts it created and their homes, including their Roblox
   sign-ins, downloads and Revo settings. It removes the hub, units,
   helpers, assets, saved links, Cordial, the copied Revo bundle and
   per-user Revo installations, the build sources and toolchain, and the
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
