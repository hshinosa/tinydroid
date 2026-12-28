//! Pages of memory on macOS. cold.rs does not pack anything here: for that it needs a way to pages that are locked, which is /proc/self/mem on Linux, and C functions of our own through which
//! the kernel gets memory. macOS has pages like that under pressure packed by itself. So `prepare` says no, and what is only for cold.rs does nothing.
use tinydroid_core::pack::PAGE;
use std::sync::atomic::*;

pub fn me() -> i32 { std::thread_local! { static ME: std::cell::Cell<i32> = const { std::cell::Cell::new(0) }; } ME.with(|m| { if m.get() == 0 { let mut t = 0; unsafe { libc::pthread_threadid_np(0, &mut t); } m.set(t as i32); } m.get() }) }
pub fn die(s: &str) -> ! { unsafe { libc::write(2, s.as_ptr() as *const _, s.len()); libc::abort() } }
/// Address space that costs nothing until it is written.
pub fn grab(n: usize) -> usize { let p = unsafe { libc::mmap(std::ptr::null_mut(), n, 3, libc::MAP_PRIVATE | libc::MAP_ANON | libc::MAP_NORESERVE, -1, 0) }; if p == libc::MAP_FAILED { 0 } else { p as usize } }
pub fn reserve(n: usize) -> usize { grab(n) }
#[inline(always)]
pub fn commit(_a: usize, _n: usize) -> bool { true }
/// 0 nobody may use it, 1 read, 3 read and write
pub fn protect(a: usize, n: usize, p: i32) -> bool { unsafe { libc::mprotect(a as *mut _, n, p) == 0 } }
pub fn there(a: usize, n: usize, out: *mut u8) -> bool { unsafe { libc::mincore(a as *const _, n * PAGE, out as *mut _) == 0 } }
/// Which pages somebody has written to, the system does not say.
pub fn written(_a: usize, _n: usize, _out: *mut u8) -> bool { false }
pub fn whole(_a: usize, _n: usize, _out: *mut u8) -> bool { false }
pub fn guest() -> (usize, usize) { crate::os::fs::arena() }
pub fn cage() -> (usize, usize) { crate::os::fs::cage() }
/// The contents are not needed any more, and nobody may use the pages until somebody opens them.
pub fn drop(a: usize, n: usize) { unsafe { super::empty(a, n, 0); } }
pub fn blank(a: usize, n: usize) { unsafe { super::empty(a, n, 3); } }
/// Only for big.rs, which is not needed here: the system takes back big blocks by itself.
#[allow(dead_code)]
pub fn zero(a: usize, n: usize) -> bool { unsafe { super::empty(a, n, 3) } }
#[allow(dead_code)]
pub fn ask(_a: usize, _n: usize) -> bool { true }
pub fn renew_all(a: usize, n: usize) -> bool { protect(a, n, 3) }
pub fn renew(a: usize, p: i32) -> bool { protect(a, PAGE, p) }
pub fn peek(_a: usize, _b: *mut u8) -> bool { false }
pub fn copy(_a: usize, _b: *mut u8) -> bool { false }
#[inline(always)]
pub fn show(_a: usize) {}
#[inline(always)]
pub fn hide(_a: usize) {}
pub fn bring(_a: usize, _b: *const u8, _p: i32, _alone: bool) -> bool { false }
pub fn fill(_a: usize, _b: *const u8, _n: usize, _alone: bool) -> bool { false }
pub fn ours(_: &std::process::Child) {}
/// `f(x)` on a thread of its own that is not known to anybody else
pub fn lone<T: Send + 'static>(f: fn(T), x: T) -> bool { std::thread::Builder::new().stack_size(128 << 10).spawn(move || f(x)).is_ok() }
/// `n` bytes, zeros, that are not in the program's heap; null: there are none
pub fn own(n: usize) -> *mut u8 { grab(n) as *mut u8 }
pub fn give(p: *mut u8, n: usize) { unsafe { libc::munmap(p as *mut _, n); } }
pub fn thread(f: fn()) -> bool { lone(|f: fn()| f(), f) }
pub const LAZY: bool = false;
#[inline(always)]
pub fn missing(_a: usize, _n: usize) -> bool { false }
pub fn heap_end() -> usize { 0 }
pub fn prepare() -> Option<usize> { None }

