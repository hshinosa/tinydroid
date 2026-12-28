// Some texts follow Android (Apache-2.0), see NOTICE
//! Recording: AudioRecord, and below it what OpenSL ES, AAudio and MediaRecorder record with. The microphone (senses.rs) has one channel and 48000 samples a second; whoever records gets the rate,
//! the channels and the kind of numbers that he asks for. As long as nothing comes from it, because somebody still has to allow it or because it is mute, there is silence that takes just as long:
//! a loop that reads does not stand still. The same with what the device itself plays (`Tap`, for AudioPlaybackCaptureConfiguration): it comes from the mixer (audio.rs), on both sides.
use super::os::*;
use super::{guests, senses};
use crate::natives::lang::err;
use crate::vm::*;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

const HZ: u64 = senses::RATE;
/// Waves of the highest tone on each side of a sample that count for it, and how finely the table knows them
const WAVES: usize = 24; const FINE: usize = 64;
/// From 48000 samples a second to another rate, without the tones that the new one cannot have
struct Turn { rate: u64, /* sin(x) / x with a window */ tab: Vec<f32>, /* waves for each sample that comes in */ cut: f32, /* samples of both sides that came in, the number of the first of them, and of the next that goes out */ x: Vec<[f32; 2]>, at: i64, n: u64 }
impl Turn {
    fn new(rate: u32) -> Turn {
        let bessel = |x: f64| { let (mut s, mut t) = (1., 1.); for k in 1..40 { t *= (x / 2. / k as f64).powi(2); s += t; } s };
        // (Kaiser's window: what lies outside is 80 dB quieter)
        let tab = (0..WAVES * FINE + 2).map(|i| { let u = i as f64 / FINE as f64; let p = std::f64::consts::PI * u; let w = u / WAVES as f64; if w >= 1. { 0. } else { ((if i == 0 { 1. } else { p.sin() / p }) * bessel(8. * (1. - w * w).sqrt()) / bessel(8.)) as f32 } }).collect();
        Turn { rate: rate as u64, tab, cut: 0.92 * (rate as f32 / HZ as f32).min(1.), x: vec![], at: 0, n: 0 }
    }
    fn half(&self) -> i64 { (WAVES as f32 / self.cut) as i64 + 1 }
    fn put(&mut self, s: impl Iterator<Item = [f32; 2]>, out: &mut dyn FnMut([f32; 2])) {
        self.x.extend(s);
        let h = self.half();
        loop {
            // between which two of those that came in it lies
            let (i, part) = ((self.n * HZ / self.rate) as i64, (self.n * HZ % self.rate) as f32 / self.rate as f32);
            if i + h >= self.at + self.x.len() as i64 { break; }
            let first = (i - h + 1).max(self.at);
            let mut v = [0.; 2];
            for (k, x) in self.x[(first - self.at) as usize..=(i + h - self.at) as usize].iter().enumerate() {
                let u = ((first + k as i64 - i) as f32 - part).abs() * self.cut * FINE as f32;
                let j = u as usize;
                if j < WAVES * FINE { let a = self.tab[j]; let k = a + (self.tab[j + 1] - a) * (u - j as f32); v = [v[0] + x[0] * k, v[1] + x[1] * k]; }
            }
            out(v.map(|v| v * self.cut));
            self.n += 1;
        }
        let old = ((self.n * HZ / self.rate) as i64 - h - self.at).clamp(0, self.x.len() as i64);
        if old > 4096 { self.x.drain(..old as usize); self.at += old; }
    }
}

