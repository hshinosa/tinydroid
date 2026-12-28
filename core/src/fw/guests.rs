//! More than one package in this process. The app that somebody has opened is alone on the screen, but it may talk to a service or a provider of another one, and that one then lives beside it as a guest
//! (java/tinydroid/Guest.java). On a phone the two are processes. What tells them apart here is whose code runs: the class loader of the nearest frame that has one. With that
//! `Process.myUid`, `Binder.getCallingUid` and the services of the system know who is asking, and a call from an object of one package to an object of the other is
//! treated like a message between processes (Far.java). As long as there is no guest, none of this looks at anything.
use super::*;
use crate::natives::lang::loader_id;
const MS: u64 = 1_000_000;

/// The app that runs has this number, guests those after it.
pub const APP: u32 = 10085;
pub const PID: u32 = 4321;
#[derive(Default)]
pub struct Guests {
    /// name, number, class loader
    all: Vec<(String, u32, u32)>,
    /// whose code comes from this class loader, as far as somebody has asked
    of: Vec<(u32, u32)>,
    /// calls from one package to another that are on their way: thread, who called (somebody else after clearCallingIdentity), who is called
    far: Vec<(u32, u32, u32)>,
    /// a guest that has a page here and is not an app under development (robot.rs)
    pub closed: String,
    /// names of the providers of the app
    ours: Vec<String>,
    /// those that have been ended: their code goes no further, wherever it is
    ended: Vec<u32>,
    /// A guest that works in the background, and when it has to be done with that (Later.java)
    limit: Option<(u32, u64)>,
    /// when somebody last touched the screen or a key
    pub hand: u64,
    /// by how many ms the clock on the wall is ahead of the one that only goes while the computer is awake
    apart: Option<i64>,
}
/// Whose class loader is it? One that a package has made itself has that of the package above it.
fn owner(vm: &mut Vm, l: u32) -> u32 {
    if let Some(x) = vm.ext.fw.guests.of.iter().find(|x| x.0 == l) { return x.1; }
    let mut o = vm.loaders[l as usize].obj;
    let mut who = vm.ext.uid();
    for _ in 0..16 {
        if o == 0 { break; }
        let k = loader_id(vm, o);
        if k == 0 { break; }
        if let Some(g) = vm.ext.fw.guests.all.iter().find(|g| g.2 == k) { who = g.1; break; }
        o = vm.get_field(o, "parent") as Ref;
    }
    vm.ext.fw.guests.of.push((l, who));
    who
}
/// The package that does what is being done now. Code of the framework and of our services works for whoever called it, and what comes from nobody is for the app.
pub fn who(vm: &mut Vm) -> u32 { let id = vm.t().id; at_work(vm, id) }
/// The same about any thread
fn at_work(vm: &mut Vm, id: u32) -> u32 {
    if vm.ext.fw.guests.all.is_empty() && vm.ext.fw.guests.far.is_empty() { return vm.ext.uid(); }
    let far = vm.boot("Ltinydroid/Far;");
    let mut fp = vm.thread(id).fp;
    loop {
        let t = vm.thread(id);
        let fl = *t.w(fp + F_FLAGS) & FK_MASK;
        if fl == FK_BASE { return vm.ext.uid(); }
        let (m, prev) = (*t.w(fp + F_METHOD), *t.w(fp + F_PREV));
        if m != NONE {
            let c = vm.mth(m).class;
            // here a call from outside has come in: what is above it works for the one who was called
            if c == far { if let Some(x) = vm.ext.fw.guests.far.iter().rev().find(|x| x.0 == id) { return x.2; } }
            let l = vm.cls(c).loader();
            if l != 0 { return owner(vm, l); }
        }
        fp -= prev;
    }
}
/// The name of the package that is asking
pub fn name(vm: &mut Vm) -> String {
    let u = who(vm);
    vm.ext.fw.guests.all.iter().find(|g| g.1 == u).map_or_else(|| vm.ext.fw.pkg.clone(), |g| g.0.clone())
}
/// Is there a guest of this number?
pub fn is(vm: &Vm, uid: u32) -> bool { vm.ext.fw.guests.all.iter().any(|g| g.1 == uid) }
/// The number of the process that a package would have
pub fn pid(uid: u32) -> u32 { if uid > APP { PID + uid - APP } else { PID } }
/// Who has sent the message that this thread is dealing with; without one it is the thread itself.
pub fn caller(vm: &mut Vm) -> u32 {
    let t = vm.t().id;
    if let Some(x) = vm.ext.fw.guests.far.iter().rev().find(|x| x.0 == t) { return x.1; }
    who(vm)
}
/// Does this object belong to another package than the one that is asking, and to which? What the system has made is near to everybody.
fn far(vm: &mut Vm, o: Ref) -> Option<(u32, u32)> {
    if vm.ext.fw.guests.all.is_empty() { return None; }
    let of = vm.get_field(o, "mObject") as u32;
    let k = vm.cls(vm.heap.class_of(o));
    if k.flags & CF_AUTOSTUB != 0 || k.loader() == 0 && k.desc().starts_with(b"Ltinydroid/") { return None; }
    let of = if of < APP { vm.ext.uid() } else { of };
    let me = who(vm);
    (me != of).then_some((me, of))
}

