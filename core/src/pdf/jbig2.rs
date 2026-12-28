//! JBIG2 (ITU-T T.88): what newer scanners make of pages in black and white. The same letters are kept once, and the page says where they are; the rest is told pixel by pixel, each one by those around it.
use super::ccitt;
use std::collections::HashMap;
use std::rc::Rc;

/// A byte for each pixel: 1 is black
#[derive(Clone, Default)]
struct Map { w: usize, h: usize, d: Vec<u8> }
/// No picture has more pixels than this, and all of them together not more than eight times as many.
const MOST: usize = 1 << 27;
impl Map {
    fn new(w: usize, h: usize, v: u8, left: &mut usize) -> Option<Map> { let n = w.checked_mul(h).filter(|n| *n <= MOST && *n <= *left)?; *left -= n; Some(Map { w, h, d: vec![v; n] }) }
    fn at(&self, x: i64, y: i64) -> u8 { if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 { 0 } else { self.d[y as usize * self.w + x as usize] } }
    /// 0 or, 1 and, 2 exclusive or, 3 the same or not, 4 instead
    fn put(&mut self, m: &Map, x: i64, y: i64, how: u8) {
        let (l, r) = ((-x).clamp(0, m.w as i64), (self.w as i64 - x).clamp(0, m.w as i64));
        if l >= r { return; }
        for v in (-y).clamp(0, m.h as i64)..(self.h as i64 - y).clamp(0, m.h as i64) {
            let a = &m.d[v as usize * m.w..][l as usize..r as usize];
            let o = &mut self.d[(y + v) as usize * self.w + (x + l) as usize..][..a.len()];
            for (o, a) in o.iter_mut().zip(a) { *o = match how { 0 => *o | a, 1 => *o & a, 2 => *o ^ a, 3 => (*o ^ a) ^ 1, _ => *a }; }
        }
    }
    fn part(&self, x: usize, w: usize) -> Map { Map { w, h: self.h, d: self.d.chunks_exact(self.w.max(1)).flat_map(|r| &r[x..x + w]).copied().collect() } }
    /// From bits, as a fax or somebody who did not pack them gives them
    fn bits(d: &[u8], w: usize, h: usize, left: &mut usize) -> Option<Map> { let mut m = Map::new(w, h, 0, left)?; for (r, d) in m.d.chunks_exact_mut(w.max(1)).zip(d.chunks(w.div_ceil(8).max(1))) { for (x, o) in r.iter_mut().enumerate() { *o = d.get(x >> 3).copied().unwrap_or(0) >> (7 - (x & 7)) & 1; } } Some(m) }
}

