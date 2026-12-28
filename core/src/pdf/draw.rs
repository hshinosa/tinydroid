//! A page: its contents are orders for a pen, one after the other. All shapes are worked out in pixels here, and gfx/canvas.rs fills them.
use super::colour::{argb, Func, Space};
use super::fonts::Face;
use super::shade::Shade;
use super::*;
use crate::gfx::canvas::{Ren, Target};
use crate::gfx::font::Font;
use crate::gfx::geom::{IRect, Matrix, Path, Rect};
use crate::gfx::paint::{premul, scale, Bmp, Fmt, Kind as Look, Paint, Shader, DST_IN, F_AA, F_FILTER, SRC_OVER};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Sans, Serif, Mono, Symbols }
/// The fonts of the system, for what a file does not bring
pub struct Fonts { /* as in FILES */ pub own: Vec<Option<Rc<Font>>>, /* for a character that none of them has */ pub more: Box<dyn Fn(u32) -> Option<Rc<Font>>> }
/// Without serifs, with serifs, letters of one width, signs
pub const FILES: [&str; 10] = ["Roboto-Regular.ttf", "Roboto-Bold.ttf", "Roboto-Italic.ttf", "Roboto-BoldItalic.ttf", "NotoSerif-Regular.ttf", "NotoSerif-Bold.ttf", "NotoSerif-Italic.ttf", "NotoSerif-BoldItalic.ttf", "DroidSansMono.ttf", "NotoSansSymbols-Regular-Subsetted.ttf"];
impl Fonts {
    pub fn find(&self, c: u32, kind: Kind, bold: bool, italic: bool) -> Option<(Rc<Font>, u16)> {
        let style = bold as usize + 2 * italic as usize;
        let first = match kind { Kind::Sans => style, Kind::Serif => 4 + style, Kind::Mono => 8, Kind::Symbols => 9 };
        let in_ = |f: &Rc<Font>| { let g = f.glyph(c); (g != 0).then(|| (f.clone(), g)) };
        [first, style, 4 + style, 9, 8].iter().find_map(|i| self.own.get(*i)?.as_ref().and_then(in_)).or_else(|| (self.more)(c).as_ref().and_then(in_))
    }
}

#[derive(Clone)]
enum Ink { Flat(u32), /* and the colour of a stencil that has none of its own */ Tiles(Rc<Stream>, Option<u32>), Shade(Rc<Shade>, Matrix) }
/// How much is seen of what is drawn: another drawing says so. It is made when somebody needs it.
struct Soft { d: Rc<Dict>, m: Matrix, made: std::cell::OnceCell<Option<Rc<Shader>>> }
#[derive(Clone)]
struct State {
    m: Matrix, fill: Ink, line: Ink, fills: Rc<Space>, lines: Rc<Space>, lw: f32, cap: u8, join: u8, miter: f32, dash: Rc<(Vec<f32>, f32)>, fa: f32, la: f32, mode: u8, soft: Option<Rc<Soft>>,
    font: Option<Rc<Face>>, size: f32, tc: f32, tw: f32, th: f32, tl: f32, rise: f32, tr: i64,
}
impl State { fn new(m: Matrix) -> State { State { m, fill: Ink::Flat(0xff00_0000), line: Ink::Flat(0xff00_0000), fills: Rc::new(Space::Grey), lines: Rc::new(Space::Grey), lw: 1., cap: 0, join: 0, miter: 10., dash: Rc::new((vec![], 0.)), fa: 1., la: 1., mode: SRC_OVER, soft: None, font: None, size: 0., tc: 0., tw: 0., th: 1., tl: 0., rise: 0., tr: 0 } } }
type Faces = RefCell<HashMap<(u32, usize), (Obj, Option<Rc<Face>>)>>;
/// What is the same for all that belongs to a page
struct All<'a> { doc: &'a Doc, fonts: &'a Fonts, faces: &'a Faces, fuel: Fuel, off: HashSet<u32>, /* the last pictures: the same one often comes again, as a sign on every line */ seen: RefCell<Vec<((u32, u32), (usize, usize), Rc<picture::Picture>)>> }
/// So many bytes of them stay.
const STAY: usize = 32 << 20;
struct Draw<'a> { a: &'a All<'a>, r: Ren, g: State, st: Vec<State>, /* where the contents began: patterns count from here */ base: Matrix, depth: u32, /* colours are not its business */ fixed: bool, hide: u32 }

