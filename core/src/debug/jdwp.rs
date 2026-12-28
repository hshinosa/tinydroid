//! The Java Debug Wire Protocol, as `jdb` and Android Studio speak it, and the few messages of DDMS (command set 199) that Android Studio needs to list a process.
//!
//! Every id has eight bytes. That of a class, a method, a field or a frame is what the runtime itself calls it, and whoever comes with one that does not exist hears so. Objects
//! get a number when they are told of. While somebody is halted they stay; when all go on the debugger only knows of them (`Objects::weaken`), unless it has asked for more.
use super::*;
use crate::dex::{rd16, Val};
use crate::natives::reflect::{annot_elem, class_set, member_set, system_annot};

type Res<T> = Result<T, u16>;
const INVALID_THREAD: u16 = 10; const NOT_HALTED: u16 = 13; const INVALID_OBJECT: u16 = 20; const INVALID_CLASS: u16 = 21; const INVALID_METHOD: u16 = 23; const INVALID_PLACE: u16 = 24; const INVALID_FIELD: u16 = 25; const INVALID_FRAME: u16 = 30;
const TYPE_MISMATCH: u16 = 34; const INVALID_SLOT: u16 = 35; const NOT_THERE: u16 = 99; const ABSENT: u16 = 101; const INVALID_EVENT: u16 = 102; const ILLEGAL: u16 = 103; const INVALID_LENGTH: u16 = 504; const INVALID_STRING: u16 = 506; const INVALID_LOADER: u16 = 507; const INVALID_ARRAY: u16 = 508; const NATIVE: u16 = 511;

// ---- bytes ----
trait Put { fn u1(&mut self, v: u8); fn u4(&mut self, v: u32); fn u8(&mut self, v: u64); fn text(&mut self, s: &[u8]); }
impl Put for Vec<u8> {
    fn u1(&mut self, v: u8) { self.push(v) }
    fn u4(&mut self, v: u32) { self.extend(v.to_be_bytes()) }
    fn u8(&mut self, v: u64) { self.extend(v.to_be_bytes()) }
    fn text(&mut self, s: &[u8]) { self.u4(s.len() as u32); self.extend(s) }
}
struct Get<'a>(&'a [u8]);
impl<'a> Get<'a> {
    fn some(&mut self, n: usize) -> Res<&'a [u8]> { if n > self.0.len() { return Err(ILLEGAL); } let (a, b) = self.0.split_at(n); self.0 = b; Ok(a) }
    fn u1(&mut self) -> Res<u8> { Ok(self.some(1)?[0]) }
    fn u4(&mut self) -> Res<u32> { Ok(u32::from_be_bytes(self.some(4)?.try_into().unwrap())) }
    fn u8(&mut self) -> Res<u64> { Ok(u64::from_be_bytes(self.some(8)?.try_into().unwrap())) }
    fn text(&mut self) -> Res<String> { let n = self.u4()? as usize; Ok(String::from_utf8_lossy(self.some(n)?).into_owned()) }
    /// So many of something, of which each takes so many bytes at least
    fn many(&mut self, each: usize) -> Res<usize> { let n = self.u4()? as usize; if n > self.0.len() / each { Err(ILLEGAL) } else { Ok(n) } }
    /// The value of something of this type; an object by its number
    fn value(&mut self, ty: u8) -> Res<u64> {
        Ok(match ty {
            b'Z' => (self.u1()? != 0) as u64,
            b'B' => self.u1()? as i8 as i32 as u32 as u64,
            b'S' => u16::from_be_bytes(self.some(2)?.try_into().unwrap()) as i16 as i32 as u32 as u64,
            b'C' => u16::from_be_bytes(self.some(2)?.try_into().unwrap()) as u64,
            b'I' | b'F' => self.u4()? as u64,
            b'J' | b'D' | b'L' | b'[' | b's' | b't' | b'g' | b'l' | b'c' => self.u8()?,
            b'V' => 0,
            _ => return Err(ILLEGAL),
        })
    }
}

// ---- objects ----
/// An object that the debugger knows: a handle of it, or, if `weak`, of a WeakReference to it; so many times it wants to keep it
struct Known { g: u32, weak: bool, keeps: u32, hash: u32 }
#[derive(Default)]
pub struct Objects { all: Map<u64, Known>, by: Map<u32, Vec<u64>>, last: u64 }
/// Numbers of objects begin here: none of them is also that of a class
const FIRST: u64 = 1 << 32;
impl Objects {
    fn look(&self, vm: &Vm, id: u64) -> Option<Ref> { let k = self.all.get(&id)?; let r = vm.globals[k.g as usize]; Some(if k.weak { vm.heap.r32(r, vm.heap.referent_off) } else { r }) }
    fn strong(&mut self, vm: &mut Vm, id: u64, o: Ref) { let k = self.all.get_mut(&id).unwrap(); if k.weak { vm.drop_global(k.g); (k.g, k.weak) = (vm.global(o), false); } }
    fn drop_(&mut self, vm: &mut Vm, id: u64) { if let Some(k) = self.all.remove(&id) { vm.drop_global(k.g); if let Some(l) = self.by.get_mut(&k.hash) { l.retain(|x| *x != id); if l.is_empty() { self.by.remove(&k.hash); } } } }
    pub(super) fn weaken(&mut self, vm: &mut Vm) {
        let c = vm.boot("Ljava/lang/ref/WeakReference;");
        // what nobody has any more is forgotten by the way, but for the one who asks whether it is still there
        for k in self.all.values_mut().filter(|k| !k.weak && k.keeps == 0) {
            let w = vm.heap.new_obj(c);
            vm.heap.wref(w, vm.heap.referent_off, vm.globals[k.g as usize]);
            vm.drop_global(k.g);
            (k.g, k.weak) = (vm.global(w), true);
        }
    }
    pub(super) fn end(&mut self, vm: &mut Vm) { for k in self.all.values() { vm.drop_global(k.g); } *self = Objects::default(); }
}
/// The number of an object
pub(super) fn name(vm: &mut Vm, o: Ref) -> u64 {
    if o == 0 { return 0; }
    let hash = vm.heap.identity_hash(o);
    let b = &mut state(vm).objs;
    let old = b.by.get(&hash).and_then(|l| l.iter().copied().find(|i| b.look(vm, *i) == Some(o)));
    if let Some(id) = old { b.strong(vm, id, o); return id; }
    b.last += 1;
    let id = FIRST + b.last;
    b.all.insert(id, Known { g: vm.global(o), weak: false, keeps: 0, hash });
    b.by.entry(hash).or_default().push(id);
    id
}
/// The object with this number; 0 is null
fn object(vm: &mut Vm, id: u64) -> Res<Ref> { if id == 0 { return Ok(0); } match state(vm).objs.look(vm, id) { Some(0) | None => Err(INVALID_OBJECT), Some(o) => Ok(o) } }
fn real(vm: &mut Vm, id: u64) -> Res<Ref> { match object(vm, id)? { 0 => Err(INVALID_OBJECT), o => Ok(o) } }
fn kind(vm: &mut Vm, o: Ref) -> u8 {
    if o == 0 { return b'L'; }
    let c = vm.heap.class_of(o);
    if vm.cls(c).is_array() { return b'['; }
    if c == vm.k.string { return b's'; }
    if c == vm.k.class { return b'c'; }
    for (n, k) in [("Ljava/lang/ThreadGroup;", b'g'), ("Ljava/lang/ClassLoader;", b'l')] { let g = vm.boot(n); if vm.instance_of(c, g) { return k; } }
    if vm.instance_of(c, vm.k.thread) { b't' } else { b'L' }
}
pub(super) fn tagged(vm: &mut Vm, b: &mut Vec<u8>, o: Ref) { b.u1(kind(vm, o)); let n = name(vm, o); b.u8(n); }
/// A value with its type in front; `bare`: a primitive one without it
fn value(vm: &mut Vm, b: &mut Vec<u8>, ty: u8, v: u64, bare: bool) {
    if matches!(ty, b'L' | b'[') { return tagged(vm, b, v as u32); }
    if !bare { b.u1(ty); }
    match ty { b'Z' => b.u1((v as u8 != 0) as u8), b'B' => b.u1(v as u8), b'S' | b'C' => b.extend((v as u16).to_be_bytes()), b'J' | b'D' => b.u8(v), b'V' => {} _ => b.u4(v as u32) }
}

