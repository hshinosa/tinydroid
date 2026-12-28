//! Samples from another picture, moved or bent, and how two guesses become one.
use super::tables::*;
use super::Sample;

/// One plane of another picture: where it begins, from line to line, and its size
#[derive(Clone, Copy)]
pub struct Plane<'a, S> { pub px: &'a [S], pub o: usize, pub st: usize, pub w: i32, pub h: i32 }
/// Lines of a guess that is not complete yet are so long. Its values have 4 bits more than the samples.
pub const LINE: usize = 128;
pub type Half = [i16; LINE * LINE];
/// What is taken off such values so that they fit
#[inline(always)] pub fn less<S: Sample>() -> i32 { if S::WIDE { 8192 } else { 0 } }

/// Room for the work
pub struct Room { mid: Vec<i16>, near: Vec<u16>, far: Vec<i16> }
impl Default for Room { fn default() -> Room { Room { mid: vec![0; LINE * (LINE + 7)], near: vec![0; (LINE + 16) * (LINE + 8)], far: vec![] } } }

/// Eight lines (or columns, with k = 1) of `s` make one; o is the first of them. Then `add` comes to each sum, and the last n bits go. It writes whole groups of eight.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn tap<S: Sample>(s: &[S], o: usize, k: usize, w: usize, f: &[i8; 8], add: i32, n: u32, d: &mut [i16]) {
    #[cfg(target_arch = "x86_64")]
    { let w = w.next_multiple_of(8); if o + 7 * k + w <= s.len() && w <= d.len() { return unsafe { if S::WIDE { lanes::words(s.as_ptr().add(o) as *const i16, k, w, f, add, n, d) } else { lanes::bytes(s.as_ptr().add(o) as *const u8, k, w, f, add, n, d) } }; } }
    tap_plain(|x, i| s[o + i * k + x].int(), w, f, add, n, d);
}
/// The same for sums that a first round has left
#[inline(always)]
fn tap2(s: &[i16], o: usize, w: usize, f: &[i8; 8], add: i32, n: u32, d: &mut [i16]) {
    #[cfg(target_arch = "x86_64")]
    { let w = w.next_multiple_of(8); if o + 7 * LINE + w <= s.len() && w <= d.len() { return unsafe { lanes::words(s.as_ptr().add(o), LINE, w, f, add, n, d) }; } }
    tap_plain(|x, i| s[o + i * LINE + x] as i32, w, f, add, n, d);
}
#[inline(always)]
fn tap_plain(s: impl Fn(usize, usize) -> i32, w: usize, f: &[i8; 8], add: i32, n: u32, d: &mut [i16]) { for (x, d) in d[..w].iter_mut().enumerate() { *d = ((0..8).map(|i| s(x, i) * f[i] as i32).sum::<i32>() + add >> n) as i16; } }
/// A line is complete.
#[inline(always)]
fn done<S: Sample>(d: &mut [S], s: &[i16], add: i16, n: u32, top: i32) {
    let (top, k) = (top as i16, s.len().min(d.len()) & !7);
    let mut to = d.chunks_exact_mut(8);
    let mut from = s.chunks_exact(8);
    for (d, s) in (&mut to).zip(&mut from) { let s: &[i16; 8] = s.try_into().unwrap(); let v: [i16; 8] = std::array::from_fn(|i| (s[i] + add >> n).max(0).min(top)); for i in 0..8 { d[i] = S::of(v[i] as i32); } }
    for (d, s) in to.into_remainder().iter_mut().zip(&s[k..]) { *d = S::of((*s + add >> n).clamp(0, top) as i32); }
}
#[cfg(target_arch = "x86_64")]
mod lanes {
    use std::arch::x86_64::*;
    #[inline(always)] unsafe fn pair(a: i8, b: i8) -> __m128i { _mm_set1_epi16(i16::from_le_bytes([a as u8, b as u8])) }
    #[inline(always)] unsafe fn pair2(a: i8, b: i8) -> __m128i { _mm_set1_epi32(a as i16 as u16 as i32 | (b as i32) << 16) }
    /// Which of the filter's four pairs count. Most filters have six numbers, many have four or two.
    fn part(f: &[i8; 8]) -> (usize, usize) { if f[0] | f[1] | f[6] | f[7] == 0 { (2, 6) } else if f[0] | f[7] == 0 { (1, 7) } else { (0, 8) } }
    /// Samples of 8 bits. The filters are halved, so 16 bits are enough for every sum. All that is read has to be there: 8 lines of w, k from each other, and w is a multiple of 8.
    #[inline(always)]
    pub unsafe fn bytes(s: *const u8, k: usize, w: usize, f: &[i8; 8], add: i32, n: u32, d: &mut [i16]) {
        if w >= 16 && super::super::avx() { return bytes2(s, k, w, f, add, n, d); }
        let (a, z) = part(f);
        let (add, n) = (_mm_set1_epi16(add as i16), _mm_cvtsi32_si128(n as i32));
        let at = |i: usize, x: usize| _mm_loadl_epi64(s.add(i * k + x) as *const __m128i);
        for x in (0..w).step_by(8) {
            let mut v = add;
            let mut i = a;
            while i < z { v = _mm_add_epi16(v, _mm_maddubs_epi16(_mm_unpacklo_epi8(at(i, x), at(i + 1, x)), pair(f[i], f[i + 1]))); i += 2; }
            _mm_storeu_si128(d.as_mut_ptr().add(x) as *mut __m128i, _mm_sra_epi16(v, n));
        }
    }
    #[target_feature(enable = "avx2")]
    unsafe fn bytes2(s: *const u8, k: usize, w: usize, f: &[i8; 8], add: i32, n: u32, d: &mut [i16]) {
        let (a, z) = part(f);
        let (add, n) = (_mm256_set1_epi16(add as i16), _mm_cvtsi32_si128(n as i32));
        let c: [__m256i; 4] = std::array::from_fn(|i| { let i = 2 * i + (a & 1); _mm256_set1_epi16(if i > 6 { 0 } else { i16::from_le_bytes([f[i] as u8, f[i + 1] as u8]) }) });
        let at = |i: usize, x: usize| _mm_loadu_si128(s.add(i * k + x) as *const __m128i);
        let mut x = 0;
        while x < w {
            // the last ones are done again if there are only eight more
            let p = x.min(w - 16);
            let mut v = add;
            let mut i = a;
            while i < z { v = _mm256_add_epi16(v, _mm256_maddubs_epi16(two(at(i, p), at(i + 1, p)), c[i / 2])); i += 2; }
            _mm256_storeu_si256(d.as_mut_ptr().add(p) as *mut __m256i, _mm256_sra_epi16(v, n));
            x += 16;
        }
    }
    #[inline] #[target_feature(enable = "avx2")]
    unsafe fn two(a: __m128i, b: __m128i) -> __m256i { _mm256_set_m128i(_mm_unpackhi_epi8(a, b), _mm_unpacklo_epi8(a, b)) }
    /// The same for numbers of 16 bits
    #[inline(always)]
    pub unsafe fn words(s: *const i16, k: usize, w: usize, f: &[i8; 8], add: i32, n: u32, d: &mut [i16]) {
        if w >= 16 && super::super::avx() { return words2(s, k, w, f, add, n, d); }
        let (a, z) = part(f);
        let (add, n) = (_mm_set1_epi32(add), _mm_cvtsi32_si128(n as i32));
        let at = |i: usize, x: usize| _mm_loadu_si128(s.add(i * k + x) as *const __m128i);
        for x in (0..w).step_by(8) {
            let (mut l, mut h) = (add, add);
            let mut i = a;
            while i < z {
                let (p, q, c) = (at(i, x), at(i + 1, x), pair2(f[i], f[i + 1]));
                l = _mm_add_epi32(l, _mm_madd_epi16(_mm_unpacklo_epi16(p, q), c));
                h = _mm_add_epi32(h, _mm_madd_epi16(_mm_unpackhi_epi16(p, q), c));
                i += 2;
            }
            _mm_storeu_si128(d.as_mut_ptr().add(x) as *mut __m128i, _mm_packs_epi32(_mm_sra_epi32(l, n), _mm_sra_epi32(h, n)));
        }
    }
    #[target_feature(enable = "avx2")]
    unsafe fn words2(s: *const i16, k: usize, w: usize, f: &[i8; 8], add: i32, n: u32, d: &mut [i16]) {
        let (a, z) = part(f);
        let (add, n) = (_mm256_set1_epi32(add), _mm_cvtsi32_si128(n as i32));
        let at = |i: usize, x: usize| _mm256_loadu_si256(s.add(i * k + x) as *const __m256i);
        let mut x = 0;
        while x < w {
            let g = x.min(w - 16);
            let (mut l, mut h) = (add, add);
            let mut i = a;
            while i < z {
                let (p, q, c) = (at(i, g), at(i + 1, g), _mm256_set1_epi32(f[i] as i16 as u16 as i32 | (f[i + 1] as i32) << 16));
                l = _mm256_add_epi32(l, _mm256_madd_epi16(_mm256_unpacklo_epi16(p, q), c));
                h = _mm256_add_epi32(h, _mm256_madd_epi16(_mm256_unpackhi_epi16(p, q), c));
                i += 2;
            }
            _mm256_storeu_si256(d.as_mut_ptr().add(g) as *mut __m256i, _mm256_packs_epi32(_mm256_sra_epi32(l, n), _mm256_sra_epi32(h, n)));
            x += 16;
        }
    }
}
fn kind(filter: u8, n: usize) -> usize { if n <= 4 { match filter { 0 | 2 => 4, 1 => 5, f => f as usize } } else { filter as usize } }
/// Where a block comes from: its first sample in 1024th, and how far it is to the next one
#[derive(Clone, Copy)]
pub struct Place { pub x: i32, pub y: i32, pub dx: i32, pub dy: i32 }

