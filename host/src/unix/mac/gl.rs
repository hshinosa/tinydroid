//! OpenGL of a Mac through CGL: no window, no Objective-C, and all of it in one library that is loaded when somebody wants it. What it has is OpenGL 4.1 without anything old
//! (core/src/gl/strict.rs).
//! A MacBook may have two cards. The one inside of the processor draws, and the big one stays asleep, unless a game runs: asking for a context without the word for "I can change" wakes it up,
//! and the screen moves to it, too. TINYDROID_GL=integrated or discrete chooses by hand, and
//! soft takes Apple's renderer on the processor: for tests on a Mac without a card, as virtual ones are (soft,direct: into the window, too).
use crate::os::glass::{self, Pane};
use super::objc::far;
use std::ffi::{c_char, CStr};
use tinydroid_core::gl::host::{direct, game, Driver};

const LIB: &CStr = c"/System/Library/Frameworks/OpenGL.framework/OpenGL";
type P = usize;
pub struct Cgl { pix: P, make: unsafe extern "C" fn(P, P, *mut P) -> i32, kill: unsafe extern "C" fn(P) -> i32, cur: unsafe extern "C" fn(P) -> i32, text: unsafe extern "C" fn(i32) -> *const c_char, /* how big pictures for the window are, where they are drawn, the context that this is in, and which is the next */ size: (i32, i32), panes: Vec<(Pane, [u32; 2], (i32, i32))>, of: P, at: usize }
/// One card, as CGL describes it: its number, megabytes of its memory
#[derive(Clone, Copy, Debug)]
struct One { id: i32, mb: i32 }

