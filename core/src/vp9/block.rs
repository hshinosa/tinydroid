//! The blocks of a picture: how it is divided, what each one is made from, and what is added to that.
use super::entropy::{self as e, Bool, Counts, Packed, Probs};
use super::pixels::{self, Plane, Sample};
use super::tables as t;
use super::{uv_tx, Head, H8, W8};

pub type Mv = [i16; 2];
/// What is known of 8x8 samples
#[derive(Clone, Copy, Default)]
pub struct Mi {
    pub size: u8, pub skip: bool, pub tx: u8, pub seg: u8, pub filter: u8,
    /// 0 to 9 guess from the samples around; 10 on: the nearest motion, the one after that, none, a new one. Of four parts it is the last one's.
    pub mode: u8,
    /// 0: none, from the samples around. The second one is -1 if there is only one.
    pub refs: [i8; 2],
    pub sub: [u8; 4], pub mv: [[Mv; 4]; 2],
}
/// The motion of 8x8 samples, as the next picture needs it
#[derive(Clone, Copy, Default)]
pub struct Motion { pub mv: [Mv; 2], pub refs: [i8; 2] }
/// Another picture, and by how much its size differs: 1 << 14 if it does not
#[derive(Clone, Copy)]
pub struct From<'a, S> { pub planes: [Plane<'a, S>; 3], pub scale: (i64, i64) }
/// A tile: a part of the picture that is packed on its own
#[derive(Clone, Default)]
pub struct Tile { pub b: Bool, pub from: usize, pub to: usize, /* what the blocks to the left have left behind */ pub nz: [[u8; 16]; 3], pub part: [u8; 8], pub pred: [u8; 8] }

/// All there is to know while a picture is made
#[derive(Default)]
pub struct Work {
    pub h: Head, pub p: Probs, pub c: Counts, pub k: Packed, pub cols: usize, pub rows: usize,
    /// 16 lines of blocks of 8x8, again and again
    pub mi: Vec<Mi>,
    /// what the blocks above have left behind
    pub nz: [Vec<u8>; 3], pub part: Vec<u8>, pub pred: Vec<u8>,
    pub now: Vec<Motion>, /* empty if it does not count */ pub was: Vec<Motion>,
    /// the segment of each block of 8x8, before and now
    pub segs: Vec<u8>, pub new: Vec<u8>,
    /// for each segment, brightness and colour, the first coefficient and the others
    pub quant: [[[i32; 2]; 2]; 8],
    pub planes: [(usize, usize); 3],
    pub co: Vec<i32>,
    /// room for the transforms, and for the size of the coefficients that were read
    pub room: Box<Room>,
    /// of a sample; and have the colours half the size?
    pub bits: u32, pub half: bool,
}
pub struct Room { t: [[i32; 1024]; 2], was: [u8; 1024] }
impl Default for Room { fn default() -> Room { Room { t: [[0; 1024]; 2], was: [0; 1024] } } }
/// Partitions, the four ways to divide a square
const DIV: [[u8; 4]; 4] = [[3, 2, 1, 0], [6, 5, 4, 3], [9, 8, 7, 6], [12, 11, 10, 9]];
const W4: [u8; 13] = [1, 1, 2, 2, 2, 4, 4, 4, 8, 8, 8, 16, 16];
const H4: [u8; 13] = [1, 2, 1, 2, 4, 2, 4, 8, 4, 8, 16, 8, 16];
/// 1: sine down the columns, 2: along the lines
const KIND: [u8; 14] = [0, 1, 2, 0, 3, 1, 2, 2, 1, 3, 0, 0, 0, 0];
const BANDS: [u8; 16] = [0, 1, 1, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 5, 5, 5];
const CLASS: [u8; 11] = [0, 1, 2, 3, 3, 4, 4, 5, 5, 5, 5];

