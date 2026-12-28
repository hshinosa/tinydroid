//! The upper half of the spectrum in HE-AAC (ISO/IEC 14496-3, 4.6.18), after aacsbr of FFmpeg (LGPL-2.1+): the lower half is cut into 32 bands, copied upwards band by band, and made as loud, as noisy and as tonal there as the stream says in
//! a few bytes. Time goes in slots of 64 samples, 32 of them in a packet; the stream counts in pairs of slots.
use super::codes::*;
use super::ps::Ps;
use super::sbrtab::*;
use super::vorbis::Mdct;
use std::sync::OnceLock;

/// A band at one moment
pub type C = [f32; 2];
/// The bands of a packet, and what already belongs to the next one
pub type Field = [[C; 64]; 38];
const SLOTS: usize = 32;
/// So many slots before a packet are looked at once more.
const PAST: usize = 8;
/// What is decoded is two slots older than what came in.
const LATE: usize = 2;
struct Tables { /* loudness: by steps, and between two channels; the first of each pair is against the time before, the other one against the band below */ env: [[Codes; 2]; 4], noise: [Codes; 2], win: [f32; 640], mdct: [Mdct; 2], turn: [C; 32], lean: [C; 32] }
fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    let two = |t: &[u32], f: &[u32]| [Codes::new(t), Codes::new(f)];
    T.get_or_init(|| Tables {
        env: [two(&ENV_T, &ENV_F), two(&ENV3_T, &ENV3_F), two(&ENV_BT, &ENV_BF), two(&ENV3_BT, &ENV3_BF)], noise: two(&NOISE_T, &NOISE_BT),
        // the same backwards, but for two samples
        win: std::array::from_fn(|i| WINDOW[if i > 320 { 640 - i } else { i }] * if i == 384 || i == 512 { -1. } else { 1. }), mdct: [Mdct::new(32), Mdct::new(64)],
        turn: std::array::from_fn(|k| { let a = -3. * std::f64::consts::PI / 128. * (k as f64 + 0.5); [2. * a.cos() as f32, 2. * a.sin() as f32] }),
        lean: std::array::from_fn(|k| { let a = std::f64::consts::PI / 128. * (k as f64 + 0.5); [a.cos() as f32, a.sin() as f32] }),
    })
}

/// What a header says about the bands. All of them begin anew when it changes.
#[derive(Clone, Copy, PartialEq, Default)]
struct Plan { start: u32, stop: u32, cross: usize, scale: u32, alter: bool, noise: u32 }
/// Where the bands begin that have a loudness of their own (`f[1]`; `f[0]`: two of them each), the noise, and the limits
#[derive(Default)]
struct Bands { f: [Vec<usize>; 2], noise: Vec<usize>, limit: Vec<usize>, /* lowest band of all, first one that is made here, how many of these */ k0: usize, kx: usize, m: usize, /* from where how many are copied */ patches: Vec<(usize, usize)>, master: Vec<usize> }