// ---- numbers from the arithmetic coder ----
/// How probable the less probable one is, then where to go after the more and after the less probable one, and whether they change places
const QE: [(u16, u8, u8, bool); 47] = [(0x5601, 1, 1, true), (0x3401, 2, 6, false), (0x1801, 3, 9, false), (0x0ac1, 4, 12, false), (0x0521, 5, 29, false), (0x0221, 38, 33, false), (0x5601, 7, 6, true), (0x5401, 8, 14, false), (0x4801, 9, 14, false), (0x3801, 10, 14, false), (0x3001, 11, 17, false), (0x2401, 12, 18, false), (0x1c01, 13, 20, false), (0x1601, 29, 21, false), (0x5601, 15, 14, true), (0x5401, 16, 14, false), (0x5101, 17, 15, false), (0x4801, 18, 16, false), (0x3801, 19, 17, false), (0x3401, 20, 18, false), (0x3001, 21, 19, false), (0x2801, 22, 19, false), (0x2401, 23, 20, false), (0x2201, 24, 21, false), (0x1c01, 25, 22, false), (0x1801, 26, 23, false), (0x1601, 27, 24, false), (0x1401, 28, 25, false), (0x1201, 29, 26, false), (0x1101, 30, 27, false), (0x0ac1, 31, 28, false), (0x09c1, 32, 29, false), (0x08a1, 33, 30, false), (0x0521, 34, 31, false), (0x0441, 35, 32, false), (0x02a1, 36, 33, false), (0x0221, 37, 34, false), (0x0141, 38, 35, false), (0x0111, 39, 36, false), (0x0085, 40, 37, false), (0x0049, 41, 38, false), (0x0025, 42, 39, false), (0x0015, 43, 40, false), (0x0009, 44, 41, false), (0x0005, 45, 42, false), (0x0001, 45, 43, false), (0x5601, 46, 46, false)];
/// What is known so far about each place: which of QE holds, times two, and what is more probable
type Known = Vec<u8>;
struct Arith<'a> { d: &'a [u8], at: usize, c: u32, a: u32, n: u32 }
impl<'a> Arith<'a> {
    fn new(d: &'a [u8]) -> Arith<'a> { let mut s = Arith { d, at: 0, c: 0, a: 0x8000, n: 0 }; s.c = s.b(0) << 16; s.more(); s.c <<= 7; s.n -= 7; s }
    fn b(&self, k: usize) -> u32 { self.d.get(self.at + k).copied().unwrap_or(255) as u32 }
    fn more(&mut self) { if self.b(0) == 255 { let n = self.b(1); if n > 0x8f { self.c += 0xff00; self.n = 8; } else { self.at += 1; self.c += n << 9; self.n = 7; } } else { self.at += 1; self.c += self.b(0) << 8; self.n = 8; } }
    #[inline]
    fn bit(&mut self, k: &mut u8) -> u8 {
        let (qe, yes, no, turn) = QE[(*k >> 1) as usize];
        let (qe, more) = (qe as u32, *k & 1);
        self.a -= qe;
        let less = if self.c >> 16 < qe { let l = self.a >= qe; self.a = qe; l } else { self.c -= qe << 16; if self.a & 0x8000 != 0 { return more; } self.a < qe };
        let v = if less { *k = no << 1 | (more ^ turn as u8); more ^ 1 } else { *k = yes << 1 | more; more };
        loop { if self.n == 0 { self.more(); } self.a <<= 1; self.c <<= 1; self.n -= 1; if self.a & 0x8000 != 0 { break; } }
        v
    }
    /// None: something ends here
    fn int(&mut self, k: &mut Known) -> Option<i64> {
        if k.is_empty() { k.resize(512, 0); }
        let mut p = 1usize;
        let mut bit = |s: &mut Self| { let b = s.bit(&mut k[p]); p = if p < 256 { p << 1 | b as usize } else { (p << 1 | b as usize) & 511 | 256 }; b };
        let minus = bit(self) == 1;
        let (mut n, mut base) = (32, 4436);
        for (l, b) in [(2, 0), (4, 4), (6, 20), (8, 84), (12, 340)] { if bit(self) == 0 { (n, base) = (l, b); break; } }
        let v = (0..n).fold(0i64, |v, _| v << 1 | bit(self) as i64) + base;
        if !minus { Some(v) } else if v > 0 { Some(-v) } else { None }
    }
    fn id(&mut self, k: &mut Known, len: u32) -> usize { if k.len() < 1 << (len + 1) { k.resize(1 << (len + 1), 0); } let p = (0..len).fold(1usize, |p, _| p << 1 | self.bit(&mut k[p]) as usize); p - (1 << len) }
}

// ---- numbers with codes of different length ----
struct Bits<'a> { d: &'a [u8], at: usize }
impl Bits<'_> {
    fn bit(&mut self) -> Option<u32> { let b = self.d.get(self.at >> 3)? >> (7 - (self.at & 7)) & 1; self.at += 1; Some(b as u32) }
    fn get(&mut self, n: u32) -> Option<u32> { let mut v = 0; for _ in 0..n { v = v << 1 | self.bit()?; } Some(v) }
    fn align(&mut self) { self.at = self.at + 7 & !7; }
}
/// The smallest value, bits of the code, bits behind it; 0 a range, 1 everything below, 2 the end
type Line = (i64, u8, u8, u8);
struct Codes { l: Vec<(Line, u32)> }
impl Codes {
    fn new(l: Vec<Line>) -> Codes {
        let mut o = vec![];
        let mut code = 0u32;
        for n in 1..=32u8 { code = code.wrapping_shl(1); for e in &l { if e.1 == n { o.push((*e, code)); code = code.wrapping_add(1); } } }
        Codes { l: o }
    }
    /// The outer None: damaged; the inner one: the end of something
    fn get(&self, b: &mut Bits) -> Option<Option<i64>> {
        let (mut c, mut n) = (0u32, 0);
        for ((low, len, more, kind), code) in &self.l {
            while n < *len { c = c << 1 | b.bit()?; n += 1; }
            if c == *code { return Some(match kind { 2 => None, 1 => Some(low - b.get(*more as u32)? as i64), _ => Some(low + b.get(*more as u32)? as i64) }); }
        }
        None
    }
    /// Those that everybody knows, 1 to 15
    fn known(n: usize) -> Codes {
        const L: [&[Line]; 15] = [
            &[(0, 1, 4, 0), (16, 2, 8, 0), (272, 3, 16, 0), (65808, 3, 32, 0)],
            &[(0, 1, 0, 0), (1, 2, 0, 0), (2, 3, 0, 0), (3, 4, 3, 0), (11, 5, 6, 0), (75, 6, 32, 0), (0, 6, 0, 2)],
            &[(-256, 8, 8, 0), (0, 1, 0, 0), (1, 2, 0, 0), (2, 3, 0, 0), (3, 4, 3, 0), (11, 5, 6, 0), (-257, 8, 32, 1), (75, 7, 32, 0), (0, 6, 0, 2)],
            &[(1, 1, 0, 0), (2, 2, 0, 0), (3, 3, 0, 0), (4, 4, 3, 0), (12, 5, 6, 0), (76, 5, 32, 0)],
            &[(-255, 7, 8, 0), (1, 1, 0, 0), (2, 2, 0, 0), (3, 3, 0, 0), (4, 4, 3, 0), (12, 5, 6, 0), (-256, 7, 32, 1), (76, 6, 32, 0)],
            &[(-2048, 5, 10, 0), (-1024, 4, 9, 0), (-512, 4, 8, 0), (-256, 4, 7, 0), (-128, 5, 6, 0), (-64, 5, 5, 0), (-32, 4, 5, 0), (0, 2, 7, 0), (128, 3, 7, 0), (256, 3, 8, 0), (512, 4, 9, 0), (1024, 4, 10, 0), (-2049, 6, 32, 1), (2048, 6, 32, 0)],
            &[(-1024, 4, 9, 0), (-512, 3, 8, 0), (-256, 4, 7, 0), (-128, 5, 6, 0), (-64, 5, 5, 0), (-32, 4, 5, 0), (0, 4, 5, 0), (32, 5, 5, 0), (64, 5, 6, 0), (128, 4, 7, 0), (256, 3, 8, 0), (512, 3, 9, 0), (1024, 3, 10, 0), (-1025, 5, 32, 1), (2048, 5, 32, 0)],
            &[(-15, 8, 3, 0), (-7, 9, 1, 0), (-5, 8, 1, 0), (-3, 9, 0, 0), (-2, 7, 0, 0), (-1, 4, 0, 0), (0, 2, 1, 0), (2, 5, 0, 0), (3, 6, 0, 0), (4, 3, 4, 0), (20, 6, 1, 0), (22, 4, 4, 0), (38, 4, 5, 0), (70, 5, 6, 0), (134, 5, 7, 0), (262, 6, 7, 0), (390, 7, 8, 0), (646, 6, 10, 0), (-16, 9, 32, 1), (1670, 9, 32, 0), (0, 2, 0, 2)],
            &[(-31, 8, 4, 0), (-15, 9, 2, 0), (-11, 8, 2, 0), (-7, 9, 1, 0), (-5, 7, 1, 0), (-3, 4, 1, 0), (-1, 3, 1, 0), (1, 3, 1, 0), (3, 5, 1, 0), (5, 6, 1, 0), (7, 3, 5, 0), (39, 6, 2, 0), (43, 4, 5, 0), (75, 4, 6, 0), (139, 5, 7, 0), (267, 5, 8, 0), (523, 6, 8, 0), (779, 7, 9, 0), (1291, 6, 11, 0), (-32, 9, 32, 1), (3339, 9, 32, 0), (0, 2, 0, 2)],
            &[(-21, 7, 4, 0), (-5, 8, 0, 0), (-4, 7, 0, 0), (-3, 5, 0, 0), (-2, 2, 2, 0), (2, 5, 0, 0), (3, 6, 0, 0), (4, 7, 0, 0), (5, 8, 0, 0), (6, 2, 6, 0), (70, 5, 5, 0), (102, 6, 5, 0), (134, 6, 6, 0), (198, 6, 7, 0), (326, 6, 8, 0), (582, 6, 9, 0), (1094, 6, 10, 0), (2118, 7, 11, 0), (-22, 8, 32, 1), (4166, 8, 32, 0), (0, 2, 0, 2)],
            &[(1, 1, 0, 0), (2, 2, 1, 0), (4, 4, 0, 0), (5, 4, 1, 0), (7, 5, 1, 0), (9, 5, 2, 0), (13, 6, 2, 0), (17, 7, 2, 0), (21, 7, 3, 0), (29, 7, 4, 0), (45, 7, 5, 0), (77, 7, 6, 0), (141, 7, 32, 0)],
            &[(1, 1, 0, 0), (2, 2, 0, 0), (3, 3, 1, 0), (5, 5, 0, 0), (6, 5, 1, 0), (8, 6, 1, 0), (10, 7, 0, 0), (11, 7, 1, 0), (13, 7, 2, 0), (17, 7, 3, 0), (25, 7, 4, 0), (41, 8, 5, 0), (73, 8, 32, 0)],
            &[(1, 1, 0, 0), (2, 3, 0, 0), (3, 4, 0, 0), (4, 5, 0, 0), (5, 4, 1, 0), (7, 3, 3, 0), (15, 6, 1, 0), (17, 6, 2, 0), (21, 6, 3, 0), (29, 6, 4, 0), (45, 6, 5, 0), (77, 7, 6, 0), (141, 7, 32, 0)],
            &[(-2, 3, 0, 0), (-1, 3, 0, 0), (0, 1, 0, 0), (1, 3, 0, 0), (2, 3, 0, 0)],
            &[(-24, 7, 4, 0), (-8, 6, 2, 0), (-4, 5, 1, 0), (-2, 4, 0, 0), (-1, 3, 0, 0), (0, 1, 0, 0), (1, 3, 0, 0), (2, 4, 0, 0), (3, 5, 1, 0), (5, 6, 2, 0), (9, 7, 4, 0), (-25, 7, 32, 1), (25, 7, 32, 0)],
        ];
        Codes::new(L[n - 1].to_vec())
    }
    /// One that the file brings
    fn own(d: &[u8]) -> Option<Codes> {
        let mut r = Read { d, at: 0 };
        let f = r.u8()?;
        let (low, high) = (r.u32()? as i32 as i64, r.u32()? as i32 as i64);
        let (ps, rs) = ((f >> 1 & 7) as u32 + 1, (f >> 4 & 7) as u32 + 1);
        let mut b = Bits { d, at: 72 };
        let (mut l, mut v) = (vec![], low);
        while v < high && l.len() < 1 << 16 { let (p, n) = (b.get(ps)?, b.get(rs)?.min(32)); l.push((v, p as u8, n as u8, 0)); v += 1 << n; }
        l.push((low - 1, b.get(ps)? as u8, 32, 1));
        l.push((v, b.get(ps)? as u8, 32, 0));
        if f & 1 != 0 { l.push((0, b.get(ps)? as u8, 0, 2)); }
        Some(Codes::new(l))
    }
}

