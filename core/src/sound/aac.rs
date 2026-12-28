//! An encoder for AAC-LC (ISO/IEC 14496-3), one or two channels. Each packet stands for 1024 samples. How much noise a band of the spectrum may have says a model of hearing; what does not fit
//! into the bits for a packet makes the noise of all bands louder by the same factor.
use super::aactab::*;
use std::collections::VecDeque;
use std::f32::consts::PI;

const N: usize = 1024;
/// Bits that one channel of one packet may have
const MOST: usize = 6144;
/// How loud the quietest is that anybody hears: the energy of a full tone in one spectrum stands for 96 dB
const FULL: f32 = 1.8e15;

struct Bits { b: Vec<u8>, acc: u64, n: u32 }
impl Bits {
    fn put(&mut self, v: u32, n: u32) { self.acc = self.acc << n | v as u64; self.n += n; while self.n >= 8 { self.n -= 8; self.b.push((self.acc >> self.n) as u8); } }
    fn end(mut self) -> Vec<u8> { if self.n > 0 { let k = 8 - self.n; self.put(0, k); } self.b }
}
/// The transform for `n` lines out of 2n samples, as a DCT-IV through a complex Fourier transform of n / 2
struct Mdct { n: usize, turn: Vec<(f32, f32)>, w: Vec<(f32, f32)>, z: Vec<(f32, f32)>, u: Vec<f32> }
impl Mdct {
    fn new(n: usize) -> Mdct {
        let c = |a: f64| ((a.cos()) as f32, (a.sin()) as f32);
        Mdct { n, turn: (0..n / 2).map(|k| c(-std::f64::consts::PI * (8 * k + 1) as f64 / (8 * n) as f64)).collect(), w: (0..n / 4).map(|k| c(-2. * std::f64::consts::PI * k as f64 / (n / 2) as f64)).collect(), z: vec![(0., 0.); n / 2], u: vec![0.; n] }
    }
    fn run(&mut self, x: &[f32], out: &mut [f32]) {
        let (n, h) = (self.n, self.n / 2);
        for i in 0..h { self.u[i] = -x[3 * h - 1 - i] - x[3 * h + i]; self.u[h + i] = x[i] - x[n - 1 - i]; }
        let mul = |a: (f32, f32), b: (f32, f32)| (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0);
        let bits = h.trailing_zeros();
        for i in 0..h { self.z[i.reverse_bits() >> (usize::BITS - bits)] = mul((self.u[2 * i], self.u[n - 1 - 2 * i]), self.turn[i]); }
        let mut s = 1;
        while s < h {
            for a in (0..h).step_by(2 * s) { for k in 0..s { let (p, q) = (self.z[a + k], mul(self.z[a + k + s], self.w[k * (h / 2 / s)])); self.z[a + k] = (p.0 + q.0, p.1 + q.1); self.z[a + k + s] = (p.0 - q.0, p.1 - q.1); } }
            s *= 2;
        }
        for k in 0..h { let y = mul(self.z[k], self.turn[k]); out[2 * k] = 2. * y.0; out[n - 1 - 2 * k] = -2. * y.1; }
    }
}

/// What does not change from packet to packet: for long windows and for short ones
struct Shape { at: Vec<usize>, /* bands up to the highest tone */ n: usize, /* energy that nobody hears */ quiet: Vec<f32>, /* how much is left of a band in the next one, up and down */ up: Vec<f32>, down: Vec<f32> }
impl Shape {
    fn new(at: &[u16], rate: u32, lines: usize, cut: f32) -> Shape {
        let at: Vec<usize> = at.iter().map(|v| *v as usize).collect();
        let hz = |k: f32| k * rate as f32 / 2. / lines as f32;
        let n = (1..at.len()).find(|b| hz(at[*b] as f32) >= cut).unwrap_or(at.len() - 1);
        let bark = |b: usize| { let f = hz((at[b] + at[b + 1]) as f32 / 2.); 13. * (0.00076 * f).atan() + 3.5 * (f / 7500.).powi(2).atan() };
        let quiet = (0..n).map(|b| (at[b]..at[b + 1]).map(|k| { let f = hz(k as f32 + 0.5) / 1000.; (3.64 * f.powf(-0.8) - 6.5 * (-0.6 * (f - 3.3).powi(2)).exp() + 0.001 * f.powi(4)).clamp(-6., 70.) }).fold(99., f32::min)).map(|db| FULL * (lines as f32 / N as f32).powi(2) * 10f32.powf((db - 96.) / 10.)).collect();
        let step = |db: f32| (0..n).map(|b| if b == 0 { 0. } else { 10f32.powf(-db / 10. * (bark(b) - bark(b - 1))) }).collect();
        Shape { n, quiet, up: step(15.), down: step(30.), at }
    }
}
/// The spectrum of one channel in one packet: bands of a group of short windows lie one window after the other.
#[derive(Default)]
struct Chan { x: Vec<f32>, /* |x|^(3/4) */ p: Vec<f32>, q: Vec<i32>, /* for each band: energy, noise that nobody hears, sum of the roots, largest line */ e: Vec<f32>, thr: Vec<f32>, root: Vec<f32>, top: Vec<f32>, sf: Vec<i32>, book: Vec<u8>, /* how loud the noise is on average, as a fourth root */ mid: f32 }

