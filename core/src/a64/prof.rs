//! Where do the threads of an app spend their time? A sampling profile for the log, off unless asked for (the variable TINYDROID_PROFILE, or a line `profile=1` in
//! data/system/prefs). A thread of the host (host/src/unix/prof.rs) looks every few ms where each hand is: at the address that it runs at (`caught`), and at what it
//! has said about itself (`enter`). With each line that a game puts into the log comes what was found (`report`).
//!
//! It tells names of threads, of libraries and of our functions, numbers, and the instructions of the loops where the time goes. Nothing that the app has in memory.
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering::*};
use std::sync::Mutex;

/// What a hand says that it does
pub const JAVA: u32 = 0;
pub const CODE: u32 = 1;
pub const RUN: u32 = 2;
pub const INTERP: u32 = 3;
pub const TRANSLATE: u32 = 4;
pub const LOCK: u32 = 5;
pub const BIG: u32 = 6;
pub const ALONE: u32 = 7;
pub const IDLE: u32 = 8;
pub const KERNEL: u32 = 9;
pub const HLE: u32 = 10;
pub const SLOW: u32 = 11;
const TAGS: [&str; 12] = ["Java and device", "translated", "between units", "interpreted", "translating", "waits for the translator", "waits for the device", "waits for the others to leave the code", "idle", "kernel", "function", "one instruction interpreted"];
/// Why a thread of the app is not on a hand
pub const BLOCKED: u8 = 1;
pub const READY: u8 = 2;
pub const HOME: u8 = 3;
pub const PLACES: usize = 16;
const THREADS: usize = 1024;
static ON: AtomicBool = AtomicBool::new(false);
#[inline(always)]
pub fn on() -> bool { ON.load(Relaxed) }
pub fn start() { ON.store(true, SeqCst); }

