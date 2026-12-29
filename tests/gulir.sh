#!/bin/bash
# gulir.sh <Tinydroid.app of a build for tests> [folder for the pictures]: on a Mac, how smooth is scrolling in Settings at 900x1600? Once through the page and once straight into the window,
# twenty-eight seconds each (tests/gulir.js). A line for each movement: frames per second, how many beats had no picture and why, the longest time between two, and where the time went.
# SCREEN=1: pictures of the whole screen while it moves, for a Mac that is nobody's (there the window has to look the same both ways)
H=$(cd "$(dirname "$0")" && pwd); A=$(cd "$1" && pwd) || exit 1
for w in page direct; do D=$(mktemp -d); mkdir -p "$D/p" "$D/d/data/system"; cp "$H/gulir.js" "$D/p/do.js"; [ $w = direct ] || echo straight=0 > "$D/d/data/system/prefs"
  echo "== scrolling in Settings: $w"
  [ -z "$SCREEN" ] || for t in 8 10 12; do (sleep $t; screencapture -x "$D/p/screen$t.png") & done
  open -W -n --env TINYDROID_JANK=1 "$A" --args --data "$D/d" --size 900x1600 --dpi 400 --shot "$D/p,25000"
  grep -aE "moved for|frames per second,|held up|panick|WRONG|glass" "$D/d/tinydroid.log" | cut -c1-900; grep -a "glass\|^window" "$D/p/check.txt" "$D/d/window.log"; echo "pictures: $D/p"; [ -z "$2" ] || { mkdir -p "$2"; cp -R "$D/p" "$2/scroll-$w"; }; done
