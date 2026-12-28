//! Stereo that is made from one channel (ISO/IEC 14496-3, 8.6.4), after aacps of FFmpeg (LGPL-2.1+): the stream says for some bands how much louder one side is, how alike both are and how their phases differ. A second channel that has nothing
//! to do with the first one, but sounds the same, comes from filters that only spread it in time; both sides are mixtures of the two. The lowest bands are cut further, into 71 or 91 bands altogether.
use super::codes::*;
use super::sbr::{Field, C};
use super::sbrtab::*;
use std::f64::consts::PI;
use std::sync::OnceLock;

const SLOTS: usize = 32;
/// So many slots the bands above wait, and the longest link of the chain
const WAIT: usize = 14;
const LINK: usize = 5;
/// By the number of bands, 20 or 34 with numbers of their own: how many there are, how many go through the chain, how many wait long, from which one on the chain gets weaker, how many have phases, how many bands are cut, and into how many
const ALL: [usize; 2] = [71, 91];
const CHAIN: [usize; 2] = [30, 50];
const LONG: [usize; 2] = [42, 62];
const FADE: [usize; 2] = [10, 32];
const PHASES: [usize; 2] = [11, 17];
const CUT: [&[usize]; 2] = [&[6, 2, 2], &[12, 8, 4, 4, 4]];
type Mix = [f32; 4];
struct Tables { codes: [[Codes; 2]; 5], /* by loudness and likeness, in two ways */ mix: Vec<[[Mix; 2]; 8]>, /* the last three phases as one */ phase: Vec<C>, /* for each band of the chain: how it is turned first, and in each link */ turn: [Vec<[C; 4]>; 2], fine: [Vec<Vec<[C; 7]>>; 2] }
fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let two = |f: &[u32], t: &[u32]| [Codes::new(f), Codes::new(t)];
        // how much louder one side is, in dB
        let loud: Vec<f64> = [-25i32, -18, -14, -10, -7, -4, -2, 0, 2, 4, 7, 10, 14, 18, 25, -50, -45, -40, -35, -30, -25, -22, -19, -16, -13, -10, -8, -6, -4, -2, 0, 2, 4, 6, 8, 10, 13, 16, 19, 22, 25, 30, 35, 40, 45, 50].iter().map(|d| 10f64.powf(*d as f64 / 20.)).collect();
        let mix = loud.iter().map(|c| [1f64, 0.937, 0.84118, 0.60092, 0.36764, 0., -0.589, -1.].map(|like| {
            let c1 = (2. / (1. + c * c)).sqrt();
            let c2 = c * c1;
            let a = 0.5 * like.acos();
            let b = a * (c1 - c2) / 2f64.sqrt();
            let one = [c2 * (b + a).cos(), c1 * (b - a).cos(), c2 * (b + a).sin(), c1 * (b - a).sin()];
            let r = like.max(0.05);
            let a = 0.5 * (2. * c * r).atan2(c * c - 1.);
            let a = if a < 0. { a + PI / 2. } else { a };
            let m = c + 1. / c;
            let m = (1. + (4. * r * r - 4.) / (m * m)).max(0.).sqrt();
            let g = ((1. - m) / (1. + m)).max(0.).sqrt().atan();
            let s = 2f64.sqrt();
            [one, [s * a.cos() * g.cos(), s * a.sin() * g.cos(), -s * a.sin() * g.sin(), s * a.cos() * g.sin()]].map(|m| m.map(|v| v as f32))
        })).collect();
        let at = |a: f64| [a.cos() as f32, a.sin() as f32];
        let phase = (0..512).map(|i| { let p = |k: i32| (k & 7) as f64 * PI / 4.; let (a, b, c) = (p(i >> 6), p(i >> 3), p(i)); let (x, y) = (0.25 * a.cos() + 0.5 * b.cos() + c.cos(), 0.25 * a.sin() + 0.5 * b.sin() + c.sin()); let m = x.hypot(y); [(x / m) as f32, (y / m) as f32] }).collect();
        // the middle of each band, in bands of the first filter
        let turn = |n: usize, low: &[f64], by: f64, off: f64| (0..n).map(|k| { let f = low.get(k).map_or(k as f64 - off, |v| v / by); [0.39, 0.43, 0.75, 0.347].map(|d| at(-PI * d * f)) }).collect();
        let filter = |half: [f64; 7], n: usize| (0..n).map(|q| std::array::from_fn(|i| { let a = 2. * PI * (q as f64 + 0.5) * (i as f64 - 6.) / n as f64; [(half[i] * a.cos()) as f32, (-half[i] * a.sin()) as f32] })).collect::<Vec<[C; 7]>>();
        let eight = filter([0.00746082949812, 0.02270420949825, 0.04546865930473, 0.07266113929591, 0.09885108575264, 0.11793710567217, 0.125], 8);
        let four = filter([-0.05908211155639, -0.04871498374946, 0., 0.07778723915851, 0.16486303567403, 0.23279856662996, 0.25], 4);
        // of the eight parts of the lowest band two pairs belong together
        let add = |a: [C; 7], b: [C; 7]| std::array::from_fn(|i| [a[i][0] + b[i][0], a[i][1] + b[i][1]]);
        let six = vec![eight[6], eight[7], eight[0], eight[1], add(eight[2], eight[5]), add(eight[3], eight[4])];
        let half = |minus: bool| { let mut o = [[0f32; 2]; 7]; for (i, v) in [(1, 0.01899487526049), (3, -0.07293139167538), (5, 0.30596630545168), (6, 0.5)] { o[i] = [if minus && i != 6 { -v } else { v }, 0.]; } o };
        Tables {
            codes: [two(&IID_F, &IID_T), two(&IID2_F, &IID2_T), two(&ICC_F, &ICC_T), two(&IPD_F, &IPD_T), two(&OPD_F, &OPD_T)], mix, phase,
            turn: [turn(CHAIN[0], &[-3., -1., 1., 3., 5., 7., 10., 14., 18., 22.], 8., 6.5), turn(CHAIN[1], &[2., 6., 10., 14., 18., 22., 26., 30., 34., -10., -6., -2., 51., 57., 15., 21., 27., 33., 39., 45., 54., 66., 78., 42., 102., 66., 78., 90., 102., 114., 126., 90.], 24., 26.5)],
            fine: [vec![six, vec![half(true), half(false)], vec![half(false), half(true)]],
                vec![filter([0.04081179924692, 0.03812810994926, 0.05144908135699, 0.06399831151592, 0.07428313801106, 0.08100347892914, 0.08333333333333], 12), filter([0.01565675600122, 0.03752716391991, 0.05417891378782, 0.08417044116767, 0.10307344158036, 0.12222452249753, 0.125], 8), four.clone(), four.clone(), four]],
        }
    })
}
#[inline(always)]
fn mul(a: C, b: C) -> C { [a[0] * b[0] - a[1] * b[1], a[0] * b[1] + a[1] * b[0]] }

