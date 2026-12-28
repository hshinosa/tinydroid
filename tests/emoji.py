#!/usr/bin/env python3
"""emoji.py [--check] [file]: makes tests/suite/res/raw/emoji.ttc, a small font with the tables that the emoji font of macOS has
(sbix with several sizes and mirrored pictures, morx with every kind of machine, two halves of a picture that stand on each other, a collection of two). All of it is drawn and written here; nothing is Apple's.
--check: is the file what this would make?"""
import struct, sys, zlib
from pathlib import Path

GONE = 0xffff
# name, character, kind: p a picture, o an outline, - nothing that is seen; for a picture its colour
GLYPHS = [('notdef', None, 'o'), ('space', 0x20, '-'), ('hash', 0x23, 'o'), ('one', 0x31, 'o'), ('zwj', 0x200d, '0'), ('vs16', 0xfe0f, '0'), ('key', 0x20e3, 'o'), ('alef', 0x5d0, 'o'), ('bet', 0x5d1, 'o'), ('alefbet', None, 'o')]
GLYPHS += [(f'ri{c}', 0x1f1e6 + i, 'o') for i, c in enumerate('ABCDEFGHIJKLMNOPQRSTUVWXYZ')]
GLYPHS += [(f'tag{c}', 0xe0000 + ord(c), '0') for c in 'begn'] + [('tagend', 0xe007f, '0')]
P = [('copyright', 0xa9), ('heart', 0x2764), ('skin1', 0x1f3fb), ('skin5', 0x1f3ff), ('girl', 0x1f467), ('man', 0x1f468), ('woman', 0x1f469), ('twins', 0x1f46f), ('thumb', 0x1f44d), ('fire', 0x1f525), ('grin', 0x1f600), ('hands', 0x1f91d), ('flag', 0x1f3f4), ('handl', 0x1faf1), ('handr', 0x1faf2),
     ('thumb1', None), ('thumb5', None), ('family', None), ('indonesia', None), ('malaysia', None), ('england', None), ('keyone', None), ('keyhash', None), ('burning', None), ('left', None), ('halfl', None)]
GLYPHS += [(n, c, 'p') for n, c in P] + [('right', None, 'left'), ('twin', None, 'twins'), ('halfr', None, 'halfl')]
N = {g[0]: i for i, g in enumerate(GLYPHS)}
be = lambda f, *v: struct.pack('>' + f, *v)

def png(w, i):
    """Two colours of its own for each picture: a frame, and a part that is on the left only."""
    c = [(0, 0, 0, 0), (40 + i * 9 % 200, 60 + i * 53 % 190, 50 + i * 97 % 200, 255), (250 - i * 31 % 200, 250 - i * 17 % 200, i * 71 % 250, 255), (20, 20, 20, 255)]
    def at(x, y):
        x, y = (x + .5) / w, (y + .5) / w
        if (x - .5) ** 2 + (y - .5) ** 2 > .23: return 0
        return 2 if x < .5 and y < .5 else 3 if .4 < y < .5 else 1
    rows = b''.join(b'\0' + bytes(sum(at(x + k, y) << 6 - 2 * k for k in range(4) if x + k < w) for x in range(0, w, 4)) for y in range(w))
    part = lambda k, d: be('I', len(d)) + k + d + be('I', zlib.crc32(k + d))
    # (not packed: every zlib would make another file)
    z = b'\x78\x01' + b''.join(be('B', i + 65535 >= len(rows)) + struct.pack('<HH', len(rows[i:i + 65535]), 65535 - len(rows[i:i + 65535])) + rows[i:i + 65535] for i in range(0, len(rows), 65535)) + be('I', zlib.adler32(rows))
    return b'\x89PNG\r\n\x1a\n' + part(b'IHDR', be('IIBBBBB', w, w, 2, 3, 0, 0, 0)) + part(b'PLTE', bytes(v for p in c for v in p[:3])) + part(b'tRNS', b'\0') + part(b'IDAT', z) + part(b'IEND', b'')