// ---- the end of a guest ----
/// Nothing of it goes on. There is no process that one could end, so its threads fall one by one: when they are about to do the next thing in its own code (never in the middle of the framework, whose
/// objects belong to everybody), and those that only wait are woken for that. The main thread falls as well if it is with the guest, and then goes on with others (Boot.main).
pub fn end(vm: &mut Vm, uid: u32) {
    if uid == vm.ext.uid() || vm.ext.fw.guests.ended.contains(&uid) { return; }
    vm.ext.fw.guests.ended.push(uid);
    vm.falling = true;
    for id in vm.threads.iter().flatten().filter(|t| !t.dead && t.on == 0).map(|t| t.id).collect::<Vec<_>>() {
        if at_work(vm, id) == uid { let t = vm.thread(id); crate::natives::lang::interrupt(vm, t); }
    }
}
/// For the interpreter, as soon as one was ended: is this thread about to go on in code of such a one?
pub fn falls(vm: &mut Vm, t: &Thread) -> bool {
    let l = { let m = vm.mth(*t.w(t.fp + F_METHOD)).class; vm.cls(m).loader() };
    if l == 0 { return false; }
    let u = owner(vm, l);
    vm.ext.fw.guests.ended.contains(&u)
}
/// So many ns a computer has slept since this process began, as far as we saw it. `uptimeMillis` and with it every message that is to come later knows nothing of them, as on a phone; `elapsedRealtime` counts them.
pub static SLEPT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub fn slept() -> u64 { SLEPT.load(std::sync::atomic::Ordering::Relaxed) }
/// The clock on the wall and ours go at the same pace. If the first one is suddenly ahead, the computer has slept, or somebody has set it; what waits for a time of day has to look again (Later.java), for
/// our timers would come too late by just that. Small steps are those of a clock that is kept right.
fn woke(vm: &mut Vm, now: u64) {
    let d = vm.host.wall_ms() - (now / MS) as i64;
    let by = d - *vm.ext.fw.guests.apart.get_or_insert(d);
    if by.abs() < 2000 { return; }
    vm.ext.fw.guests.apart = Some(d);
    if by > 0 { SLEPT.fetch_add(by as u64 * MS, std::sync::atomic::Ordering::Relaxed); }
    vm.log(4, "tinydroid", &format!("the clock has jumped by {by} ms"));
    crate::machine::tell(vm, "Ltinydroid/Later;", "slept(Ljava/lang/String;)V", &by.to_string());
}
/// Called before each step of the machine; returns when to look again. A guest that works in the background has had its time: a phone would end its process.
pub fn tick(vm: &mut Vm, now: u64) -> u64 {
    woke(vm, now);
    let Some((uid, at)) = vm.ext.fw.guests.limit else { return u64::MAX };
    if now < at { return at - now; }
    // the one main thread there is may be busy with others: that is not the fault of this one
    let m = vm.main_tid;
    if vm.thread(m).wait == Wait::None && at_work(vm, m) != uid { vm.ext.fw.guests.limit = Some((uid, now + 1000 * MS)); return 1000 * MS; }
    vm.ext.fw.guests.limit = None;
    let who = vm.ext.fw.guests.all.iter().find(|g| g.1 == uid).map_or(String::new(), |g| g.0.clone());
    vm.log(6, "ActivityManager", &format!("ANR in {who}: it had something to do in the background and did not come to an end"));
    end(vm, uid);
    crate::machine::tell(vm, "Ltinydroid/Guest;", "late(Ljava/lang/String;)V", &uid.to_string());
    0
}

