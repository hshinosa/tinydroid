//! The samples: guessed from the ones next to them or from another picture, and what is added to that.
use super::tables::FILTERS;

/// What a sample is kept in: 8 bits, or 16 for those that have more, and for colours in full size. `bits`: how many it really has
pub trait Sample: Copy + Default + PartialEq + 'static {
    const WIDE: bool;
    fn of(v: i32) -> Self;
    fn int(self) -> i32;
    fn avg(self, o: Self) -> Self;
    /// Eight neighbours in the direction of `k` make one sample.
    #[allow(clippy::too_many_arguments)]
    fn mix(d: &mut [Self], dt: usize, s: &[Self], o: usize, st: usize, k: usize, w: usize, h: usize, f: &[i16; 8], top: i32);
    /// Bits beyond eight, and the greatest value
    #[inline(always)] fn more(bits: u32) -> u32 { if Self::WIDE { bits - 8 } else { 0 } }
    #[inline(always)] fn top(bits: u32) -> i32 { (256 << Self::more(bits)) - 1 }
}
impl Sample for u8 {
    #[inline(always)] fn avg(self, o: u8) -> u8 { (self as u16 + o as u16 + 1 >> 1) as u8 }
    const WIDE: bool = false;
    #[inline(always)] fn of(v: i32) -> u8 { v as u8 }
    #[inline(always)] fn int(self) -> i32 { self as i32 }
    #[inline(always)] fn mix(d: &mut [u8], dt: usize, s: &[u8], o: usize, st: usize, k: usize, w: usize, h: usize, f: &[i16; 8], _: i32) { wide(d, dt, s, o, st, k, w, h, f) }
}
impl Sample for u16 {
    #[inline(always)] fn avg(self, o: u16) -> u16 { self + o + 1 >> 1 }
    const WIDE: bool = true;
    #[inline(always)] fn of(v: i32) -> u16 { v as u16 }
    #[inline(always)] fn int(self) -> i32 { self as i32 }
    #[inline(always)] fn mix(d: &mut [u16], dt: usize, s: &[u16], o: usize, st: usize, k: usize, w: usize, h: usize, f: &[i16; 8], top: i32) { wide16(d, dt, s, o, st, k, w, h, f, top) }
}
#[inline(always)] fn clip<S: Sample>(v: i32, top: i32) -> S { S::of(v.clamp(0, top)) }
/// What the transforms count with. Samples of 8 bits need no more than 32 bits for that.
trait Num: Copy + Default { fn of(v: i32) -> Self; fn int(self) -> i32; fn times(self, c: i32) -> Self; fn plus(self, o: Self) -> Self; fn less(self, o: Self) -> Self; fn round(self) -> Self; }
macro_rules! num { ($t:ty) => { impl Num for $t {
    #[inline(always)] fn of(v: i32) -> $t { v as $t }
    #[inline(always)] fn int(self) -> i32 { self as i32 }
    #[inline(always)] fn times(self, c: i32) -> $t { self.wrapping_mul(c as $t) }
    #[inline(always)] fn plus(self, o: $t) -> $t { self.wrapping_add(o) }
    #[inline(always)] fn less(self, o: $t) -> $t { self.wrapping_sub(o) }
    #[inline(always)] fn round(self) -> $t { self.wrapping_add(1 << 13) >> 14 }
} } }
num!(i32);
num!(i64);

