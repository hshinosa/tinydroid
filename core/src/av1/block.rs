//! Blocks: how each one is cut, what is said about it, and the samples that come out of that.
use super::cdf::{Cdfs, Sym, C};
use super::head::{back, Head, Seq};
use super::inter::{self, Half, Out, Place, Plane, Wedges, LINE};
use super::intra::{from_luma, intra, Around, Way};
use super::mv::Mv;
use super::post::Unit;
use super::tables::*;
use super::{tx, Sample};
use std::rc::Rc;

/// What others need to know of a block
#[derive(Clone, Copy)]
pub struct Mi {
    pub size: u8, /* 0..12: from the neighbours, 14..: from other pictures */ pub mode: u8, uv: u8, seg: u8, pub skip: bool, together: bool, pub inter: bool, /* made from its neighbours, or a copy from the same picture */ pub intra: bool, group: bool, mean: bool,
    /// 0: this picture, -1: none
    pub refs: [i8; 2], filter: [u8; 2], pub mv: [Mv; 2],
    /// how strong its edges are filtered: vertical ones, others, and the colours
    pub level: [u8; 4], /* how many colours it has, if there are only a few, and where they are */ colours: [u8; 2], at: u32,
}
const NOTHING: Mi = Mi { size: 0, mode: 0, uv: 0, seg: 0, skip: false, together: false, inter: false, intra: true, group: false, mean: false, refs: [-1; 2], filter: [0; 2], mv: [[0; 2]; 2], level: [0; 4], colours: [0; 2], at: 0 };
/// The one that is being decoded: place and size in 4x4 samples
pub struct Block {
    pub r: usize, pub c: usize, pub w4: usize, pub h4: usize, pub m: Mi, up: Option<Mi>, left: Option<Mi>, /* there are colours with it, and neighbours of them */ colour: bool, up2: bool, left2: bool,
    lossless: bool, delta: [i8; 2], alpha: [i32; 2], taps: Option<u8>, copy: bool, tx: u8,
    /// 1: neighbours go on into it, 2: bent
    motion: u8, bend: Option<([i32; 6], [i32; 4])>, mixed: Mixed,
    /// so far the brightness is there, for the colours
    luma: (usize, usize),
}
/// How two guesses become one. Mean, by distance, cut in two, by how much they differ, and with one from the neighbours
#[derive(Clone, Copy, PartialEq)]
enum Mixed { Mean, Far, Cut(bool, u8), Differ(bool), Side(u8), SideCut(u8, u8) }

