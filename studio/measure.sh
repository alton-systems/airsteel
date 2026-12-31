#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# How long the studio's frames take: README.md. Three runs, each of about a
# minute, in silence, on the screen of DISPLAY. The window takes no keyboard, but leave it alone.
set -eu
cd "$(dirname "$0")"
studio=$PWD/target/dist/airsteel-studio
export AIRSTEEL_ENGINE="${AIRSTEEL_ENGINE:-$PWD/../target/release/airsteel-engine}"
export REFRESH_MS="${REFRESH_MS:-6.94}"
score=$PWD/target/measure.airs
sed -E 's/\(gain [0-9.]+\)/(gain 0)/' ../examples/tamborzao.airs > "$score"

# What a run typed would come back in the next one.
forget() { rm -rf target/.airsteel/measure.airs; }

# It works by itself for 53 seconds; the memory is read 25 seconds in.
for _ in 1 2 3; do
    forget
    "$studio" "$score" 2> target/measure.log & pid=$!
    sleep 25
    pss=$(awk '/^Pss:/ { print int($2 / 1024) }' "/proc/$pid/smaps_rollup")
    wait "$pid"
    echo "Memory (PSS), playing: $pss MB"
done

for _ in 1 2 3 4; do
    forget
    from=$(date +%s%3N)
    to=$(ONLY_START=1 "$studio" "$score" 2>&1 >/dev/null | sed -n 's/^shown at //p')
    echo "Start: $((to - from)) ms"
done
