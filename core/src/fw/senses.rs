//! Camera, microphone and whatever else the device learns from outside. It has none of them itself: the host lends those of the computer (`Host::sense`), and what
//! they bring comes in through `Machine::saw`, `heard` and `sensed`. java/tinydroid/Senses.java hands it on to the services.
//!
//! What is asked of the host is a line, and what it has to say is one as well. The first word says what it is about:
//!   eye <number> <width> <height> <pictures a second> <turn>   a camera is to look: 0 the one at the back, 1 the one in front. Whoever turns such a picture clockwise by `turn` degrees sees it
//!                                                      upright. "eye off": no longer. The answer: "eye ok <number>", "eye no <why>"
//!   ear on, ear off                                    the microphone: "ear ok", "ear no <why>"
//!   motion on, motion off                              how the device is held and moved: motion.rs
//!   place on <1: as exactly as it can, 0: not>, place off   where the device is: "place at <latitude> <longitude> <accuracy> <altitude> <speed> <bearing> <when>" again and again (metres, degrees and ms since 1970,
//!                                                      - for what is not known), "place no <why>"
//!   buzz <from> <ms> <ms> .., buzz off                 it is to vibrate for so long, then to be still for so long, and so on; then again from the one with this number on, -1: no
//!   bt ..., gatt ...                                   Bluetooth: java/tinydroid/Blue.java
//!   note post <JSON>, note gone <name>, note all <name>.., note state   a notification for the desktop, one that is not there any more, and all that there are: java/tinydroid/Notes.java. Only Tinydroid.app has something to do
//!                                                      with them. It says "desk yes" when it begins to show a device or the next app, "desk <how macOS takes them>" after "note state", and "note tap <name>", "note drop <name>" and "note do <name> <button> <text>"
//! and others for others.
use crate::video::{Frame, Shot};
use crate::vm::*;
use std::collections::VecDeque;
use std::rc::Rc;

pub const RATE: u64 = 48000;
/// So many samples stay for those who have not come for them yet: two seconds.
const KEPT: usize = 2 * RATE as usize;
#[derive(Default)]
pub struct Senses {
    /// the newest picture, how many there were, and when it came
    seen: Option<Rc<Shot>>, count: u64, at: u64,
    /// samples of one channel, and how many there were before the first of them
    ear: VecDeque<i16>, gone: u64, /* who listens */ ears: u32,
    /// the last line about each thing
    said: Vec<(String, String)>,
    pub motion: super::motion::Motion,
}
impl Senses {
    /// Is the camera or the microphone in use?
    pub fn wanted(&self) -> bool { self.ears > 0 || self.seen.is_some() }
}
/// Is there somebody who has a camera and so on to lend?
pub fn there(vm: &mut Vm) -> bool { vm.host.sense("") }
pub fn ask(vm: &mut Vm, line: &str) -> bool {
    let k = line.split(' ').next().unwrap_or("");
    // what was said about it before holds no longer
    vm.ext.fw.senses.said.retain(|x| x.0 != k);
    if line == "eye off" { vm.ext.fw.senses.seen = None; }
    vm.host.sense(line)
}
/// Somebody begins to listen: from which sample on. The microphone is on as long as anybody does.
pub fn listen(vm: &mut Vm) -> u64 {
    vm.ext.fw.senses.ears += 1;
    if vm.ext.fw.senses.ears == 1 { let s = &mut vm.ext.fw.senses; s.gone += s.ear.len() as u64; s.ear.clear(); ask(vm, "ear on"); }
    heard(vm)
}
pub fn leave(vm: &mut Vm) { let s = &mut vm.ext.fw.senses; s.ears = s.ears.saturating_sub(1); if s.ears == 0 { s.ear = VecDeque::new(); ask(vm, "ear off"); } }
/// How many samples there were so far
pub fn heard(vm: &Vm) -> u64 { let s = &vm.ext.fw.senses; s.gone + s.ear.len() as u64 }
/// Samples from number `from` on, as many as there are up to `n`, and the number of the first of them: what is too old is not there any more.
pub fn samples(vm: &Vm, from: u64, n: usize) -> (u64, Vec<i16>) {
    let s = &vm.ext.fw.senses;
    let from = from.max(s.gone);
    (from, s.ear.iter().skip((from - s.gone) as usize).take(n).copied().collect())
}
/// The last line about something, without its first word
pub fn said(vm: &Vm, what: &str) -> Option<String> { vm.ext.fw.senses.said.iter().find(|x| x.0 == what).map(|x| x.1.clone()) }