pub struct Encoder {
    rate: u32, ch: usize, sr: usize, /* bits of a packet on average, those that are left from earlier ones, and what packets want on average */ mean: f32, left: f32, want: f32,
    pcm: Vec<Vec<f32>>, /* samples that came in, packets that went out */ got: u64, done: u64,
    /// was the last window short, is this one, and how loud were its bands allowed to be
    short: (bool, bool), last: Vec<Vec<f32>>,
    mdct: [Mdct; 2], sine: [Vec<f32>; 2], shape: [Shape; 2],
    out: VecDeque<Vec<u8>>,
}
impl Encoder {
    pub fn new(rate: u32, ch: usize, bits: u32) -> Option<Encoder> {
        let sr = RATES.iter().position(|r| *r == rate)?;
        if !(1..=2).contains(&ch) { return None; }
        let bits = (bits as f32).clamp(ch as f32 * 6000f32.min(rate as f32 / 2.), (MOST * ch) as f32 * rate as f32 / N as f32 * 0.98);
        // with fewer bits the highest tones are left out, so that the others are good
        let each = bits / ch as f32;
        let cut = [(0., 3500.), (12e3, 5500.), (16e3, 7000.), (24e3, 9500.), (32e3, 12e3), (48e3, 15e3), (64e3, 17e3), (96e3, 20e3), (160e3, 24e3), (320e3, 48e3)].windows(2).fold(48e3, |c, w| if each >= w[0].0 && each < w[1].0 { w[0].1 + (w[1].1 - w[0].1) * (each - w[0].0) / (w[1].0 - w[0].0) } else { c });
        let (l, s) = bands(sr);
        let sine = |n: usize| (0..n).map(|i| (PI * (i as f32 + 0.5) / (2 * n) as f32).sin()).collect();
        Some(Encoder { rate, ch, sr, mean: bits * N as f32 / rate as f32, left: 0., want: 0., pcm: vec![vec![0.; N]; ch], got: 0, done: 0, short: (false, false), last: vec![vec![]; ch], mdct: [Mdct::new(N), Mdct::new(N / 8)], sine: [sine(N), sine(N / 8)], shape: [Shape::new(l, rate, N, cut), Shape::new(s, rate, N / 8, cut)], out: VecDeque::new() })
    }
    /// AudioSpecificConfig
    pub fn setup(&self) -> [u8; 2] { (2u16 << 11 | (self.sr as u16) << 7 | (self.ch as u16) << 3).to_be_bytes() }
    pub fn rate(&self) -> u32 { self.rate }
    pub fn channels(&self) -> usize { self.ch }
    pub fn flush(&mut self) { for p in &mut self.pcm { p.clear(); p.resize(N, 0.); } for l in &mut self.last { l.clear(); } (self.got, self.done, self.left, self.want, self.short) = (0, 0, 0., 0., (false, false)); self.out.clear(); }
    /// Samples of all channels, taking turns, as large as those with 16 bits; end: nothing more comes, and what is left goes out. After that something new can begin.
    pub fn push(&mut self, s: impl Iterator<Item = f32>, end: bool) {
        let mut c = 0;
        // (a number that is none would be everywhere)
        for v in s { self.pcm[c].push(if v.is_finite() { v.clamp(-32768., 32767.) } else { 0. }); c += 1; if c == self.ch { c = 0; self.got += 1; } }
        // half a moment does not exist
        for i in 0..c { self.pcm[i].pop(); }
        while self.pcm[0].len() >= 3 * N { self.packet(); }
        if end {
            if self.got > 0 { while self.done < self.got.div_ceil(N as u64) + 1 { for p in &mut self.pcm { if p.len() < 3 * N { p.resize(3 * N, 0.); } } self.packet(); } }
            let o = std::mem::take(&mut self.out);
            self.flush();
            self.out = o;
        }
    }
    pub fn waiting(&self) -> usize { self.out.len() }
    pub fn next(&self) -> Option<&[u8]> { self.out.front().map(|v| &v[..]) }
    pub fn pop(&mut self) -> Option<Vec<u8>> { self.out.pop_front() }

