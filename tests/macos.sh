#!/bin/bash
# macos.sh <folder> <folder for logs and pictures>: the program for Intel Macs, on one. The first folder has what .github/workflows/macos.yml builds on Linux: mac.tar.xz, hello.apk, suite.apk, apksigner.jar.
# For the bash 3.2 and the tools that come with macOS. Every part runs, whatever happened to those before, because what goes wrong here can only be seen here.
I=$(cd "$1" && pwd); mkdir -p "$2"; O=$(cd "$2" && pwd); cd "$(dirname "$0")/.." || exit 1
T=$(mktemp -d); N=0; F=0; mkdir -p "$T/bin" target/quick
# macOS has no `timeout`
printf '#!/usr/bin/perl\nalarm shift @ARGV; exec @ARGV or exit 127;\n' > "$T/bin/timeout"; chmod +x "$T/bin/timeout"; export PATH=$T/bin:$PATH
sw_vers; sysctl -n machdep.cpu.brand_string
# (which letters of other scripts there can be)
ls ~/Library/Fonts /Library/Fonts /System/Library/Fonts /System/Library/Fonts/Supplemental > "$O/fonts.txt" 2>&1
tar -xJf "$I/mac.tar.xz" -C "$T" || exit 1
P=$T/tinydroid-macos-x86_64; cp "$P/tinydroid" target/quick/tinydroid; B=$PWD/target/quick/tinydroid
mkdir -p ~/Library/Logs/DiagnosticReports; touch "$T/begin"
# name, what its output has to contain, arguments
try() {
    local n=$1 want=$2 r; shift 2
    timeout 120 "$B" --sys "$P/image" --data "$T/$n" "$@" > "$O/$n.log" 2>&1; r=$?
    if [ $r = 0 ] && grep -q "$want" "$O/$n.log"; then N=$((N + 1)); echo "ok: $n"; else F=$((F + 1)); echo "FAILED: $n: code $r"; tail -40 "$O/$n.log" | cut -c1-300; fi
}
"$B" --help > "$O/help.log" 2>&1; echo "--help: code $?"
try plain "== there" --no-jit --script "until tinydroid.home 60000; wait 1000; shot $O/plain.png; mem; say there"
try home "== there" --script "until tinydroid.home 60000; wait 1000; shot $O/home.png; jit; mem; say there"
try hello "== there" "$I/hello.apk" --script "wait 8000; shot $O/hello.png; jit; mem; say there"
# name, what has to be so
ok() { if eval "$2"; then N=$((N + 1)); echo "ok: $1"; else F=$((F + 1)); echo "FAILED: $1"; [ -z "${3:-}" ] || tail -5 "$3" | cut -c1-300; fi; }
# (rss is the first number, the private memory the third)
ok "memory" "grep -q 'mem : rss [1-9][0-9]* KiB, pss [1-9][0-9]* KiB, private dirty [1-9]' '$O/home.log'" "$O/home.log"; grep ' mem : ' "$O"/*.log | cut -c1-200
# one device on a computer (host/src/unix/mac/one.rs)
dev() { local n=$1; shift; "$B" --sys "$P/image" --data "$T/$n" --serve 0 "$@" > "$O/$n.log" 2>&1 & D=$!; }
up() { local k=0; until grep -qs localhost "$O/$1.log"; do k=$((k + 1)); [ $k -lt 100 ] || return 1; sleep 0.1; done; }
dev one-a; A=$D; ok "a device" "up one-a" "$O/one-a.log"
cp "$B" "$T/other"; timeout 20 "$T/other" --sys "$P/image" --data "$T/one-b" --serve 0 > "$O/one-b.log" 2>&1; r=$?
ok "a second one ends with 3 ($r) and knows the number of the first" "[ $r = 3 ] && grep -q 'It is process $A\.' '$O/one-b.log'" "$O/one-b.log"
timeout 20 "$B" --program < /dev/null > "$O/one-c.log" 2>&1; r=$?; ok "nobody starts a program of an app by hand ($r), beside a device" "[ $r = 3 ]" "$O/one-c.log"
# (a shell in between is no way either: it is not this program)
timeout 20 bash -c "'$B' --program < /dev/null; exit \$?" > "$O/one-d.log" 2>&1; r=$?; ok "nor with a shell in between ($r)" "[ $r = 3 ]" "$O/one-d.log"
ok "the first one goes on" "kill -0 $A"
kill -9 "$A"; wait "$A" 2> /dev/null; dev one-e; ok "one that was killed makes room at once" "up one-e" "$O/one-e.log"; kill "$D"; wait "$D" 2> /dev/null
timeout 20 "$B" --program < /dev/null > "$O/one-f.log" 2>&1; r=$?; ok "nor a program without a device ($r)" "[ $r = 3 ]" "$O/one-f.log"
# the way of those who only want to use it, with a home folder of its own and no browser
printf '#!/bin/bash\necho "$@" > "%s/opened"\n' "$T" > "$T/bin/open"; chmod +x "$T/bin/open"; mkdir "$T/me"
mac() { HOME=$T/me bash tools/mac.sh "$@" >> "$O/mac.log" 2>&1; }
ok "tools/mac.sh with the package" "mac -y --port 18473 --package '$I/mac.tar.xz' && grep -q 18473 '$T/opened'" "$O/mac.log"
ok "it goes on" "sleep 3; mac && curl -fs --noproxy '*' http://localhost:18473/ | grep -qi '<html'" "$O/mac.log"
cp "$T/me/.tinydroid/log" "$O/mac-device.log"; ok "it ends" "mac stop && ! curl -fs --noproxy '*' -o /dev/null http://localhost:18473/" "$O/mac.log"
ok "and starts again" "mac --port 18473" "$O/mac.log"; ok "and goes away" "mac -y remove && [ ! -e '$T/me/.tinydroid' ]" "$O/mac.log"
mkdir -p "$T/tools/lib"; cp "$I/apksigner.jar" "$T/tools/lib/"; cp "$I/suite.apk" target/suite.apk
SYS=$P/image BT=$T/tools P=quick WEB=0 T=400 MS=300000 LOGTO=$O/suite.txt bash tests/suite.sh > "$O/suite.log" 2>&1; r=$?
if [ $r = 0 ]; then N=$((N + 1)); else F=$((F + 1)); echo "FAILED: suite: code $r"; grep -A6 FAILED "$O/suite.log" | head -150 | cut -c1-240; fi; tail -1 "$O/suite.log"
# the window: it shows the device, takes pictures of itself, and all of it ends (host/src/unix/mac/window.rs)
A=$T/tinydroid-macos-x86_64/Tinydroid.app; codesign --force -s - "$A" >> "$O/window.log" 2>&1; ok "a signature that holds" "codesign --verify --strict '$A'" "$O/window.log"
APP=$A/Contents/MacOS/tinydroid
# (macOS looks through a program that it has not seen before, which can take a while before it starts. `open` by its whole name: the one in front of it is for tools/mac.sh)
run() {
    local k=0; mkdir -p "$O/$1"; /usr/bin/open -n "$A" --args --data "$T/$1" --shot "$O/$1,$2" ${3:+--open "$3"} > "$O/$1/open.txt" 2>&1; echo "open: $?" >> "$O/$1/open.txt"
    until pgrep -f "$APP" > /dev/null || [ -e "$O/$1/check.txt" ] || [ $k -ge 120 ]; do k=$((k + 1)); sleep 0.5; done; echo "there after $k halves of a second" >> "$O/$1/open.txt"
    sleep 6; screencapture -x "$O/$1/screen.png" 2> /dev/null
}
ends() { local k=0; while pgrep -f "$APP" > /dev/null; do k=$((k + 1)); [ $k -lt "$1" ] || { pkill -9 -f "$APP"; return 1; }; sleep 0.5; done; }
run window 9000; ok "the window ends, and the device with it" "ends 60" "$T/window/window.log"; ok "the page is in it" "grep -q '^up' '$O/window/check.txt' && grep -q '^shape ' '$O/window/check.txt' && [ -s '$O/window/page.png' ]" "$O/window/check.txt"
ok "WebKit lends what the page wants" "grep -q '\"secure\":true,\"media\":true,\"worklet\":true,\"sound\":\"running' '$O/window/check.txt'" "$O/window/check.txt"
run window2 60000; W=$(pgrep -f "$APP.*--shot" | head -1); ok "a second window" "[ -n '$W' ] && kill -9 '$W'" "$O/window2/open.txt"; ok "a device without its window ends as well" "ends 20"
cp "$T/window/tinydroid.log" "$O/window/" 2> /dev/null
# an alarm clock (tests/bangun) rings after 45 seconds, in time, although its app is closed and nobody has seen the window for 39 of them: macOS slows down such programs
if [ -f "$I/bangun.apk" ]; then
    mkdir -p "$T/bangun/data/app" "$O/bangun"; cp "$I/bangun.apk" "$T/bangun/data/app/"; touch "$O/bangun/hide"; echo "key(3, 0)" > "$O/bangun/do.js"
    timeout 120 "$B" --sys "$P/image" --data "$T/bangun" --script "until tinydroid.home 60000; wait 4000" > "$O/bangun/first.log" 2>&1
    run bangun 65000 "/data/app/bangun.apk intent:#Intent;component=id.tinydroid.bangun/.Bangun%24Layar;S.what=clock:45000;end"
    ends 180; cp "$T/bangun/tinydroid.log" "$T/bangun/window.log" "$O/bangun/" 2> /dev/null; L=$O/bangun/tinydroid.log
    grep "Bangun: \|alarm of\|has jumped" "$L" | cut -c1-200; grep "App Nap\|goes on when" "$O/bangun/window.log"; grep "^sound" "$O/bangun/check.txt" | tail -4
    ok "an alarm clock behind a hidden window" "grep -q 'Bangun: rings clock in the background' '$L' && ! grep -q 'late by' '$L'" "$L"
    ok "its page comes, and there is noise" "grep -q 'the page of the alarm, and there is noise' '$L' && grep '^sound' '$O/bangun/check.txt' | tail -1 | grep -q running" "$O/bangun/check.txt"
fi
# what macOS has written down about programs that fell
sleep 5; for f in $(find ~/Library/Logs/DiagnosticReports -name 'tinydroid*' -newer "$T/begin" | head -4); do cp "$f" "$O/"; echo "---- $f"; head -c 6000 "$f"; echo; done
rm -rf "$T"; echo "$N ok, $F failed"; [ $F = 0 ]
