#!/bin/bash
# gulir.sh <Tinydroid.app of a build for tests> [folder for the pictures]: on a Mac, how smooth is scrolling in Settings at 900x1600? Once through the page and once straight into the window,
# twenty-seven seconds each (tests/gulir.js). A line for each movement: frames per second, how many beats had no picture and why, the longest time between two, and where the time went
H=$(cd "$(dirname "$0")" && pwd); A=$(cd "$1" && pwd) || exit 1
cp "$H/tinydroid" "$A/Contents/MacOS/tinydroid" && chmod +x "$A/Contents/MacOS/tinydroid" && codesign --force -s - "$A"
for w in page; do D=$(mktemp -d); mkdir -p "$D/p" "$D/d/data/system"; cp "$H/gulir.js" "$D/p/do.js"; [ $w = direct ] || echo straight=0 > "$D/d/data/system/prefs"
  echo "== scrolling in Settings: $w"
  open -W -n --env TINYDROID_JANK=1 "$A" --args --data "$D/d" --size 900x1600 --dpi 400 --shot "$D/p,24000"
  grep -aE "moved for|frames per second,|held up|panick|WRONG|glass" "$D/d/tinydroid.log" | cut -c1-900; grep -a "glass\|^window" "$D/p/check.txt" "$D/d/window.log"; echo "pictures: $D/p"; [ -z "$2" ] || { mkdir -p "$2"; cp -R "$D/p" "$2/scroll-$w"; }; done