/// The block that a motion leads to. What it gives still has 4 bits more, less `less`.
#[allow(clippy::too_many_arguments)]
pub fn fetch<S: Sample>(d: &mut Out<S>, r: &Plane<S>, p: Place, w: usize, h: usize, filter: [u8; 2], m: &mut Room, top: i32) {
    let (fy, fx) = (&SUBPEL[kind(filter[0], h).min(5)], &SUBPEL[kind(filter[1], w).min(5)]);
    let one = p.dx == 1024 && p.dy == 1024;
    let (cx, cy) = (p.x >> 10, p.y >> 10);
    // so many samples it takes, with those around the block
    let (nw, nh) = if one { (w + 7, h + 7) } else { ((((w - 1) as i32 * p.dx + (p.x & 1023)) >> 10) as usize + 8, (((h - 1) as i32 * p.dy + (p.y & 1023)) >> 10) as usize + 8) };
    let inside = cx >= 3 && cy >= 3 && cx - 3 + nw as i32 <= r.w && cy - 3 + nh as i32 <= r.h;
    if !one { return scaled(d, r, p, w, h, fx, fy, m, top, nw, nh); }
    let (ix, iy) = ((p.x >> 6 & 15) as usize, (p.y >> 6 & 15) as usize);
    if inside { mix(d, r.px, r.o + (cy as usize - 3) * r.st + cx as usize - 3, r.st, w, h, (ix, iy), &fx[ix], &fy[iy], &mut m.mid, top); return; }
    let mut near = std::mem::take(&mut m.near);
    let st = LINE + 16;
    border(&mut near, st, r, cx - 3, cy - 3, nw, nh);
    // these are 16 bits wide, whatever the samples of the picture are
    match d {
        Out::Px(px, o, t) => mix(&mut Out::Px(px, *o, *t), S::near(&mut near), 0, st, w, h, (ix, iy), &fx[ix], &fy[iy], &mut m.mid, top),
        Out::Half(v) => mix::<S>(&mut Out::Half(v), S::near(&mut near), 0, st, w, h, (ix, iy), &fx[ix], &fy[iy], &mut m.mid, top),
    }
    m.near = near;
}
/// Where the result goes: at once to the picture, or half done to be mixed with another one
pub enum Out<'a, S> { Px(&'a mut [S], usize, usize), Half(&'a mut Half) }
/// A piece that goes over the border, whose last samples go on
pub fn border<S: Sample>(e: &mut [u16], st: usize, r: &Plane<S>, x: i32, y: i32, w: usize, h: usize) {
    let e = S::near(e);
    let k = ((-(x as i64)).max(0) as usize).min(w);
    let have = (r.w as i64 - x.max(0) as i64).clamp(0, (w - k) as i64) as usize;
    for i in 0..h {
        let l = &r.px[r.o + (y as i64 + i as i64).clamp(0, r.h as i64 - 1) as usize * r.st..][..r.w as usize];
        let e = &mut e[i * st..][..w];
        e[..k].fill(l[0]);
        e[k + have..].fill(l[r.w as usize - 1]);
        if have > 0 { e[k..k + have].copy_from_slice(&l[x.max(0) as usize..][..have]); }
    }
}
/// s[o]: the sample three lines above and three columns left of the block
#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn mix<S: Sample>(d: &mut Out<S>, s: &[S], o: usize, st: usize, w: usize, h: usize, (ix, iy): (usize, usize), fx: &[i8; 8], fy: &[i8; 8], mid: &mut [i16], top: i32) {
    let at = o + 3 * st + 3;
    // the filters are halved, so every step has one bit less to go
    let mut row = [0i16; LINE];
    if ix > 0 && iy > 0 { for y in 0..h + 7 { tap(s, o + y * st, 1, w, fx, 2, 2, &mut mid[y * LINE..][..LINE]); } }
    match d {
        Out::Px(px, o0, t) => for y in 0..h {
            let d = &mut px[*o0 + y * *t..][..w];
            match (ix > 0, iy > 0) {
                (false, false) => d.copy_from_slice(&s[at + y * st..][..w]),
                (true, false) => { tap(s, o + (y + 3) * st, 1, w, fx, 2, 2, &mut row); done(d, &row[..w], 8, 4, top); }
                (false, true) => { tap(s, at - 3 * st + y * st, st, w, fy, 32, 6, &mut row); done(d, &row[..w], 0, 0, top); }
                _ => { tap2(mid, y * LINE, w, fy, 512, 10, &mut row); done(d, &row[..w], 0, 0, top); }
            }
        },
        Out::Half(half) => {
            let b = less::<S>();
            for y in 0..h {
                let d = &mut half[y * LINE..][..LINE];
                match (ix > 0, iy > 0) {
                    (false, false) => { let (d, s) = (&mut d[..w], &s[at + y * st..][..w]); for x in 0..w { d[x] = ((s[x].int() << 4) - b) as i16; } }
                    (true, false) => tap(s, o + (y + 3) * st, 1, w, fx, 2 - (b << 2), 2, d),
                    (false, true) => tap(s, at - 3 * st + y * st, st, w, fy, 2 - (b << 2), 2, d),
                    _ => tap2(mid, y * LINE, w, fy, 32 - (b << 6), 6, d),
                }
            }
        }
    }
}
/// From a picture of another size
#[allow(clippy::too_many_arguments)]
#[cold]
fn scaled<S: Sample>(d: &mut Out<S>, r: &Plane<S>, p: Place, w: usize, h: usize, fx: &[[i8; 8]; 16], fy: &[[i8; 8]; 16], m: &mut Room, top: i32, _: usize, nh: usize) {
    let (cx, cy) = (p.x >> 10, p.y >> 10);
    m.far.clear();
    m.far.resize(nh * w, 0);
    let sum = |f: &[i8; 8], v: &dyn Fn(usize) -> i32| (0..8).map(|i| f[i] as i32 * v(i)).sum::<i32>();
    for i in 0..nh {
        let l = &r.px[r.o + (cy as i64 + i as i64 - 3).clamp(0, r.h as i64 - 1) as usize * r.st..][..r.w as usize];
        for x in 0..w { let k = (p.x & 1023) + x as i32 * p.dx; m.far[i * w + x] = (sum(&fx[(k >> 6 & 15) as usize], &|i| l[(cx as i64 + (k >> 10) as i64 + i as i64 - 3).clamp(0, r.w as i64 - 1) as usize].int()) + 2 >> 2) as i16; }
    }
    for y in 0..h {
        let k = (p.y & 1023) + y as i32 * p.dy;
        for x in 0..w {
            let v = sum(&fy[(k >> 6 & 15) as usize], &|i| m.far[((k >> 10) as usize + i) * w + x] as i32);
            match d { Out::Px(px, o, t) => px[*o + y * *t + x] = S::of((v + 512 >> 10).clamp(0, top)), Out::Half(q) => q[y * LINE + x] = ((v + 32 >> 6) - less::<S>()) as i16 }
        }
    }
}

