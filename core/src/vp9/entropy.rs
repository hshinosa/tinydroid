//! How a picture is packed: the arithmetic decoder, and the probabilities with which it reads. They
//! come from the headers, and at the end of a picture they move towards what was really there.
use super::tables as t;

/// The arithmetic decoder. The bytes are not its own: whoever asks brings them.
#[derive(Clone, Default)]
pub struct Bool { v: u64, n: i32, r: u32, at: usize, end: usize }
impl Bool {
    /// Begin with the bytes from `at` to `end`.
    pub fn new(d: &[u8], at: usize, end: usize) -> Option<Bool> {
        if at >= end || end > d.len() { return None; }
        let mut b = Bool { v: 0, n: 0, r: 255, at, end };
        if b.bit(d, 128) { None } else { Some(b) }
    }
    /// Behind the end there are zeros.
    #[cold]
    fn fill(&mut self, d: &[u8]) {
        if self.at + 8 <= self.end {
            let k = (63 - self.n) >> 3;
            self.v |= u64::from_be_bytes(d[self.at..self.at + 8].try_into().unwrap()) >> self.n;
            self.at += k as usize;
            self.n += k * 8;
            // of the last byte only a part may have come in: it comes again
            self.v &= !0 << (64 - self.n);
            return;
        }
        while self.n <= 56 { if self.at < self.end { self.v |= (d[self.at] as u64) << (56 - self.n); self.at += 1; } self.n += 8; }
    }
    /// One bit that is 0 with a probability of p/256
    #[inline(always)]
    pub fn bit(&mut self, d: &[u8], p: u8) -> bool {
        if self.n < 8 { self.fill(d); }
        let s = 1 + ((self.r - 1) * p as u32 >> 8);
        let big = (s as u64) << 56;
        let b = self.v >= big;
        if b { self.r -= s; self.v -= big; } else { self.r = s; }
        let k = self.r.leading_zeros() - 24;
        self.r <<= k;
        self.v <<= k;
        self.n -= k as i32;
        b
    }
    /// A number of n bits
    pub fn lit(&mut self, d: &[u8], n: u32) -> u32 { (0..n).fold(0, |a, _| a << 1 | self.bit(d, 128) as u32) }
    #[inline(always)]
    pub fn tree(&mut self, d: &[u8], tree: &[i8], p: &[u8]) -> usize {
        let mut n = 0;
        loop { let k = tree[n + self.bit(d, p[n >> 1]) as usize]; if k <= 0 { return -k as usize; } n = k as usize; }
    }
}

// trees: more than nothing is a place in the tree, the others are values
pub const PART: [i8; 6] = [0, 2, -1, 4, -2, -3];
pub const INTRA: [i8; 18] = [0, 2, -9, 4, -1, 6, 8, 12, -2, 10, -4, -5, -3, 14, -8, 16, -6, -7];
pub const SEG: [i8; 14] = [2, 4, 6, 8, 10, 12, 0, -1, -2, -3, -4, -5, -6, -7];
pub const TX: [[i8; 6]; 4] = [[0; 6], [0, -1, 0, 0, 0, 0], [0, 2, -1, -2, 0, 0], [0, 2, -1, 4, -2, -3]];
/// nearest, near, nothing, new
pub const INTER: [i8; 6] = [-2, 2, 0, 4, -1, -3];
pub const FILT: [i8; 4] = [0, 2, -1, -2];
pub const FOUR: [i8; 6] = [0, 2, -1, 4, -2, -3];
pub const CLASS: [i8; 20] = [0, 2, -1, 4, 6, 8, -2, -3, 10, 12, -4, -5, -6, 14, 16, 18, -7, -8, -9, -10];

