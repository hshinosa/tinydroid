// The values follow Android (Apache-2.0), see NOTICE
//! The sensors that feel how the device is held and moved. There is one thing behind all of them: how it stands in the world just now, and what pushes it. The page of --serve says so
//! (host/src/serve.html, `S.motion`), out of the sensors of the computer if it has some, else out of what somebody does on its panel "Tilt". From that every sensor is worked out for the moment that it
//! speaks of, at the rate that an app wants. As long as nobody listens nothing is asked for and nothing runs.
//!
//! What is asked of the page is "motion on" and "motion off". What it says:
//!   motion at <x> <y> <z> <w> [<ax> <ay> <az>]   how the picture stands in the world: a quaternion from the picture (x to the right, y up, z towards whoever looks) to the world (x east, y north, z up);
//!                                                and what pushes it besides gravity, in m/s² along the same axes of the picture
//!   motion shake 1, motion shake 0               somebody shakes it
//! The device is turned against that picture by whole quarters (view.rs, `turn`), so that down is down however an app wants the screen.
use super::os::wake_looper;
use crate::heap::Ref;
use crate::vfs::{FKind, OpenFile};
use crate::vm::*;

const MS: u64 = 1_000_000;
const G: f64 = 9.80665;
/// The field of the earth in µT: to the north, and into the ground
const FIELD: [f64; 3] = [0., 24., -42.];
/// So long a turn of the screen takes as the sensors feel it
const TURN: u64 = 300 * MS;
/// What a thread that was busy has missed for longer than this is not told any more.
const LATE: u64 = 100 * MS;
/// So long somebody has to move the device until that counts as being on the way.
const FAR: u64 = 3000 * MS;

pub struct Kind { /* as in android.hardware.Sensor */ pub id: i32, pub name: &'static str, pub text: &'static str, pub range: f32, pub step: f32, pub power: f32, /* once: it tells of one thing and is off then */ pub once: bool }
const fn k(id: i32, name: &'static str, text: &'static str, range: f32, step: f32, power: f32) -> Kind { Kind { id, name, text, range, step, power, once: false } }
/// The number of a sensor for apps (its handle) is its place here, from 1 on.
pub static ALL: [Kind; 13] = [
    k(1, "Tinydroid Accelerometer", "android.sensor.accelerometer", 78.4532, 0.0024, 0.15),
    k(2, "Tinydroid Magnetic field Sensor", "android.sensor.magnetic_field", 4900., 0.15, 1.1),
    k(3, "Tinydroid Orientation Sensor", "android.sensor.orientation", 360., 0.0039, 1.4),
    k(4, "Tinydroid Gyroscope", "android.sensor.gyroscope", 34.9066, 0.001, 0.5),
    k(9, "Tinydroid Gravity Sensor", "android.sensor.gravity", 9.80665, 0.0024, 1.4),
    k(10, "Tinydroid Linear Acceleration Sensor", "android.sensor.linear_acceleration", 78.4532, 0.0024, 1.4),
    k(11, "Tinydroid Rotation Vector Sensor", "android.sensor.rotation_vector", 1., 5.9604645e-8, 1.4),
    k(14, "Tinydroid Magnetic field Sensor (uncalibrated)", "android.sensor.magnetic_field_uncalibrated", 4900., 0.15, 1.1),
    k(15, "Tinydroid Game Rotation Vector Sensor", "android.sensor.game_rotation_vector", 1., 5.9604645e-8, 0.7),
    k(16, "Tinydroid Gyroscope (uncalibrated)", "android.sensor.gyroscope_uncalibrated", 34.9066, 0.001, 0.5),
    Kind { id: 17, name: "Tinydroid Significant Motion Sensor", text: "android.sensor.significant_motion", range: 1., step: 1., power: 0.15, once: true },
    k(20, "Tinydroid Geomagnetic Rotation Vector Sensor", "android.sensor.geomagnetic_rotation_vector", 1., 5.9604645e-8, 1.2),
    k(35, "Tinydroid Accelerometer (uncalibrated)", "android.sensor.accelerometer_uncalibrated", 78.4532, 0.0024, 0.15),
];
/// µs between two events: the shortest and the longest time that one can ask for
pub const SPAN: (i32, i32) = (5000, 1_000_000);
impl Kind {
    pub fn min(&self) -> i32 { if self.once { -1 } else { SPAN.0 } }
    pub fn max(&self) -> i32 { if self.once { 0 } else { SPAN.1 } }
    /// bit 0: it wakes the device; from bit 1 on when it speaks: 0 all the time, 2 once
    pub fn flags(&self) -> i32 { if self.once { 5 } else { 0 } }
}

