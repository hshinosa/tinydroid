//! The thread that looks where the hands are (core/src/a64/prof.rs), every 2 ms. On macOS it holds each of them still for a moment and reads its registers. Nothing is
//! locked or allocated while one stands still, as it may have the lock of that. On Linux it sends a signal, after which the system goes on with what the thread was doing.
use tinydroid_core::a64::prof;
use std::sync::atomic::{AtomicU64, Ordering::*};
use std::time::Duration;

/// The threads of the hands, as the system names them; 0: there is none
static HANDS: [AtomicU64; prof::PLACES] = [const { AtomicU64::new(0) }; prof::PLACES];
const EVERY: Duration = Duration::from_millis(2);

/// To be called by the first hand, before the app runs.
pub fn start() {
    prof::start();
    catch();
    greet(0);
    tinydroid_core::hands::greet(greet);
    let r = std::thread::Builder::new().name("profile".into()).stack_size(256 << 10).spawn(|| loop {
        std::thread::sleep(EVERY);
        for (k, h) in HANDS.iter().enumerate() { let t = h.load(Acquire); if t != 0 { look(k, t); } }
        // (a signal is heard a moment later; its sample is for the next beat then)
        prof::beat();
    });
    if let Err(e) = r { eprintln!("profile: {e}"); }
}
/// (threads that draw and helpers have numbers of their own behind those of the hands)
fn greet(k: usize) { if k < tinydroid_core::a64::jit::HANDS { HANDS[k].store(myself(), Release); } }

#[cfg(target_os = "macos")]
mod os {
    extern "C" {
        fn pthread_self() -> usize;
        fn pthread_mach_thread_np(t: usize) -> u32;
        fn thread_suspend(t: u32) -> i32;
        fn thread_resume(t: u32) -> i32;
        /// flavor 4: the registers of an x86-64 thread, 21 words of 64 bits, `n` counted in words of 32
        fn thread_get_state(t: u32, flavor: i32, state: *mut u64, n: *mut u32) -> i32;
    }
    pub fn catch() {}
    pub fn myself() -> u64 { unsafe { pthread_mach_thread_np(pthread_self()) as u64 } }
    pub fn look(k: usize, t: u64) {
        unsafe {
            let (mut s, mut n) = ([0u64; 21], 42u32);
            if thread_suspend(t as u32) != 0 { return; }
            if thread_get_state(t as u32, 4, s.as_mut_ptr(), &mut n) == 0 { super::prof::caught(k, s[16]); }
            thread_resume(t as u32);
        }
    }
}
#[cfg(not(target_os = "macos"))]
mod os {
    use std::ffi::c_void;
    #[repr(C)]
    struct Act { f: usize, mask: [u64; 16], flags: i32, restorer: usize }
    extern "C" {
        fn pthread_self() -> usize;
        fn pthread_kill(t: usize, sig: i32) -> i32;
        fn sigaction(sig: i32, new: *const Act, old: *mut Act) -> i32;
    }
    const SIGPROF: i32 = 27;
    extern "C" fn heard(_: i32, _: *const u8, ctx: *mut c_void) {
        // where execution goes on: behind 40 bytes of the context, the seventeenth register
        let ip = unsafe { *((ctx as usize + 40 + 16 * 8) as *const u64) };
        super::prof::caught(tinydroid_core::a64::jit::me(), ip);
    }
    // SA_SIGINFO, and the call that was interrupted begins again
    pub fn catch() { unsafe { let a = Act { f: heard as *const () as usize, mask: [0; 16], flags: 4 | 0x1000_0000, restorer: 0 }; sigaction(SIGPROF, &a, std::ptr::null_mut()); } }
    pub fn myself() -> u64 { unsafe { pthread_self() as u64 } }
    // (the hands stay until the process ends)
    pub fn look(_: usize, t: u64) { unsafe { pthread_kill(t as usize, SIGPROF); } }
}
use os::*;
