#!/bin/bash
# mac.sh: Tinydroid on a Mac, with its screen in the browser of the Mac. There are two ways:
#   - On an Intel Mac, with a package of the program for macOS (--package tinydroid-macos-x86_64.tar.xz, tools/dev/macos.sh): it runs as it is, and nothing is fetched.
#   - Everywhere else the program needs Linux, so this makes a small Linux machine with Lima (https://lima-vm.io) and builds the program in there.
# The first time it says what it is going to do and asks; after that it starts what is there. For the bash 3.2 and the tools that come with macOS. docs/usage.md, "macOS", has the rest.
set -u
VM=tinydroid
BASE=${TINYDROID_MAC:-$HOME/.tinydroid}         # Lima and the machine; the apps and their data are in the machine. Or program/, storage/ (apps and data), log and pid
SHARED=$HOME/Tinydroid                          # what apps see as /sdcard/Computer
SRC=$(cd "$(dirname "$0")/.." && pwd)
# (Homebrew makes no packages for Intel any more, and those who write Lima do. The sums are from the file SHA256SUMS of that version)
LIMA=2.3.2
SUM_x86_64=ee8fdd7001c04ae27056b212cef451a5453fa9533858a2d74773dc8a179f9f6f
SUM_arm64=40fcf4757d218735382c25ac69b82eb6cff87e85f55eb476352372080d92cf51
# a folder of its own, so that nobody else's machines are touched
export LIMA_HOME=$BASE/vm

say() { printf '%s\n' "$*"; }
die() { printf '%s\n' "$*" >&2; exit 1; }
usage() {
    cat <<'E'
tools/mac.sh [start] [options] [-- options of tinydroid]
                  start Tinydroid and open its screen; the first time, set everything up
tools/mac.sh update     build it again from this folder, after git pull for example; apps and data stay
tools/mac.sh stop       end Tinydroid and its Linux machine, if it has one, which gives their memory back
tools/mac.sh extras     in the machine: Chromium for web pages inside apps, and letters of other scripts (Chinese, Arabic ...)
tools/mac.sh log        what Tinydroid has printed
tools/mac.sh shell      a shell in the machine
tools/mac.sh remove     delete Tinydroid with all apps and data, and what was fetched for it

  --port N        the screen is at http://localhost:N (8080)
  --package FILE  take a finished package and build nothing: tinydroid-macos-x86_64.tar.xz needs no Linux machine, but an Intel Mac;
                  tinydroid-...-linux-x86_64.tar.xz goes into one. A newer package takes the place of what is there; apps and data stay
  -y              do not ask whether to set it up. Google asks about its licence in any case

For example: tools/mac.sh -- --adb        then on the Mac: adb connect localhost:5555
             tools/mac.sh -- --no-jit     without translated code, if apps crash
E
}