/// What one may hear of that which the device plays: which packages, and what for: a bit for each AudioAttributes.USAGE_*. `id`: the yes that it is for (java/tinydroid/Mic.java); nobody any more when that is over
pub struct Tap { id: i32, pkgs: Vec<String>, usages: u32 }
/// Somebody who records. `fmt` as in AudioFormat: 2 for 16 bits, 3 for 8 bits, 4 for floats
pub struct Mic {
    pub rate: u32, pub ch: u32, pub fmt: u32, pub cap: usize, source: i32, session: u32, port: u32, peer: u32,
    on: bool, /* the microphone runs for this one, too */ ear: bool, turn: Option<Turn>,
    /// not the microphone, but what the device plays
    tap: Option<Tap>,
    q: VecDeque<[f32; 2]>, /* those that were there, that somebody took, and that found no room */ pub pos: u64, pub read: u64, pub lost: u64, over: bool,
    /// the next sample of the microphone; since when it goes on, when the last one came, and samples until then, with those of silence
    from: u64, since: u64, last: u64, fed: u64,
    marker: u32, marked: bool, period: u32, next: u64,
}
pub type MicRc = Rc<RefCell<Mic>>;
#[derive(Default)]
pub struct Record { all: Vec<MicRc>, ports: u32, session: u32, /* AudioManager.setMicrophoneMute */ pub deaf: bool }
impl Record {
    /// Those that record what the device plays
    pub fn taps(&self) -> Vec<MicRc> { self.all.iter().filter(|m| { let m = m.borrow(); m.on && m.tap.is_some() }).cloned().collect() }
}

