//! Colours of a PDF file as red, green and blue, and the functions that they, soft edges and shadings are made with.
use super::*;

// ---- functions ----
pub enum Func {
    /// Points on a grid: how many for each input, values of each point, inputs and outputs from-to
    Points { dom: Vec<[f32; 2]>, size: Vec<usize>, enc: Vec<[f32; 2]>, n: usize, v: Vec<f32>, dec: Vec<[f32; 2]> },
    Power { dom: [f32; 2], a: Vec<f32>, b: Vec<f32>, e: f32 },
    Parts { dom: [f32; 2], f: Vec<Func>, at: Vec<f32>, enc: Vec<[f32; 2]> },
    Code { dom: Vec<[f32; 2]>, range: Vec<[f32; 2]>, c: Vec<Do> },
    /// One for each output
    All(Vec<Func>), Same,
}
pub enum Do { Num(f32), Op(u8), If(Vec<Do>), Else(Vec<Do>, Vec<Do>) }
const OPS: [&str; 41] = ["abs", "add", "and", "atan", "bitshift", "ceiling", "copy", "cos", "cvi", "cvr", "div", "dup", "eq", "exch", "exp", "false", "floor", "ge", "gt", "idiv", "index", "le", "ln", "log", "lt", "mod", "mul", "ne", "neg", "not", "or", "pop", "roll", "round", "sin", "sqrt", "sub", "true", "truncate", "xor", ""];
fn pairs(v: &[f32]) -> Vec<[f32; 2]> { v.chunks_exact(2).map(|c| [c[0], c[1]]).collect() }
fn cut(v: f32, r: [f32; 2]) -> f32 { v.max(r[0]).min(r[1].max(r[0])) }
impl Func {
    pub fn of(doc: &Doc, o: &Obj, depth: u32) -> Option<Func> {
        if depth > 8 { return None; }
        let o = doc.get(o);
        if !o.arr().is_empty() { return Some(Func::All(o.arr().iter().take(32).map(|f| Func::of(doc, f, depth + 1)).collect::<Option<_>>()?)); }
        if o.name() == "Identity" { return Some(Func::Same); }
        let d = o.dict()?;
        let (dom, range) = (pairs(&doc.nums(d.raw("Domain"))), pairs(&doc.nums(d.raw("Range"))));
        Some(match doc.at(d, "FunctionType").int()? {
            0 => {
                let Obj::Stream(s) = &o else { return None };
                let size: Vec<usize> = doc.nums(d.raw("Size")).iter().map(|v| (*v as usize).max(1)).collect();
                let (bits, n) = (doc.at(d, "BitsPerSample").int()?.clamp(1, 32) as usize, range.len());
                if size.is_empty() || size.len() != dom.len() || n == 0 || size.len() > 8 { return None; }
                let all = size.iter().try_fold(n, |a, b| a.checked_mul(*b)).filter(|a| *a <= 4 << 20)?;
                let data = doc.data(s);
                let top = if bits == 32 { u32::MAX as f32 } else { ((1u64 << bits) - 1) as f32 };
                let v = (0..all).map(|i| { let at = i * bits; let mut v = 0u64; for k in 0..5 { v = v << 8 | data.get(at / 8 + k).copied().unwrap_or(0) as u64; } (v >> (40 - at % 8 - bits) & ((1u64 << bits) - 1)) as f32 / top }).collect();
                let mut enc = pairs(&doc.nums(d.raw("Encode")));
                if enc.len() < size.len() { enc = size.iter().map(|s| [0., *s as f32 - 1.]).collect(); }
                let mut dec = pairs(&doc.nums(d.raw("Decode")));
                if dec.len() < n { dec = range; }
                Func::Points { dom, size, enc, n, v, dec }
            }
            2 => {
                let (mut a, mut b) = (doc.nums(d.raw("C0")), doc.nums(d.raw("C1")));
                if a.is_empty() { a = vec![0.]; }
                if b.is_empty() { b = vec![1.]; }
                Func::Power { dom: *dom.first().unwrap_or(&[0., 1.]), a, b, e: doc.at(d, "N").f() }
            }
            3 => {
                let f: Vec<Func> = doc.at(d, "Functions").arr().iter().take(4096).map(|f| Func::of(doc, f, depth + 1)).collect::<Option<_>>()?;
                let (at, enc) = (doc.nums(d.raw("Bounds")), pairs(&doc.nums(d.raw("Encode"))));
                if f.is_empty() || at.len() + 1 < f.len() || enc.len() < f.len() { return None; }
                Func::Parts { dom: *dom.first()?, f, at, enc }
            }
            4 => {
                let Obj::Stream(s) = &o else { return None };
                let data = doc.data(s);
                let mut l = Lex::new(&data, 0);
                if !matches!(l.next(false)?, Obj::Word(w) if &*w == "{") { return None; }
                Func::Code { dom, range, c: Self::code(&mut l, 0)? }
            }
            _ => return None,
        })
    }
    fn code(l: &mut Lex, depth: u32) -> Option<Vec<Do>> {
        if depth > 16 { return None; }
        let (mut v, mut parts) = (vec![], vec![]);
        loop {
            v.push(match l.next(false)? {
                Obj::Num(n) => Do::Num(n as f32),
                Obj::Bool(b) => Do::Num(b as i32 as f32),
                Obj::Word(w) => match &*w {
                    "{" => { parts.push(Self::code(l, depth + 1)?); continue }
                    "}" => return Some(v),
                    "if" => Do::If(parts.pop()?),
                    "ifelse" => { let b = parts.pop()?; Do::Else(parts.pop()?, b) }
                    w => Do::Op(OPS.iter().position(|o| *o == w)? as u8),
                },
                _ => return None,
            });
        }
    }
    fn run(c: &[Do], s: &mut Vec<f32>) -> Option<()> {
        for o in c {
            if s.len() > 100 { return None; }
            match o {
                Do::Num(n) => s.push(*n),
                Do::If(a) => if s.pop()? != 0. { Self::run(a, s)?; },
                Do::Else(a, b) => if s.pop()? != 0. { Self::run(a, s)?; } else { Self::run(b, s)?; },
                Do::Op(k) => {
                    let is = |b: bool| b as i32 as f32;
                    let name = OPS[*k as usize];
                    let v = match name {
                        "dup" => *s.last()?,
                        "false" => 0., "true" => 1.,
                        "pop" => { s.pop()?; continue }
                        "exch" => { let n = s.len(); if n < 2 { return None; } s.swap(n - 1, n - 2); continue }
                        "copy" => { let n = s.pop()? as usize; if n > s.len() { return None; } s.extend_from_within(s.len() - n..); continue }
                        "index" => { let n = s.pop()? as usize; *s.get(s.len().checked_sub(n.checked_add(1)?)?)? }
                        "roll" => { let (j, n) = (s.pop()? as i64, s.pop()? as usize); if n > s.len() { return None; } if n > 0 { let l = s.len(); s[l - n..].rotate_right(j.rem_euclid(n as i64) as usize); } continue }
                        "abs" | "ceiling" | "cos" | "cvi" | "cvr" | "floor" | "ln" | "log" | "neg" | "not" | "round" | "sin" | "sqrt" | "truncate" => {
                            let a = s.pop()?;
                            match name { "abs" => a.abs(), "ceiling" => a.ceil(), "cos" => a.to_radians().cos(), "cvi" | "truncate" => a.trunc(), "floor" => a.floor(), "ln" => a.ln(), "log" => a.log10(), "neg" => -a, "not" => is(a == 0.), "round" => (a + 0.5).floor(), "sin" => a.to_radians().sin(), "sqrt" => a.max(0.).sqrt(), _ => a }
                        }
                        _ => {
                            let (b, a) = (s.pop()?, s.pop()?);
                            let (i, j) = (a as i32, b as i32);
                            match name {
                                "add" => a + b, "sub" => a - b, "mul" => a * b, "div" => a / b, "exp" => a.powf(b), "atan" => { let d = a.atan2(b).to_degrees(); if d < 0. { d + 360. } else { d } }
                                "idiv" => i.checked_div(j)? as f32, "mod" => i.checked_rem(j)? as f32, "bitshift" => if j >= 0 { i.checked_shl(j as u32).unwrap_or(0) as f32 } else { i.checked_shr(j.unsigned_abs()).unwrap_or(0) as f32 },
                                "and" => (i & j) as f32, "or" => (i | j) as f32, "xor" => (i ^ j) as f32,
                                "eq" => is(a == b), "ne" => is(a != b), "lt" => is(a < b), "le" => is(a <= b), "gt" => is(a > b), "ge" => is(a >= b),
                                _ => return None,
                            }
                        }
                    };
                    s.push(if v.is_finite() { v } else { 0. });
                }
            }
        }
        Some(())
    }
    /// What comes out is put behind what is in `o`.
    pub fn at(&self, x: &[f32], o: &mut Vec<f32>) {
        let x0 = x.first().copied().unwrap_or(0.);
        match self {
            Func::Same => o.extend_from_slice(x),
            Func::All(l) => for f in l { f.at(x, o); },
            Func::Power { dom, a, b, e } => { let x = cut(x0, *dom); let p = if *e == 1. { x } else { x.max(0.).powf(*e) }; o.extend(a.iter().zip(b).map(|(a, b)| a + p * (b - a))); }
            Func::Parts { dom, f, at, enc } => {
                let x = cut(x0, *dom);
                let k = at[..f.len() - 1].iter().take_while(|b| x >= **b).count();
                let (a, b) = (if k == 0 { dom[0] } else { at[k - 1] }, if k + 1 < f.len() { at[k] } else { dom[1] });
                let t = if b > a { (x - a) / (b - a) } else { 0. };
                f[k].at(&[enc[k][0] + t * (enc[k][1] - enc[k][0])], o);
            }
            Func::Code { dom, range, c } => {
                let mut s: Vec<f32> = x.iter().zip(dom).map(|(x, d)| cut(*x, *d)).collect();
                let _ = Self::run(c, &mut s);
                let from = s.len().saturating_sub(range.len());
                for (i, r) in range.iter().enumerate() { o.push(cut(s.get(from + i).copied().unwrap_or(0.), *r)); }
            }
            Func::Points { dom, size, enc, n, v, dec } => {
                let m = size.len();
                // the point below on each axis, and how far it is to the next one
                let (mut at, mut part) = ([0usize; 8], [0f32; 8]);
                for i in 0..m {
                    let (d, e) = (dom[i], enc[i]);
                    let x = cut(x.get(i).copied().unwrap_or(0.), d);
                    let p = if d[1] > d[0] { e[0] + (x - d[0]) * (e[1] - e[0]) / (d[1] - d[0]) } else { e[0] }.clamp(0., size[i] as f32 - 1.);
                    at[i] = (p as usize).min(size[i].saturating_sub(2));
                    part[i] = p - at[i] as f32;
                }
                for k in 0..*n {
                    let mut sum = 0.;
                    for c in 0..1usize << m {
                        let (mut w, mut i, mut step) = (1., 0, 1);
                        for j in 0..m { let up = c >> j & 1; w *= if up == 1 { part[j] } else { 1. - part[j] }; i += (at[j] + up).min(size[j] - 1) * step; step *= size[j]; }
                        if w > 0. { sum += w * v[i * n + k]; }
                    }
                    o.push(dec[k][0] + sum * (dec[k][1] - dec[k][0]));
                }
            }
        }
    }
}

