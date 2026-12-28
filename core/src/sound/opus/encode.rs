// Parts follow libopus (BSD-3-Clause), see NOTICE
//! The encoder for Opus. It writes only what Opus has for music (celt.rs), 20 ms in a packet, which every decoder plays: at the bit rates of recordings that is good for voices as well. What the
//! reference has for less than about 24000 bits a second, the model of a voice (silk.rs), is missing here, and so are the filter for the pitch and packets of different sizes.
use super::celt::*;
use super::ec::Out;
use super::tab::*;
use std::collections::VecDeque;

/// Samples of a packet at 48000 a second, and how much later a decoder gives them back
pub const FRAME: usize = 960;
pub const LATE: usize = OVER;
const LM: usize = 3;

struct Bands<'a> { ec: &'a mut Out, ways: &'a Ways, i: usize, intensity: usize, spread: usize, tf: i32, left: i32, /* how loud each side is in this band */ loud: [f32; 2] }
struct Theta { delta: i32, theta: i32, used: i32 }
fn unit(x: &mut [f32]) { let g = 1. / (1e-27 + x.iter().map(|v| v * v).sum::<f32>()).sqrt(); for v in x { *v *= g; } }
impl Bands<'_> {
    /// How the loudness is shared between two halves, or two sides (these are made middle and side here)
    fn theta(&mut self, x: &mut [f32], y: &mut [f32], b: &mut i32, b0: usize, lm: i32, stereo: bool) -> Theta {
        let n = x.len();
        let cap = LOGN[self.i] + lm * 8;
        let off = (cap >> 1) - if stereo && n == 2 { 16 } else { 4 };
        let mut qn = {
            const E: [i32; 8] = [16384, 17866, 19483, 21247, 23170, 25267, 27554, 30048];
            let n2 = 2 * n as i32 - 1 - (stereo && n == 2) as i32;
            let qb = ((*b + n2 * off) / n2).min(*b - cap - 32).min(64);
            if qb < 4 { 1 } else { ((E[qb as usize & 7] >> (14 - (qb >> 3))) + 1) >> 1 << 1 }
        };
        if stereo && self.i >= self.intensity { qn = 1; }
        let (mut em, mut es) = (1e-15f32, 1e-15f32);
        for (x, y) in x.iter().zip(y.iter()) { let (p, q) = if stereo { (x + y, x - y) } else { (*x, *y) }; em += p * p; es += q * q; }
        let mut theta = (0.5 + 16384. * std::f32::consts::FRAC_2_PI * es.sqrt().atan2(em.sqrt())).floor() as i32;
        let tell = self.ec.frac();
        let one = |s: &mut Self, x: &mut [f32], y: &[f32]| { let [l, r] = s.loud; let g = 1e-15 + (l * l + r * r).sqrt(); for (x, y) in x.iter_mut().zip(y) { *x = l / g * *x + r / g * y; } };
        if qn != 1 {
            theta = (theta * qn + 8192) >> 14;
            // a half that gets no bits at all would only be noise
            if !stereo && theta > 0 && theta < qn { let t = theta * 16384 / qn; let d = mul16((n as i32 - 1) << 7, log2tan(cosine(16384 - t), cosine(t))); if d > *b { theta = qn; } else if d < -*b { theta = 0; } }
            let t = theta;
            if stereo && n > 2 {
                let x0 = qn / 2;
                let (a, z) = if t <= x0 { (3 * t, 3 * (t + 1)) } else { (t - 1 - x0 + (x0 + 1) * 3, t - x0 + (x0 + 1) * 3) };
                self.ec.encode(a as u32, z as u32, (3 * (x0 + 1) + x0) as u32);
            } else if b0 > 1 || stereo { self.ec.uint(t as u32, qn as u32 + 1); } else {
                let h = qn >> 1;
                let ft = (h + 1) * (h + 1);
                let (fs, fl) = if t <= h { (t + 1, t * (t + 1) >> 1) } else { (qn + 1 - t, ft - ((qn + 1 - t) * (qn + 2 - t) >> 1)) };
                self.ec.encode(fl as u32, (fl + fs) as u32, ft as u32);
            }
            theta = theta * 16384 / qn;
            if stereo { if theta == 0 { one(self, x, y); } else { for (x, y) in x.iter_mut().zip(y.iter_mut()) { let (l, r) = (0.70710678 * *x, 0.70710678 * *y); *x = l + r; *y = r - l; } } }
        } else if stereo {
            let inv = theta > 8192 && *b > 16 && self.left > 16;
            if inv { for v in y.iter_mut() { *v = -*v; } }
            one(self, x, y);
            if *b > 16 && self.left > 16 { self.ec.logp(inv, 2); }
            theta = 0;
        }
        let used = self.ec.frac() - tell;
        *b -= used;
        let delta = match theta { 0 => -16384, 16384 => 16384, t => mul16((n as i32 - 1) << 7, log2tan(cosine(16384 - t), cosine(t))) };
        Theta { delta, theta, used }
    }
    fn sign(&mut self, v: f32) { if self.left >= 8 { self.ec.bits((v < 0.) as u32, 1); self.left -= 8; } }
    fn partition(&mut self, x: &mut [f32], b: i32, bb: usize, lm: i32) {
        let (n, mut b, mut bb, mut lm, b0) = (x.len(), b, bb, lm, bb);
        let c = cache(lm, self.i);
        if lm != -1 && b > c[c[0] as usize] as i32 + 12 && n > 2 {
            let n = n >> 1;
            lm -= 1;
            bb = (bb + 1) >> 1;
            let (p, q) = x.split_at_mut(n);
            let t = self.theta(p, q, &mut b, b0, lm, false);
            let mut delta = t.delta;
            if b0 > 1 && t.theta & 0x3fff != 0 { if t.theta > 8192 { delta -= delta >> (4 - lm); } else { delta = 0.min(delta + ((n as i32) << 3 >> (5 - lm))); } }
            let mut mb = 0.max(b.min((b - delta) / 2));
            let mut sb = b - mb;
            self.left -= t.used;
            let was = self.left;
            if mb >= sb {
                self.partition(p, mb, bb, lm);
                let r = mb - (was - self.left);
                if r > 24 && t.theta != 0 { sb += r - 24; }
                self.partition(q, sb, bb, lm);
            } else {
                self.partition(q, sb, bb, lm);
                let r = sb - (was - self.left);
                if r > 24 && t.theta != 16384 { mb += r - 24; }
                self.partition(p, mb, bb, lm);
            }
            return;
        }
        let bits = |q: usize| if q == 0 { 0 } else { c[q] as i32 + 1 };
        let (mut lo, mut hi, w) = (0usize, c[0] as usize, b - 1);
        for _ in 0..6 { let m = (lo + hi + 1) >> 1; if c[m] as i32 >= w { hi = m; } else { lo = m; } }
        let mut q = if w - if lo == 0 { -1 } else { c[lo] as i32 } <= c[hi] as i32 - w { lo } else { hi };
        self.left -= bits(q);
        while self.left < 0 && q > 0 { self.left += bits(q); q -= 1; self.left -= bits(q); }
        if q == 0 { return; }
        let k = if q < 8 { q } else { (8 + (q & 7)) << ((q >> 3) - 1) };
        unturn(x, bb, k, self.spread, false);
        let mut y = [0i32; 176];
        nearest(x, k as i32, &mut y[..n]);
        self.pulses(&y[..n]);
    }
    /// The number of this way to put pulses into places
    fn pulses(&mut self, y: &[i32]) {
        let n = y.len();
        let (mut i, mut k) = ((y[n - 1] < 0) as u32, y[n - 1].unsigned_abs() as usize);
        for j in (0..n - 1).rev() { i = i.wrapping_add(self.ways.u(n - j, k)); k += y[j].unsigned_abs() as usize; if y[j] < 0 { i = i.wrapping_add(self.ways.u(n - j, k + 1)); } }
        self.ec.uint(i, self.ways.u(n, k).wrapping_add(self.ways.u(n, k + 1)));
    }
    fn band(&mut self, x: &mut [f32], b: i32, bb: usize, lm: i32) {
        let (n0, mut bb, mut tf) = (x.len(), bb, self.tf);
        let long = bb == 1;
        if n0 == 1 { return self.sign(x[0]); }
        let mut nb = n0 / bb;
        let again = tf.max(0) as usize;
        for k in 0..again { haar(x, n0 >> k, 1 << k); }
        bb >>= again;
        nb <<= again;
        while nb & 1 == 0 && tf < 0 { haar(x, nb, bb); bb <<= 1; nb >>= 1; tf += 1; }
        if bb > 1 { weave(x, nb >> again, bb << again, long, false); }
        self.partition(x, b, bb, lm);
    }
    fn stereo(&mut self, x: &mut [f32], y: &mut [f32], b: i32, bb: usize, lm: i32) {
        let n = x.len();
        if n == 1 { self.sign(x[0]); return self.sign(y[0]); }
        let mut b = b;
        let t = self.theta(x, y, &mut b, bb, lm, true);
        if n == 2 {
            let sb = if t.theta != 0 && t.theta != 16384 { 8 } else { 0 };
            self.left -= t.used + sb;
            let (p, q) = if t.theta > 8192 { (y, x) } else { (x, y) };
            if sb > 0 { self.ec.bits((p[0] * q[1] - p[1] * q[0] < 0.) as u32, 1); }
            return self.band(p, b - sb, bb, lm);
        }
        let mut mb = 0.max(b.min((b - t.delta) / 2));
        let mut sb = b - mb;
        self.left -= t.used;
        let was = self.left;
        if mb >= sb {
            self.band(x, mb, bb, lm);
            let r = mb - (was - self.left);
            if r > 24 && t.theta != 0 { sb += r - 24; }
            self.band(y, sb, bb, lm);
        } else {
            self.band(y, sb, bb, lm);
            let r = sb - (was - self.left);
            if r > 24 && t.theta != 16384 { mb += r - 24; }
            self.band(x, mb, bb, lm);
        }
    }
}
/// `k` pulses in the direction of `x`, as near as can be
fn nearest(x: &[f32], k: i32, y: &mut [i32]) {
    let n = x.len();
    let mut a = [0f32; 176];
    for (a, x) in a.iter_mut().zip(x) { *a = x.abs(); }
    let a = &mut a[..n];
    let (mut xy, mut yy, mut left) = (0f32, 0f32, k);
    let sum: f32 = a.iter().sum();
    if !(sum > 1e-15 && sum < 1e15) { a.fill(0.); a[0] = 1.; }
    if k > n as i32 / 2 { let r = (k as f32 + 0.8) / a.iter().sum::<f32>(); for (y, a) in y.iter_mut().zip(a.iter()) { *y = (r * a).floor() as i32; left -= *y; xy += a * *y as f32; yy += (*y * *y) as f32; } }
    if left > n as i32 + 3 { y[0] += left; left = 0; }
    for _ in 0..left {
        let (mut best, mut at) = ((-1f32, 1f32), 0);
        for j in 0..n { let (p, q) = (xy + a[j], yy + 1. + 2. * y[j] as f32); let p = p * p; if p * best.1 > best.0 * q { best = (p, q); at = j; } }
        xy += a[at]; yy += 1. + 2. * y[at] as f32; y[at] += 1;
    }
    for (y, x) in y.iter_mut().zip(x) { if *x < 0. { *y = -*y; } }
}

