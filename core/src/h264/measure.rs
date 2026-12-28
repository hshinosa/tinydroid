//! What an encoder does with samples: compare blocks, transform what is left, round it, and the way back,
//! which has to end where a decoder ends.
use super::pixels::*;
use super::*;
#[cfg(target_arch = "x86_64")]
use std::arch::x86_64::*;

#[cfg(target_arch = "x86_64")]
impl V {
    #[inline(always)] pub fn get(s: &[i16; 8]) -> V { unsafe { V(_mm_loadu_si128(s.as_ptr() as *const __m128i)) } }
    #[inline(always)] pub fn put(self, d: &mut [i16; 8]) { unsafe { _mm_storeu_si128(d.as_mut_ptr() as *mut __m128i, self.0) } }
    #[inline(always)] pub fn max(self, o: V) -> V { unsafe { V(_mm_max_epi16(self.0, o.0)) } }
    #[inline(always)] pub fn flip(self, o: V) -> V { unsafe { V(_mm_xor_si128(self.0, o.0)) } }
    #[inline(always)] pub fn or(self, o: V) -> V { unsafe { V(_mm_or_si128(self.0, o.0)) } }
    /// The upper 16 bits of the products, all without signs
    #[inline(always)] pub fn part(self, o: V) -> V { unsafe { V(_mm_mulhi_epu16(self.0, o.0)) } }
    /// The sums of the first and of the last four
    #[inline(always)] pub fn sums(self) -> [i32; 2] { unsafe { let m = _mm_madd_epi16(self.0, _mm_set1_epi16(1)); let m = _mm_add_epi32(m, _mm_srli_si128::<4>(m)); [_mm_cvtsi128_si32(m), _mm_cvtsi128_si32(_mm_srli_si128::<8>(m))] } }
    /// The first four of both, and the last four
    #[inline(always)] pub fn lo(self, o: V) -> V { unsafe { V(_mm_unpacklo_epi64(self.0, o.0)) } }
    #[inline(always)] pub fn hi(self, o: V) -> V { unsafe { V(_mm_unpackhi_epi64(self.0, o.0)) } }
}
#[cfg(not(target_arch = "x86_64"))]
impl V {
    #[inline(always)] pub fn get(s: &[i16; 8]) -> V { V(*s) }
    #[inline(always)] pub fn put(self, d: &mut [i16; 8]) { *d = self.0; }
    #[inline(always)] pub fn max(self, o: V) -> V { V(std::array::from_fn(|i| self.0[i].max(o.0[i]))) }
    #[inline(always)] pub fn flip(self, o: V) -> V { V(std::array::from_fn(|i| self.0[i] ^ o.0[i])) }
    #[inline(always)] pub fn or(self, o: V) -> V { V(std::array::from_fn(|i| self.0[i] | o.0[i])) }
    #[inline(always)] pub fn part(self, o: V) -> V { V(std::array::from_fn(|i| (self.0[i] as u16 as u32 * o.0[i] as u16 as u32 >> 16) as i16)) }
    #[inline(always)] pub fn sums(self) -> [i32; 2] { let s = |k: usize| self.0[k..k + 4].iter().map(|v| *v as i32).sum(); [s(0), s(4)] }
    #[inline(always)] pub fn lo(self, o: V) -> V { let (a, b) = (self.0, o.0); V([a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3]]) }
    #[inline(always)] pub fn hi(self, o: V) -> V { let (a, b) = (self.0, o.0); V([a[4], a[5], a[6], a[7], b[4], b[5], b[6], b[7]]) }
}
impl V { #[inline(always)] fn size(self) -> V { self.max(V::all(0) - self) } }
/// Two blocks of 4x4 side by side: rows become columns in each of them.
#[cfg(target_arch = "x86_64")]
#[inline(always)]
fn turn(v: [V; 4]) -> [V; 4] {
    unsafe {
        let (a, b, c, d) = (_mm_unpacklo_epi16(v[0].0, v[1].0), _mm_unpackhi_epi16(v[0].0, v[1].0), _mm_unpacklo_epi16(v[2].0, v[3].0), _mm_unpackhi_epi16(v[2].0, v[3].0));
        let (e, f, g, h) = (_mm_unpacklo_epi32(a, c), _mm_unpackhi_epi32(a, c), _mm_unpacklo_epi32(b, d), _mm_unpackhi_epi32(b, d));
        [V(_mm_unpacklo_epi64(e, g)), V(_mm_unpackhi_epi64(e, g)), V(_mm_unpacklo_epi64(f, h)), V(_mm_unpackhi_epi64(f, h))]
    }
}
#[cfg(not(target_arch = "x86_64"))]
#[inline(always)]
fn turn(v: [V; 4]) -> [V; 4] { std::array::from_fn(|i| V(std::array::from_fn(|k| v[k & 3].0[(k & 4) + i]))) }

/// Where a block of samples begins, and how far it is from line to line
#[derive(Clone, Copy)]
pub struct At<'a> { pub d: &'a [u8], pub o: usize, pub st: usize }
/// How far two blocks are apart: the sum of all differences
#[inline(always)]
pub fn sad<const W: usize>(a: At, b: At, h: usize) -> u32 {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        let mut n = _mm_setzero_si128();
        for y in 0..h {
            let (r, q) = (row::<W>(a.d, a.o + y * a.st).as_ptr() as *const __m128i, row::<W>(b.d, b.o + y * b.st).as_ptr() as *const __m128i);
            n = _mm_add_epi64(n, if W == 16 { _mm_sad_epu8(_mm_loadu_si128(r), _mm_loadu_si128(q)) } else { _mm_sad_epu8(_mm_loadl_epi64(r), _mm_loadl_epi64(q)) });
        }
        (_mm_cvtsi128_si32(n) + _mm_cvtsi128_si32(_mm_srli_si128::<8>(n))) as u32
    }
    #[cfg(not(target_arch = "x86_64"))]
    { let mut n = 0; for y in 0..h { let (r, q) = (row::<W>(a.d, a.o + y * a.st), row::<W>(b.d, b.o + y * b.st)); let mut l = 0u16; for x in 0..W { l += r[x].abs_diff(q[x]) as u16; } n += l as u32; } n }
}
#[inline(always)]
fn less(a: At, b: At, x: usize, y: usize) -> V { V::load::<8>(a.d, a.o + y * a.st + x) - V::load::<8>(b.d, b.o + y * b.st + x) }
/// Sums and differences of four, except that the last step is left out: the two that it would make are together twice the greater one of the two before.
#[inline(always)]
fn waves(v: [V; 4]) -> V {
    let (a, b, c, d) = (v[0] + v[1], v[0] - v[1], v[2] + v[3], v[2] - v[3]);
    let v = turn([a + c, b + d, a - c, b - d]);
    let (a, b, c, d) = (v[0] + v[1], v[0] - v[1], v[2] + v[3], v[2] - v[3]);
    a.size().max(c.size()) + b.size().max(d.size())
}
/// How much there is to write if one block is made from another: half the sum of a small transform (Hadamard) of the difference
#[inline(always)]
pub fn satd<const W: usize>(a: At, b: At, h: usize) -> u32 {
    let mut n = V::all(0);
    for y in (0..h).step_by(4) { for x in (0..W).step_by(8) { n = n + waves(std::array::from_fn(|k| less(a, b, x, y + k))); } }
    let s = n.sums();
    (s[0] + s[1]) as u32
}
/// The same for two blocks of 4x4 at once, compared with `s`
#[inline(always)]
pub fn pair(s: &Small, a: &Small, b: &Small) -> [u32; 2] {
    let two = |a: [u8; 4], b: [u8; 4]| V::from(((u32::from_le_bytes(b) as u64) << 32 | u32::from_le_bytes(a) as u64).to_le_bytes());
    waves(std::array::from_fn(|k| two(s[k], s[k]) - two(a[k], b[k]))).sums().map(|v| v as u32)
}

