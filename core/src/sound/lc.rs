//! The decoder for AAC (ISO/IEC 14496-3): the kind that everybody calls LC, which holds the whole sound or, in the kinds of high efficiency, its lower half at half the rate; sbr.rs and ps.rs add the
//! rest then. Whether they are there says the setup, or nothing but the stream: then rate and channels are known once a packet has been decoded.
use super::aactab::*;
use super::codes::*;
use super::sbr::Sbr;
use super::vorbis::Mdct;
use std::f32::consts::PI;
use std::sync::OnceLock;

const N: usize = 1024;
/// Bands that may be whitened (TNS), of a long window and of a short one, for each of RATES
const TNS: [[u8; 13]; 2] = [[31, 31, 34, 40, 42, 51, 46, 46, 42, 42, 42, 39, 39], [9, 9, 10, 14, 14, 14, 14, 14, 14, 14, 14, 14, 14]];
/// Channels come in this order, for so many of them; Android has left and right first, then the middle, the bass, behind and beside.
const PLACES: [&[usize]; 9] = [&[], &[0], &[0, 1], &[2, 0, 1], &[2, 0, 1, 3], &[2, 0, 1, 3, 4], &[2, 0, 1, 4, 5, 3], &[2, 0, 1, 3, 4, 5, 6], &[2, 0, 1, 6, 7, 4, 5, 3]];
struct Tables { books: Vec<Codes>, steps: Codes, pow: Vec<f32>, /* long and short: a sine, and the one that Kaiser and Bessel found */ win: [[Vec<f32>; 2]; 2], mdct: [Mdct; 2] }
fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let sine = |n: usize| (0..n).map(|i| ((i as f64 + 0.5) * std::f64::consts::PI / (2 * n) as f64).sin() as f32).collect();
        let kbd = |n: usize, a: f64| {
            let bessel = |x: f64| { let (mut s, mut t, mut k) = (1., 1., 1.); while t > s * 1e-14 { t *= (x / 2. / k) * (x / 2. / k); s += t; k += 1.; } s };
            let w: Vec<f64> = (0..=n).map(|i| bessel(std::f64::consts::PI * a * (1. - (2. * i as f64 / n as f64 - 1.).powi(2)).max(0.).sqrt())).collect();
            let (all, mut s) = (w.iter().sum::<f64>(), 0.);
            w[..n].iter().map(|v| { s += v; (s / all).sqrt() as f32 }).collect()
        };
        Tables { books: BOOKS.iter().map(|b| Codes::new(b.code)).collect(), steps: Codes::new(&STEPS), pow: (0..8192).map(|i| (i as f64).powf(4. / 3.) as f32).collect(), win: [[sine(N), kbd(N, 4.)], [sine(N / 8), kbd(N / 8, 6.)]], mdct: [Mdct::new(N), Mdct::new(N / 8)] }
    })
}
/// 2^(e/4)
fn quarter(e: i32) -> f32 { const Q: [f32; 4] = [1., 1.189_207_1, 1.414_213_5, 1.681_792_8]; Q[(e & 3) as usize] * f32::from_bits(((127 + (e >> 2)).clamp(1, 254) as u32) << 23) }

/// How a packet is cut into windows, for one channel or for two that belong together: which kind, its shape, how many bands there are, which windows share their numbers
#[derive(Clone, Copy, Default)]
struct Cut { seq: u32, shape: usize, max: usize, groups: usize, len: [usize; 8] }
impl Cut {
    fn read(b: &mut Bits) -> Option<Cut> {
        b.get(1);
        let mut c = Cut { seq: b.get(2), shape: b.get(1) as usize, groups: 1, len: [1; 8], max: 0 };
        if c.seq == 2 {
            c.max = b.get(4) as usize;
            let g = b.get(7);
            for i in (0..7).rev() { if g >> i & 1 != 0 { c.len[c.groups - 1] += 1; } else { c.groups += 1; } }
        } else { c.max = b.get(6) as usize; /* what guesses from the past belongs to other kinds */ if b.bit() { return None; } }
        Some(c)
    }
    fn short(&self) -> bool { self.seq == 2 }
}
#[derive(Clone, Copy, Default)]
struct Filter { len: usize, n: usize, back: bool, k: [f32; 12] }
struct Chan { cut: Cut, x: Vec<f32>, lap: Vec<f32>, /* shape of the last window */ was: usize, book: [u8; 128], sf: [i32; 128], white: [[Filter; 3]; 8], out: Vec<f32> }
impl Default for Chan { fn default() -> Chan { Chan { cut: Cut::default(), x: vec![0.; N], lap: vec![0.; N], was: 0, book: [0; 128], sf: [0; 128], white: [[Filter::default(); 3]; 8], out: vec![0.; 2 * N] } } }
/// One channel or a pair of them, and what makes them sound higher
#[derive(Default)]
struct Element { kind: u32, tag: u32, /* where its first channel belongs, if that is said */ at: usize, ch: Vec<Chan>, high: Option<Box<Sbr>> }
/// `Maybe`: the setup says nothing about it, and nothing in the stream so far
#[derive(Clone, Copy, PartialEq, Debug)]
enum Has { No, Maybe, Yes }

