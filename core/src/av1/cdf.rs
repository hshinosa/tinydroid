//! The arithmetic decoder and the chances of every symbol, which learn from what was read.
use super::tables::DATA;

/// The chances of N values. c[i]: of 32768, how likely it is one behind i. That of the last value is nothing, so its place holds how much was learned here.
#[derive(Clone, Copy)]
pub struct C<const N: usize>(pub [u16; N]);
impl<const N: usize> Default for C<N> { fn default() -> C<N> { C([0; N]) } }
/// Take the values from the table, or forget how much was learned.
trait Fill { fn fill(&mut self, d: &mut std::slice::ChunksExact<u8>); fn fresh(&mut self); }
impl<const N: usize> Fill for C<N> {
    fn fill(&mut self, d: &mut std::slice::ChunksExact<u8>) { for v in &mut self.0[..N - 1] { *v = d.next().map_or(0, |b| u16::from_le_bytes([b[0], b[1]])); } self.0[N - 1] = 0; }
    fn fresh(&mut self) { self.0[N - 1] = 0; }
}
impl<T: Fill, const N: usize> Fill for [T; N] { fn fill(&mut self, d: &mut std::slice::ChunksExact<u8>) { for t in self { t.fill(d); } } fn fresh(&mut self) { for t in self { t.fresh(); } } }
macro_rules! chances { ($(#[$m:meta])* $name:ident { $($f:ident: $t:ty),* $(,)? }) => {
    $(#[$m])* #[derive(Clone, Copy)]
    pub struct $name { $(pub $f: $t),* }
    impl $name {
        const SIZE: usize = 0 $(+ std::mem::size_of::<$t>() / 2)*;
        fn fill(&mut self, d: &mut std::slice::ChunksExact<u8>) { $(self.$f.fill(d);)* }
        pub fn fresh(&mut self) { $(self.$f.fresh();)* }
    }
    // nothing but numbers
    impl Default for $name { fn default() -> $name { unsafe { std::mem::zeroed() } } }
} }
// the order is that of tables.bin
chances!(
    /// Everything but the coefficients
    Modes {
        kf: [[C<13>; 5]; 5], ymode: [C<13>; 4], uv: [C<13>; 13], uvcfl: [C<14>; 13], angle: [C<7>; 8], copy: C<2>, part8: [C<4>; 4], part16: [C<10>; 4], part32: [C<10>; 4], part64: [C<10>; 4], part128: [C<8>; 4],
        seg: [C<8>; 3], segpred: [C<2>; 3], tx8: [C<2>; 3], tx16: [C<3>; 3], tx32: [C<3>; 3], tx64: [C<3>; 3], txsplit: [C<2>; 21], fimode: C<5>, fi: [C<2>; 22], filter: [C<3>; 16], motion: [C<3>; 22],
        newmv: [C<2>; 6], zeromv: [C<2>; 2], refmv: [C<2>; 6], cmode: [C<8>; 8], drl: [C<2>; 3], inter: [C<2>; 4], comp: [C<2>; 5], skipmode: [C<2>; 3], skip: [C<2>; 3],
        cref: [[C<2>; 3]; 3], cbwd: [[C<2>; 2]; 3], sref: [[C<2>; 6]; 3],
        // motion: the second half is for blocks that are copied within the picture
        joint: [C<4>; 2], class: [[C<11>; 2]; 2], class0: [[C<2>; 2]; 2], fr: [[C<4>; 2]; 2], fr0: [[[C<4>; 2]; 2]; 2], hp0: [[C<2>; 2]; 2], sign: [[C<2>; 2]; 2], bit: [[[C<2>; 10]; 2]; 2], hp: [[C<2>; 2]; 2],
        paly: [[C<2>; 3]; 7], paluv: [C<2>; 2], ysize: [C<7>; 7], uvsize: [C<7>; 7],
        col2: [[C<2>; 5]; 2], col3: [[C<3>; 5]; 2], col4: [[C<4>; 5]; 2], col5: [[C<5>; 5]; 2], col6: [[C<6>; 5]; 2], col7: [[C<7>; 5]; 2], col8: [[C<8>; 5]; 2],
        dq: C<4>, dlf: C<4>, dlfm: [C<4>; 4], itx1: [[C<7>; 13]; 2], itx2: [[C<5>; 13]; 3], etx1: [C<16>; 2], etx2: C<12>, etx3: [C<2>; 4],
        obmc: [C<2>; 22], ii: [C<2>; 3], ctype: [C<2>; 5], cflsign: C<8>, uref: [[C<2>; 3]; 3], iiwedge: [C<2>; 22], group: [C<2>; 6], dist: [C<2>; 6], mask: [C<2>; 22], iimode: [C<4>; 3], wedge: [C<16>; 22], cfl: [C<16>; 6],
        wiener: C<2>, sgr: C<2>, lr: C<3>,
    });
chances!(
    /// The coefficients: there are four sets to begin with, for how strong the quantizer is
    Coefs {
        zero: [[C<2>; 13]; 5], eob16: [[C<5>; 2]; 2], eob32: [[C<6>; 2]; 2], eob64: [[C<7>; 2]; 2], eob128: [[C<8>; 2]; 2], eob256: [[C<9>; 2]; 2], eob512: [C<10>; 2], eob1024: [C<11>; 2],
        more: [[[C<2>; 9]; 2]; 5], dcsign: [[C<2>; 3]; 2], last: [[[C<3>; 4]; 2]; 5], base: [[[C<4>; 42]; 2]; 5], br: [[[C<4>; 21]; 2]; 5],
    });
#[derive(Clone, Default)]
pub struct Cdfs { pub m: Modes, pub k: Coefs }
/// where they begin in the table, and where the four sets of the coefficients do
const MODES: usize = 35296;
const COEFS: usize = 40484;
impl Cdfs {
    pub fn modes(&mut self) { self.m.fill(&mut DATA[MODES..COEFS].chunks_exact(2)); }
    pub fn coefs(&mut self, q: u8) { let n = (DATA.len() - COEFS) / 4; self.k.fill(&mut DATA[COEFS + n * match q { 0..=20 => 0, 21..=60 => 1, 61..=120 => 2, _ => 3 }..][..n].chunks_exact(2)); }
    pub fn fresh(&mut self) { self.m.fresh(); self.k.fresh(); }
}
const _: () = assert!(Modes::SIZE < 1 << 13 && Coefs::SIZE < 1 << 13);

/// The arithmetic decoder of one tile
#[derive(Clone, Default)]
pub struct Sym { /* the number that is compared, in the upper 16 bits, and what follows it */ v: u64, range: u32, /* so many bits follow */ have: i32, at: usize, end: usize, /* nothing is learned */ pub still: bool }
impl Sym {
    pub fn new(d: &[u8], at: usize, end: usize, still: bool) -> Sym {
        // the first number has only 15 bits
        let mut s = Sym { v: 0, range: 1 << 15, have: -15, at, end: end.min(d.len()), still };
        s.more(d);
        s
    }
    /// All bits are kept the other way round; behind the end there are zeros.
    #[inline(always)]
    fn more(&mut self, d: &[u8]) {
        let free = 48 - self.have;
        let n = (free >> 3) as usize;
        let w = if self.at + 8 <= self.end { u64::from_be_bytes(d[self.at..self.at + 8].try_into().unwrap()) } else { let mut b = [0; 8]; if self.at < self.end { let r = &d[self.at..self.end]; b[..r.len()].copy_from_slice(r); } u64::from_be_bytes(b) };
        self.at += n;
        // so many whole bytes fit
        let w = !w >> (64 - 8 * n as u32) << (free as u32 - 8 * n as u32);
        self.v |= w;
        self.have += 8 * n as i32;
    }
    #[inline(always)]
    fn take(&mut self, d: &[u8], from: u32, to: u32) {
        self.v -= (to as u64) << 48;
        let r = from - to;
        let k = r.leading_zeros() as i32 - 16;
        self.range = r << k;
        self.v <<= k;
        self.have -= k;
        if self.have < 0 { self.more(d); }
    }
    /// One of N values
    #[inline(always)]
    pub fn sym<const N: usize>(&mut self, d: &[u8], c: &mut C<N>) -> usize {
        let c = &mut c.0;
        let (v, r) = ((self.v >> 48) as u32, self.range >> 8);
        let (mut from, mut to, mut k) = (self.range, self.range, 0);
        while k < N - 1 {
            to = (r * (c[k] >> 6) as u32 >> 1) + 4 * (N - 1 - k) as u32;
            if v >= to { break; }
            from = to;
            k += 1;
        }
        if k == N - 1 { to = 0; }
        self.take(d, from, to);
        if !self.still {
            let n = c[N - 1];
            let rate = 3 + (n > 15) as u32 + (n > 31) as u32 + if N > 3 { 2 } else { 1 };
            for i in 0..N - 1 { c[i] = if i < k { c[i] + (32768 - c[i] >> rate) } else { c[i] - (c[i] >> rate) }; }
            c[N - 1] = n + (n < 32) as u16;
        }
        k
    }
    #[inline(always)]
    pub fn bit(&mut self, d: &[u8], c: &mut C<2>) -> bool {
        let c = &mut c.0;
        let to = ((self.range >> 8) * (c[0] >> 6) as u32 >> 1) + 4;
        let one = ((self.v >> 48) as u32) < to;
        if one { self.take(d, to, 0); } else { self.take(d, self.range, to); }
        if !self.still {
            let n = c[1];
            let rate = 4 + (n > 15) as u32 + (n > 31) as u32;
            c[0] = if one { c[0] + (32768 - c[0] >> rate) } else { c[0] - (c[0] >> rate) };
            c[1] = n + (n < 32) as u16;
        }
        one
    }
    /// Without a table: one bit, both are as likely
    #[inline(always)]
    pub fn half(&mut self, d: &[u8]) -> bool {
        let to = ((self.range >> 8) << 7) + 4;
        let one = ((self.v >> 48) as u32) < to;
        if one { self.take(d, to, 0); } else { self.take(d, self.range, to); }
        one
    }
    pub fn num(&mut self, d: &[u8], n: u32) -> u32 { (0..n).fold(0, |a, _| a << 1 | self.half(d) as u32) }
    /// One of n values, all as likely
    pub fn even(&mut self, d: &[u8], n: u32) -> u32 {
        let w = 32 - n.leading_zeros();
        let m = (1 << w) - n;
        let v = self.num(d, w - 1);
        if v < m { v } else { (v << 1) - m + self.half(d) as u32 }
    }
    /// With chances that are only worth something here: how likely one is, of 32768
    pub fn odds(&mut self, d: &[u8], one: u16) -> bool { let still = std::mem::replace(&mut self.still, true); let b = self.bit(d, &mut C([one, 0])); self.still = still; b }
}
