# Numbers (no pictures, no outlines) from tables of three fonts of macOS. Writes nothing. python3 probe2.py > probe2.txt
import mmap, struct, os, collections
def load(p):
    f = open(p, 'rb'); return mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ)
U16 = lambda d, o: struct.unpack_from('>H', d, o)[0]
I16 = lambda d, o: struct.unpack_from('>h', d, o)[0]
U32 = lambda d, o: struct.unpack_from('>I', d, o)[0]
def fonts(d): return [U32(d, 12 + i * 4) for i in range(U32(d, 8))] if d[:4] == b'ttcf' else [0]
def tables(d, b): return {bytes(d[b + 12 + i * 16:b + 16 + i * 16]).decode('latin1'): (U32(d, b + 20 + i * 16), U32(d, b + 24 + i * 16)) for i in range(U16(d, b + 4))}
def cmap(d, t):
    o = t['cmap'][0]; m = {}
    for i in range(U16(d, o + 2)):
        s = o + U32(d, o + 8 + i * 8)
        if U16(d, s) == 12:
            for k in range(U32(d, s + 12)):
                a, e, g = struct.unpack_from('>III', d, s + 16 + k * 12)
                for c in range(a, e + 1): m[c] = g + c - a
            break
    return m
def lookup(d, o, g, n):
    f = U16(d, o)
    if f == 0: return U16(d, o + 2 + g * 2) if g < n else None
    if f in (2, 4, 6):
        z, c = U16(d, o + 2), U16(d, o + 4)
        for i in range(c):
            r = o + 12 + i * z
            if f == 6:
                if U16(d, r) == g and g != 0xffff: return U16(d, r + 2)
            elif U16(d, r + 2) <= g <= U16(d, r): return U16(d, r + 4) if f == 2 else U16(d, o + U16(d, r + 4) + (g - U16(d, r + 2)) * 2)
        return None
    if f == 8:
        a, c = U16(d, o + 2), U16(d, o + 4)
        return U16(d, o + 6 + (g - a) * 2) if a <= g < a + c else None

import sys
def cover(d, o):
    n = U16(d, o + 2)
    if U16(d, o) == 1: return [U16(d, o + 4 + i * 2) for i in range(n)]
    return [g for i in range(n) for g in range(U16(d, o + 4 + i * 6), U16(d, o + 6 + i * 6) + 1)]
def short(v): return str(v if len(v) < 14 else v[:6] + ['..'] + v[-3:]) + ' (%d)' % len(v)
def cdef(d, o, g):
    if U16(d, o) == 1: a, n = U16(d, o + 2), U16(d, o + 4); return U16(d, o + 6 + (g - a) * 2) if a <= g < a + n else 0
    for i in range(U16(d, o + 2)):
        a, e, c = struct.unpack_from('>HHH', d, o + 4 + i * 6)
        if a <= g <= e: return c
    return 0
