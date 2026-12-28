#!/bin/bash
# mac.sh: tools/mac.sh on a made-up Mac: programs of the same names stand in for those of macOS, for Lima and for what the machine installs. It shows that the script asks, does things in the
# right order and goes on where it stopped; not that a real Mac does the same. SHELL32=<file>: a bash 3.2 to run it with, as macOS has it. With bsdtar installed, that is the tar of the Mac.
cd "$(dirname "$0")/.." || exit 1; T=$(mktemp -d); trap 'kill $(cat $T/machine/device $T/home/.tinydroid/pid 2> /dev/null) $B 2> /dev/null; rm -rf $T' EXIT; B=
N=0; F=0; ok() { N=$((N + 1)); echo "$1: ok"; }; bad() { F=$((F + 1)); echo "$1: FAILED"; tail -25 $T/out; }
has() { grep -qF -- "$2" $3 && ok "$1" || bad "$1"; }; hasnt() { ! grep -qF -- "$2" $3 && ok "$1" || bad "$1"; }
mkdir -p $T/mac $T/linux $T/repo/tools/dev $T/repo/core/src/target $T/repo/target $T/repo/image/system $T/repo/.cargo $T/home $T/machine $T/pack/lima/bin
stub() { { echo '#!/bin/bash'; cat; } > "$1"; chmod +x "$1"; }
# ---- the Mac ----
stub $T/mac/uname <<< 'case "$1" in -s) echo Darwin;; *) echo x86_64;; esac'
stub $T/mac/sw_vers <<< 'echo ${MACOS:-14.7.1}'
stub $T/mac/sysctl <<< '[ -n "$APPLE" ] && echo 1 || exit 1'
stub $T/mac/id <<< 'echo 501'
stub $T/mac/open <<< 'echo "open $*" >> $T/calls'
stub $T/mac/defaults <<< 'echo "${LANGUAGE_OF_MAC:-id_ID}"'
stub $T/mac/shasum <<< 'shift 2; exec sha256sum "$@"'
stub $T/mac/nc <<< 'exec 3<> /dev/tcp/127.0.0.1/$3'
stub $T/mac/curl <<'E'
case "$*" in *github.com*) echo "curl $*" >> $T/calls; while [ "$1" != -o ]; do shift; done; cp $T/lima.tar.gz "$2";; *) exec /usr/bin/curl "$@";; esac
E
if command -v bsdtar > /dev/null; then ln -s "$(command -v bsdtar)" $T/mac/tar; fi
stub $T/pack/lima/bin/limactl <<'E'
echo "limactl $*" >> $T/calls; H=$LIMA_HOME
case "$1" in
    --version) echo "limactl version 2.3.2";;
    list) if [ "$2" = -q ]; then ls $H 2> /dev/null; else cat $H/$4/status; fi;;
    create) for a; do case $a in --name=*) n=${a#--name=};; esac; done; mkdir -p $H/$n; cp "$a" $T/machine.yaml; echo Stopped > $H/$n/status;;
    start) echo Running > $H/$3/status;;
    stop) echo Stopped > $H/$2/status;;
    delete) kill $(cat $T/machine/device 2> /dev/null) 2> /dev/null; rm -r $H/$3; rm -rf $T/machine; mkdir $T/machine;;
    shell) [ "$2 $3 $4" = "--workdir / tinydroid" ] || exit 9; [ "$(cat $H/$4/status)" = Running ] || exit 8; shift 4; exec env -i T=$T APPLE=$APPLE HOME=$T/machine PATH=$T/linux:/usr/bin:/bin "$@";;
