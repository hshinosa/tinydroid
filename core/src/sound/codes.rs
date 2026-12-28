//! What the decoders of AAC share: bits, the highest of a byte first, and codes of different lengths.
/// Behind the end there are zeros; `pos` says that nobody should have been there.
pub struct Bits<'a> { d: &'a [u8], pub pos: usize }
impl<'a> Bits<'a> {
    pub fn new(d: &'a [u8]) -> Bits<'a> { Bits { d, pos: 0 } }
    #[inline(always)]
    pub fn peek(&self) -> u32 {
        let i = self.pos >> 3;
        let v = match self.d.get(i..i + 8) { Some(b) => u64::from_be_bytes(b.try_into().unwrap()), None => (0..8).fold(0, |v, k| v << 8 | self.d.get(i + k).copied().unwrap_or(0) as u64) };
        (v << (self.pos & 7) >> 32) as u32
    }
    #[inline(always)]
    pub fn get(&mut self, n: u32) -> u32 { if n == 0 { return 0; } let v = self.peek() >> (32 - n); self.pos += n as usize; v }
    #[inline(always)]
    pub fn bit(&mut self) -> bool { self.get(1) != 0 }
    pub fn len(&self) -> usize { self.d.len() * 8 }
    pub fn over(&self) -> bool { self.pos > self.len() }
}

const FIRST: u32 = 9;
const MORE: u32 = 1 << 31;
/// Looks at nine bits; codes that are longer have tables of their own behind that. An entry is what the code stands for and its length in the five lowest bits, or where the next table is and how many bits it is for.
pub struct Codes { t: Vec<u32> }
impl Codes {
    /// The codes for 0, 1, 2 ..., each with its length in the five lowest bits. What none of them begins with means 0.
    pub fn new(c: &[u32]) -> Codes {
        let mut t = vec![FIRST; 1 << FIRST];
        for h in 0..1 << FIRST { let n = c.iter().filter(|v| **v & 31 > FIRST && **v >> 5 >> ((**v & 31) - FIRST) == h).map(|v| (v & 31) - FIRST).max(); if let Some(n) = n { t[h as usize] = MORE | (t.len() as u32) << 5 | n; t.resize(t.len() + (1 << n), n); } }
        for (i, v) in c.iter().enumerate() {
            let (v, n) = (v >> 5, v & 31);
            let (at, all, n) = if n <= FIRST { (0, FIRST, n) } else { let e = t[(v >> (n - FIRST)) as usize]; ((e & !MORE) as usize >> 5, e & 31, n - FIRST) };
            let k = ((v & ((1 << n) - 1)) << (all - n)) as usize;
            t[at + k..at + k + (1 << (all - n))].fill((i as u32) << 5 | n);
        }
        Codes { t }
    }
    #[inline(always)]
    pub fn get(&self, b: &mut Bits) -> usize {
        let p = b.peek();
        let mut e = self.t[(p >> (32 - FIRST)) as usize];
        if e & MORE != 0 { b.pos += FIRST as usize; e = self.t[(e & !MORE) as usize / 32 + ((p << FIRST) >> (32 - (e & 31))) as usize]; }
        b.pos += (e & 31) as usize;
        e as usize >> 5
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_code() {
        use crate::sound::{aactab::*, sbrtab::*};
        let mut all: Vec<&[u32]> = vec![&STEPS, &ENV_T, &ENV_F, &ENV_BT, &ENV_BF, &ENV3_T, &ENV3_F, &ENV3_BT, &ENV3_BF, &NOISE_T, &NOISE_BT, &IID_F, &IID_T, &IID2_F, &IID2_T, &ICC_F, &ICC_T, &IPD_F, &IPD_T, &OPD_F, &OPD_T];
        for b in &BOOKS[1..] { all.push(b.code); }
        for c in all {
            let t = Codes::new(c);
            for (i, v) in c.iter().enumerate() {
                let (v, n) = (v >> 5, v & 31);
                for rest in [0, u32::MAX] { let w = ((v << (32 - n) | rest >> n) as u64) << 24 | rest as u64 & 0xffffff; let d = &w.to_be_bytes()[1..]; let mut b = Bits::new(d); assert_eq!((t.get(&mut b), b.pos), (i, n as usize)); }
            }
        }
    }
}
