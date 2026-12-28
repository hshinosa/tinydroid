//! Films whose colours mean more than a normal screen shows: with the brightness of PQ (SMPTE ST 2084) or HLG, or with the
//! wide colours of BT.2020. Drawn like others they are pale and grey. Here they become pictures with the colours of BT.709,
//! once for each picture when it is complete, so that whoever looks at it, a window, OpenGL or a bitmap, sees the same.
//!
//! What a pixel becomes is worked out in five steps: the colours that the screen should show, in candela per square metre
//! (for HLG as on a screen with 1000 of them); the curve of ITU-R BT.2390 on the brightest of the three, which leaves what
//! is dark as it is and bends what is bright, up to the brightest of the film, below the 203 that white has here (BT.2408);
//! the primaries of BT.709, where what lies outside is cut off; the gamma of a screen, 2.2; and brightness and two colours
//! again. That is far too slow for every pixel, but it can be done in advance for a grid of 65 x 129 x 129 colours. Between
//! those lie the others, about one step of 8 bits away from what they should be (the test below says how far, and where more).
use crate::video::Raw;

/// What the numbers of a picture mean, as H.273 counts it and with it all formats of today. 2: that is not said.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Colours { pub primaries: u8, pub transfer: u8, pub matrix: u8, pub full: Option<bool>, /* the brightest that comes in the film, in candela per square metre; 0: not said */ pub peak: u16 }
impl Default for Colours { fn default() -> Colours { Colours { primaries: 2, transfer: 2, matrix: 2, full: None, peak: 0 } } }
impl Colours {
    /// Where this says nothing, `o` may.
    pub fn or(self, o: Colours) -> Colours {
        let a = |a: u8, b: u8| if matches!(a, 0 | 2 | 3) { b } else { a };
        // (0 as a matrix is red, green and blue)
        Colours { primaries: a(self.primaries, o.primaries), transfer: a(self.transfer, o.transfer), matrix: if self.matrix == 2 { o.matrix } else { self.matrix }, full: self.full.or(o.full), peak: if self.peak > 0 { self.peak } else { o.peak } }
    }
    /// The way to a normal screen, if there has to be one. PQ and HLG come with the colours of BT.2020 where nobody says anything else.
    pub fn light(&self) -> Option<Light> {
        let curve = match self.transfer { 16 => Curve::Pq, 18 => Curve::Hlg, _ if self.primaries == 9 || self.primaries == 2 && matches!(self.matrix, 9 | 10) => Curve::Plain, _ => return None };
        let primaries = match self.primaries { p @ (1 | 5 | 6 | 11 | 12) => p, _ => 9 };
        let matrix = match self.matrix { 1 => 1, 5 | 6 => 6, _ if self.matrix == 2 && primaries == 1 => 1, _ => 9 };
        let peak = if curve == Curve::Pq { match self.peak { 0 => 1000, p => p.clamp(WHITE as u16, 10000) } } else { 1000 };
        Some(Light { curve, primaries, matrix, full: self.full.unwrap_or(false), peak })
    }
}
/// The same in the numbers of `MediaFormat`: KEY_COLOR_STANDARD, KEY_COLOR_TRANSFER and KEY_COLOR_RANGE. 0: there is none for it
impl Colours {
    pub fn android(&self) -> [i32; 3] {
        let standard = match (self.primaries, self.matrix) { (1, _) => 1, (5, _) => 2, (6 | 7, _) => 4, (9, _) => 6, (2, 1) => 1, (2, 5) => 2, (2, 6) => 4, (2, 9 | 10) => 6, _ => 0 };
        [standard, match self.transfer { 8 => 1, 16 => 6, 18 => 7, 1 | 4..=7 | 13..=15 => 3, _ => 0 }, self.full.map_or(0, |f| 2 - f as i32)]
    }
    /// `info` is what KEY_HDR_STATIC_INFO holds.
    pub fn from_android(standard: i32, transfer: i32, range: i32, info: &[u8]) -> Colours {
        let p = match standard { 1 => 1, 2 => 5, 4 => 6, 6 => 9, _ => 2 };
        let at = |i: usize| info.get(i..i + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
        Colours { primaries: p, matrix: p, transfer: match transfer { 1 => 8, 3 => 1, 6 => 16, 7 => 18, _ => 2 }, full: match range { 1 => Some(true), 2 => Some(false), _ => None }, peak: peak(at(21), at(17) as u32) }
    }
}
/// The brightest number in the description of a film that travels with it (CTA-861.3): of its pictures, or else of the screen on which it was made
pub fn peak(all: u16, screen: u32) -> u16 { if all > 0 { all } else { screen.min(10000) as u16 } }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Curve { Pq, Hlg, /* only the primaries are others */ Plain }
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Light { pub curve: Curve, pub primaries: u8, pub matrix: u8, pub full: bool, pub peak: u16 }
/// Candela per square metre of a white page
const WHITE: f64 = 203.;
const GAMMA: f64 = 2.2;

type M3 = [[f64; 3]; 3];
fn times(m: &M3, v: [f64; 3]) -> [f64; 3] { m.map(|r| r[0] * v[0] + r[1] * v[1] + r[2] * v[2]) }
fn product(a: &M3, b: &M3) -> M3 { std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum())) }
fn inverse(m: &M3) -> M3 {
    let c = |i: usize, j: usize| { let (a, b, c, d) = ((i + 1) % 3, (i + 2) % 3, (j + 1) % 3, (j + 2) % 3); m[a][c] * m[b][d] - m[a][d] * m[b][c] };
    let det = (0..3).map(|j| m[0][j] * c(0, j)).sum::<f64>();
    std::array::from_fn(|i| std::array::from_fn(|j| c(j, i) / det))
}
/// Red, green and blue in the numbers that every eye shares (CIE XYZ), white as daylight
fn space(primaries: u8) -> M3 {
    let p = match primaries { 9 => [(0.708, 0.292), (0.17, 0.797), (0.131, 0.046)], 11 | 12 => [(0.68, 0.32), (0.265, 0.69), (0.15, 0.06)], 5 => [(0.64, 0.33), (0.29, 0.6), (0.15, 0.06)], 6 => [(0.63, 0.34), (0.31, 0.595), (0.155, 0.07)], _ => [(0.64, 0.33), (0.3, 0.6), (0.15, 0.06)] };
    let of = |(x, y): (f64, f64)| [x / y, 1., (1. - x - y) / y];
    let c = p.map(of);
    let m: M3 = std::array::from_fn(|i| std::array::from_fn(|j| c[j][i]));
    let s = times(&inverse(&m), of((0.3127, 0.329)));
    std::array::from_fn(|i| std::array::from_fn(|j| m[i][j] * s[j]))
}
/// How much red and blue count for the brightness
fn parts(matrix: u8) -> (f64, f64) { match matrix { 1 => (0.2126, 0.0722), 6 => (0.299, 0.114), _ => (0.2627, 0.0593) } }