esac
E
tar -czf $T/lima.tar.gz -C $T/pack/lima .
# ---- the machine ----
stub $T/linux/uname <<< '[ -n "$APPLE" ] && echo aarch64 || echo x86_64'
stub $T/linux/sudo <<< '[ "$1" != -E ] || shift; exec "$@"'
stub $T/linux/apt-get <<< 'echo "apt-get $*" >> $T/calls'
stub $T/linux/dpkg <<< 'echo "dpkg $*" >> $T/calls'
stub $T/linux/rustup <<< 'echo "rustup $*" >> $T/calls'
stub $T/linux/journalctl <<< 'echo "the last words"'
stub $T/linux/cargo <<< 'echo "cargo $* for ${CARGO_BUILD_TARGET:-this one}" >> $T/calls; d=target/${CARGO_BUILD_TARGET:+$CARGO_BUILD_TARGET/}quick; mkdir -p $d; echo program > $d/tinydroid; chmod +x $d/tinydroid'
stub $T/linux/curl <<< 'echo "mkdir -p ~/.cargo/bin; cp $T/linux/cargo $T/linux/rustup ~/.cargo/bin/"'
stub $T/linux/systemctl <<< 'case "$1" in is-active) kill -0 $(cat ~/device 2> /dev/null) 2> /dev/null;; stop) kill $(cat ~/device); rm ~/device; echo "end of the device" >> $T/calls;; esac'
stub $T/linux/systemd-run <<'E'
echo "systemd-run $*" >> $T/calls; while [ "$1" != --serve ]; do shift; done
[ ! -e $T/dies ] || exit 0
mkdir -p ~/storage ~/page; echo Tinydroid > ~/page/index.html; python3 -m http.server -b 127.0.0.1 -d ~/page $2 > /dev/null 2>&1 9>&- & echo $! > ~/device
E
# ---- the source code ----
echo x > $T/repo/core/src/target/file; echo x > $T/repo/target/big; echo x > $T/repo/image/system/mine; echo 1 > $T/repo/version
echo 'read -r a; [ "$a" = "y, I have read it" ] || exit 1; echo "licence" >> $T/calls; mkdir -p image/system ~/tinydroid-alat; echo x > image/system/x; touch ~/tinydroid-alat/fwstubs.jar' > $T/repo/tools/dev/siapkan.sh
echo 'echo java >> $T/calls' > $T/repo/tools/dev/java.sh
cp tools/mac.sh $T/repo/tools/
P=$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
mac() { : > $T/calls; env -i T=$T APPLE=$APPLE MACOS=$MACOS LANGUAGE_OF_MAC=$LANGUAGE_OF_MAC HOME=$T/home PATH=$T/mac:/usr/bin:/bin LD_LIBRARY_PATH=$LIB32 ${SHELL32:-bash} $T/repo/tools/mac.sh "$@" > $T/out 2>&1; }
APPLE= MACOS= LANGUAGE_OF_MAC=