#[derive(Clone)]
pub struct Probs {
    pub coef: [[[[[[u8; 3]; 6]; 6]; 2]; 2]; 4], pub skip: [u8; 3], pub tx: [[[u8; 3]; 2]; 4],
    pub inter: [u8; 4], pub comp: [u8; 5], pub cref: [u8; 5], pub sref: [[u8; 2]; 5], pub modes: [[u8; 3]; 7], pub filt: [[u8; 2]; 4],
    pub y: [[u8; 9]; 4], pub uv: [[u8; 9]; 10], pub part: [[u8; 3]; 16],
    pub joint: [u8; 3], pub sign: [u8; 2], pub class: [[u8; 10]; 2], pub class0: [u8; 2], pub bits: [[u8; 10]; 2], pub fr0: [[[u8; 3]; 2]; 2], pub fr: [[u8; 3]; 2], pub hp0: [u8; 2], pub hp: [u8; 2],
}
impl Default for Probs {
    fn default() -> Probs {
        Probs {
            coef: t::COEF, skip: t::SKIP, tx: [[[0; 3]; 2], [[100, 0, 0], [66, 0, 0]], [[20, 152, 0], [15, 101, 0]], [[3, 136, 37], [5, 52, 13]]],
            inter: t::INTER, comp: t::COMP, cref: t::CREF, sref: t::SREF, modes: t::MODES, filt: t::FILT, y: t::Y, uv: t::UV, part: t::PART,
            joint: t::JOINT, sign: t::SIGN, class: t::CLASS, class0: t::CLASS0, bits: t::BITS, fr0: t::FR0, fr: t::FR, hp0: t::HP0, hp: t::HP,
        }
    }
}
/// How often each value was read
#[derive(Clone, Default)]
pub struct Counts {
    /// nothing, one, more; and if there was another one at all
    pub coef: [[[[[[u32; 3]; 6]; 6]; 2]; 2]; 4], pub more: [[[[[[u32; 2]; 6]; 6]; 2]; 2]; 4], pub skip: [[u32; 2]; 3], pub tx: [[[u32; 4]; 2]; 4],
    pub inter: [[u32; 2]; 4], pub comp: [[u32; 2]; 5], pub cref: [[u32; 2]; 5], pub sref: [[[u32; 2]; 2]; 5], pub modes: [[u32; 4]; 7], pub filt: [[u32; 3]; 4],
    pub y: [[u32; 10]; 4], pub uv: [[u32; 10]; 10], pub part: [[u32; 4]; 16],
    pub joint: [u32; 4], pub sign: [[u32; 2]; 2], pub class: [[u32; 11]; 2], pub class0: [[u32; 2]; 2], pub bits: [[[u32; 2]; 10]; 2], pub fr0: [[[u32; 4]; 2]; 2], pub fr: [[u32; 4]; 2], pub hp0: [[u32; 2]; 2], pub hp: [[u32; 2]; 2],
}

/// Which references two at once are made of: the one that is always there, the two others
#[derive(Clone, Copy, Default)]
pub struct Pair { pub fixed: i8, pub other: [i8; 2] }
/// The second header, which is packed itself
#[derive(Clone, Default)]
pub struct Packed { /* 4: every block says it */ pub tx: u8, /* one reference, two, or every block says it */ pub refs: u8, pub pair: Pair }

fn change(b: &mut Bool, d: &[u8], p: &mut u8) {
    if !b.bit(d, 252) { return; }
    let k = if b.lit(d, 1) == 0 { b.lit(d, 4) } else if b.lit(d, 1) == 0 { b.lit(d, 4) + 16 } else if b.lit(d, 1) == 0 { b.lit(d, 5) + 32 } else { let v = b.lit(d, 7); if v < 65 { v + 64 } else { (v << 1) - 1 + b.lit(d, 1) } };
    let (v, m) = (t::INV_MAP[k.min(254) as usize] as i32, *p as i32 - 1);
    let near = |v: i32, m: i32| if v > 2 * m { v } else if v & 1 != 0 { m - (v + 1 >> 1) } else { m + (v >> 1) };
    *p = if m << 1 <= 255 { 1 + near(v, m) } else { 255 - near(v, 254 - m) } as u8;
}
fn motion(b: &mut Bool, d: &[u8], p: &mut u8) { if b.bit(d, 252) { *p = (b.lit(d, 7) << 1 | 1) as u8; } }

/// Read the second header, `d` and nothing else, which changes the probabilities.
pub fn packed(d: &[u8], p: &mut Probs, lossless: bool, intra: bool, any: bool, hp: bool, bias: [bool; 4]) -> Option<Packed> {
    let b = &mut Bool::new(d, 0, d.len())?;
    let mut h = Packed::default();
    if !lossless { h.tx = b.lit(d, 2) as u8; if h.tx == 3 { h.tx += b.lit(d, 1) as u8; } }
    if h.tx == 4 { for s in 1..4 { for i in 0..2 { for j in 0..s { change(b, d, &mut p.tx[s][i][j]); } } } }
    for s in 0..=h.tx.min(3) as usize {
        if b.lit(d, 1) == 0 { continue; }
        for x in p.coef[s].iter_mut().flatten() { for (k, x) in x.iter_mut().enumerate() { for x in x[..if k == 0 { 3 } else { 6 }].iter_mut().flatten() { change(b, d, x); } } }
    }
    for x in &mut p.skip { change(b, d, x); }
    if intra { return Some(h); }
    for x in p.modes.iter_mut().flatten() { change(b, d, x); }
    if any { for x in p.filt.iter_mut().flatten() { change(b, d, x); } }
    for x in &mut p.inter { change(b, d, x); }
    if bias[2] != bias[1] || bias[3] != bias[1] {
        if b.lit(d, 1) != 0 { h.refs = 1 + b.lit(d, 1) as u8; }
        h.pair = if bias[1] == bias[2] { Pair { fixed: 3, other: [1, 2] } } else if bias[1] == bias[3] { Pair { fixed: 2, other: [1, 3] } } else { Pair { fixed: 1, other: [2, 3] } };
    }
    if h.refs == 2 { for x in &mut p.comp { change(b, d, x); } }
    if h.refs != 1 { for x in p.sref.iter_mut().flatten() { change(b, d, x); } }
    if h.refs != 0 { for x in &mut p.cref { change(b, d, x); } }
    for x in p.y.iter_mut().flatten() { change(b, d, x); }
    for x in p.part.iter_mut().flatten() { change(b, d, x); }
    for x in &mut p.joint { motion(b, d, x); }
    for i in 0..2 {
        motion(b, d, &mut p.sign[i]);
        for x in &mut p.class[i] { motion(b, d, x); }
        motion(b, d, &mut p.class0[i]);
        for x in &mut p.bits[i] { motion(b, d, x); }
    }
    for i in 0..2 { for x in p.fr0[i].iter_mut().flatten().chain(&mut p.fr[i]) { motion(b, d, x); } }
    if hp { for i in 0..2 { motion(b, d, &mut p.hp0[i]); motion(b, d, &mut p.hp[i]); } }
    Some(h)
}