/// PQ: 0 to 1 becomes 0 to 10000 candela per square metre, and back
fn bright(v: f64) -> f64 { let p = v.max(0.).powf(32. / 2523.); 10000. * ((p - 107. / 128.).max(0.) / (2413. / 128. - 2392. / 128. * p)).powf(16384. / 2610.) }
fn told(l: f64) -> f64 { let p = (l.max(0.) / 10000.).powf(2610. / 16384.); ((107. / 128. + 2413. / 128. * p) / (1. + 2392. / 128. * p)).powf(2523. / 32.) }
/// HLG: 0 to 1 becomes 0 to 1 in front of the camera
fn scene(v: f64) -> f64 { let (a, b, c) = (0.17883277, 0.28466892, 0.55991073); if v <= 0.5 { v * v / 3. } else { (((v - c) / a).exp() + b) / 12. } }
/// The curve of BT.2390 between the brightest of the film and white, both as PQ says it
struct Bend { top: f64, white: f64 }
impl Bend {
    fn new(peak: f64) -> Bend { Bend { top: told(peak), white: told(WHITE) } }
    fn at(&self, l: f64) -> f64 {
        if self.top <= self.white { return l.min(WHITE); }
        let (e, m) = ((told(l) / self.top).min(1.), self.white / self.top);
        let k = 1.5 * m - 0.5;
        if e < k { return l; }
        let t = (e - k) / (1. - k);
        bright(self.top * ((2. * t * t * t - 3. * t * t + 1.) * k + (t * t * t - 2. * t * t + t) * (1. - k) + (3. * t * t - 2. * t * t * t) * m))
    }
}
/// All that has to be known for one colour
struct Way { l: Light, to: M3, bend: Bend, grey: (f64, f64) }
impl Way {
    fn new(l: Light) -> Way { Way { l, to: product(&inverse(&space(1)), &space(l.primaries)), bend: Bend::new(l.peak as f64), grey: parts(l.matrix) } }
    /// Brightness 0 to 1 and two colours -0.5 to 0.5: the same for a normal screen
    fn colour(&self, y: f64, u: f64, v: f64) -> [f64; 3] {
        let (kr, kb) = self.grey;
        let (r, b) = (y + 2. * (1. - kr) * v, y + 2. * (1. - kb) * u);
        let c = [r, (y - kr * r - kb * b) / (1. - kr - kb), b].map(|v| v.clamp(0., 1.));
        let c = match self.l.curve {
            Curve::Plain => c.map(|v| v.powf(GAMMA)),
            curve => {
                let c = if curve == Curve::Pq { c.map(bright) } else {
                    let c = c.map(scene);
                    let grey = 0.2627 * c[0] + 0.678 * c[1] + 0.0593 * c[2];
                    c.map(|v| v * 1000. * grey.powf(0.2))
                };
                let most = c[0].max(c[1]).max(c[2]);
                if most <= 0. { [0.; 3] } else { let k = self.bend.at(most) / most / WHITE; c.map(|v| v * k) }
            }
        };
        let [r, g, b] = times(&self.to, c).map(|v| v.clamp(0., 1.).powf(1. / GAMMA));
        let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        [y, (b - y) / 1.8556, (r - y) / 1.5748]
    }
}

