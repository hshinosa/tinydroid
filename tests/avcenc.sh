#!/bin/bash
# avcenc.sh: what our H.264 encoder writes has to be the same picture, bit for bit, in ffmpeg, in our own decoder and in the encoder itself. It keeps to
# its bit rate, and is at most 2 dB behind x264 at its fastest at the same rate. ENC: the example program, if it is built already. V=1 shows all of them
cd "$(dirname "$0")/.."; [ -n "$ENC" ] || cargo build --release -q -p tinydroid-core --example avcenc 2>/dev/null; E=${ENC:-target/release/examples/avcenc}; D=${D:-$(mktemp -d)}; J=${J:-$(nproc)}
t() { while [ $(jobs -rp | wc -l) -ge $J ]; do wait -n; done; one "$@" > $D/$1.txt 2>&1 & }
psnr() { ffmpeg -hide_banner -s $w -pix_fmt yuv420p -f rawvideo -i $1 -s $w -pix_fmt yuv420p -f rawvideo -i $D/$n.yuv -lavfi psnr -f null - < /dev/null 2>&1 | sed -n 's/.* y:\([0-9.inf]*\) .*/\1/p' | sed 's/inf/99/'; }
one() { # name, size, source, bit rate, more for our encoder; a rate of 0: not compared with x264, the rate that follows cannot be kept
    n=$1; w=$2; r=$4; free=; case $r in 0*) r=${r#0}; free=1;; esac
    ffmpeg -v error -y -f lavfi -i "$3" -pix_fmt yuv420p -f rawvideo $D/$n.yuv < /dev/null || { echo "BAD $n: no source"; return; }
    o=$(timeout 100 $E $D/$n.yuv ${w%x*} ${w#*x} $r $D/$n.h264 $D/$n.mine.yuv fps=30 ${@:5} 2>&1 | tail -1) || true
    case "$o" in *" 0 different in our decoder") ;; *) echo "BAD $n: $o"; return;; esac
    ffmpeg -v error -y -i $D/$n.h264 -f rawvideo -pix_fmt yuv420p $D/$n.ff.yuv < /dev/null > $D/$n.err 2>&1
    [ -s $D/$n.err ] && { echo "BAD $n: ffmpeg says $(head -1 $D/$n.err)"; return; }
    cmp -s $D/$n.mine.yuv $D/$n.ff.yuv || { echo "BAD $n: DIFFERENT in ffmpeg; $(cmp $D/$n.mine.yuv $D/$n.ff.yuv 2>&1 | head -1)"; return; }
    if [ -z "$free" ]; then
        is=$(echo "$o" | sed 's/.* \([0-9]*\) kbit.*/\1/'); [ $is -le $((r * 12 / 10000)) ] || { echo "BAD $n: $is kbit/s instead of $((r / 1000))"; return; }
        ffmpeg -v error -y -s $w -r 30 -pix_fmt yuv420p -f rawvideo -i $D/$n.yuv -c:v libx264 -threads 1 -preset ultrafast -tune zerolatency -profile:v baseline -g 60 -b:v $r -maxrate $r -bufsize $r -f h264 $D/$n.x.h264 < /dev/null
        ffmpeg -v error -y -i $D/$n.x.h264 -f rawvideo -pix_fmt yuv420p $D/$n.x.yuv < /dev/null
        a=$(psnr $D/$n.ff.yuv); b=$(psnr $D/$n.x.yuv); awk "BEGIN { exit !($a > $b - 2) }" || { echo "BAD $n: $a dB, x264 has $b"; return; }
        o="$o; $a dB, x264 $b"
    fi
    echo "ok $n: $o"; rm -f $D/$n.*yuv
}
N="noise=alls=8:allf=t"
t camera 640x480 "mandelbrot=s=704x544:r=30:end_pts=90,trim=duration=3,crop=640:480:32+20*sin(n/9):32+18*cos(n/7),$N" 1200000 gap=60
t camera-cbr 640x480 "mandelbrot=s=704x544:r=30:end_pts=90,trim=duration=3,crop=640:480:32+20*sin(n/9):32+18*cos(n/7),$N" 800000 gap=60 cbr
t screen 480x848 "testsrc2=s=480x2400:r=30:d=3,scroll=v=0.004,crop=480:848" 1500000 gap=60
t still 640x360 "smptebars=s=640x360:r=30:d=2" 500000 gap=60
t cuts 426x240 "testsrc2=s=426x240:r=30:d=1[a];mandelbrot=s=426x240:r=30:end_pts=30,trim=duration=1[b];smptehdbars=s=426x240:r=30:d=1[c];[a][b][c]concat=n=3" 600000 gap=0
t noise 320x240 "nullsrc=s=320x240:r=30:d=1,geq=random(1)*255:128+random(2)*99:random(3)*255" 0300000
t fine 352x288 "testsrc2=s=352x288:r=30:d=1,$N" 020000000 gap=10
t coarse 352x288 "testsrc2=s=352x288:r=30:d=2,$N" 030000
t odd 98x66 "testsrc2=s=98x66:r=30:d=1" 0200000 key=7
t tiny 16x16 "testsrc=s=32x32:r=30:d=1,crop=16:16" 0100000
t long 32x640 "testsrc2=s=32x640:r=30:d=1" 0200000
t all-keys 176x144 "testsrc2=s=176x144:r=30:d=1" 0800000 gap=1
t new-rate 352x288 "testsrc2=s=352x288:r=30:d=3,$N" 0300000 rate=30:1500000
t full-hd 1920x1080 "testsrc2=s=1920x1080:r=30:d=0.5,$N" 08000000
wait; [ -n "$V" ] && cat $D/*.txt || grep -h ^BAD $D/*.txt; ok=$(cat $D/*.txt | grep -c "^ok"); bad=$(cat $D/*.txt | grep -c "^BAD")
echo "$ok right, $bad wrong"; [ -z "$KEEP" ] && rm -rf $D; [ $bad = 0 ]
