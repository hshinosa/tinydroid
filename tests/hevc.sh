#!/bin/bash
# hevc.sh [names]: streams from x265 with many settings must decode to the pictures that the encoder saw (it adds checksums), and bit for bit like in ffmpeg. So must the test streams of the standard (those with 8 to 12 bits and colours of half the size), which come from the tests of ffmpeg and stay in $F. AVC: the example program, if it is built already. V=1: a line for each
cd "$(dirname "$0")/.."; [ -n "$AVC" ] || cargo build --release -q -p tinydroid-core --example avc 2>/dev/null; A=${AVC:-target/release/examples/avc}; D=${D:-$(mktemp -d)}; F=${F:-${XDG_CACHE_HOME:-$HOME/.cache}/tinydroid/hevc}; J=${J:-$(nproc)}; W=" $* "
S="-f lavfi -i testsrc2=s=354x288:r=25:d=1.6,noise=alls=12:allf=t"; M="-f lavfi -i mandelbrot=s=416x240:r=30:end_pts=60 -t 2"
# several at a time: each stream has files of its own, and a line for every finding
t() { [ "$W" = "  " ] || [[ "$W" = *" $1 "* ]] || return; while [ $(jobs -rp | wc -l) -ge $J ]; do wait -n; done; ${one:-one} "$@" > $D/$1.txt 2>&1 & }
one() { # name, source, x265 parameters, more for ffmpeg, format of the samples
    p=${5:-yuv420p}; ffmpeg -v error -y $2 -pix_fmt $p -c:v libx265 $4 -x265-params log-level=none:pools=1:frame-threads=1:hash=3:$3 -f hevc $D/$1.h265 < /dev/null || { echo "BAD $1: not encoded"; return; }
    ffmpeg -v error -y -i $D/$1.h265 -f rawvideo -pix_fmt $p $D/$1.a < /dev/null
    w=$(ffprobe -v error -select_streams v -show_entries stream=coded_width -of csv=p=0 $D/$1.h265 | head -1)
    c=$(timeout 60 $A $D/$1.h265 --sum $w 2>&1) || echo "BAD $1: not what the encoder made: $c"
    r=$(timeout 60 $A $D/$1.h265 $D/$1.b 2>&1 | tail -1)
    q=$(timeout 60 $A $D/$1.h265 --player 2>&1) || echo "BAD $1 in a player: $q"
    # the same with units missing or damaged
    case $1 in slices|wpp-slices|ctu16|medium|constrained|lossless-cu|ten|ten-slices|ten-ctu16|ten-slow|twelve) l=$(timeout 120 $A $D/$1.h265 --lost 2>&1) || echo "BAD $1 with losses: $l"; q="$q; with losses: $l";; esac
    if cmp -s $D/$1.a $D/$1.b; then echo "ok $1: same, $r; in a player: $q"
    # ffmpeg 6.1 makes mistakes in the chroma of units of 16x16 (x265 and libde265 agree with each other)
    elif [[ $1 = *ctu16 ]] && [ "${c%, 0 wrong}" != "$c" ]; then echo "ok $1: like the encoder's, not like ffmpeg's; $r; in a player: $q"
    else echo "BAD $1: DIFFERENT, $r; $(cmp $D/$1.a $D/$1.b 2>&1 | head -1)"; fi
    rm -f $D/$1.a $D/$1.b
}
# what the standard brings for decoders: sums of their pictures are in most of them, but not all of one kind
got() { # file without its ending
    [ -s $F/$1.bit ] || { mkdir -p $F; curl -sfL --retry 3 -o $F/$1.new https://fate-suite.ffmpeg.org/hevc-conformance/$1.bit && mv $F/$1.new $F/$1.bit; } || { echo "BAD $1: cannot be fetched"; return; }
    cp $F/$1.bit $D/$1.h265; p=$(ffprobe -v error -select_streams v -show_entries stream=pix_fmt -of csv=p=0 $D/$1.h265 | head -1)
    ffmpeg -v fatal -y -flags unaligned -i $D/$1.h265 -autoscale 0 -fps_mode passthrough -f rawvideo -pix_fmt $p $D/$1.a < /dev/null
    r=$(timeout 200 $A $D/$1.h265 $D/$1.b 2>&1 | tail -1); q=""
    case $1 in *MAIN10*) q=$(timeout 200 $A $D/$1.h265 --lost 2>&1); [ $? -gt 1 ] && echo "BAD $1 with losses: $q"; q="survives losses";; esac
    if [ -s $D/$1.a ] && cmp -s $D/$1.a $D/$1.b; then echo "ok $1: same, $r; $q"; else echo "BAD $1: DIFFERENT, $r; $(cmp $D/$1.a $D/$1.b 2>&1 | head -1)"; fi
    rm -f $D/$1.a $D/$1.b $D/$1.h265
}
t intra-plain "$S" "keyint=1:qp=27:no-sao=1:no-deblock=1:no-signhide=1:wpp=0"
t intra "$S" "keyint=1:qp=27:wpp=0"
t intra-32 "$M" "keyint=1:crf=30:ctu=32"
t p "$S" "bframes=0:keyint=100:qp=28:no-sao=1:no-deblock=1:no-weightp=1:wpp=0"
t p-filters "$S" "bframes=0:keyint=100:qp=30:wpp=0"
t b "$S" "bframes=3:keyint=100:qp=28:no-weightb=1"
t medium "$M" "crf=24" "-preset medium"
t slow "$S" "crf=22:rect=1:amp=1:tu-inter-depth=4:tu-intra-depth=4:max-merge=5:bframes=8:ref=5" "-preset slower"
t veryslow "$M" "crf=18" "-preset veryslow"
t fast "$M" "crf=28" "-preset ultrafast"
t phone "$M" "bitrate=500:vbv-maxrate=700:vbv-bufsize=1000"
t ctu16 "$S" "ctu=16:crf=25:amp=1:rect=1"
t ctu32 "$S" "ctu=32:min-cu-size=16:crf=25"
t min32 "$M" "ctu=64:min-cu-size=32:crf=25"
t tu8 "$S" "max-tu-size=8:crf=25:ctu=32"
t aq "$S" "aq-mode=3:aq-strength=2:qg-size=8:crf=26:cbqpoffs=5:crqpoffs=-6"
t aq32 "$S" "aq-mode=2:aq-strength=3:qg-size=32:crf=26"
t slices "$S" "slices=4:crf=26"
t wpp-slices "$S" "slices=3:crf=26:ctu=32"
t tskip "$S" "tskip=1:crf=20" "-preset slow"
t lists "$S" "scaling-list=default:crf=24:tskip=1"
t constrained "$S" "constrained-intra=1:crf=25:intra-refresh=0"
t refresh "$S" "intra-refresh=1:crf=25:keyint=20:constrained-intra=1"
t weight "-f lavfi -i testsrc2=s=320x240:r=25:d=2,fade=in:0:25,fade=out:25:25" "weightp=1:weightb=1:crf=22:bframes=3"
t lossless "$M" "lossless=1" "-t 0.6"
t lossless-cu "$S" "cu-lossless=1:crf=8" "-t 1 -preset slow"
t strong "-f lavfi -i gradients=s=640x360:r=25:d=1" "crf=16:strong-intra-smoothing=1"
t deblock "$S" "deblock=6,-6:crf=34"
t deblock2 "$S" "deblock=-6,6:crf=34"
t low-qp "$S" "qp=3" "-t 0.8"
t high-qp "$S" "qp=50"
t open-gop "$M" "open-gop=1:keyint=15:min-keyint=15:bframes=4:b-pyramid=1:crf=26"
t layers "$M" "temporal-layers=2:bframes=3:crf=26"
t merge-level "$M" "pme=1:pmode=1:crf=26:limit-refs=0:max-merge=3"
t tmvp-off "$S" "no-temporal-mvp=1:crf=26:max-merge=2"
t tiny "-f lavfi -i testsrc=s=50x34:r=25:d=1" "crf=20:ctu=16"
t tall "-f lavfi -i testsrc2=s=136x632:r=25:d=1" "crf=24"
# more bits
ten() { t "$1" "$2" "$3" "$4" yuv420p10le; }
ten ten "$M" "crf=24" "-preset medium"
ten ten-intra "$S" "keyint=1:qp=27"
ten ten-p "$S" "bframes=0:keyint=100:qp=30"
ten ten-slow "$S" "crf=22:rect=1:amp=1:tu-inter-depth=4:tu-intra-depth=4:max-merge=5:bframes=8:ref=5" "-preset slower"
ten ten-veryslow "$M" "crf=18" "-preset veryslow"
ten ten-fast "$M" "crf=28" "-preset ultrafast"
ten ten-ctu16 "$S" "ctu=16:crf=25:amp=1:rect=1"
ten ten-min32 "$M" "ctu=64:min-cu-size=32:crf=25"
ten ten-aq "$S" "aq-mode=3:aq-strength=2:qg-size=8:crf=26:cbqpoffs=5:crqpoffs=-6"
ten ten-slices "$S" "slices=4:crf=26"
ten ten-tskip "$S" "tskip=1:crf=20" "-preset slow"
ten ten-lists "$S" "scaling-list=default:crf=24:tskip=1"
ten ten-constrained "$S" "constrained-intra=1:crf=25:intra-refresh=0"
ten ten-weight "-f lavfi -i testsrc2=s=320x240:r=25:d=2,fade=in:0:25,fade=out:25:25" "weightp=1:weightb=1:crf=22:bframes=3"
ten ten-lossless "$M" "lossless=1" "-t 0.6"
ten ten-lossless-cu "$S" "cu-lossless=1:crf=8" "-t 1 -preset slow"
ten ten-strong "-f lavfi -i gradients=s=640x360:r=25:d=1" "crf=16:strong-intra-smoothing=1"
ten ten-deblock "$S" "deblock=6,-6:crf=34"
ten ten-low-qp "$S" "qp=0:qpmin=0" "-t 0.8"
ten ten-loud "$S" "crf=0:qpmin=0:cbqpoffs=-12:crqpoffs=12" "-t 0.8"
ten ten-high-qp "$S" "qp=50"
ten ten-open-gop "$M" "open-gop=1:keyint=15:min-keyint=15:bframes=4:b-pyramid=1:crf=26"
ten ten-film "$M" "hdr10=1:hdr10-opt=1:repeat-headers=1:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc:chromaloc=2:master-display=G(13250,34500)B(7500,3000)R(34000,16000)WP(15635,16450)L(10000000,1):max-cll=1000,400:crf=22"
ten ten-tiny "-f lavfi -i testsrc=s=50x34:r=25:d=1" "crf=20:ctu=16"
ten ten-tall "-f lavfi -i testsrc2=s=136x632:r=25:d=1" "crf=24"
twelve() { t "$1" "$2" "$3" "$4" yuv420p12le; }
twelve twelve "$M" "crf=20" "-preset medium"
twelve twelve-intra "$S" "keyint=1:qp=20"
twelve twelve-slow "$S" "crf=16:rect=1:amp=1:tskip=1" "-preset slower"
twelve twelve-lossless "$M" "lossless=1" "-t 0.6"
twelve twelve-weight "-f lavfi -i testsrc2=s=320x240:r=25:d=2,fade=in:0:25,fade=out:25:25" "weightp=1:weightb=1:crf=18:bframes=3"
twelve twelve-high-qp "$S" "qp=50"
# (not among them: two that are higher than 8192 lines, one with other bits for the colours than for the brightness, and four where a new beginning throws away
# pictures that were not shown yet: here they are shown)
one=got
for f in AMP_A_Samsung_6 AMP_B_Samsung_6 AMP_D_Hisilicon AMP_E_Hisilicon AMP_F_Hisilicon_3 AMVP_A_MTK_4 AMVP_B_MTK_4 AMVP_C_Samsung_6 CAINIT_A_SHARP_4 CAINIT_B_SHARP_4 CAINIT_C_SHARP_3 CAINIT_D_SHARP_3 CAINIT_E_SHARP_3 CAINIT_F_SHARP_3 CAINIT_G_SHARP_3 CAINIT_H_SHARP_3 CIP_A_Panasonic_3 CIP_C_Panasonic_2 CONFWIN_A_Sony_1 DBLK_A_MAIN10_VIXS_3 DBLK_A_SONY_3 DBLK_B_SONY_3 DBLK_C_SONY_3 DBLK_D_VIXS_2 DBLK_E_VIXS_2 DBLK_F_VIXS_2 DBLK_G_VIXS_2 DELTAQP_A_BRCM_4 DELTAQP_B_SONY_3 DELTAQP_C_SONY_3 DSLICE_A_HHI_5 DSLICE_B_HHI_5 DSLICE_C_HHI_5 ENTP_A_LG_2 ENTP_A_Qualcomm_1 ENTP_B_LG_2 ENTP_B_Qualcomm_1 ENTP_C_LG_3 ENTP_C_Qualcomm_1 EXT_A_ericsson_4 FILLER_A_Sony_1 HRD_A_Fujitsu_3 INITQP_A_Sony_1 INITQP_B_Sony_1 IPRED_A_docomo_2 IPRED_B_Nokia_3 IPRED_C_Mitsubishi_3 LS_A_Orange_2 LS_B_ORANGE_4 LTRPSPS_A_Qualcomm_1 MAXBINS_A_TI_4 MAXBINS_B_TI_4 MAXBINS_C_TI_4 MERGE_A_TI_3 MERGE_B_TI_3 MERGE_C_TI_3 MERGE_D_TI_3 MERGE_E_TI_3 MERGE_F_MTK_4 MERGE_G_HHI_4 MVCLIP_A_qualcomm_3 MVDL1ZERO_A_docomo_3 MVEDGE_A_qualcomm_3 NUT_A_ericsson_5 OPFLAG_A_Qualcomm_1 OPFLAG_B_Qualcomm_1 OPFLAG_C_Qualcomm_1 PICSIZE_C_Bossen_1 PICSIZE_D_Bossen_1 PMERGE_A_TI_3 PMERGE_B_TI_3 PMERGE_C_TI_3 PMERGE_D_TI_3 PMERGE_E_TI_3 POC_A_Bossen_3 PPS_A_qualcomm_7 PS_A_VIDYO_3 PS_B_VIDYO_3 RAP_A_docomo_4 RPLM_A_qualcomm_4 RPLM_B_qualcomm_4 RPS_A_docomo_4 RPS_B_qualcomm_5 RPS_C_ericsson_5 RPS_D_ericsson_6 RPS_E_qualcomm_5 RPS_F_docomo_1 RQT_A_HHI_4 RQT_B_HHI_4 RQT_C_HHI_4 RQT_D_HHI_4 RQT_E_HHI_4 RQT_F_HHI_4 RQT_G_HHI_4 SAO_A_MediaTek_4 SAO_B_MediaTek_5 SAO_C_Samsung_5 SAO_D_Samsung_5 SAO_E_Canon_4 SAO_F_Canon_3 SAO_G_Canon_3 SDH_A_Orange_3 SLICES_A_Rovi_3 SLIST_A_Sony_4 SLIST_B_Sony_8 SLIST_C_Sony_3 SLIST_D_Sony_9 SLPPLP_A_VIDYO_2 STRUCT_A_Samsung_5 STRUCT_B_Samsung_6 TILES_A_Cisco_2 TILES_B_Cisco_1 TMVP_A_MS_3 TSCL_A_VIDYO_5 TSCL_B_VIDYO_4 TSKIP_A_MS_3 TUSIZE_A_Samsung_1 VPSID_A_VIDYO_2 WPP_A_ericsson_MAIN10_2 WPP_A_ericsson_MAIN_2 WPP_B_ericsson_MAIN10_2 WPP_B_ericsson_MAIN_2 WPP_C_ericsson_MAIN10_2 WPP_C_ericsson_MAIN_2 WPP_D_ericsson_MAIN10_2 WPP_D_ericsson_MAIN_2 WPP_E_ericsson_MAIN10_2 WPP_E_ericsson_MAIN_2 WPP_F_ericsson_MAIN10_2 WPP_F_ericsson_MAIN_2 WP_A_MAIN10_Toshiba_3 WP_A_Toshiba_3 WP_B_Toshiba_3 WP_MAIN10_B_Toshiba_3 cip_B_NEC_3 ipcm_A_NEC_3 ipcm_B_NEC_3 ipcm_C_NEC_3 ipcm_D_NEC_3 ipcm_E_NEC_2; do t $f; done
wait; [ -n "$V" ] && cat $D/*.txt || grep -h ^BAD $D/*.txt; ok=$(cat $D/*.txt | grep -c "^ok"); bad=$(cat $D/*.txt | grep -c "^BAD")
echo "$ok same, $bad different"; [ -z "$KEEP" ] && rm -rf $D; [ $bad = 0 ]
