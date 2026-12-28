//! The claim of the device (crate::one) on macOS: two locks on a file of the system that every user can read and nobody can write or replace while the system runs, as it lies on the sealed
//! volume. The one of flock belongs to the open file and lasts over a change to the next app (`again`), which gets the open file; the one of fcntl only tells others the number of the process.
//! There are no containers here that would have another file of this name; a machine with a system of its own is another computer.
use crate::one::Claim;
use crate::os::sock;
use std::sync::Mutex;

/// The same for ever: a version that looks elsewhere would run beside this one
const FILE: &std::ffi::CStr = c"/System/Library/CoreServices/SystemVersion.plist";
/// What `keep` tells the process that follows: which of its open files that is. Whoever makes it up gets no lock by that.
const NAME: &str = "TINYDROID_CLAIM";
static HELD: Mutex<Option<i32>> = Mutex::new(None);
fn last() -> i32 { std::io::Error::last_os_error().raw_os_error().unwrap_or(5) }
fn node(s: &libc::stat) -> (i32, u64) { (s.st_dev, s.st_ino) }
fn here() -> Option<(i32, u64)> { unsafe { let mut s: libc::stat = std::mem::zeroed(); (libc::stat(FILE.as_ptr(), &mut s) == 0).then(|| node(&s)) } }
fn of(f: i32) -> Option<(i32, u64)> { unsafe { let mut s: libc::stat = std::mem::zeroed(); (libc::fstat(f, &mut s) == 0).then(|| node(&s)) } }
fn whole(kind: i32) -> libc::flock { libc::flock { l_type: kind as _, l_whence: libc::SEEK_SET as _, l_start: 0, l_len: 0, l_pid: 0 } }
/// Whoever has it already gets it again. 0, or why not
fn lock(f: i32) -> i32 { unsafe { if libc::flock(f, libc::LOCK_EX | libc::LOCK_NB) != 0 { return last(); } libc::fcntl(f, libc::F_SETLK, &whole(libc::F_RDLCK as i32)); 0 } }
pub fn claim() -> Claim {
    let mut held = HELD.lock().unwrap();
    // (EWOULDBLOCK has the same number as EAGAIN)
    let no = |e: i32| if e == libc::EAGAIN { Claim::Taken } else { Claim::Unknown(format!("{}: {}", FILE.to_string_lossy(), std::io::Error::from_raw_os_error(e))) };
    if let Some(f) = std::env::var(NAME).ok().and_then(|f| f.parse::<i32>().ok()).filter(|f| *f > 2 && of(*f).is_some() && of(*f) == here()) {
        std::env::remove_var(NAME);
        sock::alone(f);
        return match lock(f) { 0 => { *held = Some(f); Claim::Heir } e => no(e) };
    }
    let f = unsafe { libc::open(FILE.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
    if f < 0 { return no(last()); }
    match lock(f) { 0 => { *held = Some(f); Claim::New } e => { sock::close(f); no(e) } }
}
/// This process is about to replace itself, and keeps it.
pub fn keep() { if let Some(f) = *HELD.lock().unwrap() { crate::os::inherit(f); std::env::set_var(NAME, f.to_string()); } }
/// Is it still there?
pub fn look() -> bool { HELD.lock().unwrap().is_some_and(|f| of(f).is_some() && of(f) == here() && lock(f) == 0) }
/// The process that has it. (Not for the device itself: it would lose a lock by closing the file)
pub fn whose() -> Option<i32> {
    unsafe {
        let f = libc::open(FILE.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC);
        if f < 0 { return None; }
        let mut l = whole(libc::F_WRLCK as i32);
        let r = libc::fcntl(f, libc::F_GETLK, &mut l);
        sock::close(f);
        (r == 0 && l.l_type != libc::F_UNLCK as i16 && l.l_pid > 0).then_some(l.l_pid)
    }
}
/// Has the device started this process, with this same program? Or has a program of an app that it has started: all of them up to the device are this same program.
pub fn child() -> bool {
    let file = |p: i32| unsafe { let mut b = [0u8; 4096]; let n = libc::proc_pidpath(p, b.as_mut_ptr() as *mut _, b.len() as u32); (n > 0).then(|| b[..n as usize].to_vec()) };
    let parent = |p: &i32| unsafe { let mut i: libc::proc_bsdinfo = std::mem::zeroed(); let n = size_of_val(&i) as i32; (libc::proc_pidinfo(*p, libc::PROC_PIDTBSDINFO, 0, &raw mut i as *mut _, n) == n).then_some(i.pbi_ppid as i32) };
    let Some(me) = file(std::process::id() as i32) else { return false };
    let up: Vec<i32> = std::iter::successors(Some(std::os::unix::process::parent_id() as i32), parent).take_while(|p| *p > 1 && file(*p).as_ref() == Some(&me)).collect();
    !up.is_empty() && whose().is_some_and(|p| up.contains(&p))
}
