#!/bin/bash
# aac.sh [names]: AAC with and without the high tones of HE-AAC must sound like in ffmpeg, or like what the makers of the files say. The files come from the tests of ffmpeg and stay in $F. AAC: the example program, if it is built already.
cd "$(dirname "$0")/.."; [ -n "$AAC" ] || cargo build --release -q -p tinydroid-core --example aac 2>/dev/null; A=${AAC:-target/release/examples/aac}; D=$(mktemp -d); F=${F:-${XDG_CACHE_HOME:-$HOME/.cache}/tinydroid/aac}; W=" $* "; ok=0; bad=0
mkdir -p $F
get() { [ -s $F/${1##*/} ] || { curl -sfL --retry 3 -o $F/${1##*/}.new https://fate-suite.ffmpeg.org/aac/$1 && mv $F/${1##*/}.new $F/${1##*/}; } || { echo "BAD ${1##*/}: cannot be fetched"; bad=$((bad + 1)); return 1; }; }
# file, how many dB it must be, channels, and what it is compared with if that is not ffmpeg; how much our decoder says to have is only as much as both have
t() {
    n=${1##*/}; [ "$W" = "  " ] || [[ "$W" = *" $n "* ]] || return
    get $1 || return; r=$D/$n.a
    if [ -n "$4" ]; then get $4 || return; r=$F/${4##*/}; case $r in *.wav) ffmpeg -v error -y -i $r -f s16le $D/ref.a < /dev/null; r=$D/ref.a;; esac; else i=; [[ $n = *.aac ]] || i="-ignore_editlist 1"; ffmpeg -v fatal -y -flags2 skip_manual $i -i $F/$n -map 0:a:0 -f s16le $r < /dev/null; fi
    s=$(timeout 60 $A $F/$n $D/$n.b 2>&1 | tail -1); q=$($A $D/$n.b $r --like $3 2>&1 | tail -1); db=${q%%.*}
    if [[ "$db" =~ ^[0-9]+$ ]] && [ $db -ge $2 ]; then echo "ok $n: $q; $s"; ok=$((ok + 1)); else echo "BAD $n: $q, wanted $2; $s"; bad=$((bad + 1)); fi
    rm -f $D/$n.*
}
# without high tones: one channel, two, many; with headers of its own; two single channels that change places
t al04_44.mp4 95 1
t al05_44.mp4 95 2
t al06_44.mp4 95 3
t al17_44.mp4 95 2
t al22_chCfg0PCE_44.mp4 95 8
t ct_faac-adts.aac 95 2
t foo.aac 95 2
# with them, also at the rate of the lower half
t al_sbr_cm_48_2.mp4 95 2
t al_sbr_sr_48_2_fsaac48.mp4 95 2
t al_sbr_cm_48_5.1.mp4 90 6
t sbr_edit_end.mp4 95 2
# two channels made from one
t al_sbr_ps_04_new.mp4 95 2
t al_sbr_ps_06_new.mp4 95 2
# the same sound, announced in every way there is
for f in File2.mp4 File4.mp4 sbr_bc-ps_i.mp4 sbr_bic-ps_i.3gp sbr_i-ps_i.mp4 sbr_i-ps_i.aac; do t CT_DecoderCheck/$f 85 2 CT_DecoderCheck/aacPlusv2.wav; done
# File1.aac does not sound like that wav (23.7 dB), in ffmpeg just as little: the packets themselves are different ones. File1_fixed.aac, which came later, is sbr_i-ps_i.aac. So this one is compared with ffmpeg.
t CT_DecoderCheck/File1.aac 95 2
rm -rf $D; echo "$ok alike, $bad different"; [ $bad = 0 ]
