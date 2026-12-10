# Debian package checks

Checked 2026-12-07 against the public Debian package detail pages below. All
listed package names exist in both suites. The second list is installed only
on Debian 12 for the isolated Vulkan-enabled wlroots build. install.sh also
checks apt availability on the actual destination before installing packages.

For detail pages unavailable through the browser, Debian's
[bookworm XCB listing](https://packages.debian.org/search?keywords=libxcb&suite=bookworm)
and [trixie XCB listing](https://packages.debian.org/search?keywords=libxcb&suite=trixie)
confirm the same package names.

| Package | Debian 12 | Debian 13 |
|---|---|---|
| build-essential | [bookworm](https://packages.debian.org/bookworm/build-essential) | [trixie](https://packages.debian.org/trixie/build-essential) |
| pkg-config | [bookworm](https://packages.debian.org/bookworm/pkg-config) | [trixie](https://packages.debian.org/trixie/pkg-config) |
| libwayland-dev | [bookworm](https://packages.debian.org/bookworm/libwayland-dev) | [trixie](https://packages.debian.org/trixie/libwayland-dev) |
| libxkbcommon-dev | [bookworm](https://packages.debian.org/bookworm/libxkbcommon-dev) | [trixie](https://packages.debian.org/trixie/libxkbcommon-dev) |
| git | [bookworm](https://packages.debian.org/bookworm/git) | [trixie](https://packages.debian.org/trixie/git) |
| curl | [bookworm](https://packages.debian.org/bookworm/curl) | [trixie](https://packages.debian.org/trixie/curl) |
| ca-certificates | [bookworm](https://packages.debian.org/bookworm/ca-certificates) | [trixie](https://packages.debian.org/trixie/ca-certificates) |
| python3 | [bookworm](https://packages.debian.org/bookworm/python3) | [trixie](https://packages.debian.org/trixie/python3) |
| python3-yaml | [bookworm](https://packages.debian.org/bookworm/python3-yaml) | [trixie](https://packages.debian.org/trixie/python3-yaml) |
| nodejs | [bookworm](https://packages.debian.org/bookworm/nodejs) | [trixie](https://packages.debian.org/trixie/nodejs) |
| sudo | [bookworm](https://packages.debian.org/bookworm/sudo) | [trixie](https://packages.debian.org/trixie/sudo) |
| flatpak | [bookworm](https://packages.debian.org/bookworm/flatpak) | [trixie](https://packages.debian.org/trixie/flatpak) |
| flatpak-builder | [bookworm](https://packages.debian.org/bookworm/flatpak-builder) | [trixie](https://packages.debian.org/trixie/flatpak-builder) |
| dbus-user-session | [bookworm](https://packages.debian.org/bookworm/dbus-user-session) | [trixie](https://packages.debian.org/trixie/dbus-user-session) |
| dbus-x11 | [bookworm](https://packages.debian.org/bookworm/dbus-x11) | [trixie](https://packages.debian.org/trixie/dbus-x11) |
| libpam-systemd | [bookworm](https://packages.debian.org/bookworm/libpam-systemd) | [trixie](https://packages.debian.org/trixie/libpam-systemd) |
| systemd-container | [bookworm](https://packages.debian.org/bookworm/systemd-container) | [trixie](https://packages.debian.org/trixie/systemd-container) |
| sway | [bookworm](https://packages.debian.org/bookworm/sway) | [trixie](https://packages.debian.org/trixie/sway) |
| swaybg | [bookworm](https://packages.debian.org/bookworm/swaybg) | [trixie](https://packages.debian.org/trixie/swaybg) |
| xwayland | [bookworm](https://packages.debian.org/bookworm/xwayland) | [trixie](https://packages.debian.org/trixie/xwayland) |
| wayvnc | [bookworm](https://packages.debian.org/bookworm/wayvnc) | [trixie](https://packages.debian.org/trixie/wayvnc) |
| websockify | [bookworm](https://packages.debian.org/bookworm/websockify) | [trixie](https://packages.debian.org/trixie/websockify) |
| xdotool | [bookworm](https://packages.debian.org/bookworm/xdotool) | [trixie](https://packages.debian.org/trixie/xdotool) |
| xdg-utils | [bookworm](https://packages.debian.org/bookworm/xdg-utils) | [trixie](https://packages.debian.org/trixie/xdg-utils) |
| xdg-desktop-portal | [bookworm](https://packages.debian.org/bookworm/xdg-desktop-portal) | [trixie](https://packages.debian.org/trixie/xdg-desktop-portal) |
| xdg-desktop-portal-wlr | [bookworm](https://packages.debian.org/bookworm/xdg-desktop-portal-wlr) | [trixie](https://packages.debian.org/trixie/xdg-desktop-portal-wlr) |
| xdg-desktop-portal-gtk | [bookworm](https://packages.debian.org/bookworm/xdg-desktop-portal-gtk) | [trixie](https://packages.debian.org/trixie/xdg-desktop-portal-gtk) |
| mesa-vulkan-drivers | [bookworm](https://packages.debian.org/bookworm/mesa-vulkan-drivers) | [trixie](https://packages.debian.org/trixie/mesa-vulkan-drivers) |
| libgl1-mesa-dri | [bookworm](https://packages.debian.org/bookworm/libgl1-mesa-dri) | [trixie](https://packages.debian.org/trixie/libgl1-mesa-dri) |
| libegl1 | [bookworm](https://packages.debian.org/bookworm/libegl1) | [trixie](https://packages.debian.org/trixie/libegl1) |
| tesseract-ocr | [bookworm](https://packages.debian.org/bookworm/tesseract-ocr) | [trixie](https://packages.debian.org/trixie/tesseract-ocr) |
| tesseract-ocr-eng | [bookworm](https://packages.debian.org/bookworm/tesseract-ocr-eng) | [trixie](https://packages.debian.org/trixie/tesseract-ocr-eng) |
| iproute2 | [bookworm](https://packages.debian.org/bookworm/iproute2) | [trixie](https://packages.debian.org/trixie/iproute2) |
| procps | [bookworm](https://packages.debian.org/bookworm/procps) | [trixie](https://packages.debian.org/trixie/procps) |
| util-linux | [bookworm](https://packages.debian.org/bookworm/util-linux) | [trixie](https://packages.debian.org/trixie/util-linux) |
| meson | [bookworm](https://packages.debian.org/bookworm/meson) | [trixie](https://packages.debian.org/trixie/meson) |
| ninja-build | [bookworm](https://packages.debian.org/bookworm/ninja-build) | [trixie](https://packages.debian.org/trixie/ninja-build) |
| libdrm-dev | [bookworm](https://packages.debian.org/bookworm/libdrm-dev) | [trixie](https://packages.debian.org/trixie/libdrm-dev) |
| libgbm-dev | [bookworm](https://packages.debian.org/bookworm/libgbm-dev) | [trixie](https://packages.debian.org/trixie/libgbm-dev) |
| libegl-dev | [bookworm](https://packages.debian.org/bookworm/libegl-dev) | [trixie](https://packages.debian.org/trixie/libegl-dev) |
| libgles-dev | [bookworm](https://packages.debian.org/bookworm/libgles-dev) | [trixie](https://packages.debian.org/trixie/libgles-dev) |
| libinput-dev | [bookworm](https://packages.debian.org/bookworm/libinput-dev) | [trixie](https://packages.debian.org/trixie/libinput-dev) |
| libpixman-1-dev | [bookworm](https://packages.debian.org/bookworm/libpixman-1-dev) | [trixie](https://packages.debian.org/trixie/libpixman-1-dev) |
| libseat-dev | [bookworm](https://packages.debian.org/bookworm/libseat-dev) | [trixie](https://packages.debian.org/trixie/libseat-dev) |
| libudev-dev | [bookworm](https://packages.debian.org/bookworm/libudev-dev) | [trixie](https://packages.debian.org/trixie/libudev-dev) |
| libvulkan-dev | [bookworm](https://packages.debian.org/bookworm/libvulkan-dev) | [trixie](https://packages.debian.org/trixie/libvulkan-dev) |
| glslang-tools | [bookworm](https://packages.debian.org/bookworm/glslang-tools) | [trixie](https://packages.debian.org/trixie/glslang-tools) |
| wayland-protocols | [bookworm](https://packages.debian.org/bookworm/wayland-protocols) | [trixie](https://packages.debian.org/trixie/wayland-protocols) |
| libxcb1-dev | [bookworm](https://packages.debian.org/bookworm/libxcb1-dev) | [trixie](https://packages.debian.org/trixie/libxcb1-dev) |
| libxcb-composite0-dev | [bookworm](https://packages.debian.org/bookworm/libxcb-composite0-dev) | [trixie](https://packages.debian.org/trixie/libxcb-composite0-dev) |
| libxcb-dri3-dev | [bookworm](https://packages.debian.org/bookworm/libxcb-dri3-dev) | [trixie](https://packages.debian.org/trixie/libxcb-dri3-dev) |
| libxcb-icccm4-dev | [bookworm](https://packages.debian.org/bookworm/libxcb-icccm4-dev) | [trixie](https://packages.debian.org/trixie/libxcb-icccm4-dev) |
| libxcb-image0-dev | [bookworm](https://packages.debian.org/bookworm/libxcb-image0-dev) | [trixie](https://packages.debian.org/trixie/libxcb-image0-dev) |
| libxcb-present-dev | [bookworm](https://packages.debian.org/bookworm/libxcb-present-dev) | [trixie](https://packages.debian.org/trixie/libxcb-present-dev) |
| libxcb-render-util0-dev | [bookworm](https://packages.debian.org/bookworm/libxcb-render-util0-dev) | [trixie](https://packages.debian.org/trixie/libxcb-render-util0-dev) |
| libxcb-res0-dev | [bookworm](https://packages.debian.org/bookworm/libxcb-res0-dev) | [trixie](https://packages.debian.org/trixie/libxcb-res0-dev) |
| libxcb-xfixes0-dev | [bookworm](https://packages.debian.org/bookworm/libxcb-xfixes0-dev) | [trixie](https://packages.debian.org/trixie/libxcb-xfixes0-dev) |
| libxcb-xinput-dev | [bookworm](https://packages.debian.org/bookworm/libxcb-xinput-dev) | [trixie](https://packages.debian.org/trixie/libxcb-xinput-dev) |
| libxcb-randr0-dev | [bookworm](https://packages.debian.org/bookworm/libxcb-randr0-dev) | [trixie](https://packages.debian.org/trixie/libxcb-randr0-dev) |
| libx11-xcb-dev | [bookworm](https://packages.debian.org/bookworm/libx11-xcb-dev) | [trixie](https://packages.debian.org/trixie/libx11-xcb-dev) |

Debian 12: [sway 1.7](https://packages.debian.org/bookworm/sway),
[wayvnc 0.5](https://packages.debian.org/bookworm/wayvnc),
[Flatpak builder 1.2](https://packages.debian.org/bookworm/flatpak-builder).
Debian 13: [sway 1.10](https://packages.debian.org/trixie/sway),
[wayvnc 0.9](https://packages.debian.org/trixie/wayvnc),
[Flatpak builder 1.4](https://packages.debian.org/trixie/flatpak-builder).

The Vulkan omission in Debian 12 is recorded in
[Debian bug 1028910](https://bugs.debian.org/1028910). The matching source
archive and checksum are obtained from Debian's HTTPS package pool at install
time. The build remains isolated from the desktop's wlroots. wayvnc 0.5's
[manual](https://manpages.debian.org/bookworm/wayvnc/wayvnc.1.en.html) has no
log-level option; the generated config tests availability before using it.

Cordial build layout and Flatpak permissions were checked against its public
[manifest](https://github.com/luohoa97/cordial/blob/main/packaging/io.github.luohoa97.Cordial.yml);
its [installation notes](https://github.com/luohoa97/cordial/blob/main/docs/install.md)
describe the runtime and branches. The v0.34.2 tag could not be fetched in this
Windows sandbox; the installer validates that tag's manifest source layout
before it builds. The local revision's experiment log confirms patch-151 applies
to v0.34.2, but the complete Flatpak build has not been run here.
