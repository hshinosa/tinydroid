//! How coarse a picture has to be so that the stream keeps to its bit rate. A look at a small copy of the
//! picture says how much there is to write, what earlier pictures needed says what that means in bits,
//! and if a picture turns out to be greater than expected, its lower rows get coarser steps.
use super::encode::Setup;
use super::*;

/// What the next picture is like, from a copy that has one sample for 4x4
pub struct Look {
    mw: usize, mh: usize, small: Vec<u8>, before: Vec<u8>, sums: [Vec<u32>; 2],
    /// what each row of macroblocks holds if it is made from itself, and if it may be made from the picture before
    rows: Vec<[f64; 2]>, /* what the copy does not show: how much neighbours differ */ fine: Vec<u8>, new: usize, /* how the picture as a whole has moved, in quarters of a sample */ pub all: [i16; 2],
}
impl Look {
    pub fn new(mw: usize, mh: usize) -> Look { Look { mw, mh, small: vec![0; mw * mh * 16], before: vec![0; mw * mh * 16], sums: [vec![0; mh * 16], vec![0; mh * 16]], rows: vec![[0.; 2]; mh], fine: vec![0; mw * mh * 16], new: 0, all: [0; 2] } }
    pub fn at(&mut self, s: &Frame, alone: bool) {
        std::mem::swap(&mut self.small, &mut self.before);
        self.sums.swap(0, 1);
        let (w, h) = (self.mw * 4, self.mh * 4);
        let mut t = vec![0u16; s.w];
        for y in 0..h {
            let l: [&[u8]; 4] = std::array::from_fn(|k| &s.px[(y * 4 + k) * s.w..][..s.w]);
            for x in 0..s.w { t[x] = l[0][x] as u16 + l[1][x] as u16 + l[2][x] as u16 + l[3][x] as u16; }
            for (d, s) in self.small[y * w..][..w].iter_mut().zip(t.chunks_exact(4)) { *d = ((s[0] + s[1] + s[2] + s[3] + 8) >> 4) as u8; }
            for ((d, a), b) in self.fine[y * w..][..w].iter_mut().zip(l[0].chunks_exact(4)).zip(l[2].chunks_exact(4)) { *d = a[0].abs_diff(b[2]); }
            for k in 0..4 { self.sums[0][y * 4 + k] = l[k].iter().map(|v| *v as u32).sum(); }
        }
        self.all = if alone { [0; 2] } else { [0, self.scrolled() as i16 * 4] };
        self.new = 0;
        for my in 0..self.mh {
            let mut n = [0u32; 2];
            for mx in 0..self.mw {
                let take = |d: &[u8], x: usize, y: usize| -> [u8; 16] { let mut t = [0; 16]; for k in 0..4 { t[k * 4..k * 4 + 4].copy_from_slice(&d[(y + k) * w + x..][..4]); } t };
                let far = |a: &[u8; 16], b: &[u8; 16]| -> u32 { let mut n = 0; for i in 0..16 { n += a[i].abs_diff(b[i]) as u32; } n };
                let a = take(&self.small, mx * 4, my * 4);
                let mean = (a.iter().map(|v| *v as u32).sum::<u32>() + 8 >> 4) as u8;
                let i = far(&a, &[mean; 16]) + take(&self.fine, mx * 4, my * 4).iter().map(|v| *v as u32).sum::<u32>() + 2;
                let mut p = u32::MAX;
                if !alone {
                    let try_at = |x: i32, y: i32| far(&a, &take(&self.before, (mx as i32 * 4 + x).clamp(0, w as i32 - 4) as usize, (my as i32 * 4 + y).clamp(0, h as i32 - 4) as usize));
                    p = try_at(0, 0);
                    if p > 16 { for y in -2..=2 { for x in -2..=2 { p = p.min(try_at(x, y)); } } let y = self.all[1] as i32 / 16; if y != 0 { for y in y - 1..=y + 1 { p = p.min(try_at(0, y)); } } }
                    p += 1;
                }
                if p > i + 16 { self.new += 1; }
                n[0] += i;
                n[1] += p.min(i);
            }
            self.rows[my] = n.map(|v| v as f64);
        }
    }
    /// Lines that only moved up or down, as a list does it: the sums of the lines show how far.
    fn scrolled(&self) -> i32 {
        let (a, b) = (&self.sums[0], &self.sums[1]);
        let n = a.len();
        let far = |s: i32| -> u64 { let (x, y) = (s.max(0) as usize, (-s).max(0) as usize); let l = n - x - y; a[y..y + l].iter().zip(&b[x..x + l]).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>() * n as u64 / l as u64 };
        let still = far(0);
        if still < (n * self.mw * 4) as u64 { return 0; }
        let most = (n as i32 / 3).min(400);
        let best = (-most..=most).map(|s| (far(s), s)).min().unwrap();
        if best.0 * 2 < still { best.1 } else { 0 }
    }
    /// Most of it was not in the picture before.
    pub fn cut(&self) -> bool { self.new * 5 > self.mw * self.mh * 3 }
    fn some(&self, alone: bool, from: usize, to: usize) -> f64 { self.rows[from..to].iter().map(|r| r[!alone as usize]).sum::<f64>() }
}

