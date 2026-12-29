//! What is not a number, inside of translated code. An instruction that has raised the alarm again and again (`Jit::alarm`) runs with
//! "invalid operation" masked from then on, and where its result is no number the lanes get what an Arm has there, as `fpu` says it:
//! the first operand that is loud, else the first that is quiet, made quiet; if none of them is, the number that stands for nothing
//! (or 2 or 3 for infinity times nothing in the steps of approximations). None of that happens with ordinary numbers.
use super::super::cpu::Cpu;
use super::gen::*;
use super::vec::Op;
use super::x86::*;
use std::mem::offset_of;

/// The operation and where its operands are, which nobody has changed yet
#[derive(Clone, Copy)]
pub enum What {
    Two(Rm, Rm),
    Root(Rm),
    /// a + n * m, with these two negated or not
    Fused { a: Rm, n: Rm, m: Rm, na: bool, nn: bool },
    /// 2 - n * m, or (3 - n * m) / 2 before it is halved
    Step { n: Rm, m: Rm, half: bool },
}
/// A place where a result may be none: the jump there, where it goes on, which register has the result, and which lanes count
#[derive(Clone, Copy)]
pub struct Repair { from: usize, back: usize, x: u8, dbl: bool, lanes: [u64; 2], what: What, over: Option<usize> }

const AND: Op = (P66, 1, 0xdb);
const ANDN: Op = (P66, 1, 0xdf);
const OR: Op = (P66, 1, 0xeb);
const XOR: Op = (P66, 1, 0xef);
const UNORD: u8 = 3;
const ORD: u8 = 7;

