#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# place.sh TITLE: waits for the window, and puts it at 100,100 on the
# workspace "spike", 1280x800 and floating, the same for every front end.
for _ in $(seq 100); do
	# All of it, or not yet: i3 knows a window only once it is mapped.
	if ! i3-msg "[title=\"^$1\$\"] move container to workspace spike, floating enable, border none, resize set 1280 800, move absolute position 100 100, focus" 2>/dev/null | grep -q '"success":false'; then
		id=$(xdotool search --name "^$1\$" | tail -1)
		# Opaque: picom would blend it with the wallpaper, and blur that.
		exec xprop -id "$id" -f _NET_WM_WINDOW_OPACITY 32c -set _NET_WM_WINDOW_OPACITY 0xffffffff
	fi
	sleep 0.05
done
echo "no window called $1" >&2
exit 1
