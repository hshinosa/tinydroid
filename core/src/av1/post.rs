//! What happens to a picture when all its blocks are there: the edges between them become softer, what rings around lines goes away, it may become wider, and at last units of it are made more like the original.
use super::block::{units, Mi};
use super::head::Head;
use super::tables::*;
use super::{Sample, TX_H, TX_W};

type L = [i16; 8];
#[inline(always)] fn each(f: impl Fn(usize) -> i16) -> L { std::array::from_fn(f) }
#[inline(always)] fn far(a: &L, b: &L) -> L { each(|i| (a[i] - b[i]).abs()) }

/// How a unit is restored
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Unit { #[default] None, /* down, then along */ Wiener([[i8; 3]; 2]), Guided(u8, [i8; 2]) }
/// All that has to be known of a picture
pub struct Post<'a> {
    pub h: &'a Head, pub bits: u32, pub mono: bool, pub planes: [(usize, usize); 3],
    pub grid: &'a [u32], pub mi: &'a [Mi], /* the transforms, of the brightness and of the colours */ pub tx: [&'a [u8]; 2],
    /// for each 64x64: which of the strengths; -1: none
    pub cdef: &'a [i8], pub units: &'a [Vec<Unit>; 3],
}

/// One edge of `n` samples. kind: up to 4 samples count, 6, 8 or 14
#[allow(clippy::too_many_arguments)]
fn edge<S: Sample>(px: &mut [S], o: usize, over: usize, along: usize, n: usize, kind: u8, lvl: i16, sharp: u8, bits: u32) {
    let k = S::more(bits);
    let limit = { let v = lvl >> if sharp > 4 { 2 } else { (sharp > 0) as i16 }; if sharp > 0 { v.min(9 - sharp as i16) } else { v }.max(1) };
    let (most, high, limit, one) = (2 * (lvl + 2) + limit << k, lvl >> 4 << k, limit << k, 1 << k);
    let reach = if kind == 3 { 8 } else { 4 };
    let from = o - reach * over;
    // v[8] is the first one behind the edge
    let mut v = [[0i16; 8]; 16];
    if along == 1 { for i in 0..2 * reach { let s: &[S; 8] = px[from + i * over..][..8].try_into().unwrap(); v[8 - reach + i] = each(|k| s[k].int() as i16); } }
    else { for k in 0..n { let s = &px[from + k * along..][..2 * reach]; for i in 0..2 * reach { v[8 - reach + i][k] = s[i].int() as i16; } } }
    let [_, p6, p5, p4, p3, p2, p1, p0, q0, q1, q2, q3, q4, q5, q6, _] = &v;
    let (dp, dq, e, f) = (far(p1, p0), far(q1, q0), far(p0, q0), far(p1, q1));
    let mut worst = each(|i| dp[i].max(dq[i]));
    if kind > 0 { let (a, b) = (far(p2, p1), far(q2, q1)); worst = each(|i| worst[i].max(a[i]).max(b[i])); }
    if kind > 1 { let (a, b) = (far(p3, p2), far(q3, q2)); worst = each(|i| worst[i].max(a[i]).max(b[i])); }
    let on = each(|i| -((worst[i] <= limit && e[i] * 2 + f[i] / 2 <= most && i < n) as i16));
    if on == [0; 8] { return; }
    let hev = each(|i| -((dp[i].max(dq[i]) > high) as i16));
    let c8 = |v: i16| v.clamp(-128 << k, (128 << k) - 1);
    let base = each(|i| c8((c8(p1[i] - q1[i]) & hev[i]) + 3 * (q0[i] - p0[i])));
    let (f1, f2) = (each(|i| c8(base[i] + 4) >> 3), each(|i| c8(base[i] + 3) >> 3));
    let f3 = each(|i| (f1[i] + 1 >> 1) & !hev[i]);
    let ch = |v: i16| v.clamp(0, (256 << k) - 1);
    let mut out = v;
    out[6] = each(|i| ch(p1[i] + f3[i])); out[7] = each(|i| ch(p0[i] + f2[i]));
    out[8] = each(|i| ch(q0[i] - f1[i])); out[9] = each(|i| ch(q1[i] - f3[i]));
    let mut wide = 2;
    if kind > 0 {
        let (a, b) = (far(p2, p0), far(q2, q0));
        let mut worst = each(|i| dp[i].max(dq[i]).max(a[i]).max(b[i]));
        if kind > 1 { let (a, b) = (far(p3, p0), far(q3, q0)); worst = each(|i| worst[i].max(a[i]).max(b[i])); }
        let flat = each(|i| on[i] & -((worst[i] <= one) as i16));
        if flat != [0; 8] {
            if kind == 1 { smooth::<2, 1>(&v, &mut out, &flat); } else {
                wide = 3;
                smooth::<3, 0>(&v, &mut out, &flat);
                if kind > 2 {
                    let (a, b, c, d, e, f) = (far(p6, p0), far(q6, q0), far(p5, p0), far(q5, q0), far(p4, p0), far(q4, q0));
                    let flat = each(|i| flat[i] & -((a[i].max(b[i]).max(c[i]).max(d[i]).max(e[i]).max(f[i]) <= one) as i16));
                    if flat != [0; 8] { wide = 6; smooth::<6, 1>(&v, &mut out, &flat); }
                }
            }
        }
    }
    for i in 8 - wide..8 + wide { out[i] = each(|k| out[i][k] & on[k] | v[i][k] & !on[k]); }
    if along == 1 { for i in 8 - wide..8 + wide { let d: &mut [S; 8] = (&mut px[o + i * over - 8 * over..][..8]).try_into().unwrap(); for k in 0..8 { d[k] = S::of(out[i][k] as i32); } } }
    else { for k in 0..n { let d = &mut px[o + k * along - wide..][..2 * wide]; for i in 0..2 * wide { d[i] = S::of(out[8 - wide + i][k] as i32); } } }
}
/// The mean of the N samples before and behind each one; those that are at most M away count twice.
#[inline(always)]
fn smooth<const N: usize, const M: usize>(v: &[L; 16], out: &mut [L; 16], flat: &L) {
    // the outermost one stands for all behind it
    let at = |i: isize| &v[(8 + i.clamp(-(N as isize) - 1, N as isize)) as usize];
    let (n, m) = (N as isize, M as isize);
    let sh = if N == 6 { 4 } else { 3 };
    let mut sum = [1i16 << sh >> 1; 8];
    for j in -n..=n { let a = at(j - n); for k in 0..8 { sum[k] += a[k]; } }
    for i in -n..n {
        let mut all = sum;
        for j in -m..=m { let a = at(i + j); for k in 0..8 { all[k] += a[k]; } }
        let d = &mut out[(8 + i) as usize];
        for k in 0..8 { d[k] = all[k] >> sh & flat[k] | d[k] & !flat[k]; }
        let (a, b) = (at(i + n + 1), at(i - n));
        for k in 0..8 { sum[k] += a[k] - b[k]; }
    }
}

/// What is not there: more than any sample, and too far from all of them to count
const NONE: i16 = 0x4000;
/// Room for the work, so that it is not made anew for each picture
#[derive(Default)]
pub struct Room { near: [Vec<i16>; 3], keep: [Vec<i16>; 3], wide: Vec<i16>, sums: Vec<i32>, lines: [Vec<u16>; 3] }

impl Post<'_> {
    fn size(&self, p: usize) -> (usize, usize) { let s = (p > 0) as usize; (self.h.upw + s >> s, self.h.h + s >> s) }
    fn count(&self) -> usize { if self.mono { 1 } else { 3 } }
    /// A part of the work: the edges of 64 lines. All of them have to be done before the rest.
    pub fn edges<S: Sample>(&self, px: &mut [S], row: usize) {
        let (h, cols) = (self.h, self.h.cols);
        if h.lf.level[..2] == [0; 2] { return; }
        for p in 0..self.count() {
            if p > 0 && h.lf.level[p + 1] == 0 { continue; }
            let s = (p > 0) as usize;
            let (tx, tcols) = (self.tx[s], cols + s >> s);
            let (o, st) = self.planes[p];
            // of the picture, not of the blocks
            let (right, end) = (h.w.div_ceil(4).min(cols), (row + 16).min(h.h.div_ceil(4)).min(h.rows));
            for down in [false, true] {
                let level = if p > 0 { p + 1 } else { down as usize };
                let one = |r: usize, c: usize| -> Option<(u8, i16)> {
                    let (row, col) = (r | s, c | s);
                    let at = row * cols + col;
                    let t = tx[(r >> s) * tcols + (c >> s)] as usize;
                    let (size, pos, back, tback) = if down { (TX_H[t], r >> s, cols << s, tcols) } else { (TX_W[t], c >> s, 1 << s, 1) };
                    if pos == 0 || pos & (1 << size >> 2) - 1 != 0 { return None; }
                    let (a, b) = (self.grid[at], self.grid[at - back]);
                    let m = &self.mi[a as usize];
                    if a == b && m.skip && !m.intra { return None; }
                    let u = tx[(r >> s) * tcols + (c >> s) - tback] as usize;
                    let size = size.min(if down { TX_H[u] } else { TX_W[u] });
                    let lvl = match m.level[level] { 0 => self.mi[b as usize].level[level], l => l };
                    if lvl == 0 { return None; }
                    Some((if size == 2 { 0 } else if s > 0 { 1 } else { size.min(4) - 1 }, lvl as i16))
                };
                let mut put = |r: usize, c: usize, n: usize, (kind, lvl): (u8, i16)| {
                    let at = o + (r * 4 >> s) * st + (c * 4 >> s);
                    let (over, along) = if down { (st, 1) } else { (1, st) };
                    edge(px, at, over, along, n, kind, lvl, h.lf.sharp, self.bits);
                };
                // two that are alike and next to each other are done at once
                if down { for r in (row..end).step_by(1 << s) {
                    let mut c = 0;
                    while c < right { let a = one(r, c); let two = a.is_some() && c + (1 << s) < right && one(r, c + (1 << s)) == a; if let Some(a) = a { put(r, c, if two { 8 } else { 4 }, a); } c += if two { 2 << s } else { 1 << s }; }
                } } else { for c in (0..right).step_by(1 << s) {
                    let mut r = row;
                    while r < end { let a = one(r, c); let two = a.is_some() && r + (1 << s) < end && one(r + (1 << s), c) == a; if let Some(a) = a { put(r, c, if two { 8 } else { 4 }, a); } r += if two { 2 << s } else { 1 << s }; }
                } }
            }
        }
    }
    fn restored(&self) -> bool { self.h.lr != [0; 3] }
    /// The lines next to the borders of the stripes are used as they are now, before the ringing is taken away.
    pub fn save<S: Sample>(&self, px: &[S], m: &mut Room) {
        for l in &mut m.lines { l.clear(); }
        if !self.restored() { return; }
        let mut wide = vec![S::default(); if self.h.superres() { self.h.upw } else { 0 }];
        for p in 0..self.count() {
            if self.h.lr[p] == 0 { continue; }
            let s = (p > 0) as usize;
            let (w, h) = self.size(p);
            let (o, st) = self.planes[p];
            for b in (56 >> s..h).step_by(64 >> s) { for y in b - 2..b + 2 {
                let l = &px[o + y.min(h - 1) * st..];
                let l = if self.h.superres() { self.wider(l, &mut wide[..w], s); &wide[..] } else { l };
                m.lines[p].extend(l[..w].iter().map(|v| v.int() as u16));
            } }
        }
    }
    /// Eight lines of blocks without what rings around the lines in them
    pub fn cdef<S: Sample>(&self, px: &mut [S], row: usize, m: &mut Room) {
        if self.h.cdef.iter().all(|c| *c == [0; 4]) { return; }
        let (cols, k) = (self.h.cols, S::more(self.bits));
        let mut have = false;
        for p in 0..self.count() {
            let s = (p > 0) as usize;
            let (o, st) = self.planes[p];
            let (w, h) = (cols * 4 >> s, 8 >> s);
            let o = o + (row * 4 >> s) * st;
            let line = w + 16;
            let (near, keep) = (&mut m.near[p], &mut m.keep[p]);
            near.resize(line * 12, NONE);
            keep.resize(w * 2, 0);
            // two lines from above as they were, ours and two from below
            for y in 0..h + 4 {
                let d = &mut near[y * line..][..line];
                if row == 0 && y < 2 || y >= h + 2 && row + 2 >= self.h.rows { d.fill(NONE); continue; }
                d[..8].fill(NONE);
                d[8 + w..].fill(NONE);
                if y < 2 { d[8..][..w].copy_from_slice(&keep[y * w..][..w]); } else { for (d, s) in d[8..][..w].iter_mut().zip(&px[o + (y - 2) * st..][..w]) { *d = s.int() as i16; } }
            }
            for y in 0..2 { keep[y * w..][..w].copy_from_slice(&near[(h + y) * line + 8..][..w]); }
        }
        for c in (0..cols).step_by(2) {
            if c & 15 == 0 { have = self.cdef[(row >> 4) * cols.div_ceil(16) + (c >> 4)] >= 0; }
            if !have { continue; }
            let set = &self.h.cdef[(self.cdef[(row >> 4) * cols.div_ceil(16) + (c >> 4)] as usize).min(self.h.cdef.len() - 1)];
            let at = row * cols + c;
            if *set == [0; 4] || [at, at + 1, at + cols, at + cols + 1].iter().all(|i| self.mi[self.grid[*i] as usize].skip) { continue; }
            let (dir, var) = if set[0] | set[2] > 0 { direction(&m.near[0][2 * (cols * 4 + 16) + 8 + c * 4..], cols * 4 + 16, k) } else { (0, 0) };
            for p in 0..self.count() {
                let s = (p > 0) as usize;
                let (mut first, second) = ((set[2 * s] as i16) << k, (set[2 * s + 1] as i16) << k);
                let d = if first == 0 { 0 } else { dir };
                if p == 0 && first > 0 { first = if var > 0 { let v = var >> 6; first * (4 + if v > 0 { v.ilog2().min(12) as i16 } else { 0 }) + 8 >> 4 } else { 0 }; }
                if first | second == 0 { continue; }
                let line = (cols * 4 >> s) + 16;
                let (o, st) = self.planes[p];
                let o = o + (row * 4 >> s) * st + (c * 4 >> s);
                ring(&mut px[o..], st, &m.near[p], 2 * line + 8 + (c * 4 >> s), line, 8 >> s, first, second, self.h.damp as u32 + k - s as u32, d, k);
            }
        }
    }
    /// One line of samples, made wider
    fn wider<S: Sample>(&self, s: &[S], d: &mut [S], ss: usize) {
        let (from, to) = (self.h.w + ss >> ss, self.h.upw + ss >> ss);
        let last = (self.h.cols * 4 >> ss) as i32 - 1;
        let top = S::top(self.bits);
        let step = ((from << 14) + to / 2) / to;
        let err = (to * step) as i32 - (from << 14) as i32;
        let first = (-(((to - from) << 13) as i32) + to as i32 / 2) / to as i32 + 128 - err / 2 & 16383;
        for x in 0..to {
            let at = first + (x * step) as i32 - 16384;
            let (i, f) = (at >> 14, &UPSCALE[(at & 16383) as usize >> 8]);
            let sum: i32 = if i >= 3 && i + 4 <= last { s[i as usize - 3..][..8].iter().zip(f).map(|(s, f)| s.int() * *f as i32).sum() } else { (0..8).map(|k| s[(i + k - 3).clamp(0, last) as usize].int() * f[k as usize] as i32).sum() };
            d[x] = S::of((sum + 64 >> 7).clamp(0, top));
        }
    }
    pub fn superres<S: Sample>(&self, px: &mut [S]) {
        if !self.h.superres() { return; }
        let mut was = vec![S::default(); self.h.cols * 4];
        for p in 0..self.count() {
            let s = (p > 0) as usize;
            let ((w, h), (o, st), n) = (self.size(p), self.planes[p], self.h.cols * 4 >> s);
            for y in 0..h { let l = &mut px[o + y * st..]; was[..n].copy_from_slice(&l[..n]); self.wider(&was, &mut l[..w], s); }
        }
    }
    /// One stripe of 64 lines, the first one has 56
    pub fn restore<S: Sample>(&self, px: &mut [S], stripe: usize, m: &mut Room) {
        if !self.restored() { return; }
        for p in 0..self.count() {
            if self.h.lr[p] == 0 { continue; }
            let s = (p > 0) as usize;
            let ((w, h), (o, st), size) = (self.size(p), self.planes[p], 1usize << self.h.lrsize[p]);
            let from = (stripe * 64).saturating_sub(8) >> s;
            let to = (stripe * 64 + 56 >> s).min(h);
            if from >= to { continue; }
            let (cols, rows) = (units(size, w), units(size, h));
            let r = ((from + (8 >> s)) / size).min(rows - 1);
            let row = &self.units[p][r * cols..][..cols];
            if row.iter().all(|u| *u == Unit::None) { continue; }
            // all lines it needs, and three samples more on each side
            let (n, line) = (to - from, w + 16);
            m.wide.resize(line * (64 + 6), 0);
            for y in 0..n + 6 {
                let at = (from + y).saturating_sub(3).min(h - 1);
                let d = &mut m.wide[y * line..][..line];
                let far = |b: usize, i: usize| &m.lines[p][(b * 4 + i) * w..][..w];
                if at < from { for (d, s) in d[3..].iter_mut().zip(far(stripe - 1, (at + 2).saturating_sub(from))) { *d = *s as i16; } }
                else if at >= to { for (d, s) in d[3..].iter_mut().zip(far(stripe, 2 + (at - to).min(1))) { *d = *s as i16; } }
                else { for (d, s) in d[3..].iter_mut().zip(&px[o + at * st..][..w]) { *d = s.int() as i16; } }
                let (a, b) = (d[3], d[2 + w]);
                d[..3].fill(a);
                d[3 + w..].fill(b);
            }
            for (i, u) in row.iter().enumerate() {
                let (a, b) = (i * size, if i + 1 == cols { w } else { (i + 1) * size });
                let d = &mut px[o + from * st + a..];
                match u {
                    Unit::None => {}
                    Unit::Wiener(f) => wiener(d, st, &m.wide[a..], line, b - a, n, f, &mut m.sums, self.bits),
                    Unit::Guided(set, k) => guided(d, st, &m.wide[a..], line, b - a, n, &SGR[*set as usize & 15], k, &mut m.sums, self.bits),
                }
            }
        }
    }
}
/// Which way the lines in 8x8 samples go, and how clearly they do
fn direction(s: &[i16], st: usize, k: u32) -> (usize, i32) {
    const DIV: [i32; 9] = [0, 840, 420, 280, 210, 168, 140, 120, 105];
    let mut p = [[0i32; 16]; 8];
    for i in 0..8 {
        let l: &[i16; 8] = s[i * st..][..8].try_into().unwrap();
        for j in 0..8 {
            let x = (l[j] >> k) as i32 - 128;
            p[0][i + j] += x; p[1][i + j / 2] += x; p[2][i] += x; p[3][3 + i - j / 2] += x;
            p[4][7 + i - j] += x; p[5][3 - i / 2 + j] += x; p[6][j] += x; p[7][i / 2 + j] += x;
        }
    }
    let q = |i: usize, j: usize| p[i][j] * p[i][j];
    let mut cost = [0; 8];
    for i in [2, 6] { cost[i] = (0..8).map(|j| q(i, j)).sum::<i32>() * DIV[8]; }
    for i in [0, 4] { cost[i] = (0..7).map(|j| (q(i, j) + q(i, 14 - j)) * DIV[j + 1]).sum::<i32>() + q(i, 7) * DIV[8]; }
    for i in [1, 3, 5, 7] { cost[i] = (0..5).map(|j| q(i, 3 + j)).sum::<i32>() * DIV[8] + (0..3).map(|j| (q(i, j) + q(i, 10 - j)) * DIV[2 * j + 2]).sum::<i32>(); }
    let mut best = (0, 0);
    for (i, c) in cost.iter().enumerate() { if *c > best.1 { best = (i, *c); } }
    (best.0, best.1 - cost[best.0 + 4 & 7] >> 10)
}
/// A block of n x n samples is made smoother in the direction `dir` and across it.
#[allow(clippy::too_many_arguments)]
fn ring<S: Sample>(d: &mut [S], st: usize, s: &[i16], o: usize, line: usize, n: usize, first: i16, second: i16, damp: u32, dir: usize, k: u32) {
    let shift = |v: i16| if v > 0 { damp.saturating_sub(v.ilog2()) } else { 0 };
    let at = |dir: usize, k: usize| { let [y, x] = SWEEP[dir & 7][k]; (y as isize * line as isize + x as isize) as usize };
    let t = if first >> k & 1 == 0 { [4, 2] } else { [3, 3] };
    // the samples that count, how much, and which strength it is; there is another one opposite of each
    let taps = [(at(dir, 0), t[0]), (at(dir, 1), t[1]), (at(dir + 2, 0), 2), (at(dir + 6, 0), 2), (at(dir + 2, 1), 1), (at(dir + 6, 1), 1)];
    let (taps, both) = match (first > 0, second > 0) { (true, false) => (&taps[..2], false), (false, _) => (&taps[2..], false), _ => (&taps[..], true) };
    let one = first > 0;
    let r = (first, shift(first), second, shift(second));
    let mut out = [[0i16; 8]; 8];
    #[cfg(target_arch = "x86_64")] lanes::ring(s, o, line, n, taps, one, both, r, &mut out);
    #[cfg(not(target_arch = "x86_64"))] ring_plain(s, o, line, n, taps, one, both, r, &mut out);
    for y in 0..n { let d = &mut d[y * st..][..n]; for i in 0..n { d[i] = S::of(out[y][i & 7] as i32); } }
}
/// one: the first two are of the first strength; both: there are others too, and only then the result can be more than all of them
#[cfg(any(test, not(target_arch = "x86_64")))]
#[allow(clippy::too_many_arguments)]
fn ring_plain(s: &[i16], o: usize, line: usize, n: usize, taps: &[(usize, i16)], one: bool, both: bool, (first, sf, second, ss): (i16, u32, i16, u32), out: &mut [[i16; 8]; 8]) {
    for y in 0..n {
        let o = o + y * line;
        let x: L = s[o..][..8].try_into().unwrap();
        let (mut sum, mut max, mut min) = ([0i16; 8], x, x);
        for (k, (at, tap)) in taps.iter().enumerate() {
            let (most, shift) = if one && k < 2 { (first, sf) } else { (second, ss) };
            for at in [o.wrapping_add(*at), o.wrapping_sub(*at)] {
                let v: &L = s[at..][..8].try_into().unwrap();
                for i in 0..8 {
                    let e = v[i] - x[i];
                    let a = e.abs();
                    let c = (most - (a >> shift)).max(0).min(a);
                    sum[i] += tap * if e < 0 { -c } else { c };
                    max[i] = max[i].max(if v[i] == NONE { 0 } else { v[i] });
                    min[i] = min[i].min(v[i]);
                }
            }
        }
        out[y] = each(|i| { let v = x[i] + (8 + sum[i] - (sum[i] < 0) as i16 >> 4); if both { v.min(max[i]).max(min[i]) } else { v } });
    }
}
#[cfg(target_arch = "x86_64")]
mod lanes {
    use super::{L, NONE};
    use std::arch::x86_64::*;
    #[inline(always)] fn load(s: &[i16], at: usize) -> __m128i { let v: &L = s[at..][..8].try_into().unwrap(); unsafe { _mm_loadu_si128(v.as_ptr() as *const __m128i) } }
    // SSE4.1 at most: this program is built for processors that have it (.cargo/config.toml)
    #[allow(clippy::too_many_arguments)]
    pub fn ring(s: &[i16], o: usize, line: usize, n: usize, taps: &[(usize, i16)], one: bool, both: bool, (first, sf, second, ss): (i16, u32, i16, u32), out: &mut [L; 8]) { unsafe {
        let r = [(first, sf), (second, ss)].map(|(m, s)| (_mm_set1_epi16(m), _mm_cvtsi32_si128(s as i32)));
        let none = _mm_set1_epi16(NONE);
        for (y, out) in out.iter_mut().enumerate().take(n) {
            let o = o + y * line;
            let x = load(s, o);
            let (mut sum, mut max, mut min) = (_mm_setzero_si128(), x, x);
            for (k, (at, tap)) in taps.iter().enumerate() {
                let (most, shift) = r[!(one && k < 2) as usize];
                let mut add = |at: usize| {
                    let v = load(s, at);
                    if both { min = _mm_min_epi16(min, v); max = _mm_max_epi16(max, _mm_andnot_si128(_mm_cmpeq_epi16(v, none), v)); }
                    let e = _mm_sub_epi16(v, x);
                    let a = _mm_abs_epi16(e);
                    _mm_sign_epi16(_mm_min_epi16(_mm_subs_epu16(most, _mm_srl_epi16(a, shift)), a), e)
                };
                let two = _mm_add_epi16(add(o.wrapping_add(*at)), add(o.wrapping_sub(*at)));
                sum = _mm_add_epi16(sum, _mm_mullo_epi16(two, _mm_set1_epi16(*tap)));
            }
            let mut v = _mm_add_epi16(x, _mm_srai_epi16::<4>(_mm_add_epi16(_mm_add_epi16(sum, _mm_set1_epi16(8)), _mm_srai_epi16::<15>(sum))));
            if both { v = _mm_max_epi16(_mm_min_epi16(v, max), min); }
            _mm_storeu_si128(out.as_mut_ptr() as *mut __m128i, v);
        }
    } }
}
#[allow(clippy::too_many_arguments)]
fn wiener<S: Sample>(d: &mut [S], st: usize, s: &[i16], line: usize, w: usize, h: usize, f: &[[i8; 3]; 2], t: &mut Vec<i32>, bits: u32) {
    let (top, bits) = (S::top(bits), 8 + S::more(bits));
    let whole = |c: [i8; 3]| { let c = c.map(|v| v as i32); [c[0], c[1], c[2], 128 - 2 * (c[0] + c[1] + c[2])] };
    let (v, l) = (whole(f[0]), whole(f[1]));
    let (low, high) = (-(1 << bits + 3), (1 << bits + 5) - 1 - (1 << bits + 3));
    t.resize(w * (h + 6), 0);
    for y in 0..h + 6 {
        let s: [&[i16]; 7] = std::array::from_fn(|i| &s[y * line + i..][..w]);
        let t = &mut t[y * w..][..w];
        for x in 0..w { let a = |i: usize| s[i][x] as i32; t[x] = ((a(0) + a(6)) * l[0] + (a(1) + a(5)) * l[1] + (a(2) + a(4)) * l[2] + a(3) * l[3] + 4 >> 3).clamp(low, high); }
    }
    for y in 0..h {
        let t: [&[i32]; 7] = std::array::from_fn(|i| &t[(y + i) * w..][..w]);
        let d = &mut d[y * st..][..w];
        for x in 0..w { d[x] = S::of(((t[0][x] + t[6][x]) * v[0] + (t[1][x] + t[5][x]) * v[1] + (t[2][x] + t[4][x]) * v[2] + t[3][x] * v[3] + 1024 >> 11).clamp(0, top)); }
    }
}
/// a: how much a sample differs from what is around it, b: the mean of what is around it, each with its weight. For the block and one more on all sides; R: so many samples on each side count.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn boxes<const R: usize>(s: &[i16], line: usize, w: usize, h: usize, eps: u8, a: &mut [i32], b: &mut [i32], t: &mut [i32], more: u32) {
    let side = 2 * R + 1;
    let n = (side * side) as u32;
    let scale = ((1u32 << 20) + n * n * eps as u32 / 2) / (n * n * eps as u32);
    let part = (4096 + n / 2) / n;
    let (sq, su) = t.split_at_mut((w + 2) * 70);
    // sums along the lines: the first box begins one sample left of the block, and s three
    for y in 0..h + 6 {
        if R == 1 && (y == 0 || y == h + 5) { continue; }
        let s: [&[i16]; 5] = std::array::from_fn(|i| &s[y * line + i..][..w + 2]);
        let (sq, su) = (&mut sq[y * (w + 2)..][..w + 2], &mut su[y * (w + 2)..][..w + 2]);
        for x in 0..w + 2 { let (mut p, mut q) = (0, 0); for l in &s[2 - R..=2 + R] { let v = l[x] as i32; p += v * v; q += v; } sq[x] = p; su[x] = q; }
    }
    // for the larger box only every second line is used
    for y in (0..h + 2).step_by(R) {
        let (a, b) = (&mut a[y * (w + 2)..][..w + 2], &mut b[y * (w + 2)..][..w + 2]);
        for x in 0..w + 2 {
            let (mut p, mut q) = (0, 0);
            for i in 2 - R..=2 + R { let at = (y + i) * (w + 2) + x; p += sq[at]; q += su[at]; }
            let (e, d) = ((p as u32 + (1 << 2 * more >> 1)) >> 2 * more, (q as u32 + (1 << more >> 1)) >> more);
            let z = ((e * n).saturating_sub(d * d) * scale + (1 << 19) >> 20).min(255);
            let m = if z == 255 { 256 } else if z == 0 { 1 } else { ((z << 8) + z / 2) / (z + 1) };
            a[x] = m as i32;
            b[x] = ((256 - m) * q as u32 * part + 2048 >> 12) as i32;
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn guided<S: Sample>(d: &mut [S], st: usize, s: &[i16], line: usize, w: usize, h: usize, set: &[u8; 4], k: &[i8; 2], t: &mut Vec<i32>, bits: u32) {
    let (top, more) = (S::top(bits), S::more(bits));
    let l = w + 2;
    // two for the sums, two for a and b, and what comes out of both boxes
    t.resize(l * 70 * 6, 0);
    let (sums, rest) = t.split_at_mut(l * 140);
    let (a, rest) = rest.split_at_mut(l * 70);
    let (b, rest) = rest.split_at_mut(l * 70);
    let (one, two) = rest.split_at_mut(l * 70);
    let own = |y: usize| &s[(y + 3) * line + 3..][..w];
    if set[0] > 0 {
        boxes::<2>(s, line, w, h, set[1], a, b, sums, more);
        for y in 0..h {
            let (o, src) = (&mut one[y * w..][..w], own(y));
            // the lines of a and b are one higher than ours, so those with even numbers are there
            let sum = |m: &[i32], y: usize, x: usize| 6 * m[y * l + x + 1] + 5 * (m[y * l + x] + m[y * l + x + 2]);
            if y & 1 == 0 { for x in 0..w { let (p, q) = (sum(a, y, x) + sum(a, y + 2, x), sum(b, y, x) + sum(b, y + 2, x)); o[x] = p * src[x] as i32 + q + 256 >> 9; } }
            else { for x in 0..w { o[x] = sum(a, y + 1, x) * src[x] as i32 + sum(b, y + 1, x) + 128 >> 8; } }
        }
    }
    if set[2] > 0 {
        boxes::<1>(s, line, w, h, set[3], a, b, sums, more);
        for y in 0..h {
            let (o, src) = (&mut two[y * w..][..w], own(y));
            let sum = |m: &[i32], x: usize| { let r: [&[i32]; 3] = std::array::from_fn(|i| &m[(y + i) * l + x..][..3]); 4 * (r[0][1] + r[1][0] + r[1][1] + r[1][2] + r[2][1]) + 3 * (r[0][0] + r[0][2] + r[2][0] + r[2][2]) };
            for x in 0..w { o[x] = sum(a, x) * src[x] as i32 + sum(b, x) + 256 >> 9; }
        }
    }
    let (w0, w1) = (k[0] as i32, k[1] as i32);
    let w2 = 128 - w0 - w1;
    for y in 0..h {
        let (d, src, one, two) = (&mut d[y * st..][..w], own(y), &one[y * w..][..w], &two[y * w..][..w]);
        for x in 0..w {
            let u = (src[x] as i32) << 4;
            let v = w1 * u + w0 * if set[0] > 0 { one[x] } else { u } + w2 * if set[2] > 0 { two[x] } else { u };
            d[x] = S::of((v + 1024 >> 11).clamp(0, top));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The lanes and the plain way agree.
    #[test]
    #[cfg(target_arch = "x86_64")]
    fn rings() {
        let mut x = 7u32;
        let mut any = |n: u32| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x % n };
        for _ in 0..4000 {
            let (line, k) = (24, if any(2) == 0 { 0 } else { 2 });
            let s: Vec<i16> = (0..line * 12).map(|_| if any(9) == 0 { NONE } else { any(256 << k) as i16 }).collect();
            let mut t = || (any(6) as usize * line + any(5) as usize) % (2 * line + 4);
            let taps = [(t(), 4), (t(), 2), (t(), 2), (t(), 2), (t(), 1), (t(), 1)];
            let r = ((any(16) as i16) << k, any(7), (any(5) as i16) << k, any(7));
            let (one, both) = [(true, false), (false, false), (true, true)][any(3) as usize];
            let taps = match (one, both) { (true, false) => &taps[..2], (false, _) => &taps[2..], _ => &taps[..] };
            let (mut a, mut b) = ([[0; 8]; 8], [[0; 8]; 8]);
            // what is in the block itself is always there
            let mut s = s;
            for y in 0..8 { for i in 0..8 { let v = &mut s[(y + 2) * line + 8 + i]; if *v == NONE { *v = 0; } } }
            lanes::ring(&s, 2 * line + 8, line, 8, taps, one, both, r, &mut a);
            ring_plain(&s, 2 * line + 8, line, 8, taps, one, both, r, &mut b);
            assert_eq!(a, b);
        }
    }
}
