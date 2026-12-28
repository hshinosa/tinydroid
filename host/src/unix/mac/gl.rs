//! OpenGL of a Mac through CGL: no window, no Objective-C, and all of it in one library that is loaded when somebody wants it. What it has is OpenGL 4.1 without anything old
//! (core/src/gl/strict.rs).
//! A MacBook may have two cards. The one inside of the processor draws, and the big one stays asleep, unless a game runs: asking for a context without the word for "I can change" wakes it up,
//! and the screen moves to it, too. TINYDROID_GL=integrated or discrete chooses by hand.
use super::objc::far;
use std::ffi::{c_char, CStr};
use tinydroid_core::gl::host::{game, Driver};

const LIB: &CStr = c"/System/Library/Frameworks/OpenGL.framework/OpenGL";
type P = usize;
pub struct Cgl { pix: P, make: unsafe extern "C" fn(P, P, *mut P) -> i32, kill: unsafe extern "C" fn(P) -> i32, cur: unsafe extern "C" fn(P) -> i32, text: unsafe extern "C" fn(i32) -> *const c_char }
/// One card, as CGL describes it: its number, megabytes of its memory, whether a screen hangs on it
#[derive(Clone, Copy, Debug)]
struct One { id: i32, mb: i32, on: bool }

/// What CGL says to its own errors
fn why(text: unsafe extern "C" fn(i32) -> *const c_char, e: i32) -> String { let p = unsafe { text(e) }; if p.is_null() { format!("error {e}") } else { format!("{} (error {e})", unsafe { CStr::from_ptr(p) }.to_string_lossy()) } }
fn cards(text: unsafe extern "C" fn(i32) -> *const c_char) -> Vec<One> {
    unsafe {
        let [q, d, k] = [c"CGLQueryRendererInfo", c"CGLDescribeRenderer", c"CGLDestroyRendererInfo"].map(|n| far(LIB, n));
        if q == 0 || d == 0 || k == 0 { return vec![]; }
        let query: unsafe extern "C" fn(u32, *mut P, *mut i32) -> i32 = std::mem::transmute(q);
        let tell: unsafe extern "C" fn(P, i32, i32, *mut i32) -> i32 = std::mem::transmute(d);
        let drop: unsafe extern "C" fn(P) -> i32 = std::mem::transmute(k);
        let (mut l, mut n) = (0, 0);
        let e = query(u32::MAX, &mut l, &mut n);
        if e != 0 { eprintln!("gl: no list of the cards: {}", why(text, e)); return vec![]; }
        let mut o = vec![];
        for i in 0..n {
            let g = |what: i32| { let mut v = 0; tell(l, i, what, &mut v); v };
            // its number, whether it is a real one, its screen, its memory, the version of OpenGL that it has
            let (id, real, on, mb, ver) = (g(70), g(73), g(129), g(131), g(133));
            eprintln!("gl: card {id:#x}: {}, {mb} MB, OpenGL {ver}, {}", if real != 0 { "accelerated" } else { "drawn by the processor" }, if on != 0 { "with a screen" } else { "without a screen" });
            if real != 0 && ver >= 4 { o.push(One { id, mb, on: on != 0 }); }
        }
        drop(l);
        o
    }
}
/// Which of them: the big one has more memory
fn choose(l: &[One], big: bool) -> Option<One> { if big { l.iter().max_by_key(|c| c.mb) } else { l.iter().min_by_key(|c| c.mb) }.copied() }
/// (There is only one kind here, so nobody has a choice.)
pub fn open(_: bool) -> Result<Box<dyn Driver>, String> {
    unsafe {
        macro_rules! f { ($n:literal) => { { let p = far(LIB, $n); if p == 0 { return Err(format!("this macOS has no {:?}", $n)); } std::mem::transmute(p) } } }
        let text: unsafe extern "C" fn(i32) -> *const c_char = f!(c"CGLErrorString");
        let format: unsafe extern "C" fn(*const i32, *mut P, *mut i32) -> i32 = f!(c"CGLChoosePixelFormat");
        let mut c = Cgl { pix: 0, make: f!(c"CGLCreateContext"), kill: f!(c"CGLDestroyContext"), cur: f!(c"CGLSetCurrentContext"), text };
        let env = std::env::var("TINYDROID_GL").unwrap_or_default();
        let has = |w: &str| env.split(',').any(|x| x == w);
        let big = has("discrete") || game() && !has("integrated");
        let l = cards(text);
        let one = choose(&l, big);
        // OpenGL 4.1, a real card and nothing instead of it, also one without a screen; this very card, and that it need not be woken up
        let base = [99, 0x4100, 73, 72, 96, 8, 24, 11, 8];
        let id = one.map_or(vec![], |o| vec![70, o.id]);
        let calm = if big { vec![] } else { vec![101] };
        for more in [[&id[..], &calm[..]].concat(), id.clone(), calm.clone(), vec![]] {
            let a: Vec<i32> = base.iter().chain(&more).copied().chain([0]).collect();
            let mut n = 0;
            let e = format(a.as_ptr(), &mut c.pix, &mut n);
            if e == 0 && c.pix != 0 { eprintln!("gl: wanted {}: {:x?} with {more:?}", if big { "the big card" } else { "the card of the processor" }, one); return Ok(Box::new(c)); }
            eprintln!("gl: no pixel format with {more:?}: {}", if e == 0 { "no card fits".into() } else { why(text, e) });
        }
        Err("no card of this Mac has OpenGL 4.1".into())
    }
}
impl Driver for Cgl {
    fn create(&mut self, share: u64) -> u64 { let mut c = 0; let e = unsafe { (self.make)(self.pix, share as P, &mut c) }; if e != 0 { eprintln!("gl: no context: {}", why(self.text, e)); return 0; } c as u64 }
    fn destroy(&mut self, c: u64) { let e = unsafe { (self.kill)(c as P) }; if e != 0 { eprintln!("gl: a context stays: {}", why(self.text, e)); } }
    fn current(&mut self, c: u64) -> bool { let e = unsafe { (self.cur)(c as P) }; if e != 0 { eprintln!("gl: a context can't be used: {}", why(self.text, e)); } e == 0 }
    fn address(&mut self, n: &CStr) -> usize { far(LIB, n) }
    fn es(&self) -> bool { false }
    fn core(&self) -> bool { true }
}

#[cfg(test)]
mod test {
    use super::*;
    #[test]
    fn which() {
        let l = [One { id: 0x24500, mb: 1536, on: true }, One { id: 0x21c00, mb: 4096, on: false }];
        assert_eq!((choose(&l, false).unwrap().id, choose(&l, true).unwrap().id, choose(&l[..1], true).unwrap().id), (0x24500, 0x21c00, 0x24500));
        assert!(choose(&[], true).is_none());
    }
}