pub struct Aac {
    /// what comes out: more channels than `most` become two
    pub rate: u32, pub ch: u32, most: u32,
    base: u32, sr: usize, /* channels of the stream, and if they are listed one by one: kind and number of an element, and where its first channel belongs */ n: usize, map: Vec<(u32, u32, usize)>, sbr: Has, ps: Has,
    e: Vec<Element>, used: usize, seed: u32, t: Vec<(f32, f32)>,
}
impl Aac {
    /// `c`: AudioSpecificConfig
    pub fn new(c: &[u8]) -> Option<Aac> { Aac::with(c, 2) }
    pub fn with(c: &[u8], most: u32) -> Option<Aac> {
        let b = &mut Bits::new(c);
        let kind = |b: &mut Bits| match b.get(5) { 31 => 32 + b.get(6), k => k };
        let rate = |b: &mut Bits| match b.get(4) { 15 => Some(b.get(24)), i => RATES.get(i as usize).copied() };
        let mut k = kind(b);
        let base = rate(b).filter(|r| (4000..=96000).contains(r))?;
        let mut n = b.get(4) as usize;
        let mut map = vec![];
        let (mut sbr, mut ps, mut high) = (Has::Maybe, Has::Maybe, 0);
        if k == 5 || k == 29 { sbr = Has::Yes; if k == 29 { ps = Has::Yes; } high = rate(b)?; k = kind(b); }
        if k != 2 { return None; }
        // packets of 960 samples are for radio
        if b.bit() { return None; }
        if b.bit() { b.get(14); }
        b.get(1);
        // the channels are listed one by one: eight stand for "seven"
        if n == 0 { b.get(4); (n, map) = places(b)?; } else if n == 7 { n = 8; } else if n > 7 { return None; }
        // behind that somebody who does not know about it does not look
        if sbr == Has::Maybe && b.len() >= b.pos + 16 && b.get(11) == 0x2b7 && kind(b) == 5 { if b.bit() { sbr = Has::Yes; high = rate(b)?; if b.len() >= b.pos + 12 && b.get(11) == 0x548 { ps = if b.bit() { Has::Yes } else { Has::No }; } } else { sbr = Has::No; } }
        // the bands are those of the rate that is the nearest
        let sr = [92017, 75132, 55426, 46009, 37566, 27713, 23004, 18783, 13856, 11502, 9391].iter().position(|l| base >= *l).unwrap_or(11);
        let mut a = Aac { rate: base, ch: 0, most, base, sr, n, map, sbr, ps, e: vec![], used: 0, seed: 1, t: vec![] };
        if sbr == Has::Yes && high == base { a.rate = base; } else if sbr == Has::Yes { a.rate = 2 * base; }
        if n != 1 { a.ps = Has::No; }
        a.told();
        Some(a)
    }
    /// What an .aac file says about a packet, and what stands in front of one
    pub fn adts(h: &[u8]) -> Option<[u8; 2]> { let (o, i, c) = ((h[2] >> 6) + 1, h[2] >> 2 & 15, (h[2] & 1) << 2 | h[3] >> 6); if i > 12 { return None; } Some([o << 3 | i >> 1, i << 7 | c << 3]) }
    /// One channel with high tones becomes two at once, as in Android: what makes them different may still come.
    fn told(&mut self) { let n = if self.n == 1 && self.sbr == Has::Yes { 2 } else { self.n as u32 }; self.ch = if n > self.most { 2 } else { n }; }
    /// Rate and channels of the stream itself, without what is added
    pub fn plain(&self) -> (u32, u32) { (self.base, self.n as u32) }
    /// Samples of one channel in a packet
    pub fn per(&self) -> usize { if self.rate > self.base { 2 * N } else { N } }
    /// Whoever plays this cannot change its mind any more: what has not shown itself by now does not count.
    pub fn pin(&mut self) { if self.sbr == Has::Maybe { self.sbr = Has::No; } }
    /// Is it known what comes out?
    pub fn sure(&self) -> bool { self.sbr != Has::Maybe }
    /// Something else comes next.
    pub fn reset(&mut self) { for e in &mut self.e { for c in &mut e.ch { c.lap.fill(0.); c.was = 0; } if let Some(s) = &mut e.high { s.reset(); } } }
    /// One packet. How many samples of all channels there are; 0 if it is broken.
    pub fn decode(&mut self, p: &[u8], out: &mut [i16]) -> usize { if self.packet(p).is_none() || self.used == 0 { return 0; } self.mix(out) }

