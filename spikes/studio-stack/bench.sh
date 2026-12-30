#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# bench.sh             measures every front end, and writes results.md
# bench.sh NAME...     measures those only: electron, tauri, gpui, or one of
#                      the variants in measure.py
# It takes the mouse and the keyboard, about a minute for each: hands off.
set -eu
cd "$(dirname "$0")"
mkdir -p raw screenshots
# One at a time: two would measure each other.
exec 8>raw/lock
flock 8
back=$(i3-msg -t get_workspaces | python3 -c 'import json, sys
print(next(w["name"] for w in json.load(sys.stdin) if w["focused"]))')
trap 'i3-msg -q "workspace $back"' EXIT
[ $# -gt 0 ] || set -- electron tauri gpui
for name; do
	echo "== $name"
	python3 measure.py measure "$name"
done
python3 measure.py report