port=8080 package='' yes='' what=''
while [ $# -gt 0 ]; do
    case "$1" in
        start|update|stop|extras|log|shell|remove) [ -z "$what" ] || die "One thing at a time: $what or $1"; what=$1;;
        --port) port=${2:-}; shift; case "$port" in ''|*[!0-9]*) die "--port wants a number";; esac;;
        --package) package=${2:-}; shift; [ -f "$package" ] || die "There is no file \"$package\"";;
        -y) yes=1;;
        -h|--help|help) usage; exit 0;;
        --) shift; break;;
        *) usage >&2; exit 1;;
    esac
    [ $# -gt 0 ] || die "Something is missing behind the last option"
    shift
done
what=${what:-start}
[ $# = 0 ] || [ "$what" = start ] || die "Options for tinydroid go together with start"

ask() { local a; [ -z "$yes" ] || return 0; [ -t 0 ] || die "This has to be answered in a terminal (or with -y)"; read -r -p "$1 [y/N] " a; case "$a" in y|Y|yes|Yes|YES) return 0;; esac; return 1; }

# ---- what kind of Mac is this? ----
[ "$(uname -s)" = Darwin ] || die "This script is for macOS. On Linux, start the program itself: docs/building.md"
[ "$(id -u)" != 0 ] || die "Not as root, please: nothing here needs that"
# (uname -m says x86_64 on Apple silicon, too, in a terminal that runs under Rosetta)
if [ "$(sysctl -n hw.optional.arm64 2> /dev/null)" = 1 ]; then arch=arm64; else arch=x86_64; fi
version=$(sw_vers -productVersion) major=${version%%.*}
old() {
    die "This is macOS $version, and Lima needs macOS 13 or newer. If System Settings offers a newer one for this Mac, that is the way.
Otherwise there is the version for browsers, which needs no machine and is much slower: docs/building.md, \"WebAssembly\"."
}

# ---- the program for macOS, without a machine ----
native() { [ -x "$BASE/program/tinydroid" ]; }
# is this package one for macOS? (The first name in it says so. What tar says about the end of its output is not of interest)
for_mac() { [ -n "$package" ] && case "$(tar -tf "$package" 2> /dev/null | head -1)" in tinydroid-macos-*) return 0;; *) return 1;; esac; }
# (a number from an earlier time may belong to another program by now)
own_active() { local p; p=$(cat "$BASE/pid" 2> /dev/null) && [ -n "$p" ] && case "$(ps -p "$p" -o command= 2> /dev/null)" in "$BASE/program/tinydroid "*) return 0;; *) return 1;; esac; }
own_stop() {
    local p k=0
    own_active || return 0
    p=$(cat "$BASE/pid"); say "Ending Tinydroid"; kill "$p"
    while own_active; do k=$((k + 1)); if [ "$k" -gt 100 ]; then kill -9 "$p"; fi; sleep 0.2; done
    rm -f "$BASE/pid"
}
own_setup() {
    local t
    [ "$arch" = x86_64 ] || die "This package is for Intel Macs. On this one, tools/mac.sh without it sets up a Linux machine."
    [ "$major" -ge 11 ] || die "This is macOS $version, and the program needs macOS 11 or newer"
    if ! native; then
        say "This puts Tinydroid from $package into $BASE, which gets the apps and their data as well.
Nothing is fetched and nothing of the system is changed, and no password is needed. The folder $SHARED is made for files that apps may see.
\"tools/mac.sh remove\" deletes it again. (It has run on few Macs so far. If it does not on yours, docs/usage.md has the other way.)"
        ! { lima && there; } || say "The Linux machine that is there stays, with its apps and data, but is not used any more."
        ask "Go on?" || exit 1
    fi
    { mkdir -p "$BASE" "$SHARED" && chmod 700 "$BASE"; } || exit 1
    # one device on a computer
    if lima && there && runs; then end_device; "$limactl" stop "$VM"; fi
    say "Unpacking $package"
    t=$(mktemp -d "$BASE/new.XXXXXX") || exit 1
    { tar -xf "$package" -C "$t" --strip-components 1 && [ -x "$t/tinydroid" ] && [ -d "$t/image/system" ]; } || { rm -rf "$t"; die "The package could not be unpacked, or it is none of Tinydroid"; }
    own_stop
    { rm -rf "$BASE/program" && mv "$t" "$BASE/program" && chmod 755 "$BASE/program"; } || die "The program could not be put into $BASE"
}
own_run() {
    local k
    # (it goes on when this terminal is closed)
    ( cd "$BASE" && LANG=$(language) exec nohup "$BASE/program/tinydroid" --sys "$BASE/program/image" --data "$BASE/storage" --serve "$port" --net --share "$SHARED" ${1+"$@"} > "$BASE/log" 2>&1 < /dev/null ) &
    k=$!; echo "$k" > "$BASE/pid"
    # it takes a moment until it is that program
    while kill -0 "$k" 2> /dev/null && ! own_active; do sleep 0.1; done
}

# ---- Lima ----
limactl=
lima() {
    local v
    if [ -x "$BASE/lima/bin/limactl" ]; then limactl=$BASE/lima/bin/limactl; return 0; fi
    limactl=$(command -v limactl) || return 1
    v=$("$limactl" --version 2> /dev/null | sed -n 's/^limactl version \([0-9]*\).*/\1/p')
    [ "${v:-0}" -ge 2 ] || { limactl=; return 1; }
}
fetch_lima() {
    local n="lima-$LIMA-Darwin-$arch.tar.gz" sum t
    if [ "$arch" = arm64 ]; then sum=$SUM_arm64; else sum=$SUM_x86_64; fi
    say "Lima $LIMA"
    t=$(mktemp -d "$BASE/new.XXXXXX") || exit 1
    curl -fL --proto '=https' --retry 3 -o "$t/$n" "https://github.com/lima-vm/lima/releases/download/v$LIMA/$n" || { rm -rf "$t"; die "Lima could not be fetched"; }
    [ "$(shasum -a 256 "$t/$n" | cut -d ' ' -f 1)" = "$sum" ] || { rm -rf "$t"; die "What came is not Lima $LIMA: its checksum is another one. Nothing was installed."; }
    { mkdir "$t/lima" && tar -xzf "$t/$n" -C "$t/lima" && rm -rf "$BASE/lima" && mv "$t/lima" "$BASE/lima"; } || { rm -rf "$t"; die "Lima could not be unpacked"; }
    rm -rf "$t"
    lima || die "Lima does not start on this Mac"
}

