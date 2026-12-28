#!/bin/bash
# pdf.sh [folder]: pages drawn by the reader of PdfRenderer (core/src/pdf) beside those of poppler (pdftoppm). The files come from every program that is there: tests/pdf.py by hand and with reportlab, and LaTeX, cairo (rsvg-convert), Ghostscript, LibreOffice, Chromium (with playwright for node), qpdf for variants of them. With a folder: the first page of all files in it, only as a list, the worst ones first. KEEP=folder: both pictures of each page stay there, side by side. PDF: the example program, if it is built already
cd "$(dirname "$0")/.."; [ -n "$PDF" ] || cargo build --release -q -p tinydroid-core --example pdf 2>/dev/null; P=${PDF:-target/release/examples/pdf}; D=$(mktemp -d); bad=0; have() { command -v $1 > /dev/null; }; [ -n "$KEEP" ] && mkdir -p "$KEEP"
page() { # file, page, how many per cent may be different
    n=$(basename "$1" .pdf); rm -f $D/a-* $D/b-*; t=$(timeout 60 $P "$1" 100 $D/a $2) || { echo "BAD $n: $(tail -1 <<< "$t")"; return 1; }
    pdftoppm -cropbox -hide-annotations -r 100 -f $2 -l $2 "$1" $D/b 2> /dev/null; b=$(ls $D/b-* 2> /dev/null | head -1); [ -n "$b" ] || { echo "-- $n: poppler shows nothing"; return 0; }
    r=$(python3 tests/pdf.py compare $D/a-$2.ppm $b $3 ${KEEP:+"$KEEP/$n-$2.png"} 2>&1); q=$?; echo "$([ $q = 0 ] && echo ok || echo BAD) $n, page $2: $r, $(tail -1 <<< "$t" | sed 's/.* \([0-9.]* ms\)/\1/')"; return $q
}
if [ -n "$1" ]; then for f in "$1"/*.pdf; do page "$f" 1 100; done | sed 's/\(.*: mean .* 255, \)\([0-9.]*\)\( %.*\)/\2 \1\2\3/' | sort -rn | cut -d' ' -f2-; rm -rf $D; exit; fi
F=$D/f; mkdir $F; python3 tests/pdf.py make $F || exit 1
if have pdflatex; then cat > $D/latex.tex <<'E'
\documentclass{article}\usepackage{tikz,amsmath}\usetikzlibrary{shadings,patterns}
\begin{document}\title{A small paper}\author{Nobody}\maketitle
\section{Words} Efficient \textbf{bold}, \textit{italic}, \texttt{typewriter}, \textsc{Small Caps} and \"umlauts \ss\ \o. The quick brown fox jumps over the lazy dog, again and again, until the line is full and a new one has to begin somewhere.
\begin{equation}\int_0^\infty \frac{\sin x}{x}\,dx = \frac{\pi}{2},\qquad \left(\begin{matrix}a&b\\c&d\end{matrix}\right)^{-1}=\sqrt[3]{\alpha\beta\gamma}\otimes\mathcal{L}\end{equation}
\begin{tikzpicture}\shade[left color=red,right color=blue] (0,0) rectangle (3,2); \shade[ball color=green!50!black] (5,1) circle (1); \draw[pattern=north east lines] (7,0) rectangle (9,2); \draw[very thick,dashed,->] (0,-1) .. controls (3,-3) .. (9,-1); \fill[blue,opacity=.4] (2,-1) circle (.8); \fill[red,opacity=.4] (3,-1) circle (.8);\end{tikzpicture}
\newpage\Huge Second page \tiny very small letters that are hard to read \end{document}
E
(cd $D; pdflatex -interaction=batchmode latex.tex > /dev/null); mv $D/latex.pdf $F; have gs && gs -q -sDEVICE=pdfwrite -o $F/ghostscript.pdf $F/latex.pdf; fi
if have rsvg-convert; then cat > $D/c.svg <<'E'
<svg xmlns="http://www.w3.org/2000/svg" width="500" height="500"><defs><linearGradient id="a"><stop offset="0" stop-color="#f80"/><stop offset=".5" stop-color="#08f" stop-opacity=".5"/><stop offset="1" stop-color="#0f8"/></linearGradient><radialGradient id="b" fx=".3" fy=".3"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#c04"/></radialGradient>
<mask id="m"><rect x="20" y="300" width="200" height="150" fill="url(#w)"/></mask><linearGradient id="w"><stop offset="0"/><stop offset="1" stop-color="#fff"/></linearGradient><pattern id="p" width="20" height="20" patternUnits="userSpaceOnUse"><circle cx="10" cy="10" r="6" fill="#080"/><path d="M0 0L20 20" stroke="#000"/></pattern><clipPath id="c"><path d="M250 300L350 450L450 300Z M300 310h100v100h-100z" clip-rule="evenodd"/></clipPath></defs>
<rect width="500" height="500" fill="#eef"/><rect x="20" y="20" width="200" height="100" rx="20" fill="url(#a)"/><circle cx="320" cy="80" r="60" fill="url(#b)"/><rect x="20" y="140" width="200" height="140" fill="url(#p)" stroke="#000" stroke-width="3" stroke-dasharray="10 5 2 5"/><g mask="url(#m)"><rect x="20" y="300" width="200" height="150" fill="#00f"/></g><g clip-path="url(#c)"><rect x="250" y="300" width="200" height="150" fill="#a0a"/></g>
<g opacity=".5"><rect x="250" y="160" width="100" height="100" fill="red"/><rect x="300" y="200" width="100" height="90" fill="green"/></g><text x="30" y="480" font-family="DejaVu Serif" font-size="24">Text of cairo äöü €</text><path d="M420 20 l30 60 l30 -60" fill="none" stroke="#333" stroke-width="12"/></svg>
E
rsvg-convert -f pdf $D/c.svg -o $F/cairo.pdf; fi
echo '<meta charset=utf8><h1>A page</h1><p>Words, <b>bold</b> <i>italic</i> <u>underlined</u> <font color=red>red</font>, äöü – “quotes” €, ελληνικά, русский</p><table border=1><tr><td>a<td>b</table><ul><li>one<li>two</ul><div style="background:linear-gradient(45deg,#f0f,#ff0);height:60px;border-radius:12px;box-shadow:4px 4px 10px #0008"></div><div style="opacity:.5;transform:rotate(5deg);background:#08f;width:200px">half seen, and turned</div>' > $D/page.html
have soffice && (cd $D; soffice --headless --convert-to pdf page.html > /dev/null 2>&1; mv page.pdf $F/libreoffice.pdf)
NODE_PATH=$(npm root -g 2> /dev/null) node -e "const{chromium:c}=require('playwright');(async()=>{const b=await c.launch(),p=await b.newPage();await p.goto('file://$D/page.html');await p.pdf({path:'$F/chromium.pdf',printBackground:true,format:'A5'});await b.close()})()" 2> /dev/null
if have qpdf; then g=$(ls $F/latex.pdf $F/reportlab.pdf 2> /dev/null | head -1); qpdf --object-streams=generate $g $F/packed.pdf; qpdf --allow-weak-crypto --encrypt "" owner 40 -- $g $F/rc4-40.pdf; qpdf --allow-weak-crypto --encrypt "" owner 128 --use-aes=n -- $g $F/rc4-128.pdf; qpdf --encrypt "" owner 128 --use-aes=y -- $g $F/aes-128.pdf; qpdf --encrypt "" owner 256 -- $g $F/aes-256.pdf; qpdf --linearize $g $F/linear.pdf; fi
# (the letters of our fonts are not those of poppler, and rarely used blends and colours are a matter of taste)
for f in $F/*.pdf; do n=$(basename $f .pdf); page $f 1 $(case $n in blend|images) echo 12;; shadings|text|text2|reportlab) echo 6;; *) echo 4;; esac) || bad=1; done
rm -rf $D; exit $bad