/// May the package that asks listen? The permission, and what somebody has said about it since (java/tinydroid/Pm.java and Ops.java write these files; 27 is OP_RECORD_AUDIO)
pub fn may(vm: &mut Vm) -> bool {
    let p = guests::name(vm);
    let mut has = |f: &str, l: &dyn Fn(&str) -> bool| vm.ext.files.slurp(f).is_some_and(|b| String::from_utf8_lossy(&b).lines().any(l));
    has(&format!("/data/system/grants/{p}"), &|l| l == "android.permission.RECORD_AUDIO") && !has("/data/system/appops", &|l| l.strip_prefix(&p[..]).and_then(|l| l.strip_prefix(" 27 ")).is_some_and(|m| m != "0" && m != "4"))
}
fn changed(vm: &mut Vm) { crate::machine::tell(vm, "Ltinydroid/Mic;", "changed(Ljava/lang/String;)V", "") }
impl Mic {
    /// None: there is no microphone, or none of this kind
    pub fn new(vm: &mut Vm, rate: u32, ch: u32, fmt: u32, cap: usize, source: i32, session: u32) -> Option<MicRc> { Mic::of(vm, rate, ch, fmt, cap, source, session, None) }
    fn of(vm: &mut Vm, rate: u32, ch: u32, fmt: u32, cap: usize, source: i32, session: u32, tap: Option<Tap>) -> Option<MicRc> {
        if tap.is_none() && !senses::there(vm) || !(4000..=192_000).contains(&rate) || !(1..=8).contains(&ch) || !matches!(fmt, 2 | 3 | 4) { return None; }
        let r = &mut vm.ext.fw.record;
        r.ports += 1;
        // (sessions of players have numbers of their own: audio.rs)
        if session == 0 { r.session += 8; }
        let m = Mic { rate, ch, fmt, cap: cap.max(rate as usize / 50), source, session: if session == 0 { r.session + 100_001 } else { session }, port: r.ports + 1000, peer: 0, on: false, ear: false, turn: None, tap, q: VecDeque::new(), pos: 0, read: 0, lost: 0, over: false, from: 0, since: 0, last: 0, fed: 0, marker: 0, marked: false, period: 0, next: 0 };
        let m = Rc::new(RefCell::new(m));
        r.all.push(m.clone());
        Some(m)
    }
    pub fn frame(&self) -> usize { self.ch as usize * match self.fmt { 3 => 1, 4 => 4, _ => 2 } }
    pub fn on(&self) -> bool { self.on }
    pub fn session(&self) -> u32 { self.session }
    pub fn ready(&self) -> usize { self.q.len() }
    fn put(&mut self, v: [f32; 2]) { if self.q.len() < self.cap + self.rate as usize / 5 { self.q.push_back(v); self.pos += 1; self.over = false; } else { if !self.over { self.lost += 1; } self.over = true; } }
    /// Does it want to hear this, and may it?
    pub fn hears(&self, f: &super::audio::From) -> bool { self.tap.as_ref().is_some_and(|t| !f.shy && (0..32).contains(&f.usage) && t.usages >> f.usage & 1 != 0 && t.pkgs.iter().any(|p| **p == *f.pkg)) }
    /// Nothing was to be heard from where it is until then.
    pub fn quiet(&mut self, until: u64) {
        let due = until.saturating_sub(self.since) as u128 * HZ as u128 / 1_000_000_000;
        // (the device itself may have stood still: that is no silence that anybody wants to have)
        if due as u64 > self.fed + 2 * HZ { self.since = until - self.fed * 1_000_000_000 / HZ; } else { let k = (due as u64).saturating_sub(self.fed); if k > 0 { self.catch((0..k).map(|_| [0.; 2])); } }
        self.last = until;
    }
    pub fn catch(&mut self, s: impl Iterator<Item = [f32; 2]>) { self.feed(s.map(|v| v.map(|v| v.clamp(-32768., 32767.)))); }
    fn feed(&mut self, s: impl Iterator<Item = [f32; 2]>) {
        match self.turn.take() { None => for v in s { self.fed += 1; self.put(v); }, Some(mut t) => { let mut n = 0; t.put(s.inspect(|_| n += 1), &mut |v| self.put(v)); self.fed += n; self.turn = Some(t); } }
    }
    /// Up to so many moments, as the app wants them; answers how many there were.
    pub fn take(&mut self, to: &mut [u8]) -> usize {
        let (n, f) = ((to.len() / self.frame()).min(self.q.len()), self.frame());
        for (v, o) in self.q.drain(..n).zip(to.chunks_exact_mut(f)) {
            let v = if self.ch == 1 { [(v[0] + v[1]) / 2.; 2] } else { v };
            for (k, o) in o.chunks_exact_mut(f / self.ch as usize).enumerate() {
                let v = v[k & 1];
                let i = v.round_ties_even().clamp(-32768., 32767.) as i16;
                match self.fmt { 3 => o[0] = ((i >> 8) + 128) as u8, 4 => o.copy_from_slice(&(v / 32768.).clamp(-1., 1.).to_le_bytes()), _ => o.copy_from_slice(&i.to_le_bytes()) }
            }
        }
        self.read += n as u64;
        n
    }
}
/// The microphone begins to run for this one. Whether it may is not known at once: ask `begun`.
pub fn begin(vm: &mut Vm, m: &MicRc) {
    if m.borrow().ear || m.borrow().tap.is_some() && m.borrow().on { return; }
    let tap = m.borrow().tap.is_some();
    if tap { super::audio::advance(vm); }
    let (from, now) = (if tap { 0 } else { senses::listen(vm) }, vm.host.now());
    let mut m = m.borrow_mut();
    // (nobody has to be asked for what is here already)
    if tap { m.on = true; } else { m.ear = true; }
    m.turn = (m.rate as u64 != HZ).then(|| Turn::new(m.rate));
    m.q.clear();
    (m.from, m.since, m.last, m.fed, m.pos, m.read, m.marked, m.over) = (from, now, now, 0, 0, 0, false, false);
    m.next = m.period as u64;
}
/// None: nobody has said anything so far. The one who asks waits a moment for it, and goes on with silence.
pub fn begun(vm: &mut Vm, m: &MicRc) -> Option<bool> {
    if m.borrow().on { return Some(true); }
    let ok = match senses::said(vm, "ear") { Some(s) => s == "ok", None if vm.host.now() - m.borrow().since < 1_000_000_000 => return None, None => true };
    if ok { if !std::mem::replace(&mut m.borrow_mut().on, true) { changed(vm); } } else { vm.log(5, "AudioRecord", "the microphone was refused"); end(vm, m); }
    Some(ok)
}
pub fn end(vm: &mut Vm, m: &MicRc) {
    pump(vm, m);
    let (ear, on) = { let mut m = m.borrow_mut(); m.turn = None; (std::mem::take(&mut m.ear), std::mem::take(&mut m.on)) };
    if ear { senses::leave(vm); }
    if on && m.borrow().tap.is_none() { changed(vm); }
}
pub fn close(vm: &mut Vm, m: &MicRc) {
    end(vm, m);
    vm.ext.fw.record.all.retain(|x| !Rc::ptr_eq(x, m));
    let p = std::mem::take(&mut m.borrow_mut().peer);
    if p != 0 { vm.drop_global(p); }
}
/// Fetch what the microphone has heard meanwhile.
pub fn pump(vm: &mut Vm, m: &MicRc) {
    if !m.borrow().on { return; }
    let now = vm.host.now();
    let tap = m.borrow().tap.is_some();
    let (at, v) = if tap { super::audio::advance(vm); let at = vm.ext.fw.audio.at(); m.borrow_mut().quiet(at); (0, vec![]) } else { senses::samples(vm, m.borrow().from, usize::MAX) };
    let deaf = vm.ext.fw.record.deaf;
    let (peer, says) = {
        let mut m = m.borrow_mut();
        m.from = at + v.len() as u64;
        if !v.is_empty() { m.last = now; m.feed(v.iter().map(|v| if deaf { [0.; 2] } else { [*v as f32; 2] })); }
        else if !tap && now - m.last > 250_000_000 {
            let due = (now - m.since) * HZ / 1_000_000_000;
            // the device itself may have stood still: that is no silence that anybody wants to have
            if due > m.fed + 2 * HZ { m.since = now; m.fed = 0; } else { let k = due.saturating_sub(m.fed + HZ / 10); m.feed((0..k).map(|_| [0.; 2])); }
        }
        let mut says = vec![];
        if m.marker != 0 && !m.marked && m.pos >= m.marker as u64 { m.marked = true; says.push(2u32); }
        while m.period != 0 && m.pos >= m.next { m.next += m.period as u64; if says.len() < 20 { says.push(3); } }
        (m.peer, says)
    };
    let l = vm.ext.fw.main_looper;
    if l == 0 || peer == 0 || says.is_empty() { return; }
    for w in says { let g = vm.global(vm.globals[peer as usize]); vm.ext.fw.loopers[l as usize].cbs.push_back(Cb::Call(g, "Landroid/media/AudioRecord;", "postEventFromNative(Ljava/lang/Object;IIILjava/lang/Object;)V", vec![w, 0, 0, 0])); }
    wake_looper(vm, l);
}
/// Called by the machine; returns when it wants to be called again.
pub fn tick(vm: &mut Vm) -> u64 {
    if vm.ext.fw.record.all.is_empty() { return u64::MAX; }
    let mut on = false;
    for m in vm.ext.fw.record.all.clone() { if m.borrow().on { on = true; pump(vm, &m); } }
    if on { 10_000_000 } else { u64::MAX }
}
/// When it is worth to look again for so many moments more
pub fn soon(vm: &Vm, m: &Mic, need: usize) -> u64 { vm.host.now() + (need as u64 * 1_000_000_000 / m.rate as u64).clamp(2_000_000, 20_000_000) }

