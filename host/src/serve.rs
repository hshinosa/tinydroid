//! The screen in a browser window on this computer. One listener, one viewer,
//! nothing blocks, and both descriptors survive the switch to another app.
use tinydroid_core::gfx::geom::IRect;
use tinydroid_core::machine::*;
use tinydroid_core::{lang, tr};
use std::io::Write;
use std::net::*;
#[cfg(unix)]
use std::os::fd::*;
#[cfg(windows)]
use std::os::windows::io::*;
use crate::os::sock::{self, Sock};
#[cfg(unix)]
pub fn raw(s: &impl AsRawFd) -> Sock { s.as_raw_fd() }
#[cfg(windows)]
pub fn raw(s: &impl AsRawSocket) -> Sock { s.as_raw_socket() as Sock }
/// A socket that came from the process before
#[cfg(unix)]
pub unsafe fn back<T: FromRawFd>(s: &str) -> Option<T> { Some(T::from_raw_fd(s.parse().ok()?)) }
#[cfg(windows)]
pub unsafe fn back<T: FromRawSocket>(s: &str) -> Option<T> { Some(T::from_raw_socket(crate::os::sock::adopt(s.parse().ok()?) as _)) }

/// `data`: the storage folder, for files that are dropped on the page. `open`: an app that came that way.
/// `asked`: what is wanted of its camera and so on just now: a page that comes later has to know it, too.
/// `own`: the page is in a window that belongs to this program (unix/mac/window.rs), which has brought files into the storage folder itself.
pub struct Serve { #[cfg(unix)] glass: crate::os::glass::Sheets, way: std::cell::Cell<Way>, asked: Vec<String>, l: TcpListener, c: Option<Client>, pub data: String, pub open: Option<String>, pub own: bool }
/// A file on its way in: what is there so far, where it goes, and how many bytes are missing
struct Gift { f: std::fs::File, part: String, dir: String, name: String, left: u64 }
/// `busy`: so many parts of the picture are on their way to the window; `new`: it has not got any yet
struct Client { gift: Option<Gift>, s: TcpStream, up: bool, sound: bool, /* its browser has Bluetooth */ blue: bool, inp: Vec<u8>, /* a message whose end has not come yet */ part: Option<(u8, Vec<u8>)>, out: Vec<u8>, busy: u32, new: bool, /* when it got the last picture */ sent: Option<std::time::Instant>, /* it has had a whole one of this size */ size: (i32, i32) }
/// How many, ns altogether, ns at most
type Took = (u32, u64, u64);
#[derive(Default, Clone, Copy)]
struct Way { ok: Took, late: Took, bytes: u64 }
/// The longest message that the page may send: a picture of its camera
const LONGEST: usize = 16 << 20;
fn sha1(d: &[u8]) -> Vec<u8> { let mut h = tinydroid_core::crypto::Hash::new(tinydroid_core::crypto::SHA1); h.update(d); h.finish() }
fn b64(d: &[u8]) -> String { let a = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"; d.chunks(3).map(|c| { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; (0..4).map(|i| if i <= c.len() { a[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }).collect::<String>() }).collect() }
impl Client {
    fn new(s: TcpStream, up: bool) -> Client { let _ = s.set_nonblocking(true); let _ = s.set_nodelay(true); Client { gift: None, s, up, sound: false, blue: false, inp: vec![], part: None, out: vec![], busy: 0, new: true, sent: None, size: (0, 0) } }
    fn send(&mut self, op: u8, d: &[u8]) { self.piece(op, d, true) }
    /// A message can come in pieces: the first one says what it is, the others are 0.
    fn piece(&mut self, op: u8, d: &[u8], last: bool) {
        self.out.push(if last { 0x80 } else { 0 } | op);
        match d.len() { n if n < 126 => self.out.push(n as u8), n if n < 65536 => { self.out.push(126); self.out.extend((n as u16).to_be_bytes()); } n => { self.out.push(127); self.out.extend((n as u64).to_be_bytes()); } }
        self.out.extend_from_slice(d);
    }
    /// False when the connection is over.
    fn flow(&mut self) -> bool {
        let mut b = [0u8; 16384];
        // not through `std`: what waits in `out` may be locked by cold.rs, and the system does not open it
        let h = raw(&self.s);
        loop { match sock::recv(h, &mut b, false) { Ok((0, _)) => return false, Ok((n, _)) => self.inp.extend_from_slice(&b[..n]), Err(11) => break, Err(4) => {} Err(_) => return false } }
        while !self.out.is_empty() { match sock::send(h, &self.out) { Ok(0) => return false, Ok(n) => { self.out.drain(..n); } Err(11) => break, Err(4) => {} Err(_) => return false } }
        true
    }
    /// Answers plain requests and turns one into a web socket.
    fn hello(&mut self) -> bool {
        let e = match self.inp.windows(4).position(|w| w == b"\r\n\r\n") { Some(e) => e, None => return self.inp.len() < 16384 };
        let q = String::from_utf8_lossy(&self.inp[..e]).into_owned();
        self.inp.drain(..e + 4);
        let get = |k: &str| q.lines().find_map(|l| { let (n, v) = l.split_once(':')?; if n.eq_ignore_ascii_case(k) { Some(v.trim().to_string()) } else { None } }).unwrap_or_default();
        let host = get("Host");
        // only pages of this very server may look at the screen
        let local = matches!(host.rsplit_once(':').map_or(host.as_str(), |x| x.0), "localhost" | "127.0.0.1" | "[::1]");
        if local && q.starts_with("GET /ws ") && get("Origin") == format!("http://{host}") {
            let k = b64(&sha1(format!("{}258EAFA5-E914-47DA-95CA-C5AB0DC85B11", get("Sec-WebSocket-Key")).as_bytes()));
            self.out.extend(format!("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {k}\r\n\r\n").bytes());
            self.up = true;
        } else {
            let (st, b) = if local && q.starts_with("GET / ") { ("200 OK", lang::page(include_str!("serve.html"))) } else { ("404 Not Found", String::new()) };
            self.out.extend(format!("HTTP/1.1 {st}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\r\n{b}", b.len()).bytes());
        }
        true
    }
    /// The next message. Long ones can come in pieces, and between them short ones about the connection.
    fn next(&mut self) -> Option<(u8, Vec<u8>)> {
        loop {
            let (last, op, d) = self.frame()?;
            if op >= 8 { return Some((op, d)); }
            match &mut self.part {
                Some(p) if op == 0 => { if p.1.len() + d.len() > LONGEST { return Some((8, vec![])); } p.1.extend(d); }
                p => *p = Some((op, d)),
            }
            if last { return self.part.take(); }
        }
    }
    fn frame(&mut self) -> Option<(bool, u8, Vec<u8>)> {
        let b = &self.inp;
        if b.len() < 6 { return None; }
        let (n, h) = match b[1] & 127 { 126 => (u16::from_be_bytes([b[2], b[3]]) as usize, 4), 127 if b.len() < 10 => return None, 127 => (u64::from_be_bytes(b[2..10].try_into().unwrap()).min(LONGEST as u64 + 1) as usize, 10), n => (n as usize, 2) };
        if n > LONGEST { return Some((true, 8, vec![])); }
        if b[1] & 128 == 0 || b.len() < h + 4 + n { return None; }
        let k: [u8; 4] = b[h..h + 4].try_into().unwrap();
        let r = (b[0] & 128 != 0, b[0] & 15, b[h + 4..h + 4 + n].iter().enumerate().map(|(i, x)| x ^ k[i % 4]).collect());
        self.inp.drain(..h + 4 + n);
        if self.inp.is_empty() && self.inp.capacity() > 1 << 16 { self.inp = vec![]; }
        Some(r)
    }
}
impl Gift {
    fn new(data: &str, size: u64, name: &str) -> Option<Gift> {
        let n: String = name.chars().map(|c| if c < ' ' || "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
        let n = n.trim().trim_start_matches('.').to_string();
        if n.is_empty() { return None; }
        let dir = format!("{data}/{}", if [".apk", ".xapk", ".apks", ".apkm"].iter().any(|x| n.to_lowercase().ends_with(x)) { "data/app" } else { "storage/emulated/0/Download" });
        let _ = std::fs::create_dir_all(&dir);
        let part = format!("{dir}/.{n}.part");
        Some(Gift { f: std::fs::File::create(&part).ok()?, part, dir, name: n, left: size })
    }
    /// All of it is there: give it its name. Returns that, and whether it is an app.
    fn done(self) -> Option<(String, bool)> {
        let Gift { f, part, dir, name, left } = self;
        drop(f);
        let app = dir.ends_with("/app");
        if left != 0 { let _ = std::fs::remove_file(part); return None; }
        let (a, z) = name.rsplit_once('.').map_or((name.clone(), String::new()), |x| (x.0.into(), format!(".{}", x.1)));
        let (mut n, mut k) = (name.clone(), 1);
        while !app && std::path::Path::new(&format!("{dir}/{n}")).exists() { n = format!("{a} ({k}){z}"); k += 1; }
        std::fs::rename(part, format!("{dir}/{n}")).ok()?;
        Some((n, app))
    }
}
impl Serve {
    pub fn new(port: u16) -> Result<Serve, String> { let l = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(|e| format!("port {port}: {e}"))?; let _ = l.set_nonblocking(true); Ok(Serve { #[cfg(unix)] glass: Default::default(), way: Default::default(), asked: vec![], l, c: None, data: String::new(), open: None, own: false }) }
    /// Descriptors for `resume`, which keep the window connected over the change to another app.
    pub fn keep(&self) -> Option<String> { let f = |s: Sock| { crate::os::inherit(s); s.to_string() }; let mut s = f(raw(&self.l)); if let Some(c) = &self.c { if c.up && c.out.is_empty() { s += &format!(",{},{}", f(raw(&c.s)), c.sound as i32 | (c.blue as i32) << 1); } } Some(s) }
    pub fn resume(s: &str) -> Option<Serve> { let v: Vec<&str> = s.split(',').collect(); unsafe { let l: TcpListener = back(v.first()?)?; let _ = l.set_nonblocking(true); crate::os::sock::alone(raw(&l)); Some(Serve { #[cfg(unix)] glass: Default::default(), way: Default::default(), asked: vec![], data: String::new(), open: None, own: false, l, c: v.get(1).and_then(|f| back(f)).map(|f| { crate::os::sock::alone(raw(&f)); let mut c = Client::new(f, true); let k: i32 = v.get(2).and_then(|x| x.parse().ok()).unwrap_or(0); c.sound = k & 1 != 0; c.blue = k & 2 != 0; c }) }) } }
    /// Sleep until something happens on a socket, at most `ns`.
    pub fn sleep(&self, ns: u64, more: Vec<(crate::os::sock::Sock, bool)>) {
        let mut l = more;
        l.push((raw(&self.l), false));
        if let Some(c) = &self.c { l.push((raw(&c.s), !c.out.is_empty())); }
        #[cfg(unix)]
        let ns = { l.extend(self.glass.sock().map(|s| (s, false))); ns.min(self.glass.until()) };
        crate::os::sock::wait(&l, ns);
    }
    /// Something to do was due in `ns`, and we come back after `took`. If nothing else has woken us, the difference is what the system makes us late by.
    pub fn woke(&self, ns: u64, took: u64) { if took >= ns { let mut w = self.way.get(); w.late = (w.late.0 + 1, w.late.1 + (took - ns), w.late.2.max(took - ns)); self.way.set(w); } }
    /// For the log (fw/ledger.rs): how pictures went since the last time
    pub fn way(&mut self) -> String {
        let w = self.way.take();
        let ms = |t: (u32, u64, u64)| format!("{:.1} ms, {:.0} at most", t.1 as f64 / 1e6 / t.0.max(1) as f64, t.2 as f64 / 1e6);
        let mut s = String::new();
        #[cfg(unix)]
        { let n = std::mem::take(&mut self.glass.count); if n.0 > 0 { s += &format!("; {} pictures straight into the window, {} new pieces of memory for them", n.0, n.1); } }
        if w.ok.0 > 0 { s += &format!("; the page has had {} pictures of {:.0} KB, its answer took {}", w.ok.0, w.bytes as f64 / 1024. / w.ok.0 as f64, ms(w.ok)); }
        if w.late.0 > 0 { s += &format!("; woken too late {} times by {}", w.late.0, ms(w.late)); }
        s
    }
    pub fn tell(&mut self, s: &str) { if let Some(c) = &mut self.c { if c.up { c.send(1, s.as_bytes()); } } }
    /// A line for its camera, its microphone and so on (core/src/fw/senses.rs)
    pub fn sense(&mut self, s: &str) { if s.starts_with("note ") { return self.note(s); } let known = |l: &String| l.split(' ').next() == s.split(' ').next(); self.asked.retain(|l| !known(l)); /* (what is said to a device by Bluetooth is for this moment, and a trembling is over soon) */ if !s.ends_with(" off") && !s.starts_with("gatt ") && !s.starts_with("buzz ") { self.asked.push(s.into()); } self.tell(&format!("sense {s}")); }
    /// Something about a notification: said once, and as long as the window is not there yet it waits, but not without end
    fn note(&mut self, s: &str) {
        if self.c.as_ref().is_some_and(|c| c.up && !c.new) { return self.tell(&format!("sense {s}")); }
        self.asked.push(s.into());
        if self.asked.iter().filter(|l| l.starts_with("note ")).count() > 25 { let i = self.asked.iter().position(|l| l.starts_with("note ")).unwrap(); self.asked.remove(i); }
    }
    /// Does somebody want to hear it? Browsers make no sound before the first click.
    pub fn listening(&self) -> bool { self.c.as_ref().map_or(false, |c| c.up && c.sound) }
    /// 48 kHz stereo. Pictures start with their width, sound starts with 0.
    pub fn hear(&mut self, pcm: &[i16]) {
        if let Some(c) = &mut self.c { if c.out.len() < 400_000 { let mut o = vec![0u8; 4]; o.extend(pcm.iter().flat_map(|v| v.to_le_bytes())); c.send(2, &o); c.flow(); } }
    }
    /// Input in, pixels out.
    pub fn pump(&mut self, m: &mut Machine) {
        while crate::os::sock::knock(raw(&self.l)) {
            let s = match self.l.accept() { Ok(x) => x.0, Err(_) => break };
            // a page load is answered at once and does not take the window away
            let mut n = Client::new(s, false);
            for _ in 0..200 { if !n.flow() { break; } if !n.up && !n.hello() { break; } if n.up || n.out.is_empty() && n.inp.is_empty() && { std::thread::sleep(std::time::Duration::from_millis(1)); false } { break; } }
            if n.up { self.c = Some(n); }
        }
        let c = match &mut self.c { Some(c) => c, None => return };
        if std::mem::take(&mut c.new) { c.send(1, format!("fps {}", m.vm.ext.fw.pulse.rate).as_bytes()); m.expose(IRect::new(0, 0, i32::MAX >> 1, i32::MAX >> 1)); /* an app asks what the device can do before the page answers */ if c.blue { m.sensed("bluetooth yes 0"); } /* whoever was there before is not needed any more */ c.send(1, b"sense"); for s in &self.asked { c.send(1, format!("sense {s}").as_bytes()); } self.asked.retain(|s| !s.starts_with("note ")); }
        let mut ok = c.flow();
        while let Some((op, d)) = c.next() {
            if op == 8 { ok = false; break; }
            // the first byte says what it is: 0 a piece of a file, 1 sound of its microphone, 2 a picture of its camera with width and height in front
            if op == 2 && d.first() == Some(&1) { m.heard(&d[4.min(d.len())..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>()); continue; }
            if op == 2 && d.first() == Some(&2) { if d.len() > 8 { let v = |i: usize| u16::from_le_bytes([d[i], d[i + 1]]) as usize; m.saw(v(4), v(6), &d[8..]); } c.send(1, b"seen"); continue; }
            if op == 2 {
                let d = &d[1.min(d.len())..];
                // a piece of a file; the page sends the next one when this one is written
                if let Some(g) = &mut c.gift { if d.len() as u64 <= g.left && g.f.write_all(d).is_ok() { g.left -= d.len() as u64; } }
                c.send(1, b"more");
                continue;
            }
            let s = String::from_utf8_lossy(&d).into_owned();
            let w: Vec<&str> = s.splitn(2, ' ').collect();
            let v: Vec<f32> = w.get(1).map_or(vec![], |x| x.split(' ').filter_map(|n| n.parse().ok()).collect());
            match (w[0], v.len()) {
                ("file", _) => { let (n, name) = w.get(1).and_then(|x| x.split_once(' ')).unwrap_or(("", "")); c.gift = n.parse().ok().and_then(|n| Gift::new(&self.data, n, name)); }
                ("sense", _) => { let l = w.get(1).unwrap_or(&""); if let Some(b) = l.strip_prefix("bluetooth ") { c.blue = b.starts_with("yes"); } m.sensed(l); }
                ("done", _) => { let r = c.gift.take().and_then(|g| g.done()); match r { Some((n, true)) => self.open = Some(format!("/data/app/{n}")), r => { tinydroid_core::fw::sysui::toast(&mut m.vm, &r.map_or(tr!("The file can't be copied").into(), |x| tr!("Copied to Downloads: {0}", x.0)), 5000); } } }
                ("open", _) if self.own => { let n = w.get(1).unwrap_or(&""); if !n.is_empty() && !n.starts_with('.') && !n.contains('/') { self.open = Some(format!("/data/app/{n}")); } }
                ("toast", _) if self.own => { tinydroid_core::fw::sysui::toast(&mut m.vm, w.get(1).unwrap_or(&""), 5000); }
                ("ok", _) => { c.busy = c.busy.saturating_sub(1); if let (0, Some(t)) = (c.busy, c.sent.take()) { let (t, w) = (t.elapsed().as_nanos() as u64, self.way.get_mut()); w.ok = (w.ok.0 + 1, w.ok.1 + t, w.ok.2.max(t)); } #[cfg(unix)] if c.busy == 0 { self.glass.paged(); } } ("sound", _) => c.sound = true, ("turn", _) => m.turn(""), ("meter", _) => m.tell("Ltinydroid/Setelan;", "meter(Ljava/lang/String;)V", ""), ("fps", 1) => m.fps(v[0] as u32), ("seen", 1) => m.seen(v[0] != 0.), ("t", 3) => m.touch(v[0] as i32, v[1], v[2]), ("w", 5) => m.wheel(v[0], v[1], v[2], v[3], v[4] != 0.), ("k", 3) => m.key(v[0] as i32, v[1] as i32, v[2] as i32), ("x", _) => m.text(w.get(1).unwrap_or(&"")), ("c", _) => m.compose(w.get(1).unwrap_or(&"")), _ => {} }
        }
        if !ok { if c.blue { m.sensed("bluetooth no page"); } self.c = None; }
        #[cfg(unix)]
        {
            if self.glass.lost() { m.expose(IRect::new(0, 0, i32::MAX >> 1, i32::MAX >> 1)); }
            if self.idle() { let mut g = std::mem::take(&mut self.glass); g.rest(&mut |all, part, px, stride| self.lines((all.r, all.b), all, part, px, stride)); self.glass = g; }
        }
    }
    /// Memory for a picture that goes straight into the window (os/glass.rs), if there is one that can do that. The page says how big the window has to be, so it has to have had one of that size.
    #[cfg(unix)]
    pub fn kept(&mut self, w: i32, h: i32, moving: bool) -> Option<tinydroid_core::vm::Sheets> {
        let (size, data) = (self.c.as_ref().map(|c| c.size), &self.data);
        if size != Some((w, h)) { self.glass.clear(); return None; }
        self.glass.room(w, h, moving, || !std::fs::read_to_string(format!("{data}/data/system/prefs")).is_ok_and(|p| p.lines().any(|l| l.trim() == "straight=0")))
    }
    #[cfg(unix)]
    pub fn there(&mut self) { self.glass.there(); }
    /// One picture on its way at a time: a slow window skips, it does not lag. Nobody there: nothing is drawn.
    pub fn ready(&self) -> bool {
        #[cfg(unix)]
        if self.glass.on() { return self.glass.free() && self.c.as_ref().is_some_and(|c| c.up && !c.new); }
        #[cfg(unix)]
        if crate::os::glass::full() { return false; }
        self.idle()
    }
    fn idle(&self) -> bool { self.c.as_ref().map_or(false, |c| c.up && c.busy == 0 && !c.new && c.out.is_empty()) }
    /// New lines, as runs of equal pixels and of others
    pub fn show(&mut self, screen: (i32, i32), all: &IRect, part: &IRect, px: &[u8], stride: usize) { #[cfg(unix)] self.glass.old(); self.lines(screen, all, part, px, stride) }
    fn lines(&mut self, screen: (i32, i32), all: &IRect, part: &IRect, px: &[u8], stride: usize) {
        let c = match &mut self.c { Some(c) => c, None => return };
        let whole = (all.l, all.t, all.r, all.b) == (0, 0, screen.0, screen.1);
        if whole { c.size = screen; } else if c.size != screen { c.size = (0, 0); }
        #[cfg(unix)]
        crate::os::glass::page(whole);
        let w = part.w() as usize;
        let short = stride < w * 4;
        let mut o: Vec<u8> = Vec::with_capacity(64 << 10);
        if part.t == all.t { for v in [screen.0, screen.1, all.l, all.t, all.w(), all.h()] { o.extend((v as u16).to_le_bytes()); } }
        let mut row = vec![0u32; w];
        for l in px.chunks_exact(stride) {
            for (x, v) in row.iter_mut().enumerate() { *v = if short { tinydroid_core::gfx::paint::from565(l[x * 2] as u32 | (l[x * 2 + 1] as u32) << 8) } else { u32::from_le_bytes(l[x * 4..x * 4 + 4].try_into().unwrap()) | 0xff00_0000 }; }
            let mut i = 0;
            while i < row.len() {
                let run = |i: usize| row[i..].iter().take_while(|v| **v == row[i]).count();
                let k = run(i);
                if k >= 3 { o.extend((k as u32).to_le_bytes()); o.extend(row[i].to_le_bytes()); i += k; continue; }
                let a = i;
                while i < row.len() && i - a < 0xffff { let k = run(i); if k >= 3 { break; } i += k; }
                o.extend((0x8000_0000 | (i - a) as u32).to_le_bytes());
                for v in &row[a..i] { o.extend(v.to_le_bytes()); }
            }
        }
        c.piece(if part.t == all.t { 2 } else { 0 }, &o, part.b == all.b);
        self.way.get_mut().bytes += o.len() as u64;
        if part.b == all.b { c.busy += 1; c.sent = Some(std::time::Instant::now()); }
        // what the system does not take at once would have to stay here: rather wait a moment
        for _ in 0..50 { if !c.flow() || c.out.len() < 128 << 10 { break; } crate::os::sock::wait(&[(raw(&c.s), true)], 4_000_000); }
        if c.out.is_empty() { c.out = vec![]; }
    }
}
