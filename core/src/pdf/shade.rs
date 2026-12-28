//! What changes from one colour to another: along a line, between two circles, by a function of the place, or over a net of triangles and bent patches. It is worked out for each pixel of the screen.
use super::colour::{argb, Func, Space};
use super::*;
use crate::gfx::geom::{IRect, Matrix, Rect};
use crate::gfx::paint::premul;

enum Way { Place(Matrix, [f32; 4], Func), Line([f32; 4]), Circles([f32; 6]), /* corners in threes, each with a colour, or what its function takes */ Net(Vec<([f32; 2], [f32; 4])>) }
pub struct Shade { way: Way, /* 1024 colours along the function */ ramp: Vec<u32>, dom: [f32; 2], on: [bool; 2], space: Space, back: u32, pub bounds: Option<Rect> }
const FINE: usize = 1024;
impl Shade {
    pub fn of(doc: &Doc, o: &Obj, own: Option<&Dict>) -> Option<Shade> {
        let o = doc.get(o);
        let d = o.dict()?;
        let space = Space::of(doc, d.raw("ColorSpace"), own, 0)?;
        let f = if d.has("Function") { Some(Func::of(doc, d.raw("Function"), 0)?) } else { None };
        let kind = doc.at(d, "ShadingType").int()?;
        let c = doc.nums(d.raw("Coords"));
        let mut dom = <[f32; 2]>::try_from(doc.nums(d.raw("Domain"))).unwrap_or([0., 1.]);
        let on = doc.at(d, "Extend");
        let on = [0, 1].map(|i| on.arr().get(i).is_some_and(|v| doc.get(v).yes()));
        let way = match kind {
            1 => {
                let m = match doc.nums(d.raw("Matrix"))[..] { [a, b, c, d, e, f] => Matrix([a, c, e, b, d, f, 0., 0., 1.]), _ => Matrix::ID };
                Way::Place(m.invert()?, doc.nums(d.raw("Domain")).try_into().unwrap_or([0., 1., 0., 1.]), f?)
            }
            2 => Way::Line(c.try_into().ok()?),
            3 => Way::Circles(c.try_into().ok()?),
            4..=7 => {
                let Obj::Stream(s) = &o else { return None };
                let dec = doc.nums(d.raw("Decode"));
                if f.is_some() { dom = [*dec.get(4)?, *dec.get(5)?]; }
                Way::Net(net(doc, s, kind, &dec, if f.is_some() { 1 } else { space.n() })?)
            }
            _ => return None,
        };
        let ramp = if let (Some(f), false) = (match &way { Way::Place(..) => None, _ => Func::of(doc, d.raw("Function"), 0) }, kind == 1) {
            (0..FINE).map(|i| { let mut v = vec![]; f.at(&[dom[0] + (dom[1] - dom[0]) * i as f32 / (FINE - 1) as f32], &mut v); premul(argb(space.rgb(&v))) }).collect()
        } else { vec![] };
        if ramp.is_empty() && matches!(way, Way::Line(_) | Way::Circles(_)) { return None; }
        let b = doc.nums(d.raw("Background"));
        let back = if b.is_empty() { 0 } else { premul(argb(space.rgb(&b))) };
        Some(Shade { way, ramp, dom, on, space, back, bounds: doc.rect(d.raw("BBox")).map(|r| Rect::new(r[0], r[1], r[2], r[3])) })
    }
    fn along(&self, t: f32) -> u32 { self.ramp[((t.clamp(0., 1.) * (FINE - 1) as f32 + 0.5) as usize).min(FINE - 1)] }
    fn mixed(&self, c: [f32; 4]) -> u32 { if self.ramp.is_empty() { premul(argb(self.space.rgb(&c))) } else { let [a, b] = self.dom; self.along(if b != a { (c[0] - a) / (b - a) } else { 0. }) } }
    /// Pixels of `r`, multiplied by their alpha; `m` leads from the shading to the screen. `back`: with the colour that is where it says nothing
    pub fn paint(&self, m: &Matrix, r: &IRect, back: bool, fuel: &Fuel) -> Option<Vec<u32>> {
        let (w, h) = (r.w() as usize, r.h() as usize);
        let none = if back { self.back } else { 0 };
        let mut o = vec![none; w * h];
        let inv = m.invert()?;
        if let Way::Net(t) = &self.way {
            for c in t.chunks_exact(3) { if fuel.out() { break; } self.triangle([c[0], c[1], c[2]].map(|(p, c)| (m.map(p[0], p[1]), c)), r, &mut o, fuel); }
        } else { self.fill(&inv, r, &mut o, fuel); }
        if let (Some(b), true) = (&self.bounds, back) {
            for (y, l) in o.chunks_exact_mut(w).enumerate() { for (x, p) in l.iter_mut().enumerate() { let (u, v) = inv.map(r.l as f32 + x as f32 + 0.5, r.t as f32 + y as f32 + 0.5); if u < b.l || u > b.r || v < b.t || v > b.b { *p = 0; } } }
        }
        Some(o)
    }
    fn fill(&self, inv: &Matrix, r: &IRect, o: &mut [u32], fuel: &Fuel) {
        let (w, h) = (r.w() as usize, r.h() as usize);
        for y in 0..h {
            if !fuel.burn(w / 20 + 1) { break; }
            for x in 0..w {
                let (px, py) = inv.map(r.l as f32 + x as f32 + 0.5, r.t as f32 + y as f32 + 0.5);
                let t = match &self.way {
                    Way::Place(to, d, f) => {
                        let (u, v) = to.map(px, py);
                        if u >= d[0] && u <= d[1] && v >= d[2] && v <= d[3] { let mut c = vec![]; f.at(&[u, v], &mut c); o[y * w + x] = premul(argb(self.space.rgb(&c))); }
                        continue;
                    }
                    Way::Line([x0, y0, x1, y1]) => { let (dx, dy) = (x1 - x0, y1 - y0); let n = dx * dx + dy * dy; if n == 0. { continue; } Some(((px - x0) * dx + (py - y0) * dy) / n).filter(|t| (*t >= 0. || self.on[0]) && (*t <= 1. || self.on[1])) }
                    Way::Circles(c) => self.circles(c, px, py),
                    Way::Net(_) => None,
                };
                if let Some(t) = t { o[y * w + x] = self.along(t); }
            }
        }
    }
    /// The last of all circles between the two, and beyond them, that goes through a point
    fn circles(&self, c: &[f32; 6], x: f32, y: f32) -> Option<f32> {
        let [x0, y0, r0, x1, y1, r1] = c.map(|v| v as f64);
        let (cx, cy, dr) = (x1 - x0, y1 - y0, r1 - r0);
        let (px, py) = (x as f64 - x0, y as f64 - y0);
        let (a, b, c) = (cx * cx + cy * cy - dr * dr, px * cx + py * cy + r0 * dr, px * px + py * py - r0 * r0);
        let ok = |t: f64| (r0 + t * dr >= 0. && (t >= 0. || self.on[0]) && (t <= 1. || self.on[1])).then_some(t as f32);
        if a.abs() < 1e-9 { return if b == 0. { None } else { ok(c / (2. * b)) }; }
        let q = b * b - a * c;
        if q < 0. { return None; }
        let s = q.sqrt();
        let (t, u) = ((b + s) / a, (b - s) / a);
        ok(t.max(u)).or_else(|| ok(t.min(u)))
    }
    fn triangle(&self, p: [((f32, f32), [f32; 4]); 3], r: &IRect, o: &mut [u32], fuel: &Fuel) {
        let [(a, ca), (b, cb), (c, cc)] = p;
        let all = [a.0, a.1, b.0, b.1, c.0, c.1];
        if all.iter().any(|v| !v.is_finite()) { return; }
        let area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
        if area == 0. { return; }
        let lim = |v: f32, lo: i32, hi: i32| (v.clamp(-1e8, 1e8) as i32).clamp(lo, hi);
        let (t, e) = (lim((a.1.min(b.1).min(c.1) - 0.5).ceil(), r.t, r.b), lim((a.1.max(b.1).max(c.1) - 0.5).floor() + 1., r.t, r.b));
        // a little larger than it is: neighbours must not leave a line between them
        let edge = -0.002;
        for y in t..e {
            let (l, q) = (lim((a.0.min(b.0).min(c.0) - 0.5).ceil(), r.l, r.r), lim((a.0.max(b.0).max(c.0) - 0.5).floor() + 1., r.l, r.r));
            if !fuel.burn((q - l).max(0) as usize / 50 + 1) { return; }
            for x in l..q {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let v = ((px - a.0) * (c.1 - a.1) - (py - a.1) * (c.0 - a.0)) / area;
                let u = ((b.0 - a.0) * (py - a.1) - (b.1 - a.1) * (px - a.0)) / area;
                if v < edge || u < edge || v + u > 1. - edge { continue; }
                o[(y - r.t) as usize * r.w() as usize + (x - r.l) as usize] = self.mixed(std::array::from_fn(|k| ca[k] + v * (cb[k] - ca[k]) + u * (cc[k] - ca[k])));
            }
        }
    }
}
type Corner = ([f32; 2], [f32; 4]);
/// The triangles of the kinds 4 to 7
fn net(doc: &Doc, s: &Stream, kind: i64, dec: &[f32], n: usize) -> Option<Vec<Corner>> {
    let of = |k: &str| doc.at(&s.d, k).int().unwrap_or(0);
    let (bc, bv, bf) = (of("BitsPerCoordinate").clamp(1, 32) as usize, of("BitsPerComponent").clamp(1, 16) as usize, of("BitsPerFlag").clamp(0, 8) as usize);
    if dec.len() < 4 + 2 * n || n == 0 { return None; }
    let d = doc.data(s);
    let mut at = 0usize;
    let mut bits = |k: usize| -> Option<u32> { if at + k > d.len() * 8 { return None; } let mut v = 0u64; for i in 0..5 { v = v << 8 | d.get(at / 8 + i).copied().unwrap_or(0) as u64; } let v = v >> (40 - at % 8 - k) & ((1u64 << k) - 1); at += k; Some(v as u32) };
    let span = |v: u32, k: usize, i: usize| dec[2 * i] + v as f32 / ((1u64 << k) - 1) as f32 * (dec[2 * i + 1] - dec[2 * i]);
    let mut o: Vec<Corner> = vec![];
    macro_rules! point { () => { [span(bits(bc)?, bc, 0), span(bits(bc)?, bc, 1)] } }
    macro_rules! tint { () => {{ let mut c = [0f32; 4]; for i in 0..n { let v = span(bits(bv)?, bv, 2 + i); if i < 4 { c[i] = v; } } c }} }
    const MOST: usize = 1 << 20;
    let mut read = || -> Option<()> {
        match kind {
            4 => {
                let mut last: Vec<Corner> = vec![];
                while o.len() < MOST {
                    let f = bits(bf)?;
                    let v = (point!(), tint!());
                    bits((8 - (bf + 2 * bc + n * bv) % 8) % 8)?;
                    if f & 3 == 0 || last.len() < 3 { if last.len() >= 3 { last.clear(); } last.push(v); } else { let (a, b) = (if f & 3 == 1 { last[1] } else { last[0] }, last[2]); last = vec![a, b, v]; }
                    if last.len() == 3 { o.extend(&last); }
                }
            }
            5 => {
                let w = of("VerticesPerRow").clamp(2, 1 << 16) as usize;
                let mut up: Vec<Corner> = vec![];
                while o.len() < MOST {
                    let mut l = vec![];
                    for _ in 0..w { l.push((point!(), tint!())); bits((8 - (2 * bc + n * bv) % 8) % 8)?; }
                    for i in 1..up.len() { o.extend([up[i - 1], up[i], l[i - 1], up[i], l[i], l[i - 1]]); }
                    up = l;
                }
            }
            _ => {
                let more = if kind == 7 { 16 } else { 12 };
                let (mut p, mut c) = ([[0f32; 2]; 16], [[0f32; 4]; 4]);
                let mut first = true;
                while o.len() < MOST {
                    let f = if first { bits(bf)?; 0 } else { bits(bf)? & 3 } as usize;
                    first = false;
                    // one edge and two colours are those of the last patch
                    let from = if f == 0 { 0 } else {
                        let (q, k) = (p, c);
                        for i in 0..4 { p[i] = q[(3 * f + i) % 12]; }
                        (c[0], c[1]) = (k[f], k[(f + 1) % 4]);
                        4
                    };
                    for v in &mut p[from..more] { *v = point!(); }
                    for v in &mut c[if f == 0 { 0 } else { 2 }..] { *v = tint!(); }
                    // (each patch begins with a new byte)
                    bits((8 - (bf + 2 * bc * (more - from) + n * bv * if f == 0 { 4 } else { 2 }) % 8) % 8)?;
                    patch(&p, &c, kind == 7, &mut o);
                }
            }
        }
        Some(())
    };
    // it ends in the middle of something: that is the end
    let _ = read();
    Some(o)
}
/// A bent patch as small flat pieces
fn patch(p: &[[f32; 2]; 16], c: &[[f32; 4]; 4], whole: bool, o: &mut Vec<Corner>) {
    // around the edge, then inside; as a table of four times four
    const AT: [(usize, usize); 16] = [(0, 0), (0, 1), (0, 2), (0, 3), (1, 3), (2, 3), (3, 3), (3, 2), (3, 1), (3, 0), (2, 0), (1, 0), (1, 1), (1, 2), (2, 2), (2, 1)];
    let mut g = [[[0f32; 2]; 4]; 4];
    for (i, (a, b)) in AT.iter().enumerate() { g[*a][*b] = p[i]; }
    if !whole {
        // the four in the middle follow from the edges
        for k in 0..2 {
            let e = |a: usize, b: usize| g[a][b][k];
            let v = [
                (-4. * e(0, 0) + 6. * (e(0, 1) + e(1, 0)) - 2. * (e(0, 3) + e(3, 0)) + 3. * (e(3, 1) + e(1, 3)) - e(3, 3)) / 9., (-4. * e(0, 3) + 6. * (e(0, 2) + e(1, 3)) - 2. * (e(0, 0) + e(3, 3)) + 3. * (e(3, 2) + e(1, 0)) - e(3, 0)) / 9.,
                (-4. * e(3, 3) + 6. * (e(3, 2) + e(2, 3)) - 2. * (e(3, 0) + e(0, 3)) + 3. * (e(0, 2) + e(2, 0)) - e(0, 0)) / 9., (-4. * e(3, 0) + 6. * (e(3, 1) + e(2, 0)) - 2. * (e(3, 3) + e(0, 0)) + 3. * (e(0, 1) + e(2, 3)) - e(0, 3)) / 9.];
            for (i, v) in v.iter().enumerate() { let (a, b) = AT[12 + i]; g[a][b][k] = *v; }
        }
    }
    const N: usize = 10;
    let b = |t: f32| { let u = 1. - t; [u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t] };
    let at = |i: usize, j: usize| -> Corner {
        let (u, v) = (i as f32 / N as f32, j as f32 / N as f32);
        let (bu, bv) = (b(u), b(v));
        let mut q = [0f32; 2];
        for a in 0..4 { for d in 0..4 { for k in 0..2 { q[k] += bu[a] * bv[d] * g[a][d][k]; } } }
        // the colours belong to the corners in the order of the points: (0, 0), (0, 3), (3, 3), (3, 0)
        (q, std::array::from_fn(|k| (1. - u) * ((1. - v) * c[0][k] + v * c[1][k]) + u * ((1. - v) * c[3][k] + v * c[2][k])))
    };
    for i in 0..N { for j in 0..N { let (a, b, d, e) = (at(i, j), at(i, j + 1), at(i + 1, j), at(i + 1, j + 1)); o.extend([a, b, d, b, e, d]); } }
}
