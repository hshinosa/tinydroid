//! The runtime's side of java/tinydroid/Avc.java: pictures on their way into the encoder for H.264. They come as bytes from the app, or through a
//! surface that it, a camera or a decoder draws into.
use super::hard::Line;
use super::os::mk;
use super::view::*;
use super::*;
use crate::gfx::paint::Bmp;
use crate::h264::encode::*;

struct Film {
    set: Setup, e: Option<Encoder>, /* somebody said what the colours have to mean */ sure: bool,
    out: Vec<u8>, key: bool,
    /// a line of the picture that is taken in, and two that it is made of if it has another size
    l: [Vec<u32>; 2], raw: [(i32, Vec<u32>); 2],
}
/// How much of red, green and blue is in each of brightness, U and V, with 15 bits behind the point; and where brightness begins
fn mixture(full: bool, bt709: bool) -> ([[i32; 3]; 3], i32) {
    let (r, b): (f64, f64) = if bt709 { (0.2126, 0.0722) } else { (0.299, 0.114) };
    let g = 1. - r - b;
    let (y, c) = if full { (1., 1.) } else { (219. / 255., 224. / 255.) };
    let (u, v) = (c / 2. / (1. - b), c / 2. / (1. - r));
    ([[r * y, g * y, b * y], [-r * u, -g * u, c / 2.], [c / 2., -g * v, -b * v]].map(|l| l.map(|v| (v * 32768.).round() as i32)), if full { 0 } else { 16 })
}
impl Film {
    /// The encoder; before its first picture what the colours mean is still open.
    fn encoder(&mut self) -> Option<&mut Encoder> { if self.e.is_none() { self.e = Encoder::new(self.set.clone()); } self.e.as_mut() }
    /// A picture from a surface. If it has another size, it is made to fit.
    fn draw(&mut self, b: &Bmp) -> Option<()> {
        let (w, h) = (self.set.w, self.set.h);
        if b.w < 1 || b.h < 1 { return None; }
        if let Some(f) = &b.yuv {
            // as it comes from a camera or a decoder: its colours stay as they are
            if self.e.is_none() && !self.sure { self.set.full = f.full; self.set.bt709 = f.bt709; }
            if f.turn == 0 && f.crop[2..] == [w, h] && (f.full, f.bt709) == (self.set.full, self.set.bt709) {
                f.look();
                let f = f.clone();
                for (c, (d, st)) in self.encoder()?.source().into_iter().enumerate() {
                    let k = (c > 0) as usize;
                    let (o, line) = f.plane(c);
                    for y in 0..h >> k { d[y * st..][..w >> k].copy_from_slice(&f.px[o + ((f.crop[1] >> k) + y) * line + (f.crop[0] >> k)..][..w >> k]); }
                }
                return Some(());
            }
        }
        let (m, y0) = mixture(self.set.full, self.set.bt709);
        self.encoder()?;
        let Film { e, l, raw, .. } = self;
        let [(yp, ys), (up, us), (vp, _)] = e.as_mut()?.source();
        for r in raw.iter_mut() { r.0 = -1; r.1.resize(b.w as usize, 0); }
        for l in l.iter_mut() { l.resize(w, 0); }
        let same = (b.w as usize, b.h as usize) == (w, h);
        for y in (0..h).step_by(2) {
            for k in 0..2 { if same { b.line((y + k) as i32, &mut l[k]); } else { stretched(b, raw, (y + k) as i64, h as i64, &mut l[k]); } }
            for k in 0..2 {
                let [r, g, b] = m[0];
                for (d, p) in yp[(y + k) * ys..][..w].iter_mut().zip(&l[k]) { *d = (((*p & 255) as i32 * r + (*p >> 8 & 255) as i32 * g + (*p >> 16 & 255) as i32 * b + 16384 >> 15) + y0) as u8; }
            }
            // colours are the mean of four
            let at = y / 2 * us;
            for (((u, v), a), b) in up[at..][..w / 2].iter_mut().zip(&mut vp[at..][..w / 2]).zip(l[0].chunks_exact(2)).zip(l[1].chunks_exact(2)) {
                let rb = (a[0] & 0xff00ff) + (a[1] & 0xff00ff) + (b[0] & 0xff00ff) + (b[1] & 0xff00ff);
                let g = (a[0] >> 8 & 255) + (a[1] >> 8 & 255) + (b[0] >> 8 & 255) + (b[1] >> 8 & 255);
                let c = [(rb & 0xffff) as i32, g as i32, (rb >> 16) as i32];
                let mix = |m: &[i32; 3]| ((c[0] * m[0] + c[1] * m[1] + c[2] * m[2] + 65536 >> 17) + 128).clamp(0, 255) as u8;
                (*u, *v) = (mix(&m[1]), mix(&m[2]));
            }
        }
        Some(())
    }
    /// Bytes of the app: brightness, `high` lines with `line` samples each, then U and V one after the other, or in turns. What is missing at the end stays as it was.
    fn fill(&mut self, d: &[u8], turns: bool, line: usize, high: usize) -> Option<()> {
        let (w, h) = (self.set.w, self.set.h);
        let [(yp, ys), (up, us), (vp, _)] = self.encoder()?.source();
        for y in 0..h { yp[y * ys..][..w].copy_from_slice(d.get(y * line..y * line + w)?); }
        let c = line * high;
        for y in 0..h / 2 {
            let (u, v) = (&mut up[y * us..][..w / 2], &mut vp[y * us..][..w / 2]);
            if turns { for ((s, u), v) in d.get(c + y * line..c + y * line + w)?.chunks_exact(2).zip(u).zip(v) { (*u, *v) = (s[0], s[1]); } }
            else { let n = line.div_ceil(2); let k = c + n * high.div_ceil(2); u.copy_from_slice(d.get(c + y * n..c + y * n + w / 2)?); v.copy_from_slice(d.get(k + y * n..k + y * n + w / 2)?); }
        }
        Some(())
    }
}
/// Line `y` of `h` of a picture that has another size: each pixel lies between two in two lines.
pub fn stretched(b: &Bmp, raw: &mut [(i32, Vec<u32>); 2], y: i64, h: i64, o: &mut [u32]) {
    let place = |i: i64, n: i64, of: i64| { let p = (((2 * i + 1) * of << 16) / n - 65536 >> 1).clamp(0, of - 1 << 16); ((p >> 16) as i32, (p >> 8 & 255) as u32) };
    let (a, fy) = place(y, h, b.h as i64);
    let two = [a, (a + 1).min(b.h - 1)];
    // the lower one of before is often the upper one of now
    if raw[0].0 != two[0] { raw.swap(0, 1); }
    for (r, y) in raw.iter_mut().zip(two) { if r.0 != y { r.0 = y; b.line(y, &mut r.1); } }
    let mix = |a: u32, b: u32, k: u32| ((a & 0xff00ff) * (256 - k) + (b & 0xff00ff) * k >> 8 & 0xff00ff) | ((a >> 8 & 0xff00ff) * (256 - k) + (b >> 8 & 0xff00ff) * k & 0xff00ff00);
    let n = o.len() as i64;
    for (x, o) in o.iter_mut().enumerate() {
        let (l, fx) = place(x as i64, n, b.w as i64);
        let r = (l + 1).min(b.w - 1);
        *o = mix(mix(raw[0].1[l as usize], raw[0].1[r as usize], fx), mix(raw[1].1[l as usize], raw[1].1[r as usize], fx), fy);
    }
}
fn film(h: i64) -> &'static mut Film { unsafe { &mut *(h as usize as *mut Film) } }
fn win(h: i64) -> &'static SurfRc { unsafe { &*(h as usize as *const SurfRc) } }
/// A surface whose pictures wait for an encoder
fn window(vm: &mut Vm, w: i32, h: i32) -> SurfRc { let now = vm.host.now(); let mut s = Surf::aside(vm, "encoder", w, h); s.line = Some(Box::new(Line::to_encoder(now))); Rc::new(RefCell::new(s)) }

