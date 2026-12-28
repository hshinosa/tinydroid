#!/bin/bash
# macos.sh <folder> <folder for logs and pictures>: the program for Intel Macs, on one. The first folder has what .github/workflows/macos.yml builds on Linux: mac.tar.xz, hello.apk, suite.apk, apksigner.jar.
# For the bash 3.2 and the tools that come with macOS. Every part runs, whatever happened to those before, because what goes wrong here can only be seen here.
I=$(cd "$1" && pwd); mkdir -p "$2"; O=$(cd "$2" && pwd); cd "$(dirname "$0")/.." || exit 1
T=$(mktemp -d); N=0; F=0; mkdir -p "$T/bin" target/quick
# macOS has no `timeout`
printf '#!/usr/bin/perl\nalarm shift @ARGV; exec @ARGV or exit 127;\n' > "$T/bin/timeout"; chmod +x "$T/bin/timeout"; export PATH=$T/bin:$PATH
sw_vers; sysctl -n machdep.cpu.brand_string
tar -xJf "$I/mac.tar.xz" -C "$T" || exit 1
P=$T/tinydroid-macos-x86_64/Tinydroid.app/Contents/Resources; cp "$P/../MacOS/tinydroid" target/quick/tinydroid; B=$PWD/target/quick/tinydroid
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
mkdir -p "$T/tools/lib"; cp "$I/apksigner.jar" "$T/tools/lib/"; cp "$I/suite.apk" target/suite.apk
SYS=$P/image BT=$T/tools P=quick WEB=0 T=400 MS=300000 LOGTO=$O/suite.txt bash tests/suite.sh > "$O/suite.log" 2>&1; r=$?
if [ $r = 0 ]; then N=$((N + 1)); else F=$((F + 1)); echo "FAILED: suite: code $r"; grep -A6 FAILED "$O/suite.log" | head -150 | cut -c1-240; fi; tail -1 "$O/suite.log"
# what macOS has written down about programs that fell
sleep 5; for f in $(find ~/Library/Logs/DiagnosticReports -name 'tinydroid*' -newer "$T/begin" | head -4); do cp "$f" "$O/"; echo "---- $f"; head -c 6000 "$f"; echo; done
rm -rf "$T"; echo "$N ok, $F failed"; [ $F = 0 ]
