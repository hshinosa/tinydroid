#!/bin/bash
# bangun.sh [which ...]: alarms and jobs of an app that is not open (java/tinydroid/Later.java): beside the home screen, beside another app, after the program had ended or the computer had slept, and what happens when that
# app falls, takes too long or is opened meanwhile. `debug.later` makes all waits so many times shorter. P=<profile> SYS=<image>
cd "$(dirname "$0")/.."; S=$(realpath ${SYS:-image}); M=$(realpath target/${P:-debug}/tinydroid); T=$(mktemp -d); trap 'rm -rf $T' EXIT
N=0; F=0; : > $T/log; W=" $* "; want() { [ "$W" = "  " ] || [[ "$W" = *" $1 "* ]]; }
for a in bangun hello; do [ -f target/$a.apk ] && [ -z "$(find tests/$a tests/apk.sh -newer target/$a.apk -type f)" ] || bash tests/apk.sh tests/$a target/$a.apk > $T/apk.log 2>&1 || { cat $T/apk.log; exit 1; }; done
mkdir -p $T/new/data/app; cp target/bangun.apk target/hello.apk $T/new/data/app/
# the home screen has to look into what is new first
timeout 60 $M --sys $S --data $T/new --log 4 --script "until tinydroid.home 20000; wait 2500" > $T/home.log 2>&1
is() { if [ "$2" = "$3" ]; then N=$((N + 1)); echo "bangun: $1: ok"; else F=$((F + 1)); echo "bangun: $1: FAILED: \"$2\", and not \"$3\""; grep -v " [DV] \|Other(" $T/one | tail -${L:-30} | cut -c1-200; fi; }
fresh() { rm -rf $T/d; cp -a $T/new $T/d; }
go() { echo "---- $*" >> $T/log; timeout 100 $M --sys $S --data $T/d --log 4 $NET --prop debug.later=${FAST:-10} "$@" > $T/one 2>&1; cat $T/one >> $T/log; }
# with <what the app is to ask for> <what happens then> [option ...]
with() { local w=$1 s=$2; shift 2; go "$@" --open "/data/app/bangun.apk intent:#Intent;component=id.tinydroid.bangun/.Bangun%24Layar;S.what=$w;end" --script "until Bangun 20000; wait 300; $s"; }
alone() { go --script "until tinydroid.home 20000; $1"; }
said() { sed -n 's/.* I Bangun: //p' $T/one; }
# how often it has said that
times() { said | grep -c "^$1"; }
has() { grep -c "$1" $T/one; }
home="key 3; until tinydroid.home 20000"; other="app id.tinydroid.hello; until MainActivity 20000"
NET=--net

if want home; then
fresh; with idle:3000,elapsed:3500,gone:2500,listener:2000 "$home; wait 8000"
is "an alarm of a closed app beside the home screen" "$(times 'rings idle in the background \[1, 2, 3\]')" 1
is "what it had with it" "$(times 'rings inner idle in the background')" 1
is "one that counts from the start of the device" "$(times 'rings elapsed in the background')" 1
is "one that was cancelled, and one whose listener is gone" "$(times 'rings gone')$(times listener)" 00
is "the home screen begins anew afterwards" "$(has 'the home screen begins anew')" 1
fi
if want other; then
fresh; with idle:3000,some:2000,repeat:1500 "$other; wait 17000"
is "an alarm beside another app" "$(times 'rings idle in the background')" 1
is "one that repeats, once a minute at most" "$(times 'rings repeat in the background')" 3
is "nobody in the background opens a page" "$(has 'Background activity start')$(times 'the page')" 10
fi
if want jobs; then
fresh; with net:1000 "$home; wait 6000"
is "a job that wants a network" "$(said | grep 'job\|network' | tr '\n' ';')" "job 1 net in the background;network: true;job 1 done;"
fresh; NET= with net:1000,plain:1500 "$home; wait 5000"
is "without one it waits, and another one does not" "$(said | grep 'job' | tr '\n' ';')" "job 2 plain in the background;job 2 done;"
NET= alone "wait 5000"; is "also after a new start" "$(times job)" 0
alone "wait 5000"; is "until there is one" "$(times 'job 1 done')" 1
alone "wait 4000"; is "and it is done once" "$(times job)" 0
fresh; with work:1000,pieces:1200 "$home; wait 4000; asleep 700000; wait 4000"
is "as WorkManager does it, also what it does every 15 minutes" "$(said | grep '^job [456]' | sort -u | tr '\n' ';')" "job 4 done;job 4 work once in the background;job 5 done;job 5 work often in the background;job 6 null in the background;"
is "pieces of work" "$(times 'piece')" 2
with forced,jobs "wait 100"; is "it knows that nobody has stopped it by force" "$(said | grep 'force:\|jobs:' | tr '\n' ';')" "stopped by force: false;jobs: [5];"
with idle:3000,plain:20000 "wait 100"; alone "shell am force-stop id.tinydroid.bangun; wait 6000"
with forced,jobs "wait 100"; is "and when somebody has" "$(said | grep 'force:\|jobs:' | tr '\n' ';')" "stopped by force: true;jobs: [];"
fi
if want missed; then
fresh; with idle:1500,repeat:1000,clock:86400000 "wait 100"; sleep 3
is "the window knows of an alarm clock" "$(grep -c '^id.tinydroid.bangun [0-9]*$' $T/d/data/system/clocks)" 1
alone "wait 4000"; is "what was missed while the program did not run goes off once" "$(times 'rings idle')$(times 'rings repeat')$(has 'alarm of id.tinydroid.bangun, late by')" 111
alone "wait 1200"; is "and not again" "$(times 'rings idle')" 0
fresh; with idle:3600000,elapsed:3600000 "$home; wait 2500; say asleep; asleep 3700000; wait 4000"
is "the computer has slept: what was due meanwhile goes off when it wakes up" "$(sed '1,/== asleep/d' $T/one | grep -c 'rings idle\|rings elapsed')" 2
fi
if want wrong; then
fresh; with crash:1500,idle:2500 "$home; wait 12000"
is "a receiver that falls: the home screen stays, and the app has to wait" "$(times 'rings crash')$(times 'rings idle')$(has 'may work in the background again in')" 111
fresh; FAST=100 with falls:500 "$home; wait 14000"
is "after three times in a row it does nothing more" "$(times 'rings falls')$(has 'has fallen three times')" 31
with idle:1000 "$home; wait 9000"; is "until somebody opens it" "$(times 'rings idle')" 1
for k in sleeps spins async; do
    fresh; with $k:1500 "$other; wait 5000; say then; app id.tinydroid.bangun; until Bangun 20000"
    is "a receiver that takes too long ($k) is ended, and the app in front goes on" "$(times "rings $k")$(has 'and did not come to an end')$(sed '1,/== then/d' $T/one | grep -c 'Drawn("id.tinydroid.bangun')" 111