pub type Small = [[u8; 4]; 4];
/// All nine ways to make a 4x4 block from its `edges`, as `directional` does them one by one. Most of them are pieces of the same few lines.
pub fn ways(e: &[i32; 28], avail: (bool, bool)) -> [Small; 9] {
    const C: usize = 5;
    let (mut a, mut f, mut s) = ([0u8; 16], [0u8; 16], [0u8; 16]);
    for i in 0..16 { s[i] = e[i] as u8; a[i] = ((e[i] + e[i + 1] + 1) >> 1) as u8; }
    for i in 1..16 { f[i] = ((e[i - 1] + 2 * e[i] + e[i + 1] + 2) >> 2) as u8; }
    let four = |t: &[u8; 16], i: usize| *row::<4>(t, i);
    let mut dc = [[0; 4]; 4];
    directional::<4>(dc.as_flattened_mut(), 0, 4, 2, e, avail);
    let down = [a[C - 4], f[C - 3], a[C - 3], f[C - 2], a[C - 2], f[C - 1], a[C - 1], f[C], f[C + 1], f[C + 2], 0, 0, 0, 0, 0, 0];
    let up = [a[C - 2], f[C - 2], a[C - 3], f[C - 3], a[C - 4], f[C - 4], s[1], s[1], s[1], s[1], 0, 0, 0, 0, 0, 0];
    [
        [four(&s, C + 1); 4],
        [4, 3, 2, 1].map(|i| [s[i]; 4]),
        dc,
        [2, 3, 4, 5].map(|i| four(&f, C + i)),
        [0, 1, 2, 3].map(|i| four(&f, C - i)),
        [four(&a, C), four(&f, C), [f[C - 1], a[C], a[C + 1], a[C + 2]], [f[C - 2], f[C], f[C + 1], f[C + 2]]],
        [6, 4, 2, 0].map(|i| four(&down, i)),
        [four(&a, C + 1), four(&f, C + 2), four(&a, C + 2), four(&f, C + 3)],
        [0, 2, 4, 6].map(|i| four(&up, i)),
    ]
}

