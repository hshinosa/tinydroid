//! What is different on macOS, for Intel Macs. It is compiled and linked on Linux (docs/building.md) and has run on one Mac, with macOS 15.7, for as long as tests/macos.sh takes. What it says
//! about macOS is what its manuals and sources say.
pub mod blue;
pub mod gl;
pub mod glass;
pub mod note;
pub mod objc;
pub mod one;
pub mod page;
pub mod place;
pub mod window;
use libc::{c_int, c_void};
use tinydroid_core::vfs::{O_CREAT, O_EXCL, O_TRUNC};

/// Error numbers as Linux has them, which is what the guest and the rest of the program know. Up to 34 they are the same, but for 11.
pub fn error(e: i32) -> i32 {
    match e {
        libc::EDEADLK => 35, libc::EAGAIN => 11, libc::EINPROGRESS => 115, libc::EALREADY => 114, libc::ENOTSOCK => 88, libc::EDESTADDRREQ => 89, libc::EMSGSIZE => 90, libc::EPROTOTYPE => 91,
        libc::ENOPROTOOPT => 92, libc::EPROTONOSUPPORT => 93, libc::ENOTSUP | libc::EOPNOTSUPP => 95, libc::EPFNOSUPPORT => 96, libc::EAFNOSUPPORT => 97, libc::EADDRINUSE => 98,
        libc::EADDRNOTAVAIL => 99, libc::ENETDOWN => 100, libc::ENETUNREACH => 101, libc::ENETRESET => 102, libc::ECONNABORTED => 103, libc::ECONNRESET => 104, libc::ENOBUFS => 105,
        libc::EISCONN => 106, libc::ENOTCONN => 107, libc::ETIMEDOUT => 110, libc::ECONNREFUSED => 111, libc::ELOOP => 40, libc::ENAMETOOLONG => 36, libc::EHOSTDOWN => 112,
        libc::EHOSTUNREACH => 113, libc::ENOTEMPTY => 39, libc::EDQUOT => 122, libc::ESTALE => 116, libc::ENOLCK => 37, libc::ENOSYS => 38, libc::EOVERFLOW => 75, libc::ECANCELED => 125,
        libc::EILSEQ => 84, e @ 0..=34 => e, _ => 5,
    }
}
/// How to open a file: reading and writing have the same numbers, the others do not.
pub fn how(f: i32) -> i32 { f & 3 | if f & O_CREAT != 0 { libc::O_CREAT } else { 0 } | if f & O_EXCL != 0 { libc::O_EXCL } else { 0 } | if f & O_TRUNC != 0 { libc::O_TRUNC } else { 0 } }
/// mmap with the flags of Linux: shared, private, at this very place (0x10), of nobody (0x20), only where nothing is (0x10_0000)
pub unsafe fn mmap(a: *mut c_void, n: usize, prot: c_int, flags: c_int, fd: c_int, o: i64) -> *mut c_void {
    let only = flags & 0x10_0000 != 0;
    let f = flags & 3 | if flags & 0x10 != 0 && !only { libc::MAP_FIXED } else { 0 } | if flags & 0x20 != 0 { libc::MAP_ANON } else { 0 } | libc::MAP_NORESERVE;
    let p = libc::mmap(a, n, prot, f, fd, o);
    // the system takes the address for a wish, and goes elsewhere if something is there
    if only && p != libc::MAP_FAILED && p != a { libc::munmap(p, n); *libc::__error() = libc::EEXIST; return libc::MAP_FAILED; }
    p
}
/// Private memory of nobody is full of zeros again and costs nothing. MADV_DONTNEED only does something like that on Linux: here the contents may come back.
pub unsafe fn empty(a: usize, n: usize, prot: c_int) -> bool { libc::mmap(a as *mut _, n, prot, libc::MAP_PRIVATE | libc::MAP_ANON | libc::MAP_NORESERVE | libc::MAP_FIXED, -1, 0) != libc::MAP_FAILED }

