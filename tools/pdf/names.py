#!/usr/bin/env python3
# names.py glyphlist.txt > core/src/pdf/names.rs: the tables of names and widths that the PDF renderer needs.
# glyphlist.txt is https://github.com/adobe-type-tools/agl-aglfn (BSD-3-Clause); the encodings and the widths of the 14 fonts, which every reader has to know, come from reportlab's copy
# of Adobe's font metrics, and the strings that every CFF font shares from fontTools.
import sys
import reportlab.pdfbase._fontdata as F
from fontTools.cffLib import cffStandardStrings as CFF
from fontTools.ttLib.standardGlyphOrder import standardGlyphOrder as TRUE
uni = {}
for l in open(sys.argv[1]):
    if l[0] == '#' or not l.strip(): continue
    n, c = l.strip().split(';'); c = c.split()
    if len(c) == 1: uni[n] = int(c[0], 16)
names = {}
for n in [*F.WinAnsiEncoding, *F.MacRomanEncoding, *F.StandardEncoding, *F.SymbolEncoding, *CFF]:
    if n in uni: names[n] = uni[n]
# those of the encodings first: a character gets its name from the first one that has it
first = list(names)
for n, c in uni.items():
    if n not in names and (c < 0x250 or 0x370 <= c < 0x460 or 0x2010 <= c < 0x2300 or 0xfb00 <= c < 0xfb07): names[n] = c; first.append(n)
def rows(s, w=230, end='\\'):
    o = ''
    while len(s) > w:
        k = s.rindex(' ', 0, w) + 1; o += s[:k] + end + '\n    '; s = s[k:]
    return o + s
def enc(e):
    v = [None if n in (None, '.notdef') else n for n in e]
    return ' '.join('%x' % uni[n] if n and n in uni else '0' for n in v)
print('// Made by tools/pdf/names.py. Names and widths come from Adobe, see NOTICE')
print('//! Names of letters, encodings and widths that every reader of PDF files has to know')
print('/// Name and character, one after the other. A character gets its name from the first one that has it.')
print('pub const NAMES: &str = "%s";' % rows(' '.join('%s %x' % (n, names[n]) for n in first)))
print('/// The strings that every CFF font has')
print('pub const STRINGS: &str = "%s";' % rows(' '.join(CFF)))
print('/// The names that glyphs of a TrueType font have when it only gives their numbers')
print('pub const TRUE: &str = "%s";' % rows(' '.join(TRUE)))
for k, e in ('STANDARD', F.StandardEncoding), ('WIN', F.WinAnsiEncoding), ('MAC', F.MacRomanEncoding), ('SYMBOL', F.SymbolEncoding):
    print('/// Characters of the codes 32 to 255, 0 where there is none\npub const %s: &str = "%s";' % (k, rows(enc(list(e)[32:]))))
z = F.ZapfDingbatsEncoding
print('/// Widths by character: a font, then its letters. In thousandths')
for k, f in ('SANS', 'Helvetica'), ('SANS_BOLD', 'Helvetica-Bold'), ('SERIF', 'Times-Roman'), ('SERIF_BOLD', 'Times-Bold'), ('SERIF_ITALIC', 'Times-Italic'), ('SERIF_BOLD_ITALIC', 'Times-BoldItalic'), ('SYMBOLS', 'Symbol'):
    w = F.widthsByFontGlyph[f]
    l = sorted((names[n], v) for n, v in w.items() if n in names)
    print('pub const W_%s: &[(u16, u16)] = &[\n    %s];' % (k, rows(' '.join('(%d, %d),' % x for x in l if x[0] < 65536), end='')))
print('/// Of the codes 32 to 255 of ZapfDingbats')
w = F.widthsByFontGlyph['ZapfDingbats']
print('pub const W_DINGBATS: [u16; 224] = [\n    %s];' % rows(' '.join('%d,' % (w.get(n, 0) if n else 0) for n in list(z)[32:]), end=''))
