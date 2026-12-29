#!/bin/bash
# run.sh <Tinydroid.app of a build for tests> [folder for the pictures]: everything about the graphics card, on the Mac. What it prints is what is wanted; the pictures of what differs are in /tmp/gl
# A Mac without a card (a virtual one) uses Apple's renderer on the processor instead: that tests the code, and says nothing about cards or speed
cd "$(dirname "$0")"; mkdir -p /tmp/gl; chmod +x tinydroid glh; xattr -d com.apple.quarantine tinydroid glh 2> /dev/null
sw_vers; system_profiler SPDisplaysDataType | grep -E "Chipset|VRAM|Resolution|Main"
G=integrated; TINYDROID_GL=integrated ./tinydroid --gl check > /tmp/gl/first.txt 2>&1; grep -q "there is no graphics card" /tmp/gl/first.txt && G=soft
echo "== used here: $G"
for c in integrated discrete soft; do echo "== $c: tinydroid --gl check"; TINYDROID_GL=$c ./tinydroid --gl check 2>&1; echo "code $?"; done
for t in shared scenes es3 exprs; do echo "== glh $t"; WAY=card TINYDROID_GL=$G ./glh $t 2>&1 | grep -v "error 0$" | cut -c1-300; done
[ -d "$1" ] || exit 0
A=$(cd "$1" && pwd); cp tinydroid "$A/Contents/MacOS/tinydroid"; codesign --force -s - "$A"
for c in cpu page gpu; do D=$(mktemp -d); mkdir -p "$D/p" "$D/d/data/system"; cp putaran.apk "$D/"; w=$c; E=(); [ $c != page ] || { w=gpu; echo straight=0 > "$D/d/data/system/prefs"; }
  # (open --env: macOS 13 and newer; a Mac with a card does not need it. A picture of the whole screen only where nobody works: the layer with the frames is seen there and in glass.ppm, and nowhere else)
  if [ $G = soft ]; then (sleep 30; screencapture -x "$D/p/screen.png") & case $c in page) E=(--env TINYDROID_GL=soft);; gpu) E=(--env TINYDROID_GL=soft,direct);; esac; fi
  echo "== the window: $c (cpu: processor; page: card, fetched and sent to the page; gpu: card, straight into the window)"
  open -W -n ${E[@]+"${E[@]}"} "$A" --args --data "$D/d" --shot "$D/p,40000" --gl $w "$D/putaran.apk"; grep -aE "gl:|glass|putaran|frames per second|panick" "$D/d/tinydroid.log" | cut -c1-700; grep -a glass "$D/p/check.txt" "$D/d/window.log"; ls "$D/p"; echo "pictures: $D/p"; [ -z "$2" ] || cp -R "$D/p" "$2/window-$c"; done
[ -z "$2" ] || { mkdir -p "$2/scenes"; cp /tmp/gl/mip* /tmp/gl/sprite_n* /tmp/gl/shared-stencil* "$2/scenes" 2> /dev/null; }