    fn packet(&mut self, p: &[u8]) -> Option<()> {
        let b = &mut Bits::new(p);
        self.used = 0;
        let mut channels = 0;
        loop {
            if b.over() { return None; }
            let k = b.get(3);
            if k == 7 { break; }
            match k {
                0 | 1 | 3 => {
                    let tag = b.get(4);
                    let i = self.used;
                    if i == self.e.len() { self.e.push(Element::default()); }
                    // where the channels are listed one by one they may come in another order each time, and what is left of the last packet belongs to the name
                    let same = |e: &Element| e.kind == k && !e.ch.is_empty() && (self.map.is_empty() || e.tag == tag);
                    if !same(&self.e[i]) { if let Some(j) = (i + 1..self.e.len()).find(|j| same(&self.e[*j])) { self.e.swap(i, j); } else if !self.map.is_empty() && !self.e[i].ch.is_empty() && self.e.len() < 8 { self.e.push(Element::default()); let j = self.e.len() - 1; self.e.swap(i, j); } }
                    let e = &mut self.e[i];
                    if e.kind != k || e.ch.is_empty() || !self.map.is_empty() && e.tag != tag { *e = Element { kind: k, tag, at: self.map.iter().find(|m| (m.0, m.1) == (k, tag)).map_or(8, |m| m.2), ch: (0..1 + (k == 1) as usize).map(|_| Chan::default()).collect(), high: None }; }
                    channels += e.ch.len();
                    if channels > 8 { return None; }
                    if k == 1 { pair(&mut e.ch, b, self.sr, &mut self.seed)?; } else { single(&mut e.ch[0], b, None, self.sr)?; noise(&mut e.ch[0], None, self.sr, &mut self.seed); }
                    if let Some(s) = &mut e.high { s.fresh = false; }
                    self.used += 1;
                }
                2 => coupling(b, self.sr)?,
                4 => { b.get(4); let align = b.bit(); let mut n = b.get(8); if n == 255 { n += b.get(8); } if align { b.pos = b.pos.next_multiple_of(8); } b.pos += n as usize * 8; }
                5 => { b.get(4); places(b)?; }
                _ => {
                    let mut n = b.get(4) as usize;
                    if n == 15 { n += b.get(8) as usize - 1; }
                    let end = b.pos + n * 8;
                    if n > 0 && self.used > 0 && self.sbr != Has::No {
                        let x = b.get(4);
                        if x == 13 || x == 14 {
                            let e = &mut self.e[self.used - 1];
                            if e.kind != 3 {
                                // a stream that has it from its first packet on is what everybody makes; one that begins later is louder, not another one
                                if self.sbr == Has::Maybe { self.sbr = Has::Yes; self.rate = 2 * self.base; if self.n == 1 { self.ch = 2; } }
                                let s = e.high.get_or_insert_with(|| Sbr::new(self.rate.max(2 * self.base), self.rate == self.base, e.ch.len()));
                                s.read(b, end, x == 14, self.ps != Has::No);
                                if self.ps == Has::Maybe && s.stereo() { self.ps = Has::Yes; }
                            }
                        }
                    }
                    b.pos = end;
                }
            }
        }
        if b.over() { return None; }
        for e in &mut self.e[..self.used] {
            for c in &mut e.ch { whiten(c, self.sr); sound(c, &mut self.t); }
            if self.sbr == Has::Yes {
                let s = e.high.get_or_insert_with(|| Sbr::new(self.rate.max(2 * self.base), self.rate == self.base, e.ch.len()));
                let two = self.ps == Has::Yes && e.kind == 0;
                if two && e.ch.len() == 1 { e.ch.push(Chan::default()); }
                let (l, r) = e.ch.split_at_mut(1);
                s.apply(&mut l[0].out, r.first_mut().map(|c| &mut c.out[..]), two, &mut self.t);
            }
        }
        Some(())
    }
    /// The samples of all channels in turns
    fn mix(&self, out: &mut [i16]) -> usize {
        let (ch, per) = (self.ch as usize, self.per());
        let n = per.min(out.len() / ch.max(1));
        let v: Vec<&[f32]> = self.e[..self.used].iter().flat_map(|e| e.ch.iter().take(if e.kind == 1 || self.ps == Has::Yes { 2 } else { 1 })).map(|c| &c.out[..]).collect();
        let pcm = |x: f32| x.round_ties_even().clamp(-32768., 32767.) as i16;
        if v.is_empty() || ch == 0 { return 0; }
        let said: Vec<usize> = self.e[..self.used].iter().flat_map(|e| e.at..e.at + e.ch.len()).collect();
        let place = if !self.map.is_empty() && said.len() == v.len() && said.iter().all(|p| *p < v.len()) { &said[..] } else { PLACES[v.len().min(8)] };
        if v.len() == ch || v.len() < ch { for c in 0..ch { let s = v[(0..v.len()).find(|i| place[*i] == c).unwrap_or(0)]; for i in 0..n { out[i * ch + c] = pcm(s[i]); } } return n * ch; }
        // the middle on both sides, what is behind a little less, no bass of its own
        if ch == 1 { for i in 0..n { out[i] = pcm((v[0][i] + v[1][i]) / 2.); } return n; }
        for (c, o) in [(0, 0), (1, 1)] {
            let far = |p: usize| match (v.len(), p) { (3 | 4, 3) | (_, 2) => true, (6 | 8, 3) => false, (5, p) => p == 3 + c, (_, p) => p >= 4 && p & 1 == c };
            for i in 0..n { let mut s = 0.; for (k, x) in v.iter().enumerate() { let p = place[k]; if p == c { s += x[i]; } else if p > 1 && far(p) { s += 0.7 * x[i]; } } out[i * 2 + o] = pcm(s * 0.6); }
        }
        n * 2
    }
}
/// A list of channels (program_config_element): how many there are and, if that is a way in which Android has them, where each belongs
fn places(b: &mut Bits) -> Option<(usize, Vec<(u32, u32, usize)>)> {
    b.get(6);
    let count: [u32; 6] = [4, 4, 4, 2, 3, 4].map(|n| b.get(n));
    for n in [4, 4, 3] { if b.bit() { b.get(n); } }
    let mut l = vec![];
    for (side, n) in count[..3].iter().enumerate() { for _ in 0..*n { let k = b.get(1); l.push((side, k, b.get(4))); } }
    for _ in 0..count[3] { l.push((3, 3, b.get(4))); }
    b.pos += (4 * count[4] + 5 * count[5]) as usize;
    b.pos = b.pos.next_multiple_of(8);
    let t = b.get(8) as usize;
    b.pos += 8 * t;
    let n = l.iter().map(|e| 1 + (e.1 == 1) as usize).sum();
    if b.over() || n == 0 || n > 8 { return None; }
    let pairs = |s: usize| l.iter().filter(|e| e.0 == s && e.1 == 1).count();
    let behind = if count[3] > 0 { 4 } else { 3 };
    let (mut free, mut front) = (if pairs(1) + pairs(2) > 0 { behind + 2 } else { behind }, pairs(0));
    // of two pairs in front the outer ones are left and right
    let map: Vec<_> = l.iter().map(|&(s, k, tag)| (k, tag, match (s, k) { (0, 0) => if n == 1 { 0 } else { 2 }, (0, _) => { front -= 1; if front == 0 { 0 } else { std::mem::replace(&mut free, 8) } } (3, _) => 3, (1, _) if pairs(2) > 0 => std::mem::replace(&mut free, 8), _ => behind })).collect();
    let mut all: Vec<usize> = map.iter().flat_map(|m| m.2..m.2 + 1 + (m.0 == 1) as usize).collect();
    all.sort();
    if all.iter().copied().eq(0..n) { return Some((n, map)); }
    // otherwise they are what so many channels are without a list
    let mut i = 0;
    Some((n, map.into_iter().map(|(k, tag, _)| { let at = PLACES[n][i]; i += 1 + (k == 1) as usize; (k, tag, at) }).collect()))
}
fn at(c: &Cut, sr: usize) -> &'static [u16] { let (l, s) = bands(sr); if c.short() { s } else { l } }

