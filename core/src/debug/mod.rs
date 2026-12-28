//! What a debugger needs from the virtual machine: threads that halt, places where they do, and what is told about it. `jdwp` speaks the protocol; that only apps under
//! development can be reached is decided in `adb::wire`.
//!
//! Nobody pays for this as long as no debugger is there: `Dbg::on` is asked where a thread begins its turn and in a few places that are rare anyway. While one is there,
//! `interp::run` comes by here before it goes on with a frame (`gate`, `alone`), and there is a second copy of the interpreter that asks before every instruction (`at`).
//! Translated code goes on to run, but never a method with a breakpoint: those have no code (`bars`), and nothing has them inside. What a debugger has to see to the last
//! instruction, a thread that steps for example, is interpreted (`alone`); if it steps over a call, that runs as fast as ever until the frame above the one that waits returns
//! (`FF_STEP`). All code is made anew when a debugger comes: then every register is in its frame wherever somebody may look (`Flow::all`).
//!
//! A thread is halted between two instructions and never in the middle of one, so whoever looks finds frames as the collector does. A native method that computes goes on to do
//! so, as on a phone, and halts when it wants to return to Java.
mod jdwp;
mod tables;
pub use jdwp::{chunk, Session};
use crate::class::*;
use crate::heap::Ref;
use crate::interp::*;
use crate::vm::*;

#[derive(Default)]
pub struct Dbg {
    /// Somebody has to be asked before a thread goes on: a debugger, or what one has left behind.
    pub on: bool,
    /// methods that are interpreted: with a breakpoint, or because somebody has changed a variable of it that translated code may take for a constant
    barred: Set<MethodId>, changed: Set<MethodId>,
    /// there is code that was made before `barred` was like this
    stale: bool,
    /// exceptions that a debugger was told of before anybody had to deal with them: thread, handle
    thrown: Vec<(u32, u32)>,
    s: Option<Box<State>>,
    /// The app waits for a debugger (Debug.waitForDebugger)
    pub waits: bool,
    /// what is on its way to whoever is at the other end of adb; None: nobody is there. And how many packets that did not ask for were sent
    pub out: Option<Vec<u8>>, sent: u32,
}
impl Dbg {
    /// May this method be translated, or lie inside another one?
    #[inline(always)]
    pub fn bars(&self, m: MethodId) -> bool { !self.barred.is_empty() && self.barred.contains(&m) }
    pub fn there(&self) -> bool { self.s.is_some() }
}

// kinds of events
const STEP: u8 = 1; const BREAKPOINT: u8 = 2; const EXCEPTION: u8 = 4; const BORN: u8 = 6; const DIED: u8 = 7; const LOADED: u8 = 8; const READ: u8 = 20; const WRITTEN: u8 = 21; const ENTRY: u8 = 40; const EXIT: u8 = 41; const RETURNS: u8 = 42;

/// What a request of the debugger asks for besides the kind
enum Mod { Count(u32), Thread(u32), Class(ClassId), Like(String), Unlike(String), Place(MethodId, u32), Thrown(Option<ClassId>, bool, bool), Field(Field), Step(Step), Object(u64), Source(String) }
/// A thread that steps: how big the steps are (0: an instruction, 1: a line), whether into calls (0), over them (1) or out of the method (2), and where it is
struct Step { t: u32, size: u32, deep: u32, fp: u32, m: MethodId, pc: u32, line: i32, lines: Vec<(u32, i32)> }
struct Request { id: u32, kind: u8, halts: u8, mods: Vec<Mod> }
/// A method that the debugger wants to be called: on which thread, and what is to be put back afterwards
struct Call { packet: u32, t: u32, m: MethodId, args: Vec<(u8, u64)>, object: u64, new: bool, /* all others were freed for it */ late: bool, begun: bool, was: u32 }
struct State {
    asks: Vec<Request>,
    /// events that wait because the debugger wants to hear nothing now
    hold: Option<Vec<u8>>,
    /// the number of the last request
    last: u32,
    objs: jdwp::Objects,
    /// so many times all threads were halted
    halts: u32,
    /// where threads were halted: what is there was told, and is not told again when they go on: thread, frame, pc
    past: Vec<(u32, u32, u32)>,
    /// classes that threads have loaded: of these the debugger hears before anything of them runs
    news: Vec<(u32, ClassId)>,
    calls: Vec<Call>,
    /// every instruction matters, on all threads
    all: bool,
    steps: bool,
    /// threads that the debugger knows of
    known: Vec<(u32, u64)>,
    /// when it said something last
    heard: u64,
    bye: bool,
}