/// Samples of one or two channels in, packets out
pub struct Encoder {
    ch: usize, up: usize, size: usize, end: usize, thin: usize, bits: usize,
    x: Vec<f32>, ready: VecDeque<Vec<u8>>, /* moments that came, and those that have gone into packets, at 48000 a second */ came: u64, went: u64,
    /// what the filter before everything remembers, the end of the last frame, how loud the bands were as the decoder has them
    pre: [f32; 2], past: Vec<Vec<f32>>, old: [f32; 2 * NB], first: bool, coded: usize, spread: usize, mean: i32,
    win: Vec<f32>, long: Mdct, short: Mdct, ways: Ways,
}
impl Encoder {
    /// `rate`: 8000, 12000, 16000, 24000 or 48000
    pub fn new(rate: u32, ch: usize, bits: u32) -> Option<Encoder> {
        if !matches!(rate, 8000 | 12000 | 16000 | 24000 | 48000) || !(1..=2).contains(&ch) { return None; }
        let bits = bits.clamp(6000, 256_000 * ch as u32) as usize;
        // the fewer bits, the less of the high tones: they would only take from the rest
        let each = if ch == 2 { bits * 2 / 3 } else { bits };
        let end = [13, 17, 19, 21][match each { 0..=11_999 => 0, 12_000..=17_999 => 1, 18_000..=25_999 => 2, _ => 3 }.min(match rate { 8000 => 0, 12000 | 16000 => 1, 24000 => 2, _ => 3 })];
        const THIN: [usize; 21] = [1, 2, 3, 4, 5, 6, 7, 8, 16, 24, 36, 44, 50, 56, 62, 67, 72, 79, 88, 106, 134];
        let win = (0..OVER).map(|i| { let s = (std::f64::consts::FRAC_PI_2 * (i as f64 + 0.5) / OVER as f64).sin(); (std::f64::consts::FRAC_PI_2 * s * s).sin() as f32 }).collect();
        let mut e = Encoder { ch, up: 48000 / rate as usize, size: (bits / 400).clamp(10, 1275), end, thin: THIN.iter().filter(|t| **t <= bits / 1000).count(), bits, x: vec![], ready: VecDeque::new(), came: 0, went: 0, pre: [0.; 2], past: vec![], old: [0.; 2 * NB], first: true, coded: 0, spread: 2, mean: 256, win, long: Mdct::new(FRAME), short: Mdct::new(OVER), ways: Ways::new() };
        e.flush();
        Some(e)
    }
    pub fn flush(&mut self) { self.x.clear(); self.ready.clear(); (self.came, self.went, self.pre, self.old, self.first, self.coded) = (0, 0, [0.; 2], [-28.; 2 * NB], true, 0); self.past = vec![vec![0.; OVER]; self.ch]; }
    /// What a decoder has to know: "OpusHead"
    pub fn setup(&self) -> Vec<u8> { let mut h = b"OpusHead\x01".to_vec(); h.push(self.ch as u8); h.extend((LATE as u16).to_le_bytes()); h.extend((48000 / self.up as u32).to_le_bytes()); h.extend([0; 3]); h }
    /// Samples as they are heard, 32768 is full; `end`: what is left comes out as well, and so much silence that a decoder gives back all of it
    pub fn push(&mut self, s: impl Iterator<Item = f32>, end: bool) {
        let mut x = std::mem::take(&mut self.x);
        let (n, had) = (FRAME / self.up * self.ch, x.len());
        x.extend(s);
        self.came += ((x.len() - had) / self.ch * self.up) as u64;
        let mut at = 0;
        while x.len() - at >= n { let p = self.frame(&x[at..at + n]); self.ready.push_back(p); self.went += FRAME as u64; at += n; }
        x.drain(..at);
        if end { while self.went < self.came + LATE as u64 && self.came > 0 { x.resize(n, 0.); let p = self.frame(&x); self.ready.push_back(p); self.went += FRAME as u64; x.clear(); } }
        self.x = x;
    }
    pub fn waiting(&self) -> usize { self.ready.len() }
    pub fn next(&self) -> Option<&Vec<u8>> { self.ready.front() }
    pub fn pop(&mut self) -> Option<Vec<u8>> { self.ready.pop_front() }