def anchor(d, o): return (U16(d, o), I16(d, o + 2), I16(d, o + 4))
def value(d, o, f): return {n: I16(d, o + 2 * bin(f & ((1 << b) - 1)).count('1')) for b, n in enumerate(('x', 'y', 'dx', 'dy')) if f >> b & 1}
def layout(d, o, name, want=None):
    """Scripts, features and lookups; of a positioning table also what the lookups say"""
    sl, fl, ll = (o + U16(d, o + k) for k in (4, 6, 8))
    feats = [(bytes(d[fl + 2 + i * 6:fl + 6 + i * 6]).decode('latin1'), [U16(d, fl + U16(d, fl + 6 + i * 6) + 4 + k * 2) for k in range(U16(d, fl + U16(d, fl + 6 + i * 6) + 2))]) for i in range(U16(d, fl))]
    def lang(q): return {'must': U16(d, q + 2), 'features': [U16(d, q + 6 + k * 2) for k in range(U16(d, q + 4))]}
    for i in range(U16(d, sl)):
        q = sl + U16(d, sl + 6 + i * 6)
        print(' ', name, 'script', bytes(d[sl + 2 + i * 6:sl + 6 + i * 6]), 'default', lang(q + U16(d, q)) if U16(d, q) else None, 'languages', [bytes(d[q + 4 + k * 6:q + 8 + k * 6]) for k in range(U16(d, q + 2))])
    print(' ', name, 'version', U32(d, o), 'features', feats if len(feats) < 40 else (len(feats), feats[:40]))
    out = []
    for i in range(U16(d, ll) if ll > o else 0):
        l = ll + U16(d, ll + 2 + i * 2); k, flag, n = U16(d, l), U16(d, l + 2), U16(d, l + 4); subs = []
        for j in range(n):
            q, kk = l + U16(d, l + 6 + j * 2), k
            if k == (9 if name == 'GPOS' else 7): kk = U16(d, q + 2); q += U32(d, q + 4)
            subs.append((kk, q))
        out.append((flag, subs))
        c = [cover(d, q + U16(d, q + 2)) if not (kk in (5, 6, 7, 8) and U16(d, q) == 3 and (name == 'GSUB' or kk > 6)) else [] for kk, q in subs]
        print('  ', name, 'lookup', i, 'kind', k, 'flags', flag, 'parts', [(kk, U16(d, q)) for kk, q in subs][:6], 'glyphs', short(sum(c, [])))
        if name != 'GPOS': continue
        for (kk, q), c in zip(subs, c):
            if kk == 1:
                f = U16(d, q + 4); z = 2 * bin(f).count('1')
                print('      values', collections.Counter(str(value(d, q + 6 if U16(d, q) == 1 else q + 8 + x * z, f)) for x in range(len(c))).most_common(5))
            if kk == 2 and U16(d, q) == 1:
                f, g = U16(d, q + 4), U16(d, q + 6); z = 2 + 2 * (bin(f).count('1') + bin(g).count('1')); r = []
                for x in range(U16(d, q + 8)):
                    s = q + U16(d, q + 10 + x * 2); r += [(c[x], U16(d, s + 2 + y * z), str(value(d, s + 4 + y * z, f)), str(value(d, s + 4 + y * z + 2 * bin(f).count('1'), g))) for y in range(U16(d, s))]
                print('      pairs', len(r), r[:5], collections.Counter(x[2:] for x in r).most_common(5))
            if kk == 2 and U16(d, q) == 2: print('      pairs by classes', U16(d, q + 4), U16(d, q + 6), U16(d, q + 12), U16(d, q + 14))
            if kk in (4, 6):
                b, nc, ma, ba = cover(d, q + U16(d, q + 4)), U16(d, q + 6), q + U16(d, q + 8), q + U16(d, q + 10)
                print('      classes', nc, 'signs', collections.Counter((U16(d, ma + 2 + x * 4), anchor(d, ma + U16(d, ma + 4 + x * 4))) for x in range(U16(d, ma))).most_common(5), 'under them', short(b), collections.Counter((y, anchor(d, ba + U16(d, ba + 2 + (x * nc + y) * 2))) for x in range(len(b)) for y in range(nc) if U16(d, ba + 2 + (x * nc + y) * 2)).most_common(5))
    return feats, out
def swap(d, subs, g):
    for k, q in subs:
        if k != 1: continue
        c = cover(d, q + U16(d, q + 2))
        if g in c: return (g + U16(d, q + 4)) & 0xffff if U16(d, q) == 1 else U16(d, q + 6 + c.index(g) * 2)
def names(d, t):
    if 'name' not in t: return {}
    o = t['name'][0]; r = {}
    for i in range(U16(d, o + 2)):
        p, e, l, n, z, a = struct.unpack_from('>HHHHHH', d, o + 6 + i * 12)
        if n in (4, 5) and n not in r: q = o + U16(d, o + 4) + a; r[n] = bytes(d[q:q + z]).decode('utf-16-be' if p in (0, 3) else 'latin1', 'replace')
    return r