// ---- pictures ----
type Spots = [(i8, i8); 4];
/// Every pixel by those around it that are known already. `like`: lines that are the same as the one above are not told again
fn generic(a: &mut Arith, k: &mut Known, w: usize, h: usize, t: u8, like: bool, at: &Spots, skip: Option<&Map>, left: &mut usize) -> Option<Map> {
    if k.is_empty() { k.resize(1 << 16, 0); }
    let mut m = Map::new(w, h, 0, left)?;
    // for each template: where the line above and the one above that begin in the number, how far ahead they look; all bits; those that somebody can put elsewhere, and where they usually are
    let (up, ahead, up2, ahead2, all, own, usual, same): (u32, usize, u32, usize, u32, &[u32], &[(i8, i8)], usize) = match t {
        0 => (4, 3, 11, 2, 0xffff, &[4, 10, 11, 15], &[(3, -1), (-3, -1), (2, -2), (-2, -2)], 0x9b25),
        1 => (3, 3, 9, 2, 0x1fff, &[3], &[(3, -1)], 0x0795),
        2 => (2, 2, 7, 1, 0x3ff, &[2], &[(2, -1)], 0x00e5),
        _ => (4, 2, 10, 0, 0x3ff, &[4], &[(2, -1)], 0x0195),
    };
    let moved: Vec<(u32, i64, i64)> = own.iter().zip(usual).zip(at).filter(|((_, u), a)| u != a).map(|((b, _), a)| (*b, a.0 as i64, a.1 as i64)).collect();
    // (a line may refer to pixels that are not there yet: they are white)
    let keep = !(1 << up | 1 << up2 | 1) & all;
    let blank = vec![0u8; w + 8];
    let (mut one, mut two) = (blank.clone(), blank);
    let mut typical = false;
    for y in 0..h {
        if like { typical ^= a.bit(&mut k[same]) == 1; if typical { if y > 0 { m.d.copy_within((y - 1) * w..y * w, y * w); } std::mem::swap(&mut one, &mut two); let (o, t) = (&mut one, &two); o.copy_from_slice(t); continue; } }
        // `one` is the line above, `two` the one above that
        let mut c = 0u32;
        for x in 0..ahead { c |= (one[x] as u32) << (up as usize + ahead - x); }
        if t < 3 { for x in 0..ahead2 { c |= (two[x] as u32) << (up2 as usize + ahead2 - x); } }
        for x in 0..w {
            // the pixels that come into sight
            c |= (one[x + ahead] as u32) << up;
            if t < 3 { c |= (two[x + ahead2] as u32) << up2; }
            let mut i = c;
            for (b, dx, dy) in &moved { i = i & !(1 << b) | (m.at(x as i64 + dx, y as i64 + dy) as u32) << b; }
            let v = if skip.is_some_and(|s| s.d[y * w + x] != 0) { 0 } else { a.bit(&mut k[i as usize]) };
            m.d[y * w + x] = v;
            c = (c << 1) & keep | v as u32;
        }
        std::mem::swap(&mut one, &mut two);
        one[..w].copy_from_slice(&m.d[y * w..][..w]);
    }
    Some(m)
}
/// A picture that is nearly like another one, which lies at dx, dy
fn refine(a: &mut Arith, k: &mut Known, w: usize, h: usize, t: u8, r: &Map, (dx, dy): (i64, i64), like: bool, at: &[(i8, i8); 2], left: &mut usize) -> Option<Map> {
    if k.is_empty() { k.resize(1 << 13, 0); }
    let mut m = Map::new(w, h, 0, left)?;
    let mut typical = false;
    for y in 0..h as i64 {
        if like { typical ^= a.bit(&mut k[if t == 0 { 0x100 } else { 0x80 }]) == 1; }
        for x in 0..w as i64 {
            let q = |i: i64, j: i64| r.at(x - dx + i, y - dy + j) as usize;
            if typical { let v = q(0, 0); if (-1..2).all(|j| (-1..2).all(|i| q(i, j) == v)) { m.d[y as usize * w + x as usize] = v as u8; continue; } }
            let p = |i: i64, j: i64| m.at(x + i, y + j) as usize;
            let c = if t == 0 { p(-1, 0) | p(1, -1) << 1 | p(0, -1) << 2 | p(at[0].0 as i64, at[0].1 as i64) << 3 | q(1, 1) << 4 | q(0, 1) << 5 | q(-1, 1) << 6 | q(1, 0) << 7 | q(0, 0) << 8 | q(-1, 0) << 9 | q(1, -1) << 10 | q(0, -1) << 11 | q(at[1].0 as i64, at[1].1 as i64) << 12 }
                else { p(-1, 0) | p(1, -1) << 1 | p(0, -1) << 2 | p(-1, -1) << 3 | q(1, 1) << 4 | q(0, 1) << 5 | q(1, 0) << 6 | q(0, 0) << 7 | q(-1, 0) << 8 | q(0, -1) << 9 };
            m.d[y as usize * w + x as usize] = a.bit(&mut k[c]);
        }
    }
    Some(m)
}
/// What the arithmetic coder knows about letters
#[derive(Clone, Default)]
struct Mind { gb: Known, gr: Known, dt: Known, fs: Known, ds: Known, it: Known, ri: Known, rdw: Known, rdh: Known, rdx: Known, rdy: Known, id: Known, dh: Known, dw: Known, agg: Known, ex: Known }
/// Where the numbers come from
enum From<'a> { A(Arith<'a>), B(Bits<'a>) }
struct Text<'a> { w: usize, h: usize, n: usize, strips: u32, corner: u8, across: bool, how: u8, paper: u8, ds: i64, refine: bool, rt: u8, rat: [(i8, i8); 2], /* first, next, line, then width, height, x, y of a change, and its size */ codes: Option<&'a [Rc<Codes>; 8]>, ids: Option<&'a Codes>, len: u32 }
impl Text<'_> {
    fn draw(&self, f: &mut From, k: &mut Mind, all: &[Rc<Map>], left: &mut usize) -> Option<Map> {
        let mut m = Map::new(self.w, self.h, self.paper, left)?;
        macro_rules! num { ($c:expr, $k:ident) => { match f { From::A(a) => a.int(&mut k.$k), From::B(b) => self.codes?[$c].get(b)? } } }
        let strips = 1i64 << self.strips;
        let mut t = -num!(2, dt)?.saturating_mul(strips);
        let (mut first, mut n) = (0i64, 0);
        while n < self.n {
            t = t.saturating_add(num!(2, dt)?.saturating_mul(strips));
            first = first.saturating_add(num!(0, fs)?);
            let mut s = first;
            loop {
                let at = t.saturating_add(if self.strips == 0 { 0 } else { match f { From::A(a) => a.int(&mut k.it)?, From::B(b) => b.get(self.strips)? as i64 } });
                let id = match f { From::A(a) => a.id(&mut k.id, self.len), From::B(b) => match self.ids { Some(c) => c.get(b)?? as usize, None => b.get(self.len)? as usize } };
                let mut g = all.get(id)?.clone();
                if self.refine && match f { From::A(a) => a.int(&mut k.ri)?, From::B(b) => b.bit()? as i64 } != 0 {
                    let (dw, dh, dx, dy) = (num!(3, rdw)?, num!(4, rdh)?, num!(5, rdx)?, num!(6, rdy)?);
                    let (w, h) = (usize::try_from(dw.checked_add(g.w as i64)?).ok()?, usize::try_from(dh.checked_add(g.h as i64)?).ok()?);
                    let by = ((dw >> 1).checked_add(dx)?, (dh >> 1).checked_add(dy)?);
                    if by.0.abs().max(by.1.abs()) > 1 << 32 { return None; }
                    g = Rc::new(match f {
                        From::A(a) => refine(a, &mut k.gr, w, h, self.rt, &g, by, false, &self.rat, left)?,
                        From::B(b) => { let size = self.codes?[7].get(b)??; b.align(); let at = b.at >> 3; let d = b.d.get(at..at.checked_add(usize::try_from(size).ok()?)?)?; b.at += d.len() * 8; refine(&mut Arith::new(d), &mut k.gr, w, h, self.rt, &g, by, false, &self.rat, left)? }
                    });
                }
                let (w, h) = (g.w as i64, g.h as i64);
                // the corners: 0 left bottom, 1 left top, 2 right bottom, 3 right top
                let (right, bottom) = (self.corner >= 2, self.corner & 1 == 0);
                let far = if self.across { h } else { w } - 1;
                let end = if self.across { bottom } else { right };
                if end { s = s.saturating_add(far); }
                let (x, y) = if self.across { (at, s) } else { (s, at) };
                m.put(&g, x.saturating_sub(if right { w - 1 } else { 0 }).clamp(-1 << 40, 1 << 40), y.saturating_sub(if bottom { h - 1 } else { 0 }).clamp(-1 << 40, 1 << 40), self.how);
                *left = left.checked_sub(g.d.len() / 8 + 1)?;
                if !end { s = s.saturating_add(far); }
                n += 1;
                match num!(1, ds) { None => break, Some(_) if n >= self.n => break, Some(d) => s = s.saturating_add(d).saturating_add(self.ds) }
            }
        }
        Some(m)
    }
}
fn log2(n: usize) -> u32 { if n < 2 { 0 } else { usize::BITS - (n - 1).leading_zeros() } }