/// One channel
struct Chan {
    /// samples that the first filter still needs, and its bands
    x: Vec<f32>, w: Vec<[C; 32]>,
    kind: u32, coarse: bool, /* parts of the packet with a loudness each: how many, where they begin, whether all bands count */ n: usize, t: [usize; 6], fine: [bool; 6], nq: usize, tq: [usize; 3], /* one that begins suddenly, in this packet and the last one */ sudden: [Option<usize>; 2],
    dt: [bool; 5], dtq: [bool; 2], tone: [[u32; 5]; 2],
    /// as it stands in the stream; the first is the last one of the packet before
    env: [[i32; 48]; 6], hiss: [[i32; 5]; 3], e: [[f32; 48]; 6], q: [[f32; 5]; 3],
    sines: Option<u64>, /* where a sine was at the end of the last packet */ had: [bool; 48],
    white: [f32; 5], y: Vec<[C; 64]>, /* gain and noise of the last four slots */ g: Vec<[f32; 48]>, h: Vec<[f32; 48]>, seed: usize, phase: usize, /* where the last packet ended */ end: usize,
}
impl Chan {
    fn new() -> Chan {
        Chan { x: vec![0.; 288 + 1024], w: vec![[[0.; 2]; 32]; PAST + SLOTS], kind: 0, coarse: false, n: 0, t: [0; 6], fine: [false; 6], nq: 0, tq: [0; 3], sudden: [None; 2], dt: [false; 5], dtq: [false; 2], tone: [[0; 5]; 2], env: [[0; 48]; 6], hiss: [[0; 5]; 3], e: [[0.; 48]; 6], q: [[0.; 5]; 3],
            sines: None, had: [false; 48], white: [0.; 5], y: vec![[[0.; 2]; 64]; 38], g: vec![[0.; 48]; 4 + 38], h: vec![[0.; 48]; 4 + 38], seed: 0, phase: 0, end: 0 }
    }
}
/// Room for what the last filter writes, and where in it that is: it goes down, and begins at the top again now and then
struct End { v: Vec<f32>, at: usize }
const V: usize = 1280 + 128 * 16;
fn ends() -> [End; 2] { std::array::from_fn(|_| End { v: vec![0.; V], at: 0 }) }
pub struct Sbr {
    rate: u32, /* one channel for each two samples: no more than came in */ half: bool, c: Vec<Chan>, ends: [End; 2],
    /// a header has been there, and nothing was wrong since; there is something for this packet; nothing can be told by the time before
    on: bool, pub fresh: bool, stale: bool, new: bool,
    coarse: bool, plan: Option<Plan>, b: Bands, /* lowest band and number of the last packet */ old: (usize, usize), limits: (usize, usize), mean: bool, smooth: bool, coupled: bool,
    low: Vec<[C; 32]>, high: Vec<[C; 64]>, field: Box<[Field; 2]>, ps: Option<Box<Ps>>,
}
impl Sbr {
    /// `rate`: of what comes out, if it is not `half`
    pub fn new(rate: u32, half: bool, ch: usize) -> Box<Sbr> {
        Box::new(Sbr { rate, half, c: (0..ch).map(|_| Chan::new()).collect(), ends: ends(), on: false, fresh: false, stale: false, new: false, coarse: false, plan: None, b: Bands { kx: 32, ..Default::default() }, old: (32, 0), limits: (2, 2), mean: true, smooth: false, coupled: false,
            low: vec![[[0.; 2]; 32]; PAST + SLOTS], high: vec![[[0.; 2]; 64]; PAST + SLOTS], field: vec![[[[0.; 2]; 64]; 38]; 2].try_into().unwrap(), ps: None })
    }
    /// Something else comes next. What the header said still holds.
    pub fn reset(&mut self) { for c in &mut self.c { *c = Chan::new(); } self.ends = ends(); if let Some(p) = &mut self.ps { p.reset(); } self.stale = true; }
    /// Was there stereo that is made from one channel?
    pub fn stereo(&self) -> bool { self.ps.as_ref().is_some_and(|p| p.on) }
    fn off(&mut self) { self.on = false; self.plan = None; (self.b.kx, self.b.m) = (32, 0); for c in &mut self.c { c.sudden[0] = None; } }

    // ---- what the stream says ----
    pub fn read(&mut self, b: &mut Bits, end: usize, sum: bool, ps: bool) {
        if sum { b.get(10); }
        self.new = false;
        if b.bit() { self.header(b); }
        if !self.on { return; }
        self.fresh = true;
        if self.data(b, end, ps).is_none() || b.pos > end { self.off(); self.fresh = false; }
    }
    fn header(&mut self, b: &mut Bits) {
        self.coarse = b.bit();
        let mut p = Plan { start: b.get(4), stop: b.get(4), cross: b.get(3) as usize, scale: 2, alter: true, noise: 2 };
        b.get(2);
        let (one, two) = (b.bit(), b.bit());
        if one { p.scale = b.get(2); p.alter = b.bit(); p.noise = b.get(2); }
        let was = self.limits.0;
        (self.limits, self.mean, self.smooth) = ((2, 2), true, false);
        if two { self.limits = (b.get(2) as usize, b.get(2) as usize); self.mean = b.bit(); self.smooth = !b.bit(); }
        self.on = true;
        if self.plan != Some(p) {
            self.plan = Some(p);
            self.new = true;
            match Bands::new(&p, self.rate) { Some(mut b) => { b.limits(self.limits.0); self.b = b; } None => self.off() }
        } else if was != self.limits.0 { self.b.limits(self.limits.0); }
    }
    fn data(&mut self, b: &mut Bits, end: usize, ps: bool) -> Option<()> {
        let two = self.c.len() == 2;
        if b.bit() { b.get(if two { 8 } else { 4 }); }
        self.coupled = two && b.bit();
        let (coarse, bands, coupled) = (self.coarse, &self.b, self.coupled);
        let nq = bands.noise.len() - 1;
        let (l, r) = self.c.split_at_mut(1);
        let l = &mut l[0];
        l.grid(b, coarse)?;
        match r.first_mut() {
            None => { l.steps(b); l.tones(b, nq); l.loud(b, bands, false)?; l.noisy(b, nq, false)?; }
            Some(r) if coupled => {
                r.like(l);
                l.steps(b); r.steps(b);
                l.tones(b, nq);
                r.tone = [l.tone[0], r.tone[0]];
                l.loud(b, bands, false)?; l.noisy(b, nq, false)?; r.loud(b, bands, true)?; r.noisy(b, nq, true)?;
            }
            Some(r) => { r.grid(b, coarse)?; l.steps(b); r.steps(b); l.tones(b, nq); r.tones(b, nq); l.loud(b, bands, false)?; r.loud(b, bands, false)?; l.noisy(b, nq, false)?; r.noisy(b, nq, false)?; }
        }
        let n = bands.f[1].len() - 1;
        for c in &mut self.c { c.sines = if b.bit() { Some((0..n).fold(0, |s, i| s | (b.get(1) as u64) << i)) } else { None }; }
        // after a jump what is told by the time before means nothing: it stays dull until something else comes
        if self.stale && self.c.iter().any(|c| c.dt[0] || c.dtq[0]) { self.fresh = false; } else { self.stale = false; }
        if b.bit() {
            let mut n = b.get(4) as usize;
            if n == 15 { n += b.get(8) as usize; }
            let last = b.pos + n * 8;
            if last > end + 7 { return None; }
            while b.pos + 7 < last {
                // stereo is the only one that there is
                if b.get(2) != 2 || !ps || two { break; }
                if !self.ps.get_or_insert_with(Ps::new).read(b, last) { break; }
            }
            b.pos = last;
        }
        Some(())
    }

