#!/bin/bash
# kabar.sh <tinydroid binary> <image>: notifications outlive their app (java/tinydroid/Notes.java, tests/kabar): on the home screen, after the program was started again, and what happens when somebody touches them
# there. Needs a program with the feature `trace`. What the desktop of a Mac gets is in jendela.sh.
B=$(realpath "$1"); I=$(realpath "$2"); cd "$(dirname "$0")/.."; T=$(mktemp -d); trap 'rm -rf $T' EXIT; N=0; F=0
A=/data/app/kabar.apk; mkdir -p $T/d/data/app; bash tests/apk.sh tests/kabar $T/d$A && bash tests/apk.sh tests/hello $T/d/data/app/hello.apk || exit 1
go() { local o=(); [ "$1" = hello ] && o=(--open /data/app/hello.apk) || [ "$1" = - ] || o=(--open "$A intent:#Intent;component=id.tinydroid.kabar/.Kabar;S.what=$1;end"); timeout 60 $B --sys $I --data $T/d --size 540x960 --dpi 240 --log 4 "${o[@]}" --script "$2" > $T/one 2>&1; cat $T/one >> $T/log; }
said() { grep -o ' I Kabar: .*' $T/one | sed 's/.*Kabar: //' | paste -sd'|'; }
kept() { ls $T/d/data/system/notes 2>/dev/null | grep -o 'kabar-[0-9a-f]*' | sort | paste -sd' '; }
is() { if [ "$2" = "$3" ]; then N=$((N + 1)); echo "kabar: $1: ok"; else F=$((F + 1)); echo "kabar: $1: FAILED: \"$2\", and not \"$3\""; tail -${LINES_:-12} $T/one; fi; }
new() { rm -rf $T/d/data/system/notes; }
# (the first one stands at the top of the list)
HOME_="until tinydroid.home 20000; wait 1000"; PULL="tap 200 10; wait 600"; FIRST="tap 200 120"
go - "until tinydroid.home 20000; wait 2500"
go "surat" "until Kabar 20000; wait 700; key 3; $HOME_"
is "it stays when its app is closed" "$(kept)" "kabar-1"
go - "$HOME_; $PULL; $FIRST; until Baca 9000; wait 500; key 4; wait 1200"
is "touched after a new start: the app as it was left, and on top of it the page with all that is in the intent" "$(said)" "utama kembali surat|baca surat, isi surat"
is "one that goes when it is touched" "$(kept)" ""
new; go "surat sematan" "until Kabar 20000; wait 700"
go "daftar" "until Kabar 20000; wait 700"
is "the app finds what it had posted, with its picture" "$(said | cut -d'|' -f2)" "daftar a b:1:y:312x233:c02000 null:6:null; on true"
go - "$HOME_; $PULL; tap 470 782; wait 2500"
is "swept away, also what its app wanted to stay; the app hears of the one that asks for it" "$(said) $(kept)" "tombol buang, isi buang, null "
new; go "obrolan" "until Kabar 20000; wait 700; key 3; $HOME_; $PULL; tap 75 215; wait 2500"
is "a button works without opening the app" "$(said) $(grep -c 'Drawn.*Kabar' $T/one)" "utama baru obrolan|tombol dibaca, isi dibaca, null 1"
go - "$HOME_; $PULL; tap 185 215; wait 400; text halo; ${SHOT:+shot $SHOT; }tap 485 230; wait 2500"
is "an answer" "$(said)" "tombol balas, isi balas, halo"
go "daftar" "until Kabar 20000; wait 500"; is "and what the app says to it, while it lies beside the home screen, is there later" "$(said | cut -d'|' -f2)" "daftar null:2:null; on true"
new; go "obrolan" "until Kabar 20000; wait 700; key 3; $HOME_; $PULL; $FIRST; until Baca 9000; wait 500"
is "one that leads to a receiver, which opens a page" "$(said)" "utama baru obrolan|tombol loncat, isi loncat, null|baca loncat, null"
# (as from the home screen, with nothing to come back to)
new; rm -rf $T/d/data/system/state; go "balik;action=android.intent.action.MAIN;category=android.intent.category.LAUNCHER" "until Kabar 20000; wait 700; key 3; $HOME_; $PULL; $FIRST; until Kabar 9000; wait 700"
is "one that only brings the app back" "$(said) $(kept)" "utama baru balik|utama kembali balik kabar-3"
go hello "until hello 20000; wait 700; $PULL; ${SHOT:+shot $SHOT.lain.png; }$FIRST; until Kabar 9000; wait 700"
is "also in the list of another app" "$(said) $(grep -c 'icon of a notif' $T/one)" "utama baru null 0"
new; go "unduh depan sebentar" "until Kabar 20000; wait 900; key 3; $HOME_"
is "what lives with the process goes with it" "$(kept)" "kabar-4"
sleep 5; go - "$HOME_"; is "one that goes by itself does so without its app" "$(kept)" ""
new; echo "id.tinydroid.kabar 11 1" > $T/d/data/system/appops; go "surat daftar" "until Kabar 20000; wait 700"
is "nothing of an app that may not" "$(said | cut -d'|' -f2) $(kept)" "daftar; on false "; rm $T/d/data/system/appops
go "surat" "until Kabar 20000; wait 700"; rm $T/d$A; go - "$HOME_; $PULL; wait 300"; is "nothing of an app that is not there any more" "$(kept)" ""
grep -a "panick\|FATAL" -A6 $T/log | cut -c1-200 | head -20; echo "$N ok, $F failed"; exit $((F > 0))