// ---- colour spaces ----
#[derive(Clone)]
pub enum Space { Grey, Rgb, Cmyk, /* from where to where the colours go */ Lab([f32; 4]), /* the highest number */ Index(Rc<Space>, usize, Rc<[u8]>), Ink(usize, Rc<Space>, Rc<Func>), /* nothing of it is printed */ Never(usize), Pattern(Option<Rc<Space>>) }
type Rgb = [f32; 3];
/// The inks of a printing press, alone and over each other, as they look on paper (SWOP): cyan, magenta and yellow in the bits of the number; with black there is hardly any light left.
const INKS: [Rgb; 16] = [
    [1., 1., 1.], [0., 0.682, 0.937], [0.925, 0., 0.549], [0.18, 0.192, 0.573], [1., 0.949, 0.], [0., 0.651, 0.318], [0.929, 0.11, 0.141], [0.212, 0.212, 0.224],
    [0.137, 0.122, 0.125], [0., 0.059, 0.141], [0.141, 0., 0.], [0., 0., 0.], [0.11, 0.102, 0.], [0., 0., 0.], [0., 0., 0.], [0., 0., 0.]];
pub fn cmyk(v: [f32; 4]) -> Rgb {
    let v = v.map(|v| v.clamp(0., 1.));
    let mut o = [0.; 3];
    for (i, c) in INKS.iter().enumerate() { let w: f32 = (0..4).map(|k| if i >> k & 1 == 1 { v[k] } else { 1. - v[k] }).product(); if w > 0. { for k in 0..3 { o[k] += w * c[k]; } } }
    o
}
impl Space {
    /// `own`: the names that a page has given to its colour spaces
    pub fn of(doc: &Doc, o: &Obj, own: Option<&Dict>, depth: u32) -> Option<Space> {
        if depth > 8 { return None; }
        let o = doc.get(o);
        if let Obj::Name(n) = &o {
            return match &**n {
                "DeviceGray" | "G" | "CalGray" => Some(Space::Grey), "DeviceRGB" | "RGB" | "CalRGB" => Some(Space::Rgb), "DeviceCMYK" | "CMYK" => Some(Space::Cmyk), "Pattern" => Some(Space::Pattern(None)),
                n => { let c = own?.raw(n); if c.is() { Space::of(doc, c, None, depth + 1) } else { None } }
            };
        }
        let a = o.arr();
        let get = |i: usize| a.get(i).map_or(Obj::Null, |v| doc.get(v));
        let sub = |i: usize| Space::of(doc, a.get(i).unwrap_or(NONE), own, depth + 1);
        Some(match get(0).name() {
            "ICCBased" => {
                let s = get(1);
                let d = s.dict()?;
                // the profile itself is not read: most of them are for sRGB, or for a press that is much like this one
                match doc.at(d, "N").int() { Some(1) => Space::Grey, Some(4) => Space::Cmyk, Some(3) => match Space::of(doc, d.raw("Alternate"), own, depth + 1) { Some(l @ Space::Lab(..)) => l, _ => Space::Rgb }, _ => Space::of(doc, d.raw("Alternate"), own, depth + 1)? }
            }
            "Lab" => {
                let d = get(1);
                let d = d.dict()?;
                Space::Lab(doc.nums(d.raw("Range")).try_into().unwrap_or([-100., 100., -100., 100.]))
            }
            "Indexed" | "I" => {
                let b = sub(1)?;
                if matches!(b, Space::Index(..) | Space::Pattern(_)) { return None; }
                let t = match get(3) { Obj::Str(s) => s, Obj::Stream(s) => doc.data(&s).into(), _ => return None };
                Space::Index(Rc::new(b), get(2).int()?.clamp(0, 255) as usize, t)
            }
            k @ ("Separation" | "DeviceN") => {
                let n = get(1);
                let (n, never) = if k == "DeviceN" { (n.arr().len().clamp(1, 32), !n.arr().is_empty() && n.arr().iter().all(|n| doc.get(n).name() == "None")) } else { (1, n.name() == "None") };
                if never { return Some(Space::Never(n)); }
                Space::Ink(n, Rc::new(sub(2)?), Rc::new(Func::of(doc, a.get(3)?, 0)?))
            }
            "Pattern" => Space::Pattern(sub(1).map(Rc::new)),
            _ if a.len() == 1 => sub(0)?,
            "CalGray" => Space::Grey, "CalRGB" => Space::Rgb,
            _ => return None,
        })
    }
    pub fn n(&self) -> usize { match self { Space::Grey | Space::Index(..) => 1, Space::Rgb | Space::Lab(..) => 3, Space::Cmyk => 4, Space::Ink(n, ..) | Space::Never(n) => *n, Space::Pattern(b) => b.as_ref().map_or(0, |b| b.n()) } }
    /// The colour before one is chosen
    pub fn first(&self) -> Vec<f32> { match self { Space::Cmyk => vec![0., 0., 0., 1.], Space::Ink(n, ..) => vec![1.; *n], s => vec![0.; s.n()] } }
    /// What the smallest and the largest number of a picture stand for
    pub fn span(&self, bits: u32) -> Vec<[f32; 2]> { match self { Space::Index(..) => vec![[0., ((1u32 << bits) - 1) as f32]], Space::Lab(r) => vec![[0., 100.], [r[0], r[1]], [r[2], r[3]]], s => vec![[0., 1.]; s.n()] } }
    pub fn rgb(&self, v: &[f32]) -> Rgb {
        let g = |i: usize| v.get(i).copied().unwrap_or(0.);
        match self {
            Space::Grey => [g(0).clamp(0., 1.); 3],
            Space::Rgb => [g(0), g(1), g(2)].map(|v| v.clamp(0., 1.)),
            Space::Cmyk => cmyk([g(0), g(1), g(2), g(3)]),
            Space::Lab(r) => {
                let l = (g(0).clamp(0., 100.) + 16.) / 116.;
                let (a, b) = (g(1).max(r[0]).min(r[1].max(r[0])), g(2).max(r[2]).min(r[3].max(r[2])));
                let f = |t: f32| if t >= 6. / 29. { t * t * t } else { 108. / 841. * (t - 4. / 29.) };
                // (whatever is white for this one is white on the screen)
                let (x, y, z) = (f(l + a / 500.) * 0.9505, f(l), f(l - b / 200.) * 1.089);
                [3.2406 * x - 1.5372 * y - 0.4986 * z, -0.9689 * x + 1.8758 * y + 0.0415 * z, 0.0557 * x - 0.204 * y + 1.057 * z].map(|v| { let v = v.clamp(0., 1.); if v <= 0.0031308 { 12.92 * v } else { 1.055 * v.powf(1. / 2.4) - 0.055 } })
            }
            Space::Index(b, top, t) => { let (i, n) = ((g(0).max(0.) as usize).min(*top), b.n()); let s = b.span(8); let v: Vec<f32> = (0..n).map(|k| { let r = s[k]; r[0] + t.get(i * n + k).copied().unwrap_or(0) as f32 / 255. * (r[1] - r[0]) }).collect(); b.rgb(&v) }
            Space::Ink(_, b, f) => { let mut o = vec![]; f.at(v, &mut o); b.rgb(&o) }
            Space::Never(_) | Space::Pattern(_) => [0.; 3],
        }
    }
}
/// As a colour of a Paint: 0xffRRGGBB
pub fn argb(c: Rgb) -> u32 { c.iter().fold(0xff, |a, v| a << 8 | (v.clamp(0., 1.) * 255. + 0.5) as u32) }
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pdf_colours() {
        let near = |a: Rgb, b: [i32; 3]| { let c = a.map(|v| (v * 255.).round() as i32); assert!(c.iter().zip(b).all(|(a, b)| (a - b).abs() <= 2), "{c:?} {b:?}"); };
        near(Space::Cmyk.rgb(&[1., 0., 0., 0.]), [0, 174, 239]);
        let lab = Space::Lab([-128., 127., -128., 127.]);
        near(lab.rgb(&[100., 0., 0.]), [255, 255, 255]);
        near(lab.rgb(&[53.24, 80.09, 67.2]), [255, 0, 0]);
        near(lab.rgb(&[0., 0., 0.]), [0, 0, 0]);
        let mut l = Lex::new(b"{ dup 0.5 gt { 1 exch sub } { 2 mul } ifelse 3 1 roll pop 7 2 idiv }", 1);
        let f = Func::Code { dom: vec![[0., 1.]; 3], range: vec![[0., 10.]; 3], c: Func::code(&mut l, 0).unwrap() };
        let mut o = vec![]; f.at(&[0.1, 0.2, 0.75], &mut o); assert_eq!(o, [0.25, 0.1, 3.]);
        let f = Func::Points { dom: vec![[0., 1.]; 2], size: vec![2, 2], enc: vec![[0., 1.]; 2], n: 1, v: vec![0., 1., 0.5, 0.25], dec: vec![[0., 2.]] };
        let mut o = vec![]; f.at(&[0.5, 0.], &mut o); f.at(&[1., 1.], &mut o); f.at(&[0., 0.5], &mut o); assert_eq!(o, [1., 0.5, 0.5]);
        // what goes wrong goes on
        for s in ["{ roll }", "{ 1 0 idiv }", "{ -5 index }", "{ 1000000 copy }", "{ 3 { 2 } }"] { let mut l = Lex::new(s.as_bytes(), 1); if let Some(c) = Func::code(&mut l, 0) { let mut o = vec![]; Func::Code { dom: vec![], range: vec![[0., 1.]], c }.at(&[], &mut o); assert_eq!(o.len(), 1); } }
    }
}
