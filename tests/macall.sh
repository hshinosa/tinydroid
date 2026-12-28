#!/bin/bash
# macall.sh <a COPY of Tinydroid.app of a build for tests> <folder for the results>: letters, notifications and the graphics card on a Mac, one after the other. Somebody has to allow the notifications and look at the windows. all.txt in the folder says what came out.
cd "$(dirname "$0")" || exit 1; A=$(cd "$1" && pwd); mkdir -p "$2"; O=$(cd "$2" && pwd)
{ codesign --force -s - "$A"
echo "== letters"; bash letters.sh "$A" "$O"
echo "== notifications"; mkdir -p "$O/note"; cp do.js "$O/note/"; open -n -W "$A" --args --data "$O/note-data" --shot "$O/note,45000"; grep notifications: "$O/note-data/window.log"
cp "$A/Contents/MacOS/tinydroid" tinydroid
echo "== graphics card"; bash run.sh "$A" "$O"
echo "== the end"; } > "$O/all.txt" 2>&1