# ---- the machine ----
there() { "$limactl" list -q 2> /dev/null | grep -qx "$VM"; }
runs() { [ "$("$limactl" list --format '{{.Status}}' "$VM" 2> /dev/null)" = Running ]; }
# (what the machine is to do comes as an argument, so that its input is free for the one who sits here)
vm() { "$limactl" shell --workdir / "$VM" "$@"; }
make_machine() {
    local rosetta=''
    [ "$arch" = x86_64 ] || rosetta='
vmOpts:
  vz:
    # the program is for x86-64
    rosetta: { enabled: true, binfmt: true }'
    cat > "$BASE/machine.yaml" <<E
# made by tools/mac.sh
minimumLimaVersion: 2.0.0
base: [ "template:_images/debian-13" ]
vmType: vz$rosetta
# it grows as it is used
disk: 30GiB
# nothing else of this Mac can be seen in there
mounts:
- { location: "~/Tinydroid", mountPoint: /mnt/computer, writable: true }
containerd: { system: false, user: false }
E
    "$limactl" create --tty=false --name="$VM" "$BASE/machine.yaml" || die "The machine could not be made. $LIMA_HOME/$VM may say why."
}
start_machine() { runs || { say "Starting the Linux machine"; "$limactl" start --tty=false "$VM" || die "The machine does not start. The files *.log in $LIMA_HOME/$VM say more."; }; }

# ---- what happens in the machine: Debian's bash ----
# shellcheck disable=SC2016
READY='[ -x "$HOME/program/tinydroid" ] && [ -d "$HOME/program/image/system" ]'
read -r -d '' UNPACK <<'E' || true
set -e; cd; rm -rf new; mkdir new; tar -xf - -C new --warning=no-unknown-keyword
# what was built there and the image move over
for d in target image; do [ ! -e "src/$d" ] || mv "src/$d" new/; done
rm -rf src; mv new src
E
read -r -d '' PACKAGES <<'E' || true
set -e -o pipefail; export DEBIAN_FRONTEND=noninteractive
[ -e "$HOME/.packages" ] || {
    p="clang lld openjdk-21-jdk-headless zip unzip curl python3 e2fsprogs ca-certificates xz-utils"
    # on Apple silicon the program is built for the other processor, and it needs its C library
    [ "$(uname -m)" = x86_64 ] || { sudo dpkg --add-architecture amd64; p="$p gcc-x86-64-linux-gnu libc6-dev-amd64-cross libc6:amd64 libgcc-s1:amd64 libstdc++6:amd64 zlib1g:amd64"; }
    sudo apt-get -q update; sudo -E apt-get -q install -y --no-install-recommends $p; touch "$HOME/.packages"
}
[ -x "$HOME/.cargo/bin/cargo" ] || curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
[ "$(uname -m)" = x86_64 ] || "$HOME/.cargo/bin/rustup" target add x86_64-unknown-linux-gnu
E
# (this one may ask about Google's licence)
# shellcheck disable=SC2016
IMAGE='cd "$HOME/src" && { { [ -d image/system ] && [ -f "$HOME/tinydroid-alat/fwstubs.jar" ]; } || PATH=$HOME/.cargo/bin:$PATH bash tools/dev/siapkan.sh; }'
read -r -d '' BUILD <<'E' || true
set -e; cd "$HOME/src"; PATH=$HOME/.cargo/bin:$PATH
bash tools/dev/java.sh
other=x86_64-unknown-linux-gnu; out=target/quick
[ "$(uname -m)" = x86_64 ] || { export CARGO_BUILD_TARGET=$other CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc CC_x86_64_unknown_linux_gnu=x86_64-linux-gnu-gcc; out=target/$other/quick; }
cargo build --profile quick -p tinydroid
mkdir -p "$HOME/program"; cd "$HOME/program"; ln -sfn "$HOME/src/image" image; ln -sfn "$HOME/src/$out/tinydroid" tinydroid
E
read -r -d '' PACKAGE <<'E' || true
set -e; cd; command -v xz > /dev/null || { sudo apt-get -q update; sudo apt-get -q install -y --no-install-recommends xz-utils; }
rm -rf new; mkdir new; tar -xJf - -C new --strip-components 1; [ -x new/tinydroid ] && [ -d new/image/system ] || { rm -rf new; echo "This is no package of Tinydroid for Linux"; exit 1; }
[ "$(uname -m)" = x86_64 ] || dpkg -s libc6:amd64 > /dev/null 2>&1 || { sudo dpkg --add-architecture amd64; sudo apt-get -q update; sudo apt-get -q install -y --no-install-recommends libc6:amd64 libgcc-s1:amd64; }
rm -rf program; mv new program
E
# $1: port, $2: language of the Mac, others: options. The data lies beside the program, not in it, so that it stays when that is replaced
read -r -d '' RUN <<'E' || true
port=$1; lang=$2; shift 2; p=$(readlink -f "$HOME/program/tinydroid"); i=$(readlink -f "$HOME/program/image")
exec sudo systemd-run --quiet --collect --unit=tinydroid --uid="$(id -un)" --working-directory="$HOME" --setenv=LANG="$lang" -- "$p" --sys "$i" --data "$HOME/storage" --serve "$port" --net --share /mnt/computer "$@"
E
read -r -d '' EXTRAS <<'E' || true
sudo apt-get -q update && sudo DEBIAN_FRONTEND=noninteractive apt-get -q install -y --no-install-recommends chromium fonts-noto-core fonts-noto-cjk fonts-noto-color-emoji
E