def font(p, i, word, kind):
    d = load(p); b = fonts(d); t = tables(d, b[i]); m = cmap4(d, t); n = U16(d, t['maxp'][0] + 4)
    print('==', p.split('/')[-1], 'font', i, 'of', len(b), names(d, t), {k: v[1] for k, v in t.items()}, 'glyphs', n, 'em', U16(d, t['head'][0] + 18))
    h, hh, hm = t['head'][0], t['hhea'][0], t['hmtx'][0]; nh = U16(d, hh + 34)
    adv = lambda g: U16(d, hm + min(g, nh - 1) * 4)
    def box(g):
        if 'glyf' not in t or 'loca' not in t: return None
        l = t['loca'][0]; a, e = (U32(d, l + g * 4), U32(d, l + g * 4 + 4)) if I16(d, h + 50) else (U16(d, l + g * 2) * 2, U16(d, l + g * 2 + 2) * 2)
        return [I16(d, t['glyf'][0] + a + k * 2) for k in range(5)] if e > a else 'empty'
    print(' subtables of cmap', cmaps(d, t), 'hhea', [I16(d, hh + 4 + k * 2) for k in range(3)])
    if 'GDEF' in t: o = t['GDEF'][0]; c = o + U16(d, o + 4); print(' GDEF classes', collections.Counter(cdef(d, c, g) for g in range(n)) if U16(d, o + 4) else None, 'classes for signs', U16(d, o + 10), 'signs', short([g for g in range(n) if U16(d, o + 4) and cdef(d, c, g) == 3]))
    subs = layout(d, t['GSUB'][0], 'GSUB') if 'GSUB' in t else ([], [])
    if 'GPOS' in t: layout(d, t['GPOS'][0], 'GPOS') if kind else print('  GPOS', t['GPOS'][1])
    for c in word:
        g = m.get(c); print(' ', hex(c), 'glyph', g, g is not None and (adv(g), box(g)))
        if g is None: continue
        for f, ls in subs[0]:
            for l in ls:
                x = swap(d, subs[1][l][1], g)
                if x is not None: print('     ', f, 'lookup', l, 'to', x, adv(x), box(x))
def cmaps(d, t): o = t['cmap'][0]; return [(U16(d, o + 4 + i * 8), U16(d, o + 6 + i * 8), U16(d, o + U32(d, o + 8 + i * 8))) for i in range(U16(d, o + 2))]
def cmap4(d, t):
    m = cmap(d, t); o = t['cmap'][0]
    if m: return m
    for i in range(U16(d, o + 2)):
        s = o + U32(d, o + 8 + i * 8)
        if U16(d, s) == 4:
            n = U16(d, s + 6)
            for k in range(0, n, 2):
                e, a, x, r = U16(d, s + 14 + k), U16(d, s + 16 + n + k), U16(d, s + 16 + n * 2 + k), U16(d, s + 16 + n * 3 + k)
                for c in range(a, e + 1):
                    if c == 0xffff: continue
                    g = c if not r else U16(d, s + 16 + n * 3 + k + r + (c - a) * 2)
                    if g or not r: m[c] = (g + x) & 0xffff
            return m
    return m
MONG, ETHI = [0x182e, 0x1823, 0x1829, 0x182d, 0x182f], [0x12a0, 0x121b, 0x122d, 0x129b]
F, G = '/System/Library/Fonts/', '/System/Library/Fonts/Supplemental/'
JOBS = [(F + 'Apple Color Emoji.ttc', 0, [], 1), (G + 'NotoSansMongolian-Regular.ttf', 0, MONG, 0), (F + 'STHeiti Light.ttc', 0, MONG, 0), (G + 'Kefa.ttc', 0, ETHI, 0), (G + 'KefaIII.ttf', 0, ETHI, 0)]
if len(sys.argv) > 1: JOBS = [(p, 0, MONG, 1) for p in sys.argv[1:]]
for p, i, w, k in JOBS:
    try: font(p, i, w, k) if os.path.exists(p) else print('== not there:', p)
    except Exception as e: print('  stopped:', repr(e))