    // ---- sound ----
    /// 1024 samples become 2048, or two times as many out of one channel (`two`)
    pub fn apply(&mut self, l: &mut [f32], r: Option<&mut [f32]>, two: bool, t: &mut Vec<C2>) {
        if self.on && !std::mem::take(&mut self.fresh) && !self.stale { self.off(); }
        let on = self.on && !self.stale;
        if on { self.values(); }
        let mut io = [Some(l), r];
        let (kx, m) = if on { (self.b.kx, self.b.m) } else { (32, 0) };
        for i in 0..self.c.len() {
            let (c, field) = (&mut self.c[i], &mut self.field[i]);
            let Some(x) = &io[i] else { continue };
            c.x.copy_within(1024.., 0);
            c.x[288..].copy_from_slice(&x[..1024]);
            c.w.copy_within(SLOTS.., 0);
            for s in 0..SLOTS { apart(&c.x[s * 32..][..320], &mut c.w[PAST + s], t); }
            for (s, w) in c.w.iter().enumerate() { let k = if s < PAST { self.old.0 } else { kx }; self.low[s] = *w; self.low[s][k..].fill([0.; 2]); }
            let past = (2 * c.end).saturating_sub(SLOTS);
            let (kold, mold) = self.old;
            // the end of the last packet reaches into this one
            for s in 0..38 { field[s] = [[0.; 2]; 64]; let k = if s < past { kold } else { kx }; field[s][..k].copy_from_slice(&self.low[s + LATE][..k]); }
            for s in 0..past { field[s][kold..kold + mold].copy_from_slice(&c.y[s + SLOTS][kold..kold + mold]); }
            if on {
                copy(&self.b, c, &self.low, &mut self.high);
                c.adjust(&self.b, &mut self.high, self.limits.1, self.mean, self.smooth, self.new);
                for s in past..SLOTS { field[s][kx..kx + m].copy_from_slice(&c.y[s][kx..kx + m]); }
                c.end = c.t[c.n];
            } else { c.end = 0; }
        }
        self.old = (kx, m);
        let [a, b] = &mut *self.field;
        if two {
            match &mut self.ps { Some(p) if p.on => p.apply(a, b, kx + m), _ => *b = *a }
        }
        for ((e, o), f) in self.ends.iter_mut().zip(&mut io).zip([a, b]) { if let Some(o) = o { together(e, f, o, self.half, t); } }
    }
    /// From steps to loudness, and from two that belong together to two channels
    fn values(&mut self) {
        let two = |c: bool, v: i32| if c { 2f32.powi(v) } else { 2f32.powf(v as f32 / 2.) };
        let (l, r) = self.c.split_at_mut(1);
        let l = &mut l[0];
        if self.coupled {
            let r = &mut r[0];
            let c = l.coarse;
            for e in 1..=l.n { for k in 0..self.b.f[l.fine[e] as usize].len() - 1 { let (a, p) = (two(c, l.env[e][k]) * 128., two(c, if c { 12 } else { 24 } - r.env[e][k])); l.e[e][k] = a / (1. + p); r.e[e][k] = l.e[e][k] * p; } }
            for e in 1..=l.nq { for k in 0..self.b.noise.len() - 1 { let (a, p) = (2f32.powi(7 - l.hiss[e][k]), 2f32.powi(12 - r.hiss[e][k])); l.q[e][k] = a / (1. + p); r.q[e][k] = l.q[e][k] * p; } }
            return;
        }
        for c in std::iter::once(l).chain(r.iter_mut().filter(|c| c.n > 0)) {
            for e in 1..=c.n { for k in 0..self.b.f[c.fine[e] as usize].len() - 1 { c.e[e][k] = two(c.coarse, c.env[e][k]) * 64.; } }
            for e in 1..=c.nq { for k in 0..self.b.noise.len() - 1 { c.q[e][k] = 2f32.powi(6 - c.hiss[e][k]); } }
        }
    }
}
type C2 = (f32, f32);
impl Bands {
    fn new(p: &Plan, rate: u32) -> Option<Bands> {
        let near = |v: f32| v.round_ties_even() as usize;
        // widths that grow evenly from one end to the other
        let widths = |from: usize, to: usize, n: usize| -> Vec<usize> { let (r, mut was) = ((to as f32 / from as f32).powf(1. / n as f32), from); let mut a = from as f32; let mut v: Vec<usize> = (1..n).map(|_| { a *= r; let k = near(a); let d = k - was; was = k; d }).collect(); v.push(to - was); v };
        let low = match rate { 0..=16000 => 0, 16001..=22050 => 1, 22051..=24000 => 2, 24001..=32000 => 3, 32001..=64000 => 4, 64001..=192000 => 5, _ => return None };
        let hz = if rate < 32000 { 3000 } else if rate < 64000 { 4000 } else { 5000 };
        let k0 = (((hz << 7) + rate / 2) / rate) as i32 + START[low][p.start as usize] as i32;
        if k0 <= 0 { return None; }
        let k0 = k0 as usize;
        let k2 = match p.stop { 14 => 2 * k0, 15 => 3 * k0, n => { let s = (((hz << 8) + rate / 2) / rate) as usize; let mut w = widths(s, 64, 13); w.sort(); s + w[..n as usize].iter().sum::<usize>() } }.min(64);
        if k2 <= k0 || k2 - k0 > if rate <= 32000 { 48 } else if rate <= 44100 { 35 } else { 32 } { return None; }
        let mut master = vec![k0];
        if p.scale == 0 {
            let d = 1 + p.alter as usize;
            let n = (k2 - k0 + (d & 2)) >> d << 1;
            let mut w = vec![d; n];
            let left = k2 as i32 - k0 as i32 - (n * d) as i32;
            if n == 0 { return None; }
            if left < 0 { w[0] -= 1; if left < -1 { w[1] -= 1; } } else if left > 0 { w[n - 1] += 1; }
            for w in w { master.push(master[master.len() - 1] + w); }
        } else {
            let half = (7 - p.scale) as f32;
            let count = |a: usize, b: usize, f: f32| near(half * f * (b as f32 / a as f32).log2()) * 2;
            let k1 = if 49 * k2 > 110 * k0 { 2 * k0 } else { k2 };
            let n = count(k0, k1, 1.);
            if n == 0 { return None; }
            let mut w = widths(k0, k1, n);
            w.sort();
            if k1 < k2 {
                let n1 = count(k1, k2, if p.alter { 1. / 1.3 } else { 1. });
                if n1 == 0 { return None; }
                let mut v = widths(k1, k2, n1);
                v.sort();
                if v[0] < w[n - 1] { let d = (w[n - 1] - v[0]).min((v[n1 - 1] - v[0]) / 2); v[0] += d; v[n1 - 1] -= d; v.sort(); }
                w.extend(v);
            }
            if w.contains(&0) { return None; }
            for w in w { master.push(master[master.len() - 1] + w); }
        }
        if p.cross + 1 >= master.len() { return None; }
        let fine = master[p.cross..].to_vec();
        let n = fine.len() - 1;
        let half: Vec<usize> = (0..=n.div_ceil(2)).map(|k| if k == 0 { fine[0] } else { fine[2 * k - (n & 1)] }).collect();
        let (kx, end) = (fine[0], fine[n]);
        if kx > 32 || end > 64 { return None; }
        let nq = near(p.noise as f32 * (k2 as f32 / kx as f32).log2()).max(1);
        if nq > 5 || nq > half.len() - 1 { return None; }
        let (mut noise, mut at) = (vec![kx], 0);
        for k in 0..nq { at += (half.len() - 1 - at) / (nq - k); noise.push(half[at]); }
        let mut b = Bands { f: [half, fine], noise, limit: vec![], k0, kx, m: end - kx, patches: vec![], master };
        b.sources(rate)?;
        Some(b)
    }
    /// From where the bands are copied: pieces as large as possible, each from an even distance
    fn sources(&mut self, rate: u32) -> Option<()> {
        let (k0, kx, m, f) = (self.k0, self.kx, self.m, &self.master);
        let all = f.len() - 1;
        let goal = (((1000 << 11) + rate / 2) / rate) as usize;
        let mut k = if goal < kx + m { f.iter().position(|v| *v >= goal)? } else { all };
        let (mut msb, mut usb, mut last) = (k0, kx, None);
        loop {
            if last == Some((k, msb)) { return None; }
            last = Some((k, msb));
            let mut i = k;
            let (sb, odd) = loop { let sb = f[i]; let odd = (sb + k0) & 1; if sb + odd <= k0 - 1 + msb || i == 0 { break (sb, odd); } i -= 1; };
            if self.patches.len() > 5 { return None; }
            let n = sb.saturating_sub(usb);
            if n > 0 { self.patches.push(((k0 - odd).checked_sub(n)?, n)); usb = sb; msb = sb; } else { msb = kx; }
            if f[k] < sb + 3 { k = all; }
            if sb == kx + m { break; }
        }
        if self.patches.len() > 1 && self.patches[self.patches.len() - 1].1 < 3 { self.patches.pop(); }
        Some(())
    }
    /// Groups of bands that no band of may become much louder than the others: so many in an octave
    fn limits(&mut self, n: usize) {
        let f = &self.f[0];
        if n == 0 { self.limit = vec![f[0], f[f.len() - 1]]; return; }
        let far = [0f32, 1.327_151_7, 1.185_092_8, 1.119_871_6][n];
        let mut edges = vec![self.kx];
        for p in &self.patches { edges.push(edges[edges.len() - 1] + p.1); }
        let mut v = f.clone();
        if edges.len() > 2 { v.extend(&edges[1..edges.len() - 1]); }
        v.sort();
        let mut o = vec![v[0]];
        for x in &v[1..] {
            let l = o.len() - 1;
            if *x as f32 >= o[l] as f32 * far { o.push(*x); } else if *x == o[l] || !edges.contains(x) { } else if !edges.contains(&o[l]) { o[l] = *x; } else { o.push(*x); }
        }
        self.limit = o;
    }
}
impl Chan {
    /// How the packet is cut into parts
    fn grid(&mut self, b: &mut Bits, coarse: bool) -> Option<()> {
        let old = self.n;
        self.fine[0] = self.fine[old];
        self.coarse = coarse;
        let (mut end, mut point) = (16, 0);
        self.kind = b.get(2);
        let bits = |n: usize| [0, 1, 2, 2, 3, 3][n];
        if self.kind == 0 {
            let n = 1 << b.get(2);
            if n > 4 { return None; }
            if n == 1 { self.coarse = false; }
            let d = (16 + (n >> 1)) / n;
            for i in 0..n { self.t[i] = i * d; }
            self.t[n] = 16;
            let f = b.bit();
            self.fine[1..=n].fill(f);
            self.n = n;
        } else {
            // the first and the last one may lie anywhere near the ends, and the others are told from there
            let begin = if self.kind >= 2 { b.get(2) as usize } else { 0 };
            if self.kind & 1 != 0 { end += b.get(2) as usize; }
            let lead = if self.kind >= 2 { b.get(2) as usize } else { 0 };
            let trail = if self.kind & 1 != 0 { b.get(2) as usize } else { 0 };
            let n = lead + trail + 1;
            if n > 5 { return None; }
            self.t[0] = begin;
            self.t[n] = end;
            for i in 0..lead { self.t[i + 1] = self.t[i] + 2 * b.get(2) as usize + 2; }
            for i in 0..trail { self.t[n - 1 - i] = self.t[n - i].checked_sub(2 * b.get(2) as usize + 2)?; }
            point = b.get(bits(n)) as usize;
            if self.kind == 1 { for i in (1..=n).rev() { self.fine[i] = b.bit(); } } else { for i in 1..=n { self.fine[i] = b.bit(); } }
            self.n = n;
        }
        let n = self.n;
        if point > n + 1 || (1..=n).any(|i| self.t[i - 1] >= self.t[i]) { return None; }
        self.nq = 1 + (n > 1) as usize;
        self.tq = [self.t[0], self.t[n], self.t[n]];
        if n > 1 { self.tq[1] = self.t[match (self.kind, point) { (0, _) => n / 2, (1 | 3, p) => n - p.saturating_sub(1).max(1), (_, 0) => 1, (_, 1) => n - 1, (_, p) => p - 1 }]; }
        self.sudden[1] = if self.sudden[0] == Some(old) && old > 0 { Some(0) } else { None };
        self.sudden[0] = match (self.kind, point) { (1 | 3, p) if p > 0 => Some(n + 1 - p), (2, p) if p > 1 => Some(p - 1), _ => None };
        Some(())
    }
    /// The same parts as the other channel
    fn like(&mut self, o: &Chan) {
        let old = self.n;
        self.fine[0] = self.fine[old];
        self.fine[1..].copy_from_slice(&o.fine[1..]);
        self.sudden = [o.sudden[0], if self.sudden[0] == Some(old) && old > 0 { Some(0) } else { None }];
        (self.t, self.tq, self.n, self.nq, self.coarse, self.kind) = (o.t, o.tq, o.n, o.nq, o.coarse, o.kind);
    }
    fn steps(&mut self, b: &mut Bits) { for d in &mut self.dt[..self.n] { *d = b.bit(); } for d in &mut self.dtq[..self.nq] { *d = b.bit(); } }
    /// How much of the tones is to be taken out of what is copied
    fn tones(&mut self, b: &mut Bits, n: usize) { self.tone[1] = self.tone[0]; for t in &mut self.tone[0][..n] { *t = b.get(2); } }
    fn loud(&mut self, b: &mut Bits, bands: &Bands, lean: bool) -> Option<()> {
        let c = &tables().env[2 * lean as usize + self.coarse as usize];
        let (mid, by) = (if lean { if self.coarse { 12 } else { 24 } } else if self.coarse { 31 } else { 60 }, 1 + lean as i32);
        let odd = (bands.f[1].len() - 1) & 1;
        for i in 0..self.n {
            let (was, now) = (self.fine[i], self.fine[i + 1]);
            let n = bands.f[now as usize].len() - 1;
            let mut v = 0;
            for j in 0..n {
                v = if self.dt[i] { self.env[i][if was == now { j } else if now { (j + odd) / 2 } else if j > 0 { 2 * j - odd } else { 0 }] + by * (c[0].get(b) as i32 - mid) }
                    else if j == 0 { by * b.get(7 - lean as u32 - self.coarse as u32) as i32 } else { v + by * (c[1].get(b) as i32 - mid) };
                if !(0..128).contains(&v) { return None; }
                self.env[i + 1][j] = v;
            }
        }
        self.env[0] = self.env[self.n];
        Some(())
    }
    fn noisy(&mut self, b: &mut Bits, n: usize, lean: bool) -> Option<()> {
        let t = tables();
        let (mid, by) = (if lean { 12 } else { 31 }, 1 + lean as i32);
        for i in 0..self.nq {
            let mut v = 0;
            for j in 0..n {
                v = if self.dtq[i] { self.hiss[i][j] + by * (t.noise[lean as usize].get(b) as i32 - mid) } else if j == 0 { by * b.get(5) as i32 } else { v + by * (t.env[1 + 2 * lean as usize][1].get(b) as i32 - mid) };
                if !(0..31).contains(&v) { return None; }
                self.hiss[i + 1][j] = v;
            }
        }
        self.hiss[0] = self.hiss[self.nq];
        Some(())
    }
    /// Makes the copied bands as loud as they have to be, with noise and tones of their own.
    fn adjust(&mut self, b: &Bands, high: &mut [[C; 64]], most: usize, mean: bool, smooth: bool, new: bool) {
        let (kx, m, n) = (b.kx, b.m, self.n);
        let (mut gain, mut noise, mut tone) = ([[0f32; 48]; 5], [[0f32; 48]; 5], [[0f32; 48]; 5]);
        let hit = |e: usize, s: &[Option<usize>; 2]| s[0] == Some(e) || s[1] == Some(e);
        let mut had = [false; 48];
        for e in 0..n {
            let f = &b.f[self.fine[e + 1] as usize];
            let (mut want, mut hiss, mut there, mut sine, mut now) = ([0f32; 48], [0f32; 48], [false; 48], [false; 48], [0f32; 48]);
            let q = if self.nq > 1 && self.t[e] >= self.tq[1] { 2 } else { 1 };
            for (w, q) in b.noise.windows(2).zip(&self.q[q]) { hiss[w[0] - kx..w[1] - kx].fill(*q); }
            if let Some(s) = self.sines { for (i, w) in b.f[1].windows(2).enumerate() { let k = (w[0] + w[1]) / 2 - kx; sine[k] = s >> i & 1 != 0 && (self.sudden[0].is_none_or(|s| e >= s) || self.had[k]); } }
            let (from, to) = (2 * self.t[e] + LATE, 2 * self.t[e + 1] + LATE);
            for s in &high[from..to] { for (o, v) in now[..m].iter_mut().zip(&s[kx..]) { *o += v[0] * v[0] + v[1] * v[1]; } }
            for v in &mut now { *v /= (to - from) as f32; }
            for (w, l) in f.windows(2).zip(&self.e[e + 1]) {
                let r = w[0] - kx..w[1] - kx;
                want[r.clone()].fill(*l);
                if sine[r.clone()].contains(&true) { there[r.clone()].fill(true); }
                if !mean { let a = now[r.clone()].iter().sum::<f32>() / r.len() as f32; now[r].fill(a); }
            }
            had = sine;
            let calm = !hit(e, &self.sudden);
            for w in b.limit.windows(2) {
                let r = w[0] - kx..w[1] - kx;
                let (g, h, t) = (&mut gain[e], &mut noise[e], &mut tone[e]);
                for i in r.clone() {
                    let a = want[i] / (1. + hiss[i]);
                    h[i] = (a * hiss[i]).sqrt();
                    t[i] = if sine[i] { a.sqrt() } else { 0. };
                    g[i] = if there[i] { a * hiss[i] / (1. + now[i]) } else { want[i] / ((1. + now[i]) * (1. + if calm { hiss[i] } else { 0. })) }.sqrt() + f32::MIN_POSITIVE;
                }
                const E: f32 = f32::EPSILON;
                let all: f32 = want[r.clone()].iter().sum();
                let top = ([0.70795, 1., 1.41254, 1e10][most] * ((E + all) / (E + now[r.clone()].iter().sum::<f32>())).sqrt()).min(1e5);
                let mut sum = 0.;
                for i in r.clone() { h[i] = h[i].min(h[i] * top / g[i]); g[i] = g[i].min(top); sum += now[i] * g[i] * g[i] + t[i] * t[i] + if calm && t[i] == 0. { h[i] * h[i] } else { 0. }; }
                let up = ((E + all) / (E + sum)).sqrt().min(1.584_893_2);
                for i in r { g[i] *= up; h[i] *= up; t[i] *= up; }
            }
        }
        self.had = had;
        // changes from one part to the next go over four slots
        let first = 2 * self.t[0];
        for i in 0..4 { if new { self.g[i + first] = gain[0]; self.h[i + first] = noise[0]; } else if smooth { self.g[i + first] = self.g[i + 2 * self.end]; self.h[i + first] = self.h[i + 2 * self.end]; } }
        const SOFT: [f32; 5] = [0.333_333_33, 0.301_502_83, 0.218_169_5, 0.115_163_83, 0.031_830_5];
        for e in 0..n {
            let calm = !hit(e, &self.sudden);
            for s in 2 * self.t[e]..2 * self.t[e + 1] {
                (self.g[s + 4], self.h[s + 4]) = (gain[e], noise[e]);
                let (mut g, mut h) = (gain[e], noise[e]);
                if smooth && calm { (g, h) = ([0.; 48], [0.; 48]); for (j, a) in SOFT.iter().enumerate() { for i in 0..m { g[i] += a * self.g[s + 4 - j][i]; h[i] += a * self.h[s + 4 - j][i]; } } }
                let y = &mut self.y[s][kx..kx + m];
                for ((y, x), g) in y.iter_mut().zip(&high[s + LATE][kx..]).zip(&g) { *y = [x[0] * g, x[1] * g]; }
                // a sine turns by a quarter from slot to slot
                let (p, t) = (self.phase, &tone[e]);
                for i in 0..m {
                    if t[i] != 0. { let v = if p & 2 != 0 { -t[i] } else { t[i] }; y[i][p & 1] += if p & 1 != 0 && (i + kx) & 1 != 0 { -v } else { v }; }
                    else if calm { let r = NOISE[(self.seed + 1 + i) & 511]; y[i][0] += h[i] * r[0]; y[i][1] += h[i] * r[1]; }
                }
                self.seed = (self.seed + m) & 511;
                self.phase = (p + 1) & 3;
            }
        }
    }
}
/// The lower bands go up, some of them without what is tonal in them.
fn copy(b: &Bands, c: &mut Chan, low: &[[C; 32]], high: &mut [[C; 64]]) {
    // what a band has of itself one and two slots before
    let (mut a0, mut a1) = ([[0f32; 2]; 32], [[0f32; 2]; 32]);
    let (mut s00, mut s1, mut s2) = ([0f32; 32], [[0f32; 2]; 32], [[0f32; 2]; 32]);
    let k0 = b.k0.min(32);
    for i in 1..38 {
        let (x, y, z) = (&low[i], &low[i + 1], &low[i + 2]);
        for k in 0..k0 {
            let v = x[k];
            s00[k] += v[0] * v[0] + v[1] * v[1];
            s1[k][0] += v[0] * y[k][0] + v[1] * y[k][1]; s1[k][1] += v[0] * y[k][1] - v[1] * y[k][0];
            s2[k][0] += v[0] * z[k][0] + v[1] * z[k][1]; s2[k][1] += v[0] * z[k][1] - v[1] * z[k][0];
        }
    }
    let dot = |a: C, b: C| [a[0] * b[0] + a[1] * b[1], a[0] * b[1] - a[1] * b[0]];
    for k in 0..k0 {
        let x = |i: usize| low[i][k];
        let add = |a: C, b: C| [a[0] + b[0], a[1] + b[1]];
        let (p22, p11) = (s00[k] + dot(x(0), x(0))[0], s00[k] + dot(x(38), x(38))[0]);
        let (p12, p01, p02) = (add(s1[k], dot(x(0), x(1))), add(s1[k], dot(x(38), x(39))), add(s2[k], dot(x(0), x(2))));
        let d = p22 * p11 - (p12[0] * p12[0] + p12[1] * p12[1]) / 1.000001;
        if d != 0. { a1[k] = [(p01[0] * p12[0] - p01[1] * p12[1] - p02[0] * p11) / d, (p01[0] * p12[1] + p01[1] * p12[0] - p02[1] * p11) / d]; }
        if p11 != 0. { a0[k] = [-(p01[0] + a1[k][0] * p12[0] + a1[k][1] * p12[1]) / p11, -(p01[1] + a1[k][1] * p12[0] - a1[k][0] * p12[1]) / p11]; }
        let big = |a: C| !(a[0] * a[0] + a[1] * a[1] < 16.);
        if big(a0[k]) || big(a1[k]) { a0[k] = [0.; 2]; a1[k] = [0.; 2]; }
    }
    for i in 0..b.noise.len() - 1 {
        let (now, was) = (c.tone[0][i], c.tone[1][i]);
        let v = if now + was == 1 { 0.6 } else { [0., 0.75, 0.9, 0.98][now as usize] };
        let v = if v < c.white[i] { 0.75 * v + 0.25 * c.white[i] } else { 0.90625 * v + 0.09375 * c.white[i] };
        c.white[i] = if v < 0.015625 { 0. } else { v };
    }
    let (from, to) = (2 * c.t[0], 2 * c.t[c.n]);
    let mut k = b.kx;
    for s in &mut high[from..(to + LATE).min(PAST + SLOTS)] { s[b.kx..].fill([0.; 2]); }
    for (p, n) in &b.patches {
        for j in 0..*n {
            let (p, k) = (p + j, k + j);
            let bw = c.white[b.noise[1..].iter().position(|v| k < *v).unwrap_or(b.noise.len() - 2)];
            let (a, z) = ([a0[p][0] * bw, a0[p][1] * bw], [a1[p][0] * bw * bw, a1[p][1] * bw * bw]);
            for s in from + LATE..to + LATE {
                let (x, y, w) = (low[s][p], low[s - 1][p], low[s - 2][p]);
                high[s][k] = [x[0] + y[0] * a[0] - y[1] * a[1] + w[0] * z[0] - w[1] * z[1], x[1] + y[1] * a[0] + y[0] * a[1] + w[1] * z[0] + w[0] * z[1]];
            }
        }
        k += n;
    }
}
/// 32 samples, and those before them, become a slot of 32 bands. `x`: the newest at the end
fn apart(x: &[f32], out: &mut [C; 32], t: &mut Vec<C2>) {
    let tab = tables();
    let mut u = [0f32; 64];
    for j in 0..5 { for n in 0..64 { let i = n + 64 * j; u[n] += x[319 - i] * tab.win[2 * i]; } }
    let mut re: [f32; 32] = std::array::from_fn(|n| u[n] - u[63 - n]);
    let mut im: [f32; 32] = std::array::from_fn(|n| u[31 - n] + u[32 + n]);
    tab.mdct[0].cos4(&mut re, t);
    tab.mdct[0].cos4(&mut im, t);
    for k in 0..32 { let (c, s) = (re[k], if k & 1 != 0 { -im[k] } else { im[k] }); let [a, b] = tab.turn[k]; out[k] = [c * a - s * b, c * b + s * a]; }
}
/// 64 bands become samples again, or the lower 32 of them half as many
fn together(c: &mut End, f: &Field, out: &mut [f32], half: bool, t: &mut Vec<C2>) {
    let tab = tables();
    let n = if half { 32 } else { 64 };
    let step = if half { 2 } else { 1 };
    let mdct = &tab.mdct[!half as usize];
    for (s, out) in f[..SLOTS].iter().zip(out.chunks_exact_mut(n)) {
        if c.at < 2 * n { let keep = 18 * n; c.v.copy_within(c.at..c.at + keep, V - keep); c.at = V - keep; }
        c.at -= 2 * n;
        let (mut a, mut b) = ([0f32; 64], [0f32; 64]);
        for k in 0..n {
            // half as many samples lie a quarter of one earlier
            let [x, y] = s[k];
            let (x, y) = if half { let [c, s] = tab.lean[k]; (x * c + y * s, y * c - x * s) } else { (x, y) };
            (a[k], b[n - 1 - k]) = (x, y);
        }
        mdct.cos4(&mut a[..n], t);
        mdct.cos4(&mut b[..n], t);
        let v = &mut c.v[c.at..][..20 * n];
        for k in 0..n { let (c, s) = (a[k] / 64., if k & 1 != 0 { -b[k] } else { b[k] } / 64.); v[k] = s - c; v[2 * n - 1 - k] = s + c; }
        out.fill(0.);
        for i in 0..5 {
            let (x, y) = (&v[4 * n * i..][..n], &v[4 * n * i + 3 * n..][..n]);
            let (w, z) = (&tab.win[128 * i..], &tab.win[128 * i + 64..]);
            for j in 0..n { out[j] += x[j] * w[j * step] + y[j] * z[j * step]; }
        }
    }
}

#[cfg(test)]
fn plan(start: u32, stop: u32, rate: u32) -> Bands { Bands::new(&Plan { start, stop, cross: 0, scale: 2, alter: true, noise: 2 }, rate).unwrap() }
/// How many bands there are with such a header, and how many for noise; where one of them begins and ends
#[cfg(test)]
pub fn bands(start: u32, stop: u32, rate: u32) -> (usize, usize) { let b = plan(start, stop, rate); (b.f[1].len() - 1, b.noise.len() - 1) }
#[cfg(test)]
pub fn band(start: u32, stop: u32, rate: u32, i: usize) -> (usize, usize) { let b = plan(start, stop, rate); (b.f[1][i], b.f[1][i + 1]) }