    /// Does something begin all of a sudden in the middle of the next packet? In a long window its noise would be heard before it.
    fn sudden(p: &[f32]) -> bool {
        let (mut mean, mut last) = (0f32, 0f32);
        for (i, b) in p[N + 448 - 8 * 128..][..17 * 128].chunks_exact(128).enumerate() {
            let e: f32 = b.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>() + 1.;
            if i >= 8 && e > 10. * mean && e > 1.5 * last && e > 128. * 400. { return true; }
            mean = if i == 0 { e } else { mean * 0.7 + e * 0.3 };
            last = e;
        }
        false
    }
    fn packet(&mut self) {
        let next = self.pcm.iter().any(|p| Encoder::sudden(p));
        let (before, mut now) = self.short;
        // between two short ones there is no room for a long one
        now |= before && next;
        let seq = if now { 2 } else if next { 1 } else if before { 3 } else { 0 };
        let mut c: Vec<Chan> = vec![];
        for p in &self.pcm {
            let mut x = vec![0f32; N];
            if now {
                let mut b = [0f32; 256];
                for w in 0..8 { for i in 0..128 { b[i] = p[448 + w * 128 + i] * self.sine[1][i]; b[128 + i] = p[448 + w * 128 + 128 + i] * self.sine[1][127 - i]; } self.mdct[1].run(&b, &mut x[w * 128..][..128]); }
            } else {
                let slope = |i: usize, short: bool| if !short { self.sine[0][i] } else if i < 448 { 0. } else if i < 576 { self.sine[1][i - 448] } else { 1. };
                let b: Vec<f32> = (0..2 * N).map(|i| p[i] * if i < N { slope(i, seq == 3) } else { slope(2 * N - 1 - i, seq == 1) }).collect();
                self.mdct[0].run(&b, &mut x);
            }
            c.push(Chan { x, ..Default::default() });
        }
        // short windows that are alike share their scale factors
        let mut groups = vec![1usize];
        if now {
            let loud: Vec<f32> = (0..8).map(|w| c.iter().map(|c| c.x[w * 128..][..128].iter().map(|v| v * v).sum::<f32>()).sum::<f32>() + 1.).collect();
            let mut sum = loud[0];
            for w in 1..8 { let g = groups.last_mut().unwrap(); let m = sum / *g as f32; if loud[w] < 4. * m && loud[w] * 4. > m { *g += 1; sum += loud[w]; } else { groups.push(1); sum = loud[w]; } }
        }
        let sh = &self.shape[now as usize];
        let nb = sh.n * groups.len();
        // where the bands are, now that the windows of a group lie side by side
        let mut at = Vec::with_capacity(nb + 1);
        if now {
            for c in &mut c {
                let mut x = Vec::with_capacity(N); let mut w = 0;
                for g in &groups { for b in 0..sh.n { for k in w..w + g { x.extend_from_slice(&c.x[k * 128 + sh.at[b]..k * 128 + sh.at[b + 1]]); } } w += g; }
                c.x = x;
            }
            let mut o = 0; at.push(0);
            for g in &groups { for b in 0..sh.n { o += g * (sh.at[b + 1] - sh.at[b]); at.push(o); } }
        } else { at.extend_from_slice(&sh.at[..=sh.n]); for c in &mut c { c.x.truncate(at[sh.n]); } }
        for (i, c) in c.iter_mut().enumerate() {
            c.hear(&at, sh, &groups);
            // what came a moment ago hides less than the model says, if it was quiet
            if !now { if self.last[i].len() == nb { for b in 0..nb { c.thr[b] = c.thr[b].min(self.last[i][b] * 4.).max(sh.quiet[b]); } } self.last[i] = c.thr.clone(); } else { self.last[i].clear(); }
        }
        // two channels as their sum and their difference, wherever that takes fewer bits
        let mut ms = vec![];
        if self.ch == 2 {
            let (l, r) = c.split_at_mut(1); let (l, r) = (&mut l[0], &mut r[0]);
            for b in 0..nb {
                let (mut em, mut es) = (0f32, 0f32);
                for k in at[b]..at[b + 1] { em += (l.x[k] + r.x[k]).powi(2) / 4.; es += (l.x[k] - r.x[k]).powi(2) / 4.; }
                let t = l.thr[b].min(r.thr[b]) / 2.;
                let need = |e: f32, t: f32| (e / t).max(1.).ln();
                let yes = need(em, t) + need(es, t) < need(l.e[b], l.thr[b]) + need(r.e[b], r.thr[b]);
                ms.push(yes);
                if yes { for k in at[b]..at[b + 1] { let (a, d) = (l.x[k], r.x[k]); l.x[k] = (a + d) / 2.; r.x[k] = (a - d) / 2.; } (l.e[b], r.e[b], l.thr[b], r.thr[b]) = (em, es, t, t); }
            }
        }
        for c in &mut c { c.ready(&at); }
        // how many bits this one gets: more if it is harder than the others
        let most = (MOST * self.ch) as f32;
        let same = if self.ch == 2 { 2 + if ms.iter().any(|m| *m) && !ms.iter().all(|m| *m) { nb } else { 0 } } else { 0 };
        // (kind of element, its number, the end, and up to 7 bits to fill the last byte)
        let head = 3 + 4 + 3 + 7 + self.ch * (8 + 3) + if self.ch == 2 { 1 } else { 0 } + if now { 4 + 4 + 7 } else { 4 + 6 + 1 } + same;
        let long = !now;
        let size = |c: &mut Vec<Chan>, g: f32| head + c.iter_mut().map(|c| c.quantize(&at, sh.n, g, long)).sum::<usize>();
        let want = size(&mut c, 1.) as f32;
        self.want = if self.want == 0. { want } else { self.want * 0.95 + want * 0.05 };
        let room = (most - self.mean).max(0.);
        let goal = (self.mean * (0.3 + 0.7 * want / self.want).clamp(0.6, 2.5) + (self.left - room / 2.) / 8.).clamp(self.mean / 2., (self.mean + self.left).min(most));
        // steps of half a dB; the finest is still coarser than what 16 bits can say
        let g = |i: i32| 10f32.powf(i as f32 / 20.);
        let (mut lo, mut hi) = (-90, 166);
        while hi - lo > 1 { let m = (lo + hi) / 2; if size(&mut c, g(m)) as f32 <= goal { hi = m; } else { lo = m; } }
        let mut n = size(&mut c, g(hi));
        if n as f32 > most { for c in &mut c { c.q.fill(0); c.book.fill(0); } n = 0; }
        self.left = (self.left + self.mean - n as f32).clamp(0., room);

        let mut o = Bits { b: Vec::with_capacity(n / 8 + 2), acc: 0, n: 0 };
        o.put((self.ch == 2) as u32, 3); o.put(0, 4);
        let info = |o: &mut Bits| {
            o.put(seq, 3); o.put(0, 1);
            if now { o.put(sh.n as u32, 4); let mut m = 0; for g in &groups { m = (m << 1 | 0) << (g - 1) | (1 << (g - 1)) - 1; } o.put(m & 127, 7); } else { o.put(sh.n as u32, 6); o.put(0, 1); }
        };
        if self.ch == 2 { o.put(1, 1); info(&mut o); let k = ms.iter().filter(|m| **m).count(); o.put(if k == 0 { 0 } else if k == nb { 2 } else { 1 }, 2); if k > 0 && k < nb { for m in &ms { o.put(*m as u32, 1); } } }
        for c in &c {
            let first = (0..nb).find(|b| c.book[*b] != 0).map_or(100, |b| c.sf[b]);
            o.put(first as u32, 8);
            if self.ch == 1 { info(&mut o); }
            c.write(&mut o, &at, sh.n, first, long);
        }
        o.put(7, 3);
        self.out.push_back(o.end());
        for p in &mut self.pcm { p.drain(..N); }
        self.done += 1;
        self.short = (now, next);
    }
}
/// Bits for the head of a section, and the longest that one number says
fn section(long: bool) -> (u32, usize) { if long { (5, 31) } else { (3, 7) } }
/// The bits of one code, with signs and with what is too large for the table
fn cost(k: usize, v: &[i32]) -> usize {
    let b = &BOOKS[k];
    let (mut i, mut more) = (0, 0);
    for v in v { let a = v.unsigned_abs() as usize; if b.signed { i = i * b.base + (*v + b.base as i32 / 2) as usize; } else { i = i * b.base + a.min(b.base - 1); more += (a != 0) as usize; if k == 11 && a > 15 { more += 2 * a.ilog2() as usize - 3; } } }
    (b.code[i] & 31) as usize + more
}
impl Chan {
    /// Energy of each band, and how much noise it hides
    fn hear(&mut self, at: &[usize], sh: &Shape, groups: &[usize]) {
        let x = &self.x;
        // the transform alone changes with where a tone just is in its wave; together with its neighbours it is steady
        let p: Vec<f32> = (0..x.len()).map(|k| x[k] * x[k] + (x[(k + 1).min(x.len() - 1)] - x[k.saturating_sub(1)]).powi(2) + 1.).collect();
        let nb = at.len() - 1;
        self.e = (0..nb).map(|b| x[at[b]..at[b + 1]].iter().map(|v| v * v).sum::<f32>()).collect();
        self.thr = (0..nb).map(|b| {
            // a tone hides less than noise: how unlike are the lines of a band?
            let (a, e) = (at[b], at[b + 1]);
            let l = if e - a < 12 { &p[a.saturating_sub(4)..(e + 4).min(p.len())] } else { &p[a..e] };
            let (sum, log) = l.iter().fold((0f32, 0f32), |s, v| (s.0 + v, s.1 + v.ln()));
            let flat = (log / l.len() as f32) - (sum / l.len() as f32).ln();
            let tone = ((-0.7 - flat) / 2.3).clamp(0., 1.);
            self.e[b] * 10f32.powf(-(6.5 + 13. * tone) / 10.)
        }).collect();
        for (i, g) in groups.iter().enumerate() {
            let t = &mut self.thr[i * sh.n..][..sh.n];
            for b in 1..sh.n { t[b] = t[b].max(t[b - 1] * sh.up[b]); }
            for b in (1..sh.n).rev() { t[b - 1] = t[b - 1].max(t[b] * sh.down[b]); }
            for b in 0..sh.n { t[b] = t[b].max(sh.quiet[b] * *g as f32); }
        }
    }
    fn ready(&mut self, at: &[usize]) {
        self.p = self.x.iter().map(|v| { let r = v.abs().sqrt(); r * r.sqrt() }).collect();
        let nb = at.len() - 1;
        self.root = (0..nb).map(|b| self.x[at[b]..at[b + 1]].iter().map(|v| v.abs().sqrt()).sum::<f32>()).collect();
        self.top = (0..nb).map(|b| self.x[at[b]..at[b + 1]].iter().fold(0f32, |m, v| m.max(v.abs()))).collect();
        let (n, m) = (0..nb).filter(|b| self.e[*b] > self.thr[*b]).fold((0f32, 0f32), |s, b| (s.0 + 1., s.1 + self.thr[b].sqrt().sqrt())); self.mid = m / n.max(1.);
        self.q = vec![0; self.x.len()]; self.sf = vec![0; nb]; self.book = vec![0; nb];
    }
    /// With `g` times the noise that nobody hears: chooses scale factors and books, and tells how many bits that takes.
    fn quantize(&mut self, at: &[usize], n: usize, g: f32, long: bool) -> usize {
        let nb = at.len() - 1;
        for b in 0..nb {
            // with too few bits it is better that quiet bands lose more than loud ones. The noise of numbers that stand for the power of 3/4 grows with the root of the line. Finer than the samples themselves is of no use
            let w = (at[b + 1] - at[b]) as f32;
            let t = if g <= 1. { self.thr[b] * g } else { (self.thr[b].sqrt().sqrt() + (g.sqrt().sqrt() - 1.) * self.mid).powi(4) }.max(w * if long { 200. } else { 25. });
            self.sf[b] = if self.e[b] <= t || self.top[b] == 0. { i32::MIN } else {
                let step = (t * 6.75 / self.root[b]).powf(2. / 3.).max((self.top[b].powf(0.75) / 8190.).powf(4. / 3.));
                ((4. * step.log2()).floor() as i32 + 100).clamp(0, 255)
            };
        }
        // from one to the next there are at most 60 steps
        for back in [false, true] { let mut last = 1000; for i in 0..nb { let b = if back { nb - 1 - i } else { i }; if self.sf[b] != i32::MIN { self.sf[b] = self.sf[b].min(last + 60); last = self.sf[b]; } } }
        // a step up by one or two costs more bits than it saves
        { let mut last = i32::MIN; for b in 0..nb { if self.sf[b] != i32::MIN { if last != i32::MIN && (1..=2).contains(&(self.sf[b] - last)) { self.sf[b] = last; } last = self.sf[b]; } } }
        for b in 0..nb {
            let q = &mut self.q[at[b]..at[b + 1]];
            if self.sf[b] == i32::MIN { q.fill(0); continue; }
            let k = 2f32.powf(-0.1875 * (self.sf[b] - 100) as f32);
            for (q, (p, x)) in q.iter_mut().zip(self.p[at[b]..at[b + 1]].iter().zip(&self.x[at[b]..at[b + 1]])) { let v = ((p * k + 0.34) as i32).min(8191); *q = if *x < 0. { -v } else { v }; }
        }
        // the books: for each band and each book the cheapest way to get there
        let head = 4 + section(long).0 as usize;
        let mut bits = 0;
        for first in (0..nb).step_by(n) {
            let mut best = [head; 12];
            let mut from: Vec<[u8; 12]> = Vec::with_capacity(n);
            for b in first..first + n {
                let q = &self.q[at[b]..at[b + 1]];
                let top = q.iter().fold(0, |m, v| m.max(v.abs()));
                let low = match top { 0 => 0, 1 => 1, 2 => 3, 3 | 4 => 5, 5..=7 => 7, 8..=12 => 9, _ => 11 };
                let (i, m) = (0..12).fold((0, usize::MAX), |a, k| if best[k] < a.1 { (k, best[k]) } else { a });
                let mut way = [0u8; 12];
                let mut new = [usize::MAX / 2; 12];
                for k in 0..12 {
                    let (f, c) = if best[k] <= m + head || b == first { (k, best[k]) } else { (i, m + head) };
                    way[k] = f as u8;
                    // a band of zeros in the middle of others: a code for each piece, and a step of the scale factor that is none
                    if k >= low && !(k == 0 && top > 0) { new[k] = c + if k == 0 { 0 } else { (top == 0) as usize + q.chunks_exact(BOOKS[k].n).map(|v| cost(k, v)).sum::<usize>() }; }
                }
                best = new;
                from.push(way);
            }
            let mut k = (0..12).min_by_key(|k| best[*k]).unwrap();
            bits += best[k];
            for b in (0..n).rev() { self.book[first + b] = k as u8; k = from[b][k] as usize; }
            // a long section needs its number twice
            let mut run = 0;
            for b in 0..n { run = if b > 0 && self.book[first + b] == self.book[first + b - 1] { run + 1 } else { 1 }; if run % section(long).1 == 0 { bits += section(long).0 as usize; } }
        }
        // zeros that lie among others have the scale factor of the one before them, or else of the first
        let mut last = (0..nb).find(|b| self.book[*b] != 0 && self.sf[*b] != i32::MIN).map_or(100, |b| self.sf[b]);
        for b in 0..nb {
            if self.book[b] == 0 { continue; }
            if self.sf[b] == i32::MIN { self.sf[b] = last; } else { bits += (STEPS[(self.sf[b] - last + 60) as usize] & 31) as usize; last = self.sf[b]; }
        }
        bits
    }
    fn write(&self, o: &mut Bits, at: &[usize], n: usize, first: i32, long: bool) {
        let nb = at.len() - 1;
        let (len, most) = section(long);
        for g in (0..nb).step_by(n) {
            let mut b = g;
            while b < g + n {
                let mut e = b; while e < g + n && self.book[e] == self.book[b] { e += 1; }
                o.put(self.book[b] as u32, 4);
                let mut k = e - b; while k >= most { o.put(most as u32, len); k -= most; } o.put(k as u32, len);
                b = e;
            }
        }
        let mut last = first;
        for b in 0..nb { if self.book[b] != 0 { let c = STEPS[(self.sf[b] - last + 60) as usize]; o.put(c >> 5, c & 31); last = self.sf[b]; } }
        // no pulses, no shaping of the noise in time, no gain control
        o.put(0, 3);
        for b in 0..nb {
            let k = self.book[b] as usize; if k == 0 { continue; }
            let t = &BOOKS[k];
            for v in self.q[at[b]..at[b + 1]].chunks_exact(t.n) {
                let i = v.iter().fold(0, |i, v| i * t.base + if t.signed { (*v + t.base as i32 / 2) as usize } else { (v.unsigned_abs() as usize).min(t.base - 1) });
                o.put(t.code[i] >> 5, t.code[i] & 31);
                if t.signed { continue; }
                for v in v { if *v != 0 { o.put((*v < 0) as u32, 1); } }
                if k == 11 { for v in v { let a = v.unsigned_abs(); if a > 15 { let l = a.ilog2(); o.put((1 << (l - 4)) - 1 << 1, l - 3); o.put(a - (1 << l), l); } } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const TAU: f64 = std::f64::consts::TAU;
    /// Encodes, and decodes with what plays AAC elsewhere: samples as 16 bits, from the first that went in, and bits a second
    fn round(rate: u32, ch: usize, bits: u32, x: &[f32]) -> (Vec<f32>, f64) {
        let mut e = Encoder::new(rate, ch, bits).unwrap();
        let mut d = crate::fw::media::Aac::new(&e.setup()).unwrap();
        let (mut o, mut n) = (vec![], 0);
        for p in x.chunks(777 * ch).map(Some).chain([None]) {
            e.push(p.unwrap_or(&[]).iter().copied(), p.is_none());
            while let Some(p) = e.pop() { n += p.len(); let mut b = [0i16; 2048]; let k = d.decode(&p, &mut b); assert_eq!(k, N * ch); o.extend(b[..k].iter().map(|v| *v as f32)); }
        }
        // the first packet only begins the first samples
        o.drain(..N * ch);
        assert!(o.len() >= x.len() && o.len() < x.len() + N * ch, "{} of {}", o.len(), x.len());
        o.truncate(x.len());
        (o, n as f64 * 8. * rate as f64 / (x.len() / ch) as f64)
    }
    fn snr(x: &[f32], y: &[f32]) -> f32 { 10. * (x.iter().map(|v| v * v).sum::<f32>() / x.iter().zip(y).map(|(a, b)| (a - b).powi(2)).sum::<f32>().max(1.)).log10() }
    fn hiss(n: usize, loud: f32) -> Vec<f32> { let mut s = 1u32; (0..n).map(|_| { s = s.wrapping_mul(1664525).wrapping_add(1013904223); ((s >> 16) as f32 / 32768. - 1.) * loud }).collect() }
    #[test]
    fn tables() {
        for k in 1..12 {
            let b = &BOOKS[k]; assert_eq!(b.code.len(), b.base.pow(b.n as u32));
            assert_eq!(b.code.iter().map(|c| 1u32 << (20 - (c & 31))).sum::<u32>(), 1 << 20);
        }
        assert_eq!(STEPS.iter().map(|c| 1u32 << (20 - (c & 31))).sum::<u32>(), 1 << 20);
        for i in 0..13 { let (l, s) = bands(i); assert_eq!((*l.last().unwrap(), *s.last().unwrap()), (1024, 128)); }
    }
    /// The quick transform is the one that the standard has.
    #[test]
    fn transform() {
        let n = 128; let x = hiss(2 * n, 1000.);
        let mut o = vec![0.; n]; Mdct::new(n).run(&x, &mut o);
        for k in 0..n { let v: f64 = 2. * (0..2 * n).map(|i| x[i] as f64 * (TAU / (2 * n) as f64 * (i as f64 + 0.5 + n as f64 / 2.) * (k as f64 + 0.5)).cos()).sum::<f64>(); assert!((v - o[k] as f64).abs() < 1., "{k}: {v} {}", o[k]); }
    }
    #[test]
    fn tones() {
        for (rate, ch, bits, least) in [(48000, 1, 64000, 38.), (48000, 2, 192000, 48.), (44100, 2, 128000, 35.), (16000, 1, 32000, 40.), (8000, 1, 32000, 55.), (22050, 2, 48000, 35.), (96000, 2, 128000, 25.), (11025, 1, 16000, 38.)] {
            let x: Vec<f32> = (0..rate as usize * 2).flat_map(|i| (0..ch).map(move |c| ((i as f64 * [440., 1000.][c] / rate as f64 * TAU).sin() * 9000.) as f32)).collect();
            let (y, b) = round(rate, ch, bits, &x);
            // (without the ends: a tone that begins at once is every tone for a moment)
            let k = 3 * N * ch;
            let s = snr(&x[k..x.len() - k], &y[k..x.len() - k]);
            assert!(s > least && b < bits as f64 * 1.05, "{rate} Hz, {ch} channels, {bits}: {s} dB, {b}");
        }
    }
    /// As many bits as were asked for, and never more than a decoder has room for
    #[test]
    fn noise() {
        for (rate, ch, bits) in [(48000, 2, 128000), (44100, 1, 96000), (48000, 2, 32000), (8000, 1, 12000), (16000, 2, 64000), (48000, 1, 900000)] {
            let x = hiss(rate as usize * 2 * ch, 32767.);
            let (y, b) = round(rate, ch, bits, &x);
            let want = (bits as f64).min(MOST as f64 * ch as f64 * rate as f64 / N as f64);
            assert!(b < want * 1.05 && b > want * 0.8, "{rate} Hz, {ch} channels, {bits}: {b}");
            let loud = |v: &[f32]| v.iter().map(|v| v * v).sum::<f32>();
            assert!(loud(&y) > loud(&x) * 0.05 && loud(&y) < loud(&x) * 1.3);
        }
    }
    /// What begins suddenly is not heard before it does.
    #[test]
    fn sudden() {
        let mut x = vec![0f32; 48000]; let h = hiss(3000, 20000.);
        for i in 0..3000 { x[20600 + i] = h[i] * (-(i as f32) / 600.).exp(); }
        let (y, _) = round(48000, 1, 96000, &x);
        assert!(y[..20600 - 260].iter().all(|v| v.abs() < 300.), "{:?}", y[..20340].iter().enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())));
        assert!(snr(&x[20600..22000], &y[20600..22000]) > 6.);
    }
    #[test]
    fn strange() {
        assert!(Encoder::new(12345, 1, 64000).is_none() && Encoder::new(48000, 3, 64000).is_none() && Encoder::new(48000, 0, 64000).is_none());
        for ch in 1..=2 { for bits in [0, 1, 64000, u32::MAX] {
            let one = |x: &[f32]| round(48000, ch, bits, x);
            one(&vec![0.; 5000 * ch]); one(&vec![1.; ch]); one(&vec![32767.; 3000 * ch]);
            one(&(0..4096 * ch).map(|i| if i / ch / 100 % 2 == 0 { 40000. } else { -40000. }).collect::<Vec<_>>());
            one(&(0..4096 * ch).map(|i| if i / ch % 1500 == 0 { 32767. } else { 0. }).collect::<Vec<_>>());
            one(&(0..4096 * ch).map(|i| [f32::NAN, f32::INFINITY, -f32::MAX, 1e-40][i % 4]).collect::<Vec<_>>());
            one(&(0..60000 * ch).map(|i| if i / ch / 7000 % 2 == 0 { 0. } else { hiss(1, 1.)[0] * i as f32 }).collect::<Vec<_>>());
        } }
        // nothing at all is no packet, and after an end something new begins
        let mut e = Encoder::new(48000, 2, 64000).unwrap();
        e.push([].into_iter(), true); assert_eq!(e.waiting(), 0);
        e.push([5.; 7].into_iter(), true); assert_eq!(e.waiting(), 2);
        e.flush(); assert_eq!(e.waiting(), 0);
    }
}