struct Place { tag: AtomicU32, tid: AtomicU32, /* what was caught last: tag, thread, address */ got: AtomicBool, got_tag: AtomicU32, got_tid: AtomicU32, got_at: AtomicU64 }
static HANDS: [Place; PLACES] = [const { Place { tag: AtomicU32::new(0), tid: AtomicU32::new(0), got: AtomicBool::new(false), got_tag: AtomicU32::new(0), got_tid: AtomicU32::new(0), got_at: AtomicU64::new(0) } }; PLACES];
static WHY: [AtomicU8; THREADS] = [const { AtomicU8::new(0) }; THREADS];
/// How often each function and each call of the kernel was asked for, and each thread was found not running, by why
static CALLS: [AtomicU32; 4096] = [const { AtomicU32::new(0) }; 4096];
static SYSCALLS: [AtomicU32; 512] = [const { AtomicU32::new(0) }; 512];
/// Instructions that translated code has handed to the interpreter, by what they are: kind and how often
static ONES: [(AtomicU32, AtomicU32); 256] = [const { (AtomicU32::new(0), AtomicU32::new(0)) }; 256];
pub fn one(i: u32) {
    let h = (i.wrapping_mul(0x9e37_79b1) >> 24) as usize;
    for k in 0..8 {
        let (kind, n) = &ONES[(h + k) % ONES.len()];
        let was = kind.compare_exchange(0, i, Relaxed, Relaxed).map_or_else(|x| x, |_| i);
        if was == i { n.fetch_add(1, Relaxed); return; }
    }
}
/// Our functions that translated code has had done in place, by number: how often, and bytes for those that say how many
static PLACE: [(AtomicU32, AtomicU64); 2048] = [const { (AtomicU32::new(0), AtomicU64::new(0)) }; 2048];
pub fn in_place(n: u16, bytes: u64) { let (k, b) = &PLACE[n as usize % PLACE.len()]; k.fetch_add(1, Relaxed); b.fetch_add(bytes, Relaxed); }
/// What came of the calls of futex: a wait that did not begin, one that did, a wake that found nobody, one that woke somebody, other kinds
static FUTEX: [AtomicU32; 5] = [const { AtomicU32::new(0) }; 5];
pub fn futex(k: usize) { if on() { FUTEX[k].fetch_add(1, Relaxed); } }
/// How long hands have waited for the device: less than 10 us, 100 us, 1 ms, 10 ms, longer; and all of those waits together, in us
static WAITS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
pub fn waited(ns: u64) { if on() { WAITS[match ns { 0..10_000 => 0, ..100_000 => 1, ..1_000_000 => 2, ..10_000_000 => 3, _ => 4 }].fetch_add(1, Relaxed); WAITS[5].fetch_add(ns / 1000, Relaxed); } }
/// Turns of a thread of Java that took over `LONG` while there were hands: who, how often, ns, of that the collector; and the native methods that took over 1 ms
static TURNS: Mutex<Vec<(String, u32, u64, u64)>> = Mutex::new(Vec::new());
static NATIVES: Mutex<Vec<(String, u32, u64, u64)>> = Mutex::new(Vec::new());
pub const LONG: u64 = 2_000_000;
fn note(to: &Mutex<Vec<(String, u32, u64, u64)>>, what: String, ns: u64, gc: u64) {
    let mut l = to.lock().unwrap_or_else(|e| e.into_inner());
    match l.iter_mut().find(|x| x.0 == what) { Some(x) => { x.1 += 1; x.2 += ns; x.3 += gc; } None => if l.len() < 256 { l.push((what, 1, ns, gc)) } }
}
pub fn long_turn(who: &str, ns: u64, gc: u64) { note(&TURNS, who.chars().take(24).collect(), ns, gc); }
pub fn long_native(what: String, ns: u64) { note(&NATIVES, what, ns, 0); }
fn longest(of: &Mutex<Vec<(String, u32, u64, u64)>>, gc: bool) -> String {
    let mut l = std::mem::take(&mut *of.lock().unwrap_or_else(|e| e.into_inner()));
    l.sort_by_key(|x| std::cmp::Reverse(x.2));
    l.iter().take(10).map(|x| format!("{} {}x {} ms{}", x.0, x.1, x.2 / 1_000_000, if gc && x.3 != 0 { format!(" (collector {} ms)", x.3 / 1_000_000) } else { String::new() })).collect::<Vec<_>>().join(", ")
}
/// The most frequent ones since the last time
fn ones() -> String { let mut l: Vec<(u32, u32)> = ONES.iter().map(|(k, n)| (n.swap(0, Relaxed), k.swap(0, Relaxed))).filter(|x| x.0 != 0).collect(); l.sort_unstable_by(|a, b| b.cmp(a)); l.iter().take(10).map(|(n, k)| format!("{k:08x} {n}")).collect::<Vec<_>>().join(", ") }
#[derive(Default)]
pub struct Found {
    /// (thread, tag and what of it, address) of each sample
    pub raw: Vec<(u32, u32, u64)>,
    pub beats: u32,
    /// for each thread: beats in which it was not on a hand, by why
    pub off: Vec<[u32; 4]>,
    /// While a hand waited for the device: who had it (thread, and what he did), how often
    pub holders: Vec<((u32, u32), u32)>,
}
static FOUND: Mutex<Found> = Mutex::new(Found { raw: Vec::new(), beats: 0, off: Vec::new(), holders: Vec::new() });
/// So many samples between two reports at most: some minutes
const MOST: usize = 1 << 18;