type Q = [f64; 4];
type V = [f64; 3];
fn mul(a: Q, b: Q) -> Q { let ([x, y, z, w], [i, j, k, l]) = (a, b); [w * i + x * l + y * k - z * j, w * j - x * k + y * l + z * i, w * k + x * j - y * i + z * l, w * l - x * i - y * j - z * k] }
fn inv(q: Q) -> Q { [-q[0], -q[1], -q[2], q[3]] }
/// A vector turned by q
fn turned(q: Q, v: V) -> V { let r = mul(mul(q, [v[0], v[1], v[2], 0.]), inv(q)); [r[0], r[1], r[2]] }
fn quarters(n: i32) -> Q { let a = n as f64 * std::f64::consts::FRAC_PI_4; [0., 0., a.sin(), a.cos()] }
/// The axis times the angle, the short way round
fn log(q: Q) -> V { let s = if q[3] < 0. { -1. } else { 1. }; let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt(); let k = if n < 1e-9 { 2. } else { 2. * n.atan2(q[3] * s) / n } * s; [q[0] * k, q[1] * k, q[2] * k] }
fn exp(v: V) -> Q { let a = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt(); if a < 1e-9 { return [v[0] / 2., v[1] / 2., v[2] / 2., 1.]; } let k = (a / 2.).sin() / a; [v[0] * k, v[1] * k, v[2] * k, (a / 2.).cos()] }