def sbix():
    strikes = []
    for w in (20, 40, 96):
        d = []
        for i, (n, c, k) in enumerate(GLYPHS):
            if k in N: d.append(be('hh4sH', 0, 0, b'flip', N[k]))
            elif k != 'p' or (n, w) == ('flag', 96): d.append(b'')
            # one that is damaged, one of a kind that nobody knows, one that is the picture of another glyph
            elif (n, w) == ('grin', 40): d.append(be('hh4s', 0, 0, b'png ') + png(w, i)[:60])
            elif (n, w) == ('heart', 96): d.append(be('hh4s', 0, 0, b'emjc') + bytes(20))
            elif (n, w) == ('keyhash', 40): d.append(be('hh4sH', 0, 0, b'dupe', N['keyone']))
            else: d.append(be('hh4s', 0, 0, b'png ') + png(w, i))
        o = 4 + 4 * (len(d) + 1); at = [o]
        for x in d: at.append(at[-1] + len(x) + -len(x) % 2)
        strikes.append(be('HH', w, 72) + b''.join(be('I', a) for a in at) + b''.join(x + bytes(-len(x) % 2) for x in d))
    head = be('HHI', 1, 1, 3); at = 8 + 12
    for s in strikes: head += be('I', at); at += len(s)
    return head + b''.join(strikes)

def lookup(m, kind):
    """A table from glyphs to numbers, in one of the ways there are"""
    k = sorted(m)
    if kind == 0: return be('H', 0) + b''.join(be('H', m.get(g, 1)) for g in range(len(GLYPHS)))
    if kind == 8: return be('HHH', 8, k[0], k[-1] - k[0] + 1) + b''.join(be('H', m.get(g, 1)) for g in range(k[0], k[-1] + 1))
    units, more = [], b''
    if kind == 6: units = [be('HH', g, m[g]) for g in k] + [be('HH', GONE, 0)]
    if kind == 2: units = [be('HHH', g, g, m[g]) for g in k] + [be('HHH', GONE, GONE, 0)]
    if kind == 4:
        for i, g in enumerate(k): units.append(be('HHH', g, g, 12 + 6 * (len(k) + 1) + len(more))); more += be('H', m[g])
        units.append(be('HHH', GONE, GONE, 0))
    z = len(units[0]); n = len(units) - 1; e = max(n, 1).bit_length() - 1
    return be('HHHHHH', kind, z, n, z << e, e, z * n - (z << e)) + b''.join(units) + more

def machine(kind, names, states, none, tables=()):
    """names: what the classes from 4 on are; states: for each, from the class to (next, flags, more...). `tables` follow, each with its place in the head"""
    cls = lookup({N[n]: i + 4 for i, n in enumerate(names)}, kind)
    steps, rows = [none], b''
    for s in states:
        for c in range(4 + len(names)):
            e = s.get(names[c - 4] if c > 3 else {0: 'end', 1: 'other', 2: 'gone', 3: 'line'}[c], none)
            if e not in steps: steps.append(e)
            rows += be('H', steps.index(e))
    parts = [cls + bytes(-len(cls) % 4), rows + bytes(-len(rows) % 4), b''.join(be('H' * len(e), *e) for e in steps)] + list(tables)
    parts = [p + bytes(-len(p) % 4) for p in parts]
    at = [16 + 4 * len(tables)]
    for p in parts: at.append(at[-1] + len(p))
    return be('I' * (1 + len(parts)), 4 + len(names), *at[:-1]) + b''.join(parts)

