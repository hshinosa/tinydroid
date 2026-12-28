//! Virtual displays that show what is on the screen (java/tinydroid/Mirror.java): the compositor hands on what has changed, and each surface that wants the screen gets a picture
//! of it, at most 30 in a second and none while nothing changes. Windows that nobody may take a picture of are black there.
use super::view::*;
use super::*;
use crate::gfx::damage::few;
use crate::gfx::geom::IRect;
use crate::gfx::paint::{Bmp, Fmt};

/// Two beats of an ordinary monitor, with some room for one that comes early
const EVERY: u64 = 30_000_000;
struct Glass { id: u32, s: Option<SurfRc>, w: i32, h: i32, /* there is something that it has not shown */ stale: bool, at: u64 }
/// `base`: the screen as it was painted last for this, and `old` what has changed since then
#[derive(Default)]
pub struct Mirrors { l: Vec<Glass>, last: u32, base: Option<Bmp>, old: Vec<IRect> }
impl Mirrors {
    pub fn none(&self) -> bool { self.l.is_empty() }
    /// These parts of the screen look different now. Returns those that have to be painted, if a picture is due.
    pub fn due(&mut self, full: &IRect, changed: Vec<IRect>, now: u64) -> Vec<IRect> {
        if self.base.as_ref().is_none_or(|b| (b.w, b.h) != (full.w(), full.h())) { self.base = Some(Bmp::new(full.w(), full.h(), Fmt::Rgba)); self.old = vec![*full]; for g in &mut self.l { g.stale = true; } }
        if !changed.is_empty() { self.old.extend(changed); self.old = few(std::mem::take(&mut self.old)); for g in &mut self.l { g.stale = true; } }
        if self.l.iter().any(|g| g.ready(now)) { std::mem::take(&mut self.old) } else { vec![] }
    }
    /// A window looks different for others from now on, though not on the screen: everything is painted again. False: nobody looks.
    pub fn anew(&mut self) -> bool { self.base = None; !self.none() }
    pub fn base(&self) -> &Bmp { self.base.as_ref().unwrap() }
    /// Somebody still waits for a picture.
    pub fn left(&self) -> bool { self.l.iter().any(|g| g.stale && g.s.is_some()) }
}
impl Glass {
    fn ready(&self, now: u64) -> bool { self.stale && now >= self.at + EVERY && self.s.as_ref().is_some_and(|s| { let s = s.borrow(); !s.dead && !s.line.as_ref().is_some_and(|l| l.full(now)) }) }
    /// How big a picture is: as the surface wants it, or as big as the display
    fn size(&self) -> (i32, i32) { let s = self.s.as_ref().unwrap().borrow(); if s.w > 1 && s.h > 1 { (s.w, s.h) } else { (self.w, self.h) } }
}
/// Hand the picture to all that are due.
pub fn show(vm: &mut Vm, now: u64) {
    let mut out = vec![];
    let m = &mut vm.ext.fw.mirrors;
    let Some(base) = &m.base else { return };
    for g in m.l.iter_mut().filter(|g| g.ready(now)) {
        let (w, h) = g.size();
        // (as many times as it is to be seen: whoever gets it may keep it)
        out.push((g.s.clone().unwrap(), Rc::new(fit(base, w, h))));
        (g.stale, g.at) = (false, now);
    }
    for (s, b) in out { queue_at(vm, &s, b, now as i64); }
}
/// The whole screen in the middle of a picture of another size; what is left over is black.
fn fit(b: &Bmp, w: i32, h: i32) -> Bmp {
    let k = (w as f64 / b.w as f64).min(h as f64 / b.h as f64);
    let (nw, nh) = (((b.w as f64 * k).round() as i32).clamp(1, w), ((b.h as f64 * k).round() as i32).clamp(1, h));
    let (l, t) = (((w - nw) / 2) as usize, (h - nh) / 2);
    let mut raw = [(-1, vec![0u32; b.w as usize]), (-1, vec![0u32; b.w as usize])];
    let (mut line, black) = (vec![0xff00_0000u32; w as usize], vec![0xff00_0000u32; w as usize]);
    let mut o = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        let y = y - t;
        let from = if y < 0 || y >= nh { &black } else {
            let p = &mut line[l..l + nw as usize];
            if (nw, nh) == (b.w, b.h) { b.line(y, p); } else { super::film::stretched(b, &mut raw, y as i64, nh as i64, p); }
            for p in p { *p |= 0xff00_0000; }
            &line
        };
        o.extend(from.iter().flat_map(|p| p.to_le_bytes()));
    }
    let b = Bmp::with(w, h, Fmt::Rgba, o);
    b.opaque.set(true);
    b
}
/// The surface that a Java object has
fn of(vm: &Vm, o: Ref) -> Option<SurfRc> { let h = if o == 0 { 0 } else { vm.get_field(o, "mNativeObject") }; if h == 0 { None } else { Some(unsafe { &*(h as usize as *const SurfRc) }.clone()) } }

