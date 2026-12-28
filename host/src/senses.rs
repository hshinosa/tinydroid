//! A camera, a microphone and so on that nobody needs to have, for the tests (TINYDROID_SENSES=1): colours whose place is known, a tone, a place that moves to the east, and somebody who holds
//! the device upright, turns with it, and shakes it after a second. Otherwise all of them are those of the browser that shows the device (serve.html).
use tinydroid_core::machine::Machine;

#[derive(Default)]
pub struct Fake { eye: Option<(usize, usize, u64, u32)>, /* which picture is next, and when */ n: u64, next: u64, ear: bool, /* samples so far, and since when */ k: u64, since: u64, say: Vec<String>, /* since when it is asked for, and how often it has said something */ place: Option<(u64, u64)>, motion: Option<(u64, u64)> }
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
            _ => {}
        }
        true
    }
    /// What is due by now. Returns when it wants to be called again, in ns.
    pub fn pump(&mut self, m: &mut Machine, now: u64) -> u64 {
        for s in std::mem::take(&mut self.say) { m.sensed(&s); }
        let mut wait = u64::MAX;
        if let Some((w, h, fps, turn)) = self.eye {
            if now >= self.next { self.next = now + 1_000_000_000 / fps; m.saw(w, h, &picture(w, h, turn, self.n)); self.n += 1; }
            wait = self.next - now;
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
