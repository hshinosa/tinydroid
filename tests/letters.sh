#!/bin/bash
# letters.sh [folder with fonts]: a page with emoji and a word in each script (tests/letters), drawn with the fonts of this computer: a picture of it, and what is missing. With a folder: only with the fonts in it.
# After that the same with the emoji font that tests/emoji.py makes, which has the tables of Apple's, under the name that Apple's has. (Both hide the fonts of the computer from one program: Linux, as root or where users may do that.)
# From outside: BIN, SYS, O (picture and log), ONLY=1: without the second part. On a Mac: ONLY=1 BIN=Tinydroid.app/Contents/MacOS/tinydroid SYS=<image>, and APK if it is built already
cd "$(dirname "$0")/.."; BIN=${BIN:-target/${P:-quick}/tinydroid}; SYS=${SYS:-image}; O=${O:-target/letters}; mkdir -p "$O"; APK=${APK:-target/letters.apk}; F=0
[ -f "$APK" ] && [ -z "$(find tests/letters tests/apk.sh -newer "$APK" -type f)" ] || bash tests/apk.sh tests/letters "$APK" || exit 1
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
look() { "$BIN" "$APK" --sys "$SYS" --data "$T/$1" --no-adb --log 4 --script "until MainActivity 20000; idle 5000; shot $O/$1.png; mem" > "$O/$1.log" 2>&1 < /dev/null; grep -a ' Letters: \| mem : \|panicked' "$O/$1.log" | cut -c9-220; }
only() { local f; f=$(realpath "$1"); shift; if [ "$(id -u)" = 0 ]; then unshare -m bash -c 'mount --bind "$1" /usr/share/fonts && shift && "$@"' - "$f" "$@"; else unshare -rm bash -c 'mount --bind "$1" /usr/share/fonts && shift && "$@"' - "$f" "$@"; fi; }
if [ -n "$1" ]; then export -f look; export BIN APK SYS T O; only "$1" bash -c 'look own'; else look own; fi
grep -aq ' Letters: .*looked at' "$O/own.log" || F=1
[ -z "$ONLY" ] || exit $F
python3 tests/emoji.py --check || F=1
mkdir "$T/fonts"; cp tests/suite/res/raw/emoji.ttc "$T/fonts/Apple Color Emoji.ttc"; export -f look; export BIN APK SYS T O
if only "$T/fonts" true 2> /dev/null; then
    # what that font has is as wide as with the font of Android, and the picture is there
    only "$T/fonts" bash -c 'look apple' > "$T/said"
    want() { grep -aqE "$1" "$T/said" && echo "ok: $1" || { echo "FAILED: $1"; F=1; }; }
    want 'plain: 125 '; want 'skin: 125 125 [0-9]+ 125 '; want 'flags: 125 125 [0-9]+ [0-9]+ [0-9]+ 125 '; want 'keys: 125 [0-9]+ 125 '; want 'missing: plain2 plain3 .* skin3 '; ! grep -aq panicked "$O/apple.log" || F=1
else echo "the fonts of this computer cannot be hidden here: only half of the test"; fi
exit $F