impl Work {
    pub fn start(&mut self, tiles: &mut [Tile]) {
        let c = self.cols.next_multiple_of(8);
        self.mi = vec![Mi::default(); 16 * self.cols];
        self.nz = std::array::from_fn(|_| vec![0; c * 2]);
        self.part = vec![0; c];
        self.pred = vec![0; c];
        self.now = vec![Motion::default(); self.cols * self.rows];
        self.new = if self.h.seg.on && self.h.seg.map { vec![0; self.cols * self.rows] } else { vec![] };
        self.co = vec![0; 1024];
        for t in tiles { t.line(); }
    }
    /// 64x64 samples
    pub fn square<S: Sample>(&mut self, d: &[u8], px: &mut [S], from: &[Option<From<S>>; 4], t: &mut Tile, r: usize, c: usize) -> Option<()> { self.divide(d, px, from, t, r, c, 3) }
    #[allow(clippy::too_many_arguments)]
    fn divide<S: Sample>(&mut self, d: &[u8], px: &mut [S], from: &[Option<From<S>>; 4], t: &mut Tile, r: usize, c: usize, n: usize) -> Option<()> {
        if r >= self.rows || c >= self.cols { return Some(()); }
        let (w, half) = (1 << n, 1 << n >> 1);
        let (down, side) = (r + half < self.rows, c + half < self.cols);
        let bit = 8 >> n;
        let ctx = n * 4 + (t.part[r & 7..][..w].iter().any(|v| v & bit != 0) as usize) * 2 + self.part[c..c + w].iter().any(|v| v & bit != 0) as usize;
        let p = if self.h.intra { &t::KF_PART[ctx] } else { &self.p.part[ctx] };
        let k = match (down, side) { (true, true) => t.b.tree(d, &e::PART, p), (false, true) => if t.b.bit(d, p[1]) { 3 } else { 1 }, (true, false) => if t.b.bit(d, p[2]) { 3 } else { 2 }, _ => 3 };
        self.c.part[ctx][k] += 1;
        let size = DIV[n][k];
        if n > 0 && k == 3 {
            for i in 0..4 { self.divide(d, px, from, t, r + (i >> 1) * half, c + (i & 1) * half, n - 1)?; }
            return Some(());
        }
        self.block(d, px, from, t, r, c, size)?;
        if n > 0 && k == 1 && down { self.block(d, px, from, t, r + half, c, size)?; }
        if n > 0 && k == 2 && side { self.block(d, px, from, t, r, c + half, size)?; }
        self.part[c..c + w].fill(15 >> W4[size as usize].trailing_zeros());
        t.part[r & 7..][..w].fill(15 >> H4[size as usize].trailing_zeros());
        Some(())
    }
    fn feature(&self, m: &Mi, k: usize) -> Option<i16> { if self.h.seg.on { self.h.seg.data[m.seg as usize][k] } else { None } }
    #[allow(clippy::too_many_arguments)]
    fn block<S: Sample>(&mut self, d: &[u8], px: &mut [S], from: &[Option<From<S>>; 4], t: &mut Tile, r: usize, c: usize, size: u8) -> Option<()> {
        let s = size as usize;
        let (w, h) = (W8[s] as usize, H8[s] as usize);
        let (vw, vh) = (w.min(self.cols - c), h.min(self.rows - r));
        let mut m = Mi { size, refs: [0, -1], ..Default::default() };
        let row = (r & 15) * self.cols;
        // one after the other: the block above, the one to the left
        let up = if r > 0 { Some(self.mi[(r - 1 & 15) * self.cols + c]) } else { None };
        let left = if c > t.from { Some(self.mi[row + c - 1]) } else { None };
        let g = self.h.seg.clone();
        if g.on {
            if self.h.intra { if g.map { m.seg = t.b.tree(d, &e::SEG, &g.tree) as u8; } } else {
                let old = |me: &Self| if me.segs.is_empty() { 0 } else { (0..vh).flat_map(|y| &me.segs[(r + y) * me.cols + c..][..vw]).fold(7, |a, v| a.min(*v)) };
                if g.map {
                    let same = g.guess && { let p = t.b.bit(d, g.pred[(t.pred[r & 7] + self.pred[c]) as usize]); t.pred[r & 7..][..h].fill(p as u8); self.pred[c..c + w].fill(p as u8); p };
                    m.seg = if same { old(self) } else { t.b.tree(d, &e::SEG, &g.tree) as u8 };
                } else { m.seg = old(self); }
            }
            if g.map { for y in 0..vh { self.new[(r + y) * self.cols + c..][..vw].fill(m.seg); } }
        }
        m.skip = self.feature(&m, 3).is_some() || { let x = up.map_or(0, |m| m.skip as usize) + left.map_or(0, |m| m.skip as usize); let v = t.b.bit(d, self.p.skip[x]); self.c.skip[x][v as usize] += 1; v };
        let inter = !self.h.intra && match self.feature(&m, 2) { Some(v) => v != 0, None => {
            let none = |m: &Mi| m.refs[0] <= 0;
            let x = match (&up, &left) { (Some(a), Some(b)) => if none(a) && none(b) { 3 } else { (none(a) || none(b)) as usize }, (Some(a), _) | (_, Some(a)) => 2 * none(a) as usize, _ => 0 };
            let v = t.b.bit(d, self.p.inter[x]);
            self.c.inter[x][v as usize] += 1;
            v
        } };
        let most = (s / 3).min(3) as u8;
        m.tx = if (!m.skip || !inter) && self.k.tx == 4 && size >= 3 {
            let of = |m: &Mi| if m.skip { most } else { m.tx };
            let (a, b) = match (&up, &left) { (Some(a), Some(b)) => (of(a), of(b)), (Some(a), _) | (_, Some(a)) => (of(a), of(a)), _ => (most, most) };
            let (x, n) = ((a + b > most) as usize, most as usize);
            let v = t.b.tree(d, &e::TX[n], &self.p.tx[n][x]);
            self.c.tx[n][x][v] += 1;
            v as u8
        } else { most.min(self.k.tx).min(3) };
        let mut uv = 0;
        if inter { self.motion(d, t, &mut m, &up, &left, r, c)?; } else {
            let (iw, ih) = (if size < 3 { W4[s] as usize } else { 2 }, if size < 3 { H4[s] as usize } else { 2 });
            for y in (0..2).step_by(ih) { for x in (0..2).step_by(iw) {
                let v = if self.h.intra {
                    let a = if y > 0 { m.sub[x] } else { up.map_or(0, |m| m.sub[2 + x]) };
                    let b = if x > 0 { m.sub[y * 2] } else { left.map_or(0, |m| m.sub[1 + y * 2]) };
                    t.b.tree(d, &e::INTRA, &t::KF_Y[a as usize][b as usize])
                } else {
                    let x = [0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3][s];
                    let v = t.b.tree(d, &e::INTRA, &self.p.y[x]);
                    self.c.y[x][v] += 1;
                    v
                } as u8;
                for i in 0..ih { for k in 0..iw { m.sub[(y + i) * 2 + x + k] = v; } }
                m.mode = v;
            } }
            uv = m.mode as usize;
            let p = if self.h.intra { &t::KF_UV[uv] } else { &self.p.uv[uv] };
            let v = t.b.tree(d, &e::INTRA, p);
            if !self.h.intra { self.c.uv[uv][v] += 1; }
            uv = v;
        }
        let some = self.fill(d, px, from, t, &m, uv as u8, r, c, up.is_some(), left.is_some())?;
        if inter && size >= 3 && !some { m.skip = true; }
        for y in 0..vh { self.mi[(r + y & 15) * self.cols + c..][..vw].fill(m); }
        let k = Motion { mv: [m.mv[0][3], m.mv[1][3]], refs: m.refs };
        for y in 0..vh { self.now[(r + y) * self.cols + c..][..vw].fill(k); }
        Some(())
    }

