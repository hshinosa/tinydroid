//! Pictures of the graphics card go into the window of Tinydroid.app without being fetched. The device draws into pieces of memory that belong to the card and that other programs may look at
//! (IOSurface); the process of the window lays them behind its page, which is clear there. The right to look at one is a Mach port, and that only a Mach message can carry: the window has a name
//! for its end, as macOS no longer lets everybody look up surfaces by their number. A pair of sockets, which the device has from its start, says for each picture in sixteen bytes which surface
//! it is. (Both are in TINYDROID_GLASS, "socket:name", and last when the device starts itself again.) One byte comes back if the window cannot use them, and then pictures go through the page
//! as without this.
//! The page is over it, so what it asks its user stays to be seen, and it goes on to hear the mouse.
use super::objc::*;
use std::ffi::{c_char, CStr, CString};
use std::cell::Cell;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed};
use std::sync::OnceLock;

const SURF: &CStr = c"/System/Library/Frameworks/IOSurface.framework/IOSurface";
const CORE: &CStr = c"/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation";
const DRAW: &CStr = c"/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics";
/// Functions of the system by their names; None if one of them is missing
macro_rules! calls { ($name:ident: $($f:ident = $lib:ident $n:literal ($($t:ty),*) $(-> $r:ty)?;)*) => {
    #[derive(Clone, Copy)] struct $name { $($f: unsafe extern "C" fn($($t),*) $(-> $r)?),* }
    impl $name { fn get() -> Option<$name> { static G: OnceLock<Option<$name>> = OnceLock::new(); *G.get_or_init(|| unsafe { Some($name { $($f: { let p = far($lib, $n); if p == 0 { eprintln!("glass: macOS has no {:?}", $n); return None; } std::mem::transmute::<usize, unsafe extern "C" fn($($t),*) $(-> $r)?>(p) }),* }) }) } }
} }
calls! { Sys:
    make = SURF c"IOSurfaceCreate" (Id) -> Id; id = SURF c"IOSurfaceGetID" (Id) -> u32; port = SURF c"IOSurfaceCreateMachPort" (Id) -> u32; from = SURF c"IOSurfaceLookupFromMachPort" (u32) -> Id; used = SURF c"IOSurfaceIsInUse" (Id) -> u8; set = SURF c"IOSurfaceSetValue" (Id, Id, Id);
    lock = SURF c"IOSurfaceLock" (Id, u32, *mut u32) -> i32; open = SURF c"IOSurfaceUnlock" (Id, u32, *mut u32) -> i32; at = SURF c"IOSurfaceGetBaseAddress" (Id) -> *const u8; row = SURF c"IOSurfaceGetBytesPerRow" (Id) -> usize; wide = SURF c"IOSurfaceGetWidth" (Id) -> usize; high = SURF c"IOSurfaceGetHeight" (Id) -> usize;
    text = CORE c"CFStringCreateWithCString" (Id, *const std::ffi::c_char, u32) -> Id; number = CORE c"CFNumberCreate" (Id, isize, *const i32) -> Id; dict = CORE c"CFDictionaryCreateMutable" (Id, isize, usize, usize) -> Id; put = CORE c"CFDictionarySetValue" (Id, Id, Id); drop = CORE c"CFRelease" (Id);
    space = DRAW c"CGColorSpaceCreateWithName" (Id) -> Id; plist = DRAW c"CGColorSpaceCopyPropertyList" (Id) -> Id;
}

// ---- a surface from one process to the other ----
extern "C" {
    static bootstrap_port: u32;
    static mach_task_self_: u32;
    fn bootstrap_check_in(at: u32, name: *const c_char, port: *mut u32) -> i32;
    fn bootstrap_look_up(at: u32, name: *const c_char, port: *mut u32) -> i32;
    fn bootstrap_strerror(e: i32) -> *const c_char;
    fn mach_error_string(e: i32) -> *const c_char;
    fn mach_msg(m: *mut u32, how: i32, send: u32, room: u32, port: u32, ms: u32, tell: u32) -> i32;
    fn mach_port_deallocate(task: u32, port: u32) -> i32;
}
unsafe fn why(p: *const c_char, e: i32) -> String { format!("{} ({e:#x})", if p.is_null() { "?".into() } else { CStr::from_ptr(p).to_string_lossy() }) }
/// mach_msg_header_t with the number of the surface, and one mach_msg_port_descriptor_t: ten words
fn letter(to: u32, id: u32, port: u32) -> [u32; 10] { /* the right to write is copied, the one that goes away is given up */ [0x8000_0000 | 19, 40, to, 0, 0, id, 1, port, 0, 17 << 16] }
unsafe fn send(to: u32, s: Id, id: u32) -> Result<(), String> {
    let p = Sys::get().map_or(0, |c| (c.port)(s));
    if p == 0 { return Err("no port for the surface".into()); }
    let mut m = letter(to, id, p);
    // (at most a second: so many go at once that the window has to be stuck)
    let e = mach_msg(m.as_mut_ptr(), 1 | 0x10, 40, 0, 0, 1000, 0);
    if e != 0 { mach_port_deallocate(mach_task_self_, p); return Err(format!("no way to the window: {}", why(mach_error_string(e), e))); }
    Ok(())
}
unsafe fn take(at: u32) -> Result<(u32, Id), String> {
    // (what the system adds behind it needs room, too)
    let mut m = [0u32; 64];
    let e = mach_msg(m.as_mut_ptr(), 2 | 0x100, 0, 256, at, 1000, 0);
    if e != 0 { return Err(format!("no surface came: {}", why(mach_error_string(e), e))); }
    if m[0] >> 31 == 0 || m[6] != 1 || m[9] >> 24 != 0 { return Err("that was no surface".into()); }
    let s = Sys::get().map_or(NIL, |c| (c.from)(m[7]));
    mach_port_deallocate(mach_task_self_, m[7]);
    if s.is_null() { Err(format!("nothing is behind the port of surface {}", m[5])) } else { Ok((m[5], s)) }
}

