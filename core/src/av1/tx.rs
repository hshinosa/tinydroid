//! What is added to a guess: numbers that became waves. First along the lines, then down the columns, eight of them at once.
use super::{Sample, TX_H, TX_W};

const COS: [i16; 65] = [
    4096, 4095, 4091, 4085, 4076, 4065, 4052, 4036, 4017, 3996, 3973, 3948, 3920, 3889, 3857, 3822, 3784, 3745, 3703, 3659, 3612, 3564, 3513, 3461, 3406, 3349, 3290, 3229, 3166, 3102, 3035, 2967,
    2896, 2824, 2751, 2675, 2598, 2520, 2440, 2359, 2276, 2191, 2106, 2019, 1931, 1842, 1751, 1660, 1567, 1474, 1380, 1285, 1189, 1092, 995, 897, 799, 700, 601, 501, 401, 301, 201, 101, 0];
#[inline(always)] const fn cos(a: i32) -> i16 { let a = (a & 255) as usize; if a <= 64 { COS[a] } else if a <= 128 { -COS[128 - a] } else if a <= 192 { -COS[a - 128] } else { COS[256 - a] } }
#[inline(always)] fn brev(n: u32, x: usize) -> usize { x.reverse_bits() >> (usize::BITS - n) }

/// The same place of eight lines (or columns) next to each other
trait Lane: Copy {
    fn zero() -> Self;
    fn load(s: &[i32; 8]) -> Self;
    fn keep(self) -> [i16; 8];
    /// a * c - b * s and a * s + b * c, of 4096
    fn turn(a: Self, b: Self, c: i16, s: i16) -> (Self, Self);
    fn dot(v: [Self; 4], k: [i16; 4]) -> Self;
    fn plus(self, o: Self) -> Self;
    fn less(self, o: Self) -> Self;
    /// Times k of 4096, then without the last n bits
    fn scale(self, k: i16, n: u32) -> Self;
    fn round(self, n: u32) -> Self;
}
/// Numbers of 18 bits: large ones of pictures with 10 bits
#[derive(Clone, Copy)]
struct Far([i32; 8]);
#[inline(always)] fn each(f: impl Fn(usize) -> i32) -> Far { Far(std::array::from_fn(f)) }
#[inline(always)] fn fit(v: i32) -> i32 { v.clamp(-(1 << 17), (1 << 17) - 1) }
impl Lane for Far {
    #[inline(always)] fn zero() -> Far { Far([0; 8]) }
    #[inline(always)] fn load(s: &[i32; 8]) -> Far { Far(*s) }
    #[inline(always)] fn keep(self) -> [i16; 8] { self.0.map(|v| v.clamp(-32768, 32767) as i16) }
    #[inline(always)] fn turn(a: Far, b: Far, c: i16, s: i16) -> (Far, Far) {
        let (c, s) = (c as i32, s as i32);
        (each(|i| a.0[i].wrapping_mul(c).wrapping_sub(b.0[i].wrapping_mul(s)).wrapping_add(2048) >> 12), each(|i| a.0[i].wrapping_mul(s).wrapping_add(b.0[i].wrapping_mul(c)).wrapping_add(2048) >> 12))
    }
    #[inline(always)] fn dot(v: [Far; 4], k: [i16; 4]) -> Far { each(|i| (0..4).fold(2048i32, |a, j| a.wrapping_add(v[j].0[i].wrapping_mul(k[j] as i32))) >> 12) }
    #[inline(always)] fn plus(self, o: Far) -> Far { each(|i| fit(self.0[i].wrapping_add(o.0[i]))) }
    #[inline(always)] fn less(self, o: Far) -> Far { each(|i| fit(self.0[i].wrapping_sub(o.0[i]))) }
    #[inline(always)] fn scale(self, k: i16, n: u32) -> Far { each(|i| ((self.0[i] as i64 * k as i64 + 2048 >> 12) + (1 << n >> 1) >> n) as i32) }
    #[inline(always)] fn round(self, n: u32) -> Far { each(|i| self.0[i].wrapping_add(1 << n >> 1) >> n) }
}
/// Everything else has 16 bits, and sums that do not fit stop at the most, which is what the standard wants.
#[cfg(not(target_arch = "x86_64"))]
mod near {
    use super::Lane;
    #[derive(Clone, Copy)]
    pub struct Near([i16; 8]);
    fn each(f: impl Fn(usize) -> i32) -> Near { Near(std::array::from_fn(|i| f(i).clamp(-32768, 32767) as i16)) }
    impl Lane for Near {
        fn zero() -> Near { Near([0; 8]) }
        fn load(s: &[i32; 8]) -> Near { each(|i| s[i]) }
        fn keep(self) -> [i16; 8] { self.0 }
        fn turn(a: Near, b: Near, c: i16, s: i16) -> (Near, Near) { let (c, s) = (c as i32, s as i32); (each(|i| a.0[i] as i32 * c - b.0[i] as i32 * s + 2048 >> 12), each(|i| a.0[i] as i32 * s + b.0[i] as i32 * c + 2048 >> 12)) }
        fn dot(v: [Near; 4], k: [i16; 4]) -> Near { each(|i| (0..4).map(|j| v[j].0[i] as i32 * k[j] as i32).sum::<i32>() + 2048 >> 12) }
        fn plus(self, o: Near) -> Near { each(|i| self.0[i] as i32 + o.0[i] as i32) }
        fn less(self, o: Near) -> Near { each(|i| self.0[i] as i32 - o.0[i] as i32) }
        fn scale(self, k: i16, n: u32) -> Near { each(|i| (self.0[i] as i32 * k as i32 + 2048 >> 12) + (1 << n >> 1) >> n) }
        fn round(self, n: u32) -> Near { each(|i| self.0[i] as i32 + (1 << n >> 1) >> n) }
    }
}
#[cfg(target_arch = "x86_64")]
mod near {
    use super::Lane;
    use std::arch::x86_64::*;
    #[derive(Clone, Copy)]
    pub struct Near(__m128i);
    #[inline(always)] unsafe fn two(a: i16, b: i16) -> __m128i { _mm_set1_epi32(a as u16 as i32 | (b as i32) << 16) }
    #[inline(always)] unsafe fn done(v: __m128i) -> __m128i { _mm_srai_epi32::<12>(_mm_add_epi32(v, _mm_set1_epi32(2048))) }
    // SSE2 and SSSE3: this program is built for processors that have both (.cargo/config.toml)
    impl Lane for Near {
        #[inline(always)] fn zero() -> Near { unsafe { Near(_mm_setzero_si128()) } }
        #[inline(always)] fn load(s: &[i32; 8]) -> Near { unsafe { let p = s.as_ptr() as *const __m128i; Near(_mm_packs_epi32(_mm_loadu_si128(p), _mm_loadu_si128(p.add(1)))) } }
        #[inline(always)] fn keep(self) -> [i16; 8] { unsafe { std::mem::transmute(self.0) } }
        #[inline(always)] fn turn(a: Near, b: Near, c: i16, s: i16) -> (Near, Near) { unsafe {
            let (l, h, p, q) = (_mm_unpacklo_epi16(a.0, b.0), _mm_unpackhi_epi16(a.0, b.0), two(c, -s), two(s, c));
            (Near(_mm_packs_epi32(done(_mm_madd_epi16(l, p)), done(_mm_madd_epi16(h, p)))), Near(_mm_packs_epi32(done(_mm_madd_epi16(l, q)), done(_mm_madd_epi16(h, q)))))
        } }
        #[inline(always)] fn dot(v: [Near; 4], k: [i16; 4]) -> Near { unsafe {
            let (p, q) = (two(k[0], k[1]), two(k[2], k[3]));
            let l = _mm_add_epi32(_mm_madd_epi16(_mm_unpacklo_epi16(v[0].0, v[1].0), p), _mm_madd_epi16(_mm_unpacklo_epi16(v[2].0, v[3].0), q));
            let h = _mm_add_epi32(_mm_madd_epi16(_mm_unpackhi_epi16(v[0].0, v[1].0), p), _mm_madd_epi16(_mm_unpackhi_epi16(v[2].0, v[3].0), q));
            Near(_mm_packs_epi32(done(l), done(h)))
        } }
        #[inline(always)] fn plus(self, o: Near) -> Near { unsafe { Near(_mm_adds_epi16(self.0, o.0)) } }
        #[inline(always)] fn less(self, o: Near) -> Near { unsafe { Near(_mm_subs_epi16(self.0, o.0)) } }
        #[inline(always)] fn scale(self, k: i16, n: u32) -> Near { unsafe {
            let (z, k, r, n) = (_mm_setzero_si128(), two(k, 0), _mm_set1_epi32(1 << n >> 1), _mm_cvtsi32_si128(n as i32));
            let one = |v| _mm_sra_epi32(_mm_add_epi32(done(_mm_madd_epi16(v, k)), r), n);
            Near(_mm_packs_epi32(one(_mm_unpacklo_epi16(self.0, z)), one(_mm_unpackhi_epi16(self.0, z))))
        } }
        #[inline(always)] fn round(self, n: u32) -> Near { if n == 0 { self } else { unsafe { Near(_mm_mulhrs_epi16(self.0, _mm_set1_epi16(1 << (15 - n)))) } } }
    }
    impl Near {
        /// Eight columns of eight, each 64 behind the one before, become lines.
        #[inline(always)]
        pub fn turned(s: &[i16]) -> [Near; 8] { unsafe {
            assert!(s.len() >= 7 * 64 + 8);
            let v: [__m128i; 8] = std::array::from_fn(|i| _mm_loadu_si128(s.as_ptr().add(i * 64) as *const __m128i));
            let a: [__m128i; 8] = std::array::from_fn(|i| if i & 1 == 0 { _mm_unpacklo_epi16(v[i / 2], v[i / 2 + 4]) } else { _mm_unpackhi_epi16(v[i / 2], v[i / 2 + 4]) });
            let b: [__m128i; 8] = std::array::from_fn(|i| if i & 1 == 0 { _mm_unpacklo_epi16(a[i / 2], a[i / 2 + 4]) } else { _mm_unpackhi_epi16(a[i / 2], a[i / 2 + 4]) });
            std::array::from_fn(|i| Near(if i & 1 == 0 { _mm_unpacklo_epi16(b[i / 2], b[i / 2 + 4]) } else { _mm_unpackhi_epi16(b[i / 2], b[i / 2 + 4]) }))
        } }
    }
}
#[cfg(not(target_arch = "x86_64"))]
impl near::Near { fn turned(s: &[i16]) -> [Near; 8] { std::array::from_fn(|i| Near::load(&std::array::from_fn(|k| s[k * 64 + i] as i32))) } }
use near::Near;