#[cfg(target_arch = "x86_64")]
fn me() -> usize { super::jit::me() }
#[cfg(not(target_arch = "x86_64"))]
fn me() -> usize { 0 }
/// What the hand did before, to say so again
pub struct Was(usize, u32);
impl Drop for Was { fn drop(&mut self) { HANDS[self.0].tag.store(self.1, Relaxed); } }
/// From now until the result goes, this hand does `tag`; `what`: the number of the function or of the call of the kernel
#[inline(always)]
pub fn enter(tag: u32, what: u32) -> Option<Was> { if !on() { return None; } Some(entered(tag, what)) }
#[cold]
fn entered(tag: u32, what: u32) -> Was {
    let k = me() % PLACES;
    // (our own functions have numbers from 0, those of OpenGL from 10000: a half of the table for each)
    if tag == HLE { let n = if what >= 10_000 { 2048 + (what - 10_000).min(2047) } else { what.min(2047) }; CALLS[n as usize].fetch_add(1, Relaxed); }
    if tag == KERNEL { SYSCALLS[what as usize % SYSCALLS.len()].fetch_add(1, Relaxed); }
    Was(k, HANDS[k].tag.swap(tag | what << 8, Relaxed))
}
/// This hand runs a thread of the app from now on; 0: no thread in particular
#[inline(always)]
pub fn thread(tid: u32) { if on() { HANDS[me() % PLACES].tid.store(tid, Relaxed); } }
/// A thread leaves its hand, or has got what it waited for.
#[inline(always)]
pub fn left(tid: u32, why: u8) { if on() { WHY[tid as usize % THREADS].store(why, Relaxed); } }
/// The sampler has found hand `k` at this address. Nothing here may lock or allocate: it is called from a signal, or while the thread stands still.
pub fn caught(k: usize, at: u64) {
    let h = &HANDS[k % PLACES];
    h.got_tag.store(h.tag.load(Relaxed), Relaxed);
    h.got_tid.store(h.tid.load(Relaxed), Relaxed);
    h.got_at.store(at, Relaxed);
    h.got.store(true, Release);
}
/// One beat of the sampler is over: keep what was caught.
pub fn beat() {
    let mut f = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    f.beats += 1;
    let mut on = [u32::MAX; PLACES];
    let mut seen = [None; PLACES];
    let mut waits = 0;
    for (k, h) in HANDS.iter().enumerate() {
        if !h.got.swap(false, Acquire) { continue; }
        let (tag, tid) = (h.got_tag.load(Relaxed), h.got_tid.load(Relaxed));
        if tag & 255 != IDLE { on[k] = tid; }
        if tag & 255 == BIG { waits += 1; }
        seen[k] = Some((tid, tag));
        if f.raw.len() < MOST && tag & 255 != IDLE { f.raw.push((tid, tag, h.got_at.load(Relaxed))); }
    }
    // who has the device while others wait for it?
    if waits > 0 {
        let by = holder().and_then(|k| seen[k]).unwrap_or((0, IDLE));
        match f.holders.iter_mut().find(|x| x.0 == by) { Some(x) => x.1 += waits, None => if f.holders.len() < 256 { f.holders.push((by, waits)) } }
    }
    for (t, w) in WHY.iter().enumerate() {
        let w = w.load(Relaxed);
        if w == 0 || on.contains(&(t as u32)) { continue; }
        if f.off.len() <= t { f.off.resize(t + 1, [0; 4]); }
        f.off[t][w as usize] += 1;
    }
}
#[cfg(target_arch = "x86_64")]
fn holder() -> Option<usize> { crate::hands::holder() }
#[cfg(not(target_arch = "x86_64"))]
fn holder() -> Option<usize> { None }
/// What was found since the last time, and how often each function and each call of the kernel was asked for
pub fn take() -> (Found, Vec<(u32, u32)>, Vec<(u32, u32)>) {
    let f = std::mem::take(&mut *FOUND.lock().unwrap_or_else(|e| e.into_inner()));
    let most = |t: &[AtomicU32]| { let mut l: Vec<(u32, u32)> = t.iter().enumerate().map(|(k, n)| (n.swap(0, Relaxed), k as u32)).filter(|x| x.0 != 0).collect(); l.sort_unstable_by(|a, b| b.cmp(a)); l.truncate(10); l };
    (f, most(&CALLS).into_iter().map(|(n, k)| (n, if k >= 2048 { k - 2048 + 10_000 } else { k })).collect(), most(&SYSCALLS))
}

