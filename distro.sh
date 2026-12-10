#!/usr/bin/env bash
# Sourced by install.sh and test/offline.sh (B = this bundle's folder): the systems this bundle supports.
# Sets distro (for messages), old_wlroots (Debian 12: wlroots is rebuilt with Vulkan) and packages.
# OS_RELEASE: another os-release file, for the offline test only.
unset ID VERSION_ID UBUNTU_CODENAME
. "${OS_RELEASE:-/etc/os-release}"
old_wlroots=
case "$ID:${VERSION_ID:-}:${UBUNTU_CODENAME:-}" in
  debian:12:*) old_wlroots=1 ;;
  debian:13:*) ;;
  # Ubuntu 24.04/26.04 and systems built on them (Linux Mint 22 says ID=linuxmint, UBUNTU_CODENAME=noble)
  *:*:noble|*:*:resolute) ;;
  *) echo 'Requires Debian 12 or 13, Ubuntu 24.04 or 26.04, or Linux Mint 22.' >&2; return 1 ;;
esac
distro=$PRETTY_NAME
mapfile -t packages < "$B/packages.txt"
if [ -n "$old_wlroots" ]; then mapfile -t extra < "$B/packages-bookworm.txt"; packages+=("${extra[@]}"); fi