const COS: [i32; 33] = [16384, 16364, 16305, 16207, 16069, 15893, 15679, 15426, 15137, 14811, 14449, 14053, 13623, 13160, 12665, 12140, 11585, 11003, 10394, 9760, 9102, 8423, 7723, 7005, 6270, 5520, 4756, 3981, 3196, 2404, 1606, 804, 0];
#[inline(always)] fn cos(a: i32) -> i32 { let a = (a & 127) as usize; match a { 0..=32 => COS[a], 33..=64 => -COS[64 - a], 65..=96 => -COS[a - 64], _ => COS[128 - a] } }
#[inline(always)] fn sin(a: i32) -> i32 { cos(a - 32) }
/// The same place of L lines (or columns) next to each other
type V<N, const L: usize> = [N; L];
type T<N, const L: usize> = [V<N, L>; 32];
#[inline(always)] fn each<N, const L: usize>(f: impl Fn(usize) -> N) -> V<N, L> { std::array::from_fn(f) }
// the names are those of the standard: a turn by an angle, a sum and a difference, and both with more precision
#[inline(always)]
fn b<N: Num, const L: usize>(t: &mut T<N, L>, x: usize, y: usize, a: i32, flip: bool) {
    let (c, s, p, q) = (cos(a), sin(a), t[x & 31], t[y & 31]);
    let (u, v) = (each(|i| p[i].times(c).less(q[i].times(s)).round()), each(|i| p[i].times(s).plus(q[i].times(c)).round()));
    if flip { t[x & 31] = v; t[y & 31] = u; } else { t[x & 31] = u; t[y & 31] = v; }
}
#[inline(always)]
fn h<N: Num, const L: usize>(t: &mut T<N, L>, x: usize, y: usize, flip: bool) {
    let (x, y) = if flip { (y & 31, x & 31) } else { (x & 31, y & 31) };
    let (p, q) = (t[x], t[y]);
    t[x] = each(|i| p[i].plus(q[i]));
    t[y] = each(|i| p[i].less(q[i]));
}
#[inline(always)]
fn sb<N: Num, const L: usize>(s: &mut T<N, L>, t: &T<N, L>, x: usize, y: usize, a: i32) {
    let (c, d, p, q) = (cos(a), sin(a), t[x & 31], t[y & 31]);
    s[y & 31] = each(|i| p[i].times(c).less(q[i].times(d)));
    s[x & 31] = each(|i| p[i].times(d).plus(q[i].times(c)));
}
#[inline(always)]
fn sh<N: Num, const L: usize>(t: &mut T<N, L>, s: &T<N, L>, x: usize, y: usize) {
    let (p, q) = (s[x & 31], s[y & 31]);
    t[x & 31] = each(|i| p[i].plus(q[i]).round());
    t[y & 31] = each(|i| p[i].less(q[i]).round());
}
#[inline(always)] fn turned(n: usize, i: usize) -> usize { i.reverse_bits() >> (usize::BITS as usize - n) }