done
fresh; with exits:1500,idle:4000 "$other; wait 6000; say then; $home; wait 5000"
is "one that ends itself ends nobody else, and is there again in the next process" "$(times 'rings exits')$(sed '1,/== then/d' $T/one | grep -c 'rings idle')$(has 'Hello: onCreate')" 111
fresh; FAST=100 with endless:200 "$home; wait 12000"; is "a job that does not end is told to stop after ten minutes, and goes on later" "$(times 'job 3 is to stop' | sed 's/[2-9]/1/')$(times 'job 3 endless' | sed 's/[3-9]/2/')" 12
fresh; with idle:3600000 "wait 100"; printf id.tinydroid.bangun > $T/d/data/system/busy; alone "wait 500"; is "who worked when the program broke is suspected" "$(has 'the last process ended while id.tinydroid.bangun')$(grep -c '^id.tinydroid.bangun 1 ' $T/d/data/system/later)" 11
fi
if want open; then
fresh; with endless:200 "$home; wait 4000; say now; app id.tinydroid.bangun; until Bangun 20000; wait 5500"
is "it is opened while it works: it goes on in there" "$(sed '1,/== now/d' $T/one | sed -n 's/.* I Bangun: //p' | tr '\n' ';')" "begins;opens;job 3 endless open;"
fresh; with idle:3000,plain:1000 "wait 100"; echo background.id.tinydroid.bangun=0 >> $T/d/data/system/prefs; alone "wait 6000"
is "nothing if the user does not want it" "$(times rings)$(times job)" 00
sed -i /^background/d $T/d/data/system/prefs; alone "wait 6000"; is "and everything again if he does" "$(times rings)$(times 'job 2 done')" 21
fi
if want clock; then
fresh; with clock:3000 "$home; wait 5000; shot $T/clock.ppm; tap 300 600; wait 1500"
is "an alarm clock: it makes noise, and a page comes when nobody is there" "$(times 'noise in the background')$(times 'the page of the alarm, and there is noise')" 11
fresh; with clock:3000 "$other; wait 5000"; is "beside another app there is the notification" "$(times 'noise')$(times 'the page')" 10
fresh; with service:2000 "$other; wait 12000"; is "a service without a notification ends after a while" "$(said | grep '^service' | tr '\n' ';')" "service begins;service ends;"
fi
if want memory; then
fresh; alone "wait 3000; mem"; A=$(sed -n 's/.*private dirty \([0-9]*\) KiB.*/\1/p' $T/one | tail -1)
with idle:4000 "$home; wait 4500; mem; wait 9000; mem"; set -- $(sed -n 's/.*private dirty \([0-9]*\) KiB.*/\1/p' $T/one)
echo "bangun: memory for itself, in KiB: the home screen $A, with a guest that has worked $1, afterwards $2"
is "the memory is back afterwards" "$(($2 < A + 1500))" 1
fi
cp $T/log ${LOGTO:-/tmp/bangun.log}
echo "$N ok, $F failed"; [ $F = 0 ]
