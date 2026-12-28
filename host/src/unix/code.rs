//! Memory for translated code on Linux and macOS (jit in the core), and what faults have to do with it.
//! It needs nothing but the C library, so that tests and examples of the core can use this file, too.
use tinydroid_core::a64::{jit, trap};
use tinydroid_core::gl::jit::{provide as shaders, ROOM};
use std::ffi::{c_int, c_void};
extern "C" {
    fn mmap(a: *mut c_void, n: usize, p: c_int, f: c_int, fd: c_int, o: i64) -> *mut c_void;
    fn munmap(a: *mut c_void, n: usize) -> c_int;
    fn madvise(a: *mut c_void, n: usize, k: c_int) -> c_int;
    fn sigaction(sig: c_int, new: *const Act, old: *mut Act) -> c_int;
    fn close(fd: c_int) -> c_int;
}
#[cfg(not(target_os = "macos"))]
use linux::*;
#[cfg(target_os = "macos")]
use macos::*;
#[cfg(not(target_os = "macos"))]
mod linux {
    use super::*;
    extern "C" {
        fn ftruncate(fd: c_int, n: i64) -> c_int;
        fn fallocate(fd: c_int, mode: c_int, o: i64, n: i64) -> c_int;
        fn memfd_create(name: *const std::ffi::c_char, flags: u32) -> c_int;
    }
    #[repr(C)]
    pub struct Act { pub f: usize, pub mask: [u64; 16], pub flags: c_int, pub restorer: usize }
    /// Everything about a signal, and it may come again meanwhile
    pub const HEAR: Act = Act { f: 0, mask: [0; 16], flags: 4 | 0x4000_0000, restorer: 0 };
    pub const NONE: Act = Act { flags: 0, ..HEAR };
    /// Memory that a file does not have
    pub const BUS: c_int = 7;
    /// Address space of nobody, private, no memory set aside
    pub const SPACE: c_int = 0x4022;
    /// Where the address is in what comes with a signal
    pub const ADDRESS: usize = 16;
    /// A file in memory, for code that several places can show
    pub unsafe fn make(name: &std::ffi::CStr, n: usize) -> Result<c_int, &'static str> {
        // executable on purpose: newer systems want to hear that
        let mut fd = memfd_create(name.as_ptr(), 0x11);
        if fd < 0 { fd = memfd_create(name.as_ptr(), 1); }
        if fd < 0 { return Err("no memory for code (memfd)"); }
        if ftruncate(fd, n as i64) != 0 { close(fd); return Err("no memory for code (size)"); }
        Ok(fd)
    }
    /// The place where it runs, near `a` or (`fixed`) at `a`; another one where it is written; and the first one when it is for both
    pub unsafe fn run(fd: c_int, a: *mut c_void, n: usize, fixed: bool) -> *mut c_void { mmap(a, n, 5, if fixed { 0x11 } else { 1 }, fd, 0) }
    pub unsafe fn write(fd: c_int, _run: *mut c_void, n: usize) -> *mut c_void { mmap(std::ptr::null_mut(), n, 3, 1, fd, 0) }
    pub unsafe fn both(fd: c_int, run: *mut c_void, n: usize) -> bool { mmap(run, n, 7, 0x11, fd, 0) == run }
    /// Pages that need not be in memory for now; with `all` their contents are not needed either: that punches a hole, and the size stays.
    pub unsafe fn away(fd: c_int, rw: usize, a: usize, n: usize, all: bool) { if all { fallocate(fd, 3, a as i64, n as i64); } madvise((rw + a) as *mut c_void, n, 4); }
    /// Where the registers are in a ucontext, in the order of their numbers, then where execution goes on, and the flags
    pub const GP: [usize; 16] = [13, 14, 12, 11, 15, 10, 9, 8, 0, 1, 2, 3, 4, 5, 6, 7];
    pub unsafe fn registers(ctx: *mut c_void) -> (*mut u64, *const [u64; 2]) { let g = (ctx as usize + 40) as *mut u64; (g, (*g.add(23) as *const u8).wrapping_add(160) as *const _) }
}
/// Nobody has run this on a Mac yet (mac/mod.rs).
#[cfg(target_os = "macos")]
mod macos {
    use super::*;
    extern "C" {
        static mach_task_self_: u32;
        fn mprotect(a: *mut c_void, n: usize, p: c_int) -> c_int;
        #[allow(clippy::too_many_arguments)]
        fn mach_vm_remap(to: u32, at: *mut u64, n: u64, mask: u64, flags: c_int, from: u32, a: u64, copy: c_int, now: *mut c_int, most: *mut c_int, heirs: u32) -> c_int;
    }
    #[repr(C)]
    pub struct Act { pub f: usize, pub mask: u32, pub flags: c_int }
    pub const HEAR: Act = Act { f: 0, mask: 0, flags: 0x40 | 0x10 };
    pub const NONE: Act = Act { flags: 0, ..HEAR };
    pub const BUS: c_int = 10;
    pub const SPACE: c_int = 0x1042;
    pub const ADDRESS: usize = 24;
    /// There is no file for it: the kernel can show memory at a second address.
    pub unsafe fn make(_: &std::ffi::CStr, _: usize) -> Result<c_int, &'static str> { Ok(-1) }
    pub unsafe fn run(_: c_int, a: *mut c_void, n: usize, fixed: bool) -> *mut c_void { mmap(a, n, 7, 0x1002 | if fixed { 0x10 } else { 0 }, -1, 0) }
    pub unsafe fn write(_: c_int, run: *mut c_void, n: usize) -> *mut c_void {
        let (bad, mut at, mut now, mut most) = (-1isize as *mut c_void, 0u64, 0, 0);
        // anywhere, the same pages and not a copy, and not for heirs
        if mach_vm_remap(mach_task_self_, &mut at, n as u64, 0, 1, mach_task_self_, run as u64, 0, &mut now, &mut most, 2) != 0 { return bad; }
        if mprotect(at as *mut c_void, n, 3) != 0 || mprotect(run, n, 5) != 0 { munmap(at as *mut c_void, n); return bad; }
        at as *mut c_void
    }
    pub unsafe fn both(_: c_int, run: *mut c_void, n: usize) -> bool { mprotect(run, n, 7) == 0 }
    /// (The system keeps the pages. What it says about giving some of them back is about memory with one address.)
    pub unsafe fn away(_: c_int, _: usize, _: usize, _: usize, _: bool) {}
    pub const GP: [usize; 16] = [0, 2, 3, 1, 7, 6, 5, 4, 8, 9, 10, 11, 12, 13, 14, 15];
    /// The ucontext only says where they are: behind 16 bytes about the fault
    pub unsafe fn registers(ctx: *mut c_void) -> (*mut u64, *const [u64; 2]) { let m = *((ctx as usize + 48) as *const usize); ((m + 16) as *mut u64, (m + 352) as *const _) }
}

