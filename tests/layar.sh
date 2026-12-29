#!/bin/bash
# layar.sh <tinydroid binary> <image>: another size for the screen, from Settings of the window of a Mac (tests/layar.js). Needs Node.js, Playwright and adb. O=<folder>: keep the pictures there
B=$(realpath "$1"); I=$(realpath "$2"); cd "$(dirname "$0")/.."; T=$(mktemp -d); export NODE_PATH=${NODE_PATH:-$(npm root -g 2> /dev/null)}
node -e 'require("playwright")' 2> /dev/null || { echo "0 ok, 0 failed: no Playwright"; rm -rf $T; exit 0; }
timeout 150 node tests/layar.js $B $I ${ADB:-${ALAT:-$HOME/tinydroid-alat}/platform-tools/adb} $T; r=$?
[ $r = 0 ] || grep "tinydroid: \|panick\|error" $T/log | cut -c1-200 | tail -20
[ -z "$O" ] || { mkdir -p "$O"; cp $T/*.png "$O"; }; rm -rf $T; exit $r