struct On { /* place in ALL */ i: usize, at: u64, every: u64, /* for one that speaks once: how long there was motion */ moved: u64 }
/// Whoever listens: an android.hardware.SystemSensorManager$BaseEventQueue, or (`fd`) an ASensorEventQueue. `looper`: where he hears it; `of`: the package whose it is (guests.rs)
pub struct Queue { of: u32, weak: u32, floats: u32, looper: u32, pub fd: i32, on: Vec<On>, /* sensors that have told all they had */ flushed: Vec<usize> }
pub struct Motion {
    queues: Vec<Option<Queue>>, on: bool,
    /// the device goes from one position to another, from when until when; it is the picture turned by `turn` quarters
    from: Q, to: Q, begin: u64, end: u64, view: Q, turn: i32,
    /// what pushes it, along the axes of the picture; since when somebody shakes it; when the last word came
    push: V, shaken: Option<u64>, heard: u64,
}
impl Default for Motion {
    // upright and leaned back a little, as one holds it
    fn default() -> Motion { let a = 35f64.to_radians(); let q = [a.sin(), 0., 0., a.cos()]; Motion { queues: vec![], on: false, from: q, to: q, begin: 0, end: 0, view: q, turn: 0, push: [0.; 3], shaken: None, heard: 0 } }
}
impl Motion {
    /// How the device stands at some time, and how fast it turns about its own axes
    fn pose(&self, t: u64) -> (Q, V) {
        if t >= self.end { return (self.to, [0.; 3]); }
        let (d, v) = ((self.end - self.begin) as f64, log(mul(inv(self.from), self.to)));
        let k = t.saturating_sub(self.begin) as f64 / d;
        (mul(self.from, exp(v.map(|x| x * k))), v.map(|x| x * 1e9 / d))
    }
    fn go(&mut self, now: u64, dur: u64) { (self.from, self.to, self.begin, self.end) = (self.pose(now).0, mul(self.view, quarters(self.turn)), now, now + dur); }
    /// What pushes the device besides gravity, along its own axes. Somebody who shakes it does so five times a second, mostly sideways.
    fn push(&self, t: u64) -> V {
        let mut p = self.push;
        if let Some(s) = self.shaken { let a = t.saturating_sub(s) as f64 * 1e-9 * 5. * std::f64::consts::TAU; p[0] += 35. * a.sin(); p[1] += 15. * a.cos(); }
        turned(inv(quarters(self.turn)), p)
    }
    fn moves(&self) -> bool { self.shaken.is_some() || self.push.iter().map(|x| x * x).sum::<f64>() > 1. }
    /// What a sensor says at that time
    fn says(&self, i: usize, t: u64) -> [f32; 16] {
        let (q, spin) = self.pose(t);
        let own = |v: V| turned(inv(q), v);
        let sum = |a: V, b: V| [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
        let up = || own([0., 0., 1.]);
        let mut o = [0f64; 16];
        let v: V = match ALL[i].id {
            1 | 35 => { let v = sum(own([0., 0., G]), self.push(t)); let m = ALL[i].range as f64; v.map(|x| x.clamp(-m, m)) }
            2 | 14 => own(FIELD),
            3 => { let (x, u) = (turned(q, [1., 0., 0.]), up()); let a = (-x[1]).atan2(x[0]).to_degrees(); [if a < 0. { a + 360. } else { a }, (-u[1]).atan2(u[2]).to_degrees(), u[0].clamp(-1., 1.).asin().to_degrees()] }
            4 | 16 => spin,
            9 => own([0., 0., G]),
            10 => self.push(t),
            17 => [1., 0., 0.],
            _ => { let s = if q[3] < 0. { -1. } else { 1. }; o[3] = q[3] * s; [q[0] * s, q[1] * s, q[2] * s] }
        };
        o[..3].copy_from_slice(&v);
        // (no minus before a zero)
        o.map(|x| x as f32 + 0.)
    }
}
fn all(vm: &mut Vm) -> &mut Motion { &mut vm.ext.fw.senses.motion }
/// Our timers stand among those of a looper (os.rs): the number of a queue with this bit
pub const TIMER: u32 = 1 << 31;

/// A line of the page. False: it is about something else.
pub fn told(vm: &mut Vm, line: &str) -> bool {
    let Some(l) = line.strip_prefix("motion") else { return false };
    let w: Vec<&str> = l.split_ascii_whitespace().collect();
    let now = vm.host.now();
    let m = all(vm);
    match w.first().copied() {
        Some("at") => {
            let v: Vec<f64> = w[1..].iter().filter_map(|x| x.parse().ok()).filter(|x: &f64| x.is_finite()).collect();
            let n = v.iter().take(4).map(|x| x * x).sum::<f64>().sqrt();
            if v.len() < 4 || n < 0.5 { return true; }
            m.view = [v[0] / n, v[1] / n, v[2] / n, v[3] / n];
            m.push = if v.len() >= 7 { [v[4], v[5], v[6]] } else { [0.; 3] };
            // it gets there in about the time until the next word
            let d = now.saturating_sub(m.heard).clamp(8 * MS, 100 * MS);
            // (the first one after a while says how it is, and not that it has moved)
            let first = std::mem::replace(&mut m.heard, now) == 0;
            m.go(now, d);
            if first { m.end = 0; }
        }
        Some("shake") => m.shaken = if w.get(1) == Some(&"1") { Some(m.shaken.unwrap_or(now)) } else { None },
        _ => {}
    }
    if m.moves() {
        let mut l = vec![];
        for (n, q) in m.queues.iter_mut().enumerate() { if let Some(q) = q { for o in q.on.iter_mut().filter(|o| ALL[o.i].once && o.at == u64::MAX) { o.at = now + o.every; l.push(n); } } }
        for n in l { arm(vm, n); }
    }
    true
}
fn held(vm: &mut Vm) { let (now, r) = (vm.host.now(), vm.ext.fw.screen.turn); let m = all(vm); if m.turn != r { m.turn = r; m.go(now, TURN); } }

/// When a queue wants to be asked again
fn next(q: &Queue) -> u64 { if q.flushed.is_empty() { q.on.iter().map(|o| o.at).min().unwrap_or(u64::MAX) } else { 0 } }
fn arm(vm: &mut Vm, n: usize) {
    let Some(q) = all(vm).queues.get(n).and_then(|q| q.as_ref()) else { return };
    let (at, l, fd) = (next(q), q.looper, q.fd);
    if fd >= 0 {
        if let Ok(f) = vm.ext.files.get(fd) { if let FKind::Timer(t, _) = &mut f.borrow_mut().kind { *t = if at == u64::MAX { 0 } else { at.max(1) }; } }
        crate::natives::io::wake_io(vm);
        return wake_looper(vm, l);
    }
    let id = TIMER | n as u32;
    let Some(lo) = vm.ext.fw.loopers.get_mut(l as usize) else { return };
    lo.timers.retain(|t| t.1 != id);
    if at == u64::MAX { return; }
    lo.timers.push((at, id));
    for t in vm.threads.iter_mut().flatten() { if t.wait == Wait::Poll(l) && t.wake_at > at { t.wake_at = at; } }
}
/// Somebody wants to listen on this looper. `fd`: he has a file there that rings; Java has a weak reference instead.
pub fn open(vm: &mut Vm, looper: u32, weak: Ref, native: bool) -> usize {
    let fd = if native { vm.ext.files.add(OpenFile { kind: FKind::Timer(0, 0), pos: 0, flags: 0, path: String::new() }) as i32 } else { -1 };
    let floats = if native { 0 } else { let c = vm.boot("[F"); let a = vm.heap.new_arr(c, 16); vm.global(a) };
    let (of, weak) = (super::guests::who(vm), vm.global(weak));
    let q = Some(Queue { of, weak, floats, looper, fd, on: vec![], flushed: vec![] });
    let l = &mut all(vm).queues;
    match l.iter().position(|x| x.is_none()) { Some(i) => { l[i] = q; i } None => { l.push(q); l.len() - 1 } }
}
pub fn close(vm: &mut Vm, n: usize) {
    let Some(q) = all(vm).queues.get_mut(n).and_then(|q| q.take()) else { return };
    vm.drop_global(q.weak);
    vm.drop_global(q.floats);
    if let Some(l) = vm.ext.fw.loopers.get_mut(q.looper as usize) { l.timers.retain(|t| t.1 != TIMER | n as u32); l.fds.retain(|f| q.fd < 0 || f.fd != q.fd); }
    if q.fd >= 0 { let _ = crate::a64::proc::close(vm, q.fd); }
    wanted(vm);
}
/// A guest is no longer there (java/tinydroid/Guest.java). Its queues stay for what is left of its threads, and have nothing more to say.
fn gone(vm: &mut Vm, of: u32) {
    for n in 0..all(vm).queues.len() {
        let Some(q) = queue(vm, n).filter(|q| q.of == of) else { continue };
        q.on.clear();
        q.flushed.clear();
        rearm(vm, n);
    }
}
pub fn queue(vm: &mut Vm, n: usize) -> Option<&mut Queue> { all(vm).queues.get_mut(n).and_then(|q| q.as_mut()) }
/// The page speaks as long as anybody listens.
fn wanted(vm: &mut Vm) {
    let turn = vm.ext.fw.screen.turn;
    let m = all(vm);
    let on = m.queues.iter().flatten().any(|q| !q.on.is_empty());
    if on == std::mem::replace(&mut m.on, on) { return; }
    // whatever happened meanwhile is over
    if on { (m.turn, m.heard) = (turn, 0); m.go(0, 0); m.end = 0; } else { m.shaken = None; m.push = [0.; 3]; }
    super::senses::ask(vm, if on { "motion on" } else { "motion off" });
}
/// `handle`: the number of a sensor. `us`: the time between two events. 0, or what is wrong
pub fn enable(vm: &mut Vm, n: usize, handle: i32, us: i32) -> i32 {
    let (now, i) = (vm.host.now(), handle as usize - (handle > 0) as usize);
    if handle < 1 || i >= ALL.len() || us < 0 { return -22; }
    let (every, once) = if ALL[i].once { (200 * MS, true) } else { (us.clamp(SPAN.0, SPAN.1) as u64 * 1000, false) };
    let moves = all(vm).moves();
    let Some(q) = queue(vm, n) else { return -22 };
    let was = q.on.iter().position(|o| o.i == i).map(|k| q.on.remove(k));
    q.on.push(On { i, at: if once && !moves { u64::MAX } else { was.filter(|w| !once && w.at <= now + every).map_or(now + every.min(20 * MS), |w| w.at) }, every, moved: 0 });
    wanted(vm);
    arm(vm, n);
    0
}
pub fn disable(vm: &mut Vm, n: usize, handle: i32) -> i32 {
    let Some(q) = queue(vm, n) else { return -22 };
    q.on.retain(|o| o.i as i32 + 1 != handle);
    q.flushed.retain(|i| *i as i32 + 1 != handle);
    wanted(vm);
    arm(vm, n);
    0
}
/// The next event of a queue that is due by now: which sensor, when, what it says. What it says is worked out for the moment that was asked for, not for the one when somebody comes for it.
pub fn take(vm: &mut Vm, n: usize) -> Option<(usize, u64, [f32; 16])> {
    held(vm);
    let now = vm.host.now();
    let m = all(vm);
    let moves = m.moves();
    loop {
        let q = m.queues.get_mut(n)?.as_mut()?;
        let k = (0..q.on.len()).filter(|k| q.on[*k].at <= now).min_by_key(|k| q.on[*k].at)?;
        let o = &mut q.on[k];
        if ALL[o.i].once {
            o.moved += o.every;
            o.at = if moves { now + o.every } else { u64::MAX };
            if !moves || o.moved < FAR { continue; }
            let i = q.on.remove(k).i;
            return Some((i, now + super::guests::slept(), m.says(i, now)));
        }
        if now - o.at > LATE { o.at += (now - o.at) / o.every * o.every; }
        let (i, at) = (o.i, o.at);
        o.at += o.every;
        return Some((i, at + super::guests::slept(), m.says(i, at)));
    }
}
pub fn due(vm: &mut Vm, n: usize) -> bool { let now = vm.host.now(); queue(vm, n).is_some_and(|q| next(q) <= now) }
pub fn rearm(vm: &mut Vm, n: usize) { wanted(vm); arm(vm, n); }

/// The timer of a queue of Java rings: one event, and the looper goes on to its messages before the next one.
pub fn fire(vm: &mut Vm, id: u32) -> NRes {
    let n = (id & !TIMER) as usize;
    let Some(q) = queue(vm, n) else { return Ok(0) };
    let (weak, floats) = (q.weak, q.floats);
    let done = if q.flushed.is_empty() { None } else { Some(q.flushed.remove(0)) };
    let e = if done.is_none() { take(vm, n) } else { None };
    rearm(vm, n);
    let w = vm.globals[weak as usize];
    let o = if w == 0 { 0 } else { vm.heap.r32(w, vm.heap.referent_off) };
    if o == 0 { close(vm, n); return Ok(0); }
    let c = vm.boot("Landroid/hardware/SystemSensorManager$BaseEventQueue;");
    let (name, sig) = if done.is_some() { ("dispatchFlushCompleteEvent", "(I)V") } else { ("dispatchSensorEvent", "(I[FIJ)V") };
    let m = vm.method(c, name, sig);
    let m = vm.select(vm.heap.class_of(o), m);
    if let Some(i) = done { return Err(Trap::call(m, &[o, i as u32 + 1])); }
    let Some((i, at, v)) = e else { return Ok(0) };
    let f = vm.globals[floats as usize];
    for (k, x) in v.iter().enumerate() { vm.heap.w32(f, 8 + k as u32 * 4, x.to_bits()); }
    Err(Trap::call(m, &[o, i as u32 + 1, f, 3, at as u32, (at >> 32) as u32]))
}

pub fn register(n: &mut Nats) {
    n.class("Ltinydroid/Sys;");
    n.n("still", |vm, a| { gone(vm, a.u(0)); Ok(0) });
    n.class("Landroid/hardware/SystemSensorManager;");
    for s in ["nativeClassInit", "nativeGetDynamicSensors", "nativeIsDataInjectionEnabled", "nativeCreateDirectChannel", "nativeConfigDirectChannel", "nativeDestroyDirectChannel"] { n.n(s, |_, _| Ok(0)); }
    n.n("nativeSetOperationParameter", |_, _| Ok(-1i32 as u32 as u64));
    n.n("nativeCreate", |_, _| Ok(1));
    n.n("nativeGetSensorAtIndex", |vm, a| {
        let (o, i) = (a.r(2), a.u(3) as usize);
        if i >= ALL.len() || !super::senses::there(vm) { return Ok(0); }
        let s = &ALL[i];
        for (f, t) in [("mName", s.name), ("mVendor", "Tinydroid"), ("mStringType", s.text), ("mRequiredPermission", "")] { let t = vm.str_new(t); vm.set_field(o, f, t as u64); }
        for (f, v) in [("mType", s.id), ("mVersion", 1), ("mHandle", i as i32 + 1), ("mMinDelay", s.min()), ("mMaxDelay", s.max()), ("mFlags", s.flags())] { vm.set_field(o, f, v as u32 as u64); }
        for (f, v) in [("mMaxRange", s.range), ("mResolution", s.step), ("mPower", s.power)] { vm.set_field(o, f, v.to_bits() as u64); }
        Ok(1)
    });
    n.class("Landroid/hardware/SystemSensorManager$BaseEventQueue;");
    n.n("nativeInitBaseEventQueue", |vm, a| { let l = vm.get_field(a.r(3), "mPtr") as u32; Ok(open(vm, l, a.r(2), false) as u64 + 1) });
    n.n("nativeDestroySensorEventQueue", |vm, a| { close(vm, a.j(0) as usize - 1); Ok(0) });
    n.n("nativeEnableSensor", |vm, a| Ok(enable(vm, a.j(0) as usize - 1, a.i(2), a.i(3)) as u32 as u64));
    n.n("nativeDisableSensor", |vm, a| Ok(disable(vm, a.j(0) as usize - 1, a.i(2)) as u32 as u64));
    // nothing is kept back, so whatever was to be told has been told
    n.n("nativeFlushSensor", |vm, a| {
        let n = a.j(0) as usize - 1;
        let Some(q) = queue(vm, n) else { return Ok(-22i32 as u32 as u64) };
        let once = q.on.iter().any(|o| ALL[o.i].once);
        for k in 0..q.on.len() { let i = q.on[k].i; if !ALL[i].once { q.flushed.push(i); } }
        arm(vm, n);
        Ok(if once { -22i32 as u32 as u64 } else { 0 })
    });
    n.n("nativeInjectSensorData", |_, _| Ok(-22i32 as u32 as u64));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(id: i32) -> usize { ALL.iter().position(|k| k.id == id).unwrap() }
    fn near(a: &[f32], b: &[f32]) { assert!(a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01), "{a:?} is not {b:?}"); }
    fn held(view: Q, turn: i32) -> Motion { let mut m = Motion { view, turn, ..Default::default() }; m.go(0, 0); m.end = 0; m }
    /// About the x axis (which points to the right) by so many degrees
    fn lean(d: f64) -> Q { exp([d.to_radians(), 0., 0.]) }
    #[test]
    fn down_is_down() {
        // flat on a table, upright, and upright with the screen turned: then the right edge of the device points up
        near(&held(lean(0.), 0).says(at(1), 0), &[0., 0., 9.80665]);
        near(&held(lean(90.), 0).says(at(1), 0), &[0., 9.80665, 0.]);
        near(&held(lean(90.), 1).says(at(1), 0), &[9.80665, 0., 0.]);
        near(&held(lean(90.), 3).says(at(9), 0), &[-9.80665, 0., 0.]);
        // the needle points north and down
        near(&held(lean(0.), 0).says(at(2), 0), &[0., 24., -42.]);
        near(&held(lean(90.), 0).says(at(2), 0), &[0., -42., -24.]);
        near(&held(lean(60.), 0).says(at(11), 0), &[0.5, 0., 0., 0.866]);
    }
    #[test]
    fn where_it_points() {
        // flat, its upper end to the east
        let m = held(exp([0., 0., -90f64.to_radians()]), 0);
        near(&m.says(at(3), 0), &[90., 0., 0.]);
        near(&held(lean(50.), 0).says(at(3), 0), &[0., -50., 0.]);
    }
    #[test]
    fn what_turns_adds_up() {
        // a quarter of a turn in a tenth of a second: the gyroscope, added up, says the same as the two ends
        let mut m = held(lean(0.), 0);
        m.view = lean(90.);
        m.go(1000 * MS, 100 * MS);
        let sum: f32 = (0..200).map(|i| m.says(at(4), 1000 * MS + i * MS)[0] / 1000.).sum();
        assert!((sum - std::f32::consts::FRAC_PI_2).abs() < 0.01, "{sum}");
        near(&m.says(at(9), 1050 * MS), &[0., 6.934, 6.934]);
        near(&m.says(at(4), 1200 * MS), &[0., 0., 0.]);
    }
    #[test]
    fn shaken() {
        let mut m = held(lean(70.), 0);
        m.shaken = Some(0);
        let hard = (0..200).filter(|i| { let v = m.says(at(1), i * 5 * MS); v[0] * v[0] + v[1] * v[1] + v[2] * v[2] > 13. * 13. }).count();
        assert!(hard > 160, "{hard}");
        // turned with the picture, the same movement goes along another axis of the device
        m.turn = 1;
        assert!(m.says(at(10), 50 * MS)[1].abs() > 30.);
    }
}