    /// Which pictures a block is made from, and where from there
    #[allow(clippy::too_many_arguments)]
    fn motion(&mut self, d: &[u8], t: &mut Tile, m: &mut Mi, up: &Option<Mi>, left: &Option<Mi>, r: usize, c: usize) -> Option<()> {
        self.refs(d, t, m, up, left);
        let two = m.refs[1] > 0;
        let n = 1 + two as usize;
        let (mut best, mut near) = ([[0; 2]; 2], [[0; 2]; 2]);
        let mut x = 0;
        for j in 0..n {
            let (l, k) = self.guess(t, m, m.refs[j], None, r, c);
            if j == 0 { x = k; }
            for (i, v) in l.into_iter().enumerate() {
                let far = !self.h.hp || !small(v);
                let v = v.map(|v| if far && v & 1 != 0 { v - v.signum() } else { v });
                let v = self.clamp(m, v, r, c, 156 << 3);
                if i == 0 { best[j] = v; } else { near[j] = v; }
            }
        }
        let x = x as usize % 7;
        let mode = |me: &mut Self, t: &mut Tile| { let v = t.b.tree(d, &e::INTER, &me.p.modes[x]); me.c.modes[x][v] += 1; v as u8 + 10 };
        if self.feature(m, 3).is_some() { m.mode = 12; if m.size < 3 { return None; } } else if m.size >= 3 { m.mode = mode(self, t); }
        m.filter = if self.h.filter == 4 {
            let of = |m: &Option<Mi>| m.filter(|m| m.refs[0] > 0).map_or(3, |m| m.filter);
            let (a, b) = (of(up), of(left));
            let x = if a == b || b == 3 { a } else if a == 3 { b } else { 3 } as usize;
            let v = t.b.tree(d, &e::FILT, &self.p.filt[x]);
            self.c.filt[x][v] += 1;
            v as u8
        } else { self.h.filter };
        if m.size >= 3 {
            for j in 0..n { m.mv[j] = [match m.mode { 10 => best[j], 11 => near[j], 12 => [0; 2], _ => self.read(d, t, best[j]) }; 4]; }
            return Some(());
        }
        let (w, h) = (W4[m.size as usize] as usize, H4[m.size as usize] as usize);
        for y in (0..2).step_by(h) { for x in (0..2).step_by(w) {
            m.mode = mode(self, t);
            let k = y * 2 + x;
            let mut v = [[0; 2]; 2];
            for j in 0..n {
                v[j] = match m.mode {
                    10 | 11 => {
                        let (l, _) = self.guess(t, m, m.refs[j], Some(k), r, c);
                        let b = &m.mv[j];
                        // the parts before this one come first, and none twice
                        let all: &[Mv] = &match k { 0 => [l[0], l[1], l[0], l[0], l[0]], 1 | 2 => [b[0], l[0], l[1], [0; 2], b[0]], _ => [b[2], b[1], b[0], l[0], l[1]] };
                        if m.mode == 10 { all[0] } else if k == 0 { l[1] } else { *all[1..].iter().find(|v| **v != all[0]).unwrap_or(&[0; 2]) }
                    }
                    12 => [0; 2],
                    _ => self.read(d, t, best[j]),
                };
            }
            for j in 0..n { for i in 0..h { for q in 0..w { m.mv[j][k + i * 2 + q] = v[j]; } } }
        } }
        Some(())
    }
    /// Read a new motion: how far it is from the guess.
    fn read(&mut self, d: &[u8], t: &mut Tile, b: Mv) -> Mv {
        let hp = self.h.hp && small(b);
        let j = t.b.tree(d, &e::FOUR, &self.p.joint);
        self.c.joint[j] += 1;
        let mut v = b;
        for i in 0..2 {
            if j & (2 >> i) == 0 { continue; }
            let (p, n, t) = (&self.p, &mut self.c, &mut t.b);
            let sign = t.bit(d, p.sign[i]);
            n.sign[i][sign as usize] += 1;
            let k = t.tree(d, &e::CLASS, &p.class[i]);
            n.class[i][k] += 1;
            let far = if k == 0 {
                let a = t.bit(d, p.class0[i]) as usize;
                n.class0[i][a] += 1;
                let f = t.tree(d, &e::FOUR, &p.fr0[i][a]);
                n.fr0[i][a][f] += 1;
                let h = !hp || t.bit(d, p.hp0[i]);
                n.hp0[i][h as usize] += 1;
                a << 3 | f << 1 | h as usize
            } else {
                let mut a = 0;
                for q in 0..k { let v = t.bit(d, p.bits[i][q]) as usize; n.bits[i][q][v] += 1; a |= v << q; }
                let f = t.tree(d, &e::FOUR, &p.fr[i]);
                n.fr[i][f] += 1;
                let h = !hp || t.bit(d, p.hp[i]);
                n.hp[i][h as usize] += 1;
                (2 << (k + 2)) + (a << 3 | f << 1 | h as usize)
            } as i32 + 1;
            v[i] = (v[i] as i32 + if sign { -far } else { far }) as i16;
        }
        v
    }
    /// So far may a block go beyond the border.
    fn clamp(&self, m: &Mi, v: Mv, r: usize, c: usize, more: i32) -> Mv {
        let one = |v: i16, at: usize, all: usize, n: u8| (v as i32).clamp(-(at as i32 * 64) - more, ((all as i32 - n as i32 - at as i32) * 64 + more).max(-(at as i32 * 64) - more)) as i16;
        [one(v[0], r, self.rows, H8[m.size as usize]), one(v[1], c, self.cols, W8[m.size as usize])]
    }
    /// Two guesses for the motion, from the blocks around and the last picture, and how much these moved
    fn guess(&self, t: &Tile, m: &Mi, f: i8, part: Option<usize>, r: usize, c: usize) -> ([Mv; 2], u8) {
        let (mut l, mut n, mut any, mut count) = ([[0i16; 2]; 2], 0, false, 0);
        let near = &t::NEAR_MV[m.size as usize];
        let at = |k: usize| {
            let (r, c) = (r as i32 + near[k][0] as i32, c as i32 + near[k][1] as i32);
            if r < 0 || r >= self.rows as i32 || c < t.from as i32 || c >= t.to as i32 { None } else { Some(&self.mi[(r as usize & 15) * self.cols + c as usize]) }
        };
        // true if there are two now
        let mut add = |v: Mv| { if n == 0 { l[0] = v; n = 1; false } else if l[0] != v { l[1] = v; n = 2; true } else { false } };
        let bias = |f: i8| self.h.bias[f as usize & 3];
        let other = |refs: [i8; 2], v: [Mv; 2], add: &mut dyn FnMut(Mv) -> bool| {
            let turn = |k: usize| if bias(refs[k]) != bias(f) { v[k].map(|v| v.wrapping_neg()) } else { v[k] };
            refs[0] > 0 && refs[0] != f && add(turn(0)) || refs[1] > 0 && refs[1] != f && v[0] != v[1] && add(turn(1))
        };
        let was = self.was.get(r * self.cols + c);
        'all: {
            let mut done = false;
            for k in 0..2 {
                let q = match at(k) { Some(q) => q, None => continue };
                any = true;
                count += [9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 0, 0, 3, 1][q.mode as usize & 15];
                if done { continue; }
                if let Some(j) = (0..2).find(|j| q.refs[*j] == f) {
                    let i = match part { Some(b) => [[1, 2], [1, 3], [3, 2], [3, 3]][b][(near[k][1] == 0) as usize], None => 3 };
                    done = add(q.mv[j][i]);
                }
            }
            if done { break 'all; }
            for k in 2..8 {
                let q = match at(k) { Some(q) => q, None => continue };
                any = true;
                if let Some(j) = (0..2).find(|j| q.refs[*j] == f) { if add(q.mv[j][3]) { break 'all; } }
            }
            if let Some(q) = was { if let Some(j) = (0..2).find(|j| q.refs[*j] == f) { if add(q.mv[j]) { break 'all; } } }
            if any { for k in 0..8 { if let Some(q) = at(k) { if other(q.refs, [q.mv[0][3], q.mv[1][3]], &mut add) { break 'all; } } } }
            if let Some(q) = was { other(q.refs, q.mv, &mut add); }
        }
        (l.map(|v| self.clamp(m, v, r, c, 128)), t::COUNT_CONTEXT[count as usize])
    }

    fn refs(&mut self, d: &[u8], t: &mut Tile, m: &mut Mi, up: &Option<Mi>, left: &Option<Mi>) {
        if let Some(v) = self.feature(m, 2) { m.refs = [v as i8 & 3, -1]; return; }
        let (fix, var) = (self.k.pair.fixed, self.k.pair.other);
        // without a neighbour, and with one that has no motion
        let (a, b) = (up.map(|m| m.refs), left.map(|m| m.refs));
        let (one, none) = (|r: [i8; 2]| r[1] <= 0, |r: [i8; 2]| r[0] <= 0);
        let two = self.k.refs == 1 || self.k.refs == 2 && {
            let x = match (a, b) {
                (Some(a), Some(b)) => match (one(a), one(b)) { (true, true) => (a[0] == fix) as usize ^ (b[0] == fix) as usize, (true, _) => 2 + (a[0] == fix || none(a)) as usize, (_, true) => 2 + (b[0] == fix || none(b)) as usize, _ => 4 },
                (Some(a), _) | (_, Some(a)) => if one(a) { (a[0] == fix) as usize } else { 3 },
                _ => 1,
            };
            let v = t.b.bit(d, self.p.comp[x]);
            self.c.comp[x][v as usize] += 1;
            v
        };
        if two {
            let k = self.h.bias[fix as usize & 3] as usize;
            let of = |r: [i8; 2]| if one(r) { r[0] } else { r[1 - k] };
            let x = match (a, b) {
                (Some(a), Some(b)) => match (none(a), none(b)) {
                    (true, true) => 2,
                    (false, true) => 1 + 2 * (of(a) != var[1]) as usize,
                    (true, _) => 1 + 2 * (of(b) != var[1]) as usize,
                    _ => {
                        let (p, q) = (of(a), of(b));
                        if p == q && p == var[1] { 0 } else { match (one(a), one(b)) {
                            (true, true) => if p == fix && q == var[0] || q == fix && p == var[0] { 4 } else if p == q { 3 } else { 1 },
                            (false, false) => if p == q { 4 } else { 2 },
                            (s, _) => { let (c, s) = if s { (q, p) } else { (p, q) }; if c == var[1] && s != var[1] { 1 } else if s == var[1] && c != var[1] { 2 } else { 4 } }
                        } }
                    }
                },
                (Some(a), _) | (_, Some(a)) => if none(a) { 2 } else { (if one(a) { 3 } else { 4 }) * (of(a) != var[1]) as usize },
                _ => 2,
            };
            let v = t.b.bit(d, self.p.cref[x]) as usize;
            self.c.cref[x][v] += 1;
            m.refs[k] = fix;
            m.refs[1 - k] = var[v];
            return;
        }
        let has = |r: [i8; 2], f: i8| (r[0] == f || r[1] == f) as usize;
        let x = match (a, b) {
            (Some(a), Some(b)) if !none(a) && !none(b) => match (one(a), one(b)) {
                (true, true) => 2 * has(a, 1) + 2 * has(b, 1),
                (false, false) => 1 + (has(a, 1) | has(b, 1)),
                (s, _) => { let (s, c) = if s { (a, b) } else { (b, a) }; if s[0] == 1 { 3 + has(c, 1) } else { has(c, 1) } }
            },
            (Some(a), Some(b)) if none(a) && none(b) => 2,
            (Some(a), Some(b)) => { let a = if none(a) { b } else { a }; if one(a) { 4 * has(a, 1) } else { 1 + has(a, 1) } }
            (Some(a), _) | (_, Some(a)) => if none(a) { 2 } else if one(a) { 4 * has(a, 1) } else { 1 + has(a, 1) },
            _ => 2,
        };
        let v = t.b.bit(d, self.p.sref[x][0]);
        self.c.sref[x][0][v as usize] += 1;
        m.refs = [1, -1];
        if !v { return; }
        let x = match (a, b) {
            (Some(a), Some(b)) if !none(a) && !none(b) => match (one(a), one(b)) {
                (true, true) => match (a[0] == 1, b[0] == 1) { (true, true) => 3, (true, _) => 4 * has(b, 2), (_, true) => 4 * has(a, 2), _ => 2 * has(a, 2) + 2 * has(b, 2) },
                (false, false) => if a == b { 3 * has(a, 2) } else { 2 },
                (s, _) => { let (s, c) = if s { (a, b) } else { (b, a) }; match s[0] { 2 => 3 + has(c, 2), 3 => has(c, 2), _ => 1 + 2 * has(c, 2) } }
            },
            (Some(a), Some(b)) if none(a) && none(b) => 2,
            (Some(a), Some(b)) => { let a = if none(a) { b } else { a }; if !one(a) { 1 + 2 * has(a, 2) } else if a[0] == 1 { 3 } else { 4 * has(a, 2) } }
            (Some(a), _) | (_, Some(a)) => if none(a) || a[0] == 1 && one(a) { 2 } else if one(a) { 4 * has(a, 2) } else { 3 * has(a, 2) },
            _ => 2,
        };
        let v = t.b.bit(d, self.p.sref[x][1]);
        self.c.sref[x][1][v as usize] += 1;
        m.refs[0] = 2 + v as i8;
    }

    /// The samples of a block. Is anything added to the guess?
    #[allow(clippy::too_many_arguments)]
    fn fill<S: Sample>(&mut self, d: &[u8], px: &mut [S], from: &[Option<From<S>>; 4], t: &mut Tile, m: &Mi, uv: u8, r: usize, c: usize, above: bool, left: bool) -> Option<bool> {
        let inter = m.refs[0] > 0;
        let (w8, h8) = (W8[m.size as usize] as usize, H8[m.size as usize] as usize);
        let mut some = false;
        for p in 0..3 {
            let ss = (p > 0 && (!S::WIDE || self.half)) as usize;
            let (o, st) = self.planes[p];
            let (x0, y0) = (c * 8 >> ss, r * 8 >> ss);
            // how much of the block is in the picture, in samples
            let (vw, vh) = ((w8.min(self.cols - c)) * 8 >> ss, (h8.min(self.rows - r)) * 8 >> ss);
            if inter { for j in 0..1 + (m.refs[1] > 0) as usize {
                let f = from[m.refs[j] as usize & 3].as_ref()?;
                if m.size >= 3 { self.take(px, f, m, m.mv[j][0], p, r, c, (x0, y0), (vw, vh), j > 0); continue; }
                if ss > 0 { let v = std::array::from_fn(|i| { let v: i32 = m.mv[j].iter().map(|v| v[i] as i32).sum(); ((if v < 0 { v - 2 } else { v + 2 }) / 4) as i16 }); self.take(px, f, m, v, p, r, c, (x0, y0), (4, 4), j > 0); continue; }
                for k in 0..4 { self.take(px, f, m, m.mv[j][k], p, r, c, (x0 + (k & 1) * 4, y0 + (k >> 1) * 4), (4, 4), j > 0); }
            } }
            let tx = if ss > 0 { uv_tx(m.size, m.tx) } else { m.tx } as usize;
            let (w4, h4, step) = (w8 * 2 >> ss, h8 * 2 >> ss, 1 << tx);
            let (ax, ly) = (x0 >> 2, y0 >> 2 & (15 >> ss));
            if m.skip { self.nz[p][ax..ax + w4].fill(0); t.nz[p][ly..ly + h4].fill(0); if inter { continue; } }
            let q = self.quant[m.seg as usize][(p > 0) as usize];
            let mut k = 0;
            // where the picture ends, from here
            let (nx, ny) = ((self.cols * 8 >> ss) - x0, (self.rows * 8 >> ss) - y0);
            for y in (0..vh).step_by(4 * step) { for x in (0..vw).step_by(4 * step) {
                let at = o + (y0 + y) * st + x0 + x;
                let mode = if p > 0 { uv } else { m.sub[if m.size < 3 { k & 3 } else { 0 }] };
                k += 1;
                if !inter { pixels::intra(px, at, st, 4 * step, mode, left || x > 0, above || y > 0, tx == 0 && x / 4 + 1 < w4, nx - x, ny - y, self.bits); }
                if m.skip { continue; }
                let kind = if p > 0 || tx == 3 || inter || self.h.lossless { 0 } else { KIND[mode as usize] };
                let (a, l) = (ax + x / 4, ly + y / 4);
                // behind the border there is nothing
                let (na, nl) = (step.min((nx - x) / 4), step.min((ny - y) / 4));
                let ctx = self.nz[p][a..a + na].iter().any(|v| *v != 0) as usize + t.nz[p][l..l + nl].iter().any(|v| *v != 0) as usize;
                let (n, seen) = tokens(&mut t.b, d, &self.p.coef[tx][(p > 0) as usize][inter as usize], &mut self.c, (tx, (p > 0) as usize, inter as usize), kind, ctx, q, S::more(self.bits), &mut self.room.was, (&mut self.co[..]).try_into().unwrap());
                if n > 0 { some = true; pixels::residue(px, at, st, (&mut self.co[..]).try_into().unwrap(), &mut self.room.t, tx + 2, if self.h.lossless { 4 } else { kind }, seen, self.bits); }
                self.nz[p][a..a + step].fill((n > 0) as u8);
                t.nz[p][l..l + step].fill((n > 0) as u8);
            } }
            if !m.skip {
                // what lies behind the border was not there at all
                let (a, l) = (vw.next_multiple_of(4 * step) / 4, vh.next_multiple_of(4 * step) / 4);
                if a < w4 { self.nz[p][ax + a..ax + w4].fill(0); }
                if l < h4 { t.nz[p][ly + l..ly + h4].fill(0); }
            }
        }
        Some(some)
    }
    /// Make a part of a block from another picture.
    #[allow(clippy::too_many_arguments)]
    fn take<S: Sample>(&self, px: &mut [S], f: &From<S>, m: &Mi, v: Mv, p: usize, r: usize, c: usize, (x, y): (usize, usize), (w, h): (usize, usize), second: bool) {
        let ss = (p > 0 && (!S::WIDE || self.half)) as i32;
        let one = |v: i16, at: usize, all: usize, n: u8| {
            let far = (4 + (n as i32 * 8 >> ss)) << 4;
            (2 * v as i32 >> ss).min(((all as i32 - n as i32 - at as i32) * 128 >> ss) + far - 16).max((-(at as i32 * 128) >> ss) - far)
        };
        let (vy, vx) = (one(v[0], r, self.rows, H8[m.size as usize]), one(v[1], c, self.cols, W8[m.size as usize]));
        let (mut at, mut step) = (((x as i32) * 16 + vx, (y as i32) * 16 + vy), (16, 16));
        if f.scale != (1 << 14, 1 << 14) {
            let one = |x: usize, v: i32, s: i64| (((x as i64 * s >> 14) << 4) + (v as i64 * s >> 14) + ((16 * ((x as i64) << ss) * s >> 14) & 15)) as i32;
            at = (one(x, vx, f.scale.0), one(y, vy, f.scale.1));
            step = ((16 * f.scale.0 >> 14) as i32, (16 * f.scale.1 >> 14) as i32);
        }
        let (o, st) = self.planes[p];
        let d = &mut px[o + y * st + x..];
        if second { let mut t = [S::default(); 4096]; pixels::fetch(&mut t, 64, &f.planes[p], at.0, at.1, step, w, h, m.filter, self.bits); pixels::mean(d, st, &t, w, h); }
        else { pixels::fetch(d, st, &f.planes[p], at.0, at.1, step, w, h, m.filter, self.bits); }
    }
}
impl Tile { pub fn line(&mut self) { self.nz = Default::default(); self.part = [0; 8]; self.pred = [0; 8]; } }
/// Is it so short that it is told to an eighth of a sample?
fn small(v: Mv) -> bool { v.iter().all(|v| (*v as i32).abs() >> 3 < 8) }

/// Read the coefficients of a transform. How many places there are up to the last one, and all bits of the numbers of these places (line * width + column)
#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn tokens(b: &mut Bool, d: &[u8], p: &[[[u8; 3]; 6]; 6], c: &mut Counts, (tx, uv, inter): (usize, usize, usize), kind: u8, mut ctx: usize, q: [i32; 2], more_bits: u32, was: &mut [u8; 1024], co: &mut [i32; 1024]) -> (usize, usize) {
    let (l, n) = (tx + 2, 4 << tx);
    let scan: &[u16] = match (tx, kind) { (0, 1) => &t::R4, (0, 2) => &t::C4, (0, _) => &t::S4, (1, 1) => &t::R8, (1, 2) => &t::C8, (1, _) => &t::S8, (2, 1) => &t::R16, (2, 2) => &t::C16, (2, _) => &t::S16, _ => &t::S32 };
    let (counts, more) = (&mut c.coef[tx][uv][inter], &mut c.more[tx][uv][inter]);
    was[..n * n].fill(0);
    let (mut i, mut seen, mut ask) = (0, 0, true);
    while i < scan.len() {
        let pos = scan[i] as usize & 1023;
        let band = if tx == 0 { BANDS[i & 15] } else { match i { 0 => 0, 1..=2 => 1, 3..=5 => 2, 6..=9 => 3, 10..=20 => 4, _ => 5 } } as usize;
        if i > 0 {
            let (y, x) = (pos >> l, pos & (n - 1));
            let (a, b) = (was[pos.wrapping_sub(n) & 1023], was[pos.wrapping_sub(1) & 1023]);
            let (a, b) = if y > 0 && x > 0 { match kind { 2 => (a, a), 1 => (b, b), _ => (a, b) } } else if y > 0 { (a, a) } else { (b, b) };
            ctx = (1 + a + b >> 1) as usize;
        }
        let (p, n) = (&p[band][ctx], &mut counts[band][ctx]);
        if ask { let v = b.bit(d, p[0]); more[band][ctx][v as usize] += 1; if !v { break; } }
        i += 1;
        if !b.bit(d, p[1]) { n[0] += 1; ask = false; continue; }
        ask = true;
        let (v, k) = if !b.bit(d, p[2]) { n[1] += 1; (1, 1) } else {
            n[2] += 1;
            let x = (p[2] as usize).max(1) - 1;
            let (r, s) = (&t::PARETO[x / 2], &t::PARETO[(x / 2 + 1).min(127)]);
            let q = |i: usize| if x & 1 == 0 { r[i] } else { (r[i] as u32 + s[i] as u32 >> 1) as u8 };
            // two to four, or a range that the bits after it tell exactly
            if !b.bit(d, q(0)) { if !b.bit(d, q(1)) { (2, 2) } else { (3 + b.bit(d, q(2)) as i32, 3) } } else {
                let k = if !b.bit(d, q(3)) { 1 + b.bit(d, q(4)) as usize } else if !b.bit(d, q(5)) { 3 + b.bit(d, q(6)) as usize } else { 5 + b.bit(d, q(7)) as usize };
                let v = if k == 6 { (0..more_bits).fold(0, |a, _| a << 1 | b.bit(d, 255) as i32) } else { 0 };
                let v = t::CAT[k][..[0, 1, 2, 3, 4, 5, 14][k]].iter().fold(v, |a, p| a << 1 | b.bit(d, *p) as i32);
                (v + [0, 5, 7, 11, 19, 35, 67][k], 4 + k)
            }
        };
        was[pos] = CLASS[k];
        let v = v.wrapping_mul(q[(i > 1) as usize]) >> (tx == 3) as i32;
        // the transform wants them by columns
        co[(pos & (4 << tx) - 1) << l | pos >> l] = if b.bit(d, 128) { -v } else { v };
        seen |= pos;
    }
    (i, seen)
}
