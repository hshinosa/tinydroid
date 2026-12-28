#!/bin/bash
# vp9.sh [names]: streams from libvpx with many settings must decode bit for bit like in ffmpeg. AVC: the example program, if it is built already. V=1: a line for each
cd "$(dirname "$0")/.."; [ -n "$AVC" ] || cargo build --release -q -p tinydroid-core --example avc 2>/dev/null; A=${AVC:-target/release/examples/avc}; D=${D:-$(mktemp -d)}; J=${J:-$(nproc)}; W=" $* "
S="-f lavfi -i testsrc2=s=354x288:r=25:d=1.6,noise=alls=12:allf=t"; M="-f lavfi -i mandelbrot=s=416x240:r=30:end_pts=60 -t 2"; B="-f lavfi -i testsrc2=s=1056x592:r=25:d=0.6,noise=alls=6:allf=t"
# several at a time: each stream has files of its own, and a line for every finding
t() { [ "$W" = "  " ] || [[ "$W" = *" $1 "* ]] || return; while [ $(jobs -rp | wc -l) -ge $J ]; do wait -n; done; one "$@" > $D/$1.txt 2>&1 & }
one() { # name, source, options for libvpx, format of the samples
    ffmpeg -v error -y $2 -pix_fmt ${4:-yuv420p} -c:v libvpx-vp9 -deadline good -cpu-used 4 -threads 1 $3 -f ivf $D/$1.ivf < /dev/null || { echo "BAD $1: not encoded"; return; }
    same $1 $4
}
same() {
    # each picture in its own size, and every one as often as it is in the file
    ffmpeg -v fatal -y -i $D/$1.ivf -autoscale 0 -fps_mode passthrough -f rawvideo -pix_fmt ${2:-yuv420p} $D/$1.a < /dev/null
    r=$(timeout 60 $A $D/$1.ivf $D/$1.b 2>&1 | tail -1)
    q=$(timeout 60 $A $D/$1.ivf --player 2>&1) || echo "BAD $1 in a player: $q"
    # the same with packets missing or damaged
    case $1 in medium|tiles|lossless|resilient|small|sizes|ten|twelve|full-ten) l=$(timeout 120 $A $D/$1.ivf --lost 2>&1) || echo "BAD $1 with losses: $l"; q="$q; with losses: $l";; esac
    if [ -s $D/$1.a ] && cmp -s $D/$1.a $D/$1.b; then echo "ok $1: same, $r; in a player: $q"; else echo "BAD $1: DIFFERENT, $r; $(cmp $D/$1.a $D/$1.b 2>&1 | head -1)"; fi
    rm -f $D/$1.a $D/$1.b
}
# pictures of several sizes in one stream: each part begins with a key frame, and the next one goes on from it
sizes() { # name
    for s in 320x180 322x242 160x90 640x358; do ffmpeg -v error -y -f lavfi -i testsrc2=s=$s:r=25:d=0.4 -pix_fmt yuv420p -c:v libvpx-vp9 -cpu-used 4 -crf 30 -b:v 0 -f ivf $D/$1-$s.ivf < /dev/null; done
    { head -c 32 $D/$1-320x180.ivf; for s in 320x180 322x242 160x90 640x358; do tail -c +33 $D/$1-$s.ivf; done; } > $D/$1.ivf
    same $1
}
t intra "$S" "-g 1 -crf 30 -b:v 0"
t medium "$M" "-crf 28 -b:v 0"
t slow "$S" "-crf 24 -b:v 0 -cpu-used 1 -auto-alt-ref 1 -lag-in-frames 16"
t best "$M" "-deadline best -crf 20 -b:v 0 -t 0.7"
t fast "$S" "-deadline realtime -cpu-used 8 -b:v 700k"
t phone "$M" "-deadline realtime -cpu-used 5 -b:v 300k -minrate 300k -maxrate 300k -error-resilient default"
t altref "$S" "-crf 34 -b:v 0 -auto-alt-ref 6 -lag-in-frames 25 -arnr-maxframes 7 -arnr-strength 5"
t no-altref "$S" "-crf 34 -b:v 0 -auto-alt-ref 0"
t resilient "$S" "-error-resilient 1 -crf 30 -b:v 0"
t parallel "$S" "-frame-parallel 1 -crf 30 -b:v 0"
t not-parallel "$S" "-frame-parallel 0 -crf 30 -b:v 0"
t tiles "$B" "-tile-columns 2 -tile-rows 0 -crf 32 -b:v 0"
t tile-rows "$B" "-tile-columns 1 -tile-rows 2 -crf 32 -b:v 0"
t lossless "$M" "-lossless 1 -t 0.6"
t low-qp "$S" "-qmin 1 -qmax 4 -crf 2 -b:v 0 -t 0.6"
t high-qp "$S" "-qmin 60 -qmax 63 -crf 63 -b:v 0"
t aq-variance "$S" "-aq-mode 1 -crf 32 -b:v 0"
t aq-complexity "$S" "-aq-mode 2 -b:v 600k"
t aq-cyclic "$S" "-aq-mode 3 -deadline realtime -cpu-used 6 -b:v 500k"
t aq-360 "$S" "-aq-mode 4 -crf 32 -b:v 0"
t screen "-f lavfi -i testsrc=s=480x320:r=25:d=1.6" "-tune-content screen -crf 30 -b:v 0"
t film "$M" "-tune-content film -crf 30 -b:v 0"
t sharp "$S" "-sharpness 6 -crf 40 -b:v 0"
t fade "-f lavfi -i testsrc2=s=320x240:r=25:d=2,fade=in:0:25,fade=out:25:25" "-crf 30 -b:v 0"
t smooth "-f lavfi -i gradients=s=640x360:r=25:d=1" "-crf 16 -b:v 0"
t still "-f lavfi -i color=c=orange:s=320x240:r=25:d=1" "-crf 30 -b:v 0"
t tiny "-f lavfi -i testsrc=s=18x10:r=25:d=1" "-crf 20 -b:v 0"
t small "-f lavfi -i testsrc=s=50x34:r=25:d=1" "-crf 20 -b:v 0"
t odd "-f lavfi -i testsrc2=s=354x288:r=25:d=1,scale=333:251" "-crf 24 -b:v 0"
t tall "-f lavfi -i testsrc2=s=136x632:r=25:d=1" "-crf 26 -b:v 0"
t large "-f lavfi -i testsrc2=s=1920x1080:r=25:d=0.3,noise=alls=6:allf=t" "-crf 34 -b:v 0 -tile-columns 2"
# more bits, and colours in full size
t ten "$S" "-profile:v 2 -crf 28 -b:v 0" yuv420p10le
t ten-lossless "$M" "-profile:v 2 -lossless 1 -t 0.6" yuv420p10le
t ten-loud "$S" "-profile:v 2 -qmin 1 -qmax 4 -crf 2 -b:v 0 -t 0.6" yuv420p10le
t ten-tiles "$B" "-profile:v 2 -tile-columns 2 -tile-rows 1 -crf 32 -b:v 0" yuv420p10le
t ten-altref "$S" "-profile:v 2 -crf 34 -b:v 0 -auto-alt-ref 6 -lag-in-frames 25" yuv420p10le
t ten-aq "$S" "-profile:v 2 -aq-mode 2 -b:v 600k" yuv420p10le
t ten-odd "-f lavfi -i testsrc2=s=354x288:r=25:d=1,scale=333:251" "-profile:v 2 -crf 24 -b:v 0" yuv420p10le
t ten-blocky "$S" "-profile:v 2 -qmin 55 -qmax 63 -crf 63 -b:v 0" yuv420p10le
t twelve "$M" "-profile:v 2 -crf 24 -b:v 0" yuv420p12le
t twelve-loud "$S" "-profile:v 2 -qmin 0 -qmax 2 -crf 0 -b:v 0 -t 0.6" yuv420p12le
t twelve-blocky "$S" "-profile:v 2 -qmin 60 -qmax 63 -crf 63 -b:v 0" yuv420p12le
t full "$S" "-profile:v 1 -crf 28 -b:v 0" yuv444p
t full-odd "-f lavfi -i testsrc=s=354x288:r=25:d=1,scale=333:251" "-profile:v 1 -crf 24 -b:v 0" yuv444p
t full-tiles "$B" "-profile:v 1 -tile-columns 2 -crf 32 -b:v 0" yuv444p
t full-ten "$M" "-profile:v 3 -crf 28 -b:v 0" yuv444p10le
t full-twelve "$S" "-profile:v 3 -crf 20 -b:v 0" yuv444p12le
one() { sizes $1; }
t sizes
wait; [ -n "$V" ] && cat $D/*.txt || grep -h ^BAD $D/*.txt; ok=$(cat $D/*.txt | grep -c "^ok"); bad=$(cat $D/*.txt | grep -c "^BAD")
echo "$ok same, $bad different"; [ -z "$KEEP" ] && rm -rf $D; [ $bad = 0 ]