// ---- classes, methods, places ----
fn real_class(vm: &Vm, c: ClassId) -> bool { c != 0 && c < vm.classes.len() && !matches!(vm.cls(c).desc().first(), None | Some(b'<')) }
fn class(vm: &Vm, g: &mut Get) -> Res<ClassId> { let c = g.u8()?; if c >= FIRST { return Err(INVALID_CLASS); } if real_class(vm, c as u32) { Ok(c as u32) } else { Err(INVALID_CLASS) } }
fn method(vm: &Vm, g: &mut Get) -> Res<MethodId> { let m = g.u8()?; if m != 0 && m < vm.methods.len() as u64 && real_class(vm, vm.mth(m as u32).class) { Ok(m as u32) } else { Err(INVALID_METHOD) } }
fn field(vm: &Vm, g: &mut Get) -> Res<Field> { let f = Field::of_raw(g.u8()?); if real_class(vm, f.class()) && vm.fields_of(f.class()).contains(&f) { Ok(f) } else { Err(INVALID_FIELD) } }
/// class 1, interface 2, array 3
fn sort(vm: &Vm, c: ClassId) -> u8 { let k = vm.cls(c); if k.is_array() { 3 } else if k.is_interface() { 2 } else { 1 } }
fn ready(vm: &Vm, c: ClassId) -> u32 { match vm.cls(c).status { Status::Initialized => 7, Status::Error => 11, _ => 3 } }
/// The flags of a class, a method or a field; what a compiler has made says so
fn flags(a: u32) -> u32 { a & 0xffff | if a & 0x1000 != 0 { 0xf000_0000 } else { 0 } }
/// The type with its parameters, if there are any
fn generic(d: Option<&'static crate::dex::Dex>, set: u32) -> Vec<u8> {
    let Some(d) = d else { return vec![] };
    match system_annot(d, set, b"Ldalvik/annotation/Signature;").as_ref().and_then(|a| annot_elem(d, a, b"value")) { Some(Val::Array(l)) => l.iter().flat_map(|v| if let Val::Str(s) = v { d.str(*s) } else { b"" }).copied().collect(), _ => vec![] }
}
fn source(vm: &Vm, c: ClassId) -> Option<&'static [u8]> { let k = vm.cls(c); if k.dex() == NONE { return None; } let d = vm.dex(k.dex()); let s = d.class_def(k.def()).source_idx; if s == crate::dex::NO_INDEX { None } else { Some(d.str(s)) } }
pub(super) fn place(vm: &Vm, b: &mut Vec<u8>, m: MethodId, pc: u64) { let c = vm.mth(m).class; b.u1(sort(vm, c)); b.u8(c as u64); b.u8(m as u64); b.u8(pc); }
fn index(pc: u32) -> u64 { if pc == NONE { u64::MAX } else { pc as u64 } }
/// Which thread, and where it is
pub(super) fn spot(vm: &mut Vm, b: &mut Vec<u8>, t: &Thread, m: MethodId, pc: u32) { let n = name(vm, t.peer); b.u8(n); place(vm, b, m, index(pc)); }
pub(super) fn prepared(vm: &mut Vm, b: &mut Vec<u8>, peer: Ref, c: ClassId) { let n = name(vm, peer); b.u8(n); b.u1(sort(vm, c)); b.u8(c as u64); b.text(vm.cls(c).desc()); b.u4(ready(vm, c)); }
fn like(name: &str, p: &str) -> bool { if let Some(e) = p.strip_prefix('*') { name.ends_with(e) } else if let Some(s) = p.strip_suffix('*') { name.starts_with(s) } else { name == p } }
/// Does a request want to hear of this class?
pub(super) fn of_class(vm: &mut Vm, _: &Thread, x: &Mod, c: ClassId) -> bool {
    match x {
        Mod::Class(k) => vm.instance_of(c, *k),
        Mod::Like(p) => like(&vm.cls(c).name(), p),
        Mod::Unlike(p) => !like(&vm.cls(c).name(), p),
        Mod::Source(p) => source(vm, c).is_some_and(|s| like(&String::from_utf8_lossy(s), p)),
        _ => true,
    }
}
/// Does it want to hear of what happens at this place, where the thread is?
pub(super) fn of_place(vm: &mut Vm, t: &Thread, x: &Mod, m: MethodId, pc: u32) -> bool {
    match x {
        Mod::Place(a, b) => (*a, *b) == (m, pc),
        Mod::Object(o) => { let o = *o; let this = this(vm, t, t.fp, m); object(vm, o) == Ok(this) && this != 0 }
        x => { let c = vm.mth(m).class; of_class(vm, t, x, c) }
    }
}
/// The registers of a frame that hold objects, as the collector sees them, 32 in a word
fn refs(vm: &mut Vm, t: &Thread, fp: u32) -> std::rc::Rc<[u32]> { crate::regmap::get(vm, *t.w(fp + F_METHOD), *t.w(fp + F_PC)) }
fn is_ref(l: &[u32], r: u32) -> bool { l.get(r as usize / 32).is_some_and(|w| w >> (r % 32) & 1 != 0) }
fn this(vm: &mut Vm, t: &Thread, fp: u32, m: MethodId) -> Ref {
    let x = vm.mth(m);
    if x.access() & ACC_STATIC != 0 { return 0; }
    match *t.w(fp + F_FLAGS) & FK_MASK {
        FK_NATIVE => *t.w(fp + HDR),
        FK_DEX => { let r = vm.regs(m) - x.ins(); let l = refs(vm, t, fp); if is_ref(&l, r) { *t.w(fp + HDR + r) } else { 0 } }
        _ => 0,
    }
}
/// What is told of every instruction, if somebody wants that: that a method begins or ends, and fields that are read or written
pub(super) fn everything(vm: &mut Vm, t: &mut Thread, m: MethodId, pc: u32, l: &mut Vec<(usize, Vec<u8>)>) {
    let (s, l_) = (state(vm), state(vm));
    let any = |k: &[u8]| l_.asks.iter().any(|r| k.contains(&r.kind));
    let (dex, x) = (vm.mdex(m), vm.mth(m));
    let at = dex.code(x.code).insns_off as usize + pc as usize * 2;
    let i = rd16(dex.data, at) as u32;
    let r = |k: u32, wide: bool| *t.reg(k) as u64 | if wide { (*t.reg(k + 1) as u64) << 32 } else { 0 };
    if any(&[ENTRY]) && pc == 0 && *t.w(t.fp + F_FLAGS) & FF_BEGUN == 0 {
        *t.w(t.fp + F_FLAGS) |= FF_BEGUN;
        for k in s.wants(vm, t.id, ENTRY, |vm, t, x| of_place(vm, t, x, m, pc)) { let mut b = vec![]; spot(vm, &mut b, t, m, pc); l.push((k, b)); }
    }
    match i & 0xff {
        0x0e..=0x11 if any(&[EXIT, RETURNS]) => for kind in [EXIT, RETURNS] {
            for k in s.wants(vm, t.id, kind, |vm, t, x| of_place(vm, t, x, m, pc)) {
                let mut b = vec![];
                spot(vm, &mut b, t, m, pc);
                if kind == RETURNS { let ty = vm.mshorty(m)[0]; let v = if ty == b'V' { 0 } else { r(i >> 8, matches!(ty, b'J' | b'D')) }; value(vm, &mut b, ty, v, false); }
                l.push((k, b));
            }
        },
        op @ 0x52..=0x6d if any(&[READ, WRITTEN]) => {
            let Ok(f) = vm.resolve_field(dex, rd16(dex.data, at + 2) as u32) else { return };
            let write = matches!(op, 0x59..=0x5f | 0x67..=0x6d);
            let o = if op < 0x60 { *t.reg(i >> 12) } else { 0 };
            if op < 0x60 && o == 0 { return; }
            let kind = if write { WRITTEN } else { READ };
            for k in s.wants(vm, t.id, kind, |vm, t, x| if let Mod::Field(g) = x { *g == f } else { of_place(vm, t, x, m, pc) }) {
                let mut b = vec![];
                spot(vm, &mut b, t, m, pc);
                b.u1(sort(vm, f.class())); b.u8(f.class() as u64); b.u8(f.raw());
                tagged(vm, &mut b, o);
                if write { let v = r(if op < 0x60 { i >> 8 & 15 } else { i >> 8 }, matches!(f.ty(), b'J' | b'D')); value(vm, &mut b, f.ty(), v, false); }
                l.push((k, b));
            }
        }
        _ => {}
    }
}