// ---- the segments ----
struct Read<'a> { d: &'a [u8], at: usize }
impl<'a> Read<'a> {
    fn u8(&mut self) -> Option<u8> { let v = *self.d.get(self.at)?; self.at += 1; Some(v) }
    fn u16(&mut self) -> Option<u16> { Some((self.u8()? as u16) << 8 | self.u8()? as u16) }
    fn u32(&mut self) -> Option<u32> { Some((self.u16()? as u32) << 16 | self.u16()? as u32) }
    fn spot(&mut self) -> Option<(i8, i8)> { Some((self.u8()? as i8, self.u8()? as i8)) }
    fn spots(&mut self, t: u8) -> Option<Spots> { let mut o = [(0, 0); 4]; for s in &mut o[..if t == 0 { 4 } else { 1 }] { *s = self.spot()?; } Some(o) }
    fn rest(&self) -> &'a [u8] { &self.d[self.at.min(self.d.len())..] }
}
enum Part { Letters(Vec<Rc<Map>>, /* what was known at the end */ Option<Box<(Mind, u16)>>), Patterns(Vec<Rc<Map>>), Codes(Rc<Codes>), Region(Map) }
struct All { parts: HashMap<u32, Part>, page: Map, grows: bool, paper: u8, left: usize }
struct Area { w: usize, h: usize, x: i64, y: i64, how: u8 }
fn area(r: &mut Read) -> Option<Area> { Some(Area { w: r.u32()? as usize, h: r.u32()? as usize, x: r.u32()? as i32 as i64, y: r.u32()? as i32 as i64, how: r.u8()? & 7 }) }
/// Those that a segment picks: by number, or the next one that the file has brought (0)
fn pick(own: &mut std::slice::Iter<Rc<Codes>>, n: usize) -> Option<Rc<Codes>> { if n == 0 { own.next().cloned() } else { Some(Rc::new(Codes::known(n))) } }
impl All {
    fn letters(&mut self, d: &[u8], of: &[u32]) -> Option<Part> {
        let mut r = Read { d, at: 0 };
        let f = r.u16()?;
        let (huff, agg, t, rt) = (f & 1 != 0, f & 2 != 0, (f >> 10 & 3) as u8, (f >> 12 & 1) as u8);
        let at = if huff { [(0, 0); 4] } else { r.spots(t)? };
        let rat = if agg && rt == 0 { [r.spot()?, r.spot()?] } else { [(0, 0); 2] };
        let (outs, news) = (r.u32()? as usize, r.u32()? as usize);
        let mut all: Vec<Rc<Map>> = of.iter().filter_map(|i| if let Some(Part::Letters(l, _)) = self.parts.get(i) { Some(l) } else { None }).flatten().cloned().collect();
        let own = self.codes(of);
        let mut own = own.iter();
        let (dh, dw) = (pick(&mut own, [4, 5, 5, 0][(f >> 2 & 3) as usize]), pick(&mut own, [2, 3, 3, 0][(f >> 4 & 3) as usize]));
        let (size, inst) = (pick(&mut own, [1, 0][(f >> 6 & 1) as usize]), pick(&mut own, [1, 0][(f >> 7 & 1) as usize]));
        let ins = all.len();
        if news > 1 << 20 || outs > ins + news { return None; }
        let mut k = Mind::default();
        if f & 256 != 0 { if let Some(Part::Letters(_, Some(m))) = of.iter().rev().find_map(|i| self.parts.get(i).filter(|p| matches!(p, Part::Letters(..)))) { if m.1 == f & 0x1c00 { (k.gb, k.gr) = (m.0.gb.clone(), m.0.gr.clone()); } } }
        let mut s = if huff { From::B(Bits { d: r.rest(), at: 0 }) } else { From::A(Arith::new(r.rest())) };
        let len = log2(ins + news).max(huff as u32);
        macro_rules! num { ($c:expr, $k:ident) => { match &mut s { From::A(a) => a.int(&mut k.$k), From::B(b) => $c.as_ref()?.get(b)? } } }
        let texts = if huff { Some([6, 8, 11, 15, 15, 15, 15, 1].map(|n| Rc::new(Codes::known(n)))) } else { None };
        let left = &mut self.left;
        let mut h = 0i64;
        while all.len() < ins + news {
            h = h.checked_add(num!(dh, dh)?)?;
            let hu = usize::try_from(h).ok()?;
            let (mut w, mut widths) = (0i64, vec![]);
            while let Some(d) = num!(dw, dw) {
                if all.len() + widths.len() >= ins + news { return None; }
                w = w.checked_add(d)?;
                let wu = usize::try_from(w).ok()?;
                if huff && !agg { widths.push(wu); continue; }
                let g = if !agg { let From::A(a) = &mut s else { return None }; generic(a, &mut k.gb, wu, hu, t, false, &at, None, left)? } else {
                    let n = num!(inst, agg)?;
                    if n != 1 {
                        let x = Text { w: wu, h: hu, n: usize::try_from(n).ok()?, strips: 0, corner: 1, across: false, how: 0, paper: 0, ds: 0, refine: true, rt, rat, codes: texts.as_ref(), ids: None, len };
                        x.draw(&mut s, &mut k, &all, left)?
                    } else {
                        let id = match &mut s { From::A(a) => a.id(&mut k.id, len), From::B(b) => b.get(len)? as usize };
                        let x = texts.as_ref().map(|t| t[3].clone());
                        let by = (num!(x, rdx)?, num!(x, rdy)?);
                        if by.0.abs().max(by.1.abs()) > 1 << 32 { return None; }
                        let like = all.get(id)?.clone();
                        match &mut s {
                            From::A(a) => refine(a, &mut k.gr, wu, hu, rt, &like, by, false, &rat, left)?,
                            From::B(b) => { let n = texts.as_ref()?[7].get(b)??; b.align(); let at = b.at >> 3; let d = b.d.get(at..at.checked_add(usize::try_from(n).ok()?)?)?; b.at += d.len() * 8; refine(&mut Arith::new(d), &mut k.gr, wu, hu, rt, &like, by, false, &rat, left)? }
                        }
                    }
                };
                all.push(Rc::new(g));
            }
            if let (From::B(b), false) = (&mut s, agg) {
                // all of the same height in one picture
                let sum = widths.iter().try_fold(0usize, |a, w| a.checked_add(*w))?;
                let n = usize::try_from(size.as_ref()?.get(b)??).ok()?;
                b.align();
                let at = b.at >> 3;
                let m = if n == 0 { let n = sum.div_ceil(8).checked_mul(hu)?; let d = b.d.get(at..at.checked_add(n)?)?; b.at += n * 8; Map::bits(d, sum, hu, left)? } else { let d = b.d.get(at..at.checked_add(n)?)?; b.at += n * 8; fax(d, sum, hu, left)?.0 };
                let mut x = 0;
                for w in widths { all.push(Rc::new(m.part(x, w))); x += w; }
            }
        }
        // which ones are for others: they take turns with those that are not
        let (mut o, mut i, mut on) = (vec![], 0usize, false);
        let one = huff.then(|| Rc::new(Codes::known(1)));
        let mut turns = 0;
        while i < all.len() { let n = usize::try_from(num!(one, ex)?).ok()?; let e = i.checked_add(n).filter(|e| *e <= all.len())?; if on { o.extend_from_slice(&all[i..e]); } i = e; on = !on; turns += 1; if turns > 2 * all.len() + 2 { return None; } }
        Some(Part::Letters(o, (f & 512 != 0).then(|| Box::new((Mind { gb: k.gb, gr: k.gr, ..Default::default() }, f & 0x1c00)))))
    }
    fn codes(&self, of: &[u32]) -> Vec<Rc<Codes>> { of.iter().filter_map(|i| if let Some(Part::Codes(c)) = self.parts.get(i) { Some(c.clone()) } else { None }).collect() }
    fn text(&mut self, r: &mut Read, a: &Area, of: &[u32]) -> Option<Map> {
        let f = r.u16()?;
        let (huff, refine, rt) = (f & 1 != 0, f & 2 != 0, (f >> 15) as u8);
        let hf = if huff { r.u16()? } else { 0 };
        let rat = if refine && rt == 0 { [r.spot()?, r.spot()?] } else { [(0, 0); 2] };
        let n = r.u32()? as usize;
        let all: Vec<Rc<Map>> = of.iter().filter_map(|i| if let Some(Part::Letters(l, _)) = self.parts.get(i) { Some(l) } else { None }).flatten().cloned().collect();
        let own = self.codes(of);
        let mut own = own.iter();
        let mut codes = None;
        let mut b = Bits { d: r.rest(), at: 0 };
        let mut ids = None;
        if huff {
            let mut p = |l: [usize; 4], at: u16| pick(&mut own, l[(hf >> at & 3) as usize]);
            codes = Some([p([6, 7, 7, 0], 0)?, p([8, 9, 10, 0], 2)?, p([11, 12, 13, 0], 4)?, p([14, 15, 15, 0], 6)?, p([14, 15, 15, 0], 8)?, p([14, 15, 15, 0], 10)?, p([14, 15, 15, 0], 12)?, p([1, 0, 0, 0], 14)?]);
            // how long the code for each letter is, itself in a code
            let mut l = vec![];
            for i in 0..35 { l.push((i, b.get(4)? as u8, 0, 0)); }
            let c = Codes::new(l);
            let mut l: Vec<Line> = vec![];
            while l.len() < all.len() {
                let (v, n) = match c.get(&mut b)?? { 32 => (l.last()?.1, b.get(2)? + 3), 33 => (0, b.get(3)? + 3), 34 => (0, b.get(7)? + 11), v => (v as u8, 1) };
                for _ in 0..n { l.push((l.len() as i64, v, 0, 0)); }
            }
            b.align();
            ids = Some(Codes::new(l));
        }
        let ds = (f >> 10 & 31) as i64;
        let x = Text { w: a.w, h: a.h, n, strips: (f >> 2 & 3) as u32, corner: (f >> 4 & 3) as u8, across: f & 64 != 0, how: (f >> 7 & 3) as u8, paper: (f >> 9 & 1) as u8, ds: if ds > 15 { ds - 32 } else { ds }, refine, rt, rat, codes: codes.as_ref(), ids: ids.as_ref(), len: log2(all.len()) };
        x.draw(&mut if huff { From::B(b) } else { From::A(Arith::new(r.rest())) }, &mut Mind::default(), &all, &mut self.left)
    }
    fn patterns(&mut self, d: &[u8]) -> Option<Part> {
        let mut r = Read { d, at: 0 };
        let (f, w, h, n) = (r.u8()?, r.u8()? as usize, r.u8()? as usize, r.u32()? as usize + 1);
        let all = w.checked_mul(n)?;
        let m = if f & 1 != 0 { fax(r.rest(), all, h, &mut self.left)?.0 } else { generic(&mut Arith::new(r.rest()), &mut vec![], all, h, f >> 1 & 3, false, &[((w as i64).wrapping_neg() as i8, 0), (-3, -1), (2, -2), (-2, -2)], None, &mut self.left)? };
        if w == 0 { return None; }
        Some(Part::Patterns((0..n).map(|i| Rc::new(m.part(i * w, w))).collect()))
    }
    fn halftone(&mut self, r: &mut Read, a: &Area, of: &[u32]) -> Option<Map> {
        let f = r.u8()?;
        let (w, h, x, y, dx, dy) = (r.u32()? as usize, r.u32()? as usize, r.u32()? as i32 as i64, r.u32()? as i32 as i64, r.u16()? as i64, r.u16()? as i64);
        let l = of.iter().find_map(|i| if let Some(Part::Patterns(l)) = self.parts.get(i) { Some(l.clone()) } else { None })?;
        let t = f >> 1 & 3;
        let left = &mut self.left;
        let mut m = Map::new(a.w, a.h, f >> 7, left)?;
        let mut v = Map::new(w, h, 0, left)?;
        let mut g = vec![0u32; v.d.len()];
        let to = |i: usize| { let (n, m) = ((i % w) as i64, (i / w) as i64); (x + m * dy + n * dx >> 8, y + m * dx - n * dy >> 8) };
        let (pw, ph) = (l[0].w as i64, l[0].h as i64);
        let skip = if f & 8 != 0 { let mut s = Map::new(w, h, 0, left)?; for (i, o) in s.d.iter_mut().enumerate() { let (x, y) = to(i); *o = (x + pw <= 0 || x >= a.w as i64 || y + ph <= 0 || y >= a.h as i64) as u8; } Some(s) } else { None };
        // one bit of the numbers after the other, each one told by how it is different from the one before
        let (mut c, mut k, mut d) = (Arith::new(r.rest()), vec![], r.rest());
        for _ in 0..log2(l.len()) {
            let p = if f & 1 != 0 { let (m, n) = fax(d, w, h, left)?; d = &d[n.min(d.len())..]; m } else { generic(&mut c, &mut k, w, h, t, false, &[(if t < 2 { 3 } else { 2 }, -1), (-3, -1), (2, -2), (-2, -2)], skip.as_ref(), left)? };
            for ((g, v), p) in g.iter_mut().zip(&mut v.d).zip(&p.d) { *v ^= p; *g = *g << 1 | *v as u32; }
        }
        for (i, g) in g.iter().enumerate() { let (x, y) = to(i); *left = left.checked_sub((pw * ph) as usize / 8 + 1)?; m.put(&l[(*g as usize).min(l.len() - 1)], x, y, f >> 4 & 7); }
        Some(m)
    }
    /// A segment: its kind, whom it refers to
    fn segment(&mut self, id: u32, kind: u8, of: &[u32], d: &[u8]) -> Option<()> {
        let mut r = Read { d, at: 0 };
        match kind {
            0 => { let p = self.letters(d, of)?; self.parts.insert(id, p); }
            16 => { let p = self.patterns(d)?; self.parts.insert(id, p); }
            53 => { self.parts.insert(id, Part::Codes(Rc::new(Codes::own(d)?))); }
            48 => {
                let (w, h) = (r.u32()? as usize, r.u32()?);
                r.at += 8;
                self.paper = r.u8()? >> 2 & 1;
                // (nobody knew how long it would become: it grows)
                self.grows = h == u32::MAX;
                self.page = Map::new(w, if self.grows { 0 } else { h as usize }, self.paper, &mut self.left)?;
            }
            4 | 6 | 7 | 20 | 22 | 23 | 36 | 38 | 39 | 40 | 42 | 43 => {
                let a = area(&mut r)?;
                let m = match kind {
                    4..=7 => self.text(&mut r, &a, of)?, 20..=23 => self.halftone(&mut r, &a, of)?,
                    36..=39 => {
                        let f = r.u8()?;
                        if f & 1 != 0 { fax(r.rest(), a.w, a.h, &mut self.left)?.0 } else { let at = r.spots(f >> 1 & 3)?; generic(&mut Arith::new(r.rest()), &mut vec![], a.w, a.h, f >> 1 & 3, f & 8 != 0, &at, None, &mut self.left)? }
                    }
                    _ => {
                        let f = r.u8()?;
                        let at = if f & 1 == 0 { [r.spot()?, r.spot()?] } else { [(0, 0); 2] };
                        // of another picture, or of what is on the page already
                        let below = of.iter().find_map(|i| if let Some(Part::Region(m)) = self.parts.get(i) { Some(m) } else { None });
                        let (from, by) = below.map_or((&self.page, (-a.x, -a.y)), |m| (m, (0, 0)));
                        refine(&mut Arith::new(r.rest()), &mut vec![], a.w, a.h, f & 1, from, by, f & 2 != 0, &at, &mut self.left)?
                    }
                };
                if matches!(kind, 4 | 20 | 36 | 40) { self.parts.insert(id, Part::Region(m)); return Some(()); }
                let end = usize::try_from(a.y.saturating_add(a.h as i64)).unwrap_or(0);
                if self.grows && end > self.page.h { let more = (end - self.page.h).checked_mul(self.page.w).filter(|n| *n <= self.left)?; self.left -= more; self.page.d.resize(self.page.d.len() + more, self.paper); self.page.h = end; }
                self.page.put(&m, a.x, a.y, a.how);
            }
            _ => {}
        }
        Some(())
    }
    fn read(&mut self, d: &[u8]) -> Option<()> {
        let mut r = Read { d, at: 0 };
        // it should not begin like a file of its own, but some do
        if d.starts_with(b"\x97JB2\r\n\x1a\n") { r.at = 8; if r.u8()? & 2 == 0 { r.at += 4; } }
        while r.at < d.len() {
            let id = r.u32()?;
            let f = r.u8()?;
            let mut n = (r.u8()? >> 5) as usize;
            if n == 7 { r.at -= 1; n = (r.u32()? & 0x1fff_ffff) as usize; r.at += (n + 8) / 8; }
            if n > 1 << 16 { return None; }
            let mut of = vec![];
            for _ in 0..n { of.push(if id <= 256 { r.u8()? as u32 } else if id <= 65536 { r.u16()? as u32 } else { r.u32()? }); }
            r.at += if f & 64 != 0 { 4 } else { 1 };
            let mut len = r.u32()? as usize;
            let b = r.rest();
            let mut whole = vec![];
            if len == u32::MAX as usize {
                // its end has a mark, and behind that is how many lines it had
                let mark: &[u8] = if b.get(17)? & 1 != 0 { &[0, 0] } else { &[255, 0xac] };
                let e = b.get(18..)?.windows(2).position(|w| w == mark)? + 20;
                let lines = b.get(e..e + 4)?;
                whole = b[..e].to_vec();
                whole[4..8].copy_from_slice(lines);
                len = e + 4;
            }
            let b = &b[..len.min(b.len())];
            // one that is damaged is left out
            let _ = self.segment(id, f & 63, &of, if whole.is_empty() { b } else { &whole });
            r.at += len;
        }
        Some(())
    }
}
fn fax(d: &[u8], w: usize, h: usize, left: &mut usize) -> Option<(Map, usize)> { if w.checked_mul(h).is_none_or(|n| n > MOST) { return None; } let (b, n) = ccitt::four(d, w, h); Some((Map::bits(&b, w, h, left)?, n)) }
/// `all`: what several pictures have in common. A bit for each pixel, 0 is black, for a picture of `w` times `h`
pub fn decode(d: &[u8], all: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut a = All { parts: HashMap::new(), page: Map::default(), grows: false, paper: 0, left: MOST * 8 };
    a.read(all);
    a.read(d);
    let row = w.div_ceil(8);
    let mut o = vec![255u8; row * h];
    for (o, p) in o.chunks_exact_mut(row.max(1)).zip(a.page.d.chunks_exact(a.page.w.max(1))) { for (x, v) in p.iter().enumerate().take(w) { if *v != 0 { o[x >> 3] &= !(128 >> (x & 7)); } } }
    o
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pdf_jbig2_codes() {
        // every code is used, and none is the beginning of another one
        for n in 1..=15 { assert_eq!(Codes::known(n).l.iter().map(|l| 1u64 << (32 - l.0.1)).sum::<u64>(), 1 << 32, "table {n}"); }
        assert_eq!(Codes::known(2).get(&mut Bits { d: &[0b1110_1010], at: 0 }), Some(Some(8)));
    }
    /// The example of the standard (H.2)
    #[test]
    fn pdf_jbig2_arithmetic() {
        let d = [0x84, 0xc7, 0x3b, 0xfc, 0xe1, 0xa1, 0x43, 0x04, 0x02, 0x20, 0x00, 0x00, 0x41, 0x0d, 0xbb, 0x86, 0xf4, 0x31, 0x7f, 0xff, 0x88, 0xff, 0x37, 0x47, 0x1a, 0xdb, 0x6a, 0xdf, 0xff, 0xac];
        let want = [0x00u8, 0x02, 0x00, 0x51, 0x00, 0x00, 0x00, 0xc0, 0x03, 0x52, 0x87, 0x2a, 0xaa, 0xaa, 0xaa, 0xaa, 0x82, 0xc0, 0x20, 0x00, 0xfc, 0xd7, 0x9e, 0xf6, 0xbf, 0x7f, 0xed, 0x90, 0x4f, 0x46, 0xa3, 0xbf];
        let (mut a, mut k) = (Arith::new(&d), 0u8);
        assert_eq!(want.map(|_| (0..8).fold(0u8, |v, _| v << 1 | a.bit(&mut k))), want);
    }
}
