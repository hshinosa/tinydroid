#!/bin/bash
# tamu.sh: an app that talks to another one, which then lives beside it (java/tinydroid/Guest.java): services, a provider, broadcasts, a page with an answer, and what happens when the other one falls;
# that no program gets at the page of a released app that way; and that nobody but microG may show another signature than its own (java/tinydroid/Micro.java).
# P=<profile> SYS=<image> MICROG=<file>: also with a real microG, com.google.android.gms from https://github.com/microg/GmsCore/releases
cd "$(dirname "$0")/.."; S=$(realpath ${SYS:-image}); M=$(realpath target/${P:-debug}/tinydroid); T=$(mktemp -d); trap 'rm -rf $T' EXIT
unset JAVA_TOOL_OPTIONS _JAVA_OPTIONS; N=0; F=0; : > $T/log
B=${BT:-${ALAT:-$HOME/tinydroid-alat}/android-15}
keytool -genkeypair -keystore $T/k -storepass android -keypass android -alias k -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Somebody else" > /dev/null 2>&1
A=$T/d/data/app; mkdir -p $A $T/s
apk() { bash tests/apk.sh "$@" >> $T/apk.log 2>&1 || { cat $T/apk.log; exit 1; }; }
export KEY=$T/k; RELEASE=1 apk tests/tamu/tamu $A/tamu.apk; RELEASE=1 apk tests/tamu/mirip $T/s/mirip.apk; unset KEY; apk tests/tamu/tuan $A/tuan.apk
bash tests/bagian/build.sh $T/s >> $T/apk.log 2>&1; cp $T/s/base.apk $A/lain.apk
# the home screen has to look into what is new first
home() { timeout 60 $M --sys $S --data $T/d --log 4 --script "until tinydroid.home 20000; wait 2500" > $T/home.log 2>&1; }
open() { local s=$1; shift; timeout 120 $M --sys $S --data $T/d --log 4 --open "/data/app/tuan.apk $1" --script "until Tuan 20000; $s; wait 200" > $T/one 2>&1; cat $T/one >> $T/log; }
is() { if [ "$2" = "$3" ]; then N=$((N + 1)); echo "tamu: $1: ok"; else F=$((F + 1)); echo "tamu: $1: FAILED: $2, and not $3"; fi; }
# only one of the two may use the microphone and the camera, and know the place
export TINYDROID_SENSES=1; mkdir -p $T/d/data/system/grants; printf 'android.permission.RECORD_AUDIO\nandroid.permission.CAMERA\nandroid.permission.ACCESS_FINE_LOCATION\n' > $T/d/data/system/grants/id.tinydroid.tuan
home; open "suite 60000"
grep -A6 'Suite: .*FAILED\|panick' $T/log | cut -c1-220
N=$(grep -c 'Suite: .*: ok' $T/log); F=$(grep -c 'Suite: .*FAILED' $T/log); grep -q 'Suite: done' $T/log || { echo "the end: FAILED, it did not get there"; F=$((F + 1)); }
with() { echo "intent:#Intent;component=id.tinydroid.tuan/.Tuan;S.what=$1;end"; }
open "suite 60000" "$(with web)"
if grep -q "Suite: web pages of two apps" $T/one; then N=$((N + $(grep -c 'web pages of two apps: ok' $T/one))); F=$((F + $(grep -c 'web pages of two apps: FAILED' $T/one))); grep "web pages of two" $T/one; else echo "tamu: web pages: not looked at, there is no browser here"; fi
open "until Halaman 20000; wait 500; tap 100 100" "$(with page)"
is "a program gets nothing out of the page of a released app" "$(grep -c 'id.tinydroid.tamu is not debuggable' $T/one)" 1
gms() { open "suite 60000" "$(with gms)"; sed -n 's/.*Suite: gms //p' $T/one; }
of() { java -jar $B/lib/apksigner.jar verify --print-certs $1 2>/dev/null | sed -n 's/.*certificate SHA-256 digest: //p' | head -1; }
yes() { mkdir -p $T/d/data/system; sed -i '/^microg=/d' $T/d/data/system/prefs 2>/dev/null; [ "$1" = 0 ] || echo microg=1 >> $T/d/data/system/prefs; }
R=$(of $T/s/mirip.apk); cp $T/s/mirip.apk $A/gms.apk; home
yes 0; is "one that is called like microG shows its own signature" "$(gms | cut -d' ' -f2-)" "$R null"
yes 1; is "also after somebody has said yes to microG" "$(gms | cut -d' ' -f2-)" "$R null"
if [ -n "$MICROG" ]; then
    R=$(of $MICROG); cp $MICROG $A/gms.apk; home
    yes 0; is "microG shows its own signature as long as nobody has said yes" "$(gms | cut -d' ' -f2-)" "$R null"
    yes 1; X=$(gms); is "and then the one that it asks for" "$([ "$(echo $X | cut -d' ' -f2)" != "$R" ] && echo $X | cut -d' ' -f1,3)" "1095 null"
    # its certificate is still in there, but somebody has been at the file
    python3 -c 'import sys; f = open(sys.argv[1], "r+b"); f.seek(0, 2); n = f.tell() // 2; f.seek(n); b = f.read(1)[0]; f.seek(n); f.write(bytes([b ^ 1]))' $A/gms.apk; home
    is "not if anything in the file is different" "$(gms | cut -d' ' -f2-)" "$R null"
fi
cp $T/log ${LOGTO:-/tmp/tamu.log}
echo "$N ok, $F failed"; [ $F = 0 ]
