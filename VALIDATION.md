# Validation

## Questions in the page itself, 2026-12-31 (v0.5.9)

A tester set the private server link of one account; after that no button of
the hub did anything, and `/alt1 /setlink` said "cancelled" without asking.
The page asked with the browser's own popups. A browser offers to block those
after the first few, and then every question counts as cancelled. The page now
asks by itself. `test/page.py` opens it in a headless browser that blocks
popups, with a stand-in hub and three accounts. On v0.5.8 29 of its 37 checks
fail; now all pass, in Chrome and Edge: every button and command that asks,
cancelled and answered, two questions at once, and one link for every account
(`/all /setlink LINK`), which the console neither shows nor keeps. Enter and
Escape were pressed for real. Not tested: Firefox and Safari.

## Dark mode switch, 2026-12-31 (v0.5.8)

In the browser pane (Chromium), with the data of a running hub: the switch
changed the colours both ways, the choice was still there after opening the
page again, and without a choice the page followed the device's setting. At a
phone's width (375 pixels) the header still fitted. The guide page has no
switch. Not tested: Firefox and Safari.

## Right-drag camera in Screen, 2026-12-31 (v0.5.8)

On a signed-in Revo account (Ubuntu 26.04, GTX 960), a script held the right
button, dragged 160 pixels, let go, and then moved the mouse without a button,
through the same VNC server that **Screen** uses. The number is the average
change per pixel value between two pictures of the game. Before: 31 and 49
after letting go, so the camera still followed the mouse. With
`CORDIAL_NO_POINTER_LOCK=1`: 1.0 to 4.9 in four runs, about as much as the
picture changes by itself, and dragging back gave the first view again (1.1 to
6.7). Aurex accounts had this setting already. The camera stops turning at the
edge of the Screen, because the mouse is no longer moved back to the middle.
Seven more Revo accounts got the setting. Not tested: a new account's first
game, opened from Cordial's own window.

## Revolution Macro updates itself, 2026-12-25 (v0.5.7)

In a fresh Debian 13 container with systemd: v0.5.6 installed, a Revo file from
the day before (hotfix4) uploaded on it, then this version installed on top.
The hub kept saying v0.5.6 until the new hub ran. The daily check then stored
hotfix5 from GitHub, with GitHub's checksum, and a second check changed
nothing. A new upload started the update of the accounts. Uninstall removed the
timer and Revo's files. Cordial's build and the graphics setup, unchanged since
v0.5.6, were skipped there. Accounts with Revo were updated by the same script
on a Debian server with eight accounts, whose daily check installed hotfix4 on
2026-12-25. Not tested: a real PC updating from v0.5.6 with **Update now**.

## Frame limit, 2026-12-25: a third less CPU at 20 FPS (v0.5.6)

One signed-in account without a macro, on a Ryzen 9 3900X and a GTX 960. The
limit was changed on the running game, which stood in one place, in two rounds
of 60 seconds per limit. CPU threads used by the whole account: 0.63 and 0.70
at 30 FPS, 0.50 and 0.40 at 20 FPS, 0.41 and 0.38 at 15 FPS. Each new limit
held after 54 to 72 seconds without a restart, and the game drew exactly that
many frames. An account with Revolution Macro used 1.4 to 1.56 threads at 30
FPS, of which the game is about 1.0. Not tested: a macro farming below 30 FPS.

## Memory limit, 2026-12-20: 1.8 GB, none on integrated graphics (v0.5.5)

A tester (15 GB RAM, four accounts) had every game freeze while joining,
with a load average of 104 and 6.7 GB of RAM free. All four accounts sat
exactly at the 1.5 GB limit (`MemoryCurrent` 1.57 GB, `MemoryHigh` 1572864000):
the kernel kept swapping their working memory, so the games stalled. The
limit was raised to 1.8 GB; the next freeze showed all four at 1.8 GB, swap
(2 GB) full, disk stalled 68 % of the time, load 44 on 8 threads. The laptop
has Intel graphics, so the game keeps its textures in RAM, charged to the
account. `server/mem-cap` now gives the 1.8 GB limit only with 2 GB+ swap and
an NVIDIA driver or an AMD card with 3 GB+ VRAM; otherwise none (`install.sh`
lifts the old one on existing accounts). Not yet measured on that PC after
the change.

## Memory limit, 2026-12-12: 1.5 GB per account on Ubuntu 26.04

The same server has a 16 GB swap file on an SSD. One signed-in Aurex account
ran with the whole account held to 1.5 GB (`MemoryHigh=1500M` on its
`app.slice`). Without the limit it had reached 2.5 GB, mostly while joining.
With the limit, a rejoin stayed at 1.5 GB and about 140 MB went to swap.
While walking, the game drew 29 to 30 new frames per second, the same as
without the limit (its cap is 30). No frame stayed frozen longer than 0.1 s.
The kernel counted under 0.1 s of memory stalls in 15 minutes. Not tested: a
Revolution Macro account under the limit (Revo alone uses about 0.45 GB),
farming for hours, and a PC with less swap.

## Real install, 2026-12-12: v0.5.0 on Ubuntu 26.04

A home server with a GTX 960 and NVIDIA driver 580 completed installation in
6 minutes. The hub set up Aurex and Revolution Macro for their accounts.
Both macros started. One Roblox account signed in and joined Bee Swarm.
**Rejoin** took about 19 seconds. An in-place join took 13 to 16 seconds.
The uninstall check found no BSS install leftovers.

Debian 13 ran an earlier version on a real PC with an RTX 3060 Ti.
Debian 12 and Ubuntu 24.04 have offline coverage only.

## Full install in a container, 2026-12-12: v0.5.0 on Linux Mint 22.3

The complete installer ran in a Mint 22.3 container with systemd and no
graphics device. It found three Mint problems, fixed before release: Flatpak
refused `--user` under sudo, sway 1.9 refused to start, and a stuck helper
blocked Aurex. After the fixes, one Aurex and one Revolution Macro account
opened their screens and macros. The uninstaller left the package count as it
was before (1007). No Roblox sign-in, and no real Mint PC with a graphics card.

The OpenGL retry was checked on the Ubuntu server with Vulkan turned off.

## Still untested

Still untested for v0.5.0 are long farming runs with either macro and a real
driver installation by `nvidia-driver.sh`. A server without a desktop on
someone else's PC and a VPS without a graphics card are also untested.

## Offline test, 2026-12-12: v0.5.0

`test/offline.sh` passed in Docker on Debian 12 and 13, Ubuntu 26.04 and
Mint 22.3. It checked the OS gate, package resolution, shell, Python and
JavaScript syntax, helper files, hashes and privacy patterns. Builds, unit
tests, the hub API and the header guard passed. Five screenshot replays
were skipped. The picker refused an invalid upload, stored a 5 MB upload
intact and verified Aurex 0.5.2 against its published checksum.

Ubuntu 24.04 was covered by the OS gate. Mint 22.3 uses the Ubuntu 24.04 base
with Mint's own repository. The containers did not test a live install.

## Earlier checks

On 2026-12-08, Mint 22.3, Ubuntu 26.04 and Debian 13 passed the earlier
container suite. Debian 13 also ran Cordial and Revo with driver 620.70.10.

On 2026-12-07, bundle hashes and the privacy check passed. Windows sandboxing
blocked Git Bash, so shell syntax was checked later in the container suite.