// ---- transform ----
/// The coefficients of a 4x4 block column by column: that saves turning them twice.
pub type Co = [i16; 16];
/// The order in which they are written
pub const SCAN: [u8; 16] = { let mut t = [0; 16]; let mut i = 0; while i < 16 { let r = ZZ4[i]; t[i] = r % 4 * 4 + r / 4; i += 1; } t };
/// Everything that depends on the quantiser: how coefficients become levels, what is added before (intra, inter), and what a level is worth.
/// `dc` and `by` are for the DC of several blocks: it is multiplied with the first number, and the point stands so many bits from the right.
pub struct Step { mf: Co, add: [Co; 2], pub worth: Co, dc: i32, by: u32 }
pub static STEPS: [Step; 52] = {
    // the levels' worth is normAdjust4x4 of the standard (8-315), and what they are divided by belongs to it
    const TO: [[i32; 3]; 6] = [[13107, 5243, 8066], [11916, 4660, 7490], [10082, 4194, 6554], [9362, 3647, 5825], [8192, 3355, 5243], [7282, 2893, 4559]];
    const FROM: [[i32; 3]; 6] = [[10, 16, 13], [11, 18, 14], [13, 20, 16], [14, 23, 18], [16, 25, 20], [18, 29, 23]];
    const NO: Step = Step { mf: [0; 16], add: [[0; 16]; 2], worth: [0; 16], dc: 0, by: 0 };
    let mut t = [NO; 52];
    let mut q = 0;
    while q < 52 {
        let mut i = 0;
        while i < 16 {
            let k = match (i / 4 % 2, i % 2) { (0, 0) => 0, (1, 1) => 1, _ => 2 };
            let m = ((TO[q % 6][k] << 2 >> (q / 6)) + 1) >> 1;
            t[q].mf[i] = m as i16;
            // it is rounded up from two thirds of a step on, and in pictures made from others, where most of it is noise, from five sixths on
            t[q].add[0][i] = (65536 * 21 / 64 / m) as i16;
            t[q].add[1][i] = (65536 * 11 / 64 / m) as i16;
            t[q].worth[i] = (FROM[q % 6][k] << (q / 6)) as i16;
            i += 1;
        }
        t[q].dc = TO[q % 6][0];
        t[q].by = 16 + q as u32 / 6;
        q += 1;
    }
    t
};
#[inline(always)] fn halves(c: &Co) -> [V; 2] { let (a, b) = c.split_at(8); [V::get(a.try_into().unwrap()), V::get(b.try_into().unwrap())] }
#[inline(always)] fn keep(v: [V; 2], c: &mut Co) { let (a, b) = c.split_at_mut(8); v[0].put(a.try_into().unwrap()); v[1].put(b.try_into().unwrap()); }
/// What the difference of two areas of 8x4 is made of: the left half of them and the right one
#[inline(always)]
pub fn forward(a: At, b: At) -> [Co; 2] {
    let go = |v: [V; 4]| { let (a, b, c, d) = (v[0] + v[3], v[1] + v[2], v[0] - v[3], v[1] - v[2]); [a + b, c + c + d, a - b, c - d - d] };
    let v = go(turn(go(std::array::from_fn(|k| less(a, b, 0, k)))));
    let mut c = [[0; 16]; 2];
    keep([v[0].lo(v[1]), v[2].lo(v[3])], &mut c[0]);
    keep([v[0].hi(v[1]), v[2].hi(v[3])], &mut c[1]);
    c
}
/// Coefficients become levels. True if there is one that is not 0.
#[inline(always)]
pub fn round(c: &mut Co, s: &Step, inter: bool) -> bool {
    let (v, m, a) = (halves(c), halves(&s.mf), halves(&s.add[inter as usize]));
    let r = [0, 1].map(|i| { let sign = v[i].shr::<15>(); (v[i].size() + a[i]).part(m[i]).flip(sign) - sign });
    keep(r, c);
    let any = r[0].or(r[1]);
    let any = any.or(any.hi(any));
    #[cfg(target_arch = "x86_64")]
    return unsafe { _mm_cvtsi128_si64(any.0) != 0 };
    #[cfg(not(target_arch = "x86_64"))]
    return any.0[..4].iter().any(|v| *v != 0);
}
/// The same for the DC of 16 blocks (already halved) or of 4, after a transform of their own
pub fn round_dc(v: i32, s: &Step, inter: bool) -> i32 { let n = ((v.abs() as i64 * s.dc as i64 + ((if inter { 11i64 } else { 21 }) << s.by >> 6)) >> s.by) as i32; if v < 0 { -n } else { n } }
/// Levels become coefficients again.
#[inline(always)]
pub fn worth(c: &mut Co, s: &Step) { let (v, w) = (halves(c), halves(&s.worth)); keep([v[0] * w[0], v[1] * w[1]], c); }
/// With coarser steps than this the way back needs 32 bits.
pub const COARSEST: usize = 40;
/// Add what two blocks side by side contain. With coarse steps the numbers on the way may need more than 16 bits.
#[inline(always)]
pub fn back(d: &mut [u8], o: usize, st: usize, c: [&Co; 2], coarse: bool) {
    if coarse {
        for (k, c) in c.into_iter().enumerate() { let mut t = [0; 16]; for i in 0..16 { t[i % 4 * 4 + i / 4] = c[i] as i32; } add4(d, o + k * 4, st, &mut t); }
        return;
    }
    let (l, r) = (halves(c[0]), halves(c[1]));
    let go = |v: [V; 4]| { let (a, b, c, d) = (v[0] + v[2], v[0] - v[2], v[1].shr::<1>() - v[3], v[1] + v[3].shr::<1>()); [a + d, b + c, b - c, a - d] };
    let v = go(turn(go([l[0].lo(r[0]), l[0].hi(r[0]), l[1].lo(r[1]), l[1].hi(r[1])])));
    let out = &mut Out { d, o, st };
    for y in 0..4 { ((v[y] + V::all(32)).shr::<6>() + V::load::<8>(out.d, o + y * st)).store::<8>(out, 0, y); }
}
/// The mean of two blocks
#[inline(always)]
pub fn between<const W: usize>(a: At, b: At, h: usize) -> Block {
    let mut t = [0; 256];
    for y in 0..h {
        let (r, q, d) = (row::<W>(a.d, a.o + y * a.st), row::<W>(b.d, b.o + y * b.st), &mut t[y * 16..][..W]);
        for x in 0..W { d[x] = ((r[x] as u16 + q[x] as u16 + 1) >> 1) as u8; }
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Numbers that look like chance, always the same ones
    fn noise(n: usize, mut s: u32) -> Vec<u8> { (0..n).map(|_| { s = s.wrapping_mul(1664525).wrapping_add(1013904223); (s >> 24) as u8 }).collect() }
    #[test]
    fn all_ways_at_once_are_as_one_by_one() {
        for k in 0..50 {
            let d = noise(256, k);
            let e = edges::<4>(&d, 5 * 16 + 5, 16, (true, true, true, k % 2 == 0));
            let all = ways(&e, (true, true));
            for m in 0..9 { let mut t = [[0; 4]; 4]; directional::<4>(t.as_flattened_mut(), 0, 4, m as i8, &e, (true, true)); assert_eq!(all[m], t, "mode {m}"); }
        }
    }
    #[test]
    fn the_way_back_is_that_of_the_decoder() {
        for q in 12..=COARSEST {
            let (a, b) = (noise(32, q as u32), noise(32, 99 + q as u32));
            let mut c = forward(At { d: &a, o: 0, st: 8 }, At { d: &b, o: 0, st: 8 });
            let mut o = [b.clone(), b.clone()];
            for c in &mut c { round(c, &STEPS[q], q & 1 == 0); worth(c, &STEPS[q]); }
            for (i, o) in o.iter_mut().enumerate() { back(o, 0, 8, [&c[0], &c[1]], i == 0); }
            assert_eq!(o[0], o[1]);
            // and near the picture that it is made of: no sample is off by more than a few steps
            let far = o[0].iter().zip(&a).map(|(x, y)| x.abs_diff(*y) as f32).sum::<f32>() / 32.;
            assert!(far < 0.7 * 2f32.powf(q as f32 / 6.), "{q}: {far}");
        }
    }
    #[test]
    fn differences_are_measured_as_written_in_books() {
        let (a, b) = (noise(256, 1), noise(256, 2));
        let (x, y) = (At { d: &a, o: 0, st: 16 }, At { d: &b, o: 0, st: 16 });
        assert_eq!(sad::<16>(x, y, 16), a.iter().zip(&b).map(|(a, b)| a.abs_diff(*b) as u32).sum::<u32>());
        let mut n = 0;
        for k in 0..16 {
            let d: Vec<i32> = (0..16).map(|i| { let o = k / 4 * 64 + k % 4 * 4 + i / 4 * 16 + i % 4; a[o] as i32 - b[o] as i32 }).collect();
            for u in 0..4usize { for v in 0..4usize { let mut s = 0; for i in 0..16usize { let sign = ((i % 4 & u).count_ones() + (i / 4 & v).count_ones()) & 1; s += if sign == 1 { -d[i] } else { d[i] }; } n += s.unsigned_abs(); } }
        }
        assert_eq!(satd::<16>(x, y, 16), n / 2);
    }
}