bash tools/mac.sh < /dev/null > $T/out 2>&1; has "not on Linux" "This script is for macOS" $T/out
MACOS=12.7 mac -y; has "a macOS that is too old" "needs macOS 13" $T/out
mac < /dev/null && bad "nobody there to answer" || { [ ! -e $T/home/.tinydroid ] && ok "nobody there to answer" || bad "nobody there to answer"; }
# somebody at a terminal who says no
: > $T/calls; T=$T python3 - $T ${SHELL32:-bash} > $T/out 2>&1 <<'E'
import os, pty, sys
t, sh = sys.argv[1:]; e = dict(T=t, HOME=t + '/home', PATH=t + '/mac:/usr/bin:/bin', LD_LIBRARY_PATH=os.environ.get('LIB32', '')); p, f = pty.fork()
if p == 0: os.execvpe(sh, [sh, t + '/repo/tools/mac.sh'], e)
s = b''
while b'[y/N]' not in s: s += os.read(f, 4096)
os.write(f, b'n\n'); print(s.decode(), os.waitstatus_to_exitcode(os.waitpid(p, 0)[1]))
E
has "it says what it fetches" "Google's licence" $T/out; [ ! -s $T/calls ] && [ ! -e $T/home/.tinydroid ] && ok "no is no" || bad "no is no"
mac -y; has "something else than Lima" "checksum is another one" $T/out; [ -z "$(ls -A $T/home/.tinydroid)" ] && ok "and nothing of it stays" || bad "and nothing of it stays"
sed -i "s/^\(SUM_[a-z0-9_]*\)=.*/\1=$(sha256sum $T/lima.tar.gz | cut -d' ' -f1)/" $T/repo/tools/mac.sh
mac -y --port $P < /dev/null; has "nobody accepts Google's licence" "Without Android's system image" $T/out; hasnt "so nothing is built" "cargo build" $T/calls
mac -y --port $P <<< "y, I have read it" && ok "everything" || bad "everything"
hasnt "what is there is not fetched again" "github.com" $T/calls; has "the licence is accepted by whoever sits there" "licence" $T/calls
has "Lima's own driver" "vmType: vz" $T/machine.yaml; hasnt "no Rosetta on Intel" "rosetta" $T/machine.yaml; has "built for this processor" "for this one" $T/calls
has "how it starts" "--setenv=LANG=id_ID.UTF-8 -- $T/machine/src/target/quick/tinydroid --sys $T/machine/src/image --data $T/machine/storage --serve $P --net --share /mnt/computer" $T/calls
has "the browser" "open http://localhost:$P" $T/calls; [ -d $T/home/Tinydroid ] && ok "the shared folder" || bad "the shared folder"
[ -e $T/machine/src/core/src/target/file ] && [ -d $T/machine/src/.cargo ] && [ ! -e $T/machine/src/target/big ] && [ ! -e $T/machine/src/image/system/mine ] && ok "what was built on the Mac stays there" || bad "what was built on the Mac stays there"
mac && ok "once more" || bad "once more"; hasnt "it runs already" "systemd-run" $T/calls; has "at the same port" "open http://localhost:$P" $T/calls
mac stop; has "the device ends first" "end of the device" $T/calls; has "then the machine" "limactl stop tinydroid" $T/calls
python3 -m http.server -b 127.0.0.1 -d $T/pack $P > /dev/null 2>&1 & B=$!; sleep 1; mac --port $P; has "the port is taken" "Another program on this Mac has port $P" $T/out; kill $B; wait $B 2> /dev/null; B=
touch $T/dies; mac --port $P; has "it ends at once" "the last words" $T/out; rm $T/dies
LANGUAGE_OF_MAC='zh-Hans_CN@calendar=x' mac --port $P -- --adb --fps 30; has "options and another language" "LANG=zh_CN.UTF-8" $T/calls; has "all of them" "--share /mnt/computer --adb --fps 30" $T/calls
echo mine > $T/machine/storage/data; echo 2 > $T/repo/version; mac --port $P update < /dev/null && ok "a newer version" || bad "a newer version"
[ "$(cat $T/machine/src/version)$(cat $T/machine/storage/data)" = 2mine ] && [ -e $T/machine/src/image/system/x ] && ok "data and image stay" || bad "data and image stay"; hasnt "no second question of Google" "licence" $T/calls
mac stop; mkdir -p $T/pack/tinydroid-linux-x86_64/image/system; cp $T/machine/src/target/quick/tinydroid $T/pack/tinydroid-linux-x86_64/; tar -cJf $T/p.tar.xz -C $T/pack tinydroid-linux-x86_64
mac --port $P --package $T/p.tar.xz; has "a finished package" "-- $T/machine/program/tinydroid --sys $T/machine/program/image" $T/calls; has "the same data" mine $T/machine/storage/data
mac extras; has "extras" "chromium" $T/calls
mac -y remove; [ ! -e $T/home/.tinydroid ] && [ -d $T/home/Tinydroid ] && ok "all gone" || bad "all gone"
# ---- the program for macOS itself ----
D=$T/pack/tinydroid-macos-x86_64 H=$T/home/.tinydroid; mkdir -p $D/image/system
stub $D/tinydroid <<'E'
echo "tinydroid $LANG $*" >> $T/calls; echo "first words"; [ ! -e $T/dies ] || exit 0
while [ "$1" != --data ]; do shift; done; mkdir -p "$2"; while [ "$1" != --serve ]; do shift; done
exec -a "$0" python3 -m http.server -b 127.0.0.1 -d "$HOME" $2 2> /dev/null
E
tar -cJf $T/m.tar.xz -C $T/pack tinydroid-macos-x86_64; own() { cat $H/pid; }; gone() { case "$(ps -o stat= -p $1)" in ""|Z*) return 0;; esac; return 1; }
mac --package $T/m.tar.xz < /dev/null && bad "it asks here, too" || { [ ! -e $H ] && ok "it asks here, too" || bad "it asks here, too"; }
APPLE=1 mac -y --package $T/m.tar.xz; has "not on Apple silicon" "for Intel Macs" $T/out; MACOS=10.15.7 mac -y --package $T/m.tar.xz; has "nor on an old macOS" "needs macOS 11" $T/out; [ ! -e $H ] && ok "and nothing is there" || bad "and nothing is there"
MACOS=11.7 mac -y --port $P --package $T/m.tar.xz -- --adb && ok "the program for macOS" || bad "the program for macOS"
has "how that starts" "tinydroid id_ID.UTF-8 --sys $H/program/image --data $H/storage --serve $P --net --share $T/home/Tinydroid --adb" $T/calls; has "in the browser" "open http://localhost:$P" $T/calls
hasnt "without a machine" "limactl" $T/calls; hasnt "and nothing is fetched" "curl" $T/calls; a=$(own); kill -0 $a && ok "it goes on" || bad "it goes on"
mac && [ "$(own)" = $a ] && ok "that runs already" || bad "that runs already"; hasnt "and is not started again" "--serve" $T/calls; mac log; has "its log" "first words" $T/out
mac stop && gone $a && [ ! -e $H/pid ] && ok "it ends" || bad "it ends"; mac stop && ok "twice, too" || bad "twice, too"
echo $$ > $H/pid; mac --port $P; kill -0 $$ && [ "$(own)" != $$ ] && ok "the number of another program" || bad "the number of another program"; echo mine > $H/storage/data
echo newer > $D/image/system/version; tar -cJf $T/m.tar.xz -C $T/pack tinydroid-macos-x86_64; a=$(own); mac update; has "a newer one is a package" "--package FILE" $T/out
mac update --port $P --package $T/m.tar.xz < /dev/null && gone $a && [ "$(cat $H/program/image/system/version) $(cat $H/storage/data)" = "newer mine" ] && ok "a newer one, and the data stays" || bad "a newer one, and the data stays"
mac shell; has "no shell without a machine" "runs on this Mac itself" $T/out; mac extras; has "nor extras" "fonts of this Mac" $T/out; mac stop
touch $T/dies; mac --port $P; has "that ends at once" "first words" $T/out; unlink $T/dies; tar -cJf $T/x.tar.xz -C $D --transform 's,^,tinydroid-macos-x86_64/,' image
mac --package $T/x.tar.xz; has "something else in it" "could not be unpacked" $T/out; [ -x $H/program/tinydroid ] && ! ls -d $H/new.* 2> /dev/null && ok "and the old one stays" || bad "and the old one stays"
# from the one to the other: never two devices
mac --port $P; a=$(own); mac -y --port $P --package $T/p.tar.xz && gone $a && [ -e $H/storage/data ] && ok "over to a machine" || bad "over to a machine"; has "which has the program now" "systemd-run" $T/calls
mac -y --port $P --package $T/m.tar.xz && ok "and back" || bad "and back"; has "and the machine ends" "limactl stop tinydroid" $T/calls; has "with its device before it" "end of the device" $T/calls
a=$(own); mac -y remove; [ ! -e $H ] && [ -d $T/home/Tinydroid ] && gone $a && ok "all of it gone" || bad "all of it gone"
APPLE=1 mac -y --port $P <<< "y, I have read it" && ok "Apple silicon" || bad "Apple silicon"
has "with Rosetta" "rosetta: { enabled: true" $T/machine.yaml; has "for the other processor" "for x86_64-unknown-linux-gnu" $T/calls; has "whose C library is there" "libc6:amd64" $T/calls; has "the program" "$T/machine/src/target/x86_64-unknown-linux-gnu/quick/tinydroid --sys" $T/calls
APPLE=1 mac -y remove
echo "$N ok, $F failed"; [ $F = 0 ]