/// Between the old probability and what was counted, nearer to that the more there was
fn merge(p: &mut u8, a: u32, b: u32, full: u32, most: u32) {
    let n = a as u64 + b as u64;
    if n == 0 { return; }
    let seen = ((a as u64 * 256 + (n >> 1)) / n).clamp(1, 255) as u32;
    let f = most * n.min(full as u64) as u32 / full;
    *p = (*p as u32 * (256 - f) + seen * f + 128 >> 8) as u8;
}
fn two(p: &mut u8, c: &[u32; 2]) { merge(p, c[0], c[1], 20, 128); }
fn tree(tr: &[i8], i: usize, p: &mut [u8], c: &[u32]) -> u32 {
    let mut n = [0; 2];
    for k in 0..2 { let s = tr[i + k]; n[k] = if s <= 0 { c[-s as usize] } else { tree(tr, s as usize, p, c) }; }
    merge(&mut p[i >> 1], n[0], n[1], 20, 128);
    n[0] + n[1]
}
/// The probabilities of the coefficients after a picture; `p` are those from before it.
pub fn learn_coefs(p: &mut Probs, c: &Counts, most: u32) {
    for s in 0..4 { for i in 0..2 { for j in 0..2 { for k in 0..6 { for l in 0..if k == 0 { 3 } else { 6 } {
        let (p, n, m) = (&mut p.coef[s][i][j][k][l], &c.coef[s][i][j][k][l], &c.more[s][i][j][k][l]);
        merge(&mut p[0], m[0], m[1], 24, most);
        merge(&mut p[1], n[0], n[1] + n[2], 24, most);
        merge(&mut p[2], n[1], n[2], 24, most);
    } } } } }
}
/// All the others
pub fn learn(p: &mut Probs, c: &Counts, any: bool, tx: bool, hp: bool) {
    for i in 0..4 { two(&mut p.inter[i], &c.inter[i]); tree(&INTRA, 0, &mut p.y[i], &c.y[i]); }
    for i in 0..5 { two(&mut p.comp[i], &c.comp[i]); two(&mut p.cref[i], &c.cref[i]); for j in 0..2 { two(&mut p.sref[i][j], &c.sref[i][j]); } }
    for i in 0..7 { tree(&INTER, 0, &mut p.modes[i], &c.modes[i]); }
    for i in 0..10 { tree(&INTRA, 0, &mut p.uv[i], &c.uv[i]); }
    for i in 0..16 { tree(&PART, 0, &mut p.part[i], &c.part[i]); }
    for i in 0..3 { two(&mut p.skip[i], &c.skip[i]); }
    if any { for i in 0..4 { tree(&FILT, 0, &mut p.filt[i], &c.filt[i]); } }
    if tx { for s in 1..4 { for i in 0..2 { tree(&TX[s][..s * 2], 0, &mut p.tx[s][i], &c.tx[s][i]); } } }
    tree(&FOUR, 0, &mut p.joint, &c.joint);
    for i in 0..2 {
        two(&mut p.sign[i], &c.sign[i]);
        tree(&CLASS, 0, &mut p.class[i], &c.class[i]);
        two(&mut p.class0[i], &c.class0[i]);
        for j in 0..10 { two(&mut p.bits[i][j], &c.bits[i][j]); }
        for j in 0..2 { tree(&FOUR, 0, &mut p.fr0[i][j], &c.fr0[i][j]); }
        tree(&FOUR, 0, &mut p.fr[i], &c.fr[i]);
        if hp { two(&mut p.hp0[i], &c.hp0[i]); two(&mut p.hp[i], &c.hp[i]); }
    }
}