/// Threads of Java that a debugger may see. Those that ask something for the host (`run_method`) go on when all others are halted.
fn shown(t: &Thread) -> bool { t.peer != 0 && !t.host && !t.dead }
fn halt(t: &mut Thread, n: u32) { t.halt += n; t.held = t.halt > 0 || t.lent; }
fn free(t: &mut Thread, n: u32) { t.halt = t.halt.saturating_sub(n); t.held = t.halt > 0 || t.lent; }

/// A debugger is there.
fn come(vm: &mut Vm) {
    if vm.dbg.s.is_some() { return; }
    let heard = vm.host.now();
    let known = vm.threads.iter().flatten().filter(|t| shown(t)).map(|t| t.id).collect::<Vec<_>>();
    vm.dbg.s = Some(Box::new(State { asks: vec![], hold: None, last: 0, objs: Default::default(), halts: 0, past: vec![], news: vec![], calls: vec![], all: false, steps: false, known: vec![], heard, bye: false }));
    vm.dbg.on = true;
    vm.dbg.waits = false;
    vm.dbg.stale = !anew(vm);
    for t in known { let p = vm.thread(t).peer; let o = jdwp::name(vm, p); state(vm).known.push((t, o)); }
}
/// It is gone: everybody goes on, and all is as fast as before.
pub fn leave(vm: &mut Vm) {
    let Some(mut s) = vm.dbg.s.take() else { return };
    s.objs.end(vm);
    for t in vm.threads.iter_mut().flatten() { free(t, u32::MAX); }
    vm.dbg.barred = vm.dbg.changed.clone();
    vm.log(4, "debugger", "gone");
    over(vm);
}
fn over(vm: &mut Vm) { if vm.dbg.s.is_none() && vm.dbg.thrown.is_empty() { vm.dbg.on = false; if !anew(vm) { vm.dbg.on = true; } } }
#[cfg(target_arch = "x86_64")]
fn anew(vm: &mut Vm) -> bool { crate::dj::anew(vm) }
#[cfg(not(target_arch = "x86_64"))]
fn anew(_: &mut Vm) -> bool { true }
fn state(vm: &mut Vm) -> &'static mut State { unsafe { &mut *(&mut **vm.dbg.s.as_mut().unwrap() as *mut State) } }
/// For how many ms has the debugger said nothing? -1: there is none
pub fn quiet(vm: &Vm) -> i64 { vm.dbg.s.as_ref().map_or(-1, |s| (vm.host.now().saturating_sub(s.heard) / 1_000_000) as i64) }
/// Is the main thread halted, or does the app wait for a debugger there? Then nobody answers who needs that thread.
pub fn halted(vm: &Vm) -> bool { vm.dbg.waits || vm.dbg.on && vm.threads.get(vm.main_tid as usize).is_some_and(|t| t.as_ref().is_some_and(|t| t.halt > 0)) }

// ---- threads that halt ----
fn halt_all(vm: &mut Vm) { state(vm).halts += 1; for t in vm.threads.iter_mut().flatten() { if shown(t) { halt(t, 1); } } }
fn free_all(vm: &mut Vm) { let s = state(vm); s.halts = s.halts.saturating_sub(1); for t in vm.threads.iter_mut().flatten() { free(t, 1); } rest(vm); }
/// If somebody runs again, objects are not kept for the debugger any longer than the app needs them.
fn rest(vm: &mut Vm) { if !vm.threads.iter().flatten().any(|t| t.halt > 0) { let s = state(vm); s.objs.weaken(vm); } }
/// A thread was started. If all are halted, it is, too.
pub fn born(vm: &mut Vm, t: &mut Thread) { if let Some(s) = &vm.dbg.s { halt(t, s.halts); } }
fn calling(s: &State, t: u32) -> bool { s.calls.iter().any(|c| c.t == t && c.begun) }