/// Lines for the log about the time since the last call
#[cfg(target_arch = "x86_64")]
pub fn report(vm: &mut crate::vm::Vm) -> Vec<String> {
    use super::{hle, jit};
    use std::collections::HashMap;
    let (found, calls, syscalls) = take();
    if found.beats == 0 { return vec![]; }
    let pc = |n: u32| n as f64 * 100. / found.beats as f64;
    let units = jit::units_at(found.raw.iter().filter(|x| x.1 & 255 == CODE).map(|x| x.2));
    // by thread: what; by unit: how often each place in it, and which threads
    let mut threads: HashMap<u32, HashMap<u32, u32>> = HashMap::new();
    let mut hot: HashMap<u64, (u64, u32, HashMap<u32, u32>, HashMap<u32, u32>)> = HashMap::new();
    let mut at = 0;
    let mut common = 0;
    for (tid, tag, _) in &found.raw {
        *threads.entry(*tid).or_default().entry(if matches!(tag & 255, HLE | KERNEL | SLOW | BIG) { *tag } else { tag & 255 }).or_default() += 1;
        if tag & 255 != CODE { continue; }
        let u = units[at];
        at += 1;
        let Some((lo, hi, ins)) = u else { common += 1; continue };
        let x = hot.entry(lo).or_insert((hi, 0, HashMap::new(), HashMap::new()));
        x.1 += 1;
        *x.2.entry(ins).or_default() += 1;
        *x.3.entry(*tid).or_default() += 1;
    }
    let name = |vm: &crate::vm::Vm, t: u32| if t == 0 { "(none: the device itself, or waiting)".into() } else { vm.threads.get(t as usize).and_then(|x| x.as_ref()).map_or_else(|| format!("thread {t}"), |x| x.name.chars().take(24).collect()) };
    let what = |k: u32| match (k & 255, k >> 8) { (HLE, n) => hle::name(n as u16).to_string(), (KERNEL, n) => format!("kernel call {n}"), (SLOW, n) if n != 0 => format!("{} in place", hle::name((n - 1) as u16)), (BIG, n) if n != 0 => format!("waits for the device after {}", after(n)), (t, _) => TAGS[t as usize % TAGS.len()].into() };
    let mut order: Vec<(u32, u32)> = threads.iter().map(|(t, m)| (m.values().sum(), *t)).collect();
    order.sort_unstable_by(|a, b| b.cmp(a));
    let mut out = vec![format!("profile: {} beats, {} samples of hands at work, {common} in code that all units share; percentages are of the beats", found.beats, found.raw.len())];
    for (n, t) in order.iter().take(6) {
        if pc(*n) < 3. { break; }
        let mut l: Vec<(u32, u32)> = threads[t].iter().map(|(k, n)| (*n, *k)).collect();
        l.sort_unstable_by(|a, b| b.cmp(a));
        let l: Vec<String> = l.iter().take(9).filter(|x| pc(x.0) >= 0.5).map(|x| format!("{} {:.0}%", what(x.1), pc(x.0))).collect();
        let off = if *t == 0 { [0; 4] } else { found.off.get(*t as usize).copied().unwrap_or([0; 4]) };
        out.push(format!("profile thread {}: on a hand {:.0}% [{}]; not: waits {:.0}%, ready for a hand {:.0}%, waits for the first hand {:.0}%", name(vm, *t), pc(*n), l.join(", "), pc(off[BLOCKED as usize]), pc(off[READY as usize]), pc(off[HOME as usize])));
    }
    let mut l: Vec<(u32, u32, u64)> = PLACE.iter().enumerate().map(|(k, x)| (x.0.swap(0, Relaxed), k as u32, x.1.swap(0, Relaxed))).filter(|x| x.0 != 0).collect();
    // by the time that they took: beats in which a hand was in them
    let time = |k: u32| found.raw.iter().filter(|x| x.1 == SLOW | (k + 1) << 8).count() as u32;
    let mut l: Vec<(u32, u32, u32, u64)> = l.drain(..).map(|(n, k, b)| (time(k), n, k, b)).collect();
    l.sort_unstable_by(|a, b| b.cmp(a));
    let l: Vec<String> = l.iter().take(10).map(|(t, n, k, b)| format!("{} {n} times, {:.1}% of a hand{}", hle::name(*k as u16), pc(*t), if *b == 0 { String::new() } else { format!(", {} KB", b >> 10) })).collect();
    if !l.is_empty() { out.push(format!("profile in place: {}", l.join("; "))); }
    let mut h = found.holders.clone();
    h.sort_by_key(|x| std::cmp::Reverse(x.1));
    let h: Vec<String> = h.iter().take(6).map(|((t, tag), n)| format!("{} ({}) {:.0}%", name(vm, *t), what(*tag), pc(*n))).collect();
    let fu: Vec<u32> = FUTEX.iter().map(|n| n.swap(0, Relaxed)).collect();
    let w: Vec<u64> = WAITS.iter().map(|n| n.swap(0, Relaxed)).collect();
    out.push(format!("profile turns of Java over 2 ms beside hands: {}; native methods over 1 ms in them: {}", longest(&TURNS, true), longest(&NATIVES, false)));
    out.push(format!("profile waits for the device: {} shorter than 10 us, {} than 100 us, {} than 1 ms, {} than 10 ms, {} longer; {} ms altogether", w[0], w[1], w[2], w[3], w[4], w[5] / 1000));
    out.push(format!("profile device: while hands waited for it, had by: {}; futex: {} waits that did not begin, {} that did, {} wakes of nobody, {} of somebody, {} others", if h.is_empty() { "nobody waited".into() } else { h.join(", ") }, fu[0], fu[1], fu[2], fu[3], fu[4]));
    let f: Vec<String> = calls.iter().map(|(n, k)| format!("{} {n}", hle::name(*k as u16))).collect();
    let s: Vec<String> = syscalls.iter().map(|(n, k)| format!("{k}: {n}")).collect();
    out.push(format!("profile calls: {}; of the kernel by number: {}; {}; instructions that translated code left to the interpreter, without their registers: {}", f.join(", "), s.join(", "), jit::changes(), ones()));
    let mut l: Vec<(u32, u64)> = hot.iter().map(|(lo, x)| (x.1, *lo)).collect();
    l.sort_unstable_by(|a, b| b.cmp(a));
    for (n, lo) in l.iter().take(8) {
        if pc(*n) < 2. { break; }
        let (hi, _, places, who) = &hot[lo];
        let words = ((hi - lo) / 4) as u32;
        // the stretch of 64 instructions with the most samples
        let score = |from: u32| places.iter().filter(|p| *p.0 >= from && *p.0 < from + 64).map(|p| *p.1).sum::<u32>();
        let from = places.keys().filter(|k| **k < words).map(|k| (*k).min(words.saturating_sub(64))).max_by_key(|k| (score(*k), u32::MAX - k)).unwrap_or(0);
        let mut most: Vec<(u32, u32)> = places.iter().map(|(k, n)| (*n, *k)).collect();
        most.sort_unstable_by(|a, b| b.cmp(a));
        let most: Vec<String> = most.iter().take(8).map(|(m, k)| if *k >= words { format!("ways in and out {}%", m * 100 / n) } else { format!("+{:x} {}%", k * 4, m * 100 / n) }).collect();
        let mut who: Vec<(u32, u32)> = who.iter().map(|(t, n)| (*n, *t)).collect();
        who.sort_unstable_by(|a, b| b.cmp(a));
        let who: Vec<String> = who.iter().take(3).map(|(m, t)| format!("{} {:.0}%", name(vm, *t), pc(*m))).collect();
        let code: Vec<String> = (from..words.min(from + 64)).map(|k| super::trap::word(lo + k as u64 * 4).map_or("?".into(), |w| format!("{w:08x}"))).collect();
        out.push(format!("profile unit {} {:.0}% ({}), {words} instructions; most at {}; from +{:x}: {}", super::proc::locate(vm, *lo), pc(*n), who.join(", "), most.join(", "), from * 4, code.join(" ")));
    }
    out
}
#[cfg(not(target_arch = "x86_64"))]
pub fn report(_: &mut crate::vm::Vm) -> Vec<String> { vec![] }
/// What a hand did before it asked for the device (`hands::turn`): 1 a slice was over, or a call of the kernel or a function of ours
pub fn call_of(s: &super::cpu::Stop, c: &super::cpu::Cpu) -> u32 { match s { super::cpu::Stop::Budget => 1, super::cpu::Stop::Svc => 0x10_0000 | c.x[8] as u32 & 0xffff, super::cpu::Stop::Hle(n) => 0x20_0000 | *n as u32, _ => 2 } }
#[cfg(target_arch = "x86_64")]
fn after(n: u32) -> String { match n >> 20 { 1 => format!("kernel call {}", n & 0xffff), 2 => super::hle::name(n as u16).into(), _ => if n == 1 { "a slice".into() } else { "another stop".into() } } }

#[cfg(test)]
mod tests {
    #[test]
    fn what_is_caught_is_counted() {
        super::start();
        super::thread(5);
        { let _a = super::enter(super::KERNEL, 98); super::caught(super::me(), 1234); }
        super::beat();
        super::left(7, super::BLOCKED);
        super::beat();
        let (f, _, s) = super::take();
        assert!(f.beats >= 2 && f.raw.contains(&(5, super::KERNEL | 98 << 8, 1234)) && f.off[7][super::BLOCKED as usize] >= 1, "{:?}", f.raw);
        assert!(s.iter().any(|x| x.1 == 98));
    }
}
