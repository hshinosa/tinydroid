//! The way of a debugger into an app: which processes there are, and the wire to one of them. There is one app at a time, and it says itself whether it may be debugged
//! (android:debuggable): a released one is on no list and answers nobody, and as soon as a page of a released one lies among those of an app under development it is over, too.
use super::*;
use crate::debug::Session;

fn list(cx: &Cx) -> String { if crate::robot::debuggee(cx.vm()) { format!("{}\n", crate::fw::guests::PID) } else { String::new() } }
/// `adb jdwp`
pub async fn jdwp(cx: Cx, tx: Rc<Pipe>) { let l = list(&cx); tx.write(&cx, l.as_bytes()).await; }
/// `adb track-jdwp`: the list, and again whenever it is another one. Whoever asks stays when the device goes on to the next app in another process (`next`).
pub async fn track(cx: Cx, next: bool, rx: Rc<Pipe>, tx: Rc<Pipe>) {
    let mut last = if next { Some(String::new()) } else { None };
    *cx.0.follow.borrow_mut() = Some(vec![TRACK.into()]);
    loop {
        let l = if cx.leaving() { String::new() } else { list(&cx) };
        if last.as_ref() != Some(&l) { if !tx.write(&cx, format!("{:04x}{l}", l.len()).as_bytes()).await { return; } last = Some(l); }
        if cx.leaving() { std::future::pending::<()>().await; }
        rx.q.borrow_mut().clear();
        let was = &last;
        if cx.until(|| if rx.shut.get() { Some(false) } else if cx.leaving() || was.as_ref() != Some(&list(&cx)) { Some(true) } else { None }).await { continue; }
        return;
    }
}
pub const TRACK: &str = "track-jdwp";
/// The wire is cut when nobody looks after it any more, whoever has ended it: the app must not stay halted.
struct Held(Rc<Cell<bool>>);
impl Drop for Held { fn drop(&mut self) { self.0.set(true); } }
/// `jdwp:PID`. None: there is no such process, or none that may be debugged, or somebody has it already.
pub fn open(cx: &Cx, pid: &str, rx: Rc<Pipe>, tx: Rc<Pipe>) -> Option<Job> {
    if pid.parse() != Ok(crate::fw::guests::PID) || !crate::robot::debuggee(cx.vm()) { cx.vm().log(5, "adbd", &format!("jdwp:{pid}: no app under development there")); return None; }
    let mut s = Session::new(cx.vm())?;
    let end = Rc::new(Cell::new(false));
    cx.vm().ext.adb.as_mut()?.wires.push(end.clone());
    let (cx, held) = (cx.clone(), Held(end));
    Some(Box::pin(async move {
        let _held = held;
        const HELLO: &[u8] = b"JDWP-Handshake";
        if rx.exact(&cx, HELLO.len()).await.as_deref() != Some(HELLO) { return; }
        tx.write(&cx, HELLO).await;
        let mut on = true;
        while on {
            cx.until(|| { let end = cx.leaving(); if s.look(cx.vm(), end) || end || rx.shut.get() || !rx.q.borrow().is_empty() || !crate::robot::debuggee(cx.vm()) { Some(()) } else { None } }).await;
            if !crate::robot::debuggee(cx.vm()) { return; }
            let d: Vec<u8> = rx.q.borrow_mut().drain(..).collect();
            on = s.feed(cx.vm(), &d) && !(d.is_empty() && rx.shut.get()) && !cx.leaving();
            // (a thread may go on, though all of them slept when the device was asked last)
            cx.moved();
            let o = cx.vm().dbg.out.as_mut().map(std::mem::take).unwrap_or_default();
            if !o.is_empty() && !tx.write(&cx, &o).await { return; }
        }
    }))
}
/// Wires that nobody looks after any more
pub fn cut(vm: &mut Vm) {
    let Some(a) = &mut vm.ext.adb else { return };
    if !a.wires.iter().any(|w| w.get()) { return; }
    a.wires.retain(|w| !w.get());
    Session::end(vm);
}