pub fn register(n: &mut Nats) {
    n.class("Ltinydroid/Sys;");
    n.n("end", |vm, a| { end(vm, a.u(0)); Ok(0) });
    n.n("limit", |vm, a| { let t = vm.host.now(); vm.ext.fw.guests.limit = (a.i(1) > 0).then(|| (a.u(0), t + a.i(1) as u64 * MS)); Ok(0) });
    n.n("idle", |vm, _| Ok(vm.host.now().saturating_sub(vm.ext.fw.guests.hand) / MS));
    n.n("who", |vm, _| Ok(who(vm) as u64));
    n.n("guest", |vm, a| { let (n, l) = (vm.str_get(a.r(0)), loader_id(vm, a.r(2))); let g = &mut vm.ext.fw.guests; g.all.retain(|x| x.0 != n); g.all.push((n, a.u(1), l)); g.of.clear(); Ok(0) });
    n.n("far", |vm, a| { let t = vm.t().id; vm.ext.fw.guests.far.push((t, a.u(0), a.u(1))); Ok(0) });
    n.n("near", |vm, _| { let t = vm.t().id; let f = &mut vm.ext.fw.guests.far; if let Some(k) = f.iter().rposition(|x| x.0 == t) { f.remove(k); } Ok(0) });

    n.n("ours", |vm, a| { vm.ext.fw.guests.ours = vm.str_get(a.r(0)).split(';').filter(|s| !s.is_empty()).map(Into::into).collect(); Ok(0) });
    // packages that have pages here, and their files
    n.n("pages", |vm, a| {
        let l = vm.str_get(a.r(0));
        let mut c = String::new();
        for w in l.split('\n') { if let Some((p, f)) = w.split_once(' ') { if !crate::robot::may(vm, p, f) { c = p.into(); break; } } }
        vm.ext.fw.guests.closed = c;
        Ok(0)
    });
    n.n("whose", |vm, a| {
        let b = vm.get_field(a.r(0), "backtrace") as Ref;
        if b == 0 { return Ok(0); }
        for i in 0..vm.heap.len(b) / 2 { let m = vm.heap.r32(b, 8 + i * 8); let l = vm.cls(vm.mth(m).class).loader(); if l != 0 { return Ok(owner(vm, l) as u64); } }
        Ok(0)
    });

    // whose fault was it, if nobody has caught it?
    n.class("Ljava/lang/Thread;");
    n.hook("dispatchUncaughtException", |vm, a| {
        if vm.ext.fw.guests.all.is_empty() || a.r(1) == 0 { return Ok(0); }
        let c = vm.boot("Ltinydroid/Guest;");
        let m = vm.method(c, "falls", "(Ljava/lang/Thread;Ljava/lang/Throwable;)V");
        Err(Trap::call(m, &[a.r(0), a.r(1)]))
    });

    // the last word about what goes wrong is that of the app
    n.hook("setDefaultUncaughtExceptionHandler", |vm, _| own(vm, "last", "()V"));

    n.class("Landroid/os/Binder;");
    n.n("getCallingPid", |vm, _| { let u = caller(vm); Ok(pid(u) as u64) });
    n.n("getCallingUid", |vm, _| { let t = vm.t().id; Ok(match vm.ext.fw.callers.iter().find(|x| x.0 == t) { Some(x) => x.1 as u32, None => caller(vm) } as u64) });
    // the message is forgotten for a while: what is asked now is asked by the one who got it
    n.n("clearCallingIdentity", |vm, _| {
        let t = vm.t().id;
        Ok(match vm.ext.fw.guests.far.iter_mut().rev().find(|x| x.0 == t) { Some(x) => { let was = x.1; x.1 = x.2; 1 << 40 | was as u64 } None => 0 })
    });
    n.n("restoreCallingIdentity", |vm, a| { let t = vm.t().id; if a.j(0) >> 40 == 1 { if let Some(x) = vm.ext.fw.guests.far.iter_mut().rev().find(|x| x.0 == t) { x.1 = a.j(0) as u32; } } Ok(0) });
    n.n("isHandlingTransaction", |vm, _| { let t = vm.t().id; Ok(vm.ext.fw.guests.far.iter().any(|x| x.0 == t) as u64) });
    // every object remembers who has made it
    n.n("getNativeBBinderHolder", |vm, _| Ok(who(vm) as u64));
    n.hook("transact", |vm, a| {
        let Some((me, of)) = far(vm, a.r(0)) else { return Ok(0) };
        let c = vm.boot("Ltinydroid/Far;");
        let t = vm.t();
        vm.ensure_init(t, c)?;
        let m = vm.method(c, "transact", "(Landroid/os/Binder;ILandroid/os/Parcel;Landroid/os/Parcel;III)Z");
        Err(Trap::call(m, &[a.r(0), a.u(1), a.r(2), a.r(3), a.u(4), me, of]))
    });
    // nobody gets hold of an object of another process: he has to send messages to it
    n.hook("queryLocalInterface", |vm, a| {
        if far(vm, a.r(0)).is_none() { return Ok(0); }
        let c = vm.boot("Ltinydroid/Far;");
        let m = vm.method(c, "none", "(Landroid/os/Binder;)Landroid/os/IInterface;");
        Err(Trap::call(m, &[a.r(0)]))
    });
    n.hook("linkToDeath", |vm, a| death(vm, a, "wake", "(ILandroid/os/IBinder$DeathRecipient;)V"));
    n.hook("unlinkToDeath", |vm, a| death(vm, a, "sleep", "(ILandroid/os/IBinder$DeathRecipient;)Z"));

    // what the framework keeps once for a process belongs to the app; a guest gets its own
    n.class("Landroid/app/ActivityThread;");
    n.hook("currentApplication", |vm, _| own(vm, "app", "()Landroid/app/Application;"));
    n.hook("currentPackageName", |vm, _| own(vm, "name", "()Ljava/lang/String;"));
    n.hook("currentProcessName", |vm, _| own(vm, "name", "()Ljava/lang/String;"));
    for m in ["acquireProvider", "acquireExistingProvider"] {
        n.hook(m, |vm, a| {
            if vm.ext.fw.guests.ours.is_empty() || a.r(2) == 0 || who(vm) == vm.ext.uid() { return Ok(0); }
            let s = vm.str_get(a.r(2));
            if !vm.ext.fw.guests.ours.contains(&s) { return Ok(0); }
            let c = vm.boot("Ltinydroid/Guest;");
            let m = vm.method(c, "ours", "(Ljava/lang/String;)Landroid/content/IContentProvider;");
            Err(Trap::call(m, &[a.r(2)]))
        });
    }
    // code of a guest that the app loads itself, to run it in its own name
    n.hook("getPackageInfo(Ljava/lang/String;Landroid/content/res/CompatibilityInfo;II)Landroid/app/LoadedApk;", |vm, a| {
        if a.u(3) & 1 == 0 || vm.ext.fw.guests.all.is_empty() || a.r(1) == 0 { return Ok(0); }
        let n = vm.str_get(a.r(1));
        let Some(u) = vm.ext.fw.guests.all.iter().find(|g| g.0 == n).map(|g| g.1) else { return Ok(0) };
        if who(vm) == u { return Ok(0); }
        let c = vm.boot("Ltinydroid/Guest;");
        let m = vm.method(c, "code", "(Ljava/lang/String;)Landroid/app/LoadedApk;");
        Err(Trap::call(m, &[a.r(1)]))
    });
}
fn own(vm: &mut Vm, name: &str, sig: &str) -> NRes {
    if vm.ext.fw.guests.all.is_empty() || who(vm) == vm.ext.uid() { return Ok(0); }
    let c = vm.boot("Ltinydroid/Guest;");
    let m = vm.method(c, name, sig);
    Err(Trap::call(m, &[]))
}
fn death(vm: &mut Vm, a: A, name: &str, sig: &str) -> NRes {
    let Some((_, of)) = far(vm, a.r(0)) else { return Ok(0) };
    let c = vm.boot("Ltinydroid/Guest;");
    let m = vm.method(c, name, sig);
    Err(Trap::call(m, &[of, a.r(1)]))
}
