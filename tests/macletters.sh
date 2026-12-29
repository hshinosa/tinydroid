#!/bin/bash
# macletters.sh <Tinydroid.app of a build for tests> <folder for the results>: a page with emoji and a word in each script, drawn with the fonts of a Mac. No window; its data is thrown away.
cd "$(dirname "$0")" || exit 1; I=$1/Contents; mkdir -p "$2"; O=$(cd "$2" && pwd); T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
perl -e 'alarm 90; exec @ARGV' "$I/MacOS/tinydroid" letters.apk --sys "$I/Resources/image" --data "$T/data" --no-adb --log 4 --script "until MainActivity 30000; idle 8000; wait 1000; shot $O/emoji.png; mem" > "$O/emoji.log" 2>&1 < /dev/null; echo "exit $?" >> "$O/emoji.log"
grep -a ' Letters: \| mem : \|panicked\|^exit\|one device' "$O/emoji.log" | cut -c1-260
