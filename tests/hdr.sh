#!/bin/bash
# hdr.sh: films with the brightness of PQ and HLG and the colours of BT.2020, in H.265, AV1 and VP9, must look the way that core/src/light.rs promises: tests/hdr.py makes them, and works out a second time what has to be seen. Needs numpy. AVC: the example program, if it is built already. KEEP=folder: the pictures stay there, one .png for each film
cd "$(dirname "$0")/.."; [ -n "$AVC" ] || cargo build --release -q -p tinydroid-core --example avc 2>/dev/null; A=${AVC:-target/release/examples/avc}; D=${KEEP:-$(mktemp -d)}; mkdir -p $D; bad=0
for n in pq hlg plain; do python3 tests/hdr.py make $n $D/$n.yuv; done
one() { # name, scene, the brightest of the film, ending, transfer, encoder with its options
    ffmpeg -v error -y -f rawvideo -pix_fmt yuv420p10le -s 640x360 -r 25 -i $D/$2.yuv -color_primaries bt2020 -color_trc $5 -colorspace bt2020nc -color_range tv -c:v $6 $D/$1.$4 < /dev/null 2> $D/$1.log && [ -s $D/$1.$4 ] || { echo "BAD $1: not encoded: $(tail -1 $D/$1.log)"; bad=1; return; }
    ffmpeg -v error -y -i $D/$1.$4 -f rawvideo -pix_fmt yuv420p10le $D/$1.a < /dev/null
    r=$($A $D/$1.$4 $D/$1.b --shown | tail -1)
    q=$(python3 tests/hdr.py compare $2 $D/$1.a $D/$1.b $3 2>&1) && echo "ok $1: $q; $r" || { echo "BAD $1: $(tail -1 <<< "$q"); $r"; bad=1; }
    [ -n "$KEEP" ] && ffmpeg -v error -y -f rawvideo -pix_fmt yuv420p -s 640x360 -i $D/$1.b -frames:v 1 -vf scale=in_color_matrix=bt709,format=rgb24 $D/$1.png < /dev/null; rm -f $D/$1.a $D/$1.b
}
x="libx265 -x265-params log-level=error:crf=10"; a="libaom-av1 -cpu-used 6 -crf 12 -b:v 0"
one h265-pq pq 1000 h265 smpte2084 "$x"
# made on a screen with 4000 candela per square metre; then the brightest of the film itself is known
one h265-screen pq 4000 h265 smpte2084 "$x:master-display=G(8500,39850)B(6550,2300)R(35400,14600)WP(15635,16450)L(40000000,50)"
one h265-brightest pq 600 h265 smpte2084 "$x:master-display=G(8500,39850)B(6550,2300)R(35400,14600)WP(15635,16450)L(40000000,50):max-cll=600,200"
one h265-hlg hlg 1000 h265 arib-std-b67 "$x"
one h265-colours plain 1000 h265 bt2020-10 "$x"
one av1-pq pq 1000 ivf smpte2084 "$a"
one av1-hlg hlg 1000 ivf arib-std-b67 "$a"
# (its stream has no word for the brightness, only for the colours)
one vp9-colours plain 1000 ivf bt2020-10 "libvpx-vp9 -profile:v 2 -crf 12 -b:v 0 -cpu-used 5"
[ -n "$KEEP" ] || rm -rf $D; exit $bad