/// The two shears that a bend is made of; None if it bends too much for that
pub fn shear(m: &[i32; 6]) -> Option<[i32; 4]> {
    if m[2] <= 0 { return None; }
    let c = |v: i64| v.clamp(-32768, 32767) as i32;
    let (s, f) = divide(m[2] as i64);
    let round = |v: i64| signed(v, s);
    let v = [c(m[2] as i64 - (1 << 16)), c(m[3] as i64), c(round(((m[4] as i64) << 16) * f)), c(m[5] as i64 - round(m[3] as i64 * m[4] as i64 * f) - (1 << 16))].map(|v| (signed(v as i64, 6) << 6) as i32);
    if 4 * v[0].abs() + 7 * v[1].abs() >= 1 << 16 || 4 * v[2].abs() + 4 * v[3].abs() >= 1 << 16 { None } else { Some(v) }
}
pub fn signed(v: i64, n: u32) -> i64 { if n == 0 { v } else if v < 0 { -(-v + (1 << (n - 1)) >> n) } else { v + (1 << (n - 1)) >> n } }
/// To divide by d: multiply with the second one and shift by the first one
pub fn divide(d: i64) -> (u32, i64) {
    let a = d.unsigned_abs();
    let n = 63 - a.max(1).leading_zeros();
    let e = a.max(1) - (1 << n);
    let f = if n > 8 { e + (1 << (n - 9)) >> (n - 8) } else { e << (8 - n) };
    let v = DIV_LUT[(f as usize).min(256)] as i64;
    (n + 14, if d < 0 { -v } else { v })
}
/// A block of 8x8 samples of a picture that is bent. (x, y): the block, in samples of the plane; ss: the colours have half the size
#[allow(clippy::too_many_arguments)]
pub fn bend<S: Sample>(d: &mut Out<S>, at: (usize, usize), r: &Plane<S>, m: &[i32; 6], s: &[i32; 4], x: usize, y: usize, ss: usize, top: i32) {
    let (sx, sy) = (((x + 4) << ss) as i64, ((y + 4) << ss) as i64);
    let (dx, dy) = ((m[2] as i64 * sx + m[3] as i64 * sy + m[0] as i64) >> ss, (m[4] as i64 * sx + m[5] as i64 * sy + m[1] as i64) >> ss);
    let (ix, iy, fx, fy) = ((dx >> 16) as i32, (dy >> 16) as i32, (dx & 65535) as i32, (dy & 65535) as i32);
    let mut mid = [[0i32; 8]; 15];
    let mut e = [S::default(); 16];
    for i in 0..15 {
        let row = r.o + (iy + i as i32 - 7).clamp(0, r.h - 1) as usize * r.st;
        let l = &r.px[row..][..r.w as usize];
        let e: &[S; 16] = if ix >= 7 && ix + 9 <= r.w { l[ix as usize - 7..][..16].try_into().unwrap() } else { for k in 0..16 { e[k] = l[(ix + k as i32 - 7).clamp(0, r.w - 1) as usize]; } &e };
        for k in 0..8 {
            let f = &WARPED[((fx + s[0] * (k as i32 - 4) + s[1] * (i as i32 - 7) + 512 >> 10) + 64).clamp(0, 192) as usize];
            let mut v = 4;
            for j in 0..8 { v += f[j] as i32 * e[k + j].int(); }
            mid[i][k] = v >> 3;
        }
    }
    for i in 0..8 { for k in 0..8 {
        let f = &WARPED[((fy + s[2] * (k as i32 - 4) + s[3] * (i as i32 - 4) + 512 >> 10) + 64).clamp(0, 192) as usize];
        let mut v = 0;
        for j in 0..8 { v += f[j] as i32 * mid[i + j][k]; }
        match d { Out::Px(px, o, t) => px[*o + (at.1 + i) * *t + at.0 + k] = S::of((v + 1024 >> 11).clamp(0, top)), Out::Half(q) => q[(at.1 + i) * LINE + at.0 + k] = ((v + 64 >> 7) - less::<S>()) as i16 }
    } }
}

