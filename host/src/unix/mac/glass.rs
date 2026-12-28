//! Pictures of the graphics card go into the window of Tinydroid.app without being fetched. The device draws into pieces of memory that belong to the card and that other programs may look at
//! (IOSurface); the process of the window has only to be told their number, and lays them behind its page, which is clear there. A pair of sockets, which the device has from its start
//! (TINYDROID_GLASS), carries that: sixteen bytes for each picture. One byte comes back if the window cannot use them, and then pictures go through the page as without this.
//! The page is over it, so what it asks its user stays to be seen, and it goes on to hear the mouse.
use super::objc::*;
use std::ffi::CStr;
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
    make = SURF c"IOSurfaceCreate" (Id) -> Id; id = SURF c"IOSurfaceGetID" (Id) -> u32; look = SURF c"IOSurfaceLookup" (u32) -> Id; used = SURF c"IOSurfaceIsInUse" (Id) -> u8; set = SURF c"IOSurfaceSetValue" (Id, Id, Id);
    lock = SURF c"IOSurfaceLock" (Id, u32, *mut u32) -> i32; open = SURF c"IOSurfaceUnlock" (Id, u32, *mut u32) -> i32; at = SURF c"IOSurfaceGetBaseAddress" (Id) -> *const u8; row = SURF c"IOSurfaceGetBytesPerRow" (Id) -> usize; wide = SURF c"IOSurfaceGetWidth" (Id) -> usize; high = SURF c"IOSurfaceGetHeight" (Id) -> usize;
    text = CORE c"CFStringCreateWithCString" (Id, *const std::ffi::c_char, u32) -> Id; number = CORE c"CFNumberCreate" (Id, isize, *const i32) -> Id; dict = CORE c"CFDictionaryCreateMutable" (Id, isize, usize, usize) -> Id; put = CORE c"CFDictionarySetValue" (Id, Id, Id); drop = CORE c"CFRelease" (Id);
    space = DRAW c"CGColorSpaceCreateWithName" (Id) -> Id; plist = DRAW c"CGColorSpaceCopyPropertyList" (Id) -> Id;
}

// ---- the device ----
/// The way to the window; None: there is no such window, or it could do nothing with it
static LINE: OnceLock<Option<UnixStream>> = OnceLock::new();
static SHUT: AtomicBool = AtomicBool::new(false);
/// What the window shows: 0 nobody knows, 1 our pictures, 2 the page. And whether the last picture went through the page
static SHOWS: AtomicU8 = AtomicU8::new(0);
static PAGE: AtomicBool = AtomicBool::new(false);
fn line() -> Option<&'static UnixStream> { LINE.get_or_init(|| { let f = std::env::var("TINYDROID_GLASS").ok()?.parse().ok()?; let s = unsafe { UnixStream::from_raw_fd(f) }; s.peer_addr().ok()?; let _ = s.set_nonblocking(true); Some(s) }).as_ref().filter(|_| !SHUT.load(Relaxed)) }
fn tell(w: [u32; 4]) -> bool { let Some(mut l) = line() else { return false }; let b: Vec<u8> = w.iter().flat_map(|v| v.to_le_bytes()).collect(); /* (a window that does not listen for so long that nothing goes in any more is missing nothing) */ l.write(&b).is_ok_and(|n| n == 16) }
/// Can pictures go there?
pub fn there() -> bool { let Some(mut l) = line() else { return false }; let mut b = [0u8; 16]; if l.read(&mut b).is_ok() { eprintln!("glass: the window can't show them"); SHUT.store(true, Relaxed); return false; } true }
/// A picture is about to go through the page, and the page has it now.
pub fn page() { PAGE.store(true, Relaxed); }
pub fn paged() { if PAGE.load(Relaxed) && SHOWS.load(Relaxed) != 2 && tell([0; 4]) { SHOWS.store(2, Relaxed); } }

/// One piece of memory, and its number
pub struct Pane { pub s: Id, pub id: u32 }
impl Drop for Pane { fn drop(&mut self) { if let Some(c) = Sys::get() { unsafe { (c.drop)(self.s) } } } }
impl Pane {
    pub fn new(w: i32, h: i32) -> Option<Pane> {
        let c = Sys::get()?;
        unsafe {
            let text = |s: &CStr| (c.text)(NIL, s.as_ptr(), 0x0800_0100);
            let d = (c.dict)(NIL, 0, far(CORE, c"kCFTypeDictionaryKeyCallBacks"), far(CORE, c"kCFTypeDictionaryValueCallBacks"));
            // four bytes for each pixel, "BGRA"; everybody may ask for it by its number, as it belongs to nobody else
            for (k, v) in [(c"IOSurfaceWidth", w), (c"IOSurfaceHeight", h), (c"IOSurfaceBytesPerElement", 4), (c"IOSurfacePixelFormat", 0x4247_5241), (c"IOSurfaceIsGlobal", 1)] { let (k, v) = (text(k), (c.number)(NIL, 3, &v)); (c.put)(d, k, v); (c.drop)(k); (c.drop)(v); }
            let s = (c.make)(d);
            (c.drop)(d);
            if s.is_null() { eprintln!("glass: no surface of {w}x{h}"); return None; }
            // the colours are those that a page has
            let n = far(DRAW, c"kCGColorSpaceSRGB");
            if n != 0 { let q = (c.space)(*(n as *const Id)); if !q.is_null() { let (p, k) = ((c.plist)(q), text(c"IOSurfaceColorSpace")); if !p.is_null() { (c.set)(s, k, p); (c.drop)(p); } (c.drop)(k); (c.drop)(q); } }
            Some(Pane { s, id: (c.id)(s) })
        }
    }
    /// Does somebody look at it?
    pub fn used(&self) -> bool { Sys::get().is_some_and(|c| unsafe { (c.used)(self.s) != 0 }) }
    pub fn show(&self, w: i32, h: i32) { if tell([1, self.id, w as u32, h as u32]) { PAGE.store(false, Relaxed); SHOWS.store(1, Relaxed); } }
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
    crate::os::inherit(far.as_raw_fd());
    std::env::set_var("TINYDROID_GLASS", far.as_raw_fd().to_string());
    std::mem::forget(far);
    let _ = std::thread::Builder::new().name("glass".into()).stack_size(128 << 10).spawn(move || {
        let mut m = [0u8; 16];
        while near.read_exact(&mut m).is_ok() {
            let v = |k: usize| u32::from_le_bytes(m[k * 4..k * 4 + 4].try_into().unwrap());
            let (on, id, n) = (v(0) == 1, v(1), CAME.fetch_add(1, Relaxed) + 1);
            let Ok(mut back) = near.try_clone() else { break };
            soon(move || unsafe {
                if !on { return off(); }
                // the next one is there already
                if CAME.load(Relaxed) > n + 1 { return; }
                if !show(id) { let _ = back.write(b"n"); off(); }
            });
        }
    });
}
unsafe fn show(id: u32) -> bool {
    let (t, Some(c)) = (b(), Sys::get()) else { return false };
    let s = match t.seen.iter().find(|s| s.0 == id) { Some(s) => s.1, None => {
        let s = (c.look)(id);
        if s.is_null() { eprintln!("glass: nobody has the surface {id}"); return false; }
        // those of before are gone, or their picture has another size now
        if t.seen.len() > 7 { (c.drop)(t.seen.remove(0).1); }
        t.seen.push((id, s));
        eprintln!("glass: surface {id}, {}x{}", (c.wide)(s), (c.high)(s));
        s
    } };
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
