//! The filter over the edges between blocks. It runs when the blocks below are done, as those are guessed from samples without it.
use super::block::Mi;
use super::pixels::Sample;
use super::{H8, W8};

type L = [i16; 8];
#[inline(always)] fn each(f: impl Fn(usize) -> i16) -> L { std::array::from_fn(f) }
#[inline(always)] fn far(a: &L, b: &L) -> L { each(|i| (a[i] - b[i]).abs()) }

/// With more than eight `bits` the limits are as much larger as the samples are. `n` samples along an edge, `along` from one to the next; `over` goes to the other side. Up to `size` samples there can change: 2, 3, or 7.
fn edge<S: Sample>(px: &mut [S], o: usize, over: usize, along: usize, n: usize, size: u8, lvl: i16, limit: i16, bits: u32) {
    let bits = S::more(bits);
    let (most, high, limit, one) = (2 * (lvl + 2) + limit << bits, lvl >> 4 << bits, limit << bits, 1 << bits);
    let reach = if size == 2 { 8 } else { 4 };
    let from = o - reach * over;
    // v[8] is the first one behind the edge
    let mut v = [[0i16; 8]; 16];
    if along == 1 { for i in 0..2 * reach { let s: &[S; 8] = px[from + i * over..][..8].try_into().unwrap(); v[8 - reach + i] = each(|k| s[k].int() as i16); } }
    else { for k in 0..n { let s = &px[from + k * along..][..2 * reach]; for i in 0..2 * reach { v[8 - reach + i][k] = s[i].int() as i16; } } }
    let [p7, p6, p5, p4, p3, p2, p1, p0, q0, q1, q2, q3, q4, q5, q6, q7] = &v;
    let (dp, dq) = (far(p1, p0), far(q1, q0));
    let (a, b, c, d, e, f) = (far(p3, p2), far(p2, p1), far(q2, q1), far(q3, q2), far(p0, q0), far(p1, q1));
    let on = each(|i| -((a[i].max(b[i]).max(c[i]).max(d[i]).max(dp[i]).max(dq[i]) <= limit && e[i] * 2 + f[i] / 2 <= most && i < n) as i16));
    if on == [0; 8] { return; }
    let hev = each(|i| -((dp[i].max(dq[i]) > high) as i16));
    let c8 = |v: i16| v.clamp(-128 << bits, (128 << bits) - 1);
    let base = each(|i| c8((c8(p1[i] - q1[i]) & hev[i]) + 3 * (q0[i] - p0[i])));
    let (f1, f2) = (each(|i| c8(base[i] + 4) >> 3), each(|i| c8(base[i] + 3) >> 3));
    let f3 = each(|i| (f1[i] + 1 >> 1) & !hev[i]);
    let ch = |v: i16| v.clamp(0, (256 << bits) - 1);
    let mut out = v;
    out[6] = each(|i| ch(p1[i] + f3[i])); out[7] = each(|i| ch(p0[i] + f2[i]));
    out[8] = each(|i| ch(q0[i] - f1[i])); out[9] = each(|i| ch(q1[i] - f3[i]));
    let mut wide = 2;
    if size > 0 {
        let (a, b, c, d) = (far(p2, p0), far(q2, q0), far(p3, p0), far(q3, q0));
        let flat = each(|i| on[i] & -((dp[i].max(dq[i]).max(a[i]).max(b[i]).max(c[i]).max(d[i]) <= one) as i16));
        if flat != [0; 8] {
            wide = 3;
            smooth::<3>(&v, &mut out, &flat);
            if size > 1 {
                let (a, b, c, d) = (far(p7, p0), far(q7, q0), far(p6, p0), far(q6, q0));
                let (e, f, g, h) = (far(p5, p0), far(q5, q0), far(p4, p0), far(q4, q0));
                let flat = each(|i| flat[i] & -((a[i].max(b[i]).max(c[i]).max(d[i]).max(e[i]).max(f[i]).max(g[i]).max(h[i]) <= one) as i16));
                if flat != [0; 8] { wide = 7; smooth::<7>(&v, &mut out, &flat); }
            }
        }
    }
    for i in 8 - wide..8 + wide { out[i] = each(|k| out[i][k] & on[k] | v[i][k] & !on[k]); }
    if along == 1 { for i in 8 - wide..8 + wide { let d: &mut [S; 8] = (&mut px[o + i * over - 8 * over..][..8]).try_into().unwrap(); for k in 0..8 { d[k] = S::of(out[i][k] as i32); } } }
    else { for k in 0..n { let d = &mut px[o + k * along - wide..][..2 * wide]; for i in 0..2 * wide { d[i] = S::of(out[8 - wide + i][k] as i32); } } }
}
/// The mean of the N samples before and behind each one
#[inline(always)]
fn smooth<const N: usize>(v: &[L; 16], out: &mut [L; 16], flat: &L) {
    // the outermost one stands for all behind it
    let at = |i: isize| &v[(8 + i.clamp(-(N as isize) - 1, N as isize)) as usize];
    let n = N as isize;
    let mut sum = [N as i16 + 1; 8];
    for j in -n..=n { let a = at(j - n); for k in 0..8 { sum[k] = sum[k].wrapping_add(a[k]); } }
    let sh = if N == 3 { 3 } else { 4 };
    for i in -n..n {
        let (me, d) = (at(i), &mut out[(8 + i) as usize]);
        for k in 0..8 { d[k] = ((sum[k].wrapping_add(me[k]) as u16) >> sh) as i16 & flat[k] | d[k] & !flat[k]; }
        let (a, b) = (at(i + n + 1), at(i - n));
        for k in 0..8 { sum[k] = sum[k].wrapping_add(a[k] - b[k]); }
    }
}