/// Two guesses, `f` sixteenths of the first one
pub fn both<S: Sample>(px: &mut [S], o: usize, st: usize, a: &Half, b: &Half, w: usize, h: usize, f: i32, top: i32) {
    let b0 = 2 * less::<S>();
    if f == 8 {
        for y in 0..h { let (d, a, b) = (&mut px[o + y * st..][..w], &a[y * LINE..][..w], &b[y * LINE..][..w]); for x in 0..w { d[x] = S::of((a[x] as i32 + b[x] as i32 + b0 + 16 >> 5).clamp(0, top)); } }
        return;
    }
    let (f, g, add) = (f as i16, 16 - f as i16, 8 * b0 + 128);
    for y in 0..h { let (d, a, b) = (&mut px[o + y * st..][..w], &a[y * LINE..][..w], &b[y * LINE..][..w]); for x in 0..w { d[x] = S::of((a[x] as i32 * f as i32 + b[x] as i32 * g as i32 + add >> 8).clamp(0, top)); } }
}
/// Every sample has its own share: `m`, of 64, for the brightness; the colours take the mean of four.
#[allow(clippy::too_many_arguments)]
pub fn masked<S: Sample>(px: &mut [S], o: usize, st: usize, a: &Half, b: &Half, m: &[u8], w: usize, h: usize, half: bool, top: i32) {
    let add = 64 * less::<S>() + 512;
    for y in 0..h {
        let l = share(m, y, w, half);
        let (d, a, b) = (&mut px[o + y * st..][..w], &a[y * LINE..][..w], &b[y * LINE..][..w]);
        for x in 0..w { d[x] = S::of((a[x] as i32 * l[x] as i32 + b[x] as i32 * (64 - l[x]) as i32 + add >> 10).clamp(0, top)); }
    }
}
/// One line of shares
#[inline(always)]
fn share(m: &[u8], y: usize, w: usize, half: bool) -> [i16; LINE] {
    let mut l = [0i16; LINE];
    if half { let (p, q) = (&m[2 * y * LINE..][..2 * w], &m[(2 * y + 1) * LINE..][..2 * w]); for x in 0..w { l[x] = (p[2 * x] as i16 + p[2 * x + 1] as i16 + q[2 * x] as i16 + q[2 * x + 1] as i16 + 2) >> 2; } }
    else { for (l, m) in l.iter_mut().zip(&m[y * LINE..][..w]) { *l = *m as i16; } }
    l
}
/// The same for what is there already: it keeps the share `m` against `s`.
#[allow(clippy::too_many_arguments)]
pub fn over<S: Sample>(px: &mut [S], o: usize, st: usize, s: &[S], t: usize, m: &[u8], w: usize, h: usize, half: bool) {
    for y in 0..h {
        let l = share(m, y, w, half);
        let (d, s) = (&mut px[o + y * st..][..w], &s[y * t..][..w]);
        for x in 0..w { d[x] = S::of(d[x].int() * l[x] as i32 + s[x].int() * (64 - l[x]) as i32 + 32 >> 6); }
    }
}
/// The shares follow from how different both are.
pub fn differ<S: Sample>(m: &mut [u8], a: &Half, b: &Half, w: usize, h: usize, turned: bool, bits: u32) {
    let k = bits - 8 + 4;
    for y in 0..h {
        let (m, a, b) = (&mut m[y * LINE..][..w], &a[y * LINE..][..w], &b[y * LINE..][..w]);
        for x in 0..w { let v = (38 + (((a[x] as i32 - b[x] as i32).abs() + (1 << k >> 1) >> k) >> 4)).min(64) as u8; m[x] = if turned { 64 - v } else { v }; }
    }
}
/// The shares of a guess from the neighbours, which counts less the farther away they are. 1: from above, 2: from the left, 3: both
pub fn fading(m: &mut [u8], w: usize, h: usize, mode: u8) {
    let k = 128 / w.max(h);
    for y in 0..h { for x in 0..w { m[y * LINE + x] = match mode { 1 => II_WEIGHTS[y * k], 2 => II_WEIGHTS[x * k], 3 => II_WEIGHTS[x.min(y) * k], _ => 32 }; } }
}
/// The shares of a block that is cut in two: for 9 sizes, two signs and 16 cuts
pub struct Wedges { at: [usize; 22], m: Vec<u8> }
impl Wedges {
    pub fn new() -> Wedges {
        let mut master = vec![[[0u8; 64]; 64]; 6];
        for y in 0..64 { for x in 0..64 {
            let k = 16 - (y as i32 + 1 >> 1);
            master[3][y][x] = if y & 1 == 0 { &WEDGE_EVEN } else { &WEDGE_ODD }[(x as i32 - k).clamp(0, 63) as usize];
            master[1][y][x] = WEDGE_UP[x];
        } }
        for y in 0..64 { for x in 0..64 {
            let v = master[3][y][x];
            (master[2][x][y], master[4][y][63 - x], master[5][63 - x][y], master[0][x][y]) = (v, 64 - v, 64 - v, master[1][y][x]);
        } }
        let mut r = Wedges { at: [0; 22], m: vec![] };
        for s in 3..22 {
            if WEDGE_BITS[s] == 0 { continue; }
            let (w, h) = (W4[s] as usize * 4, H4[s] as usize * 4);
            r.at[s] = r.m.len();
            r.m.resize(r.at[s] + 32 * w * h, 0);
            for (i, [dir, x, y]) in WEDGES[if h > w { 0 } else if h < w { 1 } else { 2 }].iter().enumerate() {
                let (m, x, y) = (&master[*dir as usize], 32 - (*x as usize * w >> 3), 32 - (*y as usize * h >> 3));
                let sum = (0..w).map(|i| m[y][x + i] as usize).sum::<usize>() + (1..h).map(|i| m[y + i][x] as usize).sum::<usize>();
                let flip = ((sum + (w + h - 1) / 2) / (w + h - 1) < 32) as usize;
                for sign in 0..2 { for a in 0..h { for b in 0..w { let v = m[y + a][x + b]; r.m[r.at[s] + (sign * 16 + i) * w * h + a * w + b] = if sign == flip { v } else { 64 - v }; } } }
            }
        }
        r
    }
    pub fn put(&self, m: &mut [u8], size: u8, sign: bool, i: usize) {
        let s = size as usize;
        let (w, h) = (W4[s] as usize * 4, H4[s] as usize * 4);
        for (d, s) in m.chunks_mut(LINE).zip(self.m[self.at[s] + (sign as usize * 16 + i) * w * h..][..w * h].chunks(w)) { d[..w].copy_from_slice(s); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The lanes and the plain way agree, whatever the filter, the width and the place.
    #[test]
    fn taps() {
        let mut x = 7u32;
        let mut any = |n: usize| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x as usize % n };
        let a: Vec<u8> = (0..160 * 9).map(|_| any(256) as u8).collect();
        let b: Vec<u16> = (0..160 * 9).map(|_| any(1024) as u16).collect();
        let c: Vec<i16> = (0..LINE * 9).map(|_| any(20000) as i16 - 4000).collect();
        for _ in 0..3000 {
            let (f, w, k) = (&SUBPEL[any(6)][any(16)], [2, 4, 8, 16, 24, 32, 64, 128][any(8)], if any(2) == 0 { 1 } else { 160 });
            let o = any(20);
            let (add, n) = [(2, 2), (32, 6)][any(2)];
            let (mut p, mut q) = ([0i16; LINE], [0i16; LINE]);
            tap(&a, o, k, w, f, add, n, &mut p);
            tap_plain(|x, i| a[o + i * k + x] as i32, w, f, add, n, &mut q);
            assert_eq!(p[..w], q[..w]);
            tap(&b, o, k, w, f, add - (8192 << n), n, &mut p);
            tap_plain(|x, i| b[o + i * k + x] as i32, w, f, add - (8192 << n), n, &mut q);
            assert_eq!(p[..w], q[..w]);
            tap2(&c, 0, w, f, 512, 10, &mut p);
            tap_plain(|x, i| c[i * LINE + x] as i32, w, f, 512, 10, &mut q);
            assert_eq!(p[..w], q[..w]);
        }
    }
}
