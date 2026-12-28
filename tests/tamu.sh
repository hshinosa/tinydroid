#!/bin/bash
# tamu.sh: an app that talks to another one, which then lives beside it (java/tinydroid/Guest.java): services, a provider, broadcasts, a page with an answer, and what happens when the other one falls;
# and that no program gets at the page of a released app that way.
# P=<profile> SYS=<image>
cd "$(dirname "$0")/.."; S=$(realpath ${SYS:-image}); M=$(realpath target/${P:-debug}/tinydroid); T=$(mktemp -d); trap 'rm -rf $T' EXIT
unset JAVA_TOOL_OPTIONS _JAVA_OPTIONS; N=0; F=0; : > $T/log
keytool -genkeypair -keystore $T/k -storepass android -keypass android -alias k -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Somebody else" > /dev/null 2>&1
A=$T/d/data/app; mkdir -p $A $T/s
apk() { bash tests/apk.sh "$@" >> $T/apk.log 2>&1 || { cat $T/apk.log; exit 1; }; }
export KEY=$T/k; RELEASE=1 apk tests/tamu/tamu $A/tamu.apk; unset KEY; apk tests/tamu/tuan $A/tuan.apk
bash tests/bagian/build.sh $T/s >> $T/apk.log 2>&1; cp $T/s/base.apk $A/lain.apk
# the home screen has to look into what is new first
home() { timeout 60 $M --sys $S --data $T/d --log 4 --script "until tinydroid.home 20000; wait 2500" > $T/home.log 2>&1; }
open() { local s=$1; shift; timeout 120 $M --sys $S --data $T/d --log 4 --open "/data/app/tuan.apk $1" --script "until Tuan 20000; $s; wait 200" > $T/one 2>&1; cat $T/one >> $T/log; }
is() { if [ "$2" = "$3" ]; then N=$((N + 1)); echo "tamu: $1: ok"; else F=$((F + 1)); echo "tamu: $1: FAILED: $2, and not $3"; fi; }
home; open "suite 60000"
grep -A6 'Suite: .*FAILED\|panick' $T/log | cut -c1-220
N=$(grep -c 'Suite: .*: ok' $T/log); F=$(grep -c 'Suite: .*FAILED' $T/log); grep -q 'Suite: done' $T/log || { echo "the end: FAILED, it did not get there"; F=$((F + 1)); }
with() { echo "intent:#Intent;component=id.tinydroid.tuan/.Tuan;S.what=$1;end"; }
open "until Halaman 20000; wait 500; tap 100 100" "$(with page)"
is "a program gets nothing out of the page of a released app" "$(grep -c 'id.tinydroid.tamu is not debuggable' $T/one)" 1
cp $T/log ${LOGTO:-/tmp/tamu.log}
echo "$N ok, $F failed"; [ $F = 0 ]