/// The cosine transform; the input is in the order of the turned bits.
#[inline(always)]
fn cosine<N: Num, const L: usize>(t: &mut T<N, L>, last: usize) {
    b(t, 0, 1, 16, true);
    for n in 2..=last {
        let (n0, n1, n2, n3) = (1 << n, 1 << (n - 1), 1 << (n - 2), 1 << n >> 3);
        for i in 0..n2 { b(t, n1 + i, n0 - 1 - i, 32 - turned(5, n1 + i) as i32, false); }
        if n >= 3 { for i in 0..n3 { for j in 0..2 { h(t, n1 + 4 * i + 2 * j, n1 + 1 + 4 * i + 2 * j, j == 1); } } }
        if n == 5 {
            for i in 0..2 { for j in 0..2 { b(t, n0 - n + 3 - n2 * j - 4 * i, n1 + n - 4 + n2 * j + 4 * i, 28 - 16 * i as i32 + 56 * j as i32, true); } }
            for j in 0..4 { for i in 0..2 { h(t, n1 + n3 * j + i, n1 + n2 - 5 + n3 * j - i, j & 1 == 1); } }
        }
        if n >= 4 {
            for i in 0..=(n == 5) as usize { for j in 0..2 { b(t, n0 - n + 2 - i - n2 * j, n1 + n - 3 + i + n2 * j, 24 + 48 * j as i32, true); } }
            for j in 0..2 { for i in 0..2 * n - 6 { h(t, n1 + n2 * j + i, n1 + n2 - 1 + n2 * j - i, j == 1); } }
        }
        if n >= 3 { for i in 0..n3 { b(t, n0 - n3 - 1 - i, n1 + n3 + i, 16, true); } }
        for i in 0..n1 { h(t, i, n0 - 1 - i, false); }
    }
}
/// The sine transform, whose input is in its natural order
#[inline(always)]
fn sine<N: Num, const L: usize>(t: &mut T<N, L>, n: usize) {
    if n == 2 {
        let [a, b, c, d, ..] = *t;
        let x0: V<N, L> = each(|i| a[i].times(5283).plus(c[i].times(15212)).plus(d[i].times(9929)));
        let x1: V<N, L> = each(|i| a[i].times(9929).less(c[i].times(5283)).less(d[i].times(15212)));
        let x3: V<N, L> = each(|i| b[i].times(13377));
        t[0] = each(|i| x0[i].plus(x3[i]).round());
        t[1] = each(|i| x1[i].plus(x3[i]).round());
        t[2] = each(|i| a[i].less(c[i]).plus(d[i]).times(13377).round());
        t[3] = each(|i| x0[i].plus(x1[i]).less(x3[i]).round());
        return;
    }
    let (n0, was, mut s) = (1 << n, *t, *t);
    for i in 0..n0 / 2 { t[2 * i] = was[n0 - 1 - 2 * i]; t[2 * i + 1] = was[2 * i]; }
    if n == 3 {
        for i in 0..4 { sb(&mut s, t, 2 * i, 1 + 2 * i, 30 - 8 * i as i32); }
        for i in 0..4 { sh(t, &s, i, 4 + i); }
        for i in 0..2 { sb(&mut s, t, 4 + 3 * i, 5 + i, 24 - 16 * i as i32); }
        for i in 0..2 { sh(t, &s, 4 + i, 6 + i); }
        for i in 0..2 { h(t, i, 2 + i, false); }
        for i in 0..2 { b(t, 2 + 4 * i, 3 + 4 * i, 16, true); }
        let was = *t;
        for i in 0..8 { let (a, b, c) = (i >> 2, i >> 1 & 1, i & 1); t[i] = was[4 * (c ^ b) + 2 * (b ^ a) + a]; }
        for i in 0..4 { t[1 + 2 * i] = t[1 + 2 * i].map(|v| N::default().less(v)); }
        return;
    }
    for i in 0..8 { sb(&mut s, t, 2 * i, 1 + 2 * i, 31 - 4 * i as i32); }
    for i in 0..8 { sh(t, &s, i, 8 + i); }
    for i in 0..4 { sb(&mut s, t, 8 + 2 * i, 9 + 2 * i, 28 - 16 * i as i32); }
    for i in 0..4 { sh(t, &s, 8 + i, 12 + i); }
    for i in 0..4 { h(t, i, 4 + i, false); }
    for i in 0..2 { for j in 0..2 { sb(&mut s, t, 4 + 8 * i + 3 * j, 5 + 8 * i + j, 24 - 16 * j as i32); } }
    for i in 0..2 { for j in 0..2 { sh(t, &s, 4 + 8 * j + i, 6 + 8 * j + i); } }
    for i in 0..2 { for j in 0..2 { h(t, 8 * j + i, 2 + 8 * j + i, false); } }
    for i in 0..2 { for j in 0..2 { b(t, 2 + 4 * j + 8 * i, 3 + 4 * j + 8 * i, 48 + 64 * (i ^ j) as i32, false); } }
    let was = *t;
    for i in 0..16 { let (a, b, c, d) = (i >> 3, i >> 2 & 1, i >> 1 & 1, i & 1); t[i] = was[8 * (d ^ c) + 4 * (c ^ b) + 2 * (b ^ a) + a]; }
    for i in 0..2 { for j in 0..2 { let k = 1 + 12 * j + 2 * i; t[k] = t[k].map(|v| N::default().less(v)); } }
}
/// Transform the lines of `s`, which lie in columns there, L at a time, and turn them. Only the first `have` of `lines` lines are not zero, and in them the first `used` samples.
#[inline(never)]
fn pass<N: Num, const L: usize>(s: &[i32; 1024], d: &mut [i32; 1024], n: usize, sine_: bool, used: usize, have: usize) {
    let w = 1 << n;
    for y in (0..have).step_by(L) {
        let mut t = [[N::default(); L]; 32];
        for x in 0..used { let v: &[i32; L] = s[x * w + y..][..L].try_into().unwrap(); t[if sine_ { x } else { turned(n, x) } & 31] = each(|k| N::of(v[k])); }
        if sine_ { sine(&mut t, n); } else { match n { 2 => cosine(&mut t, 2), 3 => cosine(&mut t, 3), 4 => cosine(&mut t, 4), _ => cosine(&mut t, 5) } }
        for k in 0..L { let d = &mut d[(y + k) * w..][..w]; for x in 0..w { d[x] = t[x][k].int(); } }
    }
}
/// What is added to the guess: `co` holds the columns of w coefficients one after another, all of them zero that have a bit in their number (line * w + column) that is not in `seen`. They are cleared. `t` and `r` are only room.
/// `kind`: 1 = sine down the columns, 2 = along the lines, 4 = without loss
pub fn residue<S: Sample>(px: &mut [S], o: usize, st: usize, co: &mut [i32; 1024], [t, r]: &mut [[i32; 1024]; 2], n: usize, kind: u8, seen: usize, bits: u32) {
    let top = S::top(bits);
    let w = 1 << n;
    if kind == 4 {
        let four = |v: [i32; 4], s: i32| { let [mut a, mut c, mut d, mut b] = v.map(|v| v >> s); a += c; d -= b; let e = a - d >> 1; b = e - b; c = e - c; a -= b; d += c; [a, b, c, d] };
        for y in 0..4 { let v = four(std::array::from_fn(|x| co[x * 4 + y]), 2); for x in 0..4 { t[x * 4 + y] = v[x]; } }
        for x in 0..4 { let v = four(t[x * 4..][..4].try_into().unwrap(), 0); for y in 0..4 { let p = &mut px[o + y * st + x]; *p = clip(p.int() + v[y], top); } }
        co[..16].fill(0);
        return;
    }
    let sh = (n + 2).min(6);
    if seen == 0 && kind == 0 {
        let v = if S::WIDE { (co[0] as i64).times(11585).round().times(11585).round().int() } else { co[0].times(11585).round().times(11585).round() } + (1 << (sh - 1)) >> sh;
        co[0] = 0;
        for y in 0..w { for p in &mut px[o + y * st..][..w] { *p = clip(p.int() + v, top); } }
        return;
    }
    let (rows, cols) = ((seen >> n) + 1, (seen & (w - 1)) + 1);
    // nothing grows beyond the sum of all, so most blocks of 10 and 12 bits need no more room than those of 8
    // of the bits that were seen any might stand together: that is at most all of them
    let far = S::WIDE && co[..cols << n].iter().map(|v| v.unsigned_abs() as u64).sum::<u64>() >= 1 << 14;
    match (n, far) { (2, false) => pass::<i32, 4>(co, t, n, kind & 2 != 0, 4, 4), (_, false) => pass::<i32, 8>(co, t, n, kind & 2 != 0, cols, rows), (2, _) => pass::<i64, 4>(co, t, n, kind & 2 != 0, 4, 4), _ => pass::<i64, 8>(co, t, n, kind & 2 != 0, cols, rows) }
    for c in co[..cols << n].iter_mut() { *c = 0; }
    // the second time the columns: they lie in lines of `t` as the first pass wrote them, side by side
    match (n, far) { (2, false) => pass::<i32, 4>(t, r, n, kind & 1 != 0, 4, 4), (_, false) => pass::<i32, 8>(t, r, n, kind & 1 != 0, rows, w), (2, _) => pass::<i64, 4>(t, r, n, kind & 1 != 0, 4, 4), _ => pass::<i64, 8>(t, r, n, kind & 1 != 0, rows, w) }
    let k = 1 << (sh - 1);
    for y in 0..w { let d = &mut px[o + y * st..][..w]; for x in 0..w { d[x] = clip(d[x].int() + (r[x * w + y] + k >> sh), top); } }
}

