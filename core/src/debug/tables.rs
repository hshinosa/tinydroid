//! What DEX files say for debuggers: which lines and which variables there are.
use crate::class::*;
use crate::dex::*;
use crate::vm::*;

pub struct Var { pub from: u32, pub len: u32, pub reg: u32, pub name: &'static [u8], pub desc: &'static [u8], pub sig: &'static [u8] }
/// From which instruction on which line it is, in the order of the instructions
pub fn lines(vm: &Vm, m: MethodId) -> Vec<(u32, i32)> { read(vm, m).0 }
/// The variables with a name: where each has its value, and in which register
pub fn vars(vm: &Vm, m: MethodId) -> Vec<Var> { read(vm, m).1 }
fn read(vm: &Vm, m: MethodId) -> (Vec<(u32, i32)>, Vec<Var>) {
    let (x, d) = (vm.mth(m), vm.mdex(m));
    let (mut lines, mut vars) = (vec![], vec![]);
    if x.code == 0 || x.flags & (MF_NATIVE | MF_ABSTRACT) != 0 { return (lines, vars); }
    d.need_code(x.code);
    let c = d.code(x.code);
    if c.debug_off == 0 || c.debug_off as usize >= d.data.len() { return (lines, vars); }
    let (b, mut o) = (d.data, c.debug_off as usize);
    // a name, a type, and a type with what it is made of: none of them may be missing
    let text = |i: u32| -> &'static [u8] { if i == 0 { b"" } else { d.str(i - 1) } };
    let kind = |i: u32| -> &'static [u8] { if i == 0 { b"" } else { d.type_desc(i - 1) } };
    type Slot = Option<(u32, &'static [u8], &'static [u8], &'static [u8])>;
    let (mut now, mut last): (Vec<Slot>, Vec<Slot>) = (vec![None; c.regs as usize], vec![None; c.regs as usize]);
    let mut line = uleb(b, &mut o) as i32;
    let n = uleb(b, &mut o);
    let mut r = (c.regs - c.ins) as usize;
    if x.access() & ACC_STATIC == 0 { if let Some(s) = now.get_mut(r) { *s = Some((0, b"this", vm.cls(x.class).desc(), b"")); } r += 1; }
    let types: Vec<u32> = d.params(d.proto(d.method_id(x.didx as u32).1).2).collect();
    for i in 0..n {
        let s = text(uleb(b, &mut o));
        let Some(t) = types.get(i as usize) else { continue };
        let t = d.type_desc(*t);
        if !s.is_empty() { if let Some(v) = now.get_mut(r) { *v = Some((0, s, t, b"")); } }
        r += 1 + matches!(t[0], b'J' | b'D') as usize;
    }
    let mut at = 0;
    let mut end = |v: Slot, r: usize, at: u32| if let Some((from, name, desc, sig)) = v { if at > from && !name.is_empty() && !desc.is_empty() { vars.push(Var { from, len: at - from, reg: r as u32, name, desc, sig }); } };
    while o < b.len() {
        let op = rd8(b, o);
        o += 1;
        match op {
            0 => break,
            1 => at += uleb(b, &mut o),
            2 => line += sleb(b, &mut o),
            3 | 4 => {
                let (r, n, t) = (uleb(b, &mut o) as usize, text(uleb(b, &mut o)), kind(uleb(b, &mut o)));
                let s = if op == 4 { text(uleb(b, &mut o)) } else { b"" };
                if r >= now.len() { continue; }
                end(now[r].take(), r, at);
                now[r] = Some((at, n, t, s));
            }
            5 => { let r = uleb(b, &mut o) as usize; if r < now.len() { let v = now[r].take(); if v.is_some() { last[r] = v; } end(v, r, at); } }
            6 => { let r = uleb(b, &mut o) as usize; if r < now.len() { let v = last[r].map(|v| (at, v.1, v.2, v.3)); if now[r].is_none() { now[r] = v; } } }
            7 | 8 => {}
            9 => { uleb(b, &mut o); }
            _ => { let a = op as u32 - 10; at += a / 15; line += (a % 15) as i32 - 4; lines.push((at, line)); }
        }
    }
    for (r, v) in now.into_iter().enumerate() { end(v, r, c.insns_size); }
    vars.sort_by_key(|v| (v.from, v.reg));
    (lines, vars)
}
/// Does an instruction begin there?
pub fn begins(vm: &Vm, m: MethodId, pc: u64) -> bool {
    let d = vm.mdex(m);
    let c = d.code(vm.mth(m).code);
    d.need_code(vm.mth(m).code);
    let c = unsafe { std::slice::from_raw_parts(d.data.as_ptr().add(c.insns_off as usize) as *const u16, c.insns_size as usize) };
    let mut p = 0;
    while (p as u64) < pc && p < c.len() { p += crate::regmap::insn_len(c, p); }
    p as u64 == pc && p < c.len()
}
