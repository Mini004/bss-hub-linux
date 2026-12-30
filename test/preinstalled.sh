#!/usr/bin/env bash
# Run unprivileged on an x86-64 Linux host. All fixtures live in a temporary copy.
set -euo pipefail
B=$(cd -- "$(dirname -- "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
cp "$B"/{install,preinstalled,nvidia-driver,distro}.sh "$B"/packages*.txt "$tmp/"
cp -r "$B/server" "$tmp/"
printf 'ID=arch\nPRETTY_NAME="Arch Linux"\n' > "$tmp/os"
export OS_RELEASE="$tmp/os"
if ( . "$B/distro.sh" ) 2>/dev/null; then echo "Arch passed the APT gate" >&2; exit 1; fi

# Stub only the host inventory. Check the actual installer dispatch and NVIDIA probe.
printf '%s\n' 'echo checked' 'exit "${CHECK_RESULT:-0}"' > "$tmp/preinstalled.sh"
export NVIDIA_CARDS=0x1234 NVIDIA_VERSION_FILE="$tmp/version"
echo 'NVRM version: 550.0' > "$tmp/version"
if bash "$tmp/install.sh" --check-preinstalled > "$tmp/out" 2>&1; then exit 1; fi
grep -q '555 or newer' "$tmp/out"
grep -q 'your distribution' "$tmp/out"
export NVIDIA_CARDS=' ' # override automatic PCI detection with an empty list
: > "$tmp/version"
[ "$(bash "$tmp/install.sh" --check-preinstalled)" = checked ]
if CHECK_RESULT=1 bash "$tmp/install.sh" --check-preinstalled >/dev/null; then exit 1; fi
if bash "$tmp/install.sh" --check-preinstalled extra 2>/dev/null; then exit 1; fi
echo 'Preinstalled mode dispatch and NVIDIA checks passed.'
