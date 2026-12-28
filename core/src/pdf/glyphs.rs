//! The letters that a file brings with it: TrueType, CFF and Type 1. gfx/font.rs reads whole fonts of the system; these are mostly parts of fonts, without the tables that it needs, and
//! nobody has looked at them before. Outlines are in ems, y goes up.
use super::*;
use crate::gfx::geom::{Matrix, Path};

fn u8b(d: &[u8], o: usize) -> u8 { d.get(o).copied().unwrap_or(0) }
fn u16b(d: &[u8], o: usize) -> u16 { (u8b(d, o) as u16) << 8 | u8b(d, o.wrapping_add(1)) as u16 }
fn i16b(d: &[u8], o: usize) -> i16 { u16b(d, o) as i16 }
fn u32b(d: &[u8], o: usize) -> u32 { (u16b(d, o) as u32) << 16 | u16b(d, o.wrapping_add(2)) as u32 }
/// So many steps are enough for any letter, with all the parts that it is made of.
const STEPS: u32 = 200_000;

// ---- names ----
struct Names { of: HashMap<&'static str, u32>, back: HashMap<u32, &'static str> }
fn all() -> &'static Names {
    static T: std::sync::OnceLock<Names> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut n = Names { of: HashMap::new(), back: HashMap::new() };
        let mut i = names::NAMES.split(' ');
        while let (Some(k), Some(c)) = (i.next(), i.next()) { let c = u32::from_str_radix(c, 16).unwrap(); n.of.insert(k, c); n.back.entry(c).or_insert(k); }
        n
    })
}
pub fn name_of(c: u32) -> Option<&'static str> { all().back.get(&c).copied() }
/// The character that a name stands for: one that everybody knows, uni20AC, u1F600, or one of those with something behind a point
pub fn meaning(n: &str) -> Option<u32> {
    if let Some(c) = all().of.get(n) { return Some(*c); }
    let n = n.split(['.', '_']).next().unwrap_or(n);
    if let Some(c) = all().of.get(n) { return Some(*c); }
    let hex = |s: &str| if s.len() >= 4 && s.bytes().all(|b| b.is_ascii_hexdigit()) { u32::from_str_radix(&s[..s.len().min(6)], 16).ok() } else { None };
    n.strip_prefix("uni").and_then(|s| hex(s.get(..4)?)).or_else(|| n.strip_prefix('u').and_then(hex))
}
/// The characters of one of the encodings in names.rs
pub fn encoding(s: &'static str) -> [u32; 256] { let mut o = [0; 256]; for (i, c) in s.split(' ').enumerate() { o[32 + i] = u32::from_str_radix(c, 16).unwrap(); } o }

// ---- TrueType ----
pub struct True { d: Vec<u8>, glyf: usize, loca: usize, long: bool, upem: f32, ng: usize, /* platform, encoding, where */ maps: Vec<(u16, u16, usize)>, names: HashMap<Vec<u8>, u16>, /* it is only the cover of one of the other kind */ pub cff: Option<Box<Cff>> }
impl True {
    pub fn open(d: Vec<u8>) -> Option<True> {
        let base = if d.starts_with(b"ttcf") { u32b(&d, 12) as usize } else { 0 };
        let n = u16b(&d, base + 4).min(64) as usize;
        let t = |k: &[u8; 4]| (0..n).map(|i| base + 12 + 16 * i).find(|o| d.get(*o..o + 4) == Some(k)).map_or(0, |o| u32b(&d, o + 8) as usize);
        let (head, maxp, cmap, post) = (t(b"head"), t(b"maxp"), t(b"cmap"), t(b"post"));
        let c = t(b"CFF ");
        let cff = if c != 0 { Some(Box::new(Cff::open(d.get(c..)?.to_vec())?)) } else { None };
        let (glyf, loca) = (t(b"glyf"), t(b"loca"));
        if cff.is_none() && (glyf == 0 || loca == 0) { return None; }
        let maps = if cmap == 0 { vec![] } else { (0..u16b(&d, cmap + 2).min(32) as usize).map(|i| cmap + 4 + 8 * i).map(|e| (u16b(&d, e), u16b(&d, e + 2), cmap.saturating_add(u32b(&d, e + 4) as usize))).collect() };
        let ng = if maxp != 0 { u16b(&d, maxp + 4) as usize } else { 65535 };
        let mut names = HashMap::new();
        if post != 0 && u32b(&d, post) == 0x20000 {
            let n = u16b(&d, post + 32) as usize;
            let (mut own, mut o) = (vec![], post + 34 + 2 * n);
            while o < d.len() && own.len() < n { let l = d[o] as usize; own.push(d.get(o + 1..o + 1 + l).unwrap_or(&[]).to_vec()); o += 1 + l; }
            let all: Vec<&str> = super::names::TRUE.split(' ').collect();
            for g in 0..n { let i = u16b(&d, post + 34 + 2 * g) as usize; if let Some(s) = all.get(i).map(|s| s.as_bytes()).or_else(|| own.get(i.wrapping_sub(258)).map(|s| &s[..])) { names.entry(s.to_vec()).or_insert(g as u16); } }
        }
        let (long, upem) = (i16b(&d, head + 50) != 0, if head != 0 { u16b(&d, head + 18).max(16) as f32 } else { 1000. });
        Some(True { glyf, loca, long, upem, ng, maps, names, cff, d })
    }
    pub fn has(&self, p: u16, e: u16) -> bool { self.maps.iter().any(|m| (m.0, m.1) == (p, e)) }
    /// The glyph for a code in the map of a platform; `e` 99: any encoding of it
    pub fn map(&self, p: u16, e: u16, c: u32) -> u16 { self.maps.iter().filter(|m| m.0 == p && (e == 99 || m.1 == e)).map(|m| self.lookup(m.2, c)).find(|g| *g != 0).unwrap_or(0) }
    pub fn named(&self, n: &str) -> u16 { self.names.get(n.as_bytes()).copied().unwrap_or(0) }
    fn lookup(&self, o: usize, c: u32) -> u16 {
        let d = &self.d[..];
        match u16b(d, o) {
            0 => if c < 256 { u8b(d, o + 6 + c as usize) as u16 } else { 0 },
            4 if c < 65536 => {
                let n = u16b(d, o + 6) as usize / 2;
                let Some(i) = (0..n).find(|i| u16b(d, o + 14 + 2 * i) as u32 >= c) else { return 0 };
                let (s, delta, r) = (u16b(d, o + 16 + 2 * (n + i)) as u32, u16b(d, o + 16 + 2 * (2 * n + i)), o + 16 + 2 * (3 * n + i));
                if c < s { return 0; }
                match u16b(d, r) { 0 => (c as u16).wrapping_add(delta), k => match u16b(d, r + k as usize + 2 * (c - s) as usize) { 0 => 0, g => g.wrapping_add(delta) } }
            }
            6 => { let f = u16b(d, o + 6) as u32; if c >= f && c - f < u16b(d, o + 8) as u32 { u16b(d, o + 10 + 2 * (c - f) as usize) } else { 0 } }
            12 => (0..u32b(d, o + 12).min(20000) as usize).map(|i| o + 16 + 12 * i).find(|g| (u32b(d, *g)..=u32b(d, g + 4)).contains(&c)).map_or(0, |g| (u32b(d, g + 8).wrapping_add(c - u32b(d, g))) as u16),
            _ => 0,
        }
    }
    pub fn outline(&self, g: u16) -> Path {
        if let Some(c) = &self.cff { return c.outline(g as usize); }
        let mut p = Path::default();
        let mut left = STEPS;
        self.glyph(g, &Matrix::scale(1. / self.upem, 1. / self.upem), &mut p, 0, &mut left);
        p
    }
    fn glyph(&self, g: u16, m: &Matrix, out: &mut Path, depth: u32, left: &mut u32) {
        let d = &self.d[..];
        if g as usize >= self.ng || depth > 6 { return; }
        let at = |i: usize| if self.long { u32b(d, self.loca + 4 * i) as usize } else { u16b(d, self.loca + 2 * i) as usize * 2 };
        let (a, b) = (at(g as usize), at(g as usize + 1));
        // (in some of them the glyphs do not lie in order)
        if a == b || self.glyf.saturating_add(a) >= d.len() { return; }
        let o = self.glyf + a;
        let nc = i16b(d, o);
        let mut p = o + 10;
        if nc < 0 {
            loop {
                if *left < 100 { return; }
                *left -= 100;
                let (fl, gi) = (u16b(d, p), u16b(d, p + 2));
                p += 4;
                let (dx, dy) = if fl & 1 != 0 { p += 4; (i16b(d, p - 4) as f32, i16b(d, p - 2) as f32) } else { p += 2; (u8b(d, p - 2) as i8 as f32, u8b(d, p - 1) as i8 as f32) };
                let f = |o: usize| i16b(d, o) as f32 / 16384.;
                let mut q = [1., 0., 0., 1.];
                if fl & 8 != 0 { q[0] = f(p); q[3] = q[0]; p += 2; } else if fl & 0x40 != 0 { q[0] = f(p); q[3] = f(p + 2); p += 4; } else if fl & 0x80 != 0 { q = [f(p), f(p + 2), f(p + 4), f(p + 6)]; p += 8; }
                let (dx, dy) = if fl & 2 != 0 { (dx, dy) } else { (0., 0.) };
                self.glyph(gi, &m.mul(&Matrix([q[0], q[2], dx, q[1], q[3], dy, 0., 0., 1.])), out, depth + 1, left);
                if fl & 0x20 == 0 || p >= d.len() { return; }
            }
        }
        let nc = nc as usize;
        let ends: Vec<usize> = (0..nc).map(|i| u16b(d, p + 2 * i) as usize).collect();
        if nc == 0 || ends.windows(2).any(|e| e[1] < e[0]) { return; }
        p += 2 * nc;
        p += 2 + u16b(d, p) as usize;
        let n = ends[nc - 1] + 1;
        if n as u32 > *left || p >= d.len() { return; }
        *left -= n as u32;
        let mut fl = Vec::with_capacity(n);
        while fl.len() < n { let f = u8b(d, p); p += 1; fl.push(f); if f & 8 != 0 { let r = u8b(d, p); p += 1; for _ in 0..r { fl.push(f); } } }
        let mut line = |a: u8, b: u8| -> Vec<f32> { let mut v = 0i32; fl[..n].iter().map(|f| { if f & a != 0 { let x = u8b(d, p) as i32; p += 1; v += if f & b != 0 { x } else { -x }; } else if f & b == 0 { v += i16b(d, p) as i32; p += 2; } v as f32 }).collect() };
        let (xs, ys) = (line(2, 16), line(4, 32));
        let mut s = 0;
        for e in ends {
            let k = e + 1 - s.min(e + 1);
            if k < 2 { s = e + 1; continue; }
            let pt = |i: usize| { let j = s + i % k; let (x, y) = m.map(xs[j], ys[j]); (x, y, fl[j] & 1 != 0) };
            let mid = |a: (f32, f32, bool), b: (f32, f32, bool)| ((a.0 + b.0) / 2., (a.1 + b.1) / 2.);
            // begin at a point that is on the line, or between two that are not
            let first = (0..k).find(|i| pt(*i).2);
            let (from, start) = match first { Some(i) => (i, { let q = pt(i); (q.0, q.1) }), None => (k - 1, mid(pt(k - 1), pt(0))) };
            out.move_to(start.0, start.1);
            let mut i = 1;
            let last = if first.is_some() { k - 1 } else { k };
            while i <= last {
                let a = pt(from + i);
                if a.2 { out.line_to(a.0, a.1); i += 1; continue; }
                let b = pt(from + i + 1);
                let to = if i == last { start } else if b.2 { (b.0, b.1) } else { mid(a, b) };
                out.quad_to(a.0, a.1, to.0, to.1);
                i += if b.2 { 2 } else { 1 };
            }
            out.close();
            s = e + 1;
        }
    }
}

// ---- CFF ----
/// Where the parts of a list are: `[n]` with n + 1 places, and where the list ends
fn list(d: &[u8], o: usize) -> (Vec<(u32, u32)>, usize) {
    let n = u16b(d, o) as usize;
    if n == 0 || o >= d.len() { return (vec![], o + 2); }
    let z = u8b(d, o + 2).clamp(1, 4) as usize;
    let at = |i: usize| (0..z).fold(0usize, |v, k| v << 8 | u8b(d, o + 3 + i * z + k) as usize);
    let base = o + 2 + (n + 1) * z;
    if base > d.len() { return (vec![], d.len()); }
    let place = |i: usize| (base + at(i)).min(d.len()) as u32;
    ((0..n).map(|i| (place(i), place(i + 1).max(place(i)))).collect(), place(n) as usize)
}
/// Keys and their numbers; those with two bytes begin with 12
fn dict(d: &[u8]) -> Vec<(u16, Vec<f32>)> {
    let (mut o, mut v, mut i) = (vec![], vec![], 0);
    while i < d.len() {
        let b = d[i];
        i += 1;
        match b {
            0..=21 => { let k = if b == 12 { i += 1; 0xc00 | u8b(d, i - 1) as u16 } else { b as u16 }; o.push((k, std::mem::take(&mut v))); }
            28 => { v.push(i16b(d, i) as f32); i += 2; }
            29 => { v.push(u32b(d, i) as i32 as f32); i += 4; }
            30 => { let mut s = String::new(); 'a: while i < d.len() { i += 1; for n in [d[i - 1] >> 4, d[i - 1] & 15] { match n { 0..=9 => s.push((b'0' + n) as char), 10 => s.push('.'), 11 => s.push('E'), 12 => s.push_str("E-"), 14 => s.push('-'), _ => break 'a } } } v.push(s.parse::<f32>().ok().filter(|v| v.is_finite()).unwrap_or(0.)); }
            32..=246 => v.push(b as f32 - 139.),
            247..=250 => { v.push((b as f32 - 247.) * 256. + u8b(d, i) as f32 + 108.); i += 1; }
            251..=254 => { v.push(-(b as f32 - 251.) * 256. - u8b(d, i) as f32 - 108.); i += 1; }
            _ => {}
        }
    }
    o
}
type List = Vec<(u32, u32)>;
pub struct Cff { d: Vec<u8>, chars: List, gsub: List, /* for each part of the font: its programs, and what makes ems of its numbers */ parts: Vec<(List, Matrix)>, which: Vec<u8>, /* the letters have numbers instead of names */ pub cid: bool, by_name: HashMap<String, u16>, by_cid: HashMap<u16, u16>, pub codes: [u16; 256] }
impl Cff {
    pub fn open(d: Vec<u8>) -> Option<Cff> {
        let (_, o) = list(&d, u8b(&d, 2) as usize);
        let (tops, o) = list(&d, o);
        let (strings, o) = list(&d, o);
        let (gsub, _) = list(&d, o);
        let cut = |p: (u32, u32)| &d[p.0 as usize..p.1 as usize];
        let top = dict(cut(*tops.first()?));
        let get = |t: &[(u16, Vec<f32>)], k: u16| t.iter().rev().find(|e| e.0 == k).map(|e| e.1.clone());
        let num = |k: u16| get(&top, k).and_then(|v| v.last().copied()).map(|v| v.max(0.) as usize);
        let (chars, _) = list(&d, num(17)?);
        if chars.is_empty() { return None; }
        let private = |t: &[(u16, Vec<f32>)]| -> List {
            let Some([n, o]) = get(t, 18).and_then(|v| <[f32; 2]>::try_from(v).ok()).map(|v| v.map(|v| v.max(0.) as usize)) else { return vec![] };
            let p = dict(d.get(o..o.saturating_add(n)).unwrap_or(&[]));
            get(&p, 19).and_then(|v| v.last().copied()).map_or(vec![], |s| list(&d, o + s.max(0.) as usize).0)
        };
        let matrix = |t: &[(u16, Vec<f32>)]| get(t, 0xc07).and_then(|v| <[f32; 6]>::try_from(v).ok()).map(|v| Matrix([v[0], v[2], v[4], v[1], v[3], v[5], 0., 0., 1.]));
        let cid = get(&top, 0xc1e).is_some();
        let (mut parts, mut which) = (vec![], vec![]);
        if cid {
            for p in list(&d, num(0xc24)?).0.into_iter().take(256) {
                let t = dict(cut(p));
                // one in the font, one in its part, or both
                let m = match (matrix(&top), matrix(&t)) { (Some(a), Some(b)) => a.mul(&b), (Some(a), None) | (None, Some(a)) => a, _ => Matrix::scale(0.001, 0.001) };
                parts.push((private(&t), m));
            }
            let o = num(0xc25)?;
            which = vec![0; chars.len()];
            if u8b(&d, o) == 0 { for (i, w) in which.iter_mut().enumerate() { *w = u8b(&d, o + 1 + i); } } else {
                for i in 0..u16b(&d, o + 1) as usize { let e = o + 3 + 3 * i; let (a, b) = (u16b(&d, e) as usize, u16b(&d, e + 3) as usize); for w in which.get_mut(a..b.min(chars.len())).unwrap_or(&mut []) { *w = u8b(&d, e + 2); } }
            }
        } else { parts.push((private(&top), matrix(&top).unwrap_or(Matrix::scale(0.001, 0.001)))); }
        // which name or number each glyph has
        let mut ids = vec![0u16];
        match num(15).unwrap_or(0) {
            o @ 0..=2 => ids.extend((1..chars.len()).map(|i| if o == 0 && i > 228 { 0 } else { i as u16 })),
            o => match u8b(&d, o) {
                0 => ids.extend((1..chars.len()).map(|i| u16b(&d, o + 2 * i - 1))),
                f => { let mut at = o + 1; while ids.len() < chars.len() && at < d.len() { let a = u16b(&d, at); let n = if f == 1 { at += 3; u8b(&d, at - 1) as u16 } else { at += 4; u16b(&d, at - 2) }; for k in 0..=n { if ids.len() < chars.len() { ids.push(a.wrapping_add(k)); } } } }
            },
        }
        let std: Vec<&str> = names::STRINGS.split(' ').collect();
        let (mut by_name, mut by_cid, mut codes) = (HashMap::new(), HashMap::new(), [0u16; 256]);
        let string = |s: u16| match std.get(s as usize) { Some(n) => n.to_string(), None => strings.get(s as usize - std.len()).map_or(String::new(), |p| String::from_utf8_lossy(cut(*p)).into_owned()) };
        for (g, id) in ids.iter().enumerate().take(65535) { if cid { by_cid.entry(*id).or_insert(g as u16); } else { by_name.entry(string(*id)).or_insert(g as u16); } }
        if !cid {
            match num(16).unwrap_or(0) {
                0 | 1 => for (i, c) in encoding(names::STANDARD).iter().enumerate() { if let Some(g) = name_of(*c).and_then(|n| by_name.get(n)) { codes[i] = *g; } },
                o => {
                    let (f, n) = (u8b(&d, o), u8b(&d, o + 1) as usize);
                    let mut at = o + 2;
                    let mut g = 1u16;
                    if f & 127 == 0 { for _ in 0..n { codes[u8b(&d, at) as usize] = g; at += 1; g += 1; } } else { for _ in 0..n { let (a, l) = (u8b(&d, at) as usize, u8b(&d, at + 1) as usize); at += 2; for c in a..=a + l { if c < 256 { codes[c] = g; } g = g.wrapping_add(1); } } }
                    if f & 128 != 0 { for k in 0..u8b(&d, at) as usize { let e = at + 1 + 3 * k; if let Some(g) = by_name.get(&string(u16b(&d, e + 1))) { codes[u8b(&d, e) as usize] = *g; } } }
                }
            }
        }
        Some(Cff { chars, gsub, parts, which, cid, by_name, by_cid, codes, d })
    }
    pub fn named(&self, n: &str) -> Option<u16> { self.by_name.get(n).copied() }
    /// The glyph for a CID. In a font whose letters have names the two are the same.
    pub fn of_cid(&self, c: u16) -> u16 { if self.cid { self.by_cid.get(&c).copied().unwrap_or(0) } else { c } }
    pub fn outline(&self, g: usize) -> Path {
        let mut p = Path::default();
        let k = self.which.get(g).copied().unwrap_or(0) as usize;
        let none = (vec![], Matrix::scale(0.001, 0.001));
        let part = self.parts.get(k).unwrap_or(&none);
        let mut s = Pen { left: STEPS, ..Default::default() };
        self.go(g, &part.0, &mut s, &mut p);
        p.transform(&part.1);
        p
    }
    fn go(&self, g: usize, own: &List, s: &mut Pen, out: &mut Path) {
        let Some(c) = self.chars.get(g) else { return };
        self.run(*c, own, s, out, 0);
        if s.open { out.close(); s.open = false; }
        // a letter with an accent, as Type 1 had them: base and accent by their codes, and where the accent stands
        if let Some([x, y, b, a]) = s.pair.take() {
            for (c, x, y) in [(b, 0., 0.), (a, x, y)] {
                let Some(g) = name_of(encoding(names::STANDARD)[c as usize & 255]).and_then(|n| self.named(n)) else { continue };
                let mut q = Pen { left: s.left, x, y, deep: true, ..Default::default() };
                if !s.deep { self.go(g as usize, own, &mut q, out); s.left = q.left; }
            }
        }
    }
    /// False: the letter is complete
    fn run(&self, at: (u32, u32), own: &List, s: &mut Pen, out: &mut Path, depth: u32) -> bool {
        let b = &self.d[at.0 as usize..at.1 as usize];
        let mut i = 0;
        while i < b.len() {
            if s.left == 0 || s.st.len() > 200 { return false; }
            s.left -= 1;
            let v = b[i];
            i += 1;
            let odd = |s: &mut Pen, n: usize| { if !s.wide { s.wide = true; if s.st.len() > n && (n != 0 || s.st.len() % 2 == 1) { s.st.remove(0); } } };
            match v {
                1 | 3 | 18 | 23 => { odd(s, 0); s.hints += s.st.len() / 2; s.st.clear(); }
                19 | 20 => { odd(s, 0); s.hints += s.st.len() / 2; s.st.clear(); i += s.hints.div_ceil(8); }
                21 => { odd(s, 2); let (a, b) = (s.arg(0), s.arg(1)); s.to(a, b, out); }
                22 => { odd(s, 1); let a = s.arg(0); s.to(a, 0., out); }
                4 => { odd(s, 1); let a = s.arg(0); s.to(0., a, out); }
                5 => for c in std::mem::take(&mut s.st).chunks_exact(2) { s.line(c[0], c[1], out); },
                6 | 7 => { let mut h = v == 6; for a in std::mem::take(&mut s.st) { if h { s.line(a, 0., out) } else { s.line(0., a, out) } h = !h; } }
                8 => for c in std::mem::take(&mut s.st).chunks_exact(6) { s.curve(c, out); },
                24 => { let t = std::mem::take(&mut s.st); let n = t.len().saturating_sub(2) / 6 * 6; for c in t[..n].chunks_exact(6) { s.curve(c, out); } if let Some([a, b]) = t.get(n..n + 2) { s.line(*a, *b, out); } }
                25 => { let t = std::mem::take(&mut s.st); let n = t.len().saturating_sub(6) / 2 * 2; for c in t[..n].chunks_exact(2) { s.line(c[0], c[1], out); } if let Some(c) = t.get(n..n + 6) { s.curve(c, out); } }
                26 | 27 => {
                    let t = std::mem::take(&mut s.st);
                    let k = (t.len() % 4 != 0) as usize;
                    let mut d = if k == 1 { t[0] } else { 0. };
                    for c in t[k..].chunks_exact(4) { if v == 26 { s.curve(&[d, c[0], c[1], c[2], 0., c[3]], out) } else { s.curve(&[c[0], d, c[1], c[2], c[3], 0.], out) } d = 0.; }
                }
                30 | 31 => { let t = std::mem::take(&mut s.st); turns(&t, v == 31, s, out); }
                10 | 29 => {
                    let l = if v == 10 { own } else { &self.gsub };
                    let bias = if l.len() < 1240 { 107 } else if l.len() < 33900 { 1131 } else { 32768 };
                    let k = s.st.pop().unwrap_or(-1e6) as i64 + bias;
                    if let Some(c) = usize::try_from(k).ok().and_then(|k| l.get(k)) { if depth > 10 || !self.run(*c, own, s, out, depth + 1) { return false; } }
                }
                11 => return true,
                14 => { odd(s, if s.st.len() > 3 { 4 } else { 0 }); if let [a, b, c, d] = s.st[..] { s.pair = Some([a, b, c, d]); } return false; }
                12 => {
                    let w = u8b(b, i);
                    i += 1;
                    let t = std::mem::take(&mut s.st);
                    let g = |i: usize| t.get(i).copied().unwrap_or(0.);
                    match w {
                        34 => { s.curve(&[g(0), 0., g(1), g(2), g(3), 0.], out); s.curve(&[g(4), 0., g(5), -g(2), g(6), 0.], out); }
                        35 => if t.len() >= 12 { s.curve(&t[..6], out); s.curve(&t[6..12], out); },
                        36 => { s.curve(&[g(0), g(1), g(2), g(3), g(4), 0.], out); s.curve(&[g(5), 0., g(6), g(7), g(8), -(g(1) + g(3) + g(7))], out); }
                        37 => { let (x, y) = (g(0) + g(2) + g(4) + g(6) + g(8), g(1) + g(3) + g(5) + g(7) + g(9)); s.curve(&[g(0), g(1), g(2), g(3), g(4), g(5)], out); let (a, b) = if x.abs() > y.abs() { (g(10), -y) } else { (-x, g(10)) }; s.curve(&[g(6), g(7), g(8), g(9), a, b], out); }
                        _ => {}
                    }
                }
                28 => { s.st.push(i16b(b, i) as f32); i += 2; }
                32..=246 => s.st.push(v as f32 - 139.),
                247..=250 => { s.st.push((v as f32 - 247.) * 256. + u8b(b, i) as f32 + 108.); i += 1; }
                251..=254 => { s.st.push(-(v as f32 - 251.) * 256. - u8b(b, i) as f32 - 108.); i += 1; }
                255 => { s.st.push(u32b(b, i) as i32 as f32 / 65536.); i += 4; }
                _ => s.st.clear(),
            }
        }
        true
    }
}
/// Curves that begin and end along an axis, by turns
fn turns(t: &[f32], mut h: bool, s: &mut Pen, out: &mut Path) {
    let mut k = 0;
    while k + 4 <= t.len() {
        let c = &t[k..];
        let e = if c.len() == 5 { c[4] } else { 0. };
        if h { s.curve(&[c[0], 0., c[1], c[2], e, c[3]], out) } else { s.curve(&[0., c[0], c[1], c[2], c[3], e], out) }
        h = !h; k += 4;
    }
}
/// What draws a letter while its program runs
#[derive(Default)]
struct Pen { st: Vec<f32>, x: f32, y: f32, hints: usize, wide: bool, open: bool, left: u32, pair: Option<[f32; 4]>, /* it is a part of another one */ deep: bool, /* Type 1: what PostScript has given back, and the points of a flat curve */ ps: Vec<f32>, flex: Option<Vec<(f32, f32)>> }
impl Pen {
    fn arg(&self, i: usize) -> f32 { self.st.get(i).copied().unwrap_or(0.) }
    fn to(&mut self, a: f32, b: f32, o: &mut Path) {
        self.st.clear();
        self.x += a; self.y += b;
        if let Some(f) = &mut self.flex { f.push((self.x, self.y)); return; }
        if self.open { o.close(); }
        self.open = true;
        o.move_to(self.x, self.y);
    }
    fn line(&mut self, a: f32, b: f32, o: &mut Path) { self.x += a; self.y += b; o.line_to(self.x, self.y); }
    fn curve(&mut self, c: &[f32], o: &mut Path) { let (x1, y1) = (self.x + c[0], self.y + c[1]); let (x2, y2) = (x1 + c[2], y1 + c[3]); self.x = x2 + c[4]; self.y = y2 + c[5]; o.cubic_to(x1, y1, x2, y2, self.x, self.y); }
}