// ---- threads ----
fn thread(vm: &mut Vm, id: u64) -> Res<&'static mut Thread> {
    let o = real(vm, id).map_err(|_| INVALID_THREAD)?;
    if !vm.instance_of(vm.heap.class_of(o), vm.k.thread) { return Err(INVALID_THREAD); }
    let i = vm.heap.r64(o, vm.k.th_peer) as usize;
    if i == 0 || !vm.threads.get(i).is_some_and(|t| t.as_ref().is_some_and(|t| shown(t))) { return Err(INVALID_THREAD); }
    Ok(vm.thread(i as u32))
}
fn stands(vm: &mut Vm, id: u64) -> Res<&'static mut Thread> { let t = thread(vm, id)?; if t.halt == 0 { Err(NOT_HALTED) } else { Ok(t) } }
/// A frame of a halted thread: where it is, and its method
fn frame(vm: &mut Vm, g: &mut Get) -> Res<(&'static mut Thread, u32, MethodId)> { let t = stands(vm, g.u8()?)?; let f = g.u8()?; frames(vm, t).into_iter().find(|x| x.0 as u64 == f).map(|x| (t, x.0, x.1)).ok_or(INVALID_FRAME) }
/// Debuggers know variables by a number in which arguments come first, `this` before all others, as every other Java machine has it; here they are the last registers.
fn slot_of(vm: &Vm, m: MethodId, reg: u32) -> u32 { let (n, ins) = (vm.regs(m), vm.mth(m).ins()); if reg >= n - ins { reg - (n - ins) } else { reg + ins } }
fn reg_of(vm: &Vm, m: MethodId, slot: u32) -> Res<u32> { let (n, ins) = (vm.regs(m), vm.mth(m).ins()); if slot >= n { Err(INVALID_SLOT) } else { Ok(if slot < ins { slot + n - ins } else { slot - ins }) } }
/// The objects whose lock a thread has, and in which frame
fn locks(vm: &mut Vm, t: &Thread) -> Vec<(Ref, u32)> {
    let mut l: Vec<(Ref, u32)> = vec![];
    for (k, (fp, m, pc)) in frames(vm, t).into_iter().enumerate() {
        let mut v = vec![];
        if *t.w(fp + F_FLAGS) & FF_LOCKED != 0 { v.push(*t.w(fp + F_LOCK)); }
        if pc != NONE { let map = refs(vm, t, fp); v.extend((0..vm.regs(m)).filter(|r| is_ref(&map, *r)).map(|r| *t.w(fp + HDR + r))); }
        for o in v { if o != 0 && vm.holds(t.id, o) && !l.iter().any(|x| x.0 == o) { l.push((o, k as u32)); } }
    }
    l
}
/// Threads that have begun or ended since the last look
fn census(vm: &mut Vm) {
    let s = state(vm);
    let now: Vec<(u32, Ref)> = vm.threads.iter().flatten().filter(|t| shown(t)).map(|t| (t.id, t.peer)).collect();
    if now.len() == s.known.len() && now.iter().zip(&s.known).all(|(a, b)| a.0 == b.0 && s.objs.look(vm, b.1) == Some(a.1)) { return; }
    let now: Vec<(u32, u64)> = now.into_iter().map(|(t, p)| (t, name(vm, p))).collect();
    let was = std::mem::replace(&mut s.known, now.clone());
    for (kind, l) in [(BORN, now.iter().filter(|t| !was.contains(t)).collect::<Vec<_>>()), (DIED, was.iter().filter(|t| !now.contains(t)).collect())] {
        for (t, o) in l {
            let mut gone = vec![];
            for (i, r) in s.asks.iter_mut().enumerate().filter(|r| r.1.kind == kind) {
                if !r.mods.iter_mut().all(|x| match x { Mod::Count(n) => { *n = n.saturating_sub(1); *n == 0 } Mod::Thread(k) => k == t, _ => true }) { continue; }
                let mut b = vec![r.halts];
                b.u4(1); b.u1(kind); b.u4(r.id); b.u8(*o);
                if r.mods.iter().any(|m| matches!(m, Mod::Count(_))) { gone.push(i); }
                send(vm, &b);
                match r.halts { 1 if kind == BORN => halt(vm.thread(*t), 1), 2 => halt_all(vm), _ => {} }
            }
            for i in gone.into_iter().rev() { state(vm).asks.remove(i); }
        }
    }
    // (a thread that has just begun may be one that only this list has kept)
    rest(vm);
}

// ---- packets ----
fn packet(out: &mut Vec<u8>, id: u32, how: [u8; 3], d: &[u8]) { out.u4(11 + d.len() as u32); out.u4(id); out.extend(how); out.extend(d); }
fn answer(vm: &mut Vm, id: u32, r: Res<Vec<u8>>) { let (e, d) = match r { Ok(d) => (0, d), Err(e) => (e, vec![]) }; let [a, b] = u16::to_be_bytes(e); if let Some(o) = &mut vm.dbg.out { packet(o, id, [0x80, a, b], &d); } }
/// Events go to the debugger, or wait until it wants to hear them.
pub(super) fn send(vm: &mut Vm, d: &[u8]) {
    let d_ = &mut vm.dbg;
    let to = match (d_.s.as_mut().and_then(|s| s.hold.as_mut()), &mut d_.out) { (Some(h), _) => h, (_, Some(o)) => o, _ => return };
    d_.sent += 1;
    packet(to, d_.sent | 1 << 31, [0, 64, 100], d);
}
/// What an app has to say to DDMS, by DdmServer.sendChunk
pub fn chunk(vm: &mut Vm, kind: u32, d: &[u8]) {
    if kind == u32::from_be_bytes(*b"WAIT") && vm.dbg.s.is_none() { vm.dbg.waits = true; }
    let mut b = vec![];
    b.u4(kind); b.text(d);
    vm.dbg.sent += 1;
    let n = vm.dbg.sent | 1 << 31;
    if let Some(o) = &mut vm.dbg.out { packet(o, n, [0, 199, 1], &b); }
}

/// Somebody at the other end of adb who has said `JDWP-Handshake`. There is one at a time. It is a debugger as soon as it asks for more than DDMS does.
pub struct Session(Vec<u8>);
impl Session {
    pub fn new(vm: &mut Vm) -> Option<Session> { if vm.dbg.out.is_some() { return None; } vm.dbg.out = Some(vec![]); Some(Session(vec![])) }
    /// Bytes come in. What is to be sent back is in `vm.dbg.out`. False: that was the end.
    pub fn feed(&mut self, vm: &mut Vm, d: &[u8]) -> bool {
        self.0.extend(d);
        loop {
            let Some(h) = self.0.first_chunk::<11>().copied() else { return true };
            let (n, id) = (u32::from_be_bytes(h[..4].try_into().unwrap()) as usize, u32::from_be_bytes(h[4..8].try_into().unwrap()));
            // nobody who speaks this sends so much at once
            if !(11..=16 << 20).contains(&n) { return false; }
            if self.0.len() < n { return true; }
            let p: Vec<u8> = self.0.drain(..n).collect();
            // answers to what we have sent are of no interest
            if h[8] & 0x80 != 0 { continue; }
            if h[9] == 199 { let r = ddm(vm, &p[11..]); answer(vm, id, Ok(r)); if &p[11..] == HELO && vm.dbg.waits { chunk(vm, u32::from_be_bytes(*b"WAIT"), &[0]); vm.dbg.waits = true; } continue; }
            let new = vm.dbg.s.is_none();
            come(vm);
            state(vm).heard = vm.host.now();
            match command(vm, id, h[9], h[10], &mut Get(&p[11..])) { Ok(Some(b)) => answer(vm, id, Ok(b)), Ok(None) => {} Err(e) => answer(vm, id, Err(e)) }
            if state(vm).bye { return false; }
            // (as the first event of every session)
            if new { let p = vm.thread(vm.main_tid).peer; let mut b = vec![0]; b.u4(1); b.u1(90); b.u4(0); let n = name(vm, p); b.u8(n); send(vm, &b); vm.log(4, "debugger", "attached"); }
        }
    }
    /// Is there something to be sent? `end`: the process goes
    pub fn look(&self, vm: &mut Vm, end: bool) -> bool {
        if vm.dbg.s.is_some() { census(vm); if end { send(vm, &[0, 0, 0, 0, 1, 99, 0, 0, 0, 0]); } }
        vm.dbg.out.as_ref().is_some_and(|o| !o.is_empty())
    }
    pub fn end(vm: &mut Vm) { leave(vm); vm.dbg.out = None; }
}
const HELO: &[u8] = b"HELO\0\0\0\x04\0\0\0\x01";
/// The messages of DDMS: a kind, a length, and data
fn ddm(vm: &mut Vm, d: &[u8]) -> Vec<u8> {
    let wide = |s: &str| s.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
    let mut b = vec![];
    let Some(k) = d.first_chunk::<4>() else { return b };
    let to: [u8; 4] = match k {
        b"HELO" => {
            let (pid, app) = (crate::fw::guests::PID, vm.ext.fw.pkg.clone());
            let (what, set, how) = ("Dalvik v2.1.0", "64-bit (arm64-v8a)", "CheckJNI=false");
            for n in [1, pid, what.len() as u32, app.encode_utf16().count() as u32] { b.u4(n); }
            b.extend(wide(what)); b.extend(wide(&app));
            b.u4(0);
            for s in [set, how] { b.u4(s.len() as u32); b.extend(wide(s)); }
            // code of an app that is under development may be debugged with native tools, and the name of the package
            b.u1(0); b.u4(app.encode_utf16().count() as u32); b.extend(wide(&app));
            *k
        }
        // no more than what is here
        b"FEAT" => { b.u4(0); *k }
        b"THEN" if d.get(8) == Some(&1) => {
            let l: Vec<(u32, String)> = vm.threads.iter().flatten().filter(|t| shown(t)).map(|t| (t.id, t.name.clone())).collect();
            for (t, n) in l { let mut b = vec![]; b.u4(t); b.u4(n.encode_utf16().count() as u32); b.extend(wide(&n)); chunk(vm, u32::from_be_bytes(*b"THCR"), &b); }
            return b;
        }
        b"THST" => {
            let l: Vec<&Slot> = vm.threads.iter().flatten().filter(|t| shown(t)).collect();
            b.extend([4, 18]); b.extend((l.len() as u16).to_be_bytes());
            for t in l { b.u4(t.id); b.u1(status(t) as u8); b.u4(if t.id == vm.main_tid { crate::fw::guests::PID } else { crate::fw::guests::PID + t.id }); b.u4((t.ns / 10_000_000) as u32); b.u4(0); b.u1((vm.heap.r8(t.peer, vm.k.th_daemon) != 0) as u8); }
            *k
        }
        _ => return b,
    };
    let mut r = to.to_vec();
    r.text(&b);
    r
}
/// Runs, sleeps, wants a lock, waits
fn status(t: &Thread) -> u32 { match t.wait { Wait::Sleep => 2, Wait::Monitor(_) | Wait::Init(_) => 3, Wait::Cond(_) | Wait::Park => 4, _ => 1 } }

// ---- what a debugger asks for ----
fn fields(vm: &mut Vm, c: ClassId, more: bool) -> Vec<u8> {
    let l = vm.fields_of(c);
    let mut b = vec![];
    b.u4(l.len() as u32);
    for f in l { b.u8(f.raw()); b.text(vm.fname(f)); b.text(vm.fdesc(f)); if more { let (d, s) = member_set(vm, c, 0, f.didx()); b.text(&generic(d, s)); } b.u4(flags(vm.faccess(f))); }
    b
}
fn methods(vm: &mut Vm, c: ClassId, more: bool) -> Vec<u8> {
    let l = if vm.cls(c).dex() == NONE { vec![] } else { vm.in_order(c) };
    let mut b = vec![];
    b.u4(l.len() as u32);
    for m in l { b.u8(m as u64); b.text(vm.mname(m)); b.text(&vm.mdesc(m)); if more { let (d, s) = member_set(vm, c, 1, vm.mth(m).didx as u32); b.text(&generic(d, s)); } b.u4(flags(vm.mth(m).access())); }
    b
}
fn variables(vm: &mut Vm, m: MethodId, more: bool) -> Res<Vec<u8>> {
    let x = vm.mth(m);
    if x.code == 0 { return Err(NATIVE); }
    let l = tables::vars(vm, m);
    if l.is_empty() { return Err(ABSENT); }
    let mut b = vec![];
    b.u4(x.ins()); b.u4(l.len() as u32);
    for v in l { b.u8(v.from as u64); b.text(v.name); b.text(v.desc); if more { b.text(v.sig); } b.u4(v.len); b.u4(slot_of(vm, m, v.reg)); }
    Ok(b)
}
/// All classes that are there, but none of the primitive ones
fn classes(vm: &Vm) -> Vec<ClassId> { (1..vm.classes.len()).filter(|c| real_class(vm, *c) && vm.cls(*c).prim == 0).collect() }
/// May this object be where something of this type is wanted?
fn fits(vm: &mut Vm, o: Ref, desc: &[u8], loader: u32) -> bool { if o == 0 { return true; } match vm.load_class(desc, loader) { Ok(k) => { let c = vm.heap.class_of(o); vm.instance_of(c, k) } Err(_) => false } }
fn put_field(vm: &mut Vm, g: &mut Get, o: Ref, f: Field) -> Res<()> {
    let mut v = g.value(f.ty())?;
    if f.is_ref() { let r = object(vm, v)?; if !fits(vm, r, vm.fdesc(f), vm.cls(f.class()).loader()) { return Err(TYPE_MISMATCH); } v = r as u64; }
    if f.is_static() { vm.static_set(f, v) } else { vm.store(o, f.off(), f.ty(), v) }
    // translated code may know the value of one that does not change
    if vm.faccess(f) & ACC_FINAL != 0 { vm.dbg.stale = true; }
    Ok(())
}
fn array(vm: &mut Vm, g: &mut Get) -> Res<(Ref, u8)> { let a = real(vm, g.u8()?)?; let e = vm.cls(vm.heap.class_of(a)).elem(); if e == NONE { return Err(INVALID_ARRAY); } let p = vm.cls(e).prim; Ok((a, if p != 0 { p } else if vm.cls(e).is_array() { b'[' } else { b'L' })) }
fn width(ty: u8) -> u32 { match ty { b'Z' | b'B' => 1, b'S' | b'C' => 2, b'J' | b'D' => 8, _ => 4 } }

/// None: the answer comes later.
fn command(vm: &mut Vm, id: u32, set: u8, cmd: u8, g: &mut Get) -> Res<Option<Vec<u8>>> {
    let s = state(vm);
    let mut b: Vec<u8> = vec![];
    match (set, cmd) {
        // ---- the machine ----
        (1, 1) => { b.text(b"Tinydroid"); b.u4(1); b.u4(8); b.text(b"2.1.0"); b.text(b"Dalvik"); }
        (1, 2) => {
            let n = g.text()?;
            let l: Vec<ClassId> = classes(vm).into_iter().filter(|c| vm.cls(*c).desc() == n.as_bytes()).collect();
            b.u4(l.len() as u32);
            for c in l { b.u1(sort(vm, c)); b.u8(c as u64); b.u4(ready(vm, c)); }
        }
        (1, 3 | 20) => { let l = classes(vm); b.u4(l.len() as u32); for c in l { b.u1(sort(vm, c)); b.u8(c as u64); b.text(vm.cls(c).desc()); if cmd == 20 { let (d, s) = class_set(vm, c); b.text(&generic(d, s)); } b.u4(ready(vm, c)); } }
        (1, 4) => { let l: Vec<Ref> = vm.threads.iter().flatten().filter(|t| shown(t)).map(|t| t.peer).collect(); b.u4(l.len() as u32); for p in l { let n = name(vm, p); b.u8(n); } }
        (1, 5) => { let n = name(vm, vm.k.sys_group); b.u4(1); b.u8(n); }
        (1, 6) => s.bye = true,
        (1, 7) => for _ in 0..5 { b.u4(8); },
        (1, 8) => halt_all(vm),
        (1, 9) => free_all(vm),
        (1, 10) => vm.exit_code = Some(g.u4()? as i32),
        (1, 11) => { let t = g.text()?; let o = vm.str_new(&t); let n = name(vm, o); b.u8(n); }
        // fields that are watched, instructions, what compilers have made, locks
        (1, 12) => b.extend([1; 7]),
        (1, 17) => b.extend((1..=32).map(|k| matches!(k, 1..=7 | 12..=14 | 18 | 19) as u8)),
        (1, 13) => { b.text(b"/"); b.u4(0); b.u4(vm.ext.boot_jars.len() as u32); for j in &vm.ext.boot_jars { b.text(j.as_bytes()); } }
        (1, 14) => for _ in 0..g.many(12)? { let (o, _) = (g.u8()?, g.u4()?); if s.objs.all.get(&o).is_some_and(|k| k.keeps == 0) && !s.known.iter().any(|k| k.1 == o) { s.objs.drop_(vm, o); } },
        (1, 15) => { s.hold.get_or_insert_default(); }
        (1, 16) => if let (Some(h), Some(o)) = (s.hold.take(), &mut vm.dbg.out) { o.extend(h); },
        // ---- classes ----
        (2, 1 | 13) => { let c = class(vm, g)?; b.text(vm.cls(c).desc()); if cmd == 13 { let (d, s) = class_set(vm, c); b.text(&generic(d, s)); } }
        (2, 2) => { let c = class(vm, g)?; let o = vm.loaders[vm.cls(c).loader() as usize].obj; let n = name(vm, o); b.u8(n); }
        (2, 3) => { let c = class(vm, g)?; b.u4(flags(vm.cls(c).access())); }
        (2, 4 | 14) => { let c = class(vm, g)?; b = fields(vm, c, cmd == 14); }
        (2, 5 | 15) => { let c = class(vm, g)?; b = methods(vm, c, cmd == 15); }
        (2, 6) => { class(vm, g)?; let n = g.many(8)?; b.u4(n as u32); for _ in 0..n { let f = field(vm, g)?; if !f.is_static() { return Err(INVALID_FIELD); } let v = vm.static_get(f); value(vm, &mut b, f.ty(), v, false); } }
        (2, 7) => { let c = class(vm, g)?; b.text(source(vm, c).ok_or(ABSENT)?); }
        (2, 8) => {
            let c = class(vm, g)?;
            let d = vm.cls(c).desc();
            let l: Vec<ClassId> = classes(vm).into_iter().filter(|k| vm.cls(*k).loader() == vm.cls(c).loader() && vm.cls(*k).desc().strip_prefix(&d[..d.len() - 1]).and_then(|r| r.strip_prefix(b"$")).is_some_and(|r| !r.contains(&b'$'))).collect();
            b.u4(l.len() as u32);
            for c in l { b.u1(sort(vm, c)); b.u8(c as u64); }
        }
        (2, 9) => { let c = class(vm, g)?; b.u4(ready(vm, c)); }
        (2, 10) => { let c = class(vm, g)?; let l = vm.declared(c); b.u4(l.len() as u32); for i in l { b.u8(*i as u64); } }
        (2, 11) => { let c = class(vm, g)?; let o = vm.mirror(c); let n = name(vm, o); b.u8(n); }
        (2, 12) => {
            let c = class(vm, g)?;
            let (d, set) = class_set(vm, c);
            let d = d.ok_or(ABSENT)?;
            match system_annot(d, set, b"Ldalvik/annotation/SourceDebugExtension;").as_ref().and_then(|a| annot_elem(d, a, b"value")) { Some(Val::Str(s)) => b.text(d.str(*s)), _ => return Err(ABSENT) }
        }
        (3, 1) => { let c = class(vm, g)?; let k = vm.cls(c); b.u8(if k.sup == NONE || k.is_interface() { 0 } else { k.sup as u64 }); }
        (3, 2) => { class(vm, g)?; for _ in 0..g.many(9)? { let f = field(vm, g)?; if !f.is_static() { return Err(INVALID_FIELD); } put_field(vm, g, 0, f)?; } }
        (3, 3) | (5, 1) => { let c = class(vm, g)?; let t = g.u8()?; let m = method(vm, g)?; if vm.mth(m).access() & ACC_STATIC == 0 || !vm.instance_of(c, vm.mth(m).class) { return Err(INVALID_METHOD); } call(vm, id, t, m, 0, false, g)?; return Ok(None); }
        (3, 4) => {
            let c = class(vm, g)?;
            let (t, m) = (g.u8()?, method(vm, g)?);
            if vm.mth(m).class != c || vm.mth(m).flags & MF_CTOR == 0 { return Err(INVALID_METHOD); }
            if vm.cls(c).access() & (ACC_ABSTRACT | ACC_INTERFACE) != 0 { return Err(INVALID_CLASS); }
            call(vm, id, t, m, 0, true, g)?;
            return Ok(None);
        }
        (4, 1) => {
            let c = class(vm, g)?;
            let n = g.u4()?;
            if !vm.cls(c).is_array() { return Err(INVALID_ARRAY); }
            if n as i32 <= -1 || !vm.heap.fits(c, n) || vm.heap.huge(c, n) { return Err(INVALID_LENGTH); }
            let o = vm.heap.new_arr(c, n);
            tagged(vm, &mut b, o);
        }
        // ---- methods ----
        (6, 1) => {
            class(vm, g)?;
            let m = method(vm, g)?;
            if vm.mth(m).code == 0 { return Err(NATIVE); }
            let l = tables::lines(vm, m);
            b.u8(0); b.u8(vm.mdex(m).code(vm.mth(m).code).insns_size as u64 - 1); b.u4(l.len() as u32);
            for (pc, line) in l { b.u8(pc as u64); b.u4(line as u32); }
        }
        (6, 2 | 5) => { class(vm, g)?; let m = method(vm, g)?; b = variables(vm, m, cmd == 5)?; }
        (6, 3) => { class(vm, g)?; let m = method(vm, g)?; let x = vm.mth(m); if x.code == 0 { b.u4(0); } else { let d = vm.mdex(m); d.need_code(x.code); let c = d.code(x.code); b.text(&d.data[c.insns_off as usize..][..c.insns_size as usize * 2]); } }
        (6, 4) => { class(vm, g)?; method(vm, g)?; b.u1(0); }
        // ---- objects ----
        (9, 1) => { let o = real(vm, g.u8()?)?; let c = vm.heap.class_of(o); b.u1(sort(vm, c)); b.u8(c as u64); }
        (9, 2) => { let o = real(vm, g.u8()?)?; let n = g.many(8)?; b.u4(n as u32); for _ in 0..n { let f = field(vm, g)?; if f.is_static() { let v = vm.static_get(f); value(vm, &mut b, f.ty(), v, false); continue; } if !vm.instance_of(vm.heap.class_of(o), f.class()) { return Err(INVALID_FIELD); } let v = vm.load(o, f.off(), f.ty()); value(vm, &mut b, f.ty(), v, false); } }
        (9, 3) => { let o = real(vm, g.u8()?)?; for _ in 0..g.many(9)? { let f = field(vm, g)?; if !f.is_static() && !vm.instance_of(vm.heap.class_of(o), f.class()) { return Err(INVALID_FIELD); } put_field(vm, g, o, f)?; } }
        (9, 5) => {
            let o = real(vm, g.u8()?)?;
            let who = |vm: &mut Vm, id: u32| vm.threads.get(id as usize).and_then(|t| t.as_ref()).map_or(0, |t| t.peer);
            let own = (1..vm.threads.len() as u32).find(|t| vm.threads[*t as usize].is_some() && vm.holds(*t, o));
            let p = own.map_or(0, |t| who(vm, t));
            let n = name(vm, p);
            b.u8(n); b.u4(own.map_or(0, |_| vm.monitors.get(&o).map_or(1, |m| m.count)));
            let l: Vec<Ref> = vm.threads.iter().flatten().filter(|t| shown(t) && matches!(t.wait, Wait::Monitor(r) | Wait::Cond(r) if r == o)).map(|t| t.peer).collect();
            b.u4(l.len() as u32);
            for p in l { let n = name(vm, p); b.u8(n); }
        }
        (9, 6) => {
            let o = g.u8()?;
            let r = real(vm, o)?;
            let t = g.u8()?;
            class(vm, g)?;
            let m = method(vm, g)?;
            if !vm.instance_of(vm.heap.class_of(r), vm.mth(m).class) { return Err(INVALID_METHOD); }
            call(vm, id, t, m, o, false, g)?;
            return Ok(None);
        }
        (9, 7 | 8) => { let o = g.u8()?; let r = real(vm, o)?; let k = s.objs.all.get_mut(&o).unwrap(); if cmd == 7 { k.keeps += 1; s.objs.strong(vm, o, r); } else { k.keeps = k.keeps.saturating_sub(1); } }
        (9, 9) => { let o = g.u8()?; b.u1((s.objs.look(vm, o).ok_or(INVALID_OBJECT)? == 0) as u8); }
        (10, 1) => { let o = real(vm, g.u8()?)?; if vm.heap.class_of(o) != vm.k.string { return Err(INVALID_STRING); } b.text(vm.str_get(o).as_bytes()); }
        (17, 1) => { let o = real(vm, g.u8()?)?; if vm.heap.class_of(o) != vm.k.class { return Err(INVALID_CLASS); } let c = vm.class_from_mirror(o); b.u1(sort(vm, c)); b.u8(c as u64); }
        (14, 1) => {
            let o = object(vm, g.u8()?)?;
            let k = crate::natives::lang::loader_id(vm, o);
            if o != 0 && kind(vm, o) != b'l' { return Err(INVALID_LOADER); }
            let l: Vec<ClassId> = classes(vm).into_iter().filter(|c| { let l = vm.cls(*c).loader(); l == k || l == 0 }).collect();
            b.u4(l.len() as u32);
            for c in l { b.u1(sort(vm, c)); b.u8(c as u64); }
        }
        // ---- arrays ----
        (13, 1) => { let (a, _) = array(vm, g)?; b.u4(vm.heap.len(a)); }
        (13, 2 | 3) => {
            let (a, ty) = array(vm, g)?;
            let (from, n) = (g.u4()?, g.u4()?);
            if from as u64 + n as u64 > vm.heap.len(a) as u64 { return Err(INVALID_LENGTH); }
            if cmd == 2 { b.u1(ty); b.u4(n); }
            let e = vm.cls(vm.heap.class_of(a)).elem();
            for i in from..from + n {
                let at = 8 + i * width(ty);
                if cmd == 2 { let v = vm.load(a, at, ty); value(vm, &mut b, ty, v, true); continue; }
                let v = g.value(ty)?;
                if width(ty) == 4 && matches!(ty, b'L' | b'[') { let o = object(vm, v)?; if o != 0 && !vm.instance_of(vm.heap.class_of(o), e) { return Err(TYPE_MISMATCH); } vm.heap.aset(a, i, o); } else { vm.store(a, at, ty, v); }
            }
        }
        // ---- threads ----
        (11, 1) => { let o = real(vm, g.u8()?).map_err(|_| INVALID_THREAD)?; if kind(vm, o) != b't' { return Err(INVALID_THREAD); } let n = vm.heap.r32(o, vm.k.th_name); b.text(vm.str_get(n).as_bytes()); }
        (11, 2) => halt(thread(vm, g.u8()?)?, 1),
        (11, 3) => { let t = thread(vm, g.u8()?)?; free(t, 1); rest(vm); }
        (11, 4) => { let o = g.u8()?; let r = match thread(vm, o) { Ok(t) => (status(t), (t.halt > 0) as u32), Err(e) => { let r = real(vm, o).map_err(|_| e)?; if kind(vm, r) != b't' { return Err(e); } (0, 0) } }; b.u4(r.0); b.u4(r.1); }
        (11, 5) => { let o = real(vm, g.u8()?).map_err(|_| INVALID_THREAD)?; if kind(vm, o) != b't' { return Err(INVALID_THREAD); } let p = vm.heap.r32(o, vm.k.th_group); let n = name(vm, p); b.u8(n); }
        (11, 6) => {
            let t = stands(vm, g.u8()?)?;
            let (from, n) = (g.u4()? as usize, g.u4()?);
            let l = frames(vm, t);
            if from > l.len() || n != NONE && from + n as usize > l.len() { return Err(INVALID_LENGTH); }
            let l = &l[from..if n == NONE { l.len() } else { from + n as usize }];
            b.u4(l.len() as u32);
            for (fp, m, pc) in l { b.u8(*fp as u64); place(vm, &mut b, *m, index(*pc)); }
        }
        (11, 7) => { let t = stands(vm, g.u8()?)?; b.u4(frames(vm, t).len() as u32); }
        (11, 8 | 13) => { let t = stands(vm, g.u8()?)?; let l = locks(vm, t); b.u4(l.len() as u32); for (o, k) in l { tagged(vm, &mut b, o); if cmd == 13 { b.u4(k); } } }
        (11, 9) => { let t = stands(vm, g.u8()?)?; let o = match t.wait { Wait::Monitor(o) | Wait::Cond(o) => o, _ => 0 }; tagged(vm, &mut b, o); }
        (11, 10) => {
            let (t, e) = (thread(vm, g.u8()?)?, real(vm, g.u8()?)?);
            if !vm.instance_of(vm.heap.class_of(e), vm.k.throwable) { return Err(INVALID_OBJECT); }
            // (one that waits has left its lock with others)
            if t.wait != Wait::None || t.out || t.on != 0 || vm.dbg.thrown.iter().any(|x| x.0 == t.id) { return Err(NOT_THERE); }
            let h = vm.global(e);
            vm.dbg.thrown.push((t.id, h));
        }
        (11, 11) => { let t = thread(vm, g.u8()?)?; crate::natives::lang::interrupt(vm, t); }
        (11, 12) => { let t = thread(vm, g.u8()?)?; b.u4(t.halt); }
        (12, 1) => { let o = group(vm, g)?; let n = vm.get_field(o, "name") as Ref; b.text(vm.str_get(n).as_bytes()); }
        (12, 2) => { let o = group(vm, g)?; let p = vm.get_field(o, "parent") as Ref; let n = name(vm, p); b.u8(n); }
        (12, 3) => {
            let o = group(vm, g)?;
            let l: Vec<Ref> = vm.threads.iter().flatten().filter(|t| shown(t) && vm.heap.r32(t.peer, vm.k.th_group) == o).map(|t| t.peer).collect();
            b.u4(l.len() as u32);
            for p in l { let n = name(vm, p); b.u8(n); }
            let (n, a) = (vm.get_field(o, "ngroups") as u32, vm.get_field(o, "groups") as Ref);
            let l: Vec<Ref> = if a == 0 { vec![] } else { (0..n.min(vm.heap.len(a))).map(|i| vm.heap.aget(a, i)).collect() };
            b.u4(l.len() as u32);
            for p in l { let n = name(vm, p); b.u8(n); }
        }
        // ---- frames ----
        (16, 1) => {
            let (t, fp, m) = frame(vm, g)?;
            if *t.w(fp + F_FLAGS) & FK_MASK != FK_DEX { return Err(NATIVE); }
            let map = refs(vm, t, fp);
            let n = g.many(5)?;
            b.u4(n as u32);
            for _ in 0..n {
                let (r, ty) = (reg_of(vm, m, g.u4()?)?, g.u1()?);
                let wide = matches!(ty, b'J' | b'D');
                if wide && r + 1 >= vm.regs(m) { return Err(INVALID_SLOT); }
                let v = *t.w(fp + HDR + r) as u64 | if wide { (*t.w(fp + HDR + r + 1) as u64) << 32 } else { 0 };
                // the register of a variable that is not needed any more may have something else in it by now
                match ty { b'Z' | b'B' | b'S' | b'C' | b'I' | b'F' | b'J' | b'D' => value(vm, &mut b, ty, v, false), b'V' => return Err(INVALID_SLOT), _ => tagged(vm, &mut b, if is_ref(&map, r) { v as u32 } else { 0 }) }
            }
        }
        (16, 2) => {
            let (t, fp, m) = frame(vm, g)?;
            if *t.w(fp + F_FLAGS) & FK_MASK != FK_DEX { return Err(NATIVE); }
            let map = refs(vm, t, fp);
            for _ in 0..g.many(5)? {
                let (r, ty) = (reg_of(vm, m, g.u4()?)?, g.u1()?);
                let v = g.value(ty)?;
                let wide = matches!(ty, b'J' | b'D');
                let prim = matches!(ty, b'Z' | b'B' | b'S' | b'C' | b'I' | b'F' | b'J' | b'D');
                if wide && r + 1 >= vm.regs(m) || ty == b'V' { return Err(INVALID_SLOT); }
                // where the collector sees no object there can be none, and where it sees one there has to be one: a variable that can only be null here stays so
                if prim == is_ref(&map, r) || wide && is_ref(&map, r + 1) { return Err(TYPE_MISMATCH); }
                if prim { *t.w(fp + HDR + r) = v as u32; if wide { *t.w(fp + HDR + r + 1) = (v >> 32) as u32; } }
                else {
                    let o = object(vm, v)?;
                    let pc = *t.w(fp + F_PC);
                    if let Some(x) = tables::vars(vm, m).iter().find(|x| x.reg == r && x.from <= pc && pc < x.from + x.len) { if !fits(vm, o, x.desc, vm.cls(vm.mth(m).class).loader()) { return Err(TYPE_MISMATCH); } }
                    *t.w(fp + HDR + r) = o;
                }
                vm.dbg.changed.insert(m);
            }
            changed(vm);
        }
        (16, 3) => { let (t, fp, m) = frame(vm, g)?; let o = this(vm, t, fp, m); tagged(vm, &mut b, o); }
        // ---- events ----
        (15, 1) => {
            let (kind, halts) = (g.u1()?, g.u1()?);
            // (a class never goes, and that this began or ends is always told)
            if !matches!(kind, STEP | BREAKPOINT | EXCEPTION | BORN | DIED | LOADED | 9 | READ | WRITTEN | ENTRY | EXIT | RETURNS | 90 | 99) { return Err(if matches!(kind, 43..=46) { NOT_THERE } else { INVALID_EVENT }); }
            let mut mods = vec![];
            for _ in 0..g.many(1)? {
                mods.push(match g.u1()? {
                    1 => { let n = g.u4()?; if n as i32 <= 0 { return Err(ILLEGAL); } Mod::Count(n) }
                    2 => { g.u4()?; continue; }
                    3 => Mod::Thread(thread(vm, g.u8()?)?.id),
                    4 => Mod::Class(class(vm, g)?),
                    5 => Mod::Like(g.text()?),
                    6 => Mod::Unlike(g.text()?),
                    7 => {
                        g.u1()?;
                        class(vm, g)?;
                        let (m, pc) = (method(vm, g)?, g.u8()?);
                        let x = vm.mth(m);
                        if kind == BREAKPOINT && (x.code == 0 || x.flags & (MF_NATIVE | MF_OVERRIDE | MF_ABSTRACT) != 0 || !tables::begins(vm, m, pc)) { return Err(INVALID_PLACE); }
                        Mod::Place(m, pc as u32)
                    }
                    8 => { let c = g.u8()?; let c = if c == 0 { None } else { Some(class(vm, &mut Get(&c.to_be_bytes()))?) }; Mod::Thrown(c, g.u1()? != 0, g.u1()? != 0) }
                    9 => { class(vm, g)?; Mod::Field(field(vm, g)?) }
                    10 => { let t = stands(vm, g.u8()?)?; let mut p = Step { t: t.id, size: g.u4()?, deep: g.u4()?, fp: 0, m: NONE, pc: 0, line: -1, lines: vec![] }; if p.size > 1 || p.deep > 2 { return Err(ILLEGAL); } p.from(vm, t); Mod::Step(p) }
                    11 => { let o = g.u8()?; real(vm, o)?; Mod::Object(o) }
                    12 => Mod::Source(g.text()?),
                    _ => return Err(ILLEGAL),
                });
            }
            if kind == BREAKPOINT && !mods.iter().any(|m| matches!(m, Mod::Place(..))) || kind == STEP && !mods.iter().any(|m| matches!(m, Mod::Step(_))) { return Err(ILLEGAL); }
            s.last += 1;
            s.asks.push(Request { id: s.last, kind, halts: halts.min(2), mods });
            changed(vm);
            b.u4(s.last);
        }
        (15, 2) => { let (kind, id) = (g.u1()?, g.u4()?); s.asks.retain(|r| (r.kind, r.id) != (kind, id)); changed(vm); }
        (15, 3) => { s.asks.retain(|r| r.kind != BREAKPOINT); changed(vm); }
        _ => return Err(NOT_THERE),
    }
    Ok(Some(b))
}
fn group(vm: &mut Vm, g: &mut Get) -> Res<Ref> { let o = real(vm, g.u8()?)?; if kind(vm, o) == b'g' { Ok(o) } else { Err(INVALID_OBJECT) } }

// ---- methods that the debugger calls ----
/// The debugger wants thread `t` to call a method: it does so when it has its next turn. `object`: whose; `new`: it makes a new one
fn call(vm: &mut Vm, packet: u32, t: u64, mut m: MethodId, object_: u64, new: bool, g: &mut Get) -> Res<()> {
    let t = stands(vm, t)?;
    // one that waits in a native method would have to begin that again
    if t.wait != Wait::None || t.out || t.on != 0 || calling(state(vm), t.id) { return Err(NOT_HALTED); }
    let mut args = vec![];
    for _ in 0..g.many(1)? { let ty = g.u1()?; args.push((ty, g.value(ty)?)); }
    let how = g.u4()?;
    if object_ != 0 && how & 2 == 0 && vm.mth(m).access() & ACC_STATIC == 0 { let o = real(vm, object_)?; m = vm.select(vm.heap.class_of(o), m); }
    let x = vm.mth(m);
    if x.flags & MF_ABSTRACT != 0 && x.nat == 0 { return Err(INVALID_METHOD); }
    let d = vm.mdex(m);
    let types: Vec<&'static [u8]> = d.params(d.proto(d.method_id(x.didx as u32).1).2).map(|t| d.type_desc(t)).collect();
    if types.len() != args.len() { return Err(ILLEGAL); }
    for (want, (ty, v)) in types.iter().zip(&args) {
        let is = matches!(ty, b'L' | b'[' | b's' | b't' | b'g' | b'l' | b'c');
        if is != matches!(want[0], b'L' | b'[') || !is && *ty != want[0] { return Err(TYPE_MISMATCH); }
        if is { let o = object(vm, *v)?; if !fits(vm, o, want, vm.cls(x.class).loader()) { return Err(TYPE_MISMATCH); } }
    }
    let s = state(vm);
    let (single, was) = (how & 1 != 0, std::mem::take(&mut t.halt));
    // the others may have what it needs
    let late = !single && s.halts > 0;
    if late { s.halts -= 1; for t in vm.threads.iter_mut().flatten() { free(t, 1); } }
    free(t, 0);
    s.calls.push(Call { packet, t: t.id, m, args, object: object_, new, late, begun: false, was });
    Ok(())
}
/// The thread has its turn: here it goes. What it was about to do is kept in a frame below.
pub(super) fn begin(vm: &mut Vm, t: &mut Thread, k: usize) {
    let s = state(vm);
    s.calls[k].begun = true;
    let c = &s.calls[k];
    let (mut m, new) = (c.m, c.new);
    let mut a = vec![];
    let cls = vm.mth(m).class;
    // a string is made by another method
    let mut o = 0;
    if new && cls == vm.k.string { m = crate::natives::lang::string_factory(vm, m); }
    else if new { o = vm.heap.new_obj(cls); if vm.cls(cls).flags & (CF_FINALIZABLE | CF_FINREF) == CF_FINALIZABLE { crate::natives::lang::add_finalizer(vm, o); } a.push(o); }
    else if vm.mth(m).access() & ACC_STATIC == 0 { a.push(object(vm, c.object).unwrap_or(0)); }
    for (ty, v) in &c.args { match ty { b'J' | b'D' => a.extend([*v as u32, (*v >> 32) as u32]), b'Z' | b'B' | b'S' | b'C' | b'I' | b'F' => a.push(*v as u32), _ => { let o = object(vm, *v).unwrap_or(0); a.push(o); } } }
    let h = vm.dbg.thrown.iter().position(|x| x.0 == t.id).map_or(0, |k| vm.dbg.thrown.remove(k).1);
    let st = [t.ret as u32, (t.ret >> 32) as u32, t.ret_ref as u32, t.exc, t.nstate, t.saved, h, o];
    if !push_cont(t, done, &st, t.ret_ref as u32 | 1 << 3 | 1 << 7, FF_RETRY | FF_CATCH) { return overflow(vm, t); }
    (t.ret, t.ret_ref, t.exc, t.nstate) = (0, false, 0, 0);
    push_call2(vm, t, m, &a, 0);
    let cls = vm.mth(m).class;
    match vm.ensure_init(t, cls) { Ok(()) => {} Err(Trap::Init(c, m)) => push_clinit(vm, t, c, m), Err(x) => on_trap(vm, t, x) }
}
/// It has come to an end: the thread is where it was, and halted.
fn done(vm: &mut Vm, st: &[u32], r: Result<u64, Ref>) -> NRes {
    let t = vm.t();
    (t.ret, t.ret_ref, t.exc, t.nstate, t.saved) = (st[0] as u64 | (st[1] as u64) << 32, st[2] != 0, st[3], st[4], st[5]);
    if st[6] != 0 { vm.dbg.thrown.push((t.id, st[6])); vm.dbg.on = true; }
    if vm.dbg.s.is_none() { return Ok(0); }
    let s = state(vm);
    let Some(k) = s.calls.iter().rposition(|c| c.t == t.id && c.begun) else { return Ok(0) };
    let c = s.calls.remove(k);
    let (mut b, ty) = (vec![], if c.new { b'L' } else { vm.mshorty(c.m)[0] });
    let (v, e) = match r { Ok(v) => (if st[7] != 0 { st[7] as u64 } else { v }, 0), Err(e) => (0, e) };
    value(vm, &mut b, ty, v, false);
    tagged(vm, &mut b, e);
    if c.late { halt_all(vm); free(t, 1); }
    halt(t, c.was);
    answer(vm, c.packet, Ok(b));
    Ok(0)
}