fn of(vm: &Vm, a: A) -> Option<MicRc> { let h = vm.get_field(a.r(0), "mNativeRecorderInJavaObj"); if h == 0 { None } else { Some(unsafe { &*(h as usize as *const MicRc) }.clone()) } }
const WRONG: u64 = -3i64 as u64; const BAD: u64 = -2i64 as u64;
/// Up to `n` bytes to where `to` says; a blocking one waits for all of them.
fn read(vm: &mut Vm, a: A, to: &dyn Fn(&Vm) -> *mut u8, n: usize, block: bool) -> NRes {
    vm.hurry(-16);
    let m = match of(vm, a) { Some(m) => m, None => {
        // released while this one waited: then it is just over
        let th = vm.t();
        if th.nstate == 0 { return Ok(WRONG); }
        th.wake_at = u64::MAX;
        return Ok(th.saved as u64);
    } };
    pump(vm, &m);
    let p = to(vm);
    let th = vm.t();
    if th.nstate == 0 { th.nstate = 1; th.saved = 0; }
    let done = th.saved as usize;
    let mut m = m.borrow_mut();
    let f = m.frame();
    let all = n / f * f;
    let k = done + f * m.take(unsafe { std::slice::from_raw_parts_mut(p.add(done), all - done) });
    let th = vm.t();
    th.saved = k as u32;
    if k == all || !block || !m.on { th.wake_at = u64::MAX; return Ok(k as u64); }
    vm.t().wake_at = soon(vm, &m, (all - k) / f);
    Err(Trap::Block(Wait::Sleep))
}
fn java(vm: &mut Vm, a: A) -> NRes { super::codec::ours(vm, a, "Ltinydroid/Mic;") }
pub fn register(n: &mut Nats) {
    n.class("Landroid/media/AudioRecord;");
    n.n("native_get_min_buff_size", |_, a| {
        let b = match a.i(2) { 3 => 1, 2 => 2, 4 => 4, _ => return Ok(BAD) };
        if !(4000..=192_000).contains(&a.i(0)) || !(1..=8).contains(&a.i(1)) { return Ok(BAD); }
        Ok(((a.i(0) / 25).max(256) * a.i(1) * b) as u64)
    });
    // what the app may do and what it asks for is looked at there, then `open` makes it
    n.n("native_setup", java);
    fn free(vm: &mut Vm, a: A) -> NRes {
        let h = vm.get_field(a.r(0), "mNativeRecorderInJavaObj");
        if h == 0 { return Ok(0); }
        vm.set_field(a.r(0), "mNativeRecorderInJavaObj", 0);
        let m = *unsafe { Box::from_raw(h as usize as *mut MicRc) };
        close(vm, &m);
        Ok(0)
    }
    n.n("native_release", free);
    n.n("native_finalize", free);
    n.n("native_start", |vm, a| {
        let Some(m) = of(vm, a) else { return err("Ljava/lang/IllegalStateException;", "it is released already") };
        if m.borrow().on { return Ok(0); }
        begin(vm, &m);
        match begun(vm, &m) { Some(ok) => { vm.t().wake_at = u64::MAX; Ok(if ok { 0 } else { WRONG }) } None => { vm.t().wake_at = vm.host.now() + 3_000_000; Err(Trap::Block(Wait::Sleep)) } }
    });
    n.n("native_stop", |vm, a| match of(vm, a) { Some(m) => { end(vm, &m); Ok(0) } None => err("Ljava/lang/IllegalStateException;", "it is released already") });
    fn array(vm: &mut Vm, a: A, size: usize) -> NRes {
        let (r, o, n) = (a.r(1), a.u(2) as usize * size, a.u(3) as usize * size);
        if r == 0 { return Ok(BAD); }
        read(vm, a, &move |vm| unsafe { vm.heap.ptr(r).add(8 + o) as *mut u8 }, n, a.z(4)).map(|n| if (n as i64) < 0 { n } else { n / size as u64 })
    }
    n.n("native_read_in_byte_array", |vm, a| array(vm, a, 1));
    n.n("native_read_in_short_array", |vm, a| array(vm, a, 2));
    n.n("native_read_in_float_array", |vm, a| array(vm, a, 4));
    // (from the beginning of the buffer, wherever it is: Android does not look)
    n.n("native_read_in_direct_buffer", |vm, a| {
        let r = a.r(1);
        if r == 0 || vm.get_field(r, "address") == 0 { return Ok(BAD); }
        let n = (a.i(2).max(0) as usize).min(vm.get_field(r, "capacity") as usize);
        read(vm, a, &move |vm| vm.get_field(r, "address") as usize as *mut u8, n, a.z(3))
    });
    fn with(vm: &mut Vm, a: A, f: impl FnOnce(&mut Mic) -> i64) -> NRes { match of(vm, a) { Some(m) => { pump(vm, &m); let r = f(&mut m.borrow_mut()); Ok(r as u64) } None => err("Ljava/lang/IllegalStateException;", "Unable to retrieve AudioRecord pointer") } }
    n.n("native_get_buffer_size_in_frames", |vm, a| with(vm, a, |m| m.cap as i64));
    n.n("native_set_marker_pos", |vm, a| with(vm, a, |m| { m.marker = a.u(1); m.marked = false; 0 }));
    n.n("native_get_marker_pos", |vm, a| with(vm, a, |m| m.marker as i64));
    n.n("native_set_pos_update_period", |vm, a| with(vm, a, |m| { m.period = a.u(1); m.next = m.pos + m.period as u64; 0 }));
    n.n("native_get_pos_update_period", |vm, a| with(vm, a, |m| m.period as i64));
    n.n("native_setInputDevice", |vm, a| Ok(of(vm, a).is_some() as u64));
    n.n("native_getRoutedDeviceId", |vm, a| Ok(of(vm, a).map_or(0, |m| if m.borrow().on { 2 } else { 0 })));
    n.n("native_getPortId", |vm, a| with(vm, a, |m| m.port as i64));
    for s in ["native_enableDeviceCallback", "native_disableDeviceCallback", "native_get_active_microphones"] { n.n(s, |_, _| Ok(0)); }
    // there is one microphone, and it hears in all directions
    for s in ["native_set_preferred_microphone_direction", "native_set_preferred_microphone_field_dimension"] { n.n(s, |_, _| Ok(WRONG)); }
    n.n("native_getMetrics", java);
    // when the newest of those that were there was heard
    n.n("native_get_timestamp", |vm, a| {
        let Some(m) = of(vm, a) else { return err("Ljava/lang/IllegalStateException;", "Unable to retrieve AudioRecord pointer for getTimestamp()") };
        pump(vm, &m);
        let m = m.borrow();
        if !m.on || m.pos == 0 { return Ok(WRONG); }
        vm.set_field(a.r(1), "framePosition", m.pos);
        vm.set_field(a.r(1), "nanoTime", m.last);
        Ok(0)
    });

    n.class("Landroid/media/AudioSystem;");
    n.n("isSourceActive", |vm, a| Ok(vm.ext.fw.record.all.iter().any(|m| { let m = m.borrow(); m.on && m.source == a.i(0) }) as u64));

    n.class("Ltinydroid/Mic;");
    n.n("may", |vm, _| Ok(may(vm) as u64));
    // (recorder, weak reference to it, rate, channels, format, bytes, source, session; for what the device plays the number of the yes to it, which packages and what for): its session, 0 if there is no microphone
    n.n("open", |vm, a| {
        let (rate, ch, fmt) = (a.u(2), a.u(3), a.u(4));
        let f = ch as usize * match fmt { 3 => 1, 4 => 4, _ => 2 };
        let tap = (a.r(9) != 0).then(|| Tap { id: a.i(8), usages: a.u(10), pkgs: (0..vm.heap.len(a.r(9))).map(|i| { let s = vm.heap.r32(a.r(9), 8 + i * 4); vm.str_get(s) }).collect() });
        let Some(m) = Mic::of(vm, rate, ch, fmt, a.u(5) as usize / f.max(1), a.i(6), a.u(7), tap) else { return Ok(0) };
        let p = vm.global(a.r(1));
        m.borrow_mut().peer = p;
        let s = m.borrow().session;
        vm.set_field(a.r(0), "mNativeRecorderInJavaObj", crate::handle(m));
        Ok(s as u64)
    });
    // the yes to this is over: from here on there is silence
    n.n("still", |vm, a| { super::audio::advance(vm); for m in &vm.ext.fw.record.all { if let Some(t) = &mut m.borrow_mut().tap { if t.id == a.i(0) { t.pkgs.clear(); } } } Ok(0) });
    // the app that asks lets others record what it plays from now on, or not
    n.n("shy", |vm, a| { let p = guests::name(vm); let s = &mut vm.ext.fw.audio.shy; if a.z(0) { s.insert(p); } else { s.remove(&p); } Ok(0) });
    // for each one that records now: port, session, source, rate, channels, format, whether it hears nothing
    n.n("list", |vm, _| {
        let d = vm.ext.fw.record.deaf as i32;
        let l: Vec<i32> = vm.ext.fw.record.all.iter().filter(|m| m.borrow().on && m.borrow().tap.is_none()).flat_map(|m| { let m = m.borrow(); [m.port as i32, m.session as i32, m.source, m.rate as i32, m.ch as i32, m.fmt as i32, d] }).collect();
        Ok(vm.arr_ints(&l) as u64)
    });
    n.n("mute", |vm, a| { let on = a.z(0); if std::mem::replace(&mut vm.ext.fw.record.deaf, on) != on { changed(vm); } Ok(0) });

    use crate::sound::{aac, opus::encode as opus, Packs};
    fn enc(h: i64) -> &'static mut dyn Packs { unsafe { &mut **(h as usize as *mut Box<dyn Packs>) } }
    n.class("Ltinydroid/Tones;");
    n.n("open", |_, a| {
        let (rate, ch, bits) = (a.u(1), a.u(2) as usize, a.u(3));
        let e: Option<Box<dyn Packs>> = if a.z(0) { opus::Encoder::new(rate, ch, bits).map(|e| Box::new(e) as _) } else { aac::Encoder::new(rate, ch, bits).map(|e| Box::new(e) as _) };
        Ok(e.map_or(0, crate::handle))
    });
    n.n("close(J)V", |_, a| { unsafe { drop(Box::from_raw(a.j(0) as usize as *mut Box<dyn Packs>)) } Ok(0) });
    n.n("push", |_, a| {
        let (e, n) = (enc(a.j(0)), a.i(4).max(0) as usize);
        let d = if n == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(a.j(2) as usize as *const u8, n) } };
        if a.z(5) { e.push(&mut d.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]) * 32768.), a.z(6)); } else { e.push(&mut d.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32), a.z(6)); }
        Ok(e.waiting() as u64)
    });
    n.n("size", |_, a| Ok(enc(a.j(0)).next() as u64));
    n.n("take", |_, a| { if let Some(p) = enc(a.j(0)).pop() { unsafe { std::ptr::copy_nonoverlapping(p.as_ptr(), a.j(2) as usize as *mut u8, p.len()); } } Ok(0) });
    n.n("flush(J)V", |_, a| { enc(a.j(0)).flush(); Ok(0) });
    n.n("setup", |vm, a| { let s = enc(a.j(0)).setup(); Ok(vm.arr_bytes(&s) as u64) });
}