is_ready() { vm bash -c "$READY"; }
active() { if native; then own_active; else vm systemctl is-active --quiet tinydroid; fi; }
last_words() { if native; then tail -n 20 "$BASE/log"; else vm journalctl --no-pager -q -o cat -u tinydroid -n 20; fi; }
end_device() { if vm systemctl is-active --quiet tinydroid; then say "Ending Tinydroid"; vm sudo systemctl stop tinydroid; fi; }
program() {
    end_device
    if [ -n "$package" ]; then
        say "Unpacking $package"
        vm bash -c "$PACKAGE" < "$package" || die "The package could not be unpacked"
        return
    fi
    say "Copying the source code into the machine"
    # (without the variable, tar adds a file ._x for each x that has attributes of macOS. What does not belong to it is left out here and not by tar: that of macOS would leave out core/src/target
    # as well)
    (
        cd "$SRC" || exit 1; set --
        for f in * .cargo; do case "$f" in target|image|image-win|storage) ;; *) set -- "$@" "$f";; esac; done
        COPYFILE_DISABLE=1 tar -cf - "$@"
    ) | vm bash -c "$UNPACK" || die "The source code could not be copied"
    say "Tools for building"
    vm bash -c "$PACKAGES" || die "Not everything could be installed. Starting this script again goes on from here."
    vm bash -c "$IMAGE" || die "Without Android's system image there is nothing to run. Starting this script again goes on from here."
    say "Building Tinydroid. The first time this takes a while."
    vm bash -c "$BUILD" || die "It could not be built"
}