type T<V> = [V; 64];
// the names are those of the standard: a turn by an angle, and a sum and a difference
#[inline(always)] fn b<V: Lane>(t: &mut T<V>, x: usize, y: usize, a: i32, flip: bool) { let (u, v) = V::turn(t[x & 63], t[y & 63], cos(a), cos(a - 64)); if flip { t[x & 63] = v; t[y & 63] = u; } else { t[x & 63] = u; t[y & 63] = v; } }
#[inline(always)] fn h<V: Lane>(t: &mut T<V>, x: usize, y: usize, flip: bool) { let (x, y) = if flip { (y & 63, x & 63) } else { (x & 63, y & 63) }; let (p, q) = (t[x], t[y]); t[x] = p.plus(q); t[y] = p.less(q); }
/// The cosine transform; the input is in the order of the turned bits. Each round adds what belongs to twice the length.
#[inline(always)]
fn cosine<V: Lane>(t: &mut T<V>, n: usize) {
    b(t, 0, 1, 32, true);
    b(t, 2, 3, 48, false);
    for i in 0..2 { h(t, i, 3 - i, false); }
    if n < 3 { return; }
    for i in 0..2 { b(t, 4 + i, 7 - i, 56 - 32 * i as i32, false); }
    h(t, 4, 5, false); h(t, 6, 7, true);
    b(t, 6, 5, 32, true);
    for i in 0..4 { h(t, i, 7 - i, false); }
    if n < 4 { return; }
    for i in 0..4 { b(t, 8 + i, 15 - i, 12 + ((brev(2, 3 - i) as i32) << 4), false); }
    for i in 0..4 { h(t, 8 + 2 * i, 9 + 2 * i, i & 1 == 1); }
    for i in 0..2 { b(t, 14 - i, 9 + i, 48 + 64 * i as i32, true); }
    for i in 0..2 { for j in 0..2 { h(t, 8 + 4 * i + j, 11 + 4 * i - j, i == 1); } }
    for i in 0..2 { b(t, 13 - i, 10 + i, 32, true); }
    for i in 0..8 { h(t, i, 15 - i, false); }
    if n < 5 { return; }
    for i in 0..8 { b(t, 16 + i, 31 - i, 6 + ((brev(3, 7 - i) as i32) << 3), false); }
    for i in 0..8 { h(t, 16 + 2 * i, 17 + 2 * i, i & 1 == 1); }
    for i in 0..2 { for j in 0..2 { b(t, 30 - 4 * i - j, 17 + 4 * i + j, 24 + ((j as i32) << 6) + ((1 - i as i32) << 5), true); } }
    for i in 0..4 { for j in 0..2 { h(t, 16 + 4 * i + j, 19 + 4 * i - j, i & 1 == 1); } }
    for i in 0..4 { b(t, 29 - i, 18 + i, 48 + (i as i32 >> 1) * 64, true); }
    for i in 0..2 { for j in 0..4 { h(t, 16 + i * 8 + j, 23 + i * 8 - j, i == 1); } }
    for i in 0..4 { b(t, 27 - i, 20 + i, 32, true); }
    for i in 0..16 { h(t, i, 31 - i, false); }
    if n < 6 { return; }
    for i in 0..16 { b(t, 32 + i, 63 - i, 63 - 4 * brev(4, i) as i32, false); }
    for i in 0..16 { h(t, 32 + i * 2, 33 + i * 2, i & 1 == 1); }
    for i in 0..4 { for j in 0..2 { b(t, 62 - i * 4 - j, 33 + i * 4 + j, 60 - 16 * brev(2, i) as i32 + 64 * j as i32, true); } }
    for i in 0..8 { for j in 0..2 { h(t, 32 + i * 4 + j, 35 + i * 4 - j, i & 1 == 1); } }
    for i in 0..2 { for j in 0..4 { b(t, 61 - i * 8 - j, 34 + i * 8 + j, 56 - i as i32 * 32 + (j as i32 >> 1) * 64, true); } }
    for i in 0..4 { for j in 0..4 { h(t, 32 + 8 * i + j, 39 + 8 * i - j, i & 1 == 1); } }
    for i in 0..8 { b(t, 59 - i, 36 + i, if i < 4 { 48 } else { 112 }, true); }
    for i in 0..8 { h(t, 32 + i, 47 - i, false); h(t, 48 + i, 63 - i, true); }
    for i in 0..8 { b(t, 55 - i, 40 + i, 32, true); }
    for i in 0..32 { h(t, i, 63 - i, false); }
}
/// The sine transform, whose input is in its natural order
#[inline(always)]
fn sine<V: Lane>(t: &mut T<V>, n: usize) {
    if n == 2 {
        let v = [t[0], t[1], t[2], t[3]];
        for (i, k) in [[1321, 3344, 3803, 2482], [2482, 3344, -1321, -3803], [3344, 0, -3344, 3344], [3803, -3344, 2482, -1321]].into_iter().enumerate() { t[i] = V::dot(v, k); }
        return;
    }
    let (n0, was) = (1usize << n, *t);
    for i in 0..n0 { t[i] = was[if i & 1 == 1 { i - 1 } else { n0 - i - 1 }]; }
    if n == 3 {
        for i in 0..4 { b(t, 2 * i, 2 * i + 1, 60 - 16 * i as i32, true); }
        for i in 0..4 { h(t, i, 4 + i, false); }
    } else {
        for i in 0..8 { b(t, 2 * i, 2 * i + 1, 62 - 8 * i as i32, true); }
        for i in 0..8 { h(t, i, 8 + i, false); }
        for i in 0..2 { b(t, 8 + 2 * i, 9 + 2 * i, 56 - 32 * i as i32, true); b(t, 13 + 2 * i, 12 + 2 * i, 8 + 32 * i as i32, true); }
        for i in 0..4 { for j in 0..2 { h(t, 8 * j + i, 4 + 8 * j + i, false); } }
    }
    let q = n0 / 8;
    for j in 0..q { for i in 0..2 { b(t, 4 + 8 * j + 3 * i, 5 + 8 * j + i, 48 - 32 * i as i32, true); } }
    for j in 0..2 * q { for i in 0..2 { h(t, 4 * j + i, 2 + 4 * j + i, false); } }
    for i in 0..2 * q { b(t, 2 + 4 * i, 3 + 4 * i, 32, true); }
    let was = *t;
    for i in 0..n0 {
        let (a, b, c, d) = (i >> 3 & 1, (i >> 2 ^ i >> 3) & 1, (i >> 1 ^ i >> 2) & 1, (i ^ i >> 1) & 1);
        let v = was[(d << 3 | c << 2 | b << 1 | a) >> (4 - n)];
        t[i] = if i & 1 == 1 { V::zero().less(v) } else { v };
    }
}
/// How the columns are made, and how the lines are: 0 cosine, 1 sine, 2 sine turned round, 3 as they are
const DOWN: [u8; 16] = [0, 1, 0, 1, 2, 0, 2, 1, 2, 3, 0, 3, 1, 3, 2, 3];
const ALONG: [u8; 16] = [0, 0, 1, 1, 0, 2, 2, 2, 1, 3, 3, 0, 3, 1, 3, 2];
/// One of these with 2^n values; the last `shift` bits are rounded away.
#[inline(always)]
fn wave<V: Lane>(t: &mut T<V>, n: usize, kind: u8, used: usize, shift: u32) {
    if kind == 3 { let k = [5793, 8192, 11586, 16384][n - 2 & 3]; for v in &mut t[..used] { *v = v.scale(k, shift); } return; }
    if kind == 0 {
        let was = *t;
        // a loop for each length, so that everything about them is known beforehand
        match n {
            2 => { for i in 0..4 { t[i] = was[brev(2, i)]; } cosine(t, 2); }
            3 => { for i in 0..8 { t[i] = was[brev(3, i)]; } cosine(t, 3); }
            4 => { for i in 0..16 { t[i] = was[brev(4, i)]; } cosine(t, 4); }
            5 => { for i in 0..32 { t[i] = was[brev(5, i)]; } cosine(t, 5); }
            _ => { for i in 0..64 { t[i] = was[brev(6, i)]; } cosine(t, 6); }
        }
    } else { match n { 2 => sine(t, 2), 3 => sine(t, 3), _ => sine(t, 4) } }
    if shift > 0 { for v in &mut t[..1 << n] { *v = v.round(shift); } }
}
/// Columns of 64 between both steps
pub struct Room { mid: Box<[i16; 64 * 64]> }
impl Default for Room { fn default() -> Room { Room { mid: Box::new([0; 64 * 64]) } } }

