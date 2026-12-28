#!/bin/bash
# run.sh <Tinydroid.app of a build for tests>: everything about the graphics card, on the Mac. What it prints is what is wanted; the pictures of what differs are in /tmp/gl
cd "$(dirname "$0")"; mkdir -p /tmp/gl; chmod +x tinydroid glh; xattr -d com.apple.quarantine tinydroid glh 2> /dev/null
sw_vers; system_profiler SPDisplaysDataType | grep -E "Chipset|VRAM|Resolution|Main"
for c in integrated discrete; do echo "== $c: tinydroid --gl check"; TINYDROID_GL=$c ./tinydroid --gl check 2>&1; echo "code $?"; done
for t in shared scenes es3 exprs; do echo "== glh $t"; WAY=card ./glh $t 2>&1 | grep -v "error 0$" | cut -c1-300; done
[ -d "$1" ] || exit 0
A=$(cd "$1" && pwd); cp tinydroid "$A/Contents/MacOS/tinydroid"; codesign --force -s - "$A"
for c in cpu gpu; do D=$(mktemp -d); mkdir "$D/p"; cp putaran.apk "$D/"; echo "== the window, --gl $c"; open -W -n "$A" --args --data "$D/d" --shot "$D/p,40000" --gl $c "$D/putaran.apk"; grep -aE "gl:|putaran|frames per second|panick" "$D/d/tinydroid.log" | cut -c1-700; echo "pictures: $D/p"; done