#[cfg(test)]
mod tests {
    use super::*;
    /// How loud a tone is in samples
    fn tone(v: &[f32], hz: f64, rate: u32) -> f64 { let (mut a, mut b) = (0., 0.); for (i, v) in v.iter().enumerate() { let (s, c) = (i as f64 * hz / rate as f64 * std::f64::consts::TAU).sin_cos(); a += s * *v as f64; b += c * *v as f64; } 2. * (a * a + b * b).sqrt() / v.len() as f64 }
    #[test]
    fn rates() {
        for rate in [4000, 8000, 11025, 12345, 16000, 22050, 32000, 44100, 88200, 96000, 192000] {
            // one tone that fits, and one that does not: that one would come back as another
            for (hz, fits) in [(440., true), (rate as f64 * 0.4, true), (rate as f64 * 0.56, false)] {
                if hz > 21000. { continue; }
                let mut t = Turn::new(rate); let mut o = vec![];
                let x: Vec<f32> = (0..96000).map(|i| ((i as f64 * hz / 48000. * std::f64::consts::TAU).sin() * 10000.) as f32).collect();
                for p in x.chunks(481) { t.put(p.iter().map(|v| [*v, -*v]), &mut |v| { assert!(v[0] == -v[1]); o.push(v[0]); }); }
                assert!((o.len() as i64 - 2 * rate as i64).abs() < rate as i64 / 100, "{rate}: {}", o.len());
                let mid = &o[rate as usize / 4..rate as usize * 5 / 4];
                let all = (mid.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / mid.len() as f64).sqrt();
                if fits { let l = tone(mid, hz, rate); let rest = (all * all - l * l / 2.).max(0.).sqrt(); assert!((l - 10000.).abs() < 200. && rest < 20., "{rate} Hz, {hz}: {l}, {rest}"); } else { assert!(all < 15., "{rate} Hz, {hz}: {all}"); }
            }
        }
    }
}