/// A name for this process that nobody guesses, and the port behind it
fn named() -> Result<(String, u32), String> {
    let name = format!("id.tinydroid.glass.{}.{:x}", std::process::id(), std::hash::BuildHasher::hash_one(&std::collections::hash_map::RandomState::new(), 0));
    let mut port = 0;
    match unsafe { bootstrap_check_in(bootstrap_port, CString::new(&name[..]).unwrap().as_ptr(), &mut port) } { 0 => Ok((name, port)), e => Err(format!("no name for the window: {}", unsafe { why(bootstrap_strerror(e), e) })) }
}
fn find(name: &str) -> Result<u32, String> { let mut p = 0; match unsafe { bootstrap_look_up(bootstrap_port, CString::new(name).map_err(|e| e.to_string())?.as_ptr(), &mut p) } { 0 => Ok(p), e => Err(format!("nobody is called {name}: {}", unsafe { why(bootstrap_strerror(e), e) })) } }
/// `--gl check`: does a surface get through such a port? (Here both ends are in one process.)
pub fn through() -> Result<(), String> {
    let (n, at) = named()?;
    let p = Pane::new(64, 32).ok_or("no surface")?;
    unsafe { send(find(&n)?, p.s, p.id)?; let (id, s) = take(at)?; let c = Sys::get().unwrap(); let got = (id, (c.id)(s), (c.wide)(s), (c.high)(s)); (c.drop)(s); if got == (p.id, p.id, 64, 32) { Ok(()) } else { Err(format!("another one came: {got:?} for {}", p.id)) } }
}

// ---- the device ----
/// The way to the window; None: there is no such window, or it could do nothing with it
static LINE: OnceLock<Option<UnixStream>> = OnceLock::new();
static SHUT: AtomicBool = AtomicBool::new(false);
/// What the window shows: 0 nobody knows, 1 our pictures, 2 the page. And whether the last picture went through the page
static SHOWS: AtomicU8 = AtomicU8::new(0);
static PAGE: AtomicBool = AtomicBool::new(false);
fn line() -> Option<&'static UnixStream> { LINE.get_or_init(|| { let f = std::env::var("TINYDROID_GLASS").ok()?.split_once(':')?.0.parse().ok()?; let s = unsafe { UnixStream::from_raw_fd(f) }; s.peer_addr().ok()?; let _ = s.set_nonblocking(true); Some(s) }).as_ref().filter(|_| !SHUT.load(Relaxed)) }
fn tell(w: [u32; 4]) -> bool { let Some(mut l) = line() else { return false }; let b: Vec<u8> = w.iter().flat_map(|v| v.to_le_bytes()).collect(); /* (a window that does not listen for so long that nothing goes in any more is missing nothing) */ l.write(&b).is_ok_and(|n| n == 16) }
/// The end of the window for surfaces
fn door() -> Result<u32, String> { static D: OnceLock<Result<u32, String>> = OnceLock::new(); D.get_or_init(|| find(std::env::var("TINYDROID_GLASS").unwrap_or_default().split_once(':').ok_or("no name")?.1)).clone() }
/// How often the window has let go of all surfaces
static ROUND: AtomicU32 = AtomicU32::new(1);
/// Can pictures go there?
pub fn there() -> bool { let Some(mut l) = line() else { return false }; let mut b = [0u8; 16]; if l.read(&mut b).is_ok() { eprintln!("glass: the window can't show them"); SHUT.store(true, Relaxed); return false; } true }
/// A picture is about to go through the page, and the page has it now.
pub fn page() { PAGE.store(true, Relaxed); }
pub fn paged() { if PAGE.load(Relaxed) && SHOWS.load(Relaxed) != 2 && tell([0; 4]) { SHOWS.store(2, Relaxed); ROUND.fetch_add(1, Relaxed); } }