/// What the filter needs to know of a picture: its size in blocks of 8x8, how strong the filter is for each segment, reference and kind of motion, and how sharp the edges stay
pub struct Edges<'a> { pub cols: usize, pub rows: usize, pub levels: &'a [[[u8; 2]; 4]; 8], pub sharp: u8, /* 16 lines of them, again and again */ pub mi: &'a [Mi], pub planes: [(usize, usize); 3], pub bits: u32, /* the colours have half the size */ pub half: bool }
impl Edges<'_> {
    /// All edges in one square of 64x64 samples
    pub fn square<S: Sample>(&self, px: &mut [S], row: usize, col: usize) {
        for p in 0..3 { for down in [false, true] {
            let ss = (p > 0 && (!S::WIDE || self.half)) as usize;
            for r in (row..(row + 8).min(self.rows)).step_by(1 << ss) { for c in (col..(col + 8).min(self.cols)).step_by(1 << ss) {
                let m = &self.mi[(r & 15) * self.cols + c];
                let lvl = self.levels[m.seg as usize & 7][m.refs[0].max(0) as usize & 3][(m.mode >= 10 && m.mode != 12) as usize] as i16;
                if lvl == 0 { continue; }
                let limit = { let v = lvl >> if self.sharp > 4 { 2 } else { (self.sharp > 0) as i16 }; if self.sharp > 0 { v.min(9 - self.sharp as i16) } else { v }.max(1) };
                let tx = if ss > 0 { super::uv_tx(m.size, m.tx) } else { m.tx };
                let size = if ss == 1 { m.size.max(6) } else { m.size } as usize;
                let (at, end, block, other, stop) = if down { (r, self.rows, H8[size], c, self.cols) } else { (c, self.cols, W8[size], r, self.rows) };
                // samples along the edge that are in the picture
                let n = if ss == 1 && other + 1 >= stop { 4 } else { 8 };
                for k in 0..2 {
                    let e = ((at & 7) >> ss) * 2 + k;
                    let here = at + (k << ss >> 1);
                    if here >= end || at + k == 0 { continue; }
                    let border = k == 0 && at % block as usize == 0;
                    let split = e & ((1 << tx) - 1) == 0 && !(down && ss == 1 && self.cols & 1 == 1 && k == 1 && c + 1 == self.cols);
                    if !border && !(split && (m.refs[0] <= 0 || !m.skip)) { continue; }
                    let mut s = if tx == 0 && e & 7 == 0 { 1 } else { tx.min(2) };
                    if ss == 1 && s == 2 && here + 1 == end { s = 1; }
                    let (o, st) = self.planes[p];
                    let o = o + (r * 8 >> ss) * st + (c * 8 >> ss);
                    if down { edge(px, o + k * 4 * st, st, 1, n, s, lvl, limit, self.bits); } else { edge(px, o + k * 4, 1, st, n, s, lvl, limit, self.bits); }
                }
            } }
        } }
    }
}