static mut FD: c_int = -1;
static mut RW: usize = 0;
/// Pages [a, a + n) are not written any more for now; with `all` nobody needs their contents.
fn drop_(a: usize, n: usize, all: bool) {
    let (a, e) = (a & !4095, (a + n + 4095) & !4095);
    if e == a { return; }
    unsafe { away(FD, RW, a, e - a, all); }
}
/// Two addresses for the first `len` bytes of `fd`: where code is written, and where it runs, which is `rx`. A processor sees at once what has changed, whichever way it was
/// written. A program that translates this one for another processor (Rosetta in a Linux machine on a Mac, QEMU) keeps what it has made of code, and may look out only for writes to the very
/// address where it runs. So this tries it, and takes one address for both if that is the case. None: that does not help either, or the system does not want it.
unsafe fn twins(len: usize, fd: c_int, rx: *mut c_void) -> Option<(usize, usize)> {
    let bad = -1isize as *mut c_void;
    // for tests: what would it do if only one address worked (one), or not even that (none)?
    let as_if = if cfg!(feature = "trace") { std::env::var("TINYDROID_TWINS").unwrap_or_default() } else { String::new() };
    if rx == bad { return None; }
    let rw = write(fd, rx, len);
    if rw != bad && as_if.is_empty() && fresh(rw as usize, rx as usize) { return Some((rw as usize, rx as usize)); }
    if rw != bad { munmap(rw, len); }
    // (in the same place, as others count on what lies near it and behind it)
    if !both(fd, rx, len) || as_if == "none" || !fresh(rx as usize, rx as usize) { munmap(rx, len); return None; }
    Some((rx as usize, rx as usize))
}
/// Does a function that changes give the new answer each time? Its bytes are zeros again afterwards.
#[cfg(target_arch = "x86_64")]
unsafe fn fresh(rw: usize, rx: usize) -> bool {
    let f: extern "C" fn() -> u32 = std::mem::transmute(rx);
    let ok = (1..9u32).all(|k| {
        // mov eax, k; ret
        let c = 0xc300_0000_00b8 | (k as u64 * 0x0101_0101) << 8;
        std::ptr::write_volatile(rw as *mut u64, c);
        // (what was written at one address and runs at another one is certain to be seen after this)
        std::arch::x86_64::__cpuid(0);
        (0..3).all(|_| f() == k * 0x0101_0101)
    });
    std::ptr::write_volatile(rw as *mut u64, 0);
    ok
}
#[cfg(not(target_arch = "x86_64"))]
unsafe fn fresh(_: usize, _: usize) -> bool { true }
/// Reserve address space for `len` bytes of code, near `near` if there is room, and some more for shaders. Says why if the system
/// does not want that.
pub fn provide(len: usize, less: bool, near: usize) -> Result<(), &'static str> {
    unsafe {
        let all = len + ROOM;
        let fd = make(c"code", all)?;
        // constants are shorter if the code is not far from the libraries of the app
        let Some((rw, rx)) = twins(all, fd, run(fd, (near.max(len * 4) - len * 4) as *mut c_void, all, false)) else { close(fd); return Err("the system does not allow translated code"); };
        FD = fd;
        RW = rw;
        catch(8);
        catch(BUS);
        jit::provide(jit::Space { rw, rx, len, drop: drop_, traps: true }, less);
        shaders(rw + len, rx + len, ROOM);
    }
    Ok(())
}
/// Hear about a signal: BUS, 8 for arithmetic, 11 for tests
pub fn catch(sig: c_int) { unsafe { let a = Act { f: signal as *const () as usize, ..HEAR }; sigaction(sig, &a, std::ptr::null_mut()); } }
extern "C" fn signal(sig: c_int, info: *const u8, ctx: *mut c_void) {
    unsafe {
        let a = *(info.add(ADDRESS) as *const usize);
        if resume(ctx, if sig == 8 { 0 } else { a }) { return; }
        // nobody waits for it: the usual end
        sigaction(sig, &NONE, std::ptr::null_mut());
    }
}
/// A fault that is nobody's. True if execution goes on where somebody waits for it.
pub unsafe fn resume(ctx: *mut c_void, a: usize) -> bool {
    let (g, xmm) = registers(ctx);
    let mut r = trap::Regs { gp: GP.map(|k| *g.add(k)), ip: *g.add(16), flags: *g.add(17), xmm };
    if !trap::fault(&mut r, a as u64) { return false; }
    for (k, v) in GP.iter().zip(r.gp) { *g.add(*k) = v; }
    *g.add(16) = r.ip;
    *g.add(17) = r.flags;
    true
}