const LEN: usize = 1 << 30;
static GHOST: AtomicUsize = AtomicUsize::new(0);
static TOP: AtomicUsize = AtomicUsize::new(0);
static BLOK: AtomicUsize = AtomicUsize::new(0);
static BLOKS: AtomicUsize = AtomicUsize::new(0);
fn room(n: usize) -> usize { let p = unsafe { libc::mmap(std::ptr::null_mut(), n, 0, libc::MAP_PRIVATE | libc::MAP_ANON | libc::MAP_NORESERVE, -1, 0) }; if p == libc::MAP_FAILED { 0 } else { p as usize } }
/// Address space for memory without contents (ghost.rs in the core), and for the other blocks of the app (a64/blok.rs)
pub fn space() {
    const SPAN: usize = 64 << 10;
    let p = room(LEN + SPAN);
    if p != 0 {
        let lo = p.next_multiple_of(SPAN);
        BLOK.store(lo, Ordering::Relaxed);
        tinydroid_core::a64::blok::provide(tinydroid_core::a64::blok::Space { lo, len: LEN, open: |a, n| { if !protect(a, n, 3) { return false; } BLOKS.fetch_max(a + n, Ordering::Relaxed); true }, empty: blank, table: reserve, grow: commit });
    }
    let p = room(LEN);
    if p == 0 { return; }
    catch();
    GHOST.store(p, Ordering::Relaxed);
    tinydroid_core::ghost::provide(tinydroid_core::ghost::Space { lo: p, len: LEN, open: |a, n| { protect(a, n, 3); }, close: drop, own: |a, n| { TOP.fetch_max(a + n, Ordering::Relaxed); } });
}
pub fn ghosts() -> (usize, usize) { let l = GHOST.load(Ordering::Relaxed); (l, TOP.load(Ordering::Relaxed).saturating_sub(l) / PAGE) }
pub fn bloks() -> (usize, usize) { let l = BLOK.load(Ordering::Relaxed); (l, BLOKS.load(Ordering::Relaxed).saturating_sub(l) / PAGE) }
/// Hear about faults from now on: SIGSEGV where nothing is, SIGBUS where something is that nobody may use. (Again each time, as code.rs takes the second one for itself)
pub fn catch() {
    unsafe {
        let mut s: libc::sigaction = std::mem::zeroed();
        s.sa_sigaction = segv as *const () as usize;
        s.sa_flags = libc::SA_SIGINFO | libc::SA_NODEFER;
        for k in [libc::SIGSEGV, libc::SIGBUS] { libc::sigaction(k, &s, std::ptr::null_mut()); }
    }
}
#[cold]
unsafe fn fell(a: usize, ip: usize) {
    static ONCE: AtomicBool = AtomicBool::new(false);
    if ONCE.swap(true, Ordering::Relaxed) { return; }
    let mut l = [0u8; 80];
    let mut n = 0;
    let mut hex = |s: &str, v: usize| { for c in s.bytes() { l[n] = c; n += 1; } for k in (0..12).rev() { l[n] = b"0123456789abcdef"[v >> (k * 4) & 15]; n += 1; } };
    hex("tinydroid: no memory at ", a);
    hex(", code at ", ip);
    hex(", thread ", me() as usize);
    l[n] = b'\n';
    libc::write(2, l.as_ptr() as *const _, n + 1);
    let mut b = [std::ptr::null_mut(); 40];
    let n = libc::backtrace(b.as_mut_ptr(), 40);
    libc::backtrace_symbols_fd(b.as_ptr(), n, 2);
}
extern "C" fn segv(k: i32, i: *mut libc::siginfo_t, ctx: *mut libc::c_void) {
    unsafe {
        let a = (*i).si_addr() as usize;
        if tinydroid_core::ghost::fault(a) || tinydroid_core::ghost::there(a) { return; }
        #[cfg(target_arch = "x86_64")]
        if crate::os::code::resume(ctx, a) { return; }
        #[cfg(target_arch = "x86_64")]
        let ip = (*(*(ctx as *const libc::ucontext_t)).uc_mcontext).__ss.__rip as usize;
        #[cfg(not(target_arch = "x86_64"))]
        let ip = { let _ = ctx; 0 };
        fell(a, ip);
        libc::signal(k, libc::SIG_DFL);
    }
}