/// A tile: a part of the picture that needs nothing of the others
pub struct Tile {
    pub s: Sym, pub c: Box<Cdfs>, /* its lines and columns */ pub rows: (usize, usize), pub cols: (usize, usize), pub at: (usize, usize),
    /// to the left: numbers of each plane, height of the transforms and if the segment was guessed
    left: [[u8; 32]; 3], tall: [u8; 32], guessed: [bool; 32],
    q: u8, more: bool, lf: [i8; 4], wiener: [[[i8; 3]; 2]; 3], guided: [[i8; 2]; 3],
    /// what is decoded already in this square, one more on each side
    done: [[u64; 34]; 3],
}
/// One of the other pictures: its planes and how much larger it is, 1 << 14: just as large
pub struct From<'a, S> { pub planes: [Plane<'a, S>; 3], pub scale: (i64, i64) }
pub struct In<'a, S> { pub d: &'a [u8], pub from: [Option<From<'a, S>>; 8] }

/// All that is needed for the blocks of one picture
pub struct Work {
    pub h: Rc<Head>, pub seq: Rc<Seq>, /* where the planes are, and how much room there is */ pub planes: [(usize, usize); 3], pub room: (usize, usize),
    pub grid: Vec<u32>, pub mi: Vec<Mi>, colours: Vec<[u16; 8]>, pub tx: [Vec<u8>; 2], pub seg: Vec<u8>, pub was: Option<Rc<Vec<u8>>>, pub cdef: Vec<i8>, pub units: [Vec<Unit>; 3],
    /// motion through each 8x8 samples and over how many pictures
    pub field: Vec<(Mv, i8)>,
    // above: as in the tile
    top: [Vec<u8>; 3], wide: Vec<u8>, guessed: Vec<bool>,
    quant: [[[i32; 2]; 3]; 8], quant_of: [i16; 8],
    pub scans: Rc<Scans>, pub wedges: Rc<Wedges>, x: Box<Room>, g: Option<Box<Guess>>,
}
/// Room for the work on one block
struct Room { co: [i32; 1024], levels: [u16; 38 * 36], types: [u8; 32 * 32], leaves: Vec<(u8, u8, u8)>, tx: tx::Room, map: [Vec<u8>; 2], pal: [[u16; 8]; 3] }
struct Guess { inter: inter::Room, a: Box<Half>, b: Box<Half>, mask: Vec<u8>, wide: Vec<u16> }
impl Default for Room { fn default() -> Room { Room { co: [0; 1024], levels: [0; 38 * 36], types: [0; 32 * 32], leaves: vec![], tx: tx::Room::default(), map: [vec![0; 64 * 64], vec![0; 64 * 64]], pal: [[0; 8]; 3] } } }
impl Default for Guess { fn default() -> Guess { Guess { inter: inter::Room::default(), a: Box::new([0; LINE * LINE]), b: Box::new([0; LINE * LINE]), mask: vec![0; LINE * LINE], wide: vec![0; (LINE + 8) * (LINE + 8)] } } }

/// The order of the numbers: along the diagonals, for each size up to 32x32. They lie in columns.
pub struct Scans([Vec<u16>; 16]);
impl Scans {
    pub fn new() -> Scans {
        Scans(std::array::from_fn(|i| {
            let (w, h) = (4usize << (i & 3), 4usize << (i >> 2));
            let mut o = Vec::with_capacity(w * h);
            for d in 0..w + h - 1 {
                let l = (0..h).filter(|r| *r <= d && d - r < w).map(|r| ((d - r) * h + r) as u16);
                if w > h || w == h && d & 1 == 0 { o.extend(l.rev()); } else { o.extend(l); }
            }
            o
        }))
    }
}
/// The matrix that makes the quantizer coarser for what one hardly sees
fn weight(level: u8, colour: bool, w: usize, h: usize, r: usize, c: usize) -> i32 {
    let m = &DATA[(level as usize * 2 + colour as usize) * 1040..];
    let of = |full: usize, n: usize, i: usize| { let k = full / n; k * i + (k + 1) / 2 - 1 };
    (match w.cmp(&h) {
        std::cmp::Ordering::Equal => { let (a, b) = (of(32, h, r), of(32, w, c)); let (a, b) = (a.max(b), a.min(b)); m[a * (a + 1) / 2 + b] }
        std::cmp::Ordering::Greater => m[528 + of(16, h, r) * 32 + of(32, w, c)],
        _ => m[528 + of(16, w, c) * 32 + of(32, h, r)],
    }) as i32
}
fn log(n: usize) -> usize { n.trailing_zeros() as usize }

impl Tile {
    pub fn new(s: Sym, c: Box<Cdfs>, rows: (usize, usize), cols: (usize, usize), q: u8) -> Tile {
        Tile { s, c, rows, cols, at: (rows.0, cols.0), left: [[0; 32]; 3], tall: [0; 32], guessed: [false; 32], q, more: false, lf: [0; 4], wiener: [[[3, -7, 15]; 2]; 3], guided: [[-32, 31]; 3], done: [[0; 34]; 3] }
    }
}
/// One of the pairs of chances: which of two counts is larger
fn cmp(a: usize, b: usize) -> usize { match a.cmp(&b) { std::cmp::Ordering::Less => 0, std::cmp::Ordering::Equal => 1, _ => 2 } }

impl Work {
    pub fn new(h: Rc<Head>, seq: Rc<Seq>, planes: [(usize, usize); 3], room: (usize, usize), scans: Rc<Scans>, wedges: Rc<Wedges>) -> Work {
        let (cols, rows) = (h.cols, h.rows);
        let units = std::array::from_fn(|p| {
            if h.lr[p] == 0 { return vec![]; }
            let s = (p > 0) as usize;
            vec![Unit::None; units(1 << h.lrsize[p], h.upw + s >> s) * units(1 << h.lrsize[p], h.h + s >> s)]
        });
        Work { grid: vec![0; cols * rows], mi: vec![NOTHING], colours: vec![], tx: [vec![0; cols * rows], if seq.mono { vec![] } else { vec![0; cols * rows / 4] }], seg: vec![0; cols * rows], was: None, cdef: vec![-1; cols.div_ceil(16) * rows.div_ceil(16)], units, field: vec![],
            top: std::array::from_fn(|_| vec![0; cols + 32]), wide: vec![0; cols + 32], guessed: vec![false; cols + 32], quant: [[[0; 2]; 3]; 8], quant_of: [-1; 8], x: Box::default(), g: None, h, seq, planes, room, scans, wedges }
    }
    pub fn at(&self, r: usize, c: usize) -> &Mi { &self.mi[self.grid[r * self.h.cols + c] as usize] }
    /// A tile begins.
    pub fn begin(&mut self, t: &Tile) { for p in 0..3 { let s = (p > 0) as usize; self.top[p][t.cols.0 >> s..t.cols.1 >> s].fill(0); } self.guessed[t.cols.0..t.cols.1].fill(false); }
    /// One square of 64x64 or 128x128 samples. None if it is damaged.
    pub fn square<S: Sample>(&mut self, i: &In<S>, px: &mut [S], t: &mut Tile) -> Option<()> {
        let n = if self.seq.big { 32 } else { 16 };
        let (r, c) = t.at;
        if c == t.cols.0 { t.left = [[0; 32]; 3]; t.guessed = [false; 32]; }
        t.more = self.h.delta.is_some();
        for p in 0..if self.seq.mono { 1 } else { 3 } {
            let s = (p > 0) as usize;
            let (right, down) = (t.cols.1 - c >> s, t.rows.1 - r >> s);
            t.done[p] = [0; 34];
            t.done[p][0] = (1u64 << (right.min((n >> s) + 1) + 1)) - 1;
            for y in 0..down.min(n >> s) { t.done[p][y + 1] = 1; }
        }
        self.units(i.d, t, r, c, n);
        self.part(i, px, t, r, c, if self.seq.big { 15 } else { 12 })?;
        t.at.1 += n;
        if t.at.1 >= t.cols.1 { t.at = (r + n, t.cols.0); }
        Some(())
    }
    fn part<S: Sample>(&mut self, i: &In<S>, px: &mut [S], t: &mut Tile, r: usize, c: usize, size: u8) -> Option<()> {
        let (rows, cols) = (self.h.rows, self.h.cols);
        if r >= rows || c >= cols { return Some(()); }
        let n = W4[size as usize] as usize;
        let (half, quarter) = (n >> 1, n >> 2);
        let (down, right) = (r + half < rows, c + half < cols);
        let ctx = (c > t.cols.0 && (H4[self.at(r, c.wrapping_sub(1)).size as usize] as usize) < n) as usize * 2 + (r > t.rows.0 && (W4[self.at(r.wrapping_sub(1), c).size as usize] as usize) < n) as usize;
        let p = if size < 3 { 0 } else if down && right {
            let (s, m) = (&mut t.s, &mut t.c.m);
            match n { 2 => s.sym(i.d, &mut m.part8[ctx]), 4 => s.sym(i.d, &mut m.part16[ctx]), 8 => s.sym(i.d, &mut m.part32[ctx]), 16 => s.sym(i.d, &mut m.part64[ctx]), _ => s.sym(i.d, &mut m.part128[ctx]) }
        } else if down || right {
            // how likely it is that it is split, or cut in the way that the border does not allow
            let m = &t.c.m;
            let of = |k: usize| -> u32 { fn one<const N: usize>(c: &C<N>, k: usize) -> u32 { if k >= N { return 0; } (if k == 0 { 32768 } else { c.0[k - 1] as u32 }) - if k + 1 >= N { 0 } else { c.0[k] as u32 } } match n { 2 => one(&m.part8[ctx], k), 4 => one(&m.part16[ctx], k), 8 => one(&m.part32[ctx], k), 16 => one(&m.part64[ctx], k), _ => one(&m.part128[ctx], k) } };
            let sum: u32 = if right { [2, 3, 4, 6, 7, 9] } else { [1, 3, 4, 5, 6, 8] }.into_iter().map(of).sum();
            if t.s.odds(i.d, sum.min(32767) as u16) { 3 } else if right { 1 } else { 2 }
        } else { 3 };
        let (sub, split) = (PARTS[p][size as usize], PARTS[3][size as usize]);
        // the colours of such a block cannot be halved
        if sub > 21 { return None; }
        let mut b = |r: usize, c: usize, size: u8| self.block(i, px, t, r, c, size);
        match p {
            0 => b(r, c, sub)?,
            1 => { b(r, c, sub)?; if down { b(r + half, c, sub)?; } }
            2 => { b(r, c, sub)?; if right { b(r, c + half, sub)?; } }
            3 => for (y, x) in [(0, 0), (0, half), (half, 0), (half, half)] { self.part(i, px, t, r + y, c + x, sub)?; },
            4 => { b(r, c, split)?; b(r, c + half, split)?; b(r + half, c, sub)?; }
            5 => { b(r, c, sub)?; b(r + half, c, split)?; b(r + half, c + half, split)?; }
            6 => { b(r, c, split)?; b(r + half, c, split)?; b(r, c + half, sub)?; }
            7 => { b(r, c, sub)?; b(r, c + half, split)?; b(r + half, c + half, split)?; }
            8 => for k in 0..4 { if r + quarter * k < rows { b(r + quarter * k, c, sub)?; } },
            _ => for k in 0..4 { if c + quarter * k < cols { b(r, c + quarter * k, sub)?; } },
        }
        Some(())
    }
    fn block<S: Sample>(&mut self, i: &In<S>, px: &mut [S], t: &mut Tile, r: usize, c: usize, size: u8) -> Option<()> {
        let (w4, h4) = (W4[size as usize] as usize, H4[size as usize] as usize);
        let colour = !self.seq.mono && !(h4 == 1 && r & 1 == 0) && !(w4 == 1 && c & 1 == 0);
        let (up, left) = (r > t.rows.0, c > t.cols.0);
        let mut b = Block {
            r, c, w4, h4, colour, m: Mi { size, ..NOTHING }, up: if up { Some(*self.at(r - 1, c)) } else { None }, left: if left { Some(*self.at(r, c - 1)) } else { None },
            up2: colour && if h4 == 1 { r >= t.rows.0 + 2 } else { up }, left2: colour && if w4 == 1 { c >= t.cols.0 + 2 } else { left },
            lossless: false, delta: [0; 2], alpha: [0; 2], taps: None, copy: false, tx: 0, motion: 0, bend: None, mixed: Mixed::Mean, luma: (0, 0),
        };
        if self.h.intra { self.key_info(i.d, t, &mut b)?; } else { self.info(i.d, t, &mut b)?; }
        if b.m.mv.iter().flatten().any(|v| v.unsigned_abs() >= 1 << 14) { return None; }
        if b.m.colours != [0; 2] { self.tokens(i.d, t, &b); b.m.at = self.colours.len() as u32; let pal = [self.x.pal[0], self.x.pal[1]]; self.colours.extend(pal); }
        self.sizes(i.d, t, &mut b);
        if b.m.skip {
            for p in 0..if colour { 3 } else { 1 } {
                let s = (p > 0) as usize;
                self.top[p][c >> s..c + w4 >> s].fill(0);
                t.left[p][(r & 31) >> s..(r & 31) + h4 >> s].fill(0);
            }
        }
        b.m.intra = b.m.refs[0] <= 0;
        b.m.level = self.levels(t, &b.m);
        let n = self.mi.len() as u32;
        self.mi.push(b.m);
        let cols = self.h.cols;
        let (ew, eh) = (w4.min(cols - c), h4.min(self.h.rows - r));
        for y in r..r + eh { self.grid[y * cols + c..][..ew].fill(n); if b.m.seg > 0 { self.seg[y * cols + c..][..ew].fill(b.m.seg); } }
        if b.m.inter { self.guess(i, px, t, &mut b)?; }
        self.residual(i, px, t, &mut b);
        Some(())
    }
    /// How strong the edges are filtered
    fn levels(&self, t: &Tile, m: &Mi) -> [u8; 4] {
        let l = &self.h.lf;
        std::array::from_fn(|i| {
            let k = if self.h.dlf.map_or(false, |d| d.1) { i } else { 0 };
            let mut v = if self.h.dlf.is_some() { (l.level[i] as i32 + t.lf[k] as i32).clamp(0, 63) } else { l.level[i] as i32 };
            if let Some(d) = self.h.seg.of(m.seg, 1 + i) { v = (v + d as i32).clamp(0, 63); }
            if l.on {
                let n = v >> 5;
                v += (l.refs[m.refs[0].max(0) as usize & 7] as i32) << n;
                if m.refs[0] > 0 { v += (l.modes[(m.mode >= 14 && m.mode != 16 && m.mode != 24) as usize] as i32) << n; }
                v = v.clamp(0, 63);
            }
            v as u8
        })
    }

    // What is said about a block
    fn key_info(&mut self, d: &[u8], t: &mut Tile, b: &mut Block) -> Option<()> {
        if self.h.seg.on && self.h.seg.first { self.segment(d, t, b)?; }
        self.skip(d, t, b);
        if self.h.seg.on && !self.h.seg.first { self.segment(d, t, b)?; }
        b.lossless = self.h.lossless[b.m.seg as usize & 7];
        self.deltas(d, t, b);
        b.m.refs = [0, -1];
        if self.h.copy && t.s.bit(d, &mut t.c.m.copy) {
            b.copy = true;
            b.m.inter = true;
            b.m.filter = [3; 2];
            b.m.mean = true;
            let s = self.stack(t, b);
            let mut v = s.mv[0][0];
            if v == [0; 2] { v = s.mv[1][0]; }
            if v == [0; 2] { let n = if self.seq.big { 32 } else { 16 }; v = if (b.r as isize) - (n as isize) < t.rows.0 as isize { [0, -((n * 4 + 256) as i16 * 8)] } else { [-((n * 32) as i16), 0] }; }
            b.m.mv[0] = self.motion(d, t, v, 1);
            return self.allowed(t, b);
        }
        const CTX: [u8; 13] = [0, 1, 2, 3, 4, 4, 4, 4, 3, 0, 1, 2, 0];
        let of = |m: &Option<Mi>| m.map_or(0, |m| CTX[m.mode as usize % 13] as usize);
        b.m.mode = t.s.sym(d, &mut t.c.m.kf[of(&b.up)][of(&b.left)]) as u8;
        self.intra_info(d, t, b);
        Some(())
    }
    /// A copy within the picture may only take what is there, and not what was made just now.
    fn allowed(&self, t: &Tile, b: &Block) -> Option<()> {
        let v = b.m.mv[0].map(|v| v as i32);
        if v[0] & 7 != 0 || v[1] & 7 != 0 { return None; }
        let (mut top, mut left) = (b.r as i32 * 4 + (v[0] >> 3), b.c as i32 * 4 + (v[1] >> 3));
        let (down, right) = (top + b.h4 as i32 * 4, left + b.w4 as i32 * 4);
        if b.colour { if b.w4 == 1 { left -= 4; } if b.h4 == 1 { top -= 4; } }
        let edge = |v: usize| v as i32 * 4;
        if top < edge(t.rows.0) || left < edge(t.cols.0) || down > edge(t.rows.1) || right > edge(t.cols.1) { return None; }
        let big = self.seq.big as i32;
        let sq = 64 << big;
        let (r, c, sr, sc) = (b.r as i32 * 4 / sq, b.c as i32 * 4 >> 6, (down - 1) / sq, right - 1 >> 6);
        let all = ((t.cols.1 - t.cols.0) as i32 - 1 >> 4) + 1;
        if sr * all + sc >= r * all + c - 4 || sr > r || sc >= c - 4 + (5 + big) * (r - sr) { return None; }
        Some(())
    }
    fn intra_info(&mut self, d: &[u8], t: &mut Tile, b: &mut Block) {
        let big = b.m.size >= 3;
        let (s, m) = (&mut t.s, &mut t.c.m);
        if big && (1..=8).contains(&b.m.mode) { b.delta[0] = s.sym(d, &mut m.angle[b.m.mode as usize - 1]) as i8 - 3; }
        if b.colour {
            let y = b.m.mode as usize % 13;
            let cfl = if b.lossless { HALF[b.m.size as usize] == 0 } else { b.w4.max(b.h4) <= 8 };
            b.m.uv = if cfl { s.sym(d, &mut m.uvcfl[y]) } else { s.sym(d, &mut m.uv[y]) } as u8;
            if b.m.uv == 13 {
                let k = s.sym(d, &mut m.cflsign) + 1;
                let (u, v) = (k / 3, k % 3);
                if u > 0 { let a = 1 + s.sym(d, &mut m.cfl[(u - 1) * 3 + v]) as i32; b.alpha[0] = if u == 1 { -a } else { a }; }
                if v > 0 { let a = 1 + s.sym(d, &mut m.cfl[(v - 1) * 3 + u]) as i32; b.alpha[1] = if v == 1 { -a } else { a }; }
            }
            if big && (1..=8).contains(&b.m.uv) { b.delta[1] = s.sym(d, &mut m.angle[b.m.uv as usize - 1]) as i8 - 3; }
        }
        if big && b.w4.max(b.h4) <= 16 && self.h.screen { self.palette(d, t, b); }
        if self.seq.fi && b.m.mode == 0 && b.m.colours[0] == 0 && b.w4.max(b.h4) <= 8 && t.s.bit(d, &mut t.c.m.fi[b.m.size as usize]) { b.taps = Some(t.s.sym(d, &mut t.c.m.fimode) as u8); }
    }
    /// A few colours that the block is made of
    fn palette(&mut self, d: &[u8], t: &mut Tile, b: &mut Block) {
        let k = log(b.w4) + log(b.h4) - 2;
        let bits = self.seq.bits;
        let top = (1i32 << bits) - 1;
        for p in 0..2 {
            let of = |m: &Option<Mi>| m.map_or(0, |m| m.colours[p] as usize);
            if p == 0 {
                if b.m.mode != 0 || !t.s.bit(d, &mut t.c.m.paly[k][(of(&b.up) > 0) as usize + (of(&b.left) > 0) as usize]) { continue; }
                b.m.colours[0] = t.s.sym(d, &mut t.c.m.ysize[k]) as u8 + 2;
            } else {
                if !b.colour || b.m.uv != 0 || !t.s.bit(d, &mut t.c.m.paluv[(b.m.colours[0] > 0) as usize]) { continue; }
                b.m.colours[1] = t.s.sym(d, &mut t.c.m.uvsize[k]) as u8 + 2;
            }
            let n = b.m.colours[p] as usize;
            // those of the neighbours, in order, may be used again
            let mut near = [0u16; 16];
            let mut have = 0;
            for (m, on) in [(&b.up, b.r & 15 != 0), (&b.left, true)] { if let (Some(m), true) = (m, on) { let k = m.colours[p] as usize; if k > 0 { near[have..have + k].copy_from_slice(&self.colours[m.at as usize + p][..k]); have += k; } } }
            near[..have].sort_unstable();
            let (mut v, mut i) = ([0u16; 8], 0);
            for j in 0..have { if i < n && (j == 0 || near[j] != near[j - 1]) && t.s.half(d) { v[i] = near[j]; i += 1; } }
            if i < n { v[i] = t.s.num(d, bits) as u16; i += 1; }
            if i < n {
                let mut few = bits - 3 + t.s.num(d, 2);
                while i < n {
                    let more = t.s.num(d, few) as i32 + (p == 0) as i32;
                    let c = (v[i - 1] as i32 + more).min(top);
                    v[i] = c as u16;
                    let range = (1 << bits) - c - (p == 0) as i32;
                    few = few.min(if range < 2 { 0 } else { 32 - (range as u32 - 1).leading_zeros() });
                    i += 1;
                }
            }
            v[..n].sort_unstable();
            self.x.pal[p] = v;
            if p == 0 { continue; }
            let v = &mut self.x.pal[2];
            if t.s.half(d) {
                let few = bits - 4 + t.s.num(d, 2);
                v[0] = t.s.num(d, bits) as u16;
                for i in 1..n { let mut e = t.s.num(d, few) as i32; if e > 0 && t.s.half(d) { e = -e; } v[i] = (v[i - 1] as i32 + e & top) as u16; }
            } else { for v in &mut v[..n] { *v = t.s.num(d, bits) as u16; } }
        }
    }
    /// Which of them each sample has
    fn tokens(&mut self, d: &[u8], t: &mut Tile, b: &Block) {
        for p in 0..2 {
            let n = b.m.colours[p] as usize;
            if n == 0 { continue; }
            let (mut w, mut h) = (b.w4 * 4 >> p, b.h4 * 4 >> p);
            let (mut iw, mut ih) = (w.min((self.h.cols - b.c) * 4 >> p), h.min((self.h.rows - b.r) * 4 >> p));
            if w < 4 { w += 2; iw += 2; }
            if h < 4 { h += 2; ih += 2; }
            let m = &mut self.x.map[p];
            m[0] = t.s.even(d, n as u32) as u8;
            for i in 1..iw + ih - 1 { for x in (i.saturating_sub(ih - 1)..=i.min(iw - 1)).rev() {
                let at = (i - x) * 64 + x;
                let (mut score, mut order) = ([0u8; 8], [0u8, 1, 2, 3, 4, 5, 6, 7]);
                if x > 0 { score[m[at - 1] as usize & 7] += 2; }
                if x > 0 && i > x { score[m[at - 65] as usize & 7] += 1; }
                if i > x { score[m[at - 64] as usize & 7] += 2; }
                for i in 0..3.min(n) {
                    let mut best = i;
                    for j in i + 1..n { if score[j] > score[best] { best = j; } }
                    score[i..=best].rotate_right(1);
                    order[i..=best].rotate_right(1);
                }
                let k = PAL_CTX[(score[0] + 2 * score[1] + 2 * score[2]) as usize % 9] as usize;
                let (s, c) = (&mut t.s, &mut t.c.m);
                m[at] = order[match n { 2 => s.sym(d, &mut c.col2[p][k]), 3 => s.sym(d, &mut c.col3[p][k]), 4 => s.sym(d, &mut c.col4[p][k]), 5 => s.sym(d, &mut c.col5[p][k]), 6 => s.sym(d, &mut c.col6[p][k]), 7 => s.sym(d, &mut c.col7[p][k]), _ => s.sym(d, &mut c.col8[p][k]) }];
            } }
            for y in 0..ih { let v = m[y * 64 + iw - 1]; m[y * 64 + iw..y * 64 + w].fill(v); }
            for y in ih..h { m.copy_within((ih - 1) * 64..(ih - 1) * 64 + w, y * 64); }
        }
    }
    fn segment(&mut self, d: &[u8], t: &mut Tile, b: &mut Block) -> Option<()> {
        let cols = self.h.cols;
        let of = |r: usize, c: usize| self.seg[r * cols + c] as i32;
        let (up, left) = (if b.up.is_some() { of(b.r - 1, b.c) } else { -1 }, if b.left.is_some() { of(b.r, b.c - 1) } else { -1 });
        let corner = if up >= 0 && left >= 0 { of(b.r - 1, b.c - 1) } else { -1 };
        let guess = if up < 0 { left.max(0) } else if left < 0 { up } else if corner == up { up } else { left };
        if b.m.skip { b.m.seg = guess as u8; return Some(()); }
        let k = if corner < 0 { 0 } else if corner == up && corner == left { 2 } else { (corner == up || corner == left || up == left) as usize };
        let v = t.s.sym(d, &mut t.c.m.seg[k]) as i32;
        let max = self.h.seg.last as i32 + 1;
        let near = |v: i32| if v & 1 != 0 { guess + (v + 1 >> 1) } else { guess - (v >> 1) };
        let v = if guess == 0 { v } else if guess >= max - 1 { max - v - 1 } else if 2 * guess < max { if v <= 2 * guess { near(v) } else { v } } else if v <= 2 * (max - guess - 1) { near(v) } else { max - (v + 1) };
        b.m.seg = v.clamp(0, max - 1) as u8;
        Some(())
    }
    /// The same between pictures: it can be that of the last one.
    fn segment2(&mut self, d: &[u8], t: &mut Tile, b: &mut Block, first: bool) -> Option<()> {
        if !self.h.seg.on { return Some(()); }
        let old = || self.was.as_ref().map_or(0, |w| (b.r..self.h.rows.min(b.r + b.h4)).flat_map(|r| &w[r * self.h.cols + b.c..][..b.w4.min(self.h.cols - b.c)]).min().copied().unwrap_or(0));
        if !self.h.seg.map { b.m.seg = old(); return Some(()); }
        if first && !self.h.seg.first { return Some(()); }
        let mut said = false;
        if !first && b.m.skip { self.segment(d, t, b)?; } else if self.h.seg.guess {
            said = t.s.bit(d, &mut t.c.m.segpred[t.guessed[b.r & 31] as usize + self.guessed[b.c] as usize]);
            if said { b.m.seg = old(); } else { self.segment(d, t, b)?; }
        } else { return self.segment(d, t, b); }
        self.guessed[b.c..b.c + b.w4].fill(said);
        t.guessed[b.r & 31..(b.r & 31) + b.h4].fill(said);
        Some(())
    }
    fn skip(&self, d: &[u8], t: &mut Tile, b: &mut Block) {
        let of = |m: &Option<Mi>| m.map_or(0, |m| m.skip as usize);
        b.m.skip = self.h.seg.first && self.h.seg.of(b.m.seg, 6).is_some() || t.s.bit(d, &mut t.c.m.skip[of(&b.up) + of(&b.left)]);
    }
    /// What changes from here on: which filter against ringing, the quantizer and the filter of the edges
    fn deltas(&mut self, d: &[u8], t: &mut Tile, b: &Block) {
        if !b.m.skip && !self.h.cdef.is_empty() {
            let n = self.h.cols.div_ceil(16);
            let (r, c) = (b.r >> 4, b.c >> 4);
            if self.cdef[r * n + c] < 0 {
                let v = t.s.num(d, log(self.h.cdef.len()) as u32) as i8;
                for r in r..(r + b.h4.div_ceil(16)).min(self.h.rows.div_ceil(16)) { for c in c..(c + b.w4.div_ceil(16)).min(n) { self.cdef[r * n + c] = v; } }
            }
        }
        let more = std::mem::replace(&mut t.more, false);
        if !more || b.m.skip && b.m.size == if self.seq.big { 15 } else { 12 } { return; }
        let read = |s: &mut Sym, c: &mut C<4>| { let mut v = s.sym(d, c) as i32; if v == 3 { let n = s.num(d, 3) + 1; v = s.num(d, n) as i32 + (1 << n) + 1; } if v > 0 && s.half(d) { -v } else { v } };
        if let Some(k) = self.h.delta { let v = read(&mut t.s, &mut t.c.m.dq); if v != 0 { t.q = (t.q as i32 + (v << k)).clamp(1, 255) as u8; } }
        if let Some((k, many)) = self.h.dlf {
            for i in 0..if !many { 1 } else if self.seq.mono { 2 } else { 4 } {
                let v = read(&mut t.s, if many { &mut t.c.m.dlfm[i] } else { &mut t.c.m.dlf });
                t.lf[i] = (t.lf[i] as i32 + (v << k)).clamp(-63, 63) as i8;
            }
        }
    }
    /// The same as `key_info` between pictures
    fn info(&mut self, d: &[u8], t: &mut Tile, b: &mut Block) -> Option<()> {
        self.segment2(d, t, b, true)?;
        let seg = |s: &Work, b: &Block, k: usize| s.h.seg.of(b.m.seg, k);
        if self.h.skip.is_some() && b.w4.min(b.h4) >= 2 && (5..8).all(|k| seg(self, b, k).is_none()) {
            let of = |m: &Option<Mi>| m.map_or(0, |m| m.together as usize);
            b.m.together = t.s.bit(d, &mut t.c.m.skipmode[of(&b.up) + of(&b.left)]);
        }
        if b.m.together { b.m.skip = true; } else { self.skip(d, t, b); }
        if !self.h.seg.first { self.segment2(d, t, b, false)?; }
        b.lossless = self.h.lossless[b.m.seg as usize & 7];
        self.deltas(d, t, b);
        let intra = |m: &Option<Mi>| m.map_or(false, |m| m.refs[0] <= 0);
        let (a, l) = (intra(&b.up), intra(&b.left));
        b.m.inter = b.m.together || if let Some(r) = seg(self, b, 5) { r != 0 } else if seg(self, b, 7).is_some() { true } else {
            let k = match (b.up.is_some(), b.left.is_some()) { (true, true) => if a && l { 3 } else { (a || l) as usize }, (false, false) => 0, _ => 2 * (a || l) as usize };
            t.s.bit(d, &mut t.c.m.inter[k])
        };
        if !b.m.inter {
            b.m.refs = [0, -1];
            b.m.mode = t.s.sym(d, &mut t.c.m.ymode[GROUP[b.m.size as usize] as usize]) as u8;
            self.intra_info(d, t, b);
            return Some(());
        }
        self.refs(d, t, b);
        let both = b.m.refs[1] > 0;
        let s = self.stack(t, b);
        let m = &mut t.c.m;
        b.m.mode = if b.m.together { 18 } else if seg(self, b, 6).is_some() || seg(self, b, 7).is_some() { 16 } else if both {
            const MAP: [[u8; 5]; 3] = [[0, 1, 1, 1, 1], [1, 2, 3, 4, 4], [4, 4, 5, 6, 7]];
            18 + t.s.sym(d, &mut m.cmode[MAP[s.refs >> 1][s.new.min(4)] as usize]) as u8
        } else if !t.s.bit(d, &mut m.newmv[s.new]) { 17 } else if !t.s.bit(d, &mut m.zeromv[s.zero]) { 16 } else { 14 + t.s.bit(d, &mut m.refmv[s.refs]) as u8 };
        let mut at = 0;
        let from = if matches!(b.m.mode, 17 | 25) { Some(0) } else if matches!(b.m.mode, 15 | 19 | 22 | 23) { at = 1; Some(1) } else { None };
        if let Some(k) = from { for i in k..k + 2 { if s.n > i + 1 { let more = t.s.bit(d, &mut m.drl[s.drl[i] as usize]); at = i + more as usize; if !more { break; } } } }
        // of each of the two: 0 near, 1 as the picture, 2 new, and where in the list it is
        for k in 0..1 + both as usize {
            let what = match (b.m.mode, k) { (14, _) | (18, _) | (20, 0) | (21, 1) => (0, 0), (15, _) | (19, _) | (22, 0) | (23, 1) => (0, at), (16, _) | (24, _) => (1, 0), _ => (2, if s.n <= 1 { 0 } else { at }) };
            b.m.mv[k] = match what { (0, i) => s.mv[i][k], (1, _) => s.whole[k], (_, i) => self.motion(d, t, s.mv[i][k], 0) };
        }
        self.mixing(d, t, b, both);
        self.filters(d, t, b, both);
        Some(())
    }
    /// How two guesses are mixed, if there are two, and how the block moves
    fn mixing(&mut self, d: &[u8], t: &mut Tile, b: &mut Block, both: bool) {
        let size = b.m.size as usize;
        b.m.mean = true;
        if b.m.together { return; }
        if self.seq.ii && !both && (3..=9).contains(&size) {
            let k = GROUP[size] as usize - 1;
            if t.s.bit(d, &mut t.c.m.ii[k]) {
                let mode = t.s.sym(d, &mut t.c.m.iimode[k]) as u8;
                b.m.refs[1] = 0;
                b.mixed = if t.s.bit(d, &mut t.c.m.iiwedge[size]) { Mixed::SideCut(mode, t.s.sym(d, &mut t.c.m.wedge[size]) as u8) } else { Mixed::Side(mode) };
            }
        }
        // the blocks next to it may go on into it
        let whole = !self.h.integer && matches!(b.m.mode, 16 | 24) && self.h.gm[b.m.refs[0] as usize & 7].kind > 1;
        if self.h.modes && b.w4.min(b.h4) >= 2 && !whole && !both && b.m.refs[1] != 0 && self.overlaps(t, b) {
            let (n, list) = self.samples(t, b);
            if self.h.integer || n == 0 || !self.h.warps || self.scaled(b.m.refs[0]) { b.motion = t.s.bit(d, &mut t.c.m.obmc[size]) as u8; }
            else { b.motion = t.s.sym(d, &mut t.c.m.motion[size]) as u8; if b.motion == 2 { b.bend = self.bent(b, &list[..n]); } }
        }
        if !both { return; }
        let of = |m: &Option<Mi>, one: usize, f: fn(&Mi) -> bool| m.map_or(0, |m| if m.refs[1] > 0 { f(&m) as usize } else if m.refs[0] == 7 { one } else { 0 });
        if self.seq.masked { b.m.group = t.s.bit(d, &mut t.c.m.group[(of(&b.up, 3, |m| m.group) + of(&b.left, 3, |m| m.group)).min(5)]); }
        if !b.m.group {
            if self.seq.dist {
                let far = |r: i8| self.seq.far(self.h.orders[r as usize & 7], self.h.order).abs();
                let k = if far(b.m.refs[0]) == far(b.m.refs[1]) { 3 } else { 0 } + of(&b.up, 1, |m| m.mean) + of(&b.left, 1, |m| m.mean);
                b.m.mean = t.s.bit(d, &mut t.c.m.dist[k]);
                if !b.m.mean { b.mixed = Mixed::Far; }
            }
        } else if WEDGE_BITS[size] == 0 || t.s.bit(d, &mut t.c.m.mask[size]) { b.mixed = Mixed::Differ(t.s.half(d)); }
        else { let k = t.s.sym(d, &mut t.c.m.wedge[size]) as u8; b.mixed = Mixed::Cut(t.s.half(d), k); }
    }
    fn filters(&mut self, d: &[u8], t: &mut Tile, b: &mut Block, both: bool) {
        if self.h.filter < 4 { b.m.filter = [self.h.filter; 2]; return; }
        let large = b.w4.min(b.h4) >= 2;
        let shift = |r: i8| self.h.gm[r.max(0) as usize & 7].kind == 1;
        let on = if b.m.together || b.motion == 2 { false } else if large && b.m.mode == 16 { shift(b.m.refs[0]) } else if large && b.m.mode == 24 { shift(b.m.refs[0]) || shift(b.m.refs[1]) } else { true };
        if !on { return; }
        let n = if self.seq.dual { 2 } else { 1 };
        for k in 0..n {
            let of = |m: &Option<Mi>| m.map_or(3, |m| if m.refs.contains(&b.m.refs[0]) { m.filter[k] as usize } else { 3 });
            let (l, a) = (of(&b.left), of(&b.up));
            let c = (k * 2 + both as usize) * 4 + if l == a || a == 3 { l } else if l == 3 { a } else { 3 };
            b.m.filter[k] = t.s.sym(d, &mut t.c.m.filter[c]) as u8;
        }
        if n == 1 { b.m.filter[1] = b.m.filter[0]; }
    }
    /// Which pictures it is made from
    fn refs(&mut self, d: &[u8], t: &mut Tile, b: &mut Block) {
        if b.m.together { b.m.refs = self.h.skip.unwrap_or([1, 2]); return; }
        if let Some(r) = self.h.seg.of(b.m.seg, 5) { b.m.refs = [r as i8, -1]; return; }
        if self.h.seg.of(b.m.seg, 6).is_some() || self.h.seg.of(b.m.seg, 7).is_some() { b.m.refs = [1, -1]; return; }
        let mut n = [0usize; 8];
        for m in [&b.up, &b.left].into_iter().flatten() { for r in m.refs { if r >= 0 { n[r as usize & 7] += 1; } } }
        let (s, m) = (&mut t.s, &mut t.c.m);
        // the contexts: which of two groups the neighbours have more of
        let (p1, bwd, bwd1) = (cmp(n[1] + n[2] + n[3] + n[4], n[5] + n[6] + n[7]), cmp(n[5] + n[6], n[7]), cmp(n[5], n[6]));
        let (fwd, last, gold) = (cmp(n[1] + n[2], n[3] + n[4]), cmp(n[1], n[2]), cmp(n[3], n[4]));
        if self.h.multi && b.w4.min(b.h4) >= 2 && { let k = pair(&b.up, &b.left); s.bit(d, &mut m.comp[k]) } {
            if !s.bit(d, &mut m.ctype[same(&b.up, &b.left)]) {
                b.m.refs = if s.bit(d, &mut m.uref[p1][0]) { [5, 7] } else if !s.bit(d, &mut m.uref[cmp(n[2], n[3] + n[4])][1]) { [1, 2] } else if s.bit(d, &mut m.uref[gold][2]) { [1, 4] } else { [1, 3] };
                return;
            }
            let a = if !s.bit(d, &mut m.cref[fwd][0]) { 1 + s.bit(d, &mut m.cref[last][1]) as i8 } else { 3 + s.bit(d, &mut m.cref[gold][2]) as i8 };
            let z = if s.bit(d, &mut m.cbwd[bwd][0]) { 7 } else { 5 + s.bit(d, &mut m.cbwd[bwd1][1]) as i8 };
            b.m.refs = [a, z];
            return;
        }
        let r = if s.bit(d, &mut m.sref[p1][0]) { if s.bit(d, &mut m.sref[bwd][1]) { 7 } else { 5 + s.bit(d, &mut m.sref[bwd1][5]) as i8 } }
            else if s.bit(d, &mut m.sref[fwd][2]) { 3 + s.bit(d, &mut m.sref[gold][4]) as i8 } else { 1 + s.bit(d, &mut m.sref[last][3]) as i8 };
        b.m.refs = [r, -1];
    }
    fn motion(&self, d: &[u8], t: &mut Tile, v: Mv, k: usize) -> Mv {
        let (s, m) = (&mut t.s, &mut t.c.m);
        let j = s.sym(d, &mut m.joint[k]);
        let mut one = |c: usize| {
            let minus = s.bit(d, &mut m.sign[k][c]);
            let class = s.sym(d, &mut m.class[k][c]);
            let (hp, whole) = (self.h.hp, self.h.integer);
            let v = if class == 0 {
                let i = s.bit(d, &mut m.class0[k][c]) as usize;
                let f = if whole { 3 } else { s.sym(d, &mut m.fr0[k][c][i]) };
                (i << 3 | f << 1 | (!hp || s.bit(d, &mut m.hp0[k][c])) as usize) + 1
            } else {
                let i = (0..class).fold(0, |a, i| a | (s.bit(d, &mut m.bit[k][c][i]) as usize) << i);
                let f = if whole { 3 } else { s.sym(d, &mut m.fr[k][c]) };
                (2 << class + 2) + (i << 3 | f << 1 | (!hp || s.bit(d, &mut m.hp[k][c])) as usize) + 1
            } as i32;
            if minus { -v } else { v }
        };
        let (y, x) = (if j >= 2 { one(0) } else { 0 }, if j & 1 != 0 { one(1) } else { 0 });
        // what is too far is found by whoever asked
        let add = |v: i16, e: i32| (v as i32 + e).clamp(-20000, 20000) as i16;
        [add(v[0], y), add(v[1], x)]
    }
    /// The transforms of the block: one size, or a tree of them
    fn sizes(&mut self, d: &[u8], t: &mut Tile, b: &mut Block) {
        self.x.leaves.clear();
        let max = MAX_TX[b.m.size as usize];
        let (r, c) = (b.r & 31, b.c);
        if self.h.select && b.m.size > 0 && b.m.inter && !b.m.skip && !b.lossless {
            let (w, h) = (1 << TX_W[max as usize] - 2, 1 << TX_H[max as usize] - 2);
            for y in (0..b.h4).step_by(h) { for x in (0..b.w4).step_by(w) { self.tree(d, t, b, y, x, max, 0); } }
            return;
        }
        b.tx = if b.lossless { 0 } else { max };
        if !b.lossless && b.m.size > 0 && !(b.m.skip && b.m.inter) && self.h.select {
            let up = b.up.map_or(0, |m| if m.inter { W4[m.size as usize].trailing_zeros() as u8 + 2 } else { self.wide[c] });
            let left = b.left.map_or(0, |m| if m.inter { H4[m.size as usize].trailing_zeros() as u8 + 2 } else { t.tall[r] });
            let k = (up >= TX_W[max as usize]) as usize + (left >= TX_H[max as usize]) as usize;
            let (s, m) = (&mut t.s, &mut t.c.m);
            let n = match TX_DEPTH[b.m.size as usize] { 4 => s.sym(d, &mut m.tx64[k]), 3 => s.sym(d, &mut m.tx32[k]), 2 => s.sym(d, &mut m.tx16[k]), _ => s.bit(d, &mut m.tx8[k]) as usize };
            for _ in 0..n { b.tx = TX_SPLIT[b.tx as usize]; }
        }
        // a block between pictures without anything more counts as a whole
        let (w, h) = if b.m.skip && b.m.inter { (log(b.w4) as u8 + 2, log(b.h4) as u8 + 2) } else { (TX_W[b.tx as usize], TX_H[b.tx as usize]) };
        self.wide[c..c + b.w4].fill(w);
        t.tall[r..r + b.h4].fill(h);
    }
    #[allow(clippy::too_many_arguments)]
    fn tree(&mut self, d: &[u8], t: &mut Tile, b: &Block, y: usize, x: usize, tx: u8, depth: usize) {
        let (r, c) = (b.r + y, b.c + x);
        if r >= self.h.rows || c >= self.h.cols { return; }
        let (lw, lh) = (TX_W[tx as usize], TX_H[tx as usize]);
        let split = tx > 0 && depth < 2 && {
            let of = |m: &Option<Mi>, wide: bool, v: u8| m.map_or(6, |m| if m.skip && m.inter { (if wide { W4 } else { H4 })[m.size as usize].trailing_zeros() as u8 + 2 } else { v });
            let up = if y == 0 { let m = if b.up.is_some() { Some(*self.at(r - 1, c)) } else { None }; of(&m, true, self.wide[c]) } else { self.wide[c] };
            let left = if x == 0 { let m = if b.left.is_some() { Some(*self.at(r, c - 1)) } else { None }; of(&m, false, t.tall[r & 31]) } else { t.tall[r & 31] };
            let max = (log(b.w4.max(b.h4)) + 2).min(6) - 2;
            let k = (TX_UP[tx as usize] as usize != max) as usize * 3 + (4 - max) * 6 + (up < lw) as usize + (left < lh) as usize;
            t.s.bit(d, &mut t.c.m.txsplit[k])
        };
        let (w, h) = (1usize << lw - 2, 1usize << lh - 2);
        if split {
            let sub = TX_SPLIT[tx as usize];
            let (sw, sh) = (1 << TX_W[sub as usize] - 2, 1 << TX_H[sub as usize] - 2);
            for i in (0..h).step_by(sh) { for j in (0..w).step_by(sw) { self.tree(d, t, b, y + i, x + j, sub, depth + 1); } }
        } else {
            self.x.leaves.push((y as u8, x as u8, tx));
            self.wide[c..c + w].fill(lw);
            t.tall[r & 31..(r & 31) + h].fill(lh);
        }
    }
    /// How the units in this square are restored
    fn units(&mut self, d: &[u8], t: &mut Tile, r: usize, c: usize, n: usize) {
        if self.h.copy { return; }
        for p in 0..3 {
            if self.h.lr[p] == 0 { continue; }
            let s = (p > 0) as usize;
            let size = 1usize << self.h.lrsize[p];
            let (rows, cols) = (units(size, self.h.h + s >> s), units(size, self.h.upw + s >> s));
            let (num, den) = if self.h.superres() { ((4 >> s) * self.h.denom, size * 8) } else { (4 >> s, size) };
            for y in (r * (4 >> s)).div_ceil(size)..((r + n) * (4 >> s)).div_ceil(size).min(rows) { for x in (c * num).div_ceil(den)..((c + n) * num).div_ceil(den).min(cols) {
                let (q, m) = (&mut t.s, &mut t.c.m);
                let kind = match self.h.lr[p] { 1 => q.bit(d, &mut m.wiener) as usize, 2 => 2 * q.bit(d, &mut m.sgr) as usize, _ => q.sym(d, &mut m.lr) };
                self.units[p][y * cols + x] = match kind {
                    0 => Unit::None,
                    1 => {
                        for v in 0..2 { for j in s..3 { let (min, max, k) = [(-5, 10, 1), (-23, 8, 2), (-17, 46, 3)][j]; let l = &mut t.wiener[p][v][j]; *l = near(q, d, min, max + 1, k, *l as i32) as i8; } }
                        let mut w = t.wiener[p];
                        if s == 1 { w[0][0] = 0; w[1][0] = 0; }
                        Unit::Wiener(w)
                    }
                    _ => {
                        let set = q.num(d, 4) as u8;
                        let g = &mut t.guided[p];
                        for i in 0..2 {
                            let (min, max) = [(-96, 31), (-32, 95)][i];
                            g[i] = if SGR[set as usize][i * 2] > 0 { near(q, d, min, max + 1, 4, g[i] as i32) } else if i == 1 { (128 - g[0] as i32).clamp(min, max) } else { 0 } as i8;
                        }
                        Unit::Guided(set, *g)
                    }
                };
            } }
        }
    }
    fn scaled(&self, r: i8) -> bool { let i = &self.h.sizes[r as usize & 7]; *i != (self.h.w, self.h.h) }

    // The samples
    /// A block from other pictures, or copied within this one
    fn guess<S: Sample>(&mut self, i: &In<S>, px: &mut [S], t: &Tile, b: &mut Block) -> Option<()> {
        let mut x = self.g.take().unwrap_or_default();
        let ok = self.guess2(i, px, t, b, &mut x);
        self.g = Some(x);
        ok
    }
    fn guess2<S: Sample>(&self, i: &In<S>, px: &mut [S], t: &Tile, b: &Block, x: &mut Guess) -> Option<()> {
        let (size, top) = (b.m.size as usize, S::top(self.seq.bits));
        for p in 0..if b.colour { 3 } else { 1 } {
            let s = (p > 0) as usize;
            let (o, st) = self.planes[p];
            let (bx, by) = ((b.c >> s) * 4, (b.r >> s) * 4);
            // small blocks share their colours with those before them
            let (small, low) = (s == 1 && b.w4 == 1, s == 1 && b.h4 == 1);
            let (w, h) = ((b.w4 * 4 >> s).max(4), (b.h4 * 4 >> s).max(4));
            let (r0, c0) = (b.r - low as usize, b.c - small as usize);
            if (small || low) && (r0..=b.r).all(|r| (c0..=b.c).all(|c| self.at(r, c).refs[0] > 0)) {
                let (pw, ph) = (b.w4 * 4 >> 1, b.h4 * 4 >> 1);
                for (y, r) in (r0..=b.r).enumerate() { for (z, c) in (c0..=b.c).enumerate() {
                    let m = *self.at(r, c);
                    self.predict(i, px, p, b, &m, bx + z * pw, by + y * ph, pw, ph, x, top)?;
                } }
                continue;
            }
            // the memory ends where the picture does
            let (cw, ch) = (w.min((self.room.0 >> s) - bx), h.min((self.room.1 >> s) - by));
            let at = o + by * st + bx;
            let side = match b.mixed { Mixed::Side(m) | Mixed::SideCut(m, _) => Some(m), _ => None };
            if let Some(m) = side {
                let q = &t.done[p];
                let mask = if self.seq.big { 31 } else { 15 };
                let (sr, sc) = ((b.r & mask) >> s, (b.c & mask) >> s);
                let n = Around { left: if s == 0 { b.left.is_some() } else { b.left2 }, above: if s == 0 { b.up.is_some() } else { b.up2 }, right: q[sr] >> (sc + w / 4 + 1) & 1 != 0, below: q[sr + h / 4 + 1] >> sc & 1 != 0, nx: (self.h.cols * 4 >> s) - bx, ny: (self.h.rows * 4 >> s) - by };
                let tx = MAX_TX[if s == 1 { HALF[size] } else { size as u8 } as usize];
                intra(px, at, st, tx, Way { mode: [0, 1, 2, 9][m as usize & 3], delta: 0, taps: None, edge: None }, n, self.seq.bits);
                self.from(i, &mut Out::Px(S::near(&mut x.wide), 0, LINE), p, b, &b.m, 0, bx, by, cw, ch, (w, h), &mut x.inter, top)?;
                let half = if let Mixed::SideCut(_, k) = b.mixed { self.wedges.put(&mut x.mask, size as u8, false, k as usize); s == 1 } else { inter::fading(&mut x.mask, w, h, m); false };
                inter::over(px, at, st, S::near(&mut x.wide), LINE, &x.mask, w, h, half);
                continue;
            }
            if b.m.refs[1] <= 0 {
                self.predict(i, px, p, b, &b.m, bx, by, cw, ch, x, top)?;
                if b.motion == 1 { self.overlap(i, px, p, t, b, w, h, x, top)?; }
                continue;
            }
            let Guess { inter, a, b: z, mask, .. } = &mut *x;
            self.from(i, &mut Out::Half(a), p, b, &b.m, 0, bx, by, cw, ch, (w, h), inter, top)?;
            self.from(i, &mut Out::Half(z), p, b, &b.m, 1, bx, by, cw, ch, (w, h), inter, top)?;
            match b.mixed {
                Mixed::Mean => inter::both(px, at, st, a, z, cw, ch, 8, top),
                Mixed::Far => inter::both(px, at, st, a, z, cw, ch, self.nearer(&b.m), top),
                Mixed::Cut(sign, k) => { if s == 0 { self.wedges.put(mask, size as u8, sign, k as usize); } inter::masked(px, at, st, a, z, mask, cw, ch, s == 1, top); }
                _ => { if s == 0 { inter::differ::<S>(mask, a, z, cw, ch, b.mixed == Mixed::Differ(true), self.seq.bits); } inter::masked(px, at, st, a, z, mask, cw, ch, s == 1, top); }
            }
        }
        Some(())
    }
    /// How much the first of two pictures counts, of 16: the nearer one counts more.
    fn nearer(&self, m: &Mi) -> i32 {
        let d = [1, 0].map(|k| self.seq.far(self.h.orders[m.refs[k] as usize & 7], self.h.order).abs().min(31));
        let order = (d[0] <= d[1]) as usize;
        if d[0] == 0 || d[1] == 0 { return DIST_TO[3][order] as i32; }
        let i = (0..3).find(|i| { let (a, b) = (d[0] * DIST[*i][order] as i32, d[1] * DIST[*i][1 - order] as i32); if order == 1 { a > b } else { a < b } }).unwrap_or(3);
        DIST_TO[i][order] as i32
    }
    #[allow(clippy::too_many_arguments)]
    fn predict<S: Sample>(&self, i: &In<S>, px: &mut [S], p: usize, b: &Block, m: &Mi, x: usize, y: usize, w: usize, h: usize, r: &mut Guess, top: i32) -> Option<()> {
        let (o, st) = self.planes[p];
        if b.copy {
            // from the same picture: what is needed is put aside
            let s = (p > 0) as usize;
            let v = m.mv[0].map(|v| v as i32);
            let (fx, fy) = ((x as i32 * 16) + (v[1] * 2 >> s), (y as i32 * 16) + (v[0] * 2 >> s));
            let all = Plane { px: &*px, o, st, w: (self.h.cols * 4 >> s) as i32, h: (self.h.rows * 4 >> s) as i32 };
            let l = LINE + 8;
            inter::border(&mut r.wide, l, &all, (fx >> 4) - 3, (fy >> 4) - 3, w + 7, h + 7);
            let near = Plane { px: &*S::near(&mut r.wide), o: 0, st: l, w: w as i32 + 7, h: h as i32 + 7 };
            inter::fetch(&mut Out::Px(px, o + y * st + x, st), &near, Place { x: (3 << 10) + ((fx & 15) << 6), y: (3 << 10) + ((fy & 15) << 6), dx: 1024, dy: 1024 }, w, h, m.filter, &mut r.inter, top);
            return Some(());
        }
        self.from(i, &mut Out::Px(px, o + y * st + x, st), p, b, m, 0, x, y, w, h, (w, h), &mut r.inter, top)
    }
    #[allow(clippy::too_many_arguments)]
    fn from<S: Sample>(&self, i: &In<S>, d: &mut Out<S>, p: usize, b: &Block, m: &Mi, k: usize, x: usize, y: usize, w: usize, h: usize, full: (usize, usize), r: &mut inter::Room, top: i32) -> Option<()> {
        let f = i.from[m.refs[k] as usize & 7].as_ref()?;
        let s = (p > 0) as usize;
        let plane = &f.planes[p];
        let same = f.scale == (1 << 14, 1 << 14);
        if full.0 >= 8 && full.1 >= 8 && !self.h.integer {
            let g = &self.h.gm[m.refs[k] as usize & 7];
            let bend = if b.motion == 2 && b.bend.is_some() { b.bend } else if matches!(b.m.mode, 16 | 24) && g.kind > 1 && same { inter::shear(&g.m).map(|s| (g.m, s)) } else { None };
            if let Some((g, q)) = bend { for i in (0..h).step_by(8) { for j in (0..w).step_by(8) { inter::bend(d, (j, i), plane, &g, &q, x + j, y + i, s, top); } } return Some(()); }
        }
        inter::fetch(d, plane, place(f.scale, x, y, m.mv[k], s), w, h, m.filter, r, top);
        Some(())
    }
    /// The blocks above and left go on into this one and fade away.
    #[allow(clippy::too_many_arguments)]
    fn overlap<S: Sample>(&self, i: &In<S>, px: &mut [S], p: usize, t: &Tile, b: &Block, w: usize, h: usize, r: &mut Guess, top: i32) -> Option<()> {
        let s = (p > 0) as usize;
        let (o, st) = self.planes[p];
        for side in 0..2 {
            if side == 0 && (b.r <= t.rows.0 || (if s == 1 { HALF[b.m.size as usize] } else { b.m.size }) < 3) || side == 1 && b.c <= t.cols.0 { continue; }
            let (n, from, end) = if side == 0 { (b.w4, b.c, self.h.cols.min(b.c + b.w4)) } else { (b.h4, b.r, self.h.rows.min(b.r + b.h4)) };
            let (mut at, mut left) = (from, log(n).min(4));
            while left > 0 && at < end {
                let m = *if side == 0 { self.at(b.r - 1, at | 1) } else { self.at(at | 1, b.c - 1) };
                let step = (if side == 0 { W4 } else { H4 }[m.size as usize] as usize).clamp(2, 16);
                if m.refs[0] > 0 {
                    left -= 1;
                    let (pw, ph) = if side == 0 { (w.min(step * 4 >> s), (h >> 1).min(32 >> s)) } else { ((w >> 1).min(32 >> s), h.min(step * 4 >> s)) };
                    let (x, y) = if side == 0 { (at * 4 >> s, b.r * 4 >> s) } else { (b.c * 4 >> s, at * 4 >> s) };
                    let f = i.from[m.refs[0] as usize & 7].as_ref()?;
                    let (cw, ch) = (pw.min((self.room.0 >> s) - x), ph.min((self.room.1 >> s) - y));
                    inter::fetch(&mut Out::Px(S::near(&mut r.wide), 0, LINE), &f.planes[p], place(f.scale, x, y, m.mv[0], s), pw, ph, m.filter, &mut r.inter, top);
                    let len = if side == 0 { ph } else { pw };
                    let fade = &OBMC[len - 2..][..len];
                    for y in 0..ch { for x in 0..cw { r.mask[y * LINE + x] = fade[if side == 0 { y } else { x }]; } }
                    inter::over(px, o + y * st + x, st, S::near(&mut r.wide), LINE, &r.mask, cw, ch, false);
                }
                at += step;
            }
        }
        Some(())
    }
    /// What is added to the guesses; blocks from their neighbours are guessed piece by piece.
    fn residual<S: Sample>(&mut self, i: &In<S>, px: &mut [S], t: &mut Tile, b: &mut Block) {
        let mask = if self.seq.big { 31 } else { 15 };
        let (rows, cols) = (self.h.rows, self.h.cols);
        let size = b.m.size as usize;
        let uv = { let u = MAX_TX[HALF[size] as usize]; if b.lossless { 0 } else { match u { 4 | 11 | 12 => 3, 17 => 9, 18 => 10, u => u } } };
        if b.m.inter {
            // whatever comes next sees the block as a whole
            for p in 0..if b.colour { 3 } else { 1 } { let s = (p > 0) as usize; let (w, h) = ((b.w4 >> s).max(1), (b.h4 >> s).max(1)); for y in 0..h { t.done[p][((b.r & mask) >> s) + y + 1] |= (((1u64 << w) - 1) << ((b.c & mask) >> s)) << 1; } }
        }
        if b.m.skip && b.m.inter {
            let n = if b.lossless { 0 } else { b.tx };
            for y in b.r..rows.min(b.r + b.h4) { self.tx[0][y * cols + b.c..][..b.w4.min(cols - b.c)].fill(n); }
            if b.colour { for y in b.r >> 1..rows.min(b.r + b.h4) + 1 >> 1 { let (from, to) = (b.c >> 1, cols.min(b.c + b.w4) + 1 >> 1); self.tx[1][y * (cols >> 1) + from..][..to - from].fill(uv); } }
            return;
        }
        let q = if self.h.delta.is_some() { t.q as i16 } else { self.h.q as i16 };
        let seg = b.m.seg as usize & 7;
        if self.quant_of[seg] != q {
            self.quant_of[seg] = q;
            let v = self.h.qindex(seg as u8, Some(q as u8)) as i32;
            let k = (self.seq.bits > 8) as usize;
            for p in 0..3 { for (j, table) in [&DC, &AC].into_iter().enumerate() { self.quant[seg][p][j] = table[k][(v + self.h.dq[p][j]).clamp(0, 255) as usize] as i32; } }
        }
        for cy in (0..b.h4).step_by(16) { for cx in (0..b.w4).step_by(16) {
            for p in 0..if b.colour { 3 } else { 1 } {
                let s = (p > 0) as usize;
                if p == 0 && b.m.inter && !self.x.leaves.is_empty() {
                    for n in 0..self.x.leaves.len() { let (y, x, tx) = self.x.leaves[n]; if (y as usize & !15, x as usize & !15) == (cy, cx) { self.piece(i, px, t, b, 0, y as usize, x as usize, tx); } }
                    continue;
                }
                let tx = if p > 0 { uv } else { b.tx };
                let (sw, sh) = (1 << TX_W[tx as usize] - 2, 1 << TX_H[tx as usize] - 2);
                let (w, h) = ((b.w4.min(16) >> s).max(1), (b.h4.min(16) >> s).max(1));
                for y in (0..h).step_by(sh) { for x in (0..w).step_by(sw) { self.piece(i, px, t, b, p, y + (cy >> s), x + (cx >> s), tx); } }
            }
        } }
    }
    #[allow(clippy::too_many_arguments)]
    fn piece<S: Sample>(&mut self, i: &In<S>, px: &mut [S], t: &mut Tile, b: &mut Block, p: usize, y: usize, x: usize, tx: u8) {
        let s = (p > 0) as usize;
        let (x4, y4) = ((b.c >> s) + x, (b.r >> s) + y);
        let (cols, rows) = (self.h.cols >> s, self.h.rows >> s);
        if x4 >= cols || y4 >= rows { return; }
        let (sw, sh) = (1usize << TX_W[tx as usize] - 2, 1usize << TX_H[tx as usize] - 2);
        let (o, st) = self.planes[p];
        let at = o + y4 * 4 * st + x4 * 4;
        if !b.m.inter {
            let mask = (if self.seq.big { 31 } else { 15 }) >> s;
            let (sr, sc) = (y4 & mask, x4 & mask);
            if b.m.colours[s] > 0 {
                let pal = &self.x.pal[p];
                for r in 0..sh * 4 { let (d, m) = (&mut px[at + r * st..][..sw * 4], &self.x.map[s][(y * 4 + r) * 64 + x * 4..][..sw * 4]); for k in 0..sw * 4 { d[k] = S::of(pal[m[k] as usize & 7] as i32); } }
            } else {
                let q = &t.done[p];
                let n = Around { left: x > 0 || if s == 0 { b.left.is_some() } else { b.left2 }, above: y > 0 || if s == 0 { b.up.is_some() } else { b.up2 }, right: q[sr] >> (sc + sw + 1) & 1 != 0, below: q[sr + sh + 1] >> sc & 1 != 0, nx: (cols - x4) * 4, ny: (rows - y4) * 4 };
                let mode = if s == 0 { b.m.mode } else if b.m.uv == 13 { 0 } else { b.m.uv };
                let edge = if self.seq.edge && (1..=8).contains(&mode) { Some(self.smooth(b, s == 1)) } else { None };
                intra(px, at, st, tx, Way { mode, delta: b.delta[s], taps: if s == 0 { b.taps } else { None }, edge }, n, self.seq.bits);
                if s == 1 && b.m.uv == 13 {
                    let (oy, sy) = self.planes[0];
                    let have = (b.luma.0.saturating_sub(x4 * 8) / 2, b.luma.1.saturating_sub(y4 * 8) / 2);
                    if have.0 > 0 && have.1 > 0 { from_luma(px, at, st, (oy + y4 * 8 * sy + x4 * 8, sy), sw * 4, sh * 4, have, b.alpha[p - 1], self.seq.bits); }
                }
            }
            if s == 0 { b.luma = ((x4 + sw) * 4, (y4 + sh) * 4); }
            for r in 0..sh { t.done[p][sr + r + 1] |= (((1u64 << sw) - 1) << sc) << 1; }
        }
        for r in y4..rows.min(y4 + sh) { self.tx[s][r * cols + x4..][..sw.min(cols - x4)].fill(tx); }
        if !b.m.skip {
            if let Some((kind, seen)) = self.numbers(i.d, t, b, p, y4, x4, tx) { let x = &mut *self.x; tx::residue(px, at, st, &mut x.co, tx, kind, seen, self.seq.bits, &mut x.tx); }
        }
    }
    /// A block next to this one is guessed in a smooth way.
    fn smooth(&self, b: &Block, colour: bool) -> bool {
        let is = |m: u8| (9..=11).contains(&m);
        if !colour { return b.up.map_or(false, |m| is(m.mode)) || b.left.map_or(false, |m| is(m.mode)); }
        let of = |r: usize, c: usize| { let m = self.at(r, c); m.refs[0] <= 0 && is(m.uv) };
        b.up2 && of(b.r - 1 - (b.r & 1), b.c | 1) || b.left2 && of(b.r | 1, b.c - 1 - (b.c & 1))
    }
    /// The kind of the transform
    fn kind(&mut self, d: &[u8], t: &mut Tile, b: &Block, y4: usize, x4: usize, tx: u8) -> u8 {
        const I1: [u8; 7] = [9, 0, 10, 11, 3, 1, 2];
        const I2: [u8; 5] = [9, 0, 3, 1, 2];
        const E1: [u8; 16] = [9, 10, 11, 12, 13, 14, 15, 0, 1, 2, 4, 5, 3, 6, 7, 8];
        const E2: [u8; 12] = [9, 10, 11, 0, 1, 2, 4, 5, 3, 6, 7, 8];
        let set = self.set(b, tx);
        let k = TX_SQR[tx as usize] as usize;
        let (s, m) = (&mut t.s, &mut t.c.m);
        let kind = if set == 0 || self.h.qindex(b.m.seg, None) == 0 { 0 } else if b.m.inter { match set { 1 => E1[s.sym(d, &mut m.etx1[k])], 2 => E2[s.sym(d, &mut m.etx2)], _ => if s.bit(d, &mut m.etx3[k]) { 0 } else { 9 } } } else {
            let dir = b.taps.map_or(b.m.mode, |f| [0, 1, 2, 6, 0][f as usize % 5]) as usize % 13;
            if set == 1 { I1[s.sym(d, &mut m.itx1[k][dir])] } else { I2[s.sym(d, &mut m.itx2[k][dir])] }
        };
        self.mark(y4, x4, tx, kind);
        kind
    }
    fn mark(&mut self, y4: usize, x4: usize, tx: u8, kind: u8) { let (w, h) = (1usize << TX_W[tx as usize] - 2, 1usize << TX_H[tx as usize] - 2); for r in y4..y4 + h { self.x.types[(r & 31) * 32 + (x4 & 31)..][..w].fill(kind); } }
    fn set(&self, b: &Block, tx: u8) -> u8 {
        let (sqr, up) = (TX_SQR[tx as usize], TX_UP[tx as usize]);
        if up > 3 { 0 } else if b.m.inter { if self.h.reduced || up == 3 { 3 } else if sqr == 2 { 2 } else { 1 } } else if up == 3 { 0 } else if self.h.reduced || sqr == 2 { 2 } else { 1 }
    }
    /// Read the numbers of a transform. What comes back is its kind, and all bits of the places that are not zero.
    #[allow(clippy::too_many_arguments)]
    fn numbers(&mut self, d: &[u8], t: &mut Tile, b: &Block, p: usize, y4: usize, x4: usize, tx: u8) -> Option<(u8, usize)> {
        let s = (p > 0) as usize;
        let (lw, lh) = (TX_W[tx as usize] as usize, TX_H[tx as usize] as usize);
        let (cols, rows) = (self.h.cols >> s, self.h.rows >> s);
        let (w4, h4) = ((1usize << lw - 2).min(cols - x4), (1usize << lh - 2).min(rows - y4));
        let ly = y4 & (31 >> s);
        let size = (TX_SQR[tx as usize] + TX_UP[tx as usize] + 1 >> 1) as usize;
        let (up, side) = (&self.top[p][x4..][..w4], &t.left[p][ly..][..h4]);
        let zero = if s == 0 {
            let of = |v: &[u8]| v.iter().map(|v| v & 63).max().unwrap_or(0);
            let (a, l) = (of(up), of(side));
            if b.w4 == 1 << lw - 2 && b.h4 == 1 << lh - 2 { 0 } else if a | l == 0 { 1 } else if a == 0 || l == 0 { 2 + (a.max(l) > 3) as usize } else if a.max(l) <= 3 { 4 } else if a.min(l) <= 3 { 5 } else { 6 }
        } else { let of = |v: &[u8]| v.iter().any(|v| *v != 0) as usize; 7 + of(up) + of(side) + if (b.w4 * 4 >> 1).max(4) * (b.h4 * 4 >> 1).max(4) > 1 << lw + lh { 3 } else { 0 } };
        let sign = up.iter().chain(side).fold(0i32, |a, v| a + match v >> 6 { 1 => -1, 2 => 1, _ => 0 });
        if t.s.bit(d, &mut t.c.k.zero[size][zero]) {
            if s == 0 { self.mark(y4, x4, tx, 0); }
            self.top[p][x4..][..w4].fill(0);
            t.left[p][ly..][..h4].fill(0);
            return None;
        }
        let kind = if s == 0 { let k = self.kind(d, t, b, y4, x4, tx); if b.lossless || TX_UP[tx as usize] > 3 { 0 } else { k } } else if b.lossless || TX_UP[tx as usize] > 3 { 0 } else {
            let set = self.set(b, tx);
            if b.m.inter {
                let k = self.x.types[((y4 << 1).max(b.r) & 31) * 32 + ((x4 << 1).max(b.c) & 31)];
                if match set { 0 => k == 0, 1 => true, 2 => k < 12, _ => k == 0 || k == 9 } { k } else { 0 }
            } else { let k = MODE_TX[b.m.uv as usize % 14]; if set == 0 { 0 } else { k } }
        };
        let near = &NEAR[match lw.cmp(&lh) { std::cmp::Ordering::Equal => 0, std::cmp::Ordering::Less => 1, _ => 2 }];
        let (lw, lh) = (lw.min(5), lh.min(5));
        // 0: both ways, 1: along the lines, 2: down the columns
        let class = match kind { 11 | 13 | 15 => 1, 10 | 12 | 14 => 2, _ => 0 };
        let (q, c) = (&mut t.s, &mut t.c.k);
        let line = (class > 0) as usize;
        let last = match lw + lh - 4 { 0 => q.sym(d, &mut c.eob16[s][line]), 1 => q.sym(d, &mut c.eob32[s][line]), 2 => q.sym(d, &mut c.eob64[s][line]), 3 => q.sym(d, &mut c.eob128[s][line]), 4 => q.sym(d, &mut c.eob256[s][line]), 5 => q.sym(d, &mut c.eob512[s]), _ => q.sym(d, &mut c.eob1024[s]) };
        let mut end = if last < 1 { 1 } else { (1 << last - 1) + 1 };
        if last >= 2 {
            let n = last - 2;
            if q.bit(d, &mut c.more[size][s][n]) { end += 1 << n; }
            for i in (0..n).rev() { if q.half(d) { end += 1 << i; } }
        }
        let end = end.min(1 << lw + lh);
        let scans = self.scans.clone();
        let scan = &scans.0[(lw - 2) | (lh - 2) << 2][..];
        // where the k-th number is, column * height + line
        let place = |k: usize| match class { 0 => scan[k] as usize, 1 => k, _ => ((k & (1 << lw) - 1) << lh) + (k >> lw) };
        let l = &mut self.x.levels;
        let (bases, brs) = (&mut c.base[size][s], &mut c.br[size.min(3)][s]);
        // in columns of 36: the lower half has all of it, the upper one at most three
        const L: usize = 36;
        for k in (0..end).rev() {
            let at = place(k);
            let (x, y) = (at >> lh, at & (1 << lh) - 1);
            let i = x * L + y;
            let v = &l[i..][..4 * L + 1];
            let mut low = v[1] + v[L];
            // what is behind the first ones counts for the smaller part only
            let far = match class { 0 => { low += v[L + 1]; v[2] + v[2 * L] } 1 => { low += v[2 * L]; v[3 * L] + v[4 * L] } _ => { low += v[2]; v[3] + v[4] } };
            let mut n = if k + 1 == end {
                let e = if k == 0 { 0 } else if k <= 1 << lw + lh >> 3 { 1 } else if k <= 1 << lw + lh >> 2 { 2 } else { 3 };
                q.sym(d, &mut c.last[size][s][e]) + 1
            } else {
                let m = (((low + far >> 8) + 1 >> 1) as usize).min(4);
                q.sym(d, &mut bases[match class { 0 => if at == 0 { 0 } else { m + near[y.min(4)][x.min(4)] as usize }, 1 => 26 + 5 * x.min(2) + m, _ => 26 + 5 * y.min(2) + m }])
            };
            if n > 2 {
                let m = (((low & 255) + 1 >> 1) as usize).min(6);
                let e = &mut brs[if at == 0 { m } else if match class { 0 => x < 2 && y < 2, 1 => x == 0, _ => y == 0 } { m + 7 } else { m + 14 }];
                for _ in 0..4 { let v = q.sym(d, e); n += v; if v < 3 { break; } }
            }
            l[i] = (n | n.min(3) << 8) as u16;
        }
        let [dc, ac] = self.quant[b.m.seg as usize & 7][p];
        let matrix = self.h.qm.map(|q| q[p]).filter(|q| *q < 15 && kind < 9 && !b.lossless);
        let shift = match tx { 3 | 9 | 10 | 17 | 18 => 1, 4 | 11 | 12 => 2, _ => 0 };
        let most = 1i32 << 7 + self.seq.bits;
        let (mut sum, mut seen, mut first) = (0u32, 0, 0);
        for k in 0..end {
            let at = place(k);
            let i = (at >> lh) * L + (at & (1 << lh) - 1);
            let mut n = (l[i] & 255) as u32;
            l[i] = 0;
            if n == 0 { continue; }
            let minus = if k == 0 { q.bit(d, &mut c.dcsign[s][if sign < 0 { 1 } else if sign > 0 { 2 } else { 0 }]) } else { q.half(d) };
            if n > 14 {
                let len = (1..=20).find(|_| q.half(d)).unwrap_or(20);
                n = (((1u64 << len - 1) | q.num(d, len - 1) as u64) + 14) as u32 & 0xfffff;
            }
            if at == 0 && n > 0 { first = 1 + !minus as u8; }
            sum = sum.saturating_add(n);
            let mut f = if at == 0 { dc } else { ac };
            if let Some(m) = matrix { f = f * weight(m, s == 1, 1 << lw, 1 << lh, at & (1 << lh) - 1, at >> lh) + 16 >> 5; }
            let v = ((n as u64 * f as u64 & 0xffffff) as i32) >> shift;
            self.x.co[at] = if minus { -v.min(most) } else { v.min(most - 1) };
            seen |= at;
        }
        let v = sum.min(63) as u8 | first << 6;
        self.top[p][x4..][..w4].fill(v);
        t.left[p][ly..][..h4].fill(v);
        Some((if b.lossless { 16 } else { kind }, seen))
    }
}
/// Where a block comes from, if the other picture is as large as ours or not
fn place((sx, sy): (i64, i64), x: usize, y: usize, mv: Mv, s: usize) -> Place {
    let one = |x: usize, v: i16, k: i64| { let at = ((x as i64) << 4) + (v as i64 * 2 >> s) + 8; (inter::signed(at * k - (8 << 14), 8) + 32) as i32 };
    Place { x: one(x, mv[1], sx), y: one(y, mv[0], sy), dx: inter::signed(sx, 4) as i32, dy: inter::signed(sy, 4) as i32 }
}
/// So many units there are: the last one may be larger.
pub fn units(size: usize, all: usize) -> usize { ((all + size / 2) / size).max(1) }
/// A number from min on and below max that is likely to be near r
fn near(s: &mut Sym, d: &[u8], min: i32, max: i32, k: u32, r: i32) -> i32 {
    let (mx, r) = (max - min, r - min);
    let (mut i, mut mk) = (0, 0);
    let v = loop {
        let n = if i > 0 { k + i - 1 } else { k };
        if mx <= mk + (3 << n) { break s.even(d, (mx - mk) as u32) as i32 + mk; }
        if !s.half(d) { break s.num(d, n) as i32 + mk; }
        i += 1;
        mk += 1 << n;
    };
    min + if r << 1 <= mx { back(r, v) } else { mx - 1 - back(mx - 1 - r, v) }
}
/// Does the picture come after this one?
fn later(r: i8) -> bool { r >= 5 }
/// The context for whether there are two pictures
fn pair(a: &Option<Mi>, l: &Option<Mi>) -> usize {
    let one = |m: &Mi| later(m.refs[0]) as usize;
    match (a, l) {
        (Some(a), Some(l)) => match (a.refs[1] <= 0, l.refs[1] <= 0) { (true, true) => one(a) ^ one(l), (true, false) => 2 + (later(a.refs[0]) || a.refs[0] <= 0) as usize, (false, true) => 2 + (later(l.refs[0]) || l.refs[0] <= 0) as usize, _ => 4 },
        (Some(m), None) | (None, Some(m)) => if m.refs[1] <= 0 { one(m) } else { 3 },
        _ => 1,
    }
}
/// The context for whether both of them are on the same side
fn same(a: &Option<Mi>, l: &Option<Mi>) -> usize {
    let inter = |m: &Option<Mi>| m.map_or(false, |m| m.refs[0] > 0);
    let two = |m: &Option<Mi>| m.map_or(false, |m| m.refs[0] > 0 && m.refs[1] > 0);
    let uni = |m: &Option<Mi>| two(m) && m.map_or(false, |m| later(m.refs[0]) == later(m.refs[1]));
    let r = |m: &Option<Mi>| m.map_or(0, |m| m.refs[0]);
    let (ca, cl, ua, ul) = (two(a), two(l), uni(a) as usize, uni(l) as usize);
    if inter(a) && inter(l) {
        let side = (later(r(a)) == later(r(l))) as usize;
        match (ca, cl) { (false, false) => 1 + 2 * side, (false, true) => if ul == 0 { 1 } else { 3 + side }, (true, false) => if ua == 0 { 1 } else { 3 + side }, _ => match ua + ul { 0 => 0, 1 => 2, _ => 3 + ((r(a) == 5) == (r(l) == 5)) as usize } }
    } else if a.is_some() && l.is_some() { if ca { 1 + 2 * ua } else if cl { 1 + 2 * ul } else { 2 } } else if ca { 4 * ua } else if cl { 4 * ul } else { 2 }
}
