//! What entropy.rs reads, written: bits, Exp-Golomb codes, the words of CAVLC, and NAL units around them.
use super::tables::*;

#[derive(Default)]
pub struct Put { d: Vec<u8>, a: u64, /* bits in `a` */ n: u32 }
impl Put {
    #[inline(always)] pub fn u(&mut self, v: u32, n: u32) {
        debug_assert!(n == 32 || v >> n == 0);
        self.a = self.a << n | v as u64;
        self.n += n;
        if self.n >= 32 { self.n -= 32; self.d.extend_from_slice(&((self.a >> self.n) as u32).to_be_bytes()); }
    }
    #[inline(always)] pub fn ue(&mut self, v: u32) { let n = 32 - (v + 1).leading_zeros(); if n > 16 { self.u(0, n - 1); self.u(v + 1, n); } else { self.u(v + 1, 2 * n - 1); } }
    #[inline(always)] pub fn se(&mut self, v: i32) { self.ue(number(v)); }
    pub fn bits(&self) -> usize { self.d.len() * 8 + self.n as usize }
    /// Put it into `o` as a NAL unit, with a start code and what keeps start codes out of its contents. Nothing is left here.
    pub fn unit(&mut self, head: u8, o: &mut Vec<u8>) {
        self.u(1, 1);
        let pad = (8 - self.n % 8) % 8;
        self.u(0, pad);
        while self.n > 0 { self.n -= 8; self.d.push((self.a >> self.n) as u8); }
        o.reserve(self.d.len() + 8);
        o.extend([0, 0, 0, 1, head]);
        let (d, mut from, mut i) = (&self.d[..], 0, 0);
        while i + 2 < d.len() {
            // two zeros need one of them at an odd place
            if d[i + 1] != 0 { i += 2; continue; }
            if d[i] == 0 && d[i + 2] <= 3 { o.extend(&d[from..i + 2]); o.push(3); from = i + 2; i += 2; } else { i += 1; }
        }
        o.extend(&d[from..]);
        self.d.clear();
        self.a = 0;
    }
}
/// The number of a number with a sign (table 9-3)
#[inline(always)] fn number(v: i32) -> u32 { if v > 0 { 2 * v as u32 - 1 } else { (-2 * v) as u32 } }
/// How many bits `ue` and `se` need
#[inline(always)] pub fn ue_bits(v: u32) -> u32 { 63 - 2 * (v + 1).leading_zeros() }
#[inline(always)] pub fn se_bits(v: i32) -> u32 { ue_bits(number(v)) }

type Word = (u16, u8);
/// The words of a table as numbers and their lengths
const fn words<const N: usize, const M: usize>(t: [&str; N]) -> [[Word; M]; N] {
    let mut o = [[(0, 0); M]; N];
    let mut c = 0;
    while c < N {
        let s = t[c].as_bytes();
        let (mut i, mut k) = (0, 0);
        while i < s.len() { if s[i] == b' ' { k += 1; } else { o[c][k].0 = o[c][k].0 << 1 | (s[i] - b'0') as u16; o[c][k].1 += 1; } i += 1; }
        c += 1;
    }
    o
}
static TOKEN: [[Word; 62]; 4] = words(TOKEN_WORDS);
static ZERO: [[Word; 16]; 18] = words(ZERO_WORDS);
static RUN: [[Word; 15]; 7] = words(RUN_WORDS);
/// No level is greater than this: what is written with the longest word that Baseline knows.
pub const MOST: i32 = 2000;
/// Write a block of coefficients, `z` in the order of the scan, all of them. `near`: how many its neighbours have, or 64 for the DC of chroma. The answer is how many it has.
pub fn block(b: &mut Put, z: &[i16], near: u8) -> u8 {
    // levels from the last one to the first one, and the zeros before each
    let (mut l, mut gap) = ([0i32; 16], [0u8; 16]);
    let (mut n, mut run) = (0, 0u8);
    for v in z { if *v == 0 { run += 1; } else { l[n] = *v as i32; gap[n] = run; n += 1; run = 0; } }
    let class = match near { 0 | 1 => 0, 2 | 3 => 1, 4..=7 => 2, 64 => 3, _ => 4 };
    if n == 0 { if class == 4 { b.u(3, 6); } else { let w = TOKEN[class][0]; b.u(w.0 as u32, w.1 as u32); } return 0; }
    let zeros = z.len() - n - run as usize;
    let ones = l[..n].iter().rev().take(3).take_while(|v| v.abs() == 1).count();
    if class == 4 { b.u((n as u32 - 1) << 2 | ones as u32, 6); } else { let w = TOKEN[class][if n < 3 { n * (n + 1) / 2 } else { 4 * n - 6 } + ones]; b.u(w.0 as u32, w.1 as u32); }
    let mut signs = 0;
    for v in l[n - ones..n].iter().rev() { signs = signs << 1 | (*v < 0) as u32; }
    if ones > 0 { b.u(signs, ones as u32); }
    let mut s = (n > 10 && ones < 3) as u32;
    for (i, v) in l[..n - ones].iter().rev().enumerate() {
        let mut c = (v.unsigned_abs() - 1) * 2 + (*v < 0) as u32;
        // it is known to be more than one
        if i == 0 && ones < 3 { c -= 2; }
        if s == 0 {
            if c < 14 { b.u(1, c + 1); } else if c < 30 { b.u(1, 15); b.u(c - 14, 4); } else { b.u(1, 16); b.u(c - 30, 12); }
            s = 1;
        } else if c < 15 << s { b.u(1, (c >> s) + 1); b.u(c & ((1 << s) - 1), s); } else { b.u(1, 16); b.u(c - (15 << s), 12); }
        if v.unsigned_abs() > 3 << (s - 1) && s < 6 { s += 1; }
    }
    if n < z.len() { let w = ZERO[if class == 3 { 14 + n } else { n - 1 }][zeros]; b.u(w.0 as u32, w.1 as u32); }
    let mut left = zeros;
    for g in gap[1..n].iter().rev() {
        if left == 0 { break; }
        let w = RUN[left.min(7) - 1][*g as usize];
        b.u(w.0 as u32, w.1 as u32);
        left -= *g as usize;
    }
    n as u8
}