/// One piece of memory, and its number
pub struct Pane { pub s: Id, pub id: u32, /* the round in which the window got it */ sent: Cell<u32> }
impl Drop for Pane { fn drop(&mut self) { if let Some(c) = Sys::get() { unsafe { (c.drop)(self.s) } } } }
impl Pane {
    pub fn new(w: i32, h: i32) -> Option<Pane> {
        let c = Sys::get()?;
        unsafe {
            let text = |s: &CStr| (c.text)(NIL, s.as_ptr(), 0x0800_0100);
            let d = (c.dict)(NIL, 0, far(CORE, c"kCFTypeDictionaryKeyCallBacks"), far(CORE, c"kCFTypeDictionaryValueCallBacks"));
            // four bytes for each pixel, "BGRA"
            for (k, v) in [(c"IOSurfaceWidth", w), (c"IOSurfaceHeight", h), (c"IOSurfaceBytesPerElement", 4), (c"IOSurfacePixelFormat", 0x4247_5241)] { let (k, v) = (text(k), (c.number)(NIL, 3, &v)); (c.put)(d, k, v); (c.drop)(k); (c.drop)(v); }
            let s = (c.make)(d);
            (c.drop)(d);
            if s.is_null() { eprintln!("glass: no surface of {w}x{h}"); return None; }
            // the colours are those that a page has
            let n = far(DRAW, c"kCGColorSpaceSRGB");
            if n != 0 { let q = (c.space)(*(n as *const Id)); if !q.is_null() { let (p, k) = ((c.plist)(q), text(c"IOSurfaceColorSpace")); if !p.is_null() { (c.set)(s, k, p); (c.drop)(p); } (c.drop)(k); (c.drop)(q); } }
            Some(Pane { s, id: (c.id)(s), sent: Cell::new(0) })
        }
    }
    /// Does somebody look at it?
    pub fn used(&self) -> bool { Sys::get().is_some_and(|c| unsafe { (c.used)(self.s) != 0 }) }
    pub fn show(&self, w: i32, h: i32) {
        let (r, mut what) = (ROUND.load(Relaxed), 1);
        if self.sent.get() != r { if let Err(e) = door().and_then(|d| unsafe { send(d, self.s, self.id) }) { eprintln!("glass: {e}"); SHUT.store(true, Relaxed); return; } what = 2; }
        if tell([what, self.id, w as u32, h as u32]) { self.sent.set(r); PAGE.store(false, Relaxed); SHOWS.store(1, Relaxed); }
    }
}