/// What CGL says to its own errors
fn why(text: unsafe extern "C" fn(i32) -> *const c_char, e: i32) -> String { let p = unsafe { text(e) }; if p.is_null() { format!("error {e}") } else { format!("{} (error {e})", unsafe { CStr::from_ptr(p) }.to_string_lossy()) } }
/// `soft`: those that are none
fn cards(text: unsafe extern "C" fn(i32) -> *const c_char, soft: bool) -> Vec<One> {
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
            if (real != 0) != soft && ver >= 4 { o.push(One { id, mb }); }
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
        let mut c = Cgl { pix: 0, make: f!(c"CGLCreateContext"), kill: f!(c"CGLDestroyContext"), cur: f!(c"CGLSetCurrentContext"), text, size: (0, 0), panes: vec![], of: 0, at: 0 };
        let env = std::env::var("TINYDROID_GL").unwrap_or_default();
        let has = |w: &str| env.split(',').any(|x| x == w);
        let soft = has("soft");
        let big = has("discrete") || game() && !has("integrated");
        let l = cards(text, soft);
        let one = choose(&l, big);
        // OpenGL 4.1, a real card and nothing instead of it, also one without a screen; this very card, and that it need not be woken up
        let base: &[&[i32]] = if soft { &[&[99, 0x4100], &[96], &[8, 24], &[11, 8]] } else { &[&[99, 0x4100], &[73], &[72], &[96], &[8, 24], &[11, 8]] };
        let ask = |l: &[&[i32]], pix: &mut P| -> i32 { let (a, mut n) = ([&l.concat()[..], &[0]].concat(), 0); *pix = 0; format(a.as_ptr(), pix, &mut n) };
        let id = one.map_or(vec![], |o| vec![70, o.id]);
        let calm = if big || soft { vec![] } else { vec![101] };
        for more in [[&id[..], &calm[..]].concat(), id.clone(), calm.clone(), vec![]] {
            let l = [base, &[&more[..]]].concat();
            let e = ask(&l, &mut c.pix);
            if e == 0 && c.pix != 0 { eprintln!("gl: wanted {}: {one:x?} with {:?}", if soft { "no card" } else if big { "the big card" } else { "the card of the processor" }, l.concat()); return Ok(Box::new(c)); }
            eprintln!("gl: no pixel format with {:?}: {}", l.concat(), if e == 0 { "no card fits".into() } else { why(text, e) });
        }
        // whose fault is it? (numbers of CGLTypes.h: 73 accelerated, 72 nothing instead, 96 also without a screen, 99 the version)
        for k in 0..base.len() { let l: Vec<&[i32]> = base.iter().enumerate().filter(|(i, _)| *i != k).map(|(_, a)| *a).collect(); let mut p = 0; let e = ask(&l, &mut p); eprintln!("gl: without {:?}: {}", base[k], if p != 0 { "there is one".into() } else { why(text, e) }); }
        Err("no card of this Mac has OpenGL 4.1".into())
    }
}
impl Cgl {
    /// Memory for four pictures that the window can look at, as places to draw in this context, which is the current one
    fn glaze(&self, c: P, w: i32, h: i32) -> Option<Vec<(Pane, [u32; 2], (i32, i32))>> {
        unsafe {
            macro_rules! f { ($n:literal: $t:ty) => { std::mem::transmute::<usize, $t>(match far(LIB, $n) { 0 => { eprintln!("gl: no {:?}", $n); return None; } p => p }) } }
            let names = |n: usize| { let f: unsafe extern "C" fn(i32, *mut u32) = std::mem::transmute(n); let mut v = 0; f(1, &mut v); v };
            let (tex, fbo) = (far(LIB, c"glGenTextures"), far(LIB, c"glGenFramebuffers"));
            let bind = f!(c"glBindTexture": unsafe extern "C" fn(u32, u32));
            let place = f!(c"glBindFramebuffer": unsafe extern "C" fn(u32, u32));
            let put = f!(c"glFramebufferTexture2D": unsafe extern "C" fn(u32, u32, u32, u32, i32));
            let state = f!(c"glCheckFramebufferStatus": unsafe extern "C" fn(u32) -> u32);
            let from = f!(c"CGLTexImageIOSurface2D": unsafe extern "C" fn(P, u32, u32, i32, i32, u32, u32, super::objc::Id, u32) -> i32);
            let mut o = vec![];
            for _ in 0..4 {
                let (p, t, b) = (Pane::new(w, h)?, names(tex), names(fbo));
                // only textures that are "rectangles" can be such memory
                bind(0x84f5, t);
                let e = from(c, 0x84f5, 0x1908, w, h, 0x80e1, 0x8367, p.surface(), 0);
                bind(0x84f5, 0);
                place(0x8ca9, b);
                put(0x8ca9, 0x8ce0, 0x84f5, t, 0);
                let s = state(0x8ca9);
                if e != 0 || s != 0x8cd5 { eprintln!("gl: pictures of {w}x{h} can't go into the window: {}, {s:#x}", why(self.text, e)); direct_no(); return None; }
                o.push((p, [b, t], (w, h)));
            }
            eprintln!("gl: pictures of {w}x{h} go into the window by themselves");
            Some(o)
        }
    }
}
/// Names of the context that is the current one
fn wipe(l: &mut Vec<(Pane, [u32; 2], (i32, i32))>) { unsafe { for (n, k) in [(c"glDeleteFramebuffers", 0), (c"glDeleteTextures", 1)] { let f = far(LIB, n); if f != 0 { let f: unsafe extern "C" fn(i32, *const u32) = std::mem::transmute(f); for p in l.iter() { f(1, &p.1[k]); } } } } l.clear(); }
/// Not again: it would go wrong with each picture.
fn direct_no() { tinydroid_core::gl::host::alone(false); }
impl Driver for Cgl {
    fn create(&mut self, share: u64) -> u64 { let mut c = 0; let e = unsafe { (self.make)(self.pix, share as P, &mut c) }; if e != 0 { eprintln!("gl: no context: {}", why(self.text, e)); return 0; } c as u64 }
    fn destroy(&mut self, c: u64) { /* its names go with it, and the next one may get its address */ if self.of == c as P { self.panes.clear(); self.of = 0; } let e = unsafe { (self.kill)(c as P) }; if e != 0 { eprintln!("gl: a context stays: {}", why(self.text, e)); } }
    fn current(&mut self, c: u64) -> bool { let e = unsafe { (self.cur)(c as P) }; if e != 0 { eprintln!("gl: a context can't be used: {}", why(self.text, e)); } e == 0 }
    fn address(&mut self, n: &CStr) -> usize { far(LIB, n) }
    fn es(&self) -> bool { false }
    fn core(&self) -> bool { true }
    fn room(&mut self, w: i32, h: i32) { self.size = (w, h); }
    fn target(&self) -> u32 { self.panes.get(self.at).map_or(0, |p| p.1[0]) }
    fn window(&mut self, c: u64) -> Option<(i32, i32)> {
        if !direct() || !glass::there() || !self.current(c) { return None; }
        // nobody has said how big: is there a window at all?
        let (w, h) = self.size;
        if w <= 0 || h <= 0 { return Some((1, 1)); }
        if self.of != c as P || self.panes.first().map_or(true, |p| p.2 != (w, h)) { if self.of == c as P { wipe(&mut self.panes); } self.panes.clear(); self.panes = self.glaze(c as P, w, h)?; self.of = c as P; self.at = 0; }
        // the one that has been away for the longest time, unless somebody still looks at it
        let n = self.panes.len();
        self.at = (1..n).map(|k| (self.at + k) % n).find(|k| !self.panes[*k].0.used()).unwrap_or((self.at + 1) % n);
        Some((w, h))
    }
    fn show(&mut self, _: &dyn Fn(i32, i32) -> u32) -> bool { unsafe { let f: unsafe extern "C" fn() = std::mem::transmute(far(LIB, c"glFlush")); f(); } if let Some(p) = self.panes.get(self.at) { p.0.show(p.2.0, p.2.1, false); } false }
}

#[cfg(test)]
mod test {
    use super::*;
    #[test]
    fn which() {
        let l = [One { id: 0x24500, mb: 1536 }, One { id: 0x21c00, mb: 4096 }];
        assert_eq!((choose(&l, false).unwrap().id, choose(&l, true).unwrap().id, choose(&l[..1], true).unwrap().id), (0x24500, 0x21c00, 0x24500));
        assert!(choose(&[], true).is_none());
    }
}