/// A block of n x n samples made from the ones left of it and above it. `right`: the ones above it go on to the right. `nx`, `ny`: so many columns and lines there are from here to the border.
#[allow(clippy::too_many_arguments)]
pub fn intra<S: Sample>(px: &mut [S], o: usize, st: usize, n: usize, mode: u8, left: bool, above: bool, right: bool, nx: usize, ny: usize, bits: u32) {
    let half = 128 << S::more(bits);
    // the first one is the corner
    let (mut a, mut l) = ([S::of(half - 1); 65], [S::of(half + 1); 32]);
    if above {
        let s = &px[o - st..];
        a[0] = if left { px[o - st - 1] } else { S::of(half + 1) };
        let k = if right { 2 * n } else { n };
        let m = k.min(nx);
        a[1..=m].copy_from_slice(&s[..m]);
        for i in m..2 * n { a[i + 1] = a[i]; }
    }
    if left { for i in 0..n { l[i] = px[o + i.min(ny - 1) * st - 1]; } }
    let a2 = |x: usize| S::of(a[x].int() + a[x + 1].int() + 1 >> 1);
    let a3 = |x: usize| S::of(a[x].int() + 2 * a[x + 1].int() + a[x + 2].int() + 2 >> 2);
    // up the left side, over the corner and along the top
    let mut e = [S::default(); 65];
    for i in 0..n { e[n - 1 - i] = l[i]; }
    e[n..=2 * n].copy_from_slice(&a[..=n]);
    let e2 = |x: usize| S::of(e[x].int() + e[x + 1].int() + 1 >> 1);
    let e3 = |x: usize| S::of(e[x].int() + 2 * e[x + 1].int() + e[x + 2].int() + 2 >> 2);
    match mode {
        0 => {
            let (s, t): (i32, i32) = (a[1..=n].iter().map(|v| v.int()).sum(), l[..n].iter().map(|v| v.int()).sum());
            let (n, k) = (n as i32, n.trailing_zeros());
            let v = S::of(match (left, above) { (true, true) => s + t + n >> (k + 1), (true, false) => t + n / 2 >> k, (false, true) => s + n / 2 >> k, _ => half });
            for y in 0..n as usize { px[o + y * st..][..n as usize].fill(v); }
        }
        1 => for y in 0..n { px[o + y * st..][..n].copy_from_slice(&a[1..=n]); },
        2 => for y in 0..n { px[o + y * st..][..n].fill(l[y]); },
        // from the top right
        3 => { let mut q = [a[2 * n]; 64]; for i in 0..2 * n - 2 { q[i] = a3(i + 1); } for y in 0..n { px[o + y * st..][..n].copy_from_slice(&q[y..y + n]); } }
        8 => {
            let (mut q, mut r) = ([S::default(); 48], [S::default(); 48]);
            for i in 0..n + n / 2 { q[i] = a2(i + 1); r[i] = a3(i + 1); }
            for y in 0..n { px[o + y * st..][..n].copy_from_slice(&if y & 1 == 0 { q } else { r }[y / 2..][..n]); }
        }
        // from the top left
        4 => { let mut q = [S::default(); 64]; for i in 0..2 * n - 1 { q[i] = e3(i); } for y in 0..n { px[o + y * st..][..n].copy_from_slice(&q[n - 1 - y..][..n]); } }
        5 => {
            // two lines that come in from the left by one sample for every second line
            let (mut q, mut r) = ([S::default(); 48], [S::default(); 48]);
            for i in 0..n { q[16 + i] = e2(n + i); r[16 + i] = e3(n - 1 + i); }
            for i in 1..n / 2 { q[16 - i] = e3(n - 2 * i); r[16 - i] = e3(n - 1 - 2 * i); }
            for y in 0..n { px[o + y * st..][..n].copy_from_slice(&if y & 1 == 0 { q } else { r }[16 - y / 2..][..n]); }
        }
        6 => {
            let mut q = [S::default(); 96];
            for i in 0..n { q[2 * i] = e2(i); q[2 * i + 1] = e3(i); }
            for i in 0..n - 2 { q[2 * n + i] = e3(n + i); }
            for y in 0..n { px[o + y * st..][..n].copy_from_slice(&q[2 * (n - 1 - y)..][..n]); }
        }
        // from the bottom left
        7 => {
            let mut q = [l[n - 1]; 96];
            for i in 0..n - 1 { q[2 * i] = S::of(l[i].int() + l[i + 1].int() + 1 >> 1); q[2 * i + 1] = S::of(l[i].int() + 2 * l[i + 1].int() + l[(i + 2).min(n - 1)].int() + 2 >> 2); }
            for y in 0..n { px[o + y * st..][..n].copy_from_slice(&q[2 * y..][..n]); }
        }
        _ => for y in 0..n { let k = l[y].int() - a[0].int(); let d = &mut px[o + y * st..][..n]; for x in 0..n { d[x] = clip(a[x + 1].int() + k, S::top(bits)); } },
    }
}