/// Points of the grid: brightness, and each of the two colours
const LY: u32 = 6;
const NY: usize = (1 << LY) + 1;
const LC: u32 = 7;
const NC: usize = (1 << LC) + 1;
/// Results have so many bits behind the point.
const FINE: u32 = 6;
/// The grid, for samples of so many bits: brightness, and U and V. Neighbours in brightness lie side by side. A film has few of all colours, so each column
/// is worked out when it is needed; `have` says which ones are, `cells` between which four of them something may lie.
pub struct Map { way: Way, bits: u32, y: Vec<i16>, c: Vec<[i16; 2]>, have: Vec<bool>, cells: Vec<bool> }
impl Map {
    pub fn new(of: Light, bits: u32) -> Map { Map { way: Way::new(of), bits, y: vec![0; NY * NC * NC], c: vec![[0; 2]; NY * NC * NC], have: vec![false; NC * NC], cells: vec![false; NC * NC] } }
    pub fn fits(&self, of: Light, bits: u32) -> bool { self.way.l == of && self.bits == bits }
    /// The four columns around cell `i`
    #[cold]
    fn cell(&mut self, i: usize) {
        for k in [i, i + 1, i + NC, i + NC + 1] { if !std::mem::replace(&mut self.have[k], true) { self.column(k); } }
        self.cells[i] = true;
    }
    fn column(&mut self, i: usize) {
        // the numbers of a sample of 8 bits, however many it really has
        let whole = self.way.l.full;
        let (y0, y1, c1) = if whole { (0., 255., 255.) } else { (16., 219., 224.) };
        let one = (1 << self.bits) as f64 / 256.;
        let full = |v: f64| if whole { v * (255. * one) / (256. * one - 1.) } else { v };
        let put = |v: f64| (v * (1 << FINE) as f64).round() as i16;
        let c = |k: usize| full(k as f64 * 256. / (NC - 1) as f64 - 128.) / c1;
        let (u, v) = (c(i % NC), c(i / NC));
        for k in 0..NY {
            let [y, u, v] = self.way.colour((full(k as f64 * 256. / (NY - 1) as f64) - y0) / y1, u, v);
            self.y[i * NY + k] = put(16. + 219. * y);
            self.c[i * NY + k] = [put(128. + 224. * u), put(128. + 224. * v)];
        }
    }
    /// Lines `from` to `to` of a picture, both even, for `d`, which has 8 bits and half the colours. Only what is seen, up to `wide` in a line
    pub fn lines(&mut self, r: &Raw, d: &mut [u8], from: usize, to: usize, wide: usize) {
        let (w, n) = (r.w, r.w * r.h);
        assert!(r.bits == self.bits && d.len() >= n * 3 / 2 && to <= r.h && from % 2 == 0 && to % 2 == 0 && w % 2 == 0);
        let half = wide.div_ceil(2).min(w / 2);
        if half == 0 { return; }
        let mut less: [Vec<u16>; 2] = Default::default();
        let (y, c) = d.split_at_mut(n);
        let (u, v) = c.split_at_mut(n / 4);
        for l in (from..to).step_by(2) {
            let of = |p: usize| { let (o, st) = r.plane(p); &r.px[if r.half { o + l / 2 * st } else { o + l * st }..] };
            // colours in full size: four become one
            if !r.half { for (p, t) in less.iter_mut().enumerate() { let s = of(p + 1); t.clear(); t.extend((0..half).map(|x| { let x = 2 * x; ((s[x] as u32 + s[x + 1] as u32 + s[x + w] as u32 + s[x + w + 1] as u32 + 2) >> 2) as u16 })); } }
            let (su, sv) = if r.half { (of(1), of(2)) } else { (&less[0][..], &less[1][..]) };
            let (a, b) = y[l * w..][..2 * w].split_at_mut(w);
            let o = l / 2 * (w / 2);
            let s = [&r.px[l * w..][..2 * half], &r.px[(l + 1) * w..][..2 * half], &su[..half], &sv[..half]];
            let o = [&mut a[..2 * half], &mut b[..2 * half], &mut u[o..][..half], &mut v[o..][..half]];
            #[cfg(target_arch = "x86_64")]
            unsafe { self.pair(s, o) }
            #[cfg(not(target_arch = "x86_64"))]
            self.plain(s, o);
        }
    }
    /// Two lines, as anybody would write it. For each square of four samples: the four corners of the grid around its colour, and then along the brightness
    #[cfg(any(test, not(target_arch = "x86_64")))]
    fn plain(&mut self, s: [&[u16]; 4], d: [&mut [u8]; 4]) {
        let [d0, d1, du, dv] = d;
        let (ky, kc, top) = (self.bits - LY, self.bits - LC, (1u32 << self.bits) - 1);
        let sh = ky + 2 * kc + FINE;
        let of = |v: u16, k: u32| { let v = (v as u32).min(top); ((v >> k) as usize, (v & (1 << k) - 1) as i32) };
        for x in 0..s[2].len() {
            let ((iu, fu), (iv, fv)) = (of(s[2][x], kc), of(s[3][x], kc));
            if !self.cells[iv * NC + iu] { self.cell(iv * NC + iu); }
            let at = (iv * NC + iu) * NY;
            let one = 1i32 << kc;
            let w = [(at, (one - fu) * (one - fv)), (at + NY, fu * (one - fv)), (at + NC * NY, (one - fu) * fv), (at + (NC + 1) * NY, fu * fv)];
            let mix = |y: u16, t: &dyn Fn(usize) -> i16| -> u8 {
                let (i, f) = of(y, ky);
                // (rounded in between as well: sixteen bits are enough for that)
                let v: i64 = w.iter().map(|(a, k)| ((t(a + i) as i32 * ((1 << ky) - f) + t(a + i + 1) as i32 * f + (1 << ky >> 1) >> ky) * k) as i64).sum();
                ((v + (1 << sh - ky - 1)) >> sh - ky).clamp(0, 255) as u8
            };
            let sum = |k: usize| s[k][2 * x] as u32 + s[k][2 * x + 1] as u32;
            for k in 0..2 { d0[2 * x + k] = mix(s[0][2 * x + k], &|i| self.y[i]); d1[2 * x + k] = mix(s[1][2 * x + k], &|i| self.y[i]); }
            let mean = ((sum(0) + sum(1) + 2) >> 2) as u16;
            du[x] = mix(mean, &|i| self.c[i][0]);
            dv[x] = mix(mean, &|i| self.c[i][1]);
        }
    }
    /// The same with SSE4.1. The numbers and the rounding are those of `plain`.
    #[cfg(target_arch = "x86_64")]
    unsafe fn pair(&mut self, s: [&[u16]; 4], d: [&mut [u8]; 4]) {
        use std::arch::x86_64::*;
        let n = s[2].len();
        assert!(s[0].len() >= 2 * n && s[1].len() >= 2 * n && s[3].len() >= n && d[0].len() >= 2 * n && d[1].len() >= 2 * n && d[2].len() >= n && d[3].len() >= n);
        let [d0, d1, du, dv] = d.map(|d| d.as_mut_ptr());
        let s = s.map(|s| s.as_ptr());
        let (ky, kc, top) = (self.bits - LY, self.bits - LC, (1u32 << self.bits) - 1);
        let sh = 2 * kc + FINE;
        let (half, down) = (_mm_set1_epi32(1 << ky >> 1), _mm_cvtsi32_si128(ky as i32));
        let (round, back) = (_mm_set1_epi32(1 << sh - 1), _mm_cvtsi32_si128(sh as i32));
        let (yt, ct) = (self.y.as_ptr(), self.c.as_ptr() as *const i16);
        let of = |v: u32, k: u32| { let v = v.min(top); ((v >> k) as usize, v & (1 << k) - 1) };
        // no index leads out of the grid: the greatest sample lies before its last point
        for x in 0..n {
            let ((iu, fu), (iv, fv)) = (of(*s[2].add(x) as u32, kc), of(*s[3].add(x) as u32, kc));
            if !self.cells[iv * NC + iu] { self.cell(iv * NC + iu); }
            let at = (iv * NC + iu) * NY;
            let one = 1u32 << kc;
            let w = [(one - fu) * (one - fv), fu * (one - fv), (one - fu) * fv, fu * fv];
            let w = _mm_set_epi16(w[3] as i16, w[2] as i16, w[1] as i16, w[0] as i16, w[3] as i16, w[2] as i16, w[1] as i16, w[0] as i16);
            // the four corners at one brightness and the next, mixed along that
            let four = |y: u32| {
                let (i, f) = of(y, ky);
                let p = yt.add(at + i);
                let g = |o: usize| (p.add(o) as *const i32).read_unaligned();
                let v = _mm_insert_epi32::<3>(_mm_insert_epi32::<2>(_mm_insert_epi32::<1>(_mm_cvtsi32_si128(g(0)), g(NY)), g(NC * NY)), g((NC + 1) * NY));
                _mm_sra_epi32(_mm_add_epi32(_mm_madd_epi16(v, _mm_set1_epi32(((1 << ky) - f | f << 16) as i32)), half), down)
            };
            let p = [*s[0].add(2 * x), *s[0].add(2 * x + 1), *s[1].add(2 * x), *s[1].add(2 * x + 1)].map(|v| v as u32);
            let (a, b) = (_mm_packs_epi32(four(p[0]), four(p[1])), _mm_packs_epi32(four(p[2]), four(p[3])));
            let v = _mm_sra_epi32(_mm_add_epi32(_mm_hadd_epi32(_mm_madd_epi16(a, w), _mm_madd_epi16(b, w)), round), back);
            let (i, f) = of((p[0] + p[1] + p[2] + p[3] + 2) >> 2, ky);
            let q = ct.add(2 * (at + i));
            let g = |o: usize| _mm_loadl_epi64(q.add(2 * o) as *const __m128i);
            // U with the next U, and V with the next V
            let pairs = |a: __m128i, b: __m128i| _mm_shufflehi_epi16::<0xd8>(_mm_shufflelo_epi16::<0xd8>(_mm_unpacklo_epi64(a, b)));
            let f = _mm_set1_epi32(((1 << ky) - f | f << 16) as i32);
            let one = |v: __m128i| _mm_sra_epi32(_mm_add_epi32(_mm_madd_epi16(v, f), half), down);
            // U and V of two corners, then of the other two: first all of U, then all of V
            let c = _mm_packs_epi32(one(pairs(g(0), g(NY))), one(pairs(g(NC * NY), g((NC + 1) * NY))));
            let c = _mm_shuffle_epi8(c, _mm_setr_epi8(0, 1, 4, 5, 8, 9, 12, 13, 2, 3, 6, 7, 10, 11, 14, 15));
            let c = _mm_madd_epi16(c, w);
            let c = _mm_sra_epi32(_mm_add_epi32(_mm_hadd_epi32(c, c), round), back);
            let v = _mm_packus_epi16(_mm_packs_epi32(v, c), _mm_setzero_si128());
            (d0.add(2 * x) as *mut u16).write_unaligned(_mm_extract_epi16::<0>(v) as u16);
            (d1.add(2 * x) as *mut u16).write_unaligned(_mm_extract_epi16::<1>(v) as u16);
            *du.add(x) = _mm_extract_epi8::<4>(v) as u8;
            *dv.add(x) = _mm_extract_epi8::<5>(v) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const PQ: Light = Light { curve: Curve::Pq, primaries: 9, matrix: 9, full: false, peak: 1000 };
    #[test]
    fn hdr_points_that_the_standards_name() {
        // ST 2084: 100 cd/m2 is 0.5081, 1000 is 0.7518; BT.2100: HLG at 0.5 is a twelfth; BT.2408: white of a page is 0.58 in PQ and 0.75 in HLG
        assert!((told(100.) - 0.5081).abs() < 1e-4 && (told(1000.) - 0.7518).abs() < 1e-4 && (bright(told(203.)) - 203.).abs() < 1e-6);
        assert!((scene(0.5) - 1. / 12.).abs() < 1e-9 && (scene(1.) - 1.).abs() < 1e-6 && (told(203.) - 0.58).abs() < 0.002);
        assert!((1000. * scene(0.75).powf(1.2) - 203.).abs() < 1.);
        // BT.2087: BT.2020 to BT.709
        let m = Way::new(PQ).to;
        for (a, b) in m.iter().flatten().zip([1.6605, -0.5876, -0.0728, -0.1246, 1.1329, -0.0083, -0.0182, -0.1006, 1.1187]) { assert!((a - b).abs() < 2e-4, "{a} {b}"); }
        // dark stays as it is, the brightest becomes white, and it always goes up
        for peak in [203., 600., 1000., 4000., 10000.] { let b = Bend::new(peak); assert!((b.at(20.) - 20.).abs() < 1e-9 && (b.at(peak) - WHITE).abs() < 1e-6); let mut o = 0.; for i in 1..2000 { let v = b.at(peak * i as f64 / 2000.); assert!(v > o); o = v; } }
    }
    #[test]
    fn hdr_what_a_stream_says() {
        let c = |p, t, m| Colours { primaries: p, transfer: t, matrix: m, ..Default::default() }.light().map(|l| (l.curve, l.primaries, l.matrix));
        assert_eq!(c(9, 16, 9), Some((Curve::Pq, 9, 9)));
        assert_eq!(c(2, 18, 2), Some((Curve::Hlg, 9, 9)));
        assert_eq!(c(9, 14, 9), Some((Curve::Plain, 9, 9)));
        assert_eq!(c(12, 16, 6), Some((Curve::Pq, 12, 6)));
        for (p, t, m) in [(1, 1, 1), (2, 2, 2), (5, 6, 6), (12, 1, 1), (1, 13, 0)] { assert_eq!(c(p, t, m), None); }
        let l = Colours { transfer: 16, ..Default::default() }.or(Colours { primaries: 1, transfer: 1, matrix: 1, full: Some(true), peak: 4000 }).light().unwrap();
        assert_eq!((l.curve, l.primaries, l.full, l.peak), (Curve::Pq, 1, true, 4000));
        // as an app reads it, and back
        for (p, t, m, a) in [(9, 16, 9, [6, 6, 2]), (9, 18, 9, [6, 7, 2]), (1, 1, 1, [1, 3, 2]), (6, 6, 6, [4, 3, 2]), (2, 2, 2, [0, 0, 2]), (2, 14, 9, [6, 3, 2])] {
            let c = Colours { primaries: p, transfer: t, matrix: m, full: Some(false), peak: 0 };
            assert_eq!(c.android(), a);
            assert_eq!(Colours::from_android(a[0], a[1], a[2], &[]).light(), c.light());
        }
        let mut info = [0; 25]; info[17..19].copy_from_slice(&4000u16.to_le_bytes());
        assert_eq!(Colours::from_android(6, 6, 2, &info).peak, 4000);
        info[21..23].copy_from_slice(&700u16.to_le_bytes());
        assert_eq!(Colours::from_android(6, 6, 2, &info).peak, 700);
    }
    /// What the grid makes of them against the way itself
    #[test]
    fn hdr_the_grid_is_fine_enough() {
        let mut dice = 88172645463325252u64;
        let mut next = move || { dice ^= dice << 13; dice ^= dice >> 7; dice ^= dice << 17; dice >> 8 };
        for (l, bits) in [(PQ, 10), (Light { peak: 4000, ..PQ }, 10), (Light { full: true, ..PQ }, 10), (Light { curve: Curve::Hlg, ..PQ }, 10), (Light { curve: Curve::Hlg, ..PQ }, 8), (PQ, 12), (Light { curve: Curve::Plain, ..PQ }, 10)] {
            let way = Way::new(l);
            let mut map = Map::new(l, bits);
            let one = (1 << bits) as f64 / 256.;
            let (kr, kb) = parts(l.matrix);
            let back = inverse(&way.to);
            let (n, w) = (16384usize, 256usize);
            let mut r = Raw::new(bits, true, w, n / w * 2);
            let h = r.h;
            let (mut want, mut cut) = (vec![[0f64; 3]; w / 2 * h / 2], vec![false; w / 2 * h / 2]);
            for (i, t) in want.iter_mut().enumerate() {
                // a colour of a normal screen, and how much brighter than there it is; every fourth one is any that the stream can say
                let mut f = || (next() % 65536) as f64 / 65535.;
                let far = if l.curve == Curve::Plain { 1. } else { 5f64.powf(f() * 2. - 1.) };
                let c = [f(), f(), f()].map(|v| v.powf(GAMMA) * WHITE * far);
                let c = times(&back, c);
                let c: [f64; 3] = if i % 4 == 0 { [f(), f(), f()] } else { match l.curve {
                    Curve::Plain => c.map(|v| (v / WHITE).max(0.).powf(1. / GAMMA)),
                    Curve::Pq => c.map(told),
                    Curve::Hlg => { let g = (0.2627 * c[0] + 0.678 * c[1] + 0.0593 * c[2]) / 1000.; c.map(|v| { let e = (v / 1000. * g.max(1e-9).powf(-0.2 / 1.2)).clamp(0., 1.); if e <= 1. / 12. { (3. * e).sqrt() } else { 0.17883277 * (12. * e - 0.28466892).ln() + 0.55991073 } }) }
                } };
                let y = kr * c[0] + (1. - kr - kb) * c[1] + kb * c[2];
                let (u, v) = ((c[2] - y) / 2. / (1. - kb), (c[0] - y) / 2. / (1. - kr));
                let top = 256. * one - 1.;
                let q = if l.full { [y * top, 128. * one + u * top, 128. * one + v * top] } else { [(16. + 219. * y) * one, (128. + 224. * u) * one, (128. + 224. * v) * one] }.map(|v| v.round().clamp(0., top));
                let (x, y) = (i % (w / 2), i / (w / 2));
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] { r.px[(2 * y + dy) * w + 2 * x + dx] = q[0] as u16; }
                for p in 1..3 { let (o, st) = r.plane(p); r.px[o + y * st + x] = q[p] as u16; }
                let back = if l.full { [q[0] / top, (q[1] - 128. * one) / top, (q[2] - 128. * one) / top] } else { [(q[0] / one - 16.) / 219., (q[1] / one - 128.) / 224., (q[2] / one - 128.) / 224.] };
                let c = way.colour(back[0], back[1], back[2]);
                let (r, b) = (c[0] + 1.5748 * c[2], c[0] + 1.8556 * c[1]);
                cut[i] = [r, (c[0] - 0.2126 * r - 0.0722 * b) / 0.7152, b].iter().any(|v| *v < 0.02);
                *t = [16. + 219. * c[0], 128. + 224. * c[1], 128. + 224. * c[2]];
            }
            let mut d = vec![0u8; w * h * 3 / 2];
            map.lines(&r, &mut d, 0, h, w);
            let (mut worst, mut sum, mut seen, mut most) = ([0f64; 3], [0f64; 3], 0, 0f64);
            for (i, t) in want.iter().enumerate() {
                let (x, y) = (i % (w / 2), i / (w / 2));
                let got = [d[2 * y * w + 2 * x], d[w * h + y * (w / 2) + x], d[w * h * 5 / 4 + y * (w / 2) + x]];
                // (at the edge of what a normal screen has the way has a sharp bend: the grid cuts that corner)
                let e: [f64; 3] = std::array::from_fn(|k| (got[k] as f64 - t[k]).abs());
                most = e.iter().fold(most, |a, b| a.max(*b));
                if cut[i] { continue; }
                seen += 1;
                for k in 0..3 { worst[k] = worst[k].max(e[k]); sum[k] += e[k] * e[k]; }
            }
            let mean = sum.map(|s| (s / seen as f64).sqrt());
            println!("{l:?} {bits} bits: off by {mean:.2?} on average (rounding alone: 0.29), at most {worst:.1?}; with those that no normal screen has, {} of {}: {most:.1}", want.len() - seen, want.len());
            assert!(mean.iter().all(|m| *m < 1.6) && worst.iter().all(|m| *m < 15.), "{l:?}: {mean:?} {worst:?}");
        }
    }
    /// With and without the instructions of the processor, for every number of bits, sizes of a line and colours in full size
    #[test]
    #[cfg(target_arch = "x86_64")]
    fn hdr_plain_and_wide() {
        let mut dice = 1234567890123u64;
        let mut next = move || { dice ^= dice << 13; dice ^= dice >> 7; dice ^= dice << 17; dice >> 8 };
        for bits in [8, 10, 12] {
            let mut map = Map::new(PQ, bits);
            for _ in 0..200 {
                // (more than there can be, as well)
                let mut s = |n: usize| (0..n).map(|_| (next() as u16) >> if next() % 50 == 0 { 0 } else { 16 - bits }).collect::<Vec<u16>>();
                let (a, b, u, v) = (s(34), s(34), s(17), s(17));
                let (mut d, mut e) = ([(); 4].map(|_| vec![0u8; 34]), [(); 4].map(|_| vec![0u8; 34]));
                let s = [&a[..], &b, &u, &v];
                map.plain(s, d.each_mut().map(|d| &mut d[..])); unsafe { map.pair(s, e.each_mut().map(|d| &mut d[..])) }
                assert_eq!(d, e);
            }
        }
    }
    /// cargo test --release hdr_how_long -- --ignored --nocapture
    #[test]
    #[ignore]
    fn hdr_how_long() {
        let (w, h) = (1920, 1088);
        let mut r = Raw::new(10, true, w, h);
        for (i, v) in r.px.iter_mut().enumerate() { *v = if i < w * h { (i % w / 3 + i / w / 4 + i * 7 % 5) as u16 } else { 512 + ((i / 7 * 13) % 90) as u16 }; }
        let mut d = vec![0u8; w * h * 3 / 2];
        for round in 0..4 { let mut m = Map::new(PQ, 10); let t = std::time::Instant::now(); m.lines(&r, &mut d, 0, h, w); let first = t.elapsed(); let t = std::time::Instant::now(); for _ in 0..20 { m.lines(&r, &mut d, 0, h, w); } println!("{round}: the first picture {first:?}, then {:?}", t.elapsed() / 20); }
    }
}
