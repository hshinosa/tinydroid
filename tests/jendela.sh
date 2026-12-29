#!/bin/bash
# jendela.sh <tinydroid binary> <image>: the window of a Mac, but for what only a Mac has: its page, its Bluetooth, and how it starts and ends the device (tests/jendela.js). Needs Node.js,
# Playwright and a program with the feature `trace`. O=<folder>: keep the pictures there
B=$(realpath "$1"); I=$(realpath "$2"); cd "$(dirname "$0")/.."; T=$(mktemp -d); O=${O:-$T}; mkdir -p "$O"; export NODE_PATH=${NODE_PATH:-$(npm root -g 2> /dev/null)}
node -e 'require("playwright")' 2> /dev/null || { echo "0 ok, 0 failed: no Playwright"; rm -rf $T; exit 0; }
bash tests/apk.sh tests/biru $T/biru.apk && bash tests/apk.sh tests/hello $T/hello.apk && bash tests/apk.sh tests/kabar $T/kabar.apk || exit 1
mkdir -p $T/d/data/system/grants; echo android.permission.ACCESS_FINE_LOCATION > $T/d/data/system/grants/id.tinydroid.biru
timeout 170 node tests/jendela.js $B $I $T/biru.apk $T/hello.apk $T/kabar.apk $T; r=$?
[ $r = 0 ] || grep "Biru: \|Kabar: \|Open(\|tinydroid: \|Bluetooth: \|panick\|error" $T/log | cut -c1-200 | tail -40
# pictures that do not go through the page, with files for the memory that a Mac has for that (tests/kaca.js)
timeout 150 node tests/kaca.js $B $I $T/hello.apk $T || { r=1; grep "glass: \|panick\|error" $T/kaca.log | cut -c1-200 | tail -20; }
# whose window is gone without a word has no reason to go on
python3 - "$B" "$I" "$T" <<'P' || r=1
import os, subprocess, sys, time, socket
b, i, t = sys.argv[1:]
if os.fork() == 0:
    l = socket.socket(); l.bind(('127.0.0.1', 0)); l.listen(8); l.set_inheritable(True)
    p = subprocess.Popen([b, '--sys', i, '--data', t + '/d2', '--serve', str(l.getsockname()[1]), '--under', f'{l.fileno()},{os.getpid()}'], close_fds=False, stdout=open(t + '/log2', 'w'), stderr=subprocess.STDOUT)
    open(t + '/pid', 'w').write(str(p.pid)); time.sleep(3); os._exit(0)
os.wait(); pid = int(open(t + '/pid').read()); end = time.time() + 5; there = lambda: os.path.exists(f'/proc/{pid}') and open(f'/proc/{pid}/stat').read().rsplit(') ')[1][0] != 'Z'
while there() and time.time() < end: time.sleep(.05)
if there(): print('FAILED: the device goes on without its window'); os.kill(pid, 9); sys.exit(1)
print('1 ok: it ends with its window')
P
[ "$O" = $T ] || cp $T/*.png "$O"; rm -rf $T; exit $r