/// One plane of another picture: where it begins, from line to line, and its size
#[derive(Clone, Copy)]
pub struct Plane<'a, S> { pub px: &'a [S], pub o: usize, pub st: usize, pub w: i32, pub h: i32 }

/// Eight neighbours in the direction of `k` make one sample.
fn plain<S: Sample>(d: &mut [S], dt: usize, s: &[S], o: usize, st: usize, k: usize, w: usize, h: usize, f: &[i16; 8], top: i32) {
    for y in 0..h {
        let d = &mut d[y * dt..][..w];
        let l: [&[S]; 8] = std::array::from_fn(|i| &s[o + y * st + i * k - 3 * k..][..w]);
        for x in 0..w { let mut v = 64; for i in 0..8 { v += l[i][x].int() * f[i] as i32; } d[x] = clip(v >> 7, top); }
    }
}
/// The same with the instructions that every x86-64 has that this program is built for (.cargo/config.toml)
#[cfg(target_arch = "x86_64")]
fn wide(d: &mut [u8], dt: usize, s: &[u8], o: usize, st: usize, k: usize, w: usize, h: usize, f: &[i16; 8]) {
    use std::arch::x86_64::*;
    if w & 3 != 0 { return plain(d, dt, s, o, st, k, w, h, f, 255); }
    let o = o - 3 * k;
    // eight samples are read where only four are used
    assert!(h > 0 && (h - 1) * dt + w <= d.len() && o + (h - 1) * st + 7 * k + w.next_multiple_of(8) <= s.len());
    unsafe {
        let c: [__m128i; 4] = std::array::from_fn(|i| _mm_set1_epi16((f[i * 2] as u8 as u16 | (f[i * 2 + 1] as u8 as u16) << 8) as i16));
        let half = _mm_set1_epi16(64);
        // the two in the middle may be more together than fits: the smaller one goes first, and then it stops at the most, which is white anyway
        let sum = |p: [__m128i; 4]| { let t = _mm_adds_epi16(_mm_add_epi16(p[0], p[3]), _mm_min_epi16(p[1], p[2])); _mm_srai_epi16::<7>(_mm_adds_epi16(_mm_adds_epi16(t, _mm_max_epi16(p[1], p[2])), half)) };
        for y in 0..h {
            let (s, d) = (s.as_ptr().add(o + y * st), d.as_mut_ptr().add(y * dt));
            let mut x = 0;
            while x + 16 <= w {
                let l: [__m128i; 8] = std::array::from_fn(|i| _mm_loadu_si128(s.add(x + i * k) as *const __m128i));
                let a = sum(std::array::from_fn(|i| _mm_maddubs_epi16(_mm_unpacklo_epi8(l[i * 2], l[i * 2 + 1]), c[i])));
                let b = sum(std::array::from_fn(|i| _mm_maddubs_epi16(_mm_unpackhi_epi8(l[i * 2], l[i * 2 + 1]), c[i])));
                _mm_storeu_si128(d.add(x) as *mut __m128i, _mm_packus_epi16(a, b));
                x += 16;
            }
            while x < w {
                let l: [__m128i; 8] = std::array::from_fn(|i| _mm_loadl_epi64(s.add(x + i * k) as *const __m128i));
                let a = sum(std::array::from_fn(|i| _mm_maddubs_epi16(_mm_unpacklo_epi8(l[i * 2], l[i * 2 + 1]), c[i])));
                let a = _mm_packus_epi16(a, a);
                if w - x >= 8 { _mm_storel_epi64(d.add(x) as *mut __m128i, a); } else { (d.add(x) as *mut i32).write_unaligned(_mm_cvtsi128_si32(a)); }
                x += 8;
            }
        }
    }
}
#[cfg(target_arch = "x86_64")]
fn wide16(d: &mut [u16], dt: usize, s: &[u16], o: usize, st: usize, k: usize, w: usize, h: usize, f: &[i16; 8], top: i32) {
    use std::arch::x86_64::*;
    if w & 3 != 0 { return plain(d, dt, s, o, st, k, w, h, f, top); }
    let o = o - 3 * k;
    assert!(h > 0 && (h - 1) * dt + w <= d.len() && o + (h - 1) * st + 7 * k + w.next_multiple_of(8) <= s.len());
    unsafe {
        let c: [__m128i; 4] = std::array::from_fn(|i| _mm_set1_epi32(f[i * 2] as u16 as i32 | (f[i * 2 + 1] as i32) << 16));
        let (half, top) = (_mm_set1_epi32(64), _mm_set1_epi16(top as i16));
        let sum = |p: [__m128i; 4]| _mm_srai_epi32::<7>(_mm_add_epi32(_mm_add_epi32(_mm_add_epi32(p[0], p[1]), _mm_add_epi32(p[2], p[3])), half));
        for y in 0..h {
            let (s, d) = (s.as_ptr().add(o + y * st), d.as_mut_ptr().add(y * dt));
            for x in (0..w).step_by(8) {
                let l: [__m128i; 8] = std::array::from_fn(|i| _mm_loadu_si128(s.add(x + i * k) as *const __m128i));
                let a = sum(std::array::from_fn(|i| _mm_madd_epi16(_mm_unpacklo_epi16(l[i * 2], l[i * 2 + 1]), c[i])));
                let b = sum(std::array::from_fn(|i| _mm_madd_epi16(_mm_unpackhi_epi16(l[i * 2], l[i * 2 + 1]), c[i])));
                // all of them are below 2^15, so the signs come from what is less than nothing
                let v = _mm_min_epi16(_mm_max_epi16(_mm_packs_epi32(a, b), _mm_setzero_si128()), top);
                if w - x >= 8 { _mm_storeu_si128(d.add(x) as *mut __m128i, v); } else { _mm_storel_epi64(d.add(x) as *mut __m128i, v); }
            }
        }
    }
}
#[cfg(not(target_arch = "x86_64"))]
fn wide(d: &mut [u8], dt: usize, s: &[u8], o: usize, st: usize, k: usize, w: usize, h: usize, f: &[i16; 8]) { plain(d, dt, s, o, st, k, w, h, f, 255) }
#[cfg(not(target_arch = "x86_64"))]
use plain as wide16;