    /// Does something begin in the middle of this? Then short blocks keep what is wrong with it from being heard before it begins.
    fn sudden(&self, x: &[Vec<f32>]) -> bool {
        x.iter().any(|x| {
            let (mut a, mut b) = (0f32, 0f32);
            let mut t: Vec<f32> = x.iter().map(|x| { let y = a + x; a = b + y - 2. * x; b = x - 0.5 * y; y }).collect();
            t[..12].fill(0.);
            let n = t.len() / 2;
            let (mut mean, mut m) = (0f32, 0f32);
            for i in 0..n { let e = t[2 * i] * t[2 * i] + t[2 * i + 1] * t[2 * i + 1]; mean += e; m += 0.0625 * (e - m); t[i] = m; }
            let (mut m, mut most) = (0f32, 0f32);
            for v in t[..n].iter_mut().rev() { m += 0.125 * (*v - m); *v = m; most = most.max(m); }
            let norm = n as f32 / (1e-15 + (mean * most * 0.5 * n as f32).sqrt());
            let mut sum = 0f32;
            for i in (12..n - 5).step_by(4) { let k = (64. * norm * (t[i] + 1e-15)).floor().clamp(0., 127.); sum += (384. / (k + 0.5)).min(255.); }
            64. * sum * 4. / (6 * (n - 17)) as f32 > 200.
        })
    }
    /// How far pulses are smeared over their neighbours: the more it sounds like a tone, the less
    fn spreads(&mut self, x: &[f32]) -> usize {
        let (mut sum, mut n) = (0, 0);
        for k in 0..self.ch { for i in 0..self.end {
            let b = &x[k * FRAME + (band(i) << LM)..k * FRAME + (band(i + 1) << LM)];
            if b.len() <= 8 { continue; }
            let mut t = [0; 3];
            for v in b { let e = v * v * b.len() as f32; for (t, l) in t.iter_mut().zip([0.25, 0.0625, 0.015625]) { *t += (e < l) as usize; } }
            sum += t.iter().filter(|t| 2 * **t >= b.len()).count() as i32; n += 1;
        } }
        if n == 0 { return 2; }
        self.mean = ((sum << 8) / n + self.mean) >> 1;
        let s = (3 * self.mean + ((3 - self.spread as i32) << 7) + 64 + 2) >> 2;
        self.spread = if s < 80 { 3 } else if s < 256 { 2 } else if s < 384 { 1 } else { 0 };
        self.spread
    }
    fn frame(&mut self, pcm: &[f32]) -> Vec<u8> {
        let (c, end, n) = (self.ch, self.end, FRAME);
        let first = (match end { 13 => 16u8, 17 => 20, 19 => 24, _ => 28 } + 3) << 3 | (c as u8 - 1) << 2;
        // with zeros in between: the tones above half of the rate, which come from them, are not written
        let mut t: Vec<Vec<f32>> = (0..c).map(|k| {
            let mut v = std::mem::take(&mut self.past[k]);
            for i in 0..n { let x = if i % self.up == 0 { pcm[i / self.up * c + k] } else { 0. }; v.push(x - self.pre[k]); self.pre[k] = 0.85000610 * x; }
            v
        }).collect();
        for k in 0..c { self.past[k] = t[k][n..].to_vec(); }
        let mut packet = vec![first];
        let silence = t.iter().all(|t| t.iter().all(|v| *v == 0.));
        if silence { let mut ec = Out::new(2); ec.logp(true, 15); self.old = [-28.; 2 * NB]; packet.extend(ec.done()); return packet; }
        let short = self.sudden(&t);
        let mut x = vec![0f32; n * c];
        for (k, t) in t.iter_mut().enumerate() {
            let o = &mut x[k * n..(k + 1) * n];
            if short { for b in 0..8 { self.short.forth(&t[b * OVER..], &mut o[b..], 8, &self.win); } } else { self.long.forth(t, o, 1, &self.win); }
            if self.up > 1 { for v in o.iter_mut() { *v *= self.up as f32; } o[n / self.up..].fill(0.); }
        }
        // how loud each band is, and its direction
        let (mut amp, mut log, mut diff) = ([0f32; 2 * NB], [0f32; 2 * NB], [0f32; 2 * NB]);
        for k in 0..c { for i in 0..end { let b = &mut x[k * n + (band(i) << LM)..k * n + (band(i + 1) << LM)]; let j = k * NB + i; amp[j] = (1e-27 + b.iter().map(|v| v * v).sum::<f32>()).sqrt(); log[j] = amp[j].log2() - MEANS[i]; unit(b); } }

        let size = self.size - 1;
        let mut ec = Out::new(size);
        let mut total = size as i32 * 8;
        ec.logp(false, 15);
        ec.logp(false, 1); // no filter for the pitch
        ec.logp(short, 3);
        let intra = std::mem::take(&mut self.first);
        ec.logp(intra, 3);
        let (coef, beta) = if intra { (0., 4915. / 32768.) } else { (16384. / 32768., 6554. / 32768.) };
        let prob = &E_PROB[(LM * 2 + intra as usize) * 42..];
        let mut prev = [0f32; 2];
        // roughly how loud; not much less at once than there are bits to say it
        let fall = 16f32.min(0.125 * size as f32);
        for i in 0..end { for k in 0..c {
            let j = k * NB + i;
            let old = self.old[j].max(-9.);
            let f = log[j] - coef * old - prev[k];
            let mut q = (0.5 + f).floor() as i32;
            let least = self.old[j].max(-28.) - fall;
            if q < 0 && log[j] < least { q = 0.min(q + (least - log[j]) as i32); }
            let left = total - ec.tell();
            let free = left - 3 * (c * (end - i)) as i32;
            if i > 0 && free < 30 { if free < 24 { q = q.min(1); } if free < 16 { q = q.max(-1); } }
            if left >= 15 { let p = 2 * i.min(20); q = ec.laplace(q, (prob[p] as u32) << 7, (prob[p + 1] as i32) << 6); }
            else if left >= 2 { q = q.clamp(-1, 1); ec.icdf((2 * q ^ -((q < 0) as i32)) as usize, &[2, 1, 0], 2); }
            else if left >= 1 { q = q.min(0).max(-1); ec.logp(q != 0, 1); } else { q = -1; }
            diff[j] = f - q as f32;
            self.old[j] = coef * old + prev[k] + q as f32;
            prev[k] += q as f32 - beta * q as f32;
        } }
        // in short blocks time counts, otherwise pitch
        let mut tf = [0i32; NB];
        {
            let (mut tell, mut p) = (ec.tell(), if short { 2 } else { 4 });
            let rsv = tell + p + 1 <= total;
            let budget = total - rsv as i32;
            let (mut cur, mut any) = (false, false);
            for t in tf.iter_mut().take(end) { if tell + p <= budget { ec.logp(short != cur, p as u32); tell = ec.tell(); cur = short; any |= cur; } *t = cur as i32; p = if short { 4 } else { 5 }; }
            let s = 4 * short as usize;
            if rsv && TF[LM][s + any as usize] != TF[LM][s + 2 + any as usize] { ec.logp(false, 1); }
            for t in tf.iter_mut().take(end) { *t = TF[LM][s + *t as usize]; }
        }
        let mut spread = 2;
        if ec.tell() + 4 <= total { if !short { spread = self.spreads(&x); } ec.icdf(spread, &SPREAD, 5); }
        let mut cap = [0i32; NB];
        for (i, v) in cap.iter_mut().enumerate() { *v = (CACHE_CAPS[NB * (2 * LM + c - 1) + i] as i32 + 64) * c as i32 * (((band(i + 1) - band(i)) << LM) as i32) >> 2; }
        total <<= 3;
        // no band gets more than the others
        for cap in cap.iter().take(end) { if ec.frac() + (6 << 3) < total && *cap > 0 { ec.logp(false, 6); } }
        let mut trim = 5;
        if ec.frac() + 48 <= total {
            // more for the low tones if they are the louder ones
            let mut tilt = 0f32;
            for k in 0..c { for i in 0..end - 1 { tilt += log[k * NB + i] * (2 + 2 * i as i32 - end as i32) as f32; } }
            tilt /= (c * (end - 1)) as f32;
            let base = match self.bits { 0..=63_999 => 4., b @ 64_000..=79_999 => 4. + (b - 64_000) as f32 / 16_000., _ => 5. };
            trim = (0.5 + base - ((tilt + 1.) / 6.).clamp(-2., 2.)).floor().clamp(0., 10.) as i32;
            ec.icdf(trim as usize, &TRIM, 7);
        }
        let mut bits = (size as i32 * 8 << 3) - ec.frac() - 1;
        let anti = if short && bits >= (LM as i32 + 2) << 3 { 8 } else { 0 };
        bits -= anti;
        let was = self.coded;
        let stop = |j: usize, b: i32| { let deep = if j + 1 > 17 { if j < was { 7 } else { 9 } } else { 0 }; j < 2 || b > (deep * (band(j + 1) - band(j)) as i32) << LM << 3 >> 4 };
        let sh = share(&mut ec, (&stop, self.thin), 0, end, &[0; NB], &cap, trim, bits, c, LM);
        self.coded = sh.coded;
        // finer
        for i in 0..end { if sh.fine[i] > 0 { for k in 0..c { let (j, f) = (k * NB + i, 1 << sh.fine[i]); let q = ((diff[j] + 0.5) * f as f32).floor().clamp(0., (f - 1) as f32); ec.bits(q as u32, sh.fine[i] as u32); let o = (q + 0.5) / f as f32 - 0.5; self.old[j] += o; diff[j] -= o; } } }
        // the directions
        let total = size as i32 * 64 - anti;
        let bb = if short { 8 } else { 1 };
        let mut balance = sh.balance;
        let (xs, ys) = x.split_at_mut(n);
        let mut b = Bands { ec: &mut ec, ways: &self.ways, i: 0, intensity: sh.intensity, spread, tf: 0, left: 0, loud: [0.; 2] };
        for i in 0..end {
            let (a, z) = (band(i) << LM, band(i + 1) << LM);
            let tell = b.ec.frac();
            if i > 0 { balance -= tell; }
            (b.i, b.tf, b.left, b.loud) = (i, tf[i], total - tell - 1, [amp[i], amp[NB + i]]);
            let k = if i < sh.coded { let cur = balance / 3.min(sh.coded - i) as i32; 0.max(16383.min((b.left + 1).min(sh.pulses[i] + cur))) } else { 0 };
            if c == 2 { b.stereo(&mut xs[a..z], &mut ys[a..z], k, bb, LM as i32); } else { b.band(&mut xs[a..z], k, bb, LM as i32); }
            balance += sh.pulses[i] + tell;
        }
        if anti > 0 { ec.bits(1, 1); }
        let mut left = size as i32 * 8 - ec.tell();
        for p in [true, false] { for i in 0..end { if left < c as i32 { break; } if sh.fine[i] >= 8 || sh.prio[i] == p { continue; } for k in 0..c { let j = k * NB + i; let q = (diff[j] >= 0.) as u32; ec.bits(q, 1); let o = (q as f32 - 0.5) / (2 << sh.fine[i]) as f32; self.old[j] += o; diff[j] -= o; left -= 1; } } }
        for k in 0..2 { for i in end..NB { self.old[k * NB + i] = 0.; } }
        packet.extend(ec.done());
        packet
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::*;
    fn sound(rate: usize, ch: usize, ms: usize, f: impl Fn(f64, usize) -> f64) -> Vec<f32> { (0..rate * ms / 1000 * ch).map(|i| (f((i / ch) as f64 / rate as f64, i % ch) * 32768.) as f32).collect() }
    fn coded(x: &[f32], rate: u32, ch: usize, bits: u32) -> (Vec<Vec<u8>>, Vec<u8>) {
        let mut e = Encoder::new(rate, ch, bits).unwrap();
        for p in x.chunks(777 * ch) { e.push(p.iter().copied(), false); }
        e.push(std::iter::empty(), true);
        let mut l = vec![]; while let Some(p) = e.pop() { l.push(p); } (l, e.setup())
    }
    /// What our decoder makes of it, without what lies before the beginning
    fn decoded(l: &[Vec<u8>], ch: usize) -> Vec<f32> {
        let mut s = Stream::new(ch); let mut o = vec![];
        for p in l { assert_eq!(length(p), 960); assert!(s.packet(p, false, &mut o).is_some()); }
        o.drain(..LATE * ch); o.iter().map(|v| v * 32768.).collect()
    }
    /// How much louder than what is wrong with it, in dB
    fn clean(x: &[f32], y: &[f32]) -> f64 { let (mut s, mut e) = (0., 1e-9); for (x, y) in x.iter().zip(y) { s += (*x as f64).powi(2); e += (*x as f64 - *y as f64).powi(2); } 10. * (s / e).log10() }
    #[test]
    fn there_and_back() {
        // the transform alone gives back what went in
        let win: Vec<f32> = (0..OVER).map(|i| { let s = (std::f64::consts::FRAC_PI_2 * (i as f64 + 0.5) / OVER as f64).sin(); (std::f64::consts::FRAC_PI_2 * s * s).sin() as f32 }).collect();
        for n in [120usize, 960] {
            let x: Vec<f32> = (0..n * 4 + OVER).map(|i| ((i * i * 7919 % 2003) as f32) - 1000.).collect();
            let (mut m, mut y, mut f) = (Mdct::new(n), vec![0f32; n * 5 + OVER], vec![0f32; n]);
            for k in 0..4 { m.forth(&x[k * n..], &mut f, 1, &win); m.back(&f, 1, &mut y[k * n..], &win); }
            for i in OVER..n * 3 { assert!((x[i] - y[i]).abs() < 0.05, "{n}: {i}: {} {}", x[i], y[i]); }
        }
    }
    #[test]
    fn tones_and_voices_come_back() {
        let tone = |t: f64, k: usize| 0.3 * (t * [440., 660.][k] * std::f64::consts::TAU).sin() + 0.1 * (t * 1700. * std::f64::consts::TAU).sin();
        for (rate, ch, bits, want) in [(48000, 1, 64000, 25.), (48000, 2, 128000, 21.5), (16000, 1, 32000, 19.), (8000, 1, 24000, 20.), (24000, 2, 64000, 15.), (12000, 1, 24000, 16.5), (48000, 1, 510000, 45.), (48000, 2, 510000, 43.)] {
            let x = sound(rate, ch, 700, tone);
            let (l, _) = coded(&x, rate as u32, ch, bits);
            let y = decoded(&l, ch);
            let up = 48000 / rate;
            assert!(y.len() / ch >= x.len() / ch * up);
            let z = sound(48000, ch, 700, tone);
            let d = clean(&z[4800 * ch..28800 * ch], &y[4800 * ch..28800 * ch]);
            assert!(d > want, "{rate} Hz, {ch} channels, {bits} bits: {d} dB");
        }
    }
    #[test]
    fn a_knock_and_silence() {
        // something short after silence: hardly anything of it before it comes
        let x = sound(48000, 1, 400, |t, _| if t < 0.21 { 0. } else { 0.8 * (-(t - 0.21) * 90.).exp() * (t * 3000. * std::f64::consts::TAU).sin() });
        let (l, _) = coded(&x, 48000, 1, 64000);
        assert!(l[3].len() == 3, "{}", l[3].len());
        let y = decoded(&l, 1);
        let loud = |a: usize, b: usize| y[a..b].iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!(loud(10080, 10400) > 15000., "{}", loud(10080, 10400)); assert!(loud(0, 9700) < 700., "{}", loud(0, 9700)); assert!(clean(&x, &y) > 9., "{}", clean(&x, &y));
    }    #[test]
    fn whatever_comes() {
        // noise, clicks, silence, much too loud and next to nothing: the decoder follows every packet, and the more bits the nearer it comes
        let mut seed = 1u32;
        let mut any = move || { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); (seed >> 8) as f32 / 8388608. - 1. };
        for ch in [1, 2] { for rate in [8000, 16000, 48000] {
            let x: Vec<f32> = (0..rate / 5 * 6 * ch).map(|i| any() * [8000., 0., 32000., 90000., 0.01, 300.][i / ch * 5 / rate]).collect();
            for bits in [500, 9000, 17000, 40000, 96000, 512000] {
                let (l, _) = coded(&x, rate as u32, ch, bits);
                assert!(l.iter().all(|p| p.len() <= (bits.max(6000) as usize / 400).max(10)));
                let y = decoded(&l, ch);
                assert!(y.iter().all(|v| v.is_finite()));
                let loud = |v: &[f32]| (v.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / v.len() as f64).sqrt();
                if rate == 48000 && bits >= 40000 { let n = 9600 * ch; let (a, b) = (loud(&x[n / 4..n]), loud(&y[n / 4..n])); assert!(b > a * 0.4 && b < a * 1.2, "{ch} {bits}: {a} {b}"); if bits == 512000 {
                    // (once more, now that nothing above 20000 Hz is in it, which Opus never has)
                    let z = decoded(&coded(&y, 48000, ch, bits).0, ch); let d = clean(&y[..n], &z[..n]); assert!(d > if ch == 1 { 35. } else { 32. }, "{ch}: {d}");
                } }
            }
        } }
    }
}