impl Gen {
    fn ldmxcsr(&mut self, m: Rm) { if self.a.avx { self.a.vex(N, 1, 0xae, false, 2, 0, m, 0); } else { self.a.sse(N, 1, 0xae, false, 2, m, 0); } }
    /// No alarm from here to `unmasked`
    pub fn masked(&mut self) { let k = self.a.lit([0x1f80; 2]); self.ldmxcsr(k); }
    pub fn unmasked(&mut self) { self.ldmxcsr(Rm::M(at(RBP, offset_of!(Cpu, mx) as i32 - BIAS))); }
    /// Is any lane of `test` none? Then somebody has to see to the result in x. `half`: only the lower 8 bytes count.
    pub fn repair(&mut self, vec: bool, dbl: bool, test: u8, x: u8, what: What) { self.repair_(vec, false, dbl, test, x, what) }
    /// The same for fused operations and the like, which are not masked as a whole: what is quietly none raises no alarm, and is common
    pub fn fused(&mut self, half: bool, dbl: bool, x: u8, what: What) { let vec = half || self.i >> 28 & 1 == 0; if self.careful { return self.check(vec, dbl, x); } self.repair_(vec, half, dbl, x, x, what) }
    fn repair_(&mut self, vec: bool, half: bool, dbl: bool, test: u8, x: u8, what: What) {
        self.clob();
        let from = if vec {
            self.x3i((if dbl { P66 } else { N }, 1, 0xc2), 3, test, test, UNORD);
            if self.a.avx { self.a.vex(N, 1, 0x50, false, RAX, 0, Rm::R(3), 0); } else { self.a.sse(N, 1, 0x50, false, RAX, 3, 0); }
            self.a.test(false, RAX, RAX);
            self.a.jcc_(NE)
        } else { self.x2((if dbl { P66 } else { N }, 1, 0x2e), test, test); self.a.jcc_(P_) };
        let q = self.i >> 30 & 1 != 0;
        let lanes = if !vec { [if dbl { !0 } else { 0xffff_ffff }, 0] } else { [!0, if half || !q { 0 } else { !0 }] };
        let over = if matches!(what, What::Step { half: true, .. }) { Some(self.later_at()) } else { None };
        self.repairs.push(Repair { from, back: self.a.len(), x, dbl, lanes, what, over });
    }
    pub fn write_repairs(&mut self) {
        for r in std::mem::take(&mut self.repairs) { self.write_repair(r); }
    }
    fn write_repair(&mut self, r: Repair) {
        let Repair { from, back, x, dbl, lanes, what, over } = r;
        self.a.to(from);
        self.masked();
        // the operands in the order in which they are asked, negated or not; what comes out if none of them is none
        let (two, three) = (if dbl { 2f64.to_bits() } else { 0x4000_0000_4000_0000 }, if dbl { 3f64.to_bits() } else { 0x4040_0000_4040_0000 });
        let none = if dbl { 0x7ff8_0000_0000_0000 } else { 0x7fc0_0000_7fc0_0000u64 };
        let (ops, made): (Vec<(Rm, bool)>, u64) = match what {
            What::Two(a, b) => (vec![(a, false), (b, false)], none),
            What::Root(a) => (vec![(a, false)], none),
            What::Fused { a, n, m, na, nn } => (vec![(a, na), (n, nn), (m, false)], none),
            What::Step { n, m, half } => (vec![(n, true), (m, false)], if half { three } else { two }),
        };
        debug_assert!(ops.iter().all(|o| o.0 != Rm::R(x)));
        // four registers that have nothing to do with this, and put back afterwards
        let used = |k: u8| k == x || ops.iter().any(|o| o.0 == Rm::R(k));
        let s: Vec<u8> = (0..16).filter(|k| !used(*k)).take(4).collect();
        let (v, m, t, u) = (s[0], s[1], s[2], s[3]);
        self.a.alu_i(SUB, true, RSP, 64);
        for (k, h) in s.iter().enumerate() { self.vmovu_store(at(RSP, k as i32 * 16), *h); }
        let bits = |v: u64| if dbl { [v; 2] } else { [v | v << 32; 2] };
        let quiet = self.a.lit(bits(if dbl { 1 << 51 } else { 1 << 22 }));
        let sign = self.a.lit(bits(if dbl { 1 << 63 } else { 1 << 31 }));
        let lanes = self.a.lit(lanes);
        let made = self.a.lit([made; 2]);
        let cmp = (if dbl { P66 } else { N }, 1, 0xc2);
        let load = |g: &mut Gen, to: u8, (s, neg): (Rm, bool)| { g.movv(to, s); if neg { g.x3(XOR, to, to, sign); } };
        // x, or v in the lanes of m, of those that count; m is gone afterwards
        let take = |g: &mut Gen, from: u8| { g.x3(AND, m, m, lanes); g.x3(AND, t, from, m); g.x3(ANDN, m, m, Rm::R(x)); g.x3(OR, x, m, t); };
        // the quiet ones, and over them the loud ones; the first operand last
        for loud in [false, true] {
            for o in ops.iter().rev() {
                load(self, v, *o);
                self.x3i(cmp, m, v, v, UNORD);
                if loud {
                    // the highest bit of the fraction to the top, and all over the lane
                    if dbl { self.shift(6, 3, t, v, 12); self.shift(4, 2, t, t, 31); self.x2i((P66, 1, 0x70), t, t, 0xf5); } else { self.shift(6, 2, t, v, 9); self.shift(4, 2, t, t, 31); }
                    self.x3(AND, t, t, m);
                    self.x3(XOR, m, m, t);
                }
                take(self, v);
            }
        }
        // made quiet
        self.x3i(cmp, m, x, x, UNORD);
        self.x3(AND, m, m, quiet);
        self.x3(OR, x, x, m);
        // none although no operand is
        self.x3i(cmp, m, x, x, UNORD);
        for o in &ops { load(self, v, *o); self.x3i(cmp, t, v, v, ORD); self.x3(AND, m, m, t); }
        self.movv(v, made);
        take(self, v);
        // infinity times nothing added to what is quietly none: that is forgotten
        if let What::Fused { a, n, m: b, .. } = what {
            self.movv(v, n);
            self.x3((if dbl { P66 } else { N }, 1, 0x59), u, v, b);
            self.x3i(cmp, u, u, u, UNORD);
            self.movv(t, b);
            self.x3i(cmp, t, t, v, ORD);
            self.x3(AND, u, u, t);
            self.movv(v, a);
            self.x3i(cmp, m, v, v, UNORD);
            self.x3(AND, m, m, u);
            if dbl { self.shift(6, 3, t, v, 12); self.shift(4, 2, t, t, 31); self.x2i((P66, 1, 0x70), t, t, 0xf5); } else { self.shift(6, 2, t, v, 9); self.shift(4, 2, t, t, 31); }
            // (only if a is quiet)
            self.x3(AND, m, m, t);
            self.movv(v, made);
            take(self, v);
        }
        // half of a step: infinite although both operands are finite
        if over.is_some() {
            let (inf, abs) = (self.a.lit(bits(if dbl { 0x7ff0 << 48 } else { 0x7f80_0000 })), self.a.lit(bits(if dbl { !0 >> 1 } else { 0x7fff_ffff })));
            let eq = if dbl { (P66, 2, 0x29) } else { (P66, 1, 0x76) };
            self.x3(AND, m, x, abs);
            self.x3(eq, m, m, inf);
            self.x3(AND, m, m, lanes);
            for o in &ops { load(self, v, *o); self.x3(AND, v, v, abs); self.x3(eq, v, v, inf); self.x3(AND, v, v, m); self.x3(XOR, m, m, v); }
            if self.a.avx { self.a.vex(N, 1, 0x50, false, RAX, 0, Rm::R(m), 0); } else { self.a.sse(N, 1, 0x50, false, RAX, m, 0); }
            self.a.test(false, RAX, RAX);
        }
        for (k, h) in s.iter().enumerate() { self.x2((N, 1, 0x10), *h, at(RSP, k as i32 * 16)); }
        self.a.lea(true, RSP, at(RSP, 64));
        self.unmasked();
        if let Some(k) = over { let j = self.a.jcc_(NE); self.goes_later(k, j); }
        let j = self.a.jmp_();
        let d = (back as i64 - j as i64 - 4) as i32;
        self.a.b[j..j + 4].copy_from_slice(&d.to_le_bytes());
    }
    /// FRECPE of four singles, or two: eight bits of 1 / x. Zeros become infinity; what is very big or very small, or no number, is for the interpreter.
    pub fn recpe(&mut self, q: bool, n: usize) {
        let a = self.vs(n, 1);
        if q { self.movv(1, a); } else { self.x2((PF3, 1, 0x7e), 1, a); }
        let k = |g: &mut Gen, v: u32| g.a.lit([v as u64 | (v as u64) << 32; 2]);
        let (abs, one, frac, byte, num, top) = (k(self, 0x7fff_ffff), k(self, 1), k(self, 255), k(self, 0xff << 15), k(self, 524288f32.to_bits()), k(self, 253 << 23));
        let (least, most) = (k(self, 0x007f_ffff), k(self, 0x7e7f_ffff));
        // neither zero nor in [2^-126, 2^126): not for here
        self.x3(AND, 0, 1, abs);
        self.x3((P66, 1, 0x66), 2, 0, most);
        self.x3((P66, 1, 0x66), 3, 0, least);
        let zero = k(self, 0);
        self.x3((P66, 1, 0x76), 0, 0, zero);
        self.x3(OR, 3, 3, 0);
        let all = k(self, !0);
        self.x3(XOR, 3, 3, all);
        self.x3(OR, 2, 2, 3);
        self.clob();
        if self.a.avx { self.a.vex(N, 1, 0x50, false, RAX, 0, Rm::R(2), 0); } else { self.a.sse(N, 1, 0x50, false, RAX, 2, 0); }
        if q { self.a.test(false, RAX, RAX); } else { self.a.test_i(false, RAX, 3); }
        let j = self.a.jcc_(NE);
        self.later(vec![j]);
        // s = 2 * (256 + the upper eight bits of the fraction) + 1, and then (2^19 / s + 1) / 2
        self.shift(2, 2, 2, 1, 15);
        self.x3(AND, 2, 2, frac);
        let h = k(self, 256);
        self.x3(OR, 2, 2, h);
        self.x3((P66, 1, 0xfe), 2, 2, 2);
        self.x3(OR, 2, 2, one);
        self.x2((N, 1, 0x5b), 2, 2);
        self.movv(3, num);
        self.x3((N, 1, 0x5e), 3, 3, 2);
        self.x2((PF3, 1, 0x5b), 3, 3);
        self.x3((P66, 1, 0xfe), 3, 3, one);
        self.shift(2, 2, 3, 3, 1);
        self.shift(6, 2, 3, 3, 15);
        self.x3(AND, 3, 3, byte);
        // the exponent the other way around
        self.x3(AND, 2, 1, abs);
        self.shift(2, 2, 2, 2, 23);
        self.shift(6, 2, 2, 2, 23);
        self.movv(0, top);
        self.x3((P66, 1, 0xfa), 0, 0, 2);
        self.x3(OR, 3, 3, 0);
        // infinity for zero
        self.x3(AND, 2, 1, abs);
        self.x3((P66, 1, 0x76), 2, 2, zero);
        let inf = k(self, 0x7f80_0000);
        self.x3(AND, 0, 2, inf);
        self.x3(AND, 2, 2, 3);
        self.x3(XOR, 3, 3, 2);
        self.x3(OR, 3, 3, 0);
        let s = k(self, 0x8000_0000);
        self.x3(AND, 1, 1, s);
        self.x3(OR, 0, 3, 1);
    }
}