/// A block of w x h samples from another picture, from the place (x, y) on in sixteenths of a sample, and as far from one to the next as `step` says.
#[allow(clippy::too_many_arguments)]
pub fn fetch<S: Sample>(d: &mut [S], dt: usize, r: &Plane<S>, x: i32, y: i32, step: (i32, i32), w: usize, h: usize, filter: u8, bits: u32) {
    let top = S::top(bits);
    let f = &FILTERS[filter as usize & 3];
    let (cx, cy, fx, fy) = (x >> 4, y >> 4, (x & 15) as usize, (y & 15) as usize);
    let one = step == (16, 16);
    // so many samples it takes, with those around the block
    let (nw, nh) = if one { (w + 7, h + 7) } else { (((w - 1) * step.0 as usize + fx >> 4) + 8, ((h - 1) * step.1 as usize + fy >> 4) + 8) };
    let mut near = [S::default(); 80 * 80];
    let mut far = Vec::new();
    let inside = cx >= 3 && cy >= 3 && cx - 3 + nw as i32 + 8 <= r.w && cy - 3 + nh as i32 <= r.h;
    let (s, o, st) = if inside { (r.px, r.o + cy as usize * r.st + cx as usize, r.st) } else {
        // behind the border its last sample goes on
        let st = if one { 80 } else { nw + 8 };
        let e: &mut [S] = if one { &mut near } else { far.resize(st * nh, S::default()); &mut far };
        let k = ((3 - cx).max(0) as usize).min(nw);
        let have = (r.w - (cx - 3).max(0)).clamp(0, (nw - k) as i32) as usize;
        for i in 0..nh {
            let l = &r.px[r.o + (cy - 3 + i as i32).clamp(0, r.h - 1) as usize * r.st..][..r.w as usize];
            let e = &mut e[i * st..][..nw];
            e[..k].fill(l[0]);
            e[k + have..].fill(l[r.w as usize - 1]);
            if have > 0 { e[k..k + have].copy_from_slice(&l[(cx - 3).max(0) as usize..][..have]); }
        }
        (if one { &near[..] } else { &far[..] }, 3 * st + 3, st)
    };
    if !one {
        let mut t = vec![S::default(); nh * 64];
        for i in 0..nh { for x in 0..w { let p = fx + x * step.0 as usize; let s = &s[o + i * st - 3 * st - 3 + (p >> 4)..][..8]; t[i * 64 + x] = clip((0..8).map(|i| s[i].int() * f[p & 15][i] as i32).sum::<i32>() + 64 >> 7, top); } }
        for i in 0..h { let p = fy + i * step.1 as usize; for x in 0..w { d[i * dt + x] = clip((0..8).map(|k| t[((p >> 4) + k) * 64 + x].int() * f[p & 15][k] as i32).sum::<i32>() + 64 >> 7, top); } }
        return;
    }
    match (fx, fy) {
        (0, 0) => for i in 0..h { d[i * dt..][..w].copy_from_slice(&s[o + i * st..][..w]); },
        (_, 0) => S::mix(d, dt, s, o, st, 1, w, h, &f[fx], top),
        (0, _) => S::mix(d, dt, s, o, st, st, w, h, &f[fy], top),
        _ => {
            let mut t = [S::default(); 64 * 72];
            S::mix(&mut t, 64, s, o - 3 * st, st, 1, w, h + 7, &f[fx], top);
            S::mix(d, dt, &t, 3 * 64, 64, 64, w, h, &f[fy], top);
        }
    }
}
/// Two guesses at once: the mean of what is there and of `s`, whose lines are 64 samples long
pub fn mean<S: Sample>(d: &mut [S], dt: usize, s: &[S], w: usize, h: usize) { for y in 0..h { let (d, s) = (&mut d[y * dt..][..w], &s[y * 64..][..w]); for x in 0..w { d[x] = S::avg(d[x], s[x]); } } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(target_arch = "x86_64")]
    fn both_ways_to_filter_are_the_same() {
        let mut n = 1u32;
        // the brightest next to the darkest too
        let s: Vec<u8> = (0..96 * 96).map(|_| { n = n.wrapping_mul(1664525).wrapping_add(1013904223); let v = (n >> 24) as u8; if n >> 20 & 1 == 0 { v } else if v > 127 { 255 } else { 0 } }).collect();
        for f in FILTERS.iter().flat_map(|f| &f[1..]) { for w in [2, 4, 8, 12, 16, 28, 32, 64] { for (o, k) in [(3, 1), (3 * 96, 96)] {
            let (mut a, mut b) = (vec![0; 64 * 64], vec![0; 64 * 64]);
            plain(&mut a, 64, &s, o, 96, k, w, 64, f, 255);
            wide(&mut b, 64, &s, o, 96, k, w, 64, f);
            assert!(a == b, "{w} {k} {f:?}");
            for top in [1023, 4095] {
                let s: Vec<u16> = s.iter().enumerate().map(|(i, v)| (*v as i32 * top / 255 ^ i as i32 & (*v > 0 && *v < 255) as i32) as u16).collect();
                let (mut a, mut b) = (vec![0; 64 * 64], vec![0; 64 * 64]);
                plain(&mut a, 64, &s, o, 96, k, w, 64, f, top);
                wide16(&mut b, 64, &s, o, 96, k, w, 64, f, top);
                assert!(a == b, "{w} {k} {f:?} {top}");
            }
        } } }
    }
}
