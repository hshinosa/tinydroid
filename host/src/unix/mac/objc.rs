//! Just enough of Objective-C to use AppKit and WebKit. They are loaded when the window opens: Zig, which links this program on Linux, only knows the C library of macOS, and a device without
//! a window has nothing to do with them.
use std::ffi::{c_char, c_void, CStr};
use std::mem::transmute;
use std::sync::OnceLock;

pub type Id = *mut c_void;
pub const NIL: Id = std::ptr::null_mut();
#[repr(C)] #[derive(Clone, Copy, Default, Debug)] pub struct Point { pub x: f64, pub y: f64 }
#[repr(C)] #[derive(Clone, Copy, Default, Debug)] pub struct Size { pub w: f64, pub h: f64 }
#[repr(C)] #[derive(Clone, Copy, Default, Debug)] pub struct Rect { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }

pub struct Calls { class: unsafe extern "C" fn(*const c_char) -> Id, name: unsafe extern "C" fn(*const c_char) -> Id, pub send: usize, /* for what is given back in memory: only Intel has a way of its own for that */ pub large: usize }
/// Something from a library of the system, 0 if it has no such thing
pub fn far(lib: &CStr, name: &CStr) -> usize { unsafe { let l = libc::dlopen(lib.as_ptr(), libc::RTLD_LAZY); if l.is_null() { 0 } else { libc::dlsym(l, name.as_ptr()) as usize } } }
/// A library by its name; true if it is there
pub fn load(name: &str) -> bool { let p = std::ffi::CString::new(format!("/System/Library/Frameworks/{name}.framework/{name}")).unwrap(); unsafe { !libc::dlopen(p.as_ptr(), libc::RTLD_LAZY | libc::RTLD_GLOBAL).is_null() } }
const OBJC: &CStr = c"/usr/lib/libobjc.A.dylib";
pub fn calls() -> &'static Calls {
    static C: OnceLock<Calls> = OnceLock::new();
    C.get_or_init(|| unsafe {
        let f = |n| { let p = far(OBJC, n); assert!(p != 0, "{n:?} is not in the system"); p };
        let send = f(c"objc_msgSend");
        Calls { class: transmute::<usize, _>(f(c"objc_getClass")), name: transmute::<usize, _>(f(c"sel_registerName")), send, large: if cfg!(target_arch = "x86_64") { f(c"objc_msgSend_stret") } else { send } }
    })
}
pub fn sel(n: &CStr) -> Id { unsafe { (calls().name)(n.as_ptr()) } }
/// NIL if there is no class of this name: messages to it do nothing
pub fn class(n: &CStr) -> Id { unsafe { (calls().class)(n.as_ptr()) } }
/// A message: `send!(window, c"setTitle:", title => Id)`, and with what comes back, if that is no object: `send!(list, c"count"; usize)`. What goes along has to have the very type that the
/// method wants, as nobody checks it.
#[macro_export]
macro_rules! send {
    ($to:expr, $sel:literal $(, $v:expr => $t:ty)* ; $r:ty) => {{
        let f: unsafe extern "C" fn($crate::os::mac::objc::Id, $crate::os::mac::objc::Id $(, $t)*) -> $r = std::mem::transmute($crate::os::mac::objc::calls().send);
        f($to, $crate::os::mac::objc::sel($sel) $(, $v)*)
    }};
    ($to:expr, $sel:literal $(, $v:expr => $t:ty)*) => { $crate::send!($to, $sel $(, $v => $t)* ; $crate::os::mac::objc::Id) };
}
pub use crate::send;
/// A message that is answered with a rectangle
pub unsafe fn rect(to: Id, s: &CStr) -> Rect { if to.is_null() { return Rect::default(); } let f: unsafe extern "C" fn(Id, Id) -> Rect = transmute(calls().large); f(to, sel(s)) }
pub unsafe fn rect_of(to: Id, s: &CStr, r: Rect) -> Rect { if to.is_null() { return Rect::default(); } let f: unsafe extern "C" fn(Id, Id, Rect) -> Rect = transmute(calls().large); f(to, sel(s), r) }
/// Does it know this message? Not every version of macOS has everything.
pub unsafe fn knows(o: Id, s: &CStr) -> bool { !o.is_null() && send!(o, c"respondsToSelector:", sel(s) => Id; i8) != 0 }
pub unsafe fn new(c: &CStr) -> Id { send!(send!(class(c), c"alloc"), c"init") }

/// A text for the system
pub fn text(s: &str) -> Id { unsafe { send!(send!(send!(class(c"NSString"), c"alloc"), c"initWithBytes:length:encoding:", s.as_ptr() => *const u8, s.len() => usize, 4 => usize), c"autorelease") } }
/// And one from there
pub unsafe fn string(s: Id) -> String { if s.is_null() { return String::new(); } let p = send!(s, c"UTF8String"; *const c_char); if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() } }
pub unsafe fn list(a: Id) -> Vec<Id> { (0..send!(a, c"count"; usize)).map(|i| send!(a, c"objectAtIndex:", i => usize)).collect() }
pub unsafe fn array(l: &[Id]) -> Id { send!(class(c"NSArray"), c"arrayWithObjects:count:", l.as_ptr() => *const Id, l.len() => usize) }
pub unsafe fn url(s: &str) -> Id { send!(class(c"NSURL"), c"URLWithString:", text(s) => Id) }
pub unsafe fn yes(on: bool) -> Id { send!(class(c"NSNumber"), c"numberWithBool:", on as i8 => i8) }