plan() {
    [ "$arch" != x86_64 ] || say "(An Intel Mac needs none of this with a package of the program for macOS: docs/building.md, \"macOS\".)"
    say "Tinydroid needs Linux, so this sets up a small Linux machine on this Mac (macOS $version, $arch). It fetches"
    lima || say "  - Lima $LIMA, free software that runs the machine, from github.com/lima-vm"
    say "  - Debian 13, about 350 MB, from cloud.debian.org"
    if [ -n "$package" ]; then say "and puts $package in there."
    else say "  - in the machine: a compiler and Java from Debian, Rust from rustup.rs, libraries from crates.io
  - in the machine: build tools and the system image of Android 11 from Google, 570 MB. Google's licence for them is a question of its own, for you
and builds the program in there. That can take half an hour, and up to 10 GB on the disk."; fi
    [ "$arch" = x86_64 ] || [ "$major" -ge 27 ] || say "It uses Apple's Rosetta. If that is missing, macOS asks you about it."
    say "Everything lies in $BASE; what is fetched twice is kept in ~/Library/Caches/lima. The folder $SHARED is made for files
that apps may see. Nothing of the system is changed, and no password is needed. \"tools/mac.sh remove\" deletes it again."
}
setup() {
    if for_mac || { native && [ -z "$package" ]; }; then if [ -n "$package" ]; then own_setup; fi; return; fi
    if native; then
        # (the apps and their data stay in storage/)
        say "This package is for a Linux machine, which takes the place of the program that is there"
        own_stop; rm -rf "$BASE/program"
    fi
    if ! { lima && there; }; then
        [ "$major" -ge 13 ] || old
        plan; ask "Go on?" || exit 1
    fi
    mkdir -p "$BASE" "$SHARED" || exit 1
    lima || fetch_lima
    there || make_machine
    start_machine
    if [ -n "$package" ] || ! is_ready; then program; fi
}
# The language of the Mac, as Linux writes it: id_ID.UTF-8. With a script in it (zh-Hans_CN) the script goes away
language() { local l; l=$(defaults read -g AppleLocale 2> /dev/null | sed -n 's/^\([a-z][a-z]*\)\(-[A-Za-z]*\)\{0,1\}_\([A-Z][A-Z]\).*/\1_\3/p'); printf '%s.UTF-8' "${l:-en_US}"; }
answers() { curl -fsS --noproxy '*' --max-time 3 -o /dev/null "http://localhost:$1/" 2> /dev/null; }
start() {
    local u k
    if active; then
        # it may be at another port than the usual one
        port=$(cat "$BASE/port" 2> /dev/null || echo "$port")
        [ $# = 0 ] || say "Tinydroid runs already. To start it with other options: tools/mac.sh stop"
    else
        ! nc -z 127.0.0.1 "$port" 2> /dev/null || die "Another program on this Mac has port $port. Choose another one: tools/mac.sh --port 8090"
        say "Starting Tinydroid"
        if native; then own_run ${1+"$@"}; else vm bash -c "$RUN" tinydroid "$port" "$(language)" ${1+"$@"} || die "Tinydroid could not be started"; fi
        echo "$port" > "$BASE/port"
    fi
    u=http://localhost:$port
    k=0
    until answers "$port"; do
        k=$((k + 1))
        if ! active; then last_words; die "Tinydroid has ended. Its last words are above."; fi
        [ "$k" -lt 60 ] || die "Nothing answers at $u. \"tools/mac.sh log\" shows what Tinydroid has printed."
        sleep 1
    done
    open "$u" || true
    say "The screen is at $u. Drop an APK onto the page to install it. Files in $SHARED are at /sdcard/Computer.
Camera, microphone and place are those of the browser, which asks you first. \"tools/mac.sh stop\" ends it."
}

need() { native || { lima && there; } || die "There is no Tinydroid here yet. \"tools/mac.sh\" sets it up."; }
case "$what" in
    start) setup; start ${1+"$@"};;
    update)
        if native && [ -z "$package" ]; then die "This Tinydroid came as a package. A newer one takes its place with: tools/mac.sh --package FILE"; fi
        if [ -z "$package" ] && lima && there; then start_machine; program; else setup; fi; start;;
    stop) need; if native; then own_stop; elif runs; then end_device; "$limactl" stop "$VM"; fi;;
    extras)
        need; ! native || die "There is no machine here that needs them: Tinydroid uses the browser and the fonts of this Mac. docs/usage.md says which."
        start_machine; vm bash -c "$EXTRAS" || die "They could not be installed"; say "They are used from the next start of Tinydroid on.";;
    log) need; if native; then cat "$BASE/log"; else runs || die "The machine does not run"; vm journalctl --no-pager -o cat -u tinydroid; fi;;
    shell) need; ! native || die "There is no machine here: Tinydroid runs on this Mac itself"; start_machine; vm bash -l;;
    remove)
        need; say "This deletes Tinydroid with all apps and their data, and what is in $BASE. The folder $SHARED stays."
        ask "Delete it?" || exit 1
        own_stop
        if lima && there; then "$limactl" delete --force "$VM" || die "The machine could not be deleted"; fi
        rm -rf "$BASE/lima" "$BASE/vm" "$BASE/machine.yaml" "$BASE/port" "$BASE/program" "$BASE/storage" "$BASE/log" "$BASE/pid"; rmdir "$BASE" 2> /dev/null || true;;
esac
