// Parts follow libopus (BSD-3-Clause), see NOTICE
//! The numbers in a packet of Opus: a range coder from the front, plain bits from the back.
pub struct Ec<'a> { d: &'a [u8], back: usize, win: u32, have: u32, pub total: i32, at: usize, pub rng: u32, rem: u32, val: u32, pub bad: bool }
/// What stands in the same place whether somebody writes or reads it: who reads does not look at `v`.
pub trait Coder {
    /// True once in 2^p times
    fn flag(&mut self, v: bool, p: u32) -> bool;
    /// One of `ft`
    fn number(&mut self, v: u32, ft: u32) -> u32;
}
impl Coder for Ec<'_> { fn flag(&mut self, _: bool, p: u32) -> bool { self.logp(p) } fn number(&mut self, _: u32, ft: u32) -> u32 { self.uint(ft) } }
impl Coder for Out { fn flag(&mut self, v: bool, p: u32) -> bool { self.logp(v, p); v } fn number(&mut self, v: u32, ft: u32) -> u32 { self.uint(v, ft); v } }
fn ilog(v: u32) -> i32 { 32 - v.leading_zeros() as i32 }
fn eighths(total: i32, rng: u32) -> i32 {
    const C: [u32; 8] = [35733, 38967, 42495, 46340, 50535, 55109, 60097, 65535];
    let l = ilog(rng);
    let r = rng >> (l - 16);
    let mut b = (r >> 12) - 8;
    b += (r > C[b as usize]) as u32;
    (total << 3) - ((l << 3) + b as i32)
}
impl<'a> Ec<'a> {
    pub fn new(d: &'a [u8]) -> Ec<'a> {
        let mut e = Ec { d, back: 0, win: 0, have: 0, total: 9, at: 0, rng: 128, rem: 0, val: 0, bad: false };
        e.rem = e.byte();
        e.val = 127 - (e.rem >> 1);
        e.norm();
        e
    }
    pub fn size(&self) -> usize { self.d.len() }
    /// The last `n` bytes belong to somebody else.
    pub fn shrink(&mut self, n: usize) { self.d = &self.d[..self.d.len() - n]; }
    fn byte(&mut self) -> u32 { let b = self.d.get(self.at).copied().unwrap_or(0); if self.at < self.d.len() { self.at += 1; } b as u32 }
    fn norm(&mut self) {
        while self.rng <= 1 << 23 {
            self.total += 8;
            self.rng <<= 8;
            let s = self.rem;
            self.rem = self.byte();
            let s = (s << 8 | self.rem) >> 1;
            self.val = (self.val << 8).wrapping_add(255 & !s) & 0x7fff_ffff;
        }
    }
    pub fn tell(&self) -> i32 { self.total - ilog(self.rng) }
    /// In eighths of a bit
    pub fn frac(&self) -> i32 { eighths(self.total, self.rng) }
    /// Where in 0..ft it is; `update` has to follow
    pub fn decode(&mut self, ft: u32) -> (u32, u32) { let e = self.rng / ft; (ft - (self.val / e + 1).min(ft), e) }
    pub fn update(&mut self, e: u32, fl: u32, fh: u32, ft: u32) { let s = e.wrapping_mul(ft - fh); self.val = self.val.wrapping_sub(s); self.rng = if fl > 0 { e * (fh - fl) } else { self.rng - s }; self.norm(); }
    pub fn logp(&mut self, p: u32) -> bool { let s = self.rng >> p; let r = self.val < s; if r { self.rng = s; } else { self.val -= s; self.rng -= s; } self.norm(); r }
    pub fn icdf(&mut self, t: &[u8], bits: u32) -> usize {
        let r = self.rng >> bits;
        let (mut s, mut k) = (self.rng, 0);
        loop { let was = s; s = r * t[k] as u32; if self.val >= s { self.val -= s; self.rng = was - s; self.norm(); return k; } k += 1; }
    }
    pub fn uint(&mut self, ft: u32) -> u32 {
        let n = ft - 1;
        let b = ilog(n);
        if b > 8 {
            let b = (b - 8) as u32;
            let f = (n >> b) + 1;
            let (s, e) = self.decode(f);
            self.update(e, s, s + 1, f);
            let t = s << b | self.bits(b);
            if t <= n { t } else { self.bad = true; n }
        } else { let (s, e) = self.decode(ft); self.update(e, s, s + 1, ft); s }
    }
    pub fn bits(&mut self, n: u32) -> u32 {
        while self.have < n { let b = if self.back < self.d.len() { self.back += 1; self.d[self.d.len() - self.back] } else { 0 }; self.win |= (b as u32) << self.have; self.have += 8; }
        let r = self.win & ((1u32 << n) - 1);
        self.win >>= n;
        self.have -= n;
        self.total += n as i32;
        r
    }
    pub fn laplace(&mut self, fs: u32, decay: i32) -> i32 {
        let (mut fs, mut v, mut fl) = (fs, 0i32, 0u32);
        let e = self.rng >> 15;
        let fm = (1 << 15) - (self.val / e + 1).min(1 << 15);
        if fm >= fs {
            v = 1;
            fl = fs;
            fs = (((32768 - 32 - fs) as i64 * (16384 - decay) as i64) >> 15) as u32 + 1;
            while fs > 1 && fm >= fl + 2 * fs { fs *= 2; fl += fs; fs = (((fs - 2) as i64 * decay as i64) >> 15) as u32 + 1; v += 1; }
            if fs <= 1 { let di = (fm - fl) >> 1; v += di as i32; fl += 2 * di; }
            if fm < fl + fs { v = -v; } else { fl += fs; }
        }
        self.update(e, fl, (fl + fs).min(32768), 32768);
        v
    }
}

/// The same for somebody who writes a packet of a size that is known from the beginning
pub struct Out { d: Vec<u8>, at: usize, back: usize, win: u32, have: u32, total: i32, rng: u32, val: u32, /* the last byte, which may still get one more, and how many of 255 follow it */ rem: Option<u32>, more: u32 }
impl Out {
    pub fn new(size: usize) -> Out { Out { d: vec![0; size], at: 0, back: 0, win: 0, have: 0, total: 33, rng: 1 << 31, val: 0, rem: None, more: 0 } }
    pub fn tell(&self) -> i32 { self.total - ilog(self.rng) }
    pub fn frac(&self) -> i32 { eighths(self.total, self.rng) }
    /// (whoever asks beforehand whether there is room never writes further than the end)
    fn byte(&mut self, b: u32) { if self.at + self.back < self.d.len() { self.d[self.at] = b as u8; self.at += 1; } }
    fn tail(&mut self, b: u32) { if self.at + self.back < self.d.len() { self.back += 1; let n = self.d.len() - self.back; self.d[n] = b as u8; } }
    fn carry(&mut self, c: u32) {
        if c == 255 { self.more += 1; return; }
        let up = c >> 8;
        if let Some(r) = self.rem { self.byte(r + up); }
        for _ in 0..std::mem::take(&mut self.more) { self.byte(255 + up & 255); }
        self.rem = Some(c & 255);
    }
    fn norm(&mut self) { while self.rng <= 1 << 23 { self.carry(self.val >> 23); self.val = self.val << 8 & 0x7fff_ffff; self.rng <<= 8; self.total += 8; } }
    pub fn encode(&mut self, fl: u32, fh: u32, ft: u32) { self.part(self.rng / ft, fl, fh, ft); }
    fn part(&mut self, r: u32, fl: u32, fh: u32, ft: u32) { if fl > 0 { self.val += self.rng - r * (ft - fl); self.rng = r * (fh - fl); } else { self.rng -= r * (ft - fh); } self.norm(); }
    pub fn logp(&mut self, v: bool, p: u32) { let s = self.rng >> p; self.rng -= s; if v { self.val += self.rng; self.rng = s; } self.norm(); }
    pub fn icdf(&mut self, k: usize, t: &[u8], bits: u32) { let r = self.rng >> bits; if k > 0 { self.val += self.rng - r * t[k - 1] as u32; self.rng = r * (t[k - 1] - t[k]) as u32; } else { self.rng -= r * t[0] as u32; } self.norm(); }
    pub fn uint(&mut self, v: u32, ft: u32) {
        let n = ft - 1;
        let b = ilog(n);
        if b > 8 { let b = (b - 8) as u32; self.encode(v >> b, (v >> b) + 1, (n >> b) + 1); self.bits(v & ((1 << b) - 1), b); } else { self.encode(v, v + 1, ft); }
    }
    pub fn bits(&mut self, v: u32, n: u32) {
        while self.have + n > 32 { let w = self.win; self.tail(w & 255); self.win >>= 8; self.have -= 8; }
        self.win |= v << self.have;
        self.have += n;
        self.total += n as i32;
    }
    /// A step from what was expected, more seldom the bigger it is; answers the one that could be written.
    pub fn laplace(&mut self, v: i32, fs: u32, decay: i32) -> i32 {
        let (mut fl, mut f, mut v) = (0, fs, v);
        if v != 0 {
            let s = -((v < 0) as i32);
            let n = v.abs();
            fl = fs;
            f = ((32768 - 32 - fs as i32) * (16384 - decay) >> 15) as u32;
            let mut i = 1;
            while f > 0 && i < n { f *= 2; fl += f + 2; f = (f as i32 * decay >> 15) as u32; i += 1; }
            if f == 0 { let most = (32768 - fl as i32 - s) >> 1; let d = (n - i).min(most - 1); fl += (2 * d + 1 + s) as u32; f = 1.min(32768 - fl); v = (i + d + s) ^ s; } else { f += 1; if s == 0 { fl += f; } }
        }
        self.part(self.rng >> 15, fl, fl + f, 32768);
        v
    }
    pub fn done(mut self) -> Vec<u8> {
        // as few bits as say where in the range it is
        let mut l = 32 - ilog(self.rng);
        let mut m = 0x7fff_ffffu32 >> l;
        let mut end = (self.val + m) & !m;
        if end | m >= self.val + self.rng { l += 1; m >>= 1; end = (self.val + m) & !m; }
        while l > 0 { self.carry(end >> 23); end = end << 8 & 0x7fff_ffff; l -= 8; }
        if self.rem.is_some() || self.more > 0 { self.carry(0); }
        while self.have >= 8 { let w = self.win; self.tail(w & 255); self.win >>= 8; self.have -= 8; }
        if self.have > 0 {
            let (n, k) = (self.d.len(), self.back + 1);
            // (it may share its byte with the end of the front)
            if k <= n { if self.at + self.back >= n && -l < self.have as i32 { self.win &= (1 << -l) - 1; } self.d[n - k] |= self.win as u8; }
        }
        self.d
    }
}
