# Validation, 2026-12-07

Run from the repository root:

```sh
python install/debian-revo/check-bundle.py
python install/debian-revo/check-bundle.py --leaks-only
```

The checker applies every public-export leak expression, plus the requested
extra expressions, case-insensitively to every file's bytes. Matches report only
file/line/pattern number, never a matched value. Binary images and the delivery
ZIP are included. The final leak run returned **zero hits**.

Completed here: Python source and embedded Python syntax, Node syntax for the
dashboard and noVNC module, helper-file closure, source/dependency and asset
checks, final bundle
hashes. Package names were checked in both Debian suites (PACKAGE-CHECKS.md).

**Bash validation is blocked here**, not passed: Git Bash failed to create its
signal pipe inside the Windows sandbox (Win32 error 5). Automatic approval review
rejected an outside-sandbox retry without a further reason. Shellcheck is not
installed; no installation was attempted. The default checker runs `bash -n`
on all 18 shell scripts. install.sh also validates all of them before changing
the destination. On this host, `--skip-shell` runs the other checks explicitly.

Unrun: Linux Rust tests/builds, complete Debian 12/13 installation and rerun,
Cordial Flatpak build, isolated wlroots build/ABI, all GPUs, live account setup,
Revo, reboot and uninstall. Nothing contacted a running
game or the original machine. No repository files outside this folder changed.

The archive excludes empty temporary directories. MANIFEST.sha256 covers the
unpacked payload, excluding itself and the outer ZIP. SOURCE-FILES.tsv gives
the original source revision's SHA-256 for each exported repository file.

## Offline test, 2026-12-08: Linux Mint 22.3, Ubuntu 26.04, Debian 13

`test/offline.sh` in Docker on each system: `linuxmintd/mint22.3-amd64` (Ubuntu
24.04.5 base with Mint's own repository), `ubuntu:26.04` and `debian:trixie`. All
three passed: the supported-system check (`distro.sh` accepts Mint 22, Ubuntu
24.04/26.04 and Debian 12/13 and refuses Ubuntu 22.04, Debian 11 and Fedora),
all 35 packages of `install.sh` resolve, bundle checks, build, unit tests (5
screenshot replays skipped), hub API, page and X-BSS guard. Not covered by a
container: systemd install, Cordial build, sway/wayvnc/GPU, Revo, sign-in.

On a real PC: Debian 13 with an RTX 3060 Ti ran the hub, Cordial and Revo after
NVIDIA driver 620.70.10 (GUIDE.md section 2 step 7). Mint and Ubuntu have not run
on a real PC yet. Linux Mint 23 is not released: Mint's repository ends at 22.3.