/// The step that a quantiser stands for, and back
fn step(qp: f64) -> f64 { 0.625 * 2f64.powf(qp / 6.) }
fn qp(step: f64) -> f64 { 6. * (step / 0.625).log2() }
/// Finer steps than this nobody sees, and the greatest numbers would not fit into the stream any more.
const FINEST: f64 = 12.;
pub struct Rate {
    bps: f64, steady: bool, /* time of the last picture, and usually from one to the next */ us: Option<i64>, gap: f64,
    /// bits that were written and that a line of this rate would not have carried yet
    debt: f64,
    /// how many bits there are for what `Look` counts, times the step: alone, and from the picture before
    k: [f64; 2],
    /// usual amount in a picture that is made from another, its step, and the most bits that this one may have
    usual: f64, q: Option<f64>, most: f64,
    /// this picture: what it began with, what the row has, all of them together, and how much of them
    first: f64, now: f64, sum: f64, at: f64,
}
impl Rate {
    pub fn new(s: &Setup) -> Rate { let mut r = Rate { bps: 0., steady: false, us: None, gap: 1. / s.fps.clamp(1., 240.) as f64, debt: 0., k: [12., 16.], usual: 0., q: None, most: 0., first: 0., now: 0., sum: 0., at: 0. }; r.set(s); r }
    pub fn set(&mut self, s: &Setup) { self.bps = s.rate as f64; self.steady = s.steady; }
    pub fn last(&self) -> usize { self.first as usize }
    pub fn start(&mut self, us: i64, key: bool, alone: bool, l: &Look) -> u32 {
        // times that make no sense count like the usual ones
        let gone = self.us.map(|t| (us - t) as f64 / 1e6).filter(|t| *t > 0.001).unwrap_or(self.gap).min(1.);
        if self.us.is_some() { self.gap += (gone.min(0.25) - self.gap) * 0.1; }
        self.us = Some(us);
        self.debt = (self.debt - gone * self.bps).max(if self.steady { -0.1 } else { -1. } * self.bps);
        // so much is written before the line has carried it, at most, and so much time there is to make up for it
        let (room, time) = if self.steady { (0.6, 0.5) } else { (1.5, 1.5) };
        let mean = self.bps * self.gap;
        let free = (self.bps * room - self.debt.max(0.)).max(mean);
        let n = l.some(alone, 0, l.mh);
        let q = if alone {
            self.most = (free * 0.7).min(mean * 14.).max(mean);
            // everything after it is made from it: it may be a little finer
            let q = if key { self.q.map_or(0., |q| q / 1.25) } else { self.q.unwrap_or(0.) };
            q.max(self.k[0] * n / (self.most * 0.75).min(mean * 10.))
        } else {
            let want = mean * (1. - self.debt / (self.bps * time)).clamp(0.2, 2.);
            self.most = (mean * 6.).min(free * 0.7).max(mean * 0.5);
            self.usual = if self.usual == 0. { n } else { self.usual * 0.8 + n * 0.2 };
            let q = self.k[1] * self.usual / want;
            let last = self.q.unwrap_or(q);
            // half of the way: what a finer step costs is only a guess, and two that take turns are worse than one between them
            (q * last).sqrt().clamp(last / 1.26, last * 1.42).max(self.k[1] * n / (want * 3.).min(self.most))
        };
        self.first = qp(q.max(1e-3)).clamp(FINEST, 51.).round();
        (self.now, self.sum, self.at) = (self.first, 0., 0.);
        self.first as u32
    }
    /// `bits` are written, and so many rows. The quantiser for the next one
    pub fn row(&mut self, bits: usize, rows: usize, alone: bool, l: &Look) -> u32 {
        let k = self.k[!alone as usize];
        let n = l.some(alone, rows - 1, rows);
        self.sum += step(self.now) * n;
        self.at += n;
        if rows < l.mh {
            // it goes on like this
            let (some, rest) = (l.some(alone, 0, rows), l.some(alone, rows, l.mh));
            let mean = self.sum / self.at;
            let really = (bits as f64 * mean + k * some * 0.2) / (some * 1.2);
            let need = really.max(k * 0.5) * rest / (self.most - bits as f64).max(self.most * 0.02);
            self.now = qp(need.max(1e-3)).clamp(self.first.max(self.now - 1.), self.now + 4.).min(51.).round();
        }
        self.now as u32
    }
    pub fn end(&mut self, bits: usize, alone: bool, l: &Look) {
        let q = self.sum / self.at;
        let n = l.some(alone, 0, l.mh);
        let k = &mut self.k[!alone as usize];
        // where nothing moves they only make a picture finer that is there already: that says nothing about the next one that is new
        let sure = (n / (l.mw * l.mh) as f64 / 4. - 0.25).clamp(0., 0.5);
        *k += ((bits as f64 * q / n).clamp(*k / 4., *k * 4.) - *k) * sure;
        self.debt += bits as f64;
        self.q = Some(if alone { self.q.map_or(q * 1.25, |o| o.max(q)) } else { q });
    }
}
