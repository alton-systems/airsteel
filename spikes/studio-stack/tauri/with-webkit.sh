#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Runs a command as if webkit2gtk-4.1 were installed. If it isn't, its
# packages, unpacked in target/webkit/root, are laid over /usr for that
# command alone (README.md says how they get there).
if pkg-config --exists webkit2gtk-4.1; then exec "$@"; fi
root=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)/target/webkit/root
[ -d "$root/usr" ] || { echo "webkit2gtk-4.1 is not installed" >&2; exit 1; }
exec bwrap --dev-bind / / --overlay-src /usr --overlay-src "$root/usr" --ro-overlay /usr "$@"