pub struct Page { d: Rc<Dict>, pub w: f32, pub h: f32, m: Matrix, faces: Faces }
/// Work for a page: about ten seconds of it
const WORK: u64 = 20_000_000;
fn affine(v: &[f32]) -> Option<Matrix> { if let [a, b, c, d, e, f] = v { v.iter().all(|v| v.is_finite()).then_some(Matrix([*a, *c, *e, *b, *d, *f, 0., 0., 1.])) } else { None } }
/// Numbers of SkBlendMode
fn blend(n: &str) -> Option<u8> { Some(match n { "Normal" | "Compatible" => SRC_OVER, "Multiply" => 24, "Screen" => 14, "Overlay" => 15, "Darken" => 16, "Lighten" => 17, "ColorDodge" => 18, "ColorBurn" => 19, "HardLight" => 20, "SoftLight" => 21, "Difference" => 22, "Exclusion" => 23, "Hue" => 25, "Saturation" => 26, "Color" => 27, "Luminosity" => 28, _ => return None }) }
impl Page {
    pub fn of(doc: &Doc, i: usize) -> Option<Page> {
        let d = doc.pages.get(i)?.clone();
        let fine = |r: &[f32; 4]| r[2] > r[0] && r[3] > r[1];
        let media = doc.rect(d.raw("MediaBox")).filter(fine).unwrap_or([0., 0., 612., 792.]);
        let [l, b, r, t] = doc.rect(d.raw("CropBox")).map(|c| [c[0].max(media[0]), c[1].max(media[1]), c[2].min(media[2]), c[3].min(media[3])]).filter(fine).unwrap_or(media);
        let (w, h) = (r - l, t - b);
        // from the corner at the top, y down, after it has been turned
        let turn = doc.at(&d, "Rotate").int().unwrap_or(0).div_euclid(90).rem_euclid(4);
        let m = match turn { 1 => [0., 1., -b, 1., 0., -l], 2 => [-1., 0., r, 0., 1., -b], 3 => [0., -1., t, -1., 0., r], _ => [1., 0., -l, 0., -1., t] };
        let (w, h) = if turn & 1 == 1 { (h, w) } else { (w, h) };
        Some(Page { d, w, h, m: Matrix([m[0], m[1], m[2], m[3], m[4], m[5], 0., 0., 1.]), faces: Default::default() })
    }
    /// Draws it over what is there; `m` leads from points of the page to pixels, and nothing outside of `clip` changes.
    pub fn draw(&self, doc: &Doc, fonts: &Fonts, t: Target, clip: IRect, m: &Matrix) {
        let a = All { doc, fonts, faces: &self.faces, fuel: Fuel::new(WORK), off: hidden(doc), seen: Default::default() };
        let base = m.mul(&self.m);
        if !base.0.iter().all(|v| v.is_finite()) { return; }
        let mut r = Ren::new(t, clip);
        let mut edge = Path::default();
        edge.rect(&m.map_rect(&Rect::new(0., 0., self.w, self.h)), true);
        if m.rect_to_rect() { r.clip_path(&edge, 1); } else { let mut e = Path::default(); e.rect(&Rect::new(0., 0., self.w, self.h), true); e.transform(m); r.clip_path(&e, 1); }
        let mut d = Draw { a: &a, r, g: State::new(base), st: vec![], base, depth: 0, fixed: false, hide: 0 };
        let mut c = vec![];
        match doc.at(&self.d, "Contents") { Obj::Stream(s) => c = doc.data(&s), Obj::Arr(l) => for s in l.iter() { if let Obj::Stream(s) = doc.get(s) { c.extend(doc.data(&s)); c.push(b'\n'); } }, _ => {} }
        let own = doc.at(&self.d, "Resources");
        d.run(&c, own.dict().unwrap_or(&Dict::default()));
        while d.r.restore() {}
    }
}
/// The layers that nobody sees when the file is opened
fn hidden(doc: &Doc) -> HashSet<u32> {
    let id = |l: &Obj| -> HashSet<u32> { l.arr().iter().filter_map(|o| if let Obj::Ref(i, _) = o { Some(*i) } else { None }).collect() };
    let root = doc.at(&doc.trailer, "Root");
    let Some(p) = root.dict().map(|r| doc.at(r, "OCProperties")) else { return HashSet::new() };
    let Some(p) = p.dict() else { return HashSet::new() };
    let d = doc.at(p, "D");
    let Some(d) = d.dict() else { return HashSet::new() };
    let mut off = if doc.at(d, "BaseState").name() == "OFF" { id(&doc.at(p, "OCGs")) } else { HashSet::new() };
    for i in id(&doc.at(d, "ON")) { off.remove(&i); }
    off.extend(id(&doc.at(d, "OFF")));
    off
}
impl<'a> Draw<'a> {
    fn clip(&self) -> IRect { self.r.clip() }
    /// Something of its own, in memory of its own: `f` draws what lies in `b`.
    fn apart(&self, b: IRect, m: Matrix, f: &mut dyn FnMut(&mut Draw)) -> Vec<u32> {
        let (w, h) = (b.w().max(0), b.h().max(0));
        let mut px = vec![0u32; w as usize * h as usize];
        if px.is_empty() || !self.a.fuel.burn(px.len() / 500 + 10) { return px; }
        let to = Matrix::translate(-b.l as f32, -b.t as f32);
        let r = Ren::new(Target { p: px.as_mut_ptr() as *mut u8, w, h, stride: w as usize * 4, fmt: Fmt::Rgba }, IRect::new(0, 0, w, h));
        let m = to.mul(&m);
        let mut d = Draw { a: self.a, r, g: State::new(m), st: vec![], base: to.mul(&self.base), depth: self.depth + 1, fixed: false, hide: 0 };
        f(&mut d);
        while d.r.restore() {}
        px
    }
    fn sheet(px: Vec<u32>, w: i32, h: i32) -> Rc<Bmp> { Rc::new(Bmp::with(w, h, Fmt::Rgba, px.iter().flat_map(|p| p.to_le_bytes()).collect())) }

