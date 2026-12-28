//! A camera, a microphone, a device with Bluetooth and so on that nobody needs to have, for the tests (TINYDROID_SENSES=1): colours whose place is known, a tone, a heart that beats, a place that moves to the east, and somebody who holds
//! the device upright, turns with it, and shakes it after a second. Otherwise all of them are those of the browser that shows the device (serve.html).
use tinydroid_core::machine::Machine;

#[derive(Default)]
pub struct Fake { eye: Option<(usize, usize, u64, u32)>, /* which picture is next, and when */ n: u64, next: u64, ear: bool, /* samples so far, and since when */ k: u64, since: u64, say: Vec<String>, /* since when it is asked for, and how often it has said something */ place: Option<(u64, u64)>, motion: Option<(u64, u64)>, blue: Blue }
pub fn wanted() -> bool { cfg!(feature = "trace") && std::env::var_os("TINYDROID_SENSES").is_some() }
impl Fake {
    pub fn ask(&mut self, cmd: &str) -> bool {
        let w: Vec<&str> = cmd.split(' ').collect();
        let f = |i: usize| w.get(i).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        match (w[0], w.get(1).copied().unwrap_or("")) {
            ("eye", "off") => self.eye = None,
            // (one size is refused, so that apps hear of that as well)
            ("eye", _) if f(2) == 960 => { self.eye = None; self.say.push("eye no NotAllowedError".into()); }
            ("eye", id) => { self.eye = Some((f(2) as usize & !1, f(3) as usize & !1, f(4).max(1), f(5) as u32)); self.next = 0; self.say.push(format!("eye ok {id}")); }
            ("ear", "on") => { (self.ear, self.k, self.since) = (true, 0, 0); self.say.push("ear ok".into()); }
            ("ear", _) => self.ear = false,
            ("place", v) => self.place = (v == "on").then_some((0, 0)),
            ("motion", v) => self.motion = (v == "on").then_some((0, 0)),
            ("bt" | "gatt", _) => self.blue.ask(&w),
            _ => {}
        }
        true
    }
    /// What is due by now. Returns when it wants to be called again, in ns.
    pub fn pump(&mut self, m: &mut Machine, now: u64) -> u64 {
        for s in std::mem::take(&mut self.say) { m.sensed(&s); }
        let mut wait = self.blue.pump(m, now);
        if let Some((w, h, fps, turn)) = self.eye {
            if now >= self.next { self.next = now + 1_000_000_000 / fps; m.saw(w, h, &picture(w, h, turn, self.n)); self.n += 1; }
            wait = wait.min(self.next - now);
        }
        if self.ear {
            if self.since == 0 { self.since = now; }
            let all = (now - self.since) * 48 / 1_000_000;
            if all >= self.k + 480 { let v: Vec<i16> = (self.k..all).map(|i| ((i as f64 * 440. * std::f64::consts::TAU / 48000.).sin() * 8000.) as i16).collect(); m.heard(&v); self.k = all; }
            wait = wait.min(10_000_000);
        }
        // twice a second 0.0001 degrees, eleven metres, further
        if let Some((since, n)) = &mut self.place {
            if *since == 0 { *since = now; }
            if now >= *since + *n * 500_000_000 {
                let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
                m.sensed(&format!("place at -6.2 {:.4} 5 10 22 90 {ms}", 106.8 + *n as f64 * 0.0001));
                *n += 1;
            }
            wait = wait.min((*since + *n * 500_000_000).saturating_sub(now));
        }
        // a quarter of a turn to the left each second
        if let Some((since, n)) = &mut self.motion {
            if *since == 0 { *since = now; }
            if now >= *since + *n * 50_000_000 {
                let (s, c) = (*n as f64 * 0.05 * std::f64::consts::FRAC_PI_4).sin_cos();
                let h = std::f64::consts::FRAC_1_SQRT_2;
                m.sensed(&format!("motion at {} {} {} {}", h * c, h * s, h * s, h * c));
                if *n == 20 { m.sensed("motion shake 1"); }
                *n += 1;
            }
            wait = wait.min((*since + *n * 50_000_000).saturating_sub(now));
        }
        wait
    }
}
/// A strap that counts heartbeats: what the page of --serve answers when somebody has chosen it there (java/tinydroid/Blue.java says how). Its services: the heart rate with a measurement that
/// comes by itself, the place where it sits, and a point where 1 begins to count anew and 9 ends the connection; the battery; and two of its own, of which
/// one gives back what was written. They are released only if somebody has named them.
#[derive(Default)]
struct Blue { up: bool, named: bool, late: bool, known: bool, /* what has been written there */ echo: String, /* the descriptor of the measurement, whether it comes, when, and how many */ cccd: String, next: u64, n: u32, said: Vec<String>, begun: bool }
const SIG: &str = "-0000-1000-8000-00805f9b34fb";
const OWN: &str = "c0de0001-7e57-4a11-9d2b-1f1e1d1c1b1a";
const LATE: &str = "c0de0009-7e57-4a11-9d2b-1f1e1d1c1b1a";
const NAME: &str = "Tinydroid%20Heart";
impl Blue {
    fn ask(&mut self, w: &[&str]) {
        let f = |i: usize| w.get(i).copied().unwrap_or("");
        if w[0] == "bt" {
            // somebody chooses it at once, if it is in the list
            let heart = format!("0000180d{SIG}");
            let fits = |x: &&str| *x == "*" || x.split(';').all(|p| p == format!("n={NAME}") || p == format!("s={heart}"));
            if f(1) == "scan" && w[6..].iter().any(|x| fits(x)) { self.named |= f(4).contains(OWN); self.late |= f(4).contains(LATE); self.said.push(format!("bt found dGVzdHM= {NAME} {} {}", f(5), !self.known as u8)); self.known = true; }
            return;
        }
        let (n, to) = (f(1), f(3) == "dGVzdHM=");
        let ok = |s: &str| format!("gatt {n} ok {s}");
        let no = |e: &str, why: &str| format!("gatt {n} no {e} {why}");
        let a = match f(2) {
            "open" if to => { self.up = true; ok("dGVzdHM= 0") }
            // (chosen again because the app knows it from another day)
            "open" if f(5) == NAME => { self.up = true; ok("dGVzdHM= 0") }
            "open" => no("NetworkError", "Connection%20Error"),
            "close" => { self.up = false; self.cccd.clear(); ok("") }
            "miss" => { let x = f(4) == LATE && !self.late; self.late |= x; ok(if x { "1" } else { "0" }) }
            _ if !to || !self.up => no("NetworkError", "GATT%20Server%20is%20disconnected."),
            "list" => ok(&format!("s1:0000180d{SIG} c3:00002a37{SIG}:16 d4:00002902{SIG} c6:00002a38{SIG}:2 c8:00002a39{SIG}:8 s9:0000180f{SIG} c11:00002a19{SIG}:2{}{}", if self.named { format!(" s12:{OWN} c14:c0de0002-7e57-4a11-9d2b-1f1e1d1c1b1a:14 d15:00002901{SIG}") } else { String::new() }, if self.late { format!(" s16:{LATE}") } else { String::new() })),
            "read" => match f(4) { "4" => ok(if self.cccd.is_empty() { "0000" } else { &self.cccd }), "6" => ok("01"), "11" => ok("57"), "14" => ok(if self.echo.is_empty() { "-" } else { &self.echo }), "15" => ok("4563686f"), _ => no("NotSupportedError", "GATT%20operation%20not%20permitted.") },
            "write" => match f(4) {
                "4" => { self.cccd = f(5).into(); self.next = 0; ok("") }
                "8" => { match f(5) { "09" => { self.up = false; self.cccd.clear(); self.said.push(format!("gatt {n} ok")); self.said.push("gatt gone dGVzdHM=".into()); return; } "01" => self.n = 0, _ => {} } ok("") }
                "14" if f(5).len() > 1024 => no("InvalidModificationError", "GATT%20Error%3A%20invalid%20attribute%20length."),
                "14" => { self.echo = f(5).into(); ok("") }
                _ => no("NotSupportedError", "GATT%20operation%20not%20permitted."),
            },
            _ => return,
        };
        self.said.push(a);
    }
    fn pump(&mut self, m: &mut Machine, now: u64) -> u64 {
        if !std::mem::replace(&mut self.begun, true) { m.sensed("bluetooth yes 1"); }
        for s in std::mem::take(&mut self.said) { m.sensed(&s); }
        if !self.up || !self.cccd.starts_with("01") { return u64::MAX; }
        // in the way of the standard: no flags, and then the beats in a minute
        if now >= self.next { self.next = now + 50_000_000; m.sensed(&format!("gatt at dGVzdHM= 3 00{:02x}", 60 + self.n % 100)); self.n += 1; }
        self.next - now
    }
}
/// What one sees upright: red at the upper left, green at the upper right, blue below on the left, and below on the right a grey that is 4 lighter with each picture
fn picture(w: usize, h: usize, turn: u32, n: u64) -> Vec<u8> {
    // brightness, V and U of these colours, BT.601 with all steps
    let c = [(76u8, 255u8, 85u8), (150, 21, 44), (29, 107, 255), ((n * 4) as u8, 128, 128)];
    let of = |x: usize, y: usize| { let (r, d) = (x >= w / 2, y >= h / 2); let (r, d) = match turn % 360 { 90 => (!d, r), 180 => (!r, !d), 270 => (d, !r), _ => (r, d) }; c[d as usize * 2 + r as usize] };
    let mut o = Vec::with_capacity(w * h * 3 / 2);
    for y in 0..h { for x in 0..w { o.push(of(x, y).0); } }
    for p in 0..2 { for y in 0..h / 2 { for x in 0..w / 2 { let v = of(x * 2, y * 2); o.push(if p == 0 { v.1 } else { v.2 }); } } }
    o
}
#[cfg(test)]
mod tests {
    /// Turned clockwise by what was asked for it is upright again.
    #[test]
    fn upright() {
        for t in [0, 90, 180, 270] {
            let (w, h) = (8usize, 8usize);
            let p = super::picture(w, h, t, 5);
            // the upper left corner of what one sees lies here
            let (x, y) = match t { 90 => (0, h - 1), 180 => (w - 1, h - 1), 270 => (w - 1, 0), _ => (0, 0) };
            assert_eq!(p[y * w + x], 76, "{t}");
        }
    }
}