/// Along the lines. The numbers lie in columns of `high`, so eight lines are next to each other.
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn lines<V: Lane>(co: &[i32; 1024], mid: &mut [i16; 64 * 64], n: usize, high: usize, rows: usize, cols: usize, kind: u8, slim: bool, shift: u32) {
    let w = 1 << n;
    for y in (0..rows).step_by(8) {
        let mut t = [V::zero(); 64];
        for x in 0..cols { let v = V::load(co[x * high + y..][..8].try_into().unwrap()); t[x & 63] = if slim { v.scale(2896, 0) } else { v }; }
        wave(&mut t, n, kind, w, shift);
        for x in 0..w { mid[(if kind == 2 { w - 1 - x } else { x }) * 64 + y..][..8].copy_from_slice(&t[x & 63].keep()); }
    }
}
/// `co`: columns of numbers, at most 32 of 32, that become zero again; `seen`: all bits of the places that are not zero. kind 16: without loss
#[allow(clippy::too_many_arguments)]
pub fn residue<S: Sample>(px: &mut [S], o: usize, st: usize, co: &mut [i32; 1024], tx: u8, kind: u8, seen: usize, bits: u32, room: &mut Room) {
    let top = S::top(bits);
    let (lw, lh) = (TX_W[tx as usize] as usize, TX_H[tx as usize] as usize);
    let (w, h) = (1usize << lw, 1usize << lh);
    if kind == 16 {
        let four = |v: [i32; 4], s: i32| { let [mut a, mut c, mut d, mut b] = v.map(|v| v >> s); a += c; d -= b; let e = a - d >> 1; b = e - b; c = e - c; a -= b; d += c; [a, b, c, d] };
        let mut t = [[0; 4]; 4];
        for y in 0..4 { let v = four(std::array::from_fn(|x| co[x * 4 + y]), 2); for x in 0..4 { t[x][y] = v[x]; } }
        for x in 0..4 { let v = four(t[x], 0); for y in 0..4 { let p = &mut px[o + y * st + x]; *p = S::of((p.int() + v[y]).clamp(0, top)); } }
        co[..16].fill(0);
        return;
    }
    let shift = super::tables::ROW_SHIFT[tx as usize] as u32;
    let slim = lw.abs_diff(lh) == 1;
    if seen == 0 && kind == 0 {
        // the same everywhere
        let mut v = co[0];
        if slim { v = v * 2896 + 2048 >> 12; }
        v = (v * 2896 + 2048 >> 12) + (1 << shift >> 1) >> shift;
        v = (v.clamp(-32768, 32767) * 2896 + 2048 >> 12) + 8 >> 4;
        co[0] = 0;
        for y in 0..h { S::add(&mut px[o + y * st..][..w], v, top); }
        return;
    }
    let high = lh.min(5);
    let (rows, cols) = ((seen & (1 << high) - 1) + 1, (seen >> high) + 1);
    let (down, along) = (DOWN[kind as usize & 15], ALONG[kind as usize & 15]);
    let mid = &mut *room.mid;
    // nothing grows far beyond the sum of all, so most pictures with 10 bits need no more room than others
    let far = S::WIDE && co[..cols << high].iter().map(|v| v.unsigned_abs() as u64).sum::<u64>() >= 1 << 14;
    if far { lines::<Far>(co, mid, lw, 1 << high, rows, cols, along, slim, shift); } else { lines::<Near>(co, mid, lw, 1 << high, rows, cols, along, slim, shift); }
    co[..cols << high].fill(0);
    columns(px, o, st, mid, w, lh, rows, down, top);
}
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn columns<S: Sample>(px: &mut [S], o: usize, st: usize, mid: &[i16; 64 * 64], w: usize, n: usize, rows: usize, kind: u8, top: i32) {
    let h = 1 << n;
    for x in (0..w).step_by(8) {
        let mut t = [Near::zero(); 64];
        for y in (0..rows).step_by(8) { t[y..][..8].copy_from_slice(&Near::turned(&mid[x * 64 + y..])); }
        wave(&mut t, n, kind, rows, 4);
        // lines that are nothing stay so
        for y in 0..if kind == 3 { rows } else { h } {
            let d = &mut px[o + (if kind == 2 { h - 1 - y } else { y }) * st + x..];
            let v = t[y & 63].keep();
            if w == 4 { S::put(&mut d[..4], &v, top); } else { S::put(&mut d[..8], &v, top); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Numbers that fit into 16 bits come out the same from both ways.
    #[test]
    fn lanes() {
        let mut x = 7u32;
        let mut any = |n: usize| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x as usize % n };
        for _ in 0..3000 {
            let (tx, along) = (any(19), any(4) as u8);
            let (lw, lh) = (TX_W[tx] as usize, TX_H[tx] as usize);
            let along = if lw == 6 { 0 } else if lw == 5 { [0, 3][along as usize & 1] } else { along };
            let (high, wide) = (lh.min(5), lw.min(5));
            let (rows, cols) = (1 + any(1 << high), 1 + any(1 << wide));
            let mut co = [0i32; 1024];
            for _ in 0..1 + any(9) { co[(any(cols) << high) + any(rows)] = any(3000) as i32 - 1500; }
            let (mut a, mut b) = (Box::new([0i16; 64 * 64]), Box::new([0i16; 64 * 64]));
            let shift = super::super::tables::ROW_SHIFT[tx] as u32;
            lines::<Near>(&co, &mut a, lw, 1 << high, rows, cols, along, lw.abs_diff(lh) == 1, shift);
            lines::<Far>(&co, &mut b, lw, 1 << high, rows, cols, along, lw.abs_diff(lh) == 1, shift);
            assert!(a == b, "{tx} {along} {rows} {cols}");
        }
    }
}