pub fn register(n: &mut Nats) {
    n.class("Ltinydroid/Mirror;");
    n.n("open", |vm, a| {
        let s = of(vm, a.r(0));
        let m = &mut vm.ext.fw.mirrors;
        m.last += 1;
        let id = m.last;
        // the first one is there at once, also if nothing changes
        m.l.push(Glass { id, s, w: a.i(1), h: a.i(2), stale: true, at: 0 });
        rt_schedule(vm);
        Ok(id as u64)
    });
    n.n("point", |vm, a| { let s = of(vm, a.r(1)); if let Some(g) = vm.ext.fw.mirrors.l.iter_mut().find(|g| g.id == a.u(0)) { (g.s, g.stale) = (s, true); } rt_schedule(vm); Ok(0) });
    n.n("measure", |vm, a| { if let Some(g) = vm.ext.fw.mirrors.l.iter_mut().find(|g| g.id == a.u(0)) { (g.w, g.h, g.stale) = (a.i(1), a.i(2), true); } rt_schedule(vm); Ok(0) });
    n.n("shut", |vm, a| { let m = &mut vm.ext.fw.mirrors; m.l.retain(|g| g.id != a.u(0)); if m.none() { (m.base, m.old) = (None, vec![]); } Ok(0) });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(b: &Bmp, x: i32, y: i32) -> u32 { let mut l = vec![0; b.w as usize]; b.line(y, &mut l); l[x as usize] }
    #[test]
    fn a_screen_fits_into_another_size() {
        let b = Bmp::new(20, 40, Fmt::Rgba);
        b.erase(0x000000ff);
        // half as big, with black at both sides
        let f = fit(&b, 30, 20);
        assert_eq!((at(&f, 9, 10), at(&f, 10, 0), at(&f, 19, 19), at(&f, 20, 10)), (0xff000000, 0xff0000ff, 0xff0000ff, 0xff000000));
        assert_eq!(at(&fit(&b, 20, 40), 0, 39), 0xff0000ff);
    }
    #[test]
    fn a_picture_is_due_only_when_something_has_changed() {
        let full = IRect::new(0, 0, 20, 40);
        let mut s = Surf::default();
        (s.w, s.h) = (20, 40);
        let s = Rc::new(RefCell::new(s));
        let mut m = Mirrors { l: vec![Glass { id: 1, s: Some(s), w: 20, h: 40, stale: true, at: 0 }], ..Default::default() };
        assert_eq!(m.due(&full, vec![], EVERY), vec![full]);
        (m.l[0].stale, m.l[0].at) = (false, EVERY);
        assert!(m.due(&full, vec![], EVERY * 9).is_empty() && !m.left());
        // too early, and what has changed until it is time comes together
        let (a, b) = (IRect::new(0, 0, 5, 5), IRect::new(10, 30, 20, 40));
        assert!(m.due(&full, vec![a], EVERY + 1).is_empty() && m.left());
        assert_eq!(m.due(&full, vec![b], EVERY * 2), vec![a, b]);
    }
}