def ligatures(kind, seqs):
    """seqs: (names, the glyph for them). One state for each beginning; none may be the beginning of another."""
    names = sorted({n for s, _ in seqs for n in s}, key=N.get)
    heads = sorted({tuple(s[:i]) for s, _ in seqs for i in range(1, len(s))})
    state = {h: i + 2 for i, h in enumerate(heads)}; full = {tuple(s): i for i, (s, _) in enumerate(seqs)}
    acts, first = b'', []
    for i, (s, _) in enumerate(seqs):
        first.append(len(acts) // 4)
        # from the last glyph to the first one, whose number says which ligature it is
        for k, n in reversed(list(enumerate(s))): acts += be('I', ((i + 1 if k == 0 else 0) - N[n]) & 0x3fffffff | (0x80000000 if k == 0 else 0))
    def row(h):
        r = {'gone': (state[h], 0, 0)} if h else {}
        for n in names:
            for q in (h + (n,), (n,)):
                if q in full: r[n] = (0, 0xa000, first[full[q]]); break
                if q in state: r[n] = (state[q], 0x8000, 0); break
        return r
    return machine(kind, names, [row(()), row(())] + [row(h) for h in heads], (0, 0, 0), [acts, be('H' * (len(seqs) + 1), *range(len(seqs) + 1)), be('H' * (len(seqs) + 1), 0, *(N[g] for _, g in seqs))])

def morx():
    no = GONE
    three = lambda a, b, c: be('III', 12, 12 + len(a), 12 + len(a) + len(b)) + a + b + c
    couple = three(lookup({N['zwj']: GONE, N['hands']: GONE}, 6), lookup({N['woman']: N['left']}, 2), lookup({N['man']: N['right']}, 8))
    shake = three(lookup({N['zwj']: GONE}, 6), lookup({N['handl']: N['halfl']}, 6), lookup({N['handr']: N['halfr']}, 6))
    subs = [
        (0x20000004, 1, lookup({N['vs16']: GONE}, 6)),
        # what is not wanted always: were it applied, there would be no thumb
        (0x20000004, 2, lookup({N['thumb']: N['space']}, 8)),
        # nor what is for lines from top to bottom
        (0x80000004, 1, lookup({N['thumb']: N['space']}, 8)),
        (0x30000000, 1, machine(2, ['heart', 'zwj', 'fire'], [{'heart': (2, 0x8000)}] * 2 + [{'zwj': (3, 0), 'heart': (2, 0x8000)}, {'fire': (0, 0x2003), 'heart': (2, 0x8000)}], (0, 0))),
        (0x30000001, 1, machine(4, ['woman', 'zwj', 'hands', 'man'], [{'woman': (2, 0x8000, no, no)}] * 2 + [{'zwj': (3, 0, no, no), 'woman': (2, 0x8000, no, no)}, {'hands': (4, 0, 1, 0)}, {'zwj': (5, 0, no, 0)}, {'man': (0, 0, no, 2)}], (0, 0, no, no), [couple])),
        (0x30000001, 1, machine(6, ['handl', 'zwj', 'handr'], [{'handl': (2, 0x8000, no, no)}] * 2 + [{'zwj': (3, 0, no, no)}, {'handr': (0, 0, 1, 2)}], (0, 0, no, no), [shake])),
        (0x20000002, 1, ligatures(0, [('riI riD'.split(), 'indonesia'), ('riM riY'.split(), 'malaysia')])),
        (0x30000002, 1, ligatures(2, [('thumb skin1'.split(), 'thumb1'), ('thumb skin5'.split(), 'thumb5'), ('man zwj woman zwj girl'.split(), 'family'), ('fire zwj heart'.split(), 'burning'), ('flag tagg tagb tage tagn tagg tagend'.split(), 'england')])),
        # from the last glyph to the first
        (0x70000002, 1, ligatures(8, [('key one'.split(), 'keyone'), ('key hash'.split(), 'keyhash')])),
        (0x30000005, 1, machine(6, ['twins'], [{'twins': (0, 1 << 5, 0, no)}] * 2, (0, 0, no, no), [be('H', N['twin'])])),
        (0x30000002, 1, ligatures(6, [('alef bet'.split(), 'alefbet')])),
        (0x20000004, 1, lookup({N['zwj']: GONE}, 4))]
    subs = [be('III', 12 + len(d) + -len(d) % 4, c, f) + d + bytes(-len(d) % 4) for c, f, d in subs]
    # (version 3 can say for each part which glyphs it is about; it need not)
    chain = be('HHII', 27, 2, 2, 0xffffffff) + b''.join(subs) + b'\xff' * 4 * len(subs)
    return be('HHI', 3, 0, 1) + be('IIII', 1, 16 + len(chain), 1, len(subs)) + chain

def halves():
    """GDEF and GPOS, which say in two ways that halves stand on each other: `left` is a sign, which takes no room, and `right` comes after it; `halfr` is a sign that hangs on `halfl`"""
    marks = (N['left'], N['halfr'])
    gdef = be('IHHHH', 0x10000, 12, 0, 0, 0) + be('HH', 2, 3) + be('HHH', 1, marks[0] - 1, 1) + be('HHH', marks[0], marks[0], 3) + be('HHH', marks[1], marks[1], 3)
    cover = lambda g: be('HHH', 1, 1, g); anchor = be('Hhh', 1, 300, 0)
    # the sign with its point, then the glyph under it with its one
    place = be('HHHHHH', 1, 12, 18, 1, 24, 36) + cover(N['halfr']) + cover(N['halfl']) + be('HHH', 1, 0, 6) + anchor + be('HH', 1, 4) + anchor
    scripts = be('H4sH', 1, b'DFLT', 8) + be('HH', 4, 0) + be('HHHH', 0, 0xffff, 1, 0); features = be('H4sH', 1, b'mark', 8) + be('HHH', 0, 1, 0)
    return {b'GDEF': gdef, b'GPOS': be('IHHH', 0x10000, 10, 10 + len(scripts), 10 + len(scripts) + len(features)) + scripts + features + be('HH', 1, 4) + be('HHHH', 4, 0, 1, 8) + place}

def tables():
    def box(l, b, r, t): return be('hhhhh', 1, l, b, r, t) + be('HH', 3, 0) + bytes([1, 1, 1, 1]) + be('hhhh', l, 0, r - l, 0) + be('hhhh', b, t - b, 0, b - t)
    glyf, loca = b'', [0]
    for i, (n, c, k) in enumerate(GLYPHS):
        if k not in '-0': glyf += box(1, 0, 801, 800) if k == 'p' or k in N else box(100, 0, 500 + i * 3, 700)
        glyf += bytes(-len(glyf) % 4); loca.append(len(glyf))
    wide = [0 if k == '0' else {'alefbet': 1000}.get(n, 800) for n, c, k in GLYPHS]
    runs = sorted((c, i) for i, (_, c, _) in enumerate(GLYPHS) if c)
    f12 = be('HHIII', 12, 0, 16 + 12 * len(runs), 0, len(runs)) + b''.join(be('III', c, c, g) for c, g in runs)
    head = be('IIIIHHQQhhhhHHhhh', 0x10000, 0x10000, 0, 0x5f0f3cf5, 3, 800, 0, 0, 0, 0, 801, 800, 0, 8, 2, 1, 0)
    hhea = lambda a, d: be('IhhhHhhhhhhhhhhhH', 0x10000, a, d, 0, 800, 0, 0, 801, 1, 0, 0, 0, 0, 0, 0, 0, len(GLYPHS))
    t = {b'cmap': be('HHHHI', 0, 1, 3, 10, 12) + f12, b'glyf': glyf, b'head': head, b'hhea': hhea(800, -250), b'hmtx': b''.join(be('Hh', w, 1) for w in wide), b'loca': b''.join(be('I', o) for o in loca), b'maxp': be('IH', 0x10000, len(GLYPHS)) + be('13H', 4, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0), b'morx': morx(), b'sbix': sbix(), **halves()}
    # (the first of a collection need not be the ordinary one)
    os2 = lambda w: be('HhHH', 4, 800, w, 5) + bytes(54) + be('H', 64) + bytes(32)
    return [{**t, b'OS/2': os2(900)}, {**t, b'hhea': hhea(773, -169), b'OS/2': os2(400)}]

def file():
    fonts = tables(); at = 12 + 4 * len(fonts); heads = []
    for t in fonts: heads.append(at); at += 12 + 16 * len(t)
    out, body, where = b'ttcf' + be('II', 0x10000, len(fonts)) + b''.join(be('I', h) for h in heads), b'', {}
    for t in fonts:
        e = len(t).bit_length() - 1
        out += be('IHHHH', 0x10000, len(t), 16 << e, e, 16 * len(t) - (16 << e))
        for k, d in sorted(t.items()):
            if (k, d) not in where: where[k, d] = at + len(body); body += d + bytes(-len(d) % 4)
            p = d + bytes(-len(d) % 4)
            out += k + be('III', sum(struct.unpack(f'>{len(p) // 4}I', p)) & 0xffffffff, where[k, d], len(d))
    return out + body

a = [x for x in sys.argv[1:] if x != '--check']
p = Path(a[0]) if a else Path(__file__).parent / 'suite/res/raw/emoji.ttc'
if '--check' in sys.argv: sys.exit(0 if p.read_bytes() == file() else f'{p} is not what {sys.argv[0]} makes')
p.write_bytes(file())
print(p, p.stat().st_size)
