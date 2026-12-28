#!/bin/bash
# biru.sh <tinydroid binary> <image>: Bluetooth from an app through the page of --serve to a device that Chromium plays (tests/biru.js). Needs Node.js and Playwright. O=<folder>: keep the pictures of
# the page there
B=$(realpath "$1"); I=$(realpath "$2"); cd "$(dirname "$0")/.."; T=$(mktemp -d); export NODE_PATH=${NODE_PATH:-$(npm root -g 2> /dev/null)}
node -e 'require("playwright")' 2> /dev/null || { echo "0 ok, 0 failed: no Playwright"; rm -rf $T; exit 0; }
bash tests/apk.sh tests/biru $T/biru.apk || exit 1
mkdir -p $T/d/data/system/grants; echo android.permission.ACCESS_FINE_LOCATION > $T/d/data/system/grants/id.tinydroid.biru
P=$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
timeout 120 $B $T/biru.apk --sys $I --data $T/d --serve $P --log 4 > $T/log 2>&1 & M=$!
for i in $(seq 100); do grep -q "Biru: feature" $T/log && break; sleep 0.1; done
timeout 110 node tests/biru.js $P $T/log ${O:-$T}; r=$?
kill $M 2> /dev/null; [ $r = 0 ] || grep "Biru: \|Bluetooth: \|panick" $T/log | cut -c1-200 | tail -40
rm -rf $T; exit $r
