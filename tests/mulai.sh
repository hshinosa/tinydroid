#!/bin/bash
# mulai.sh <tinydroid program, or Tinydroid.app of a build for tests> <app.apk> [seconds, 30]: opens an app twice with the same data, the second time with what the first one has left there, and prints
# both starts next to each other, five seconds in each line: frames per second, ms of ARM code for each, and how many ms of those five seconds went into translating it and into interpreting it.
# What the two starts have in common is what nothing that is kept makes shorter. With the program, the image is in SYS (image); nothing else may run on the device.
[ $# -ge 2 ] || { sed -n 2,4p "$0"; exit 2; }
P=$1; A=$(cd "$(dirname "$2")" && pwd)/$(basename "$2"); T=${3:-30}; R=$(cd "$(dirname "$0")/.." && pwd); D=$(mktemp -d)
for n in 1 2; do
  if [ -d "$P" ]; then
    mkdir -p "$D/p$n"; open -W -n "$(cd "$P" && pwd)" --args --data "$D/d" --game --shot "$D/p$n,${T}500" "$A"; cp "$D/d/tinydroid.log" "$D/$n.log"
  else
    "$P" --sys "${SYS:-$R/image}" --data "$D/d" --game --log 4 "$A" --script "wait ${T}500" > "$D/$n.log" 2>&1
  fi
  # fps, ARM, translating, interpreting
  awk '/frames per second,.*; of all / {
    f = "-"; a = 0; t = 0; i = 0
    if (match($0, /[0-9.]+ frames per second/)) f = substr($0, RSTART, RLENGTH - 18)
    if (match($0, / ARM [0-9.]+/)) a = substr($0, RSTART + 5, RLENGTH - 5)
    if (match($0, /instructions, [0-9]+ ms/)) t = substr($0, RSTART + 14, RLENGTH - 17)
    if (match($0, /interpreting [0-9]+ ms/)) i = substr($0, RSTART + 13, RLENGTH - 16)
    print f, a, t, i }' "$D/$n.log" > "$D/$n.txt"
done
[ -s "$D/1.txt" ] && [ -s "$D/2.txt" ] || { echo "no line about a game in the log: $D/1.log"; tail -5 "$D/1.log"; exit 1; }
printf '          first start                          second start\n   s     fps  ARM ms  transl.  interp.      fps  ARM ms  transl.  interp.\n'
paste -d' ' "$D/1.txt" "$D/2.txt" | awk -v T="$T" '{ if (NR * 5 > T) exit; printf "%2d-%-2d %6s %7s %8d %8d   %6s %7s %8d %8d\n", NR * 5 - 5, NR * 5, $1, $2, $3, $4, $5, $6, $7, $8; a += $3; b += $4; c += $7; d += $8 }
  END { printf "all, ms                %8d %8d                    %8d %8d\n", a, b, c, d }'
echo "logs: $D"