pub fn register(n: &mut Nats) {
    n.class("Ltinydroid/Avc;");
    // width, height, bits a second, pictures in 1000 seconds, from key to key, steady; full range and BT.709: 1, 0, -1 if that is open; may the encoder decide from the picture?
    n.n("open", |_, a| {
        let (w, h) = (a.i(0).max(0) as usize, a.i(1).max(0) as usize);
        let set = Setup { w, h, rate: a.u(2), fps: a.i(3) as f32 / 1000., gap: a.u(4), steady: a.z(5), full: a.i(6) == 1, bt709: if a.i(7) < 0 { crate::video::wide(w, h) } else { a.i(7) == 1 }, sets: a.z(9) };
        if Encoder::new(Setup { rate: set.rate.max(1), ..set.clone() }).is_none() { return Ok(0); }
        Ok(crate::handle(Film { set, e: None, sure: !a.z(8) || a.i(6) >= 0 || a.i(7) >= 0, out: vec![], key: false, l: Default::default(), raw: Default::default() }))
    });
    n.n("close", |_, a| { unsafe { drop(Box::from_raw(film(a.j(0)))) } Ok(0) });
    n.n("fill", |_, a| Ok(film(a.j(0)).fill(unsafe { std::slice::from_raw_parts(a.j(2) as usize as *const u8, a.i(4).max(0) as usize) }, a.z(5), a.i(6).max(0) as usize, a.i(7).max(0) as usize).is_some() as u64));
    n.n("begin", |_, a| { if let Some(e) = film(a.j(0)).encoder() { e.begin(a.j(2), a.z(4)); } Ok(0) });
    n.n("work", |_, a| Ok(film(a.j(0)).encoder().is_none_or(|e| e.work(a.u(2) as usize)) as u64));
    n.n("finish", |_, a| { let f = film(a.j(0)); let Some(e) = f.encoder() else { return Ok(0) }; (f.out, f.key) = e.finish(); Ok(f.out.len() as u64) });
    n.n("take", |_, a| { let f = film(a.j(0)); unsafe { std::ptr::copy_nonoverlapping(f.out.as_ptr(), a.j(2) as usize as *mut u8, f.out.len()); } Ok(f.key as u64) });
    n.n("sets", |vm, a| { let s = film(a.j(0)).encoder().map(|e| e.sets()); Ok(s.map_or(0, |s| vm.arr_bytes(&s[a.u(2) as usize & 1]) as u64)) });
    // {full range, BT.709}
    n.n("colours", |vm, a| { let s = &film(a.j(0)).set; let v = [s.full as i32, s.bt709 as i32]; Ok(vm.arr_ints(&v) as u64) });
    n.n("rate", |_, a| { let f = film(a.j(0)); f.set.rate = a.u(2).max(1); if let Some(e) = &mut f.e { e.at_rate(a.u(2)); } Ok(0) });

    n.n("window", |vm, a| { let s = window(vm, a.i(0), a.i(1)); Ok(crate::handle(s)) });
    n.n("surface", |vm, a| { let h = crate::handle(win(a.j(0)).clone()); let c = vm.boot("Landroid/view/Surface;"); mk(vm, c, "(J)V", &[h as u32, (h >> 32) as u32]) });
    // a Surface that exists already gets one, without a size: that comes with the encoder
    n.n("persist", |vm, a| { let h = crate::handle(window(vm, 1, 1)); vm.set_field(a.r(0), "mNativeObject", h); Ok(0) });
    n.n("adopt", |vm, a| {
        let h = vm.get_field(a.r(0), "mNativeObject") as i64;
        if h == 0 || win(h).borrow().line.is_none() { return Ok(0); }
        { let mut s = win(h).borrow_mut(); s.w = a.i(1); s.h = a.i(2); }
        super::gl::resized(vm);
        Ok(crate::handle(win(h).clone()))
    });
    n.n("leave", |_, a| { let s = unsafe { *Box::from_raw(a.j(0) as usize as *mut SurfRc) }; let mut s = s.borrow_mut(); if a.z(2) { s.dead = true; s.line = None; } else if let Some(l) = &mut s.line { l.forget(); } Ok(0) });
    n.n("stir", |vm, a| { let t = win(a.j(0)).borrow_mut().line.as_mut().map_or(0, |l| l.stir()); wake(vm, t); Ok(0) });
    // the next picture goes into the encoder. When it was made, in ns; MIN_VALUE: none came in so many ms, or somebody had something else to say
    n.n("pull", |vm, a| {
        let (now, me) = (vm.host.now(), vm.t().id);
        let next = { let mut s = win(a.j(0)).borrow_mut(); let Some(l) = s.line.as_mut() else { return Ok(i64::MIN as u64) }; l.next(now) };
        let th = vm.t();
        if let Some((b, at)) = next { th.wake_at = u64::MAX; let f = film(a.j(2)); return Ok(if f.draw(&b).is_some() { at } else { i64::MIN } as u64); }
        if th.nstate == 0 { th.nstate = 1; th.saved = (now / 1_000_000) as u32; }
        let left = a.u(4).saturating_sub((now / 1_000_000) as u32 - th.saved);
        if win(a.j(0)).borrow_mut().line.as_mut().is_none_or(|l| l.stirred(me)) || left == 0 { th.wake_at = u64::MAX; return Ok(i64::MIN as u64); }
        th.wake_at = now + left as u64 * 1_000_000;
        Err(Trap::Block(Wait::Sleep))
    });
}
/// A thread that waits for a picture need not wait any longer.
pub fn wake(vm: &mut Vm, id: u32) { if id != 0 { for t in vm.threads.iter_mut().flatten() { if t.id == id && t.wait == Wait::Sleep { t.wake_at = 0; } } } }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::paint::Fmt;
    fn new(w: usize, h: usize) -> Film { Film { set: Setup { w, h, rate: 100_000, fps: 30., gap: 0, steady: false, full: false, bt709: false, sets: false }, e: None, sure: false, out: vec![], key: false, l: Default::default(), raw: Default::default() } }
    fn at(f: &mut Film, x: usize, y: usize) -> [u8; 3] { let s = f.e.as_mut().unwrap().source(); [s[0].0[y * s[0].1 + x], s[1].0[y / 2 * s[1].1 + x / 2], s[2].0[y / 2 * s[2].1 + x / 2]] }
    #[test]
    fn colours_come_out_as_the_standard_says() {
        // red, green, blue, white (R in the lowest byte), and what BT.601 makes of them
        for (p, c) in [(0xff0000ffu32, [81, 90, 240]), (0xff00ff00, [145, 54, 34]), (0xffff0000, [41, 240, 110]), (0xffffffff, [235, 128, 128]), (0xff000000, [16, 128, 128])] {
            // as big as the video, and half as big
            for k in [1, 2] { let b = Bmp::new(32 / k, 32 / k, Fmt::Rgba); b.erase(p); let mut f = new(32, 32); f.draw(&b).unwrap(); assert_eq!(at(&mut f, 15, 31), c); }
        }
    }
    #[test]
    fn bytes_of_the_app_find_their_place() {
        // a line has 20 samples, and there are 18 lines before the colours begin
        let mut d = vec![0u8; 20 * 18 * 3 / 2];
        (d[20 * 3 + 5], d[20 * 18 + 20 + 4], d[20 * 18 + 20 + 5]) = (7, 8, 9);
        let mut f = new(16, 16);
        f.fill(&d, true, 20, 18).unwrap();
        assert_eq!(at(&mut f, 5, 3), [7, 8, 9]);
        let mut d = vec![0u8; 20 * 18 * 3 / 2];
        (d[20 * 3 + 5], d[20 * 18 + 10 + 2], d[20 * 18 + 10 * 9 + 10 + 2]) = (7, 8, 9);
        f.fill(&d, false, 20, 18).unwrap();
        assert_eq!(at(&mut f, 5, 3), [7, 8, 9]);
        assert!(f.fill(&d[..200], false, 20, 18).is_none());
    }
    #[test]
    fn a_picture_of_a_camera_goes_in_as_it_is() {
        let s = crate::video::Shot::made(32, 32, [0, 0, 32, 16], |p, x, y| (p * 80 + x + y) as u8);
        let s = s.part([4, 2, 16, 16], true, true);
        let mut f = new(16, 16);
        f.draw(&Bmp::video(s)).unwrap();
        assert_eq!(at(&mut f, 3, 5), [4 + 3 + 2 + 5, 80 + 2 + 1 + 1 + 2, 160 + 2 + 1 + 1 + 2]);
        assert!(f.set.full && f.set.bt709);
    }
}
