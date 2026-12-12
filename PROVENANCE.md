# Provenance and differences

The source revision is **0ca4ad4**. Export used `git show 0ca4ad4:PATH` for every
repository source/asset; it did not read the edited server files or Rust files
in the working checkout. `SOURCE-FILES.tsv` lists the paths and original object
content hashes. `MANIFEST.sha256` records this delivered bundle's final hashes.

Included crates: **hub** (the old viewer), **ctl** (capture/input and the
arrival CLI), and ctl's path dependencies **wl**, **vision**, **path**.
The minimal workspace drops the unrelated newer hub. The entire ctl crate is
needed to compile its binary, even though its historical farming commands are
not exposed by this hub. Assets match the old deploy install list; the original
Natro bitmap extractor is included and runs on Natro v1.1.2 at install time.
GPL licensing is retained in LICENSE. No prebuilt Cordial or Revo is shipped.

**Missing requested input:** `git cat-file -e 0ca4ad4:bss-macro/Cargo.lock` fails:
that path is absent from the specified commit (no tracked Cargo.lock anywhere
in that tree). No other session's lock was substituted. First-install resolution
is retained for later builds, but cannot recreate the old machine's exact graph.

Bundle-only adaptations:

- Replace host-specific addresses/comments with localhost or generic text; keep
  no private account state.
- Serve noVNC from `/usr/local/share/bss/novnc`; install its Revo module there
  without editing Debian's package files.
- Cordial environment selects the master Flatpak, with no VM driver settings.
- Keep the six-slot `/home/bssN` layout and old WLR settings. Track ownership and
  validate slot numbers before creating/repairing a Linux user. Preserve an
  existing sway configuration, including its Revo block, when repairing it.
- Resume a partly created owned account on retry; preserve its alt.conf; use a
  completion marker. Register each alt's Flathub remote before installing Revo.
- Compose the standard Flatpak data-folder name and game-link query key in
  variables (equivalent paths/links); this also lets the strict literal leak
  scan distinguish source code from populated private values.
- On Debian 12 build wlroots 0.15.1 with Vulkan into an isolated prefix for the
  distro sway ABI, and omit wayvnc's unavailable log-level option. This adapts
  the packaging, not the renderer choice. No desktop library is replaced.
- Add installer, source-build steps, local unit, sudo policy, GPU detection,
  package records, uninstall and offline checks. The installer refuses an
  unrelated BSS installation. Uninstall deletes only marked users with matching
  UID/home; shared pre-existing packages and refs remain.

**v0.5.0: macro picker and Aurex.** `server/macro-pick`, the hub's `/api/macro`
endpoints and the page's picker are new. `server/aurex/` comes from the Aurex
setup of this project's own server (from 2026-12-10), adapted to this bundle: no
Vic Hop or watcher checks, accounts in `/home`, the hub's own sudo rules instead
of a second hub, `aurex-qurl.so` built in `/var/lib/bss/aurex` and copied into
each account's home, the shared `sober-window` and `cordial-arrive`, and a wait
for sway after its restart as in revo-setup. `SOURCE-FILES.tsv` still lists
0ca4ad4's hashes; the hub's `main.rs` and `page.html`, `bss-ctl`,
`account-new` and the noVNC button differ from them by this change.

Unverified: both Debian installs, the isolated wlroots build and ABI loading,
the Cordial release-manifest build under both Flatpak versions, host drivers,
Flatpak GPU visibility, live accounts, Revo roles/relay and reboot/uninstall.
The release manifest is checked at install time before building. Package names
were checked against both Debian suites; availability is checked again by apt.
The actual Debian version, GPU/driver and which account should be the main
or searcher are the owner's choices. Multiple GPUs retain renderD128.
