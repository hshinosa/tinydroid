//! Pictures of the device that go straight into the window of Tinydroid.app, and not through its page. This is the device's side; mac/glass.rs has the window's, and the memory that both
//! can see. The graphics card draws there (mac/gl.rs), and so does our own renderer, as long as something moves (`Sheets`).
//! For each picture sixteen bytes say which memory it is, through a pair of sockets that the device has from its start: TINYDROID_GLASS, "socket:name", which last when it starts itself again.
//! For each of them one byte comes back: k, that is done with; n, the window cannot use such memory, and then pictures go through the page as without this. If nobody sees the window the k comes
//! when somebody does, and until then nothing is drawn.
//! For tests files stand in for that memory: then the name is a folder (tests/jendela.js).
use std::cell::Cell;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tinydroid_core::gfx::fit::turn;
use tinydroid_core::gfx::geom::IRect;
use tinydroid_core::vm::Sheets as Room;
#[cfg(target_os = "macos")]
use super::mac::glass::Mem;
#[cfg(not(target_os = "macos"))]
use files::Mem;

/// The way to the window; None: there is no such window, or it could do nothing with it
static LINE: OnceLock<Option<UnixStream>> = OnceLock::new();
static SHUT: AtomicBool = AtomicBool::new(false);
/// What the window shows: 0 nobody knows, 1 our pictures, 2 the page. Did the last picture go through the page? Does the page lack something?
static SHOWS: AtomicU8 = AtomicU8::new(0);
static PAGE: AtomicBool = AtomicBool::new(false);
static BEHIND: AtomicBool = AtomicBool::new(false);
/// How often the window has let go of all memory
static ROUND: AtomicU32 = AtomicU32::new(1);
/// Words that went to the window, and answers. The number of the memory that it had to show last
static SENT: AtomicU32 = AtomicU32::new(0);
static SEEN: AtomicU32 = AtomicU32::new(0);
static LAST: AtomicU32 = AtomicU32::new(0);
pub fn name() -> Option<String> { Some(std::env::var("TINYDROID_GLASS").ok()?.split_once(':')?.1.into()) }
fn line() -> Option<&'static UnixStream> { LINE.get_or_init(|| { if cfg!(not(any(target_os = "macos", feature = "trace"))) { return None; } let f = std::env::var("TINYDROID_GLASS").ok()?.split_once(':')?.0.parse().ok()?; let s = unsafe { UnixStream::from_raw_fd(f) }; s.peer_addr().ok()?; let _ = s.set_nonblocking(true); Some(s) }).as_ref().filter(|_| !SHUT.load(Relaxed)) }
fn tell(w: [u32; 4]) -> bool { let Some(mut l) = line() else { return false }; let b: Vec<u8> = w.iter().flat_map(|v| v.to_le_bytes()).collect(); /* (a window that does not listen for so long that nothing goes in any more is missing nothing) */ let ok = l.write(&b).is_ok_and(|n| n == 16); if ok { SENT.fetch_add(1, Relaxed); } ok }
/// Can pictures go there?
pub fn there() -> bool {
    let Some(mut l) = line() else { return false };
    let mut b = [0u8; 64];
    loop {
        match l.read(&mut b) {
            Ok(n) if n > 0 && !b[..n].contains(&b'n') => { /* (some may be for the process before) */ SEEN.store((SEEN.load(Relaxed) + n as u32).min(SENT.load(Relaxed)), Relaxed); }
            Ok(_) => { eprintln!("glass: the window can't show them"); SHUT.store(true, Relaxed); return false; }
            Err(_) => return true,
        }
    }
}
/// How many of them the window has not answered yet
fn away() -> u32 { SENT.load(Relaxed).saturating_sub(SEEN.load(Relaxed)) }
/// The card shows its pictures there by itself, and the window has not answered for so many that nobody can see it.
pub fn full() -> bool { SHOWS.load(Relaxed) == 1 && there() && away() > 7 }
/// A picture is about to go through the page. `all`: the page has everything then
pub fn page(all: bool) { PAGE.store(true, Relaxed); if all { BEHIND.store(false, Relaxed); } }
/// The page has shown all that it got. True: the window shows it from now on.
fn paged() -> bool {
    if !PAGE.load(Relaxed) || BEHIND.load(Relaxed) || SHOWS.load(Relaxed) == 2 || !tell([0; 4]) { return false; }
    SHOWS.store(2, Relaxed);
    ROUND.fetch_add(1, Relaxed);
    true
}