// ---- the same for code made from Java (dj in the core), in a place of its own ----
static mut DFD: c_int = -1;
static mut DRW: usize = 0;
fn ddrop(a: usize, n: usize, all: bool) {
    let (a, e) = (a & !4095, (a + n + 4095) & !4095);
    if e == a { return; }
    unsafe { away(DFD, DRW, a, e - a, all); }
}
/// `more`: so much address space stays free behind the code that can run, for files (`shelf`)
pub fn java(len: usize, more: usize) -> Result<tinydroid_core::dj::Space, &'static str> {
    unsafe {
        let fd = make(c"java", len)?;
        let bad = -1isize as *mut c_void;
        // nothing is there, and nobody may touch it (private, anonymous, no memory set aside)
        let all = mmap(std::ptr::null_mut(), len + more, 0, SPACE, -1, 0);
        let Some((rw, rx)) = twins(len, fd, if all == bad { bad } else { run(fd, all, len, true) }) else { close(fd); return Err("the system does not allow translated code"); };
        DFD = fd;
        DRW = rw;
        Ok(tinydroid_core::dj::Space { rw, rx, len, more, drop: ddrop })
    }
}
/// A file with code comes to this address, where there is `room`: how long it is. Its pages can be read and executed, and nobody writes them.
pub fn shelf(p: &str, at: usize, room: usize) -> Option<usize> {
    use std::os::fd::AsRawFd;
    let f = std::fs::File::open(p).ok()?;
    let n = f.metadata().ok()?.len() as usize;
    if n == 0 || n > room { return None; }
    if unsafe { mmap(at as *mut c_void, n, 5, 0x12, f.as_raw_fd(), 0) } == at as *mut c_void { return Some(n); }
    // (it may lie where nothing can be executed)
    unshelf(at, n);
    None
}
/// Its pages need not be in memory: whoever wants one gets it again.
pub fn rest(at: usize, n: usize) { unsafe { madvise(at as *mut c_void, n, 4); } }
pub fn unshelf(at: usize, n: usize) { unsafe { mmap(at as *mut c_void, n, 0, SPACE | 0x10, -1, 0); } }

#[cfg(all(test, target_arch = "x86_64"))]
mod tests {
    /// Whatever `twins` chooses, code that changes runs as it was written last. (Under qemu-x86_64 it has to choose one address, on a processor two)
    #[test]
    fn code_that_changes() {
        unsafe {
            let fd = super::make(c"test", 65536).unwrap();
            let (rw, rx) = super::twins(65536, fd, super::run(fd, std::ptr::null_mut(), 65536, false)).expect("no place for code");
            println!("{} for code", if rw == rx { "one address" } else { "two addresses" });
            for at in [0, 4096, 40000] { assert!((0..50).all(|_| super::fresh(rw + at, rx + at)), "at {at}"); }
            super::munmap(rw as *mut _, 65536);
            if rx != rw { super::munmap(rx as *mut _, 65536); }
            super::close(fd);
        }
    }
}
