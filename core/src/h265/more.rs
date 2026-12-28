//! The inner loops of `wide` for samples with more than 8 bits, which are kept in 16: eight at a time. `bits` is at most 12, so sums of samples have
//! no room in 16 bits, but what they become does.
use super::wide::{get, pair, set, sure, turn8};
use super::*;
use std::arch::x86_64::*;

#[inline(always)] unsafe fn load(p: *const u16) -> __m128i { _mm_loadu_si128(p as *const __m128i) }
/// Write the first w of 8 samples.
#[inline(always)] unsafe fn tail(d: *mut u16, v: __m128i, w: usize) {
    if w >= 8 { return _mm_storeu_si128(d as *mut __m128i, v); }
    let v = if w >= 4 { _mm_storel_epi64(d as *mut __m128i, v); _mm_unpackhi_epi64(v, v) } else { v };
    if w & 2 != 0 { (d.add(w & 4) as *mut i32).write_unaligned(_mm_cvtsi128_si32(v)); }
}
/// Between nothing and the greatest value
#[inline(always)] unsafe fn within(v: __m128i, top: __m128i) -> __m128i { _mm_min_epi16(_mm_max_epi16(v, _mm_setzero_si128()), top) }
#[inline(always)] unsafe fn most(bits: u32) -> __m128i { _mm_set1_epi16(<u16 as Sample>::top(bits) as i16) }