// ---- Type 1 ----
pub struct One { chars: HashMap<String, Vec<u8>>, subs: Vec<Vec<u8>>, m: Matrix, pub codes: Vec<Option<String>> }
fn decrypt(d: &[u8], mut r: u16, skip: usize) -> Vec<u8> { let mut o: Vec<u8> = d.iter().map(|c| { let p = c ^ (r >> 8) as u8; r = (*c as u16).wrapping_add(r).wrapping_mul(52845).wrapping_add(22719); p }).collect(); o.drain(..skip.min(o.len())); o }
impl One {
    pub fn open(d: &[u8]) -> Option<One> {
        // in pieces, each with its length in front
        let mut own = vec![];
        let d = if d.first() == Some(&0x80) { let mut i = 0; while d.get(i) == Some(&0x80) && matches!(d.get(i + 1), Some(1 | 2)) { let n = u32::from_le_bytes(d.get(i + 2..i + 6)?.try_into().unwrap()) as usize; own.extend_from_slice(d.get(i + 6..(i + 6).saturating_add(n).min(d.len()))?); i = (i + 6).saturating_add(n); } &own[..] } else { d };
        let e = find(d, b"eexec", 0)?;
        let (head, mut i) = (&d[..e], e + 5);
        while d.get(i).is_some_and(|b| white(*b)) { i += 1; }
        let rest = d.get(i..)?;
        let bin = if rest.iter().take(4).all(|b| b.is_ascii_hexdigit()) { let mut v = vec![]; let mut h = None; for b in rest { if let Some(x) = hex(*b) { match h.take() { None => h = Some(x), Some(a) => v.push(a << 4 | x) } } } decrypt(&v, 55665, 4) } else { decrypt(rest, 55665, 4) };
        let mut o = One { chars: HashMap::new(), subs: vec![], m: Matrix::scale(0.001, 0.001), codes: vec![None; 256] };
        if let Some(a) = find(head, b"/FontMatrix", 0) { let mut l = Lex::new(head, a + 11); if let Some(Obj::Arr(v)) = l.next(false) { if let [a, b, c, d, e, f] = v.iter().map(|v| v.f()).collect::<Vec<_>>()[..] { if a != 0. { o.m = Matrix([a, c, e, b, d, f, 0., 0., 1.]); } } } }
        if let Some(a) = find(head, b"/Encoding", 0) {
            let mut l = Lex::new(head, a + 9);
            if matches!(l.next(false), Some(Obj::Word(w)) if &*w == "StandardEncoding") { for (i, c) in encoding(names::STANDARD).iter().enumerate() { o.codes[i] = name_of(*c).map(|n| n.to_string()); } } else {
                // dup 65 /A put
                let mut last = Obj::Null;
                while let Some(x) = l.next(false) { match (&last, &x) { (Obj::Num(n), Obj::Name(c)) if *n >= 0. && *n < 256. => o.codes[*n as usize] = Some(c.to_string()), (_, Obj::Word(w)) if matches!(&**w, "def" | "readonly") => break, _ => {} } last = x; }
            }
        }
        let skip = find(&bin, b"/lenIV", 0).and_then(|a| Lex::new(&bin, a + 6).next(false)).and_then(|v| v.int()).unwrap_or(4);
        // len RD bytes: there is one space in front of them
        let bytes = |l: &mut Lex| -> Option<Vec<u8>> { let n = usize::try_from(l.next(false)?.int()?).ok()?; l.next(false)?; let a = l.at + 1; let b = bin.get(a..a.checked_add(n)?)?; l.at = a + n; Some(if skip >= 0 { decrypt(b, 4330, skip as usize) } else { b.to_vec() }) };
        let cs = find(&bin, b"/CharStrings", 0)?;
        if let Some(a) = find(&bin[..cs], b"/Subrs", 0) {
            let mut l = Lex::new(&bin, a + 6);
            let n = l.next(false)?.int()?.clamp(0, 65536) as usize;
            o.subs.resize(n, vec![]);
            while let Some(x) = l.next(false) { match x { Obj::Word(w) if &*w == "dup" => { let Some(i) = l.next(false).and_then(|v| v.int()) else { break }; let Some(b) = bytes(&mut l) else { break }; if let Some(s) = usize::try_from(i).ok().and_then(|i| o.subs.get_mut(i)) { *s = b; } } Obj::Name(_) => break, _ => {} } if l.at >= cs { break; } }
        }
        let mut l = Lex::new(&bin, cs + 12);
        while let Some(x) = l.next(false) { match x { Obj::Name(n) => { let Some(b) = bytes(&mut l) else { break }; o.chars.entry(n.to_string()).or_insert(b); } Obj::Word(w) if &*w == "end" && !o.chars.is_empty() => break, _ => {} } }
        if o.chars.is_empty() { None } else { Some(o) }
    }
    pub fn has(&self, n: &str) -> bool { self.chars.contains_key(n) }
    pub fn outline(&self, n: &str) -> Path {
        let mut p = Path::default();
        let mut s = Pen { left: STEPS, ..Default::default() };
        self.go(n, &mut s, &mut p);
        p.transform(&self.m);
        p
    }
    fn go(&self, n: &str, s: &mut Pen, out: &mut Path) {
        let Some(c) = self.chars.get(n) else { return };
        self.run(c, s, out, 0);
        if s.open { out.close(); s.open = false; }
        if let (Some([x, y, b, a]), false) = (s.pair.take(), s.deep) {
            for (c, x, y) in [(b, 0., 0.), (a, x, y)] { if let Some(n) = name_of(encoding(names::STANDARD)[c as usize & 255]) { let mut q = Pen { left: s.left, x, y, deep: true, ..Default::default() }; self.go(n, &mut q, out); s.left = q.left; } }
        }
    }
    fn run(&self, b: &[u8], s: &mut Pen, out: &mut Path, depth: u32) -> bool {
        let mut i = 0;
        while i < b.len() {
            if s.left == 0 || s.st.len() > 200 { return false; }
            s.left -= 1;
            let v = b[i];
            i += 1;
            let a = |i: usize| s.arg(i);
            match v {
                13 => { let x = a(0); s.x += x; s.st.clear(); }
                21 => { let (x, y) = (a(0), a(1)); s.to(x, y, out); }
                22 => { let x = a(0); s.to(x, 0., out); }
                4 => { let y = a(0); s.to(0., y, out); }
                5 => { let (x, y) = (a(0), a(1)); s.line(x, y, out); s.st.clear(); }
                6 => { let x = a(0); s.line(x, 0., out); s.st.clear(); }
                7 => { let y = a(0); s.line(0., y, out); s.st.clear(); }
                8 => { let c = [a(0), a(1), a(2), a(3), a(4), a(5)]; s.curve(&c, out); s.st.clear(); }
                30 | 31 => { let t = std::mem::take(&mut s.st); if t.len() >= 4 { turns(&t[..4], v == 31, s, out); } }
                9 => { if s.open { out.close(); s.open = false; } s.st.clear(); }
                10 => { let k = s.st.pop().unwrap_or(-1.); if let Some(c) = (k >= 0.).then_some(k as usize).and_then(|k| self.subs.get(k)) { if depth > 10 || !self.run(c, s, out, depth + 1) { return false; } } }
                11 => return true,
                14 => return false,
                12 => {
                    i += 1;
                    match u8b(b, i - 1) {
                        6 => { let (sb, x, y, b, c) = (a(0), a(1), a(2), a(3), a(4)); s.pair = Some([x + s.x - sb, y, b, c]); return false; }
                        7 => { let (x, y) = (a(0), a(1)); s.x += x; s.y += y; s.st.clear(); }
                        12 => { let (d, n) = (s.st.pop().unwrap_or(1.), s.st.pop().unwrap_or(0.)); s.st.push(if d != 0. { n / d } else { 0. }); }
                        16 => {
                            let (k, n) = (s.st.pop().unwrap_or(0.), s.st.pop().unwrap_or(0.).max(0.) as usize);
                            let t = s.st.split_off(s.st.len().saturating_sub(n));
                            s.ps.clear();
                            match k as i32 {
                                1 => s.flex = Some(vec![]),
                                2 => {}
                                0 => { if let Some(f) = s.flex.take() { if let [_, p @ ..] = &f[..] { for c in p.chunks_exact(3) { out.cubic_to(c[0].0, c[0].1, c[1].0, c[1].1, c[2].0, c[2].1); } } } s.ps.extend(t.iter().skip(1).rev()); }
                                // hints change here: the program that does it
                                3 => s.ps.push(3.),
                                _ => s.ps.extend(t.iter().rev()),
                            }
                        }
                        17 => { let v = s.ps.pop().unwrap_or(0.); s.st.push(v); }
                        33 => s.st.clear(),
                        _ => s.st.clear(),
                    }
                }
                32..=246 => s.st.push(v as f32 - 139.),
                247..=250 => { s.st.push((v as f32 - 247.) * 256. + u8b(b, i) as f32 + 108.); i += 1; }
                251..=254 => { s.st.push(-(v as f32 - 251.) * 256. - u8b(b, i) as f32 - 108.); i += 1; }
                255 => { s.st.push(u32b(b, i) as i32 as f32); i += 4; }
                _ => s.st.clear(),
            }
        }
        true
    }
}