    // ---- painting ----
    /// `p` in pixels. The shape is filled with the ink, through whatever lies in between.
    fn shape(&mut self, p: &Path, ink: &Ink, alpha: f32) {
        if self.hide > 0 || p.is_empty() { return; }
        let b = p.bounds();
        if ![b.l, b.t, b.r, b.b].iter().all(|v| v.is_finite()) { return; }
        let b = IRect::of(&b.grow(1.)).sect(&self.clip());
        let area = b.w().max(0) as usize * b.h().max(0) as usize;
        if !self.a.fuel.burn(p.p.len() / 4 + area / 1000 + 1) || b.empty() { return; }
        let a = (alpha.clamp(0., 1.) * 255. + 0.5) as u32;
        let layer = self.soft(&b);
        let mode = if layer { SRC_OVER } else { self.g.mode };
        let pt = Paint { color: a << 24, flags: F_AA, mode, ..Default::default() };
        match ink {
            Ink::Flat(c) => self.r.path(p, &Paint { color: a << 24 | c & 0xff_ffff, ..pt }),
            Ink::Shade(s, m) => self.r.path(p, &Paint { shader: self.shaded(s, m, &b, true), ..pt }),
            Ink::Tiles(s, c) => self.tiles(p, &b, s, *c, a, mode),
        }
        if layer { self.unsoft(&b); }
    }
    fn shaded(&self, s: &Shade, m: &Matrix, b: &IRect, back: bool) -> Option<Rc<Shader>> {
        let px = s.paint(m, b, back, &self.a.fuel)?;
        Some(Rc::new(Shader { kind: Look::Image(Self::sheet(px, b.w(), b.h()), 0, 0), local: Matrix::translate(b.l as f32, b.t as f32), lut: vec![], tile: 0 }))
    }
    /// Begins a layer if something is seen only in part; its end is `unsoft`.
    fn soft(&mut self, b: &IRect) -> bool {
        if self.g.soft.is_none() { return false; }
        self.a.fuel.burn(b.w() as usize * b.h() as usize / 300);
        self.r.save_layer(Some(b.f()), 255, Some(Rc::new(Paint { mode: self.g.mode, ..Default::default() })));
        true
    }
    fn unsoft(&mut self, b: &IRect) {
        let s = self.g.soft.clone().unwrap();
        let sh = s.made.get_or_init(|| self.mask(&s)).clone();
        if let Some(sh) = sh { self.r.rect(&b.f(), &Paint { shader: Some(sh), mode: DST_IN, ..Default::default() }); }
        self.r.restore();
    }
    /// The mask for all of the page that is drawn
    fn mask(&self, s: &Soft) -> Option<Rc<Shader>> {
        if self.depth > 12 { return None; }
        let doc = self.a.doc;
        let Obj::Stream(g) = doc.at(&s.d, "G") else { return None };
        let b = self.r_all();
        let light = doc.at(&s.d, "S").name() != "Alpha";
        let group = doc.at(&g.d, "Group");
        let back = if light { let c = doc.nums(s.d.raw("BC")); let sp = group.dict().and_then(|g| Space::of(doc, g.raw("CS"), None, 0)); if c.is_empty() { 0 } else { match (sp, c.len()) { (Some(s), _) => argb(s.rgb(&c)), (None, 1) => argb(Space::Grey.rgb(&c)), (None, 4) => argb(Space::Cmyk.rgb(&c)), _ => argb(Space::Rgb.rgb(&c)) } } } else { 0 };
        let mut px = self.apart(b, s.m, &mut |d| { d.form(&g, None); });
        let f = doc.at(&s.d, "TR");
        let f = if f.is() && f.name() != "Identity" { Func::of(doc, &f, 0) } else { None };
        let table: Option<Vec<u32>> = f.map(|f| (0..256).map(|i| { let mut o = vec![]; f.at(&[i as f32 / 255.], &mut o); (o.first().copied().unwrap_or(0.).clamp(0., 1.) * 255. + 0.5) as u32 }).collect());
        let bc = premul(back | 0xff00_0000);
        for p in &mut px {
            let v = if light { let c = *p + scale(bc, 255 - (*p >> 24)); ((c & 255) * 54 + (c >> 8 & 255) * 183 + (c >> 16 & 255) * 19 + 128) >> 8 } else { *p >> 24 };
            let v = table.as_ref().map_or(v, |t| t[v.min(255) as usize]);
            *p = v * 0x0101_0101;
        }
        Some(Rc::new(Shader { kind: Look::Image(Self::sheet(px, b.w(), b.h()), 0, 0), local: Matrix::translate(b.l as f32, b.t as f32), lut: vec![], tile: 0 }))
    }
    /// All that could be drawn on, however small the clip is at the moment
    fn r_all(&self) -> IRect { self.r.all() }
    fn tiles(&mut self, p: &Path, b: &IRect, s: &Rc<Stream>, tint: Option<u32>, a: u32, mode: u8) {
        let doc = self.a.doc;
        let (Some(bb), true) = (doc.rect(s.d.raw("BBox")), self.depth < 12) else { return };
        let m = self.base.mul(&affine(&doc.nums(s.d.raw("Matrix"))).unwrap_or(Matrix::ID));
        let Some(inv) = m.invert() else { return };
        let step = |k: &str, d: f32| { let v = doc.at(&s.d, k).f().abs(); if v > 0. && v.is_finite() { v } else { d } };
        let (bw, bh) = (bb[2] - bb[0], bb[3] - bb[1]);
        let (xs, ys) = (step("XStep", bw), step("YStep", bh));
        if !(bw > 0. && bh > 0. && xs > 0. && ys > 0.) { return; }
        let ink = |d: &mut Draw| { if let (Some(c), 2) = (tint, doc.at(&s.d, "PaintType").int().unwrap_or(1)) { d.g.fill = Ink::Flat(c); d.g.line = Ink::Flat(c); d.fixed = true; } };
        // which ones are to be seen here?
        let r = inv.map_rect(&b.f());
        let n = |lo: f32, hi: f32, a: f32, l: f32, s: f32| (((lo - a - l) / s).ceil().clamp(-1e6, 1e6) as i64, ((hi - a) / s).floor().clamp(-1e6, 1e6) as i64);
        let ((x0, x1), (y0, y1)) = (n(r.l, r.r, bb[0], bw, xs), n(r.t, r.b, bb[1], bh, ys));
        if x1 < x0 || y1 < y0 { return; }
        let data = doc.data(s);
        let own = doc.at(&s.d, "Resources");
        let none = Dict::default();
        let own = own.dict().unwrap_or(&none);
        let (w, h) = (m.0[0].hypot(m.0[3]) * xs, m.0[1].hypot(m.0[4]) * ys);
        if (x1 - x0 + 1).saturating_mul(y1 - y0 + 1) <= 12 || w > 2048. || h > 2048. {
            self.r.save();
            self.r.clip_path(p, 1);
            let layer = a < 255 || mode != SRC_OVER;
            if layer { self.r.save_layer(Some(b.f()), a as u8, Some(Rc::new(Paint { color: a << 24, mode, ..Default::default() }))); }
            for y in y0..=y1 { for x in x0..=x1 {
                if !self.a.fuel.burn(20) { break; }
                self.within(|d| { d.g = State::new(m.mul(&Matrix::translate(x as f32 * xs, y as f32 * ys))); d.base = d.g.m; ink(d); d.edge(&bb); d.run(&data, own); });
            } }
            if layer { self.r.restore(); }
            self.r.restore();
            return;
        }
        // many small ones: one of them is drawn, and repeated
        let sh = if m.rect_to_rect() {
            // Upright ones begin at whole pixels and have the size of whole pixels, so that they are sharp and there are no lines between them.
            let c = m.map_rect(&Rect::new(bb[0], bb[1], bb[2], bb[3]));
            let (cw, ch) = ((c.w() - 0.01).ceil().clamp(1., 2048.) as i32, (c.h() - 0.01).ceil().clamp(1., 2048.) as i32);
            let to = Matrix::scale(cw as f32 / c.w().max(1e-6), ch as f32 / c.h().max(1e-6)).mul(&Matrix::translate(-c.l, -c.t)).mul(&m);
            let px = self.apart(IRect::new(0, 0, cw, ch), to, &mut |d| { d.base = to; ink(d); d.edge(&bb); d.run(&data, own); });
            let (bw, bh) = (b.w() as usize, b.h() as usize);
            let mut all = vec![0u32; bw * bh];
            for y in y0..=y1 { for x in x0..=x1 {
                if !self.a.fuel.burn(1 + (cw * ch) as usize / 500) { break; }
                let (x, y) = (x as f32 * xs, y as f32 * ys);
                let (dx, dy) = (m.0[0] * x + m.0[1] * y, m.0[3] * x + m.0[4] * y);
                let (l, t) = ((c.l + dx).round() as i32 - b.l, (c.t + dy).round() as i32 - b.t);
                for v in 0.max(-t)..ch.min(bh as i32 - t) {
                    let (f, e) = (0.max(-l), cw.min(bw as i32 - l));
                    if f >= e { break; }
                    let from = &px[(v * cw + f) as usize..(v * cw + e) as usize];
                    for (o, p) in all[(v + t) as usize * bw + (l + f) as usize..].iter_mut().zip(from) { *o = match p >> 24 { 255 => *p, 0 => *o, a => p + scale(*o, 255 - a) }; }
                }
            } }
            Shader { kind: Look::Image(Self::sheet(all, b.w(), b.h()), 0, 0), local: Matrix::translate(b.l as f32, b.t as f32), lut: vec![], tile: 0 }
        } else {
            let (cw, ch) = ((w.round() as i32).clamp(1, 2048), (h.round() as i32).clamp(1, 2048));
            let to = Matrix::scale(cw as f32 / xs, ch as f32 / ys).mul(&Matrix::translate(-bb[0], -bb[1]));
            // (parts of the neighbours reach into it)
            let (ox, oy) = (((bw / xs).ceil() as i32 - 1).clamp(0, 3), ((bh / ys).ceil() as i32 - 1).clamp(0, 3));
            let px = self.apart(IRect::new(0, 0, cw, ch), to, &mut |d| for y in -oy..=0 { for x in -ox..=0 { d.within(|d| { d.g = State::new(to.mul(&Matrix::translate(x as f32 * xs, y as f32 * ys))); d.base = d.g.m; ink(d); d.edge(&bb); d.run(&data, own); }); } });
            let local = m.mul(&Matrix::translate(bb[0], bb[1])).mul(&Matrix::scale(xs / cw as f32, ys / ch as f32));
            Shader { kind: Look::Image(Self::sheet(px, cw, ch), 1, 1), local, lut: vec![], tile: 1 }
        };
        self.r.path(p, &Paint { color: a << 24, flags: F_AA | if m.rect_to_rect() { 0 } else { F_FILTER }, mode, shader: Some(Rc::new(sh)), ..Default::default() });
    }
    /// Does something, and all is as it was before
    fn within(&mut self, f: impl FnOnce(&mut Self)) {
        let (g, st, base, fixed, hide) = (self.g.clone(), std::mem::take(&mut self.st), self.base, self.fixed, self.hide);
        self.r.save();
        let n = self.r.depth();
        self.depth += 1;
        f(self);
        self.depth -= 1;
        while self.r.depth() >= n && self.r.restore() {}
        (self.g, self.st, self.base, self.fixed, self.hide) = (g, st, base, fixed, hide);
    }
    /// Nothing outside of a rectangle, in the numbers that hold here
    fn edge(&mut self, b: &[f32; 4]) { let mut p = Path::default(); p.rect(&Rect::new(b[0], b[1], b[2], b[3]), true); p.transform(&self.g.m); self.r.clip_path(&p, 1); }
    fn filled(&mut self, p: &Path, eo: bool) {
        let mut q = p.clone();
        q.even_odd = eo;
        q.transform(&self.g.m);
        // Rectangles lie on whole pixels, and are never thinner than one: lines of tables are drawn like that, and neighbours must not leave a gap.
        if let (Some(r), true) = (q.as_rect().or_else(|| if p.v.len() <= 5 { flat(&q) } else { None }), self.g.m.rect_to_rect()) {
            let s = snap(&r);
            q = Path::default();
            q.rect(&s.f(), true);
        }
        let ink = self.g.fill.clone();
        self.shape(&q, &ink, self.g.fa);
    }
    fn stroked(&mut self, p: &Path) {
        let q = self.outline(p);
        let ink = self.g.line.clone();
        self.shape(&q, &ink, self.g.la);
    }
    /// The shape of a line, in pixels
    fn outline(&mut self, p: &Path) -> Path {
        let sc = self.g.m.mean_scale().max(1e-6);
        if p.p.len() > 1 << 20 || !self.a.fuel.burn(p.p.len()) { return Path::default(); }
        let tol = 0.2 / sc;
        let d = self.g.dash.clone();
        let sum: f32 = d.0.iter().sum();
        // (dashes smaller than half a pixel are a line)
        let (len, dashed) = if sum > 0. && sum * sc > 0.5 { let b = p.bounds(); let n = p.p.len() as f32 * (b.w() + b.h()) / sum; (n, n < 200_000.) } else { (0., false) };
        self.a.fuel.burn(len.min(1e6) as usize);
        let cut = if dashed { Some(p.dash(&if d.0.len() % 2 == 1 { [&d.0[..], &d.0[..]].concat() } else { d.0.clone() }, d.1, tol)) } else { None };
        // as thin as one pixel, but not thinner
        let w = if self.g.lw * sc < 1. { 1. / sc } else { self.g.lw };
        let mut q = cut.as_ref().unwrap_or(p).stroke(w, self.g.cap, self.g.join, self.g.miter, tol);
        q.transform(&self.g.m);
        q
    }
    fn image(&mut self, s: &Stream, own: Option<&Dict>) {
        if self.hide > 0 || !self.a.fuel.burn(20) { return; }
        let mut m = self.g.m;
        let d = m.map_rect(&Rect::new(0., 0., 1., 1.));
        if ![d.l, d.t, d.r, d.b].iter().all(|v| v.is_finite()) { return; }
        let b = IRect::of(&d.grow(1.)).sect(&self.clip());
        if b.empty() { return; }
        let straight = m.rect_to_rect();
        let (w, h) = (m.0[0].hypot(m.0[3]), m.0[1].hypot(m.0[4]));
        let mut want = (w.ceil().min(1e6) as usize, h.ceil().min(1e6) as usize);
        if straight {
            // whole pixels again
            let t = snap(&d);
            m = Matrix::translate(t.l as f32, t.t as f32).mul(&Matrix::scale(t.w() as f32 / d.w().max(1e-9), t.h() as f32 / d.h().max(1e-9))).mul(&Matrix::translate(-d.l, -d.t)).mul(&m);
            want = if m.0[0] != 0. { (t.w() as usize, t.h() as usize) } else { (t.h() as usize, t.w() as usize) };
        }
        let known = self.a.seen.borrow().iter().find(|e| s.own.is_none() && e.0 == s.id && e.1 == want).map(|e| e.2.clone());
        let p = if let Some(p) = known { p } else {
            let Some(p) = picture::picture(self.a.doc, s, own, want, true, &self.a.fuel).map(Rc::new) else { return };
            if s.own.is_none() { let mut l = self.a.seen.borrow_mut(); l.push((s.id, want, p.clone())); while l.iter().map(|e| e.2.px.len()).sum::<usize>() > STAY { l.remove(0); } }
            p
        };
        let ink = self.g.fill.clone();
        // the lines of a picture begin at the top
        let local = m.mul(&Matrix([1. / p.w as f32, 0., 0., 0., -1. / p.h as f32, 1., 0., 0., 1.]));
        let mut q = Path::default();
        q.rect(&Rect::new(0., 0., 1., 1.), true);
        q.transform(&m);
        // Large pixels stay pixels if nobody says that they should be smooth.
        let same = straight && (p.w, p.h) == want;
        let large = want.0 as f32 * want.1 as f32 / 8. >= (p.w * p.h) as f32 && !self.a.doc.either(&s.d, "Interpolate", "I").yes();
        let flags = if straight { 0 } else { F_AA } | if same || large { 0 } else { F_FILTER };
        let a = (self.g.fa.clamp(0., 1.) * 255. + 0.5) as u32;
        let px = if !p.stencil { p.px.clone() } else { let c = premul(if let Ink::Flat(c) = ink { c } else { 0xff00_0000 }); p.px.iter().flat_map(|v| scale(c, *v as u32).to_le_bytes()).collect() };
        let sh = Some(Rc::new(Shader { kind: Look::Image(Rc::new(Bmp::with(p.w as i32, p.h as i32, Fmt::Rgba, px)), 0, 0), local, lut: vec![], tile: 0 }));
        self.a.fuel.burn(b.w() as usize * b.h() as usize / 500);
        if p.stencil && !matches!(ink, Ink::Flat(_)) {
            // a pattern through a stencil
            self.r.save_layer(Some(b.f()), 255, Some(Rc::new(Paint { mode: self.g.mode, ..Default::default() })));
            let mut all = Path::default(); all.rect(&b.f(), true);
            let was = std::mem::replace(&mut self.g.mode, SRC_OVER);
            self.shape(&all, &ink, self.g.fa);
            self.g.mode = was;
            self.r.save_layer(Some(b.f()), 255, Some(Rc::new(Paint { mode: DST_IN, ..Default::default() })));
            self.r.path(&q, &Paint { color: 0xff00_0000, flags, shader: sh, ..Default::default() });
            self.r.restore();
            self.r.restore();
            return;
        }
        // (a mask of its own counts instead of the one that holds for everything)
        let layer = !matches!(self.a.doc.at(&s.d, "SMask"), Obj::Stream(_)) && self.soft(&b);
        self.r.path(&q, &Paint { color: a << 24, flags, mode: if layer { SRC_OVER } else { self.g.mode }, shader: sh, ..Default::default() });
        if layer { self.unsoft(&b); }
    }
    /// A drawing within the drawing; `own`: what it uses if it does not say that itself
    fn form(&mut self, s: &Rc<Stream>, own: Option<&Dict>) {
        if self.depth > 24 || !self.a.fuel.burn(50) { return; }
        let doc = self.a.doc;
        let data = doc.data(s);
        let res = doc.at(&s.d, "Resources");
        let none = Dict::default();
        let res = res.dict().or(own).unwrap_or(&none);
        let group = doc.at(&s.d, "Group");
        let group = group.dict().filter(|g| doc.at(g, "S").name() == "Transparency");
        self.within(|d| {
            if let Some(m) = affine(&doc.nums(s.d.raw("Matrix"))) { d.g.m = d.g.m.mul(&m); }
            d.base = d.g.m;
            if let Some(b) = doc.rect(s.d.raw("BBox")) { d.edge(&b); }
            let b = d.clip();
            if b.empty() { return; }
            // it is drawn for itself first, and then goes on the page as a whole
            let whole = group.is_some_and(|g| d.g.fa < 1. || d.g.mode != SRC_OVER || d.g.soft.is_some() || doc.at(g, "I").yes() && doc.at(res, "ExtGState").is());
            if !whole { d.run(&data, res); return; }
            let (a, mode) = ((d.g.fa.clamp(0., 1.) * 255. + 0.5) as u32, d.g.mode);
            d.a.fuel.burn(b.w() as usize * b.h() as usize / 300);
            let soft = d.soft(&b);
            d.r.save_layer(Some(b.f()), a as u8, Some(Rc::new(Paint { color: a << 24, mode: if soft { SRC_OVER } else { mode }, ..Default::default() })));
            let was = d.g.clone();
            (d.g.fa, d.g.la, d.g.mode, d.g.soft) = (1., 1., SRC_OVER, None);
            let n = d.r.depth();
            d.run(&data, res);
            while d.r.depth() > n { d.r.restore(); }
            d.g = was;
            d.r.restore();
            if soft { d.unsoft(&b); }
        });
    }
    /// Is this seen? A layer, or something that depends on several of them
    fn seen(&self, o: &Obj) -> bool {
        if self.a.off.is_empty() { return true; }
        if let Obj::Ref(i, _) = o { if self.a.off.contains(i) { return false; } }
        let d = self.a.doc.get(o);
        let Some(d) = d.dict().filter(|d| self.a.doc.at(d, "Type").name() == "OCMD") else { return true };
        let ve = self.a.doc.at(d, "VE");
        if !ve.arr().is_empty() { return self.said(&ve, 0); }
        let l = d.raw("OCGs");
        let l = if let Obj::Ref(i, _) = l { if self.a.off.contains(i) { return self.a.doc.at(d, "P").name().ends_with("Off"); } self.a.doc.get(l) } else { l.clone() };
        let on: Vec<bool> = l.arr().iter().map(|o| !matches!(o, Obj::Ref(i, _) if self.a.off.contains(i))).collect();
        if on.is_empty() { return true; }
        match self.a.doc.at(d, "P").name() { "AllOn" => on.iter().all(|v| *v), "AnyOff" => on.iter().any(|v| !v), "AllOff" => !on.iter().any(|v| *v), _ => on.iter().any(|v| *v) }
    }