pub fn full(d: &mut [i16], s: &[u16], o: usize, st: usize, w: usize, h: usize, bits: u32) {
    let w = w.next_multiple_of(8);
    sure(s.len(), o, st, w, h); sure(d.len(), 0, 64, w, h);
    unsafe { let k = _mm_cvtsi32_si128(14 - bits as i32); for y in 0..h { for x in (0..w).step_by(8) { set(d.as_mut_ptr().add(y * 64 + x), _mm_sll_epi16(load(s.as_ptr().add(o + y * st + x)), k)); } } }
}
pub fn across<const N: usize>(d: &mut [i16], s: &[u16], o: usize, st: usize, w: usize, h: usize, k: &[i16; N], bits: u32) {
    let w = w.next_multiple_of(8);
    let o = o + 1 - N / 2;
    sure(s.len(), o, st, w + 8, h); sure(d.len(), 0, 64, w, h);
    unsafe {
        let c: [__m128i; 4] = std::array::from_fn(|i| if i * 2 < N { pair(k[i * 2], k[i * 2 + 1]) } else { _mm_setzero_si128() });
        let sh = _mm_cvtsi32_si128(bits as i32 - 8);
        for y in 0..h {
            for x in (0..w).step_by(8) {
                let p = s.as_ptr().add(o + y * st + x);
                // every second result, and those between
                let sum = |p: *const u16| { let mut t = _mm_madd_epi16(load(p), c[0]); for i in 1..N / 2 { t = _mm_add_epi32(t, _mm_madd_epi16(load(p.add(2 * i)), c[i])); } _mm_sra_epi32(t, sh) };
                set(d.as_mut_ptr().add(y * 64 + x), _mm_blend_epi16::<0xaa>(sum(p), _mm_slli_epi32::<16>(sum(p.add(1)))));
            }
        }
    }
}
pub fn down<const N: usize>(d: &mut [i16], s: &[u16], o: usize, st: usize, w: usize, h: usize, k: &[i16; N], bits: u32) {
    let w = w.next_multiple_of(8);
    let o = o - (N / 2 - 1) * st;
    sure(s.len(), o, st, w, h + N - 1); sure(d.len(), 0, 64, w, h);
    unsafe {
        let c: [__m128i; 4] = std::array::from_fn(|i| if i * 2 < N { pair(k[i * 2], k[i * 2 + 1]) } else { _mm_setzero_si128() });
        let sh = _mm_cvtsi32_si128(bits as i32 - 8);
        for x in (0..w).step_by(8) {
            let r = |y: usize| load(s.as_ptr().add(o + y * st + x));
            let mut l: [__m128i; 8] = std::array::from_fn(|i| if i < N - 1 { r(i) } else { _mm_setzero_si128() });
            for y in 0..h {
                l[N - 1] = r(y + N - 1);
                let (mut a, mut b) = (_mm_madd_epi16(_mm_unpacklo_epi16(l[0], l[1]), c[0]), _mm_madd_epi16(_mm_unpackhi_epi16(l[0], l[1]), c[0]));
                for i in 1..N / 2 { a = _mm_add_epi32(a, _mm_madd_epi16(_mm_unpacklo_epi16(l[i * 2], l[i * 2 + 1]), c[i])); b = _mm_add_epi32(b, _mm_madd_epi16(_mm_unpackhi_epi16(l[i * 2], l[i * 2 + 1]), c[i])); }
                set(d.as_mut_ptr().add(y * 64 + x), _mm_packs_epi32(_mm_sra_epi32(a, sh), _mm_sra_epi32(b, sh)));
                for i in 0..N - 1 { l[i] = l[i + 1]; }
            }
        }
    }
}
pub fn put(d: &mut [u16], st: usize, a: &Way14, w: usize, h: usize, bits: u32) {
    sure(d.len(), 0, st, w, h); sure(a.len(), 0, 64, w.next_multiple_of(8), h);
    unsafe {
        let (half, sh, top) = (_mm_set1_epi16(1 << 13 - bits), _mm_cvtsi32_si128(14 - bits as i32), most(bits));
        for y in 0..h { for x in (0..w).step_by(8) { tail(d.as_mut_ptr().add(y * st + x), within(_mm_sra_epi16(_mm_adds_epi16(get(a.as_ptr().add(y * 64 + x)), half), sh), top), w - x); } }
    }
}
pub fn mean(d: &mut [u16], st: usize, a: &Way14, b: &Way14, w: usize, h: usize, bits: u32) {
    sure(d.len(), 0, st, w, h); sure(a.len(), 0, 64, w.next_multiple_of(8), h);
    unsafe {
        let (half, sh, top) = (_mm_set1_epi16(1 << 14 - bits), _mm_cvtsi32_si128(15 - bits as i32), most(bits));
        for y in 0..h { for x in (0..w).step_by(8) {
            let v = _mm_adds_epi16(_mm_adds_epi16(get(a.as_ptr().add(y * 64 + x)), get(b.as_ptr().add(y * 64 + x))), half);
            tail(d.as_mut_ptr().add(y * st + x), within(_mm_sra_epi16(v, sh), top), w - x);
        } }
    }
}
pub fn plus(d: &mut [u16], st: usize, r: &[i16; 1024], n: usize, bits: u32) {
    sure(d.len(), 0, st, n, n);
    unsafe {
        let top = most(bits);
        if n == 4 { for y in 0..4 { let p = d.as_mut_ptr().add(y * st) as *mut __m128i; _mm_storel_epi64(p, within(_mm_adds_epi16(_mm_loadl_epi64(p), _mm_loadl_epi64(r.as_ptr().add(y * 4) as *const __m128i)), top)); } return; }
        for y in 0..n { for x in (0..n).step_by(8) { let p = d.as_mut_ptr().add(y * st + x); _mm_storeu_si128(p as *mut __m128i, within(_mm_adds_epi16(load(p), get(r.as_ptr().add(y * n + x))), top)); } }
    }
}
pub fn level(d: &mut [u16], st: usize, n: usize, v: i16, bits: u32) {
    sure(d.len(), 0, st, n, n);
    unsafe {
        let (v, top) = (_mm_set1_epi16(v), most(bits));
        for y in 0..n { for x in (0..n).step_by(8) { let p = d.as_mut_ptr().add(y * st + x); if n == 4 { let p = p as *mut __m128i; _mm_storel_epi64(p, within(_mm_adds_epi16(_mm_loadl_epi64(p), v), top)); } else { _mm_storeu_si128(p as *mut __m128i, within(_mm_adds_epi16(load(p), v), top)); } } }
    }
}
pub fn turn(d: &mut [u16], st: usize, t: &[u16; 1024], n: usize) {
    if n == 4 { for y in 0..4 { let d = &mut d[y * st..][..4]; for x in 0..4 { d[x] = t[x * 4 + y]; } } return; }
    sure(d.len(), 0, st, n, n);
    unsafe { for y in (0..n).step_by(8) { for x in (0..n).step_by(8) { let v = turn8(std::array::from_fn(|i| load(t.as_ptr().add((x + i) * n + y)))); for i in 0..8 { _mm_storeu_si128(d.as_mut_ptr().add((y + i) * st + x) as *mut __m128i, v[i]); } } } }
}
pub fn blend(d: &mut [u16], s: &[u16], f: u32, n: usize) {
    assert!(d.len() >= n && s.len() > n);
    unsafe {
        let (c, half) = (pair(32 - f as i16, f as i16), _mm_set1_epi32(16));
        let mix = |v: __m128i| _mm_srai_epi32::<5>(_mm_add_epi32(_mm_madd_epi16(v, c), half));
        if n == 4 { let a = |i: usize| _mm_loadl_epi64(s.as_ptr().add(i) as *const __m128i); let v = mix(_mm_unpacklo_epi16(a(0), a(1))); return _mm_storel_epi64(d.as_mut_ptr() as *mut __m128i, _mm_packs_epi32(v, v)); }
        for x in (0..n).step_by(8) { let (a, b) = (load(s.as_ptr().add(x)), load(s.as_ptr().add(x + 1))); _mm_storeu_si128(d.as_mut_ptr().add(x) as *mut __m128i, _mm_packs_epi32(mix(_mm_unpacklo_epi16(a, b)), mix(_mm_unpackhi_epi16(a, b)))); }
    }
}
/// Do `f` for 8 samples at a time; the last ones, fewer than 8, through a buffer.
#[inline(always)] unsafe fn each(d: &mut [u16], s: [&[u16]; 3], f: impl Fn(__m128i, __m128i, __m128i) -> __m128i) {
    let n = d.len();
    let s = s.map(|s| s[..n].as_ptr());
    let mut i = 0;
    while i + 8 <= n { _mm_storeu_si128(d.as_mut_ptr().add(i) as *mut __m128i, f(load(s[0].add(i)), load(s[1].add(i)), load(s[2].add(i)))); i += 8; }
    if i < n {
        let t: [[u16; 8]; 3] = std::array::from_fn(|k| { let mut t = [0; 8]; std::ptr::copy_nonoverlapping(s[k].add(i), t.as_mut_ptr(), n - i); t });
        let o: [u16; 8] = std::mem::transmute(f(load(t[0].as_ptr()), load(t[1].as_ptr()), load(t[2].as_ptr())));
        d[i..].copy_from_slice(&o[..n - i]);
    }
}
/// The number in a table of bytes for each of eight places
#[inline(always)] unsafe fn pick(t: __m128i, k: __m128i) -> __m128i { _mm_srai_epi16::<8>(_mm_slli_epi16::<8>(_mm_shuffle_epi8(t, k))) }
pub fn edge(d: &mut [u16], s: &[u16], a: &[u16], b: &[u16], off: &[i8; 4], bits: u32) {
    unsafe {
        let t = _mm_setr_epi8(off[0], off[1], 0, off[2], off[3], 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        let (two, top) = (_mm_set1_epi16(2), most(bits));
        each(d, [s, a, b], |s, a, b| {
            let sign = |x: __m128i| _mm_sub_epi16(_mm_cmpgt_epi16(x, s), _mm_cmpgt_epi16(s, x));
            within(_mm_add_epi16(s, pick(t, _mm_add_epi16(two, _mm_add_epi16(sign(a), sign(b))))), top)
        });
    }
}
pub fn band(d: &mut [u16], s: &[u16], from: u8, off: &[i8; 4], bits: u32) {
    unsafe {
        let t = _mm_setr_epi8(off[0], off[1], off[2], off[3], 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        let (sh, m, from, last, top) = (_mm_cvtsi32_si128(bits as i32 - 5), _mm_set1_epi16(31), _mm_set1_epi16(from as i16), _mm_set1_epi16(15), most(bits));
        each(d, [s, s, s], |s, _, _| within(_mm_add_epi16(s, pick(t, _mm_min_epi16(_mm_and_si128(_mm_sub_epi16(_mm_srl_epi16(s, sh), from), m), last))), top));
    }
}
