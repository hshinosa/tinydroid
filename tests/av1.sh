#!/bin/bash
# av1.sh [names]: streams of three encoders with many settings, and the test streams of libaom, must decode bit for bit like in ffmpeg (that is libdav1d). The latter come from the tests of ffmpeg and stay in $F. AVC: the example program, if it is built already. V=1: a line for each
cd "$(dirname "$0")/.."; [ -n "$AVC" ] || cargo build --release -q -p tinydroid-core --example avc 2>/dev/null; A=${AVC:-target/release/examples/avc}; D=${D:-$(mktemp -d)}; F=${F:-${XDG_CACHE_HOME:-$HOME/.cache}/tinydroid/av1}; J=${J:-$(nproc)}; W=" $* "
S="-f lavfi -i testsrc2=s=354x288:r=25:d=1,noise=alls=12:allf=t"; M="-f lavfi -i mandelbrot=s=416x240:r=30:end_pts=60 -t 1.2"; B="-f lavfi -i testsrc2=s=1056x592:r=25:d=0.4,noise=alls=6:allf=t"; T="-f lavfi -i testsrc=s=480x320:r=25:d=0.8"
# something that turns, grows and gets brighter
G="-f lavfi -i testsrc2=s=640x480:r=25:d=1,rotate=t/3,zoompan=z=1+on/60:d=1:s=352x288:fps=25,eq=brightness=0.2*sin(3*t):eval=frame"
aom="libaom-av1 -cpu-used 4 -b:v 0"; svt="libsvtav1 -preset 6"; rav="librav1e -speed 6"
# several at a time: each stream has files of its own, and a line for every finding
t() { [ "$W" = "  " ] || [[ "$W" = *" $1 "* ]] || return; while [ $(jobs -rp | wc -l) -ge $J ]; do wait -n; done; ${one:-one} "$@" > $D/$1.txt 2>&1 & }
one() { # name, source, encoder and its options, format of the samples
    ffmpeg -v error -y $2 -pix_fmt ${4:-yuv420p} -c:v $3 -threads 2 -f ivf $D/$1.ivf < /dev/null > $D/$1.log 2>&1 && [ -s $D/$1.ivf ] || { echo "BAD $1: not encoded: $(tail -1 $D/$1.log)"; return; }
    same $1 $4
}
got() { # name, file, format
    [ -s $F/$2 ] || { mkdir -p $F; curl -sfL --retry 3 -o $F/$2.new https://fate-suite.ffmpeg.org/av1-test-vectors/$2 && mv $F/$2.new $F/$2; } || { echo "BAD $1: cannot be fetched"; return; }
    cp $F/$2 $D/$1.ivf; same $1 $3
}
same() {
    # each picture in its own size, and every one as often as it is in the file
    ffmpeg -v fatal -y -c:v libdav1d -i $D/$1.ivf -autoscale 0 -fps_mode passthrough -f rawvideo -pix_fmt ${2:-yuv420p} $D/$1.a < /dev/null
    r=$(timeout 200 $A $D/$1.ivf $D/$1.b 2>&1 | tail -1)
    # without colours: ours are all the same
    [[ "$2" = gray* ]] && { ffmpeg -v error -y -f rawvideo -s 354x288 -pix_fmt ${2/gray/yuv420p} -i $D/$1.b -vf extractplanes=y -f rawvideo $D/$1.c < /dev/null; mv $D/$1.c $D/$1.b; }
    q=$(timeout 200 $A $D/$1.ivf --player 2>&1) || echo "BAD $1 in a player: $q"
    # the same with packets missing or damaged
    case $1 in medium|tiles|lossless|resilient|small|resize|superres|screen|grain|ten|svt|rav1e|layers) l=$(timeout 300 $A $D/$1.ivf --lost 2>&1) || echo "BAD $1 with losses: $l"; q="$q; with losses: $l";; esac
    if [ -s $D/$1.a ] && cmp -s $D/$1.a $D/$1.b; then echo "ok $1: same, $r; in a player: $q"; else echo "BAD $1: DIFFERENT, $r; $(cmp $D/$1.a $D/$1.b 2>&1 | head -1)"; fi
    [ -n "$KEEP" ] || rm -f $D/$1.a $D/$1.b
}
# pictures of several sizes in one stream: each part begins with a key frame
sizes() { # name
    for s in 320x180 322x242 160x90 640x358; do ffmpeg -v error -y -f lavfi -i testsrc2=s=$s:r=25:d=0.4 -pix_fmt yuv420p -c:v $aom -crf 40 -f ivf $D/$1-$s.ivf < /dev/null; done
    { head -c 32 $D/$1-320x180.ivf; for s in 320x180 322x242 160x90 640x358; do tail -c +33 $D/$1-$s.ivf; done; } > $D/$1.ivf
    same $1
}
t intra "$S" "$aom -g 1 -crf 36"
t medium "$M" "$aom -crf 34"
t slow "$S" "$aom -crf 30 -cpu-used 1 -t 0.5"
t slower "$G" "$aom -crf 26 -cpu-used 0 -t 0.3"
t moving "$G" "$aom -crf 34 -cpu-used 2"
t fast "$S" "$aom -usage realtime -cpu-used 8 -b:v 500k"
t phone "$M" "$aom -usage realtime -cpu-used 8 -b:v 300k -tile-columns 1 -aq-mode 3"
t altref "$S" "$aom -crf 40 -lag-in-frames 25 -auto-alt-ref 1"
t no-altref "$S" "$aom -crf 40 -lag-in-frames 0"
t resilient "$S" "$aom -error-resilience default -crf 36"
t parallel "$S" "$aom -frame-parallel 1 -crf 36"
t tiles "$B" "$aom -tile-columns 2 -tile-rows 1 -crf 40"
t uneven-tiles "$B" "$aom -crf 40 -aom-params tile-width=3,5:tile-height=2,4"
t tile-groups "$B" "$aom -tile-columns 2 -tile-rows 1 -crf 40 -aom-params num-tile-groups=3"
t lossless "$M" "$aom -crf 0 -aom-params lossless=1 -t 0.5"
t low-qp "$S" "$aom -qmin 1 -qmax 4 -crf 2 -t 0.5"
t high-qp "$S" "$aom -qmin 60 -qmax 63 -crf 63"
t aq-variance "$S" "$aom -aq-mode 1 -crf 38"
t aq-complexity "$S" "$aom -aq-mode 2 -crf 38"
t delta-q "$S" "$aom -crf 38 -aom-params deltaq-mode=2:delta-lf-mode=1"
t matrices "$S" "$aom -crf 30 -aom-params enable-qm=1:qm-min=0:qm-max=12"
t matrices-all "$G" "$aom -crf 20 -t 0.5 -aom-params enable-qm=1:qm-min=0:qm-max=2"
t small-squares "$S" "$aom -crf 34 -aom-params sb-size=64"
t large-squares "$S" "$aom -crf 34 -aom-params sb-size=128"
t screen "$T" "$aom -crf 34 -aom-params tune-content=screen"
t screen-intra "$T" "$aom -crf 30 -g 1 -cpu-used 2 -t 0.4 -aom-params tune-content=screen:enable-intrabc=1"
t copy "-f lavfi -i life=s=320x200:mold=10:r=25:ratio=0.1:death_color=#c83232:life_color=#00ff00:stitch=0 -t 0.4" "$aom -crf 20 -g 2 -cpu-used 1 -aom-params tune-content=screen:enable-intrabc=1"
t superres "$S" "$svt -crf 36 -svtav1-params superres-mode=1:superres-denom=13:superres-kf-denom=11"
t superres-any "$G" "$svt -crf 30 -svtav1-params superres-mode=2"
t superres-intra "$S" "$svt -crf 24 -g 1 -svtav1-params superres-mode=1:superres-denom=16:superres-kf-denom=16"
t resize "$S" "$svt -crf 34 -svtav1-params resize-mode=1:resize-denom=12:resize-kf-denom=9"
t resize-any "$G" "$svt -crf 34 -svtav1-params resize-mode=2"
t resize-superres "$G" "$svt -crf 34 -svtav1-params resize-mode=2:superres-mode=2"
t grain "$S" "$aom -crf 40 -aom-params film-grain-test=1"
t grain-loud "$M" "$aom -crf 40 -aom-params film-grain-test=7"
t grain-found "$S" "$aom -crf 40 -denoise-noise-level 30"
t switch "$S" "$svt -crf 40 -g 60 -svtav1-params sframe-dist=8:sframe-mode=2:pred-struct=1"
t reduced "$G" "$aom -crf 34 -reduced-tx-type-set 1 -enable-reduced-reference-set 1"
t no-filters "$G" "$aom -crf 34 -enable-cdef 0 -enable-restoration 0"
t restored "$S" "$aom -crf 50 -cpu-used 1 -t 0.4 -enable-cdef 0"
t few-tx "$G" "$aom -crf 24 -enable-tx64 0 -enable-flip-idtx 0 -enable-dual-filter 0"
t small-parts "$G" "$aom -crf 18 -cpu-used 1 -t 0.3 -aom-params max-partition-size=16"
t still "-f lavfi -i color=c=orange:s=320x240:r=25:d=1" "$aom -crf 30"
t photo "$M" "$aom -crf 20 -still-picture 1 -frames:v 1 -cpu-used 1"
t photo-large "-f lavfi -i mandelbrot=s=1200x900:r=30" "$aom -crf 20 -still-picture 1 -frames:v 1"
t smooth "-f lavfi -i gradients=s=640x360:r=25:d=0.6" "$aom -crf 16"
t fade "-f lavfi -i testsrc2=s=320x240:r=25:d=1.6,fade=in:0:20,fade=out:20:20" "$aom -crf 34"
t tiny "-f lavfi -i testsrc=s=18x10:r=25:d=1" "$aom -crf 20"
t small "-f lavfi -i testsrc=s=50x34:r=25:d=1" "$aom -crf 20"
t odd "-f lavfi -i testsrc2=s=354x288:r=25:d=1,scale=333:251" "$aom -crf 24"
t tall "-f lavfi -i testsrc2=s=136x632:r=25:d=1" "$aom -crf 26"
t large "-f lavfi -i testsrc2=s=1920x1080:r=25:d=0.3,noise=alls=6:allf=t" "$aom -crf 40 -cpu-used 6 -tile-columns 1"
t gray "$S" "$aom -crf 30" gray
t svt "$S" "$svt -crf 36"
t svt-slow "$G" "$svt -preset 2 -crf 30 -t 0.5"
t svt-fast "$S" "$svt -preset 12 -crf 40"
t svt-grain "$S" "$svt -preset 8 -crf 40 -svtav1-params film-grain=20"
t svt-screen "$T" "$svt -crf 30 -svtav1-params scm=1"
t svt-matrices "$S" "$svt -crf 30 -svtav1-params enable-qm=1:qm-min=0:qm-max=8"
t svt-tiles "$B" "$svt -crf 40 -svtav1-params tile-columns=1:tile-rows=1"
t rav1e "$S" "$rav -qp 90"
t rav1e-slow "$G" "$rav -speed 1 -qp 70 -t 0.3"
t rav1e-tiles "$B" "$rav -speed 9 -qp 120 -tiles 4"
t ten "$S" "$aom -crf 32" yuv420p10le
t ten-moving "$G" "$aom -crf 28 -cpu-used 2 -t 0.6" yuv420p10le
t ten-slow "$G" "$aom -crf 24 -cpu-used 0 -t 0.24" yuv420p10le
t ten-lossless "$M" "$aom -crf 0 -aom-params lossless=1 -t 0.4" yuv420p10le
t ten-loud "$S" "$aom -qmin 1 -qmax 4 -crf 2 -t 0.4" yuv420p10le
t ten-blocky "$S" "$aom -qmin 55 -qmax 63 -crf 63" yuv420p10le
t ten-superres "$G" "$svt -crf 34 -svtav1-params superres-mode=2:resize-mode=2" yuv420p10le
t ten-screen "$T" "$aom -crf 30 -cpu-used 2 -t 0.4 -aom-params tune-content=screen" yuv420p10le
t ten-grain "$S" "$aom -crf 40 -aom-params film-grain-test=4" yuv420p10le
t ten-matrices "$S" "$aom -crf 28 -aom-params enable-qm=1:qm-min=0:qm-max=10" yuv420p10le
t ten-gray "$S" "$aom -crf 30" gray10le
t ten-svt "$G" "$svt -preset 4 -crf 34" yuv420p10le
t ten-rav1e "$G" "$rav -qp 90" yuv420p10le
one=sizes; t sizes
one=got
t all-intra av1-1-b8-02-allintra.ivf
t smaller av1-1-b8-03-sizedown.ivf
t larger av1-1-b8-03-sizeup.ivf
t cdf-update av1-1-b8-04-cdfupdate.ivf
t vectors av1-1-b8-05-mv.ivf
t motion-field av1-1-b8-06-mfmv.ivf
t layers-in-time av1-1-b8-22-svc-L1T2.ivf
t layers av1-1-b8-22-svc-L2T1.ivf
t layers-both av1-1-b8-22-svc-L2T2.ivf
t noise av1-1-b8-23-film_grain-50.ivf
t ten-noise av1-1-b10-23-film_grain-50.ivf yuv420p10le
wait; [ -n "$V" ] && cat $D/*.txt || grep -h ^BAD $D/*.txt; ok=$(cat $D/*.txt | grep -c "^ok"); bad=$(cat $D/*.txt | grep -c "^BAD")
echo "$ok same, $bad different"; [ -z "$KEEP" ] && rm -rf $D; [ $bad = 0 ]