    /// Not, or, and
    fn said(&self, o: &Obj, depth: u32) -> bool {
        let v = self.a.doc.get(o);
        let Some((k, l)) = v.arr().split_first() else { return !matches!(o, Obj::Ref(i, _) if self.a.off.contains(i)) };
        if depth > 8 || !self.a.fuel.burn(l.len()) { return true; }
        match k.name() { "Not" => !l.first().is_some_and(|o| self.said(o, depth + 1)), "Or" => l.iter().any(|o| self.said(o, depth + 1)), _ => l.iter().all(|o| self.said(o, depth + 1)) }
    }

    // ---- text ----
    fn face(&self, o: &Obj) -> Option<Rc<Face>> {
        let d = self.a.doc.get(o);
        let key = match (o, &d) { (Obj::Ref(i, _), _) => (*i, 0), (_, Obj::Dict(d)) => (0, Rc::as_ptr(d) as usize), _ => return None };
        if let Some(f) = self.a.faces.borrow().get(&key) { return f.1.clone(); }
        let f = d.dict().and_then(|d| Face::of(self.a.doc, d)).map(Rc::new);
        // (its dictionary stays with it, or another one could come to lie in the same place)
        self.a.faces.borrow_mut().insert(key, (d.clone(), f.clone()));
        f
    }
    /// Draws a text and moves on. `cut`: letters that become a clip
    fn text(&mut self, s: &[u8], tm: &mut Matrix, cut: &mut Path, own: &Dict) {
        let Some(f) = self.g.font.clone() else { return };
        let (mut i, down, size, th) = (0, f.down(), self.g.size, self.g.th);
        let (mut all, tr) = (Path::default(), self.g.tr);
        while i < s.len() {
            let (c, n) = f.next(&s[i..]);
            i += n.max(1);
            if !self.a.fuel.burn(4) { return; }
            let l = f.letter(self.a.doc, self.a.fonts, c);
            let mut at = tm.mul(&Matrix([size * th, 0., 0., 0., size, self.g.rise, 0., 0., 1.]));
            if let Some((_, x, y)) = l.down { at = at.mul(&Matrix::translate(-x, -y)); }
            if let Some(p) = &l.path { if tr != 3 { all.add(p, &at); } }
            if let (Some(p), true) = (&l.page, self.depth < 12 && tr != 3) {
                let data = self.a.doc.data(p);
                let m = self.g.m.mul(&at).mul(&f.m);
                self.within(|d| { d.g.m = m; d.base = m; d.run(&data, f.own.as_ref().unwrap_or(own)); });
            }
            let more = self.g.tc + if c == 32 && n == 1 { self.g.tw } else { 0. };
            *tm = tm.mul(&match l.down { Some((w, ..)) if down => Matrix::translate(0., w * size + more), _ => Matrix::translate((l.width * size + more) * th, 0.) });
        }
        if all.is_empty() { return; }
        let mut p = all.clone();
        p.transform(&self.g.m);
        if matches!(tr, 0 | 2 | 4 | 6) { let ink = self.g.fill.clone(); self.shape(&p, &ink, self.g.fa); }
        if matches!(tr, 1 | 2 | 5 | 6) { self.stroked(&all); }
        if tr >= 4 { cut.add(&p, &Matrix::ID); }
    }