pub struct Ps {
    /// a header has been there, and nothing was wrong since
    pub on: bool,
    /// numbers: which there are, how many of them, loudness in fine steps, which of the two mixtures
    iid: Option<usize>, icc: Option<usize>, more: bool, fine: bool, phases: usize, second: bool, turned: bool,
    /// parts of the packet, and where they end; loudness, likeness and the two phases of each
    n: usize, was: usize, end: [usize; 6], par: [[[i8; 34]; 5]; 4],
    /// with 34 bands, now and in the last packet
    wide: usize, old: usize,
    past: [[C; 5]; 6], l: Vec<[C; SLOTS]>, r: Vec<[C; SLOTS]>, wait: Vec<[C; WAIT + SLOTS]>, chain: Vec<[[C; LINK + SLOTS]; 3]>,
    /// of each band: the loudest that fades, loudness, and how far it is below that
    peak: [f32; 34], loud: [f32; 34], below: [f32; 34], mix: [[[f32; 8]; 34]; 6], seen: [[u8; 2]; 34],
}
impl Ps {
    pub fn new() -> Box<Ps> {
        Box::new(Ps { on: false, iid: None, icc: None, more: false, fine: false, phases: 0, second: false, turned: false, n: 0, was: 0, end: [0; 6], par: [[[0; 34]; 5]; 4], wide: 0, old: 0, past: [[[0.; 2]; 5]; 6],
            l: vec![[[0.; 2]; SLOTS]; 91], r: vec![[[0.; 2]; SLOTS]; 91], wait: vec![[[0.; 2]; WAIT + SLOTS]; 91], chain: vec![[[[0.; 2]; LINK + SLOTS]; 3]; 50], peak: [0.; 34], loud: [0.; 34], below: [0.; 34], mix: [[[0.; 8]; 34]; 6], seen: [[0; 2]; 34] })
    }
    /// Something else comes next; what the header said still holds.
    pub fn reset(&mut self) { let o = Ps::new(); let s = std::mem::replace(self, *o); (self.on, self.iid, self.icc, self.more, self.fine, self.phases, self.second, self.wide, self.old) = (s.on, s.iid, s.icc, s.more, s.fine, s.phases, s.second, s.wide, s.wide); }
    /// Up to the bit `last`. False if there is something wrong.
    pub fn read(&mut self, b: &mut Bits, last: usize) -> bool { let ok = self.data(b).is_some() && b.pos <= last; if !ok { self.on = false; self.par = [[[0; 34]; 5]; 4]; } ok }
    fn data(&mut self, b: &mut Bits) -> Option<()> {
        const HOW: [usize; 6] = [10, 20, 34, 10, 20, 34];
        let head = b.bit();
        if head {
            self.iid = if b.bit() { let m = b.get(3) as usize; self.fine = m > 2; self.phases = [5, 11, 17, 5, 11, 17].get(m).copied()?; Some(HOW[m]) } else { None };
            self.icc = if b.bit() { let m = b.get(3) as usize; self.second = m > 2; Some(*HOW.get(m)?) } else { None };
            self.more = b.bit();
        }
        let free = b.bit();
        self.was = self.n;
        self.n = [[0, 1, 2, 4], [1, 2, 3, 4]][free as usize][b.get(2) as usize];
        // (where one ends the next begins, a slot later)
        self.end[0] = 0;
        for e in 1..=self.n { self.end[e] = if free { b.get(5) as usize + 1 } else { e * SLOTS / self.n }; if self.end[e] < self.end[e - 1] { return None; } }
        let t = tables();
        for (k, n) in [(0, self.iid), (1, self.icc)] {
            let Some(n) = n else { self.par[k] = [[0; 34]; 5]; continue };
            let c = &t.codes[if k == 1 { 2 } else { self.fine as usize }];
            let (mid, ok) = if k == 1 { (7, 0..=7) } else if self.fine { (30, -15..=15) } else { (14, -7..=7) };
            for e in 0..self.n {
                let time = b.bit();
                let from = if e > 0 { e - 1 } else { self.was.saturating_sub(1) };
                let mut v = 0;
                for i in 0..n { v = if time { self.par[k][from][i] as i32 } else { v } + c[time as usize].get(b) as i32 - mid; if !ok.contains(&v) { return None; } self.par[k][e][i] = v as i8; }
            }
        }
        self.turned = false;
        if self.more {
            let mut n = b.get(4) as usize;
            if n == 15 { n += b.get(8) as usize; }
            let last = b.pos + n * 8;
            while b.pos + 7 < last {
                if b.get(2) != 0 { break; }
                self.turned = b.bit();
                if self.turned { for e in 0..self.n { for k in 2..4 {
                    let time = b.bit();
                    let from = if e > 0 { e - 1 } else { self.was.saturating_sub(1) };
                    let mut v = 0;
                    for i in 0..self.phases { v = (if time { self.par[k][from][i] } else { v } + t.codes[k + 1][time as usize].get(b) as i8) & 7; self.par[k][e][i] = v; }
                } } }
                b.bit();
            }
            if b.pos > last { return None; }
            b.pos = last;
        }
        if !self.turned { self.par[2] = [[0; 34]; 5]; self.par[3] = [[0; 34]; 5]; }
        // the last part goes to the end of the packet
        if self.n == 0 || self.end[self.n] < SLOTS {
            let from = if self.n > 0 { self.n - 1 } else { self.was.saturating_sub(1) };
            for p in &mut self.par { p[self.n] = p[from]; }
            self.n += 1;
            self.end[self.n] = SLOTS;
        }
        if self.iid.is_some() || self.icc.is_some() { self.wide = (self.iid == Some(34) || self.icc == Some(34)) as usize; }
        if head { self.on = true; }
        Some(())
    }
    /// `a` becomes left, and right goes to `b`. `top`: so many bands are used
    pub fn apply(&mut self, a: &mut Field, b: &mut Field, top: usize) {
        // nothing has said how yet
        if self.n == 0 { *b = *a; return; }
        let (t, w) = (tables(), self.wide);
        let all = ALL[w];
        if w != self.old { self.wait.fill([[0.; 2]; WAIT + SLOTS]); self.chain.fill([[[0.; 2]; LINK + SLOTS]; 3]); (self.peak, self.loud, self.below) = ([0.; 34], [0.; 34], [0.; 34]); }
        let top = top + all - 64;
        for d in &mut self.wait[top.min(all)..all] { *d = [[0.; 2]; WAIT + SLOTS]; }
        for d in &mut self.chain[top.min(CHAIN[w])..CHAIN[w]] { *d = [[[0.; 2]; LINK + SLOTS]; 3]; }
        // finer bands
        let mut k = 0;
        for (q, f) in t.fine[w].iter().enumerate() {
            let x: [C; 6 + 38] = std::array::from_fn(|i| if i < 6 { self.past[i][q] } else { a[i - 6][q] });
            for f in f {
                for n in 0..SLOTS {
                    let x = &x[n..n + 13];
                    let mut o = [f[6][0] * x[6][0], f[6][0] * x[6][1]];
                    for j in 0..6 { let (p, q) = (x[j], x[12 - j]); o[0] += f[j][0] * (p[0] + q[0]) - f[j][1] * (p[1] - q[1]); o[1] += f[j][0] * (p[1] + q[1]) + f[j][1] * (p[0] - q[0]); }
                    self.l[k][n] = o;
                }
                k += 1;
            }
        }
        let first = CUT[w].len();
        for q in first..64 { let l = &mut self.l[k + q - first]; for n in 0..SLOTS { l[n] = a[n][q]; } }
        for n in 0..6 { self.past[n].copy_from_slice(&a[26 + n][..5]); }
        self.second(t, w);
        self.sides(t, w);
        for (out, s) in [(a, &self.l), (b, &self.r)] {
            for n in 0..SLOTS {
                let mut k = 0;
                for (q, m) in CUT[w].iter().enumerate() { let mut v = [0f32; 2]; for s in &s[k..k + m] { v[0] += s[n][0]; v[1] += s[n][1]; } out[n][q] = v; k += m; }
                for q in first..64 { out[n][q] = s[k + q - first][n]; }
            }
        }
        self.old = w;
        self.was = self.n;
    }
    /// The channel that has nothing to do with the first one. Something sudden would sound twice: it is taken back there.
    fn second(&mut self, t: &Tables, w: usize) {
        let band: &[u8] = if w == 1 { &BAND34 } else { &BAND20 };
        let mut gain = [[0f32; SLOTS]; 34];
        for (k, b) in band.iter().enumerate() { for (g, s) in gain[*b as usize].iter_mut().zip(&self.l[k]) { *g += s[0] * s[0] + s[1] * s[1]; } }
        for (i, g) in gain[..[20, 34][w]].iter_mut().enumerate() {
            for p in g {
                self.peak[i] = (self.peak[i] * 0.765_928_33).max(*p);
                self.loud[i] += 0.25 * (*p - self.loud[i]);
                self.below[i] += 0.25 * (self.peak[i] - *p - self.below[i]);
                let d = 1.5 * self.below[i];
                *p = if d > self.loud[i] { self.loud[i] / d } else { 1. };
            }
        }
        for k in 0..ALL[w] {
            let (d, g, r) = (&mut self.wait[k], &gain[band[k] as usize], &mut self.r[k]);
            d.copy_within(SLOTS.., 0);
            d[WAIT..].copy_from_slice(&self.l[k]);
            if k >= CHAIN[w] { let by = if k < LONG[w] { 14 } else { 1 }; for n in 0..SLOTS { let x = d[WAIT + n - by]; r[n] = [x[0] * g[n], x[1] * g[n]]; } continue; }
            let weak = (1. - 0.05 * (k as f32 - FADE[w] as f32)).clamp(0., 1.);
            let a = [0.651_439_06f32, 0.564_718_13, 0.489_541_65].map(|v| v * weak);
            let (c, turn) = (&mut self.chain[k], &t.turn[w][k]);
            for c in c.iter_mut() { c.copy_within(SLOTS.., 0); }
            for n in 0..SLOTS {
                let mut x = mul(d[WAIT + n - 2], turn[0]);
                for m in 0..3 {
                    let y = mul(c[m][n + 2 - m], turn[m + 1]);
                    let y = [y[0] - a[m] * x[0], y[1] - a[m] * x[1]];
                    c[m][n + LINK] = [x[0] + a[m] * y[0], x[1] + a[m] * y[1]];
                    x = y;
                }
                r[n] = [x[0] * g[n], x[1] * g[n]];
            }
        }
    }
    /// Left and right out of the two
    fn sides(&mut self, t: &Tables, w: usize) {
        let band: &[u8] = if w == 1 { &BAND34 } else { &BAND20 };
        self.mix[0] = self.mix[self.was.min(5)];
        if w != self.old {
            let m = self.mix[0];
            self.mix[0] = std::array::from_fn(|i| std::array::from_fn(|k| if w == 1 { let s = &WIDER[i]; (m[s.0 as usize][k] + m[s.1 as usize][k]) / 2. } else if i < 20 { let s = NARROWER[i]; s.iter().map(|s| m[s.0 as usize][k] * s.1 as f32).sum::<f32>() / s.iter().map(|s| s.1 as f32).sum::<f32>() } else { 0. }));
            self.seen = [[0; 2]; 34];
        }
        for e in 0..self.n {
            let [iid, icc, ipd, opd]: [[i8; 34]; 4] = std::array::from_fn(|k| spread(&self.par[k][e], match k { 0 => self.iid.unwrap_or(20), 1 => self.icc.unwrap_or(20), _ => self.phases }, w == 1));
            for i in 0..[20, 34][w] {
                let h = &t.mix[(iid[i] as i32 + if self.fine { 30 } else { 7 }).clamp(0, 45) as usize][icc[i] as usize][self.second as usize];
                let mut o = [h[0], h[1], h[2], h[3], 0., 0., 0., 0.];
                if self.turned && i < PHASES[w] {
                    let p = [opd[i], ipd[i]];
                    let [a, d] = std::array::from_fn(|k| { let s = &mut self.seen[i][k]; let n = (*s as usize) << 3 | p[k] as usize; *s = (n & 63) as u8; t.phase[n] });
                    let r = mul(a, [d[0], -d[1]]);
                    for (k, z) in [(0, a), (1, r), (2, a), (3, r)] { o[k] = h[k] * z[0]; o[k + 4] = h[k] * z[1]; }
                }
                self.mix[e + 1][i] = o;
            }
            let (from, to) = (self.end[e], self.end[e + 1]);
            if from >= to { continue; }
            let by = 1. / (to - from) as f32;
            for k in 0..ALL[w] {
                let i = band[k] as usize;
                let (mut h, z) = (self.mix[e][i], self.mix[e + 1][i]);
                // these lie on the other side of zero
                if self.turned && if w == 1 { (9..=13).contains(&k) } else { k <= 1 } { for v in &mut h[4..] { *v = -*v; } }
                let step: [f32; 8] = std::array::from_fn(|j| (z[j] - h[j]) * by);
                let (l, r) = (&mut self.l[k][from..to], &mut self.r[k][from..to]);
                if self.turned {
                    for (l, r) in l.iter_mut().zip(r) {
                        for j in 0..8 { h[j] += step[j]; }
                        let (s, d) = (*l, *r);
                        let one = |a: usize| [h[a] * s[0] + h[a + 2] * d[0] - h[a + 4] * s[1] - h[a + 6] * d[1], h[a] * s[1] + h[a + 2] * d[1] + h[a + 4] * s[0] + h[a + 6] * d[0]];
                        (*l, *r) = (one(0), one(1));
                    }
                } else {
                    for (l, r) in l.iter_mut().zip(r) {
                        for j in 0..4 { h[j] += step[j]; }
                        let (s, d) = (*l, *r);
                        (*l, *r) = ([h[0] * s[0] + h[2] * d[0], h[0] * s[1] + h[2] * d[1]], [h[1] * s[0] + h[3] * d[0], h[1] * s[1] + h[3] * d[1]]);
                    }
                }
            }
        }
    }
}
/// For each of 34 bands the two of 20 that it lies in, and for each of 20 those of 34 with their weight
const WIDER: [(u8, u8); 34] = [(0, 0), (0, 1), (1, 1), (2, 2), (2, 3), (3, 3), (4, 4), (4, 4), (5, 5), (5, 5), (6, 6), (7, 7), (8, 8), (8, 8), (9, 9), (9, 9), (10, 10), (11, 11), (12, 12), (13, 13), (14, 14), (14, 14), (15, 15), (15, 15), (16, 16), (16, 16), (17, 17), (17, 17), (18, 18), (18, 18), (18, 18), (18, 18), (19, 19), (19, 19)];
const NARROWER: [&[(u8, u8)]; 20] = [&[(0, 2), (1, 1)], &[(1, 1), (2, 2)], &[(3, 2), (4, 1)], &[(4, 1), (5, 2)], &[(6, 1), (7, 1)], &[(8, 1), (9, 1)], &[(10, 1)], &[(11, 1)], &[(12, 1), (13, 1)], &[(14, 1), (15, 1)], &[(16, 1)], &[(17, 1)], &[(18, 1)], &[(19, 1)], &[(20, 1), (21, 1)], &[(22, 1), (23, 1)], &[(24, 1), (25, 1)], &[(26, 1), (27, 1)], &[(28, 1), (29, 1), (30, 1), (31, 1)], &[(32, 1), (33, 1)]];
/// Numbers for 5, 10, 11, 17, 20 or 34 bands as numbers for 20 or 34
fn spread(p: &[i8; 34], n: usize, wide: bool) -> [i8; 34] {
    let twenty: [i8; 34] = match n { 5 | 10 => std::array::from_fn(|i| if i < 20 { p[i / 2] } else { 0 }), _ => *p };
    match (n, wide) {
        (34 | 17, true) | (20 | 11 | 10 | 5, false) => twenty,
        (_, true) => { let o: [i8; 34] = std::array::from_fn(|i| { let s = WIDER[i]; if s.0 == s.1 { twenty[s.0 as usize] } else { ((twenty[s.0 as usize] as i32 + twenty[s.1 as usize] as i32) / 2) as i8 } }); o }
        _ => std::array::from_fn(|i| if i < 20 { let s = NARROWER[i]; (s.iter().map(|s| p[s.0 as usize] as i32 * s.1 as i32).sum::<i32>() / s.iter().map(|s| s.1 as i32).sum::<i32>()) as i8 } else { 0 }),
    }
}