extern "C" {
    static mach_task_self_: u32;
    #[allow(clippy::too_many_arguments)]
    fn mach_vm_remap(to: u32, at: *mut u64, n: u64, mask: u64, flags: c_int, from: u32, a: u64, copy: c_int, now: *mut c_int, most: *mut c_int, heirs: u32) -> c_int;
}
/// mremap: `f` is 1 if it may go elsewhere, 3 if it has to go to `t`. The pages themselves move. What a mapping gets at its end is memory of nobody, also behind that of a file.
pub unsafe fn mremap(a: *mut c_void, o: usize, n: usize, f: c_int, t: usize) -> *mut c_void {
    let fail = |e| { *libc::__error() = e; libc::MAP_FAILED };
    if f & 2 == 0 {
        if n < o { libc::munmap(a.byte_add(n), o - n); }
        if n <= o { return a; }
        if f & 1 == 0 { return fail(libc::ENOMEM); }
    }
    let to = libc::mmap(t as *mut _, n, 3, libc::MAP_PRIVATE | libc::MAP_ANON | libc::MAP_NORESERVE | if f & 2 != 0 { libc::MAP_FIXED } else { 0 }, -1, 0);
    if to == libc::MAP_FAILED { return to; }
    let (mut at, mut now, mut most) = (to as u64, 0, 0);
    // over what is there now, and not a copy; heirs of this process get one
    if mach_vm_remap(mach_task_self_, &mut at, o.min(n) as u64, 0, 0x4000, mach_task_self_, a as u64, 0, &mut now, &mut most, 1) != 0 { libc::munmap(to, n); return fail(libc::ENOMEM); }
    if n > o && now & 3 != 3 { libc::mprotect(to.byte_add(o), n - o, now & 3); }
    libc::munmap(a, o);
    to
}
fn used() -> libc::rusage_info_v4 { unsafe { let mut u: libc::rusage_info_v4 = std::mem::zeroed(); if libc::proc_pid_rusage(libc::getpid(), libc::RUSAGE_INFO_V4, &raw mut u as *mut _) != 0 { u = std::mem::zeroed(); } u } }
/// Bytes that this process has made the system write to a disk
pub fn written() -> u64 { used().ri_diskio_byteswritten }
/// The most that this process had for itself at any time, in KiB
pub fn most() -> u64 { used().ri_lifetime_max_phys_footprint >> 10 }
/// Resident, for itself (the "Memory" of the Activity Monitor, which also counts what the system has packed or moved to a disk) and the same again, as only that cannot be released, and pages that
/// are only resident, which are those of files; in KiB
pub fn usage() -> (u64, u64, u64, u64) { let u = used(); let (r, own) = (u.ri_resident_size >> 10, u.ri_phys_footprint >> 10); (r, own, own, r.saturating_sub(own)) }
/// The numbers in code.rs, which has no libc, against what libc says
#[cfg(target_arch = "x86_64")]
const _: () = {
    use std::mem::offset_of;
    assert!(offset_of!(libc::ucontext_t, uc_mcontext) == 48 && offset_of!(libc::siginfo_t, si_addr) == 24 && size_of::<libc::sigaction>() == 16 && offset_of!(libc::sigaction, sa_mask) == 8);
    assert!(offset_of!(libc::__darwin_mcontext64, __ss) == 16 && offset_of!(libc::__darwin_mcontext64, __fs) + offset_of!(libc::__darwin_x86_float_state64, __fpu_xmm0) == 352);
    assert!(offset_of!(libc::__darwin_x86_thread_state64, __rbx) == 8 && offset_of!(libc::__darwin_x86_thread_state64, __rdi) == 32 && offset_of!(libc::__darwin_x86_thread_state64, __rsp) == 56);
    assert!(offset_of!(libc::__darwin_x86_thread_state64, __r8) == 64 && offset_of!(libc::__darwin_x86_thread_state64, __rip) == 128 && offset_of!(libc::__darwin_x86_thread_state64, __rflags) == 136);
    assert!(libc::SIGBUS == 10 && libc::SA_SIGINFO == 0x40 && libc::SA_NODEFER == 0x10 && libc::MAP_ANON | libc::MAP_NORESERVE | libc::MAP_PRIVATE == 0x1042 && libc::MAP_FIXED == 0x10);
};