    // ---- the orders ----
    fn colour(&mut self, v: &[Obj], line: bool, own: &Dict) {
        let doc = self.a.doc;
        let sp = if line { self.g.lines.clone() } else { self.g.fills.clone() };
        let n: Vec<f32> = v.iter().filter_map(|o| o.num()).map(|v| v as f32).collect();
        let ink = if let (Space::Pattern(under), Some(Obj::Name(k))) = (&*sp, v.last()) {
            let all = doc.at(own, "Pattern");
            let o = all.dict().map_or(Obj::Null, |d| doc.at(d, k));
            let Some(d) = o.dict() else { return };
            if doc.at(d, "PatternType").int() == Some(2) {
                let cs = doc.at(own, "ColorSpace");
                let Some(s) = Shade::of(doc, d.raw("Shading"), cs.dict()) else { return };
                Ink::Shade(Rc::new(s), self.base.mul(&affine(&doc.nums(d.raw("Matrix"))).unwrap_or(Matrix::ID)))
            } else if let Obj::Stream(s) = &o { Ink::Tiles(s.clone(), under.as_ref().map(|u| argb(u.rgb(&n)))) } else { return }
        } else { Ink::Flat(argb(sp.rgb(&n))) };
        if line { self.g.line = ink } else { self.g.fill = ink }
    }
    fn space(&mut self, s: Space, line: bool) {
        let ink = Ink::Flat(argb(s.rgb(&s.first())));
        if line { (self.g.lines, self.g.line) = (Rc::new(s), ink) } else { (self.g.fills, self.g.fill) = (Rc::new(s), ink) }
    }
    fn state(&mut self, d: &Dict) {
        let doc = self.a.doc;
        for (k, v) in d.each() {
            let v = doc.get(v);
            match &**k {
                "LW" => self.g.lw = v.f().abs(), "LC" => self.g.cap = v.f() as u8, "LJ" => self.g.join = v.f() as u8, "ML" => self.g.miter = v.f(),
                "D" => if let [a, p] = v.arr() { self.dash(&doc.nums(a), doc.get(p).f()); },
                "CA" => self.g.la = v.f(), "ca" => self.g.fa = v.f(),
                "BM" => { let l = [v.clone()]; let l = if v.arr().is_empty() { &l[..] } else { v.arr() }; self.g.mode = l.iter().find_map(|n| blend(doc.get(n).name())).unwrap_or(SRC_OVER); }
                "SMask" => self.g.soft = if let Obj::Dict(d) = &v { Some(Rc::new(Soft { d: d.clone(), m: self.g.m, made: Default::default() })) } else { None },
                "Font" => if let [f, s] = v.arr() { self.g.font = self.face(f); self.g.size = doc.get(s).f(); },
                _ => {}
            }
        }
    }
    fn dash(&mut self, v: &[f32], p: f32) { let ok = v.iter().all(|v| *v >= 0. && v.is_finite()) && p.is_finite(); self.g.dash = Rc::new((if ok { v.iter().take(64).copied().collect() } else { vec![] }, if ok { p } else { 0. })); }
    fn run(&mut self, d: &[u8], own: &Dict) {
        let doc = self.a.doc;
        let find = |kind: &str, n: &str| -> Obj { let l = doc.at(own, kind); l.dict().map_or(Obj::Null, |d| d.raw(n).clone()) };
        let floor = self.st.len();
        let mut l = Lex::new(d, 0);
        let (mut v, mut p, mut clip): (Vec<Obj>, Path, Option<bool>) = (vec![], Path::default(), None);
        let (mut tm, mut lm, mut cut) = (Matrix::ID, Matrix::ID, Path::default());
        // for each marked part: is it one that nobody sees?
        let mut marks: Vec<bool> = vec![];
        while let Some(o) = l.next(false) {
            let Obj::Word(w) = o else { if v.len() < 1024 { v.push(o); } continue };
            if !self.a.fuel.burn(1) { return; }
            let f = |i: usize| v.get(i).map_or(0., |o| o.f());
            let name = |i: usize| v.get(i).map_or("", |o| o.name());
            macro_rules! paint { ($fill:expr, $line:expr) => {{
                if let Some(eo) = $fill { self.filled(&p, eo); }
                if $line { let q = std::mem::take(&mut p); self.stroked(&q); p = q; }
                if let Some(eo) = clip.take() { let mut q = std::mem::take(&mut p); q.even_odd = eo; q.transform(&self.g.m); if q.p.iter().all(|p| p.0.is_finite() && p.1.is_finite()) && self.a.fuel.burn(q.p.len() + 20) { self.r.clip_path(&q, 1); } }
                p = Path::default();
            }} }
            match &*w {
                "q" => if self.st.len() < 512 { self.st.push(self.g.clone()); self.r.save(); },
                "Q" => if self.st.len() > floor { self.g = self.st.pop().unwrap(); self.r.restore(); },
                "cm" => if let Some(m) = affine(&[f(0), f(1), f(2), f(3), f(4), f(5)]) { self.g.m = self.g.m.mul(&m); },
                "w" => self.g.lw = f(0).abs(), "J" => self.g.cap = f(0) as u8, "j" => self.g.join = f(0) as u8, "M" => self.g.miter = f(0),
                "d" => { let a: Vec<f32> = v.first().map_or(vec![], |a| a.arr().iter().map(|o| o.f()).collect()); let q = f(1); self.dash(&a, q); }
                "gs" => { let o = doc.get(&find("ExtGState", name(0))); if let Some(d) = o.dict() { self.state(d); } }
                "m" => p.move_to(f(0), f(1)),
                "l" => p.line_to(f(0), f(1)),
                "c" => p.cubic_to(f(0), f(1), f(2), f(3), f(4), f(5)),
                "v" => { let (x, y) = p.last(); p.cubic_to(x, y, f(0), f(1), f(2), f(3)); }
                "y" => p.cubic_to(f(0), f(1), f(2), f(3), f(2), f(3)),
                "h" => p.close(),
                "re" => { let (x, y, w, h) = (f(0), f(1), f(2), f(3)); p.move_to(x, y); p.line_to(x + w, y); p.line_to(x + w, y + h); p.line_to(x, y + h); p.close(); }
                "S" => paint!(None::<bool>, true), "s" => { p.close(); paint!(None::<bool>, true) }
                "f" | "F" => paint!(Some(false), false), "f*" => paint!(Some(true), false),
                "B" => paint!(Some(false), true), "B*" => paint!(Some(true), true),
                "b" => { p.close(); paint!(Some(false), true) } "b*" => { p.close(); paint!(Some(true), true) }
                "n" => paint!(None::<bool>, false),
                "W" => clip = Some(false), "W*" => clip = Some(true),
                "BT" => { tm = Matrix::ID; lm = tm; }
                "ET" => if !cut.is_empty() { self.r.clip_path(&std::mem::take(&mut cut), 1); },
                "Tc" => self.g.tc = f(0), "Tw" => self.g.tw = f(0), "Tz" => self.g.th = f(0) / 100., "TL" => self.g.tl = f(0), "Ts" => self.g.rise = f(0), "Tr" => self.g.tr = f(0) as i64,
                "Tf" => { self.g.font = self.face(&find("Font", name(0))); self.g.size = f(1); }
                "Td" | "TD" => { if &*w == "TD" { self.g.tl = -f(1); } lm = lm.mul(&Matrix::translate(f(0), f(1))); tm = lm; }
                "Tm" => if let Some(m) = affine(&[f(0), f(1), f(2), f(3), f(4), f(5)]) { lm = m; tm = m; },
                "T*" => { lm = lm.mul(&Matrix::translate(0., -self.g.tl)); tm = lm; }
                "Tj" => if let Some(s) = v.last() { self.text(s.str(), &mut tm, &mut cut, own); },
                "'" | "\"" => {
                    if &*w == "\"" { (self.g.tw, self.g.tc) = (f(0), f(1)); }
                    lm = lm.mul(&Matrix::translate(0., -self.g.tl)); tm = lm;
                    if let Some(s) = v.last() { self.text(s.str(), &mut tm, &mut cut, own); }
                }
                "TJ" => if let Some(a) = v.last() { for o in a.arr() { match o {
                    Obj::Str(s) => self.text(s, &mut tm, &mut cut, own),
                    o => { let k = -o.f() / 1000. * self.g.size; tm = tm.mul(&if self.g.font.as_ref().is_some_and(|f| f.down()) { Matrix::translate(0., k) } else { Matrix::translate(k * self.g.th, 0.) }); }
                } } },
                // a letter that is a small page: with the second one the colours are those of the text
                "d1" => self.fixed = true,
                "sh" => {
                    let cs = doc.at(own, "ColorSpace");
                    if let (0, Some(s)) = (self.hide, Shade::of(doc, &find("Shading", name(0)), cs.dict())) {
                        let m = self.g.m;
                        self.r.save();
                        if let Some(b) = s.bounds { self.edge(&[b.l, b.t, b.r, b.b]); }
                        let mut q = Path::default(); q.rect(&self.clip().f(), true);
                        // (what lies behind it only counts in a pattern)
                        let b = self.clip();
                        if !b.empty() { if let Some(sh) = self.shaded(&s, &m, &b, false) {
                            let layer = self.soft(&b);
                            self.r.path(&q, &Paint { color: ((self.g.fa.clamp(0., 1.) * 255. + 0.5) as u32) << 24, mode: if layer { SRC_OVER } else { self.g.mode }, shader: Some(sh), ..Default::default() });
                            if layer { self.unsoft(&b); }
                        } }
                        self.r.restore();
                    }
                }
                "Do" => {
                    let o = find("XObject", name(0));
                    if let Obj::Stream(s) = doc.get(&o) {
                        if self.seen(s.d.raw("OC")) { match doc.at(&s.d, "Subtype").name() { "Image" => { let cs = doc.at(own, "ColorSpace"); self.image(&s, cs.dict()); } "Form" => self.form(&s, Some(own)), _ if s.d.has("BBox") => self.form(&s, Some(own)), _ => {} } }
                    }
                }
                "BI" => { if let Some(s) = inline(doc, &mut l) { let cs = doc.at(own, "ColorSpace"); self.image(&s, cs.dict()); } }
                "BMC" | "BDC" => { let off = name(0) == "OC" && !self.seen(&find("Properties", name(1))); marks.push(off); self.hide += off as u32; }
                "EMC" => if marks.pop() == Some(true) { self.hide -= 1; },
                _ if self.fixed => {}
                "g" | "G" => { let line = &*w == "G"; self.space(Space::Grey, line); self.colour(&v, line, own); }
                "rg" | "RG" => { let line = &*w == "RG"; self.space(Space::Rgb, line); self.colour(&v, line, own); }
                "k" | "K" => { let line = &*w == "K"; self.space(Space::Cmyk, line); self.colour(&v, line, own); }
                "cs" | "CS" => { let cs = doc.at(own, "ColorSpace"); if let Some(s) = v.last().and_then(|o| Space::of(doc, o, cs.dict(), 0)) { self.space(s, &*w == "CS"); } }
                "sc" | "scn" => self.colour(&v, false, own), "SC" | "SCN" => self.colour(&v, true, own),
                _ => {}
            }
            v.clear();
        }
        for m in marks { self.hide -= m as u32; }
        while self.st.len() > floor { self.g = self.st.pop().unwrap(); self.r.restore(); }
    }
}
fn snap(r: &Rect) -> IRect {
    let f = |v: f32| (v.clamp(-1e7, 1e7) + 0.5).floor() as i32;
    let (l, t, mut e, mut b) = (f(r.l), f(r.t), f(r.r), f(r.b));
    // where it is thinner than a pixel it takes the one that it lies in
    let (l, t) = (if e <= l { let l = r.l.clamp(-1e7, 1e7).floor() as i32; e = l + 1; l } else { l }, if b <= t { let t = r.t.clamp(-1e7, 1e7).floor() as i32; b = t + 1; t } else { t });
    IRect::new(l, t, e, b)
}
/// A rectangle without a width or a height
fn flat(p: &Path) -> Option<Rect> { let b = p.bounds(); (p.p.len() >= 4 && (b.w() == 0.) != (b.h() == 0.)).then_some(b) }
/// A picture that stands in the contents themselves: names and values, ID, its bytes, EI
fn inline(doc: &Doc, l: &mut Lex) -> Option<Stream> {
    let mut d = Dict::default();
    loop { match l.next(false)? { Obj::Name(k) => d.0.push((k, l.next(false)?)), Obj::Word(w) if &*w == "ID" => break, _ => {} } }
    let from = l.at + 1;
    // Its length is only known if it is not packed. Else it ends at the next EI that something sensible follows.
    let packed = doc.either(&d, "Filter", "F").is();
    let size = if packed { None } else {
        let n = |a: &str, b: &str| doc.either(&d, a, b).int().and_then(|v| usize::try_from(v).ok());
        let c = match doc.either(&d, "ColorSpace", "CS").name() { "DeviceRGB" | "RGB" => 3, "DeviceCMYK" | "CMYK" => 4, _ => 1 };
        let bits = if doc.either(&d, "ImageMask", "IM").yes() { 1 } else { n("BitsPerComponent", "BPC").unwrap_or(8) };
        n("Width", "W").and_then(|w| w.checked_mul(c * bits.min(16))).and_then(|w| w.div_ceil(8).checked_mul(n("Height", "H")?))
    };
    let mut at = size.map(|s| from.saturating_add(s)).filter(|a| *a < l.d.len()).unwrap_or(from);
    loop {
        let e = find(l.d, b"EI", at)?;
        let after = &l.d[e + 2..(e + 12).min(l.d.len())];
        if (e <= from || white(l.d[e - 1]) || size.is_some()) && after.first().is_none_or(|b| white(*b)) && after.iter().all(|b| white(*b) || (32..127).contains(b)) {
            let own = l.d.get(from..e.max(from))?.to_vec();
            l.at = e + 2;
            return Some(Stream { d, at: 0, len: 0, own: Some(Rc::new(own)), id: (0, 0) });
        }
        at = e + 2;
    }
}