/// 48 kHz, one channel
pub fn hear(vm: &mut Vm, pcm: &[i16]) {
    let s = &mut vm.ext.fw.senses;
    if s.ears == 0 { return; }
    s.ear.extend(pcm);
    let k = s.ear.len().saturating_sub(KEPT);
    s.ear.drain(..k);
    s.gone += k as u64;
}
/// A picture: brightness, then V, then U, each of them for four pixels. BT.601 with all 256 steps, as cameras of phones have it. Width and height are even.
pub fn see(vm: &mut Vm, w: usize, h: usize, d: &[u8]) {
    if w == 0 || h == 0 || (w | h) & 1 != 0 || w.max(h) > 8192 || d.len() < w * h * 3 / 2 { return; }
    let f = Frame::empty(w, w, h);
    f.fill(&d[..w * h * 3 / 2]);
    let (s, now) = (f.shot().part([0, 0, w, h], true, false), vm.host.now());
    let x = &mut vm.ext.fw.senses;
    (x.seen, x.at) = (Some(s), now);
    x.count += 1;
}
pub fn say(vm: &mut Vm, line: &str) {
    let (k, v) = line.split_once(' ').unwrap_or((line, ""));
    let s = &mut vm.ext.fw.senses.said;
    match s.iter_mut().find(|x| x.0 == k) { Some(x) => x.1 = v.into(), None => s.push((k.into(), v.into())) }
}

pub fn register(n: &mut Nats) {
    n.class("Ltinydroid/Senses;");
    n.n("there", |vm, _| Ok(there(vm) as u64));
    n.n("ask", |vm, a| { let s = vm.str_get(a.r(0)); Ok(ask(vm, &s) as u64) });
    n.n("last", |vm, a| { let k = vm.str_get(a.r(0)); Ok(said(vm, &k).map_or(0, |s| vm.str_new(&s) as u64)) });
    // a picture that is newer than number `after`: a handle as in tinydroid.Codec, 0 if none came in so many ms. {number, when} go into the array
    n.n("look", |vm, a| {
        let (after, now) = (a.j(0) as u64, vm.host.now());
        let s = &vm.ext.fw.senses;
        if s.count > after { if let Some(f) = s.seen.clone() {
            let (c, at) = (s.count, s.at);
            for (i, v) in [c, at].into_iter().enumerate() { vm.heap.w32(a.r(3), 8 + i as u32 * 8, v as u32); vm.heap.w32(a.r(3), 12 + i as u32 * 8, (v >> 32) as u32); }
            vm.t().wake_at = u64::MAX;
            return Ok(crate::handle(f));
        } }
        let th = vm.t();
        // (ms since the device began, for whoever comes back here)
        if th.nstate == 0 { th.nstate = 1; th.saved = (now / 1_000_000) as u32; }
        if (now / 1_000_000) as u32 - th.saved >= a.u(2) { th.wake_at = u64::MAX; return Ok(0); }
        th.wake_at = now + 3_000_000;
        Err(Trap::Block(Wait::Sleep))
    });
    // Bluetooth. A browser releases only services of a device that were named before: those of an app mostly stand in its code
    n.class("Ltinydroid/Blue;");
    n.n("named", |vm, _| {
        let mut l: Vec<String> = vec![];
        for (k, d) in vm.dexes.iter().enumerate() { if vm.boot_dexes.contains(&(k as u32)) { continue; } for i in 0..d.n_strings {
            let (s, n) = d.string(i);
            if n == 36 && s.len() == 36 && s.iter().enumerate().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { *c == b'-' } else { c.is_ascii_hexdigit() }) { l.push(String::from_utf8_lossy(s).to_lowercase()); }
        } }
        l.sort(); l.dedup();
        Ok(vm.str_new(&l.join(",")) as u64)
    });
    n.class("Landroid/bluetooth/BluetoothGatt;");
    n.n("getService(Ljava/util/UUID;)Landroid/bluetooth/BluetoothGattService;", |vm, a| super::codec::ours(vm, a, "Ltinydroid/Blue;"));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_picture_keeps_its_planes() {
        // V is before U, and both are half as wide and high
        let d: Vec<u8> = (0..4 * 2).map(|i| i as u8).chain([100, 101, 200, 201]).collect();
        let f = Frame::empty(4, 4, 2);
        f.fill(&d);
        let ((u, _), (v, _)) = (f.plane(1), f.plane(2));
        assert_eq!((&f.px[..8], &f.px[v..v + 2], &f.px[u..u + 2]), (&d[..8], &d[8..10], &d[10..]));
    }
}