/// A class of our own: its name, what it can do, and the code of its methods as the compiler of Apple writes their types ("v@:@": nothing back; itself, the message, an object)
pub fn make(name: &CStr, methods: &[(&CStr, *const (), &CStr)]) -> Id {
    unsafe {
        let pair: unsafe extern "C" fn(Id, *const c_char, usize) -> Id = transmute(far(OBJC, c"objc_allocateClassPair"));
        let add: unsafe extern "C" fn(Id, Id, *const (), *const c_char) -> i8 = transmute(far(OBJC, c"class_addMethod"));
        let done: unsafe extern "C" fn(Id) = transmute(far(OBJC, c"objc_registerClassPair"));
        let c = pair(class(c"NSObject"), name.as_ptr(), 0);
        for (s, f, t) in methods { add(c, sel(s), *f, t.as_ptr()); }
        done(c);
        c
    }
}

// ---- blocks: functions that the system wants to have for later, and those that it hands to us ----
#[repr(C)] struct Block { isa: *const c_void, flags: i32, more: i32, code: *const (), about: *const [usize; 2] }
extern "C" { static _NSConcreteGlobalBlock: [usize; 0]; }
/// A block that stays for ever, like those that a compiler makes of functions without surroundings. `code` gets the block itself first, then what the system says.
pub fn block(code: *const ()) -> Id {
    let about = Box::leak(Box::new([0, size_of::<Block>()]));
    Box::leak(Box::new(Block { isa: unsafe { _NSConcreteGlobalBlock.as_ptr() as *const _ }, flags: 1 << 28, more: 0, code, about })) as *mut _ as Id
}
/// One with something of ours in it, for what the system says once, on whichever thread: up to two things, a yes being one as well (`as u8`). The few bytes of the block itself stay, as nobody knows when the
/// system has looked at it for the last time.
pub fn once(f: impl FnOnce(Id, Id) + Send + 'static) -> Id {
    #[repr(C)] struct Once { b: Block, f: Option<Box<dyn FnOnce(Id, Id) + Send>> }
    unsafe extern "C" fn run(b: Id, x: Id, y: Id) { if let Some(f) = (*(b as *mut Once)).f.take() { f(x, y) } }
    let about = Box::leak(Box::new([0, size_of::<Once>()]));
    Box::leak(Box::new(Once { b: Block { isa: unsafe { _NSConcreteGlobalBlock.as_ptr() as *const _ }, flags: 1 << 28, more: 0, code: run as *const (), about }, f: Some(Box::new(f)) })) as *mut _ as Id
}
/// Call one that the system has given us, with a number (or a yes, which is one)
pub unsafe fn answer(b: Id, n: isize) { let f: unsafe extern "C" fn(Id, isize) = transmute((*(b as *const Block)).code); f(b, n) }

// ---- the main thread, which alone may touch windows ----
/// Whoever does something there for us. Not the main queue of Grand Central Dispatch: it does one thing after the other, so a question to the user or the end of the program that begins in one of
/// them would keep all others waiting, those that it waits for among them.
unsafe fn hand() -> Id {
    static H: OnceLock<usize> = OnceLock::new();
    extern "C" fn run(_: Id, _: Id, n: Id) { unsafe { let f: Box<Box<dyn FnOnce()>> = Box::from_raw(send!(n, c"unsignedLongLongValue"; u64) as *mut _); f() } }
    *H.get_or_init(|| send!(send!(make(c"TinydroidHand", &[(c"run:", run as *const (), c"v@:@")]), c"alloc"), c"init") as usize) as Id
}
unsafe fn packed(f: Box<dyn FnOnce()>) -> Id { send!(class(c"NSNumber"), c"numberWithUnsignedLongLong:", Box::into_raw(Box::new(f)) as u64 => u64) }
/// While somebody moves a window or is asked something, too
unsafe fn always() -> Id { array(&["kCFRunLoopDefaultMode", "NSModalPanelRunLoopMode", "NSEventTrackingRunLoopMode"].map(text)) }
/// Do this on the main thread, from whichever one
pub fn soon(f: impl FnOnce() + Send + 'static) { unsafe { let p = new(c"NSAutoreleasePool"); send!(hand(), c"performSelectorOnMainThread:withObject:waitUntilDone:modes:", sel(c"run:") => Id, packed(Box::new(f)) => Id, 0 => i8, always() => Id; ()); send!(p, c"drain"; ()); } }
/// The same in so many ms, asked for on the main thread
pub fn later(ms: u64, f: impl FnOnce() + 'static) { unsafe { send!(hand(), c"performSelector:withObject:afterDelay:inModes:", sel(c"run:") => Id, packed(Box::new(f)) => Id, ms as f64 / 1000. => f64, always() => Id; ()); } }
