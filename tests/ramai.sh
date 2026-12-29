#!/bin/bash
# ramai.sh [scene...]: how long the main thread waits beside threads that are always busy (tests/ramai), and how far those get. Scenes: sepi (main alone: what this
# computer itself does), tanpa (4 ms of work for each beat beside ten threads), foto (one of the ten decodes a big picture again and again), penuh (main has 20 ms
# of work for each beat: the others still need something). Scenes for core/src/hands.rs, at so many pictures a second (tests/ramai/jni): lonjakan30, lonjakan60 (a list
# is scrolled while native threads work in short bursts), luar30 (the packets come from a server outside of the app), tunggu30 (main waits for one of the native threads
# in each picture). And muat: native threads unpack while Java always has work; how far each gets (Muat.java). From outside: HANDS (which TINYDROID_HANDS), EXTRA ("S.kerja=13;": more for
# the main thread), BIN, SYS, O (logs), S (seconds), ARGS
cd "$(dirname "$0")/.."; BIN=${BIN:-target/${P:-quick}/tinydroid}; SYS=${SYS:-image}; O=${O:-target/ramai}; mkdir -p $O; A=${APK:-target/ramai.apk}; S=${S:-12}
[ -f $A ] && [ -z "$(find tests/ramai tests/apk.sh -newer $A -type f)" ] || bash tests/apk.sh tests/ramai $A > $O/apk.log 2>&1 || { cat $O/apk.log; exit 1; }
one() {
  local n=$1 x D=$(mktemp -d); case $n in sepi) x="S.sepi=1";; tanpa) x="S.kerja=4";; foto) x="S.foto=1";; penuh) x="S.kerja=20";; *) echo "$n: no such scene" > $O/$n.txt; return;; esac
  timeout $((S + 60)) $BIN $A --sys $SYS --data $D --no-adb --log 4 --size 480x854 $ARGS --open "/data/app/base.apk intent:#Intent;action=android.intent.action.MAIN;component=id.tinydroid.ramai/.Ramai;$x;S.detik=$S;end" --script "suite $((S * 1000 + 45000)); mem" > $O/$n.log 2>&1 < /dev/null
  { echo "== $n"; grep -a " ramai: " $O/$n.log | sed 's/.* ramai: /   /' | grep -v selesai | cut -c1-420; grep -aE "held up in|frames per second,|FATAL|panicked" $O/$n.log | head -4 | cut -c1-900; grep -aq "ramai: selesai" $O/$n.log || { echo "   not finished:"; tail -5 $O/$n.log | cut -c1-300; }; } > $O/$n.txt; rm -rf $D
}
# processor time (ms) and memory of a process while the app measures
burst() {
  local n=$1 x=$EXTRA D=$(mktemp -d) f=${1//[a-z]} l=$O/$1.log port= q= p k m=0 s=0 c=0 r t0 t1; rm -f $l
  [[ $n = tunggu* ]] && x="S.tunggu=1;$x"
  [[ $n = luar* ]] && { rm -f $D/port; python3 -c '
import socket, struct, sys, time
l = socket.create_server(("127.0.0.1", 0)); open(sys.argv[1] + "~", "w").write(str(l.getsockname()[1])); import os; os.rename(sys.argv[1] + "~", sys.argv[1]); l.settimeout(60); s, _ = l.accept(); s.setsockopt(6, 1, 1); n = time.monotonic()
while True:
    n += 5 / 450; time.sleep(max(0, n - time.monotonic())); t = struct.pack("<q", time.clock_gettime_ns(time.CLOCK_MONOTONIC))
    try: s.sendall((t + bytes(4088)) * 5)
    except OSError: break
' $D/port & q=$!; until [ -f $D/port ]; do sleep 0.05; done; port="S.pintu=$(cat $D/port);"; rm $D/port; }
  env ${HANDS:+TINYDROID_HANDS=$HANDS} timeout $((S + 60)) $BIN $A --sys $SYS --data $D --no-adb --log 4 --size 480x854 --fps $f ${port:+--net} $ARGS --open "/data/app/base.apk intent:#Intent;action=android.intent.action.MAIN;component=id.tinydroid.ramai/.Lonjak;${port}${x}S.detik=$S;end" --script "suite $((S * 1000 + 45000)); jit; mem" > $l 2>&1 < /dev/null & p=$!
  until grep -aq "ramai: mulai" $l 2> /dev/null || ! kill -0 $p 2> /dev/null; do sleep 0.05; done; k=$(pgrep -P $p | head -1); k=${k:-$p}; t0=$(awk '{ print $14 + $15 }' /proc/$k/stat 2> /dev/null)
  until grep -aq "ramai: cukup" $l || ! kill -0 $p 2> /dev/null; do t1=$(awk '{ print $14 + $15 }' /proc/$k/stat 2> /dev/null); r=$(awk '/VmRSS/ { print $2 }' /proc/$k/status 2> /dev/null); r=${r:-0}; s=$((s + r)) c=$((c + 1)); [ $r -gt $m ] && m=$r; sleep 0.1; done; wait $p; [ -n "$q" ] && { kill $q; wait $q; } 2> /dev/null
  { echo "== $n${HANDS:+, TINYDROID_HANDS=$HANDS}"; grep -a " ramai: " $l | sed 's/.* ramai: /   /' | grep -v "selesai\|mulai\|cukup" | cut -c1-420; echo "   processor $(((t1 - t0) * 100 / S / $(getconf CLK_TCK)))% of one core; rss $((s / (c + !c) / 1024)) MB on average, at most $((m / 1024))"; grep -a "hands came" $l | cut -c1-300; [ -n "$MORE" ] && grep -a "frames per second,\|late frames" $l | head -3 | cut -c1-900; grep -aE "FATAL|panicked|gagal" $l | head -4 | cut -c1-600; grep -aq "ramai: selesai" $l || { echo "   not finished:"; tail -5 $l | cut -c1-300; }; } > $O/$n.txt; rm -rf $D
}
loading() {
  local n=$1 l=$O/$1.log D=$(mktemp -d)
  env ${HANDS:+TINYDROID_HANDS=$HANDS} timeout $((S + 60)) $BIN $A --sys $SYS --data $D --no-adb --log 4 --size 480x854 --game $ARGS --open "/data/app/base.apk intent:#Intent;action=android.intent.action.MAIN;component=id.tinydroid.ramai/.Muat;${EXTRA}S.detik=$S;end" --script "suite $((S * 1000 + 45000)); jit; mem" > $l 2>&1 < /dev/null
  { echo "== $n${HANDS:+, TINYDROID_HANDS=$HANDS}"; grep -a " ramai: " $l | sed 's/.* ramai: /   /' | grep -v "selesai\|mulai\|cukup"; grep -a "hands came" $l | cut -c1-200; grep -aE "FATAL|panicked" $l | head -4 | cut -c1-600; grep -aq "ramai: selesai" $l || { echo "   not finished:"; tail -5 $l | cut -c1-300; }; } > $O/$n.txt; rm -rf $D
}
set -- "${@:-sepi}" $([ $# = 0 ] && echo tanpa foto penuh lonjakan30 lonjakan60 tunggu30 tunggu60 muat); for n; do if [[ $n =~ ^(lonjakan|luar|tunggu)[0-9]+$ ]]; then burst $n; elif [ $n = muat ]; then loading $n; else one $n; fi; done
for n; do cat $O/$n.txt; done; ! grep -q "no such\|not finished\|FATAL\|panicked" $(for n; do echo $O/$n.txt; done)