// ---- where the interpreter comes by ----
/// Before a thread goes on with the frame on top. True: it has to wait.
#[cold]
pub fn gate(vm: &mut Vm, t: &mut Thread) -> bool {
    if t.held { return true; }
    if vm.dbg.stale { vm.dbg.stale = !anew(vm); }
    if vm.dbg.s.is_none() {
        if !go_on(vm, t) { over(vm); }
        return false;
    }
    let s = state(vm);
    if let Some(k) = s.calls.iter().position(|c| c.t == t.id && !c.begun) { jdwp::begin(vm, t, k); return false; }
    if go_on(vm, t) { return false; }
    told(vm, t)
}
/// The exception that this thread was halted for finds whoever deals with it.
fn go_on(vm: &mut Vm, t: &mut Thread) -> bool {
    let Some(k) = vm.dbg.thrown.iter().position(|x| x.0 == t.id) else { return false };
    let (_, g) = vm.dbg.thrown.remove(k);
    let e = vm.globals[g as usize];
    vm.drop_global(g);
    unwind_(vm, t, e);
    true
}
/// The debugger hears of classes that this thread has loaded. True: it has to wait.
fn told(vm: &mut Vm, t: &mut Thread) -> bool {
    let s = state(vm);
    while let Some(k) = s.news.iter().position(|n| n.0 == t.id) {
        let (_, c) = s.news.remove(k);
        let l = s.wants(vm, t.id, LOADED, |vm, r, m| jdwp::of_class(vm, r, m, c));
        if l.is_empty() { continue; }
        let mut b = vec![];
        jdwp::prepared(vm, &mut b, t.peer, c);
        tell(vm, t, l.into_iter().map(|r| (r, b.clone())).collect());
        if t.held { return true; }
    }
    false
}
/// A class is there. Whoever is in translated code leaves it before anything of the class runs.
#[cold]
pub fn loaded(vm: &mut Vm, c: ClassId) {
    let Some(s) = &mut vm.dbg.s else { return };
    if vm.cur.is_null() || !s.asks.iter().any(|r| r.kind == LOADED) { return; }
    s.news.push((unsafe { (*vm.cur).id }, c));
    #[cfg(target_arch = "x86_64")]
    crate::dj::leave(vm);
}
/// Does the frame on top have to be interpreted? If the thread is to step in a frame further down, that one is told when what is above it returns.
#[cold]
pub fn alone(vm: &mut Vm, t: &mut Thread) -> bool {
    let Some(s) = &vm.dbg.s else { return false };
    if s.all { return true; }
    if !s.steps || calling(s, t.id) { return false; }
    let mut yes = false;
    for p in s.asks.iter().flat_map(|r| &r.mods) {
        let Mod::Step(p) = p else { continue };
        if p.t != t.id { continue; }
        // out of a method: it does not matter what that does until then
        let near = if p.deep == 2 { t.fp < p.fp } else { t.fp <= p.fp };
        if p.deep == 0 || near { yes = true; continue; }
        let mut fp = t.fp;
        while fp > p.fp { let q = fp - *t.w(fp + F_PREV); if q < p.fp || q == p.fp && p.deep != 2 { break; } fp = q; }
        *t.w(fp + F_FLAGS) |= FF_STEP;
    }
    yes
}
/// Does somebody want to see what happens in this method, though it does so little that no frame is needed for it?
#[cold]
pub fn shows(vm: &Vm, t: &Thread, m: MethodId) -> bool {
    vm.dbg.bars(m) || vm.dbg.s.as_ref().is_some_and(|s| s.all || s.steps && !calling(s, t.id) && s.asks.iter().flat_map(|r| &r.mods).any(|p| matches!(p, Mod::Step(p) if p.t == t.id && p.deep == 0)))
}
/// Before each instruction. True: the thread halts here.
#[inline(never)]
pub fn at(vm: &mut Vm, t: &mut Thread) -> bool {
    let Some(s) = &vm.dbg.s else { return false };
    if !s.news.is_empty() && told(vm, t) { return true; }
    let (fp, m, pc) = (t.fp, *t.w(t.fp + F_METHOD), *t.w(t.fp + F_PC));
    let s = state(vm);
    if let Some(k) = s.past.iter().position(|p| p.0 == t.id) {
        let p = s.past[k];
        if (p.1, p.2) == (fp, pc) { return false; }
        // (what it called on the way here runs in frames above it)
        if fp <= p.1 { s.past.remove(k); }
    }
    if !s.all && !s.steps && !vm.dbg.bars(m) || !shown(t) { return false; }
    let mut l: Vec<(usize, Vec<u8>)> = vec![];
    let bare = |vm: &mut Vm, l: &mut Vec<(usize, Vec<u8>)>, w: Vec<usize>| if !w.is_empty() { let mut b = vec![]; jdwp::spot(vm, &mut b, t, m, pc); l.extend(w.into_iter().map(|r| (r, b.clone()))); };
    if s.steps && !calling(s, t.id) { let w = s.wants(vm, t.id, STEP, |vm, r, x| if let Mod::Step(p) = x { p.t == t.id && p.done(vm, t, m, pc) } else { jdwp::of_place(vm, r, x, m, pc) }); bare(vm, &mut l, w); }
    if vm.dbg.bars(m) { let w = s.wants(vm, t.id, BREAKPOINT, |vm, r, x| if let Mod::Place(a, b) = x { (*a, *b) == (m, pc) } else { jdwp::of_place(vm, r, x, m, pc) }); bare(vm, &mut l, w); }
    if s.all { jdwp::everything(vm, t, m, pc, &mut l); }
    if l.is_empty() { return false; }
    s.past.push((t.id, fp, pc));
    tell(vm, t, l);
    t.held
}
impl Step {
    /// Has the step come to its end here?
    fn done(&mut self, vm: &mut Vm, t: &Thread, m: MethodId, pc: u32) -> bool {
        if t.fp > self.fp { return self.deep == 0 && (self.size == 0 || vm.mdex(m).line_for(vm.mth(m).code, pc) >= 0); }
        // it has returned, or somebody further down deals with an exception
        if t.fp < self.fp || m != self.m { return true; }
        if self.deep == 2 { return false; }
        if self.size == 0 { return true; }
        let k = self.lines.partition_point(|l| l.0 <= pc);
        let line = if k == 0 { -1 } else { self.lines[k - 1].1 };
        self.line < 0 || line >= 0 && line != self.line
    }
    /// From here on
    fn from(&mut self, vm: &Vm, t: &Thread) {
        (self.fp, self.m, self.pc) = (t.fp, *t.w(t.fp + F_METHOD), *t.w(t.fp + F_PC));
        self.lines = if self.m == NONE { vec![] } else { tables::lines(vm, self.m) };
        let k = self.lines.partition_point(|l| l.0 <= self.pc);
        self.line = if k == 0 { -1 } else { self.lines[k - 1].1 };
    }
}
impl State {
    /// The requests of a kind that want to hear of something. `is`: does it fit what this one asks for? Whoever counts has counted then.
    fn wants(&mut self, vm: &mut Vm, t: u32, kind: u8, mut is: impl FnMut(&mut Vm, &Thread, &mut Mod) -> bool) -> Vec<usize> {
        let mut l = vec![];
        for (i, r) in self.asks.iter_mut().enumerate() {
            if r.kind != kind { continue; }
            let th = vm.thread(t);
            if r.mods.iter_mut().all(|x| match x { Mod::Count(n) => { *n = n.saturating_sub(1); *n == 0 } Mod::Thread(k) => *k == t, x => is(vm, th, x) }) { l.push(i); }
        }
        l
    }
}
/// Tell the debugger what has happened to a thread, everything at one place at once, and halt whom it wants to be halted.
fn tell(vm: &mut Vm, t: &mut Thread, l: Vec<(usize, Vec<u8>)>) {
    let s = state(vm);
    // (who works for the host is not halted)
    let halts = if shown(t) { l.iter().map(|x| s.asks[x.0].halts).max().unwrap_or(0) } else { 0 };
    let mut b = vec![halts];
    b.extend((l.len() as u32).to_be_bytes());
    for (r, d) in &l { b.push(s.asks[*r].kind); b.extend(s.asks[*r].id.to_be_bytes()); b.extend(d); }
    // a step that is not over goes on from here
    for (r, _) in &l { for x in &mut s.asks[*r].mods { if let Mod::Step(p) = x { p.from(vm, t); } } }
    // whoever has counted to the end is done
    let mut gone: Vec<usize> = l.iter().map(|x| x.0).filter(|r| s.asks[*r].mods.iter().any(|m| matches!(m, Mod::Count(_)))).collect();
    gone.sort_unstable();
    for r in gone.into_iter().rev() { s.asks.remove(r); }
    jdwp::send(vm, &b);
    match halts { 1 => halt(t, 1), 2 => halt_all(vm), _ => {} }
    changed(vm);
}
/// The requests are not what they were: who has to be interpreted now?
fn changed(vm: &mut Vm) {
    let s = state(vm);
    s.all = s.asks.iter().any(|r| matches!(r.kind, ENTRY | EXIT | RETURNS | READ | WRITTEN));
    s.steps = s.asks.iter().any(|r| r.kind == STEP);
    let mut b = vm.dbg.changed.clone();
    b.extend(s.asks.iter().filter(|r| r.kind == BREAKPOINT).flat_map(|r| &r.mods).filter_map(|m| if let Mod::Place(m, _) = m { Some(*m) } else { None }));
    if b != vm.dbg.barred { vm.dbg.barred = b; vm.dbg.stale = true; }
}
/// An exception is about to look for somebody who deals with it. True: the debugger was told, and the thread has to wait.
#[cold]
pub fn thrown(vm: &mut Vm, t: &mut Thread, e: Ref) -> bool {
    if vm.dbg.s.is_none() || !state(vm).asks.iter().any(|r| r.kind == EXCEPTION) || !shown(t) { return false; }
    let ec = vm.heap.class_of(e);
    let f = frames(vm, t);
    let Some(&(_, m, pc)) = f.first() else { return false };
    let mut fp = t.fp;
    let to = loop {
        let fl = *t.w(fp + F_FLAGS);
        if fl & FK_MASK == FK_BASE { break None; }
        if fl & FK_MASK == FK_DEX && fl & FF_NEEDLOCK == 0 { let (m, pc) = (*t.w(fp + F_METHOD), *t.w(fp + F_PC)); if let Some(h) = handler(vm, m, pc, ec) { break Some((m, h)); } }
        fp -= *t.w(fp + F_PREV);
    };
    let l = state(vm).wants(vm, t.id, EXCEPTION, |vm, r, x| match x { Mod::Thrown(c, caught, not) => c.is_none_or(|c| vm.instance_of(ec, c)) && if to.is_some() { *caught } else { *not }, x => jdwp::of_place(vm, r, x, m, pc) });
    if l.is_empty() { return false; }
    let mut b = vec![];
    jdwp::spot(vm, &mut b, t, m, pc);
    jdwp::tagged(vm, &mut b, e);
    match to { Some((m, h)) => jdwp::place(vm, &mut b, m, h as u64), None => b.extend([0; 25]) }
    let g = vm.global(e);
    tell(vm, t, l.into_iter().map(|r| (r, b.clone())).collect());
    if t.held { vm.dbg.thrown.push((t.id, g)); } else { vm.drop_global(g); }
    t.held
}
/// The frames of a thread from the top, without what the runtime has in between: where, which method, and which instruction
fn frames(vm: &Vm, t: &Thread) -> Vec<(u32, MethodId, u32)> {
    let (mut v, mut fp) = (vec![], t.fp);
    loop {
        let fl = *t.w(fp + F_FLAGS) & FK_MASK;
        if fl == FK_BASE { return v; }
        let m = *t.w(fp + F_METHOD);
        if m != NONE && m < vm.methods.len() { v.push((fp, m, if fl == FK_DEX { *t.w(fp + F_PC) } else { NONE })); }
        fp -= *t.w(fp + F_PREV);
    }
}