/// The numbers of one channel. `cut`: those of a pair may share it
fn single(c: &mut Chan, b: &mut Bits, cut: Option<Cut>, sr: usize) -> Option<()> {
    let t = tables();
    let gain = b.get(8) as i32;
    c.cut = match cut { Some(c) => c, None => Cut::read(b)? };
    let (cut, at) = (c.cut, at(&c.cut, sr));
    if cut.max >= at.len() { return None; }
    // which book each band has
    let n = if cut.short() { 3 } else { 5 };
    for g in 0..cut.groups {
        let mut k = 0;
        while k < cut.max {
            let book = b.get(4) as u8;
            if book == 12 { return None; }
            let mut l = 0;
            loop { let v = b.get(n) as usize; l += v; if v != (1 << n) - 1 || b.over() { break; } }
            if k + l > cut.max || b.over() { return None; }
            c.book[g * cut.max + k..][..l].fill(book);
            k += l;
        }
    }
    // how loud it is; for noise how loud that is, and for what lies between two channels where
    let (mut loud, mut hiss, mut lean, mut first) = (gain, gain - 90, 0, true);
    for i in 0..cut.groups * cut.max {
        c.sf[i] = match c.book[i] {
            0 => 0,
            13 => { hiss += if std::mem::take(&mut first) { b.get(9) as i32 - 256 } else { t.steps.get(b) as i32 - 60 }; hiss.clamp(-100, 155) }
            14 | 15 => { lean += t.steps.get(b) as i32 - 60; lean.clamp(-155, 100) }
            _ => { loud += t.steps.get(b) as i32 - 60; if !(0..256).contains(&loud) { return None; } loud }
        };
    }
    let mut pulses = [(0, 0); 4];
    if b.bit() {
        if cut.short() { return None; }
        let (n, mut p) = (b.get(2) as usize, *at.get(b.get(6) as usize)? as usize);
        for i in 0..=n { p += b.get(5) as usize; if p >= N { return None; } pulses[i] = (p, b.get(4)); }
    }
    c.white = [[Filter::default(); 3]; 8];
    if b.bit() {
        let s = cut.short();
        for w in 0..if s { 8 } else { 1 } {
            let n = b.get(if s { 1 } else { 2 }) as usize;
            if n == 0 { continue; }
            let res = b.get(1);
            for f in &mut c.white[w][..n] {
                (f.len, f.n) = (b.get(if s { 4 } else { 6 }) as usize, b.get(if s { 3 } else { 5 }) as usize);
                if f.n > 12 { return None; }
                if f.n == 0 { continue; }
                f.back = b.bit();
                let bits = res + 3 - b.get(1);
                let mut a = [0f32; 13];
                for m in 1..=f.n {
                    let q = (b.get(bits) << (32 - bits)) as i32 >> (32 - bits);
                    let half = (1 << (res + 2)) as f32;
                    let r = (q as f32 * PI / 2. / if q >= 0 { half - 0.5 } else { half + 0.5 }).sin();
                    let old = a;
                    for i in 1..m { a[i] = old[i] + r * old[m - i]; }
                    a[m] = r;
                }
                f.k.copy_from_slice(&a[1..]);
            }
        }
    }
    // (in four parts, each with a gain of its own: nobody has that)
    if b.bit() { return None; }
    let (mut w0, mut i) = (0, 0);
    c.x.fill(0.);
    for g in 0..cut.groups {
        for k in 0..cut.max {
            let (from, to) = (at[k] as usize, at[k + 1] as usize);
            let book = c.book[i] as usize;
            if (1..12).contains(&book) {
                let gain = quarter(c.sf[i] - 100);
                for w in w0..w0 + cut.len[g] { lines(b, t, book, &mut c.x[w * 128 + from..w * 128 + to]); for v in &mut c.x[w * 128 + from..w * 128 + to] { *v *= gain; } }
                if b.over() { return None; }
            }
            i += 1;
        }
        w0 += cut.len[g];
    }
    for (p, a) in pulses.into_iter().filter(|p| p.1 != 0) {
        let k = at.partition_point(|v| *v as usize <= p) - 1;
        if k >= cut.max || !(1..12).contains(&c.book[k]) { continue; }
        // it was added before the root was taken
        let g = quarter(c.sf[k] - 100);
        let v = c.x[p];
        let q = (v.abs() / g).powf(0.75).round() + a as f32;
        c.x[p] = q.powf(4. / 3.) * g * if v < 0. { -1. } else if v > 0. { 1. } else { -1. };
    }
    Some(())
}
/// Numbers of the spectrum that lie in one band
#[inline(always)]
fn lines(b: &mut Bits, t: &Tables, book: usize, x: &mut [f32]) {
    let (k, c) = (&BOOKS[book], &t.books[book]);
    let base = k.base;
    for x in x.chunks_exact_mut(k.n) {
        let mut v = c.get(b);
        if k.signed {
            for x in x.iter_mut().rev() { let q = (v % base) as i32 - (base / 2) as i32; v /= base; *x = t.pow[q.unsigned_abs() as usize].copysign(q as f32); }
            continue;
        }
        let mut q = [0usize; 4];
        for q in q[..k.n].iter_mut().rev() { *q = v % base; v /= base; }
        let mut minus = [false; 4];
        for i in 0..k.n { if q[i] != 0 { minus[i] = b.bit(); } }
        for i in 0..k.n {
            // more than fits into the book follows by itself
            if book == 11 && q[i] == 16 { let n = b.peek().leading_ones().min(9); b.pos += n as usize + 1; q[i] = (1 << (n + 4)) + b.get(n + 4) as usize; }
            let a = t.pow[q[i].min(8191)];
            x[i] = if minus[i] { -a } else { a };
        }
    }
}
/// What is only noise. `like`: bands where the other channel has the same, and what it was made of
fn noise(c: &mut Chan, like: Option<(&[bool], &mut [u32; 128])>, sr: usize, seed: &mut u32) {
    let (cut, at) = (c.cut, at(&c.cut, sr));
    let (mut w0, mut i) = (0, 0);
    let mut like = like;
    for g in 0..cut.groups {
        for k in 0..cut.max {
            if c.book[i] == 13 {
                let mut s = *seed;
                if let Some((same, from)) = &mut like { if same[i] && from[i] != 0 { s = from[i]; } else { from[i] = s; } }
                for w in w0..w0 + cut.len[g] {
                    let x = &mut c.x[w * 128 + at[k] as usize..w * 128 + at[k + 1] as usize];
                    let mut e = 0f32;
                    for v in x.iter_mut() { s = s.wrapping_mul(1664525).wrapping_add(1013904223); *v = s as i32 as f32 / 65536.; e += *v * *v; }
                    let a = quarter(c.sf[i]) / e.max(1e-9).sqrt();
                    for v in x { *v *= a; }
                }
                *seed = s;
            }
            i += 1;
        }
        w0 += cut.len[g];
    }
}
fn pair(c: &mut [Chan], b: &mut Bits, sr: usize, seed: &mut u32) -> Option<()> {
    let mut mid = [false; 128];
    let cut = if b.bit() {
        let cut = Cut::read(b)?;
        match b.get(2) { 0 => {} 1 => for m in &mut mid[..cut.groups * cut.max] { *m = b.bit(); }, 2 => mid.fill(true), _ => return None }
        Some(cut)
    } else { None };
    let (l, r) = c.split_at_mut(1);
    let (l, r) = (&mut l[0], &mut r[0]);
    single(l, b, cut, sr)?;
    single(r, b, cut, sr)?;
    let mut from = [0u32; 128];
    noise(l, Some((&mid, &mut from)), sr, seed);
    noise(r, Some((&mid, &mut from)), sr, seed);
    // the two were together, or one is the other with another loudness
    let (cut, at) = (r.cut, at(&r.cut, sr));
    let (mut w0, mut i) = (0, 0);
    for g in 0..cut.groups {
        for k in 0..cut.max {
            let part = |w: usize| w * 128 + at[k] as usize..w * 128 + at[k + 1] as usize;
            if r.book[i] >= 14 {
                let s = quarter(-r.sf[i]) * if (r.book[i] == 14) != mid[i] { -1. } else { 1. };
                for w in w0..w0 + cut.len[g] { for (r, l) in r.x[part(w)].iter_mut().zip(&l.x[part(w)]) { *r = l * s; } }
            } else if mid[i] && l.book[i] < 13 && r.book[i] < 13 { for w in w0..w0 + cut.len[g] { for (l, r) in l.x[part(w)].iter_mut().zip(&mut r.x[part(w)]) { (*l, *r) = (*l + *r, *l - *r); } } }
            i += 1;
        }
        w0 += cut.len[g];
    }
    Some(())
}
/// A channel that is mixed into others: hardly any stream has one, and it is left out.
fn coupling(b: &mut Bits, sr: usize) -> Option<()> {
    b.get(4);
    let late = b.bit();
    let mut n = 0;
    for _ in 0..=b.get(3) { n += 1; if b.bit() { b.get(4); if b.get(2) == 3 { n += 1; } } else { b.get(4); } }
    b.get(4);
    let mut c = Chan::default();
    single(&mut c, b, None, sr)?;
    let t = tables();
    for _ in 1..n { if late || b.bit() { t.steps.get(b); } else { for k in &c.book[..c.cut.groups * c.cut.max] { if *k != 0 { t.steps.get(b); } } } }
    Some(())
}
/// Puts the shape in time back that the encoder took out of the noise.
fn whiten(c: &mut Chan, sr: usize) {
    let (cut, at) = (c.cut, at(&c.cut, sr));
    let most = cut.max.min(TNS[cut.short() as usize][sr] as usize);
    for (w, f) in c.white.iter().enumerate() {
        let mut top = at.len() - 1;
        for f in f {
            let low = top.saturating_sub(f.len);
            let (a, z) = (at[low.min(most)] as usize, at[top.min(most)] as usize);
            top = low;
            if f.n == 0 || a >= z { continue; }
            let x = &mut c.x[w * 128 + a..w * 128 + z];
            if f.back { x.reverse(); }
            for i in 0..x.len() { let n = f.n.min(i); let s: f32 = x[i - n..i].iter().rev().zip(&f.k).map(|(y, k)| y * k).sum(); x[i] -= s; }
            if f.back { x.reverse(); }
        }
    }
}
/// From the spectrum to samples, half of which wait for the next packet
fn sound(c: &mut Chan, t: &mut Vec<(f32, f32)>) {
    let (tab, cut) = (tables(), c.cut);
    let (was, now) = (std::mem::replace(&mut c.was, cut.shape), cut.shape);
    let (out, lap) = (&mut c.out, &mut c.lap);
    const H: usize = N / 2;
    const S: usize = N / 8;
    // short windows lie in the middle, and long ones that meet them have a short side
    const M: usize = (N - S) / 2;
    if cut.short() {
        out[..N].copy_from_slice(lap);
        lap.fill(0.);
        for w in 0..8 {
            let y = &mut c.x[w * S..][..S];
            tab.mdct[1].cos4(y, t);
            let (up, down) = (&tab.win[1][if w == 0 { was } else { now }], &tab.win[1][now]);
            let mut put = |i: usize, v: f32| { let i = M + w * S + i; if i < N { out[i] += v; } else { lap[i - N] += v; } };
            for i in 0..S { let v = if i < S / 2 { y[S / 2 + i] } else { -y[S + S / 2 - 1 - i] }; put(i, v * up[i] / S as f32); }
            for i in 0..S { let v = if i < S / 2 { -y[S / 2 - 1 - i] } else { -y[i - S / 2] }; put(S + i, v * down[S - 1 - i] / S as f32); }
        }
        return;
    }
    let y = &mut c.x[..];
    tab.mdct[0].cos4(y, t);
    let one = 1. / N as f32;
    if cut.seq == 3 {
        out[..N].copy_from_slice(lap);
        let up = &tab.win[1][was];
        for i in 0..S { let k = M + i; let v = if k < H { y[H + k] } else { -y[N + H - 1 - k] }; out[k] += v * up[i] * one; }
        for k in M + S..N { out[k] -= y[N + H - 1 - k] * one; }
    } else {
        let up = &tab.win[0][was];
        for i in 0..H { out[i] = lap[i] + y[H + i] * up[i] * one; }
        for i in 0..H { out[H + i] = lap[H + i] - y[N - 1 - i] * up[H + i] * one; }
    }
    if cut.seq == 1 {
        let down = &tab.win[1][now];
        for k in 0..M { lap[k] = -y[H - 1 - k] * one; }
        for i in 0..S { let k = M + i; let v = if k < H { -y[H - 1 - k] } else { -y[k - H] }; lap[k] = v * down[S - 1 - i] * one; }
        lap[M + S..].fill(0.);
    } else {
        let down = &tab.win[0][now];
        for i in 0..H { lap[i] = -y[H - 1 - i] * down[N - 1 - i] * one; }
        for i in 0..H { lap[H + i] = -y[i] * down[H - 1 - i] * one; }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::sound::{aac::Encoder, sbrtab::*, sbr};
    /// Bits of a number, the highest first
    type Out = Vec<bool>;
    fn put(o: &mut Out, v: u32, n: u32) { for i in (0..n).rev() { o.push(v >> i & 1 != 0); } }
    fn code(o: &mut Out, c: &[u32], i: usize) { put(o, c[i] >> 5, c[i] & 31); }
    fn bytes(o: &[bool]) -> Vec<u8> { o.chunks(8).map(|c| c.iter().enumerate().fold(0, |v, (i, b)| v | (*b as u8) << (7 - i))).collect() }
    const RATE: u32 = 22050;
    /// Packets with a tone in the lower half. In the upper one every band has the loudness `high` (steps of 1.5 dB) and hardly any noise, and band 5 has a tone of its own. `ps`: left is louder than right by one of 15 steps, 7 is none.
    /// `first`: the header stands only in the first packet, and the others tell the loudness by the packet before
    pub fn packets(n: usize, ch: usize, high: u32, ps: Option<usize>, first: bool) -> Vec<Vec<u8>> {
        let mut e = Encoder::new(RATE, ch as u32 as usize, 48000 * ch as u32).unwrap();
        e.push((0..n * N).flat_map(|i| (0..ch).map(move |c| (i as f32 * 440. * (c + 1) as f32 * 2. * PI / RATE as f32).sin() * 8000.)), true);
        let (bands, nq) = sbr::bands(6, 9, 2 * RATE);
        let mut v = vec![];
        while let Some(p) = e.pop() {
            let start = v.is_empty() || !first;
            let mut o: Out = p.iter().flat_map(|b| (0..8).rev().map(move |i| b >> i & 1 != 0)).collect();
            // what the packet ends with comes after this
            o.truncate(o.iter().rposition(|b| *b).unwrap() - 2);
            let mut x = vec![];
            put(&mut x, 13, 4);
            put(&mut x, start as u32, 1);
            if start { put(&mut x, 0b0_0110_1001_000_00_0_0, 16); }
            put(&mut x, 0, 1);
            if ch == 2 { put(&mut x, 0, 1); }
            for _ in 0..ch { put(&mut x, 0b0000_1, 5); }
            for _ in 0..ch { put(&mut x, if start { 0 } else { 3 }, 2); }
            for _ in 0..ch { put(&mut x, 0, 2 * nq as u32); }
            for _ in 0..ch { if start { put(&mut x, high, 7); for _ in 1..bands { code(&mut x, &ENV_F, 60); } } else { for _ in 0..bands { code(&mut x, &ENV_T, 60); } } }
            for _ in 0..ch { if start { put(&mut x, 25, 5); for _ in 1..nq { code(&mut x, &ENV3_F, 31); } } else { for _ in 0..nq { code(&mut x, &NOISE_T, 31); } } }
            for _ in 0..ch { put(&mut x, 1, 1); for i in 0..bands { put(&mut x, (i == 5) as u32, 1); } }
            match ps {
                None => put(&mut x, 0, 1),
                Some(l) => {
                    let mut y = vec![];
                    put(&mut y, 2, 2);
                    put(&mut y, start as u32, 1);
                    if start { put(&mut y, 0b1_001_1_001_0, 9); }
                    put(&mut y, 0b0_01, 3);
                    put(&mut y, !start as u32, 1);
                    for i in 0..20 { if start { code(&mut y, &IID_F, if i == 0 { l + 7 } else { 14 }); } else { code(&mut y, &IID_T, 14); } }
                    put(&mut y, !start as u32, 1);
                    for _ in 0..20 { code(&mut y, if start { &ICC_F } else { &ICC_T }, 7); }
                    y.resize(y.len().next_multiple_of(8), false);
                    put(&mut x, 1, 1);
                    put(&mut x, y.len() as u32 / 8, 4);
                    x.extend(y);
                }
            }
            x.resize(x.len().next_multiple_of(8), false);
            let n = x.len() as u32 / 8;
            put(&mut o, 6, 3);
            if n < 15 { put(&mut o, n, 4); } else { put(&mut o, 15, 4); put(&mut o, n - 14, 8); }
            o.extend(x);
            put(&mut o, 7, 3);
            v.push(bytes(&o));
        }
        v
    }
    fn all(d: &mut Aac, v: &[Vec<u8>]) -> Vec<i16> { let mut o = vec![0; 2048 * 8]; v.iter().flat_map(|p| { let n = d.decode(p, &mut o); o[..n].to_vec() }).collect() }
    /// How loud a tone is in one of `ch` channels, in the middle of it
    fn tone(v: &[i16], ch: usize, c: usize, hz: f32, rate: u32) -> f32 {
        let v: Vec<f32> = v.iter().skip(c).step_by(ch).skip(rate as usize / 4).take(rate as usize / 2).map(|x| *x as f32).collect();
        let n = v.len();
        let (mut re, mut im) = (0., 0.);
        for (i, x) in v.iter().enumerate() { let a = i as f32 * hz * 2. * PI / rate as f32; let w = 0.5 - 0.5 * (i as f32 * 2. * PI / n as f32).cos(); re += x * w * a.cos(); im += x * w * a.sin(); }
        (re * re + im * im).sqrt() * 4. / n as f32
    }
    /// The tone that `packets` puts into band 5, which begins at the 18th of 64
    fn high(k: usize) -> f32 { (k as f32 + 0.5) * RATE as f32 / 64. }
    fn sine() -> f32 { let (a, b) = sbr::band(6, 9, 2 * RATE, 5); high((a + b) / 2) }
    #[test]
    fn upper_half() {
        for ch in [1, 2] {
            let v = packets(24, ch, 50, None, false);
            // nothing says so but the stream
            let mut d = Aac::new(&(2u16 << 11 | 7 << 7 | (ch as u16) << 3).to_be_bytes()).unwrap();
            assert_eq!((d.sure(), d.rate, d.ch), (false, RATE, ch as u32));
            let o = all(&mut d, &v);
            assert_eq!((d.sure(), d.rate, d.ch, d.plain(), o.len()), (true, 2 * RATE, 2, (RATE, ch as u32), v.len() * 4096));
            for c in 0..ch {
                assert!((tone(&o, 2, c, 440. * (c + 1) as f32, 2 * RATE) - 8000.).abs() < 100.);
                // 2^31 is its energy as one of 64 bands
                let t = tone(&o, 2, c, sine(), 2 * RATE);
                assert!((1050.0..1150.).contains(&t), "{t}");
            }
        }
        // whoever plays it does not get another rate later
        let v = packets(24, 1, 50, None, false);
        let mut d = Aac::new(&[0x13, 0x88]).unwrap();
        d.pin();
        assert_eq!(all(&mut d, &v).len(), v.len() * 1024);
    }
    #[test]
    fn two_out_of_one() {
        let v = packets(24, 1, 50, Some(11), false);
        // said twice, said behind, and not said at all: 5 or 29 with the rates 22050 and 44100
        for c in [&[0xeb, 0x8a, 0x08][..], &[0x13, 0x88, 0x56, 0xe5, 0xa5, 0x48, 0x80], &[0x13, 0x88]] {
            let mut d = Aac::new(c).unwrap();
            let o = all(&mut d, &v);
            assert_eq!((d.rate, d.ch, o.len()), (44100, 2, v.len() * 4096), "{c:x?}");
            // step 4 is 10 dB
            let (l, r) = (tone(&o, 2, 0, 440., 44100), tone(&o, 2, 1, 440., 44100));
            assert!((20. * (l / r).log10() - 10.).abs() < 0.3 && ((l * l + r * r).sqrt() / 8000. / 2f32.sqrt() - 1.).abs() < 0.05, "{l} {r}");
        }
        // without that both are the same
        let v = packets(24, 1, 50, None, false);
        let mut d = Aac::new(&[0x2b, 0x8a, 0x08]).unwrap();
        let o = all(&mut d, &v);
        assert!(d.ch == 2 && o.chunks(2).all(|p| p[0] == p[1]) && tone(&o, 2, 1, 440., 44100) > 7900.);
    }
    /// After a jump nothing sounds that is told by packets which nobody has heard: only the lower half does, until a packet speaks for itself.
    #[test]
    fn jumps() {
        let mut v = packets(40, 1, 50, Some(7), true);
        let mut d = Aac::new(&[0xeb, 0x8a, 0x08]).unwrap();
        let whole = all(&mut d, &v);
        assert!(tone(&whole, 2, 0, sine(), 44100) > 800.);
        d.reset();
        let o = all(&mut d, &v[10..]);
        assert!(tone(&o, 2, 0, sine(), 44100) < 5. && tone(&o, 2, 0, 440., 44100) > 7900.);
        d.reset();
        v[12] = packets(40, 1, 50, Some(7), false).swap_remove(12);
        let o = all(&mut d, &v[10..]);
        assert!(tone(&o, 2, 0, sine(), 44100) > 800.);
    }
    /// Broken packets are silent or sound strange, and nothing else happens.
    #[test]
    fn broken() {
        let mut x = 1u32;
        let mut any = |n: usize| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x as usize % n };
        for (ch, ps) in [(1, Some(7)), (2, None)] {
            let v = packets(8, ch, 40, ps, false);
            let mut d = Aac::new(&[0x13, 0x80 | (ch as u8) << 3]).unwrap();
            for _ in 0..400 { let mut p = v[any(v.len())].clone(); for _ in 0..1 + any(4) { let i = any(p.len()); p[i] ^= 1 << any(8); } p.truncate(p.len() - any(4) * any(8)); let mut o = [0; 4096]; d.decode(&p, &mut o); }
            // and it goes on
            assert!((tone(&all(&mut d, &packets(24, ch, 30, ps, false)), d.ch as usize, 0, 440., 44100) / 8000. - 1.).abs() < 0.5);
        }
        for i in 0..2000 { let c: Vec<u8> = (0..i % 12).map(|_| any(256) as u8).collect(); Aac::new(&c); }
    }
    /// AAC=folder: files for tests/suite
    #[test]
    fn files() {
        let Ok(f) = std::env::var("AAC") else { return };
        let mut o = vec![];
        for p in packets(22, 1, 50, Some(11), false) { let l = p.len() + 7; o.extend([0xff, 0xf1, 0x40 | 7 << 2, 1 << 6 | (l >> 11) as u8, (l >> 3) as u8, (l as u8) << 5 | 0x1f, 0xfc]); o.extend(p); }
        std::fs::write(f + "/aac_tinggi.aac", o).unwrap();
    }
}