/// One piece of memory
pub struct Pane { m: Mem, /* the round in which the window got it, and which picture was in it last */ sent: Cell<u32>, no: Cell<u32> }
impl Pane {
    pub fn new(w: i32, h: i32) -> Option<Pane> { Some(Pane { m: Mem::new(w, h)?, sent: Cell::new(0), no: Cell::new(0) }) }
    #[cfg(target_os = "macos")]
    pub fn surface(&self) -> super::mac::objc::Id { self.m.s }
    /// Does somebody look at it?
    pub fn used(&self) -> bool { self.m.used() }
    /// `up`: the first line is the uppermost one. The card has them the other way round.
    pub fn show(&self, w: i32, h: i32, up: bool) -> bool {
        let (r, mut what) = (ROUND.load(Relaxed), 1 | (up as u32) << 2);
        if self.sent.get() != r { if let Err(e) = self.m.give() { eprintln!("glass: {e}"); SHUT.store(true, Relaxed); return false; } what |= 2; }
        if !tell([what, self.m.id, w as u32, h as u32]) { return false; }
        self.sent.set(r);
        self.no.set(SENT.load(Relaxed));
        PAGE.store(false, Relaxed);
        BEHIND.store(true, Relaxed);
        SHOWS.store(1, Relaxed);
        LAST.store(self.m.id, Relaxed);
        true
    }
}

/// How long pictures stay in such memory when nothing moves any more: then the page gets the last one, and all of it is given back
const STILL: Duration = Duration::from_millis(1500);
/// How many pictures the window may have to itself: what it has not seen by the time of the next one nobody will.
const AHEAD: u32 = 2;
/// The pictures of our own renderer. Each is drawn into memory that nobody looks at; what is as it was comes from the last one (fw/view.rs).
#[derive(Default)]
pub struct Sheets { l: Vec<Pane>, now: usize, size: (i32, i32), /* is there a picture in `now`? */ whole: bool, /* when something moved last */ need: Option<Instant>, open: bool, asked: bool,
    /// for the log: how many, and how many of them wanted new memory
    pub count: (u32, u32) }