// ---- the window ----
struct Behind { layer: Id, /* what is known by its number */ seen: Vec<(u32, Id)>, on: bool, now: Id }
static mut B: Behind = Behind { layer: NIL, seen: vec![], on: false, now: NIL };
#[allow(static_mut_refs)]
fn b() -> &'static mut Behind { unsafe { &mut B } }
/// The pictures that came: how many, and how many of them were seen on the screen's side
static CAME: AtomicU32 = AtomicU32::new(0);
static SHOWN: AtomicU32 = AtomicU32::new(0);
/// A view with the page in it, and room for our pictures behind that. From now on a device can send them: the number that it needs to know
pub unsafe fn behind(web: Id, size: Rect) -> Id {
    let v = send!(send!(class(c"NSView"), c"alloc"), c"initWithFrame:", size => Rect);
    let l = send!(class(c"CALayer"), c"layer");
    if !l.is_null() && Sys::get().is_some() {
        send!(v, c"setWantsLayer:", 1 => i8; ());
        let all = Rect { x: 0., y: 0., ..size };
        send!(l, c"setFrame:", all => Rect; ());
        // as wide and as high as the view; the whole picture, whatever its shape; the first line of a picture of the card is the lowest one
        send!(l, c"setAutoresizingMask:", 18 => u32; ());
        send!(l, c"setContentsGravity:", text("resizeAspect") => Id; ());
        send!(l, c"setAffineTransform:", Turn { a: 1., d: -1., ..Default::default() } => Turn; ());
        send!(l, c"setOpaque:", 1 => i8; ());
        send!(l, c"setHidden:", 1 => i8; ());
        send!(send!(v, c"layer"), c"addSublayer:", l => Id; ());
        b().layer = send!(l, c"retain");
        listen();
    }
    send!(web, c"setFrame:", Rect { x: 0., y: 0., ..size } => Rect; ());
    send!(web, c"setAutoresizingMask:", 18 => usize; ());
    send!(v, c"addSubview:", web => Id; ());
    v
}
#[repr(C)] #[derive(Clone, Copy, Default)] struct Turn { a: f64, b: f64, c: f64, d: f64, x: f64, y: f64 }
fn listen() {
    let Ok((mut near, far)) = UnixStream::pair() else { return };
    let (name, port) = match named() { Ok(n) => n, Err(e) => { eprintln!("glass: {e}"); return; } };
    crate::os::inherit(far.as_raw_fd());
    std::env::set_var("TINYDROID_GLASS", format!("{}:{name}", far.as_raw_fd()));
    std::mem::forget(far);
    let _ = std::thread::Builder::new().name("glass".into()).stack_size(128 << 10).spawn(move || {
        let mut m = [0u8; 16];
        while near.read_exact(&mut m).is_ok() {
            let v = |k: usize| u32::from_le_bytes(m[k * 4..k * 4 + 4].try_into().unwrap());
            let (on, id, n) = (v(0) > 0, v(1), CAME.fetch_add(1, Relaxed) + 1);
            // the surface is on its way before the word about it (as an address: what goes to another thread may not be a pointer)
            let mut new = vec![];
            if v(0) == 2 { loop { match unsafe { take(port) } { Ok((i, s)) => { new.push((i, s as usize)); if i == id { break; } } Err(e) => { eprintln!("glass: {e}"); break; } } } }
            let Ok(mut back) = near.try_clone() else { break };
            soon(move || unsafe {
                for (i, s) in new { keep(i, s as Id); }
                if !on { return off(); }
                // the next one is there already
                if CAME.load(Relaxed) > n + 1 { return; }
                if !show(id) { let _ = back.write(b"n"); off(); }
            });
        }
    });
}
unsafe fn keep(id: u32, s: Id) {
    let (t, Some(c)) = (b(), Sys::get()) else { return };
    if let Some(k) = t.seen.iter().position(|s| s.0 == id) { (c.drop)(t.seen.remove(k).1); }
    // those of before are gone, or their picture has another size now
    if t.seen.len() > 7 { (c.drop)(t.seen.remove(0).1); }
    t.seen.push((id, s));
    eprintln!("glass: surface {id}, {}x{}", (c.wide)(s), (c.high)(s));
}
unsafe fn show(id: u32) -> bool {
    let t = b();
    let Some(s) = t.seen.iter().find(|s| s.0 == id).map(|s| s.1) else { eprintln!("glass: nobody has the surface {id}"); return false };
    quietly(|| { send!(t.layer, c"setContents:", s => Id; ()); if !t.on { send!(t.layer, c"setHidden:", 0 => i8; ()); } });
    t.now = s;
    SHOWN.fetch_add(1, Relaxed);
    if !std::mem::replace(&mut t.on, true) { again(); }
    true
}
/// Without the system making a movement of it
unsafe fn quietly(f: impl FnOnce()) { let c = class(c"CATransaction"); send!(c, c"begin"; ()); send!(c, c"setDisableActions:", 1 => i8; ()); f(); send!(c, c"commit"; ()); }
/// The page is a new one: does it have to be clear?
pub fn again() { super::window::js(&format!("tiny.glass({})", b().on)); }
/// The page is what counts again. It gets a moment to be there before the last picture goes.
pub fn off() {
    if !std::mem::take(&mut b().on) { return; }
    again();
    later(150, || unsafe { let t = b(); if !t.on { quietly(|| { send!(t.layer, c"setHidden:", 1 => i8; ()); send!(t.layer, c"setContents:", NIL => Id; ()); }); t.now = NIL; if let Some(c) = Sys::get() { for s in t.seen.drain(..) { (c.drop)(s.1); } } } });
}
/// For tests: how many pictures there were, and the last one as a file (PPM)
pub fn check(to: &str) -> String {
    let (t, n) = (b(), (CAME.load(Relaxed), SHOWN.load(Relaxed)));
    if let (false, Some(c)) = (t.now.is_null(), Sys::get()) { unsafe {
        let (w, h, row) = ((c.wide)(t.now), (c.high)(t.now), (c.row)(t.now));
        if (c.lock)(t.now, 1, std::ptr::null_mut()) == 0 {
            let p = (c.at)(t.now);
            let mut o = format!("P6 {w} {h} 255\n").into_bytes();
            for y in (0..h).rev() { for q in std::slice::from_raw_parts(p.add(y * row), w * 4).chunks_exact(4) { o.extend([q[2], q[1], q[0]]); } }
            (c.open)(t.now, 1, std::ptr::null_mut());
            let _ = std::fs::write(to, o);
        }
    } }
    format!("glass {}: {} pictures came, {} were shown", if t.on { "on" } else { "off" }, n.0, n.1)
}