impl Sheets {
    pub fn on(&self) -> bool { !self.l.is_empty() }
    /// Is there room for another picture?
    pub fn free(&self) -> bool { !there() || away() < AHEAD }
    /// The socket to wake us, while there is no room
    pub fn sock(&self) -> Option<i32> { if there() && away() >= AHEAD { line().map(|l| l.as_raw_fd()) } else { None } }
    /// Nothing moves: then the page does it, which wants only what has changed. `may`: ask this before the first one of a movement
    pub fn room(&mut self, w: i32, h: i32, moving: bool, may: impl Fn() -> bool) -> Option<Room> {
        if self.size != (w, h) { self.clear(); self.size = (w, h); }
        if !there() || self.l.is_empty() && !(moving && may()) { self.clear(); return None; }
        // the card may have drawn since then
        if self.whole && LAST.load(Relaxed) != self.l[self.now].m.id { self.whole = false; }
        if moving { self.need = Some(Instant::now()); }
        let (seen, now) = (SEEN.load(Relaxed), self.now);
        let old = |k: &usize| self.l[*k].no.get();
        let k = (0..self.l.len()).filter(|k| *k != now && old(k) <= seen && !self.l[*k].used()).min_by_key(old);
        // four are enough for one on the monitor, one on its way there, one with the window and this one
        let k = match k { Some(k) => k, None if self.l.len() < 4 => { let Some(p) = Pane::new(w, h) else { self.clear(); return None }; self.l.push(p); self.count.1 += 1; self.l.len() - 1 } None => (0..self.l.len()).filter(|k| *k != now).min_by_key(old)? };
        let (to, stride) = self.l[k].m.open(true)?;
        let last = if self.whole { self.l[now].m.open(false).map(|l| l.0 as *const u8) } else { None };
        (self.open, self.whole) = (last.is_some(), last.is_some());
        self.l.swap(k, 0);
        self.now = if now == 0 { k } else if now == k { 0 } else { now };
        Some(Room { to, last, stride, turned: true })
    }
    /// The picture is whole.
    pub fn there(&mut self) {
        self.l[0].m.shut(true);
        if std::mem::take(&mut self.open) { self.l[self.now].m.shut(false); }
        self.now = 0;
        self.whole = self.l[0].show(self.size.0, self.size.1, true);
        self.count.0 += 1;
    }
    pub fn clear(&mut self) { *self = Sheets { size: self.size, asked: self.asked, count: self.count, ..Default::default() }; }
    /// What the page gets now is newer than what is here.
    pub fn old(&mut self) { self.whole = false; }
    /// The page has shown what it got.
    pub fn paged(&mut self) { if paged() { self.clear(); } }
    /// Has nothing moved for a while? Then `page` gets the lines of the last picture, some at a time.
    pub fn rest(&mut self, page: &mut dyn FnMut(&IRect, &IRect, &[u8], usize)) {
        if self.l.is_empty() || PAGE.load(Relaxed) || self.need.is_some_and(|n| n.elapsed() < STILL) { return; }
        // (a window that nobody sees has not answered: it keeps its picture)
        if there() && away() > 0 { return; }
        // the graphics card has gone on instead of us
        if !self.whole || LAST.load(Relaxed) != self.l[self.now].m.id { return self.clear(); }
        let (w, h) = self.size;
        let Some((p, stride)) = self.l[self.now].m.open(false) else { return self.clear() };
        let (all, n) = (IRect::new(0, 0, w, h), w as usize * 4);
        let mut b = vec![0u8; n * 64];
        for t in (0..h).step_by(64) {
            let part = IRect::new(0, t, w, (t + 64).min(h));
            for y in t..part.b { unsafe { turn(p.add(y as usize * stride), b[(y - t) as usize * n..].as_mut_ptr(), w as usize); } }
            page(&all, &part, &b[..n * part.h() as usize], n);
        }
        self.l[self.now].m.shut(false);
    }
    /// The last pictures are lost, or the page has only a part of what is to be seen: does it want all of it? Said once.
    pub fn lost(&mut self) -> bool { let l = BEHIND.load(Relaxed) && (PAGE.load(Relaxed) || !there()); if !l { self.asked = false; } else if SHUT.load(Relaxed) { self.clear(); } l && !std::mem::replace(&mut self.asked, true) }
    /// Nothing more happens by itself: how long may we sleep?
    pub fn until(&self) -> u64 { match self.need { Some(n) if self.on() && !PAGE.load(Relaxed) && away() == 0 => STILL.saturating_sub(n.elapsed()).as_nanos() as u64 + 1_000_000, _ => u64::MAX } }
}

#[cfg(not(target_os = "macos"))]
mod files {
    use super::*;
    /// A file instead of a surface: lines of BGRA from top to bottom
    pub struct Mem { pub id: u32, p: *mut u8, n: usize, stride: usize, at: String }
    impl Mem {
        pub fn new(w: i32, h: i32) -> Option<Mem> {
            static N: AtomicU32 = AtomicU32::new(0);
            let id = std::process::id() << 10 | N.fetch_add(1, Relaxed) & 1023;
            // (lines have a little more than their pixels, as those of a surface may)
            let (at, stride) = (format!("{}/{id}", name()?), w as usize * 4 + 64);
            let n = stride * h as usize;
            let f = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&at).ok()?;
            f.set_len(n as u64).ok()?;
            let p = unsafe { libc::mmap(std::ptr::null_mut(), n, 3, libc::MAP_SHARED, f.as_raw_fd(), 0) };
            if p == libc::MAP_FAILED { return None; }
            Some(Mem { id, p: p as *mut u8, n, stride, at })
        }
        pub fn used(&self) -> bool { false }
        pub fn give(&self) -> Result<(), String> { Ok(()) }
        pub fn open(&self, _write: bool) -> Option<(*mut u8, usize)> { Some((self.p, self.stride)) }
        pub fn shut(&self, _write: bool) {}
    }
    impl Drop for Mem { fn drop(&mut self) { unsafe { libc::munmap(self.p as *mut _, self.n); } let _ = std::fs::remove_file(&self.at); } }
}
