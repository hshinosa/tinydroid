//! The fonts of a PDF file: from the codes in a text to outlines and widths. What a file does not bring is drawn with a font of the system, as wide as the file wants it.
use super::glyphs::*;
use super::draw::{Fonts, Kind};
use super::*;
use crate::gfx::geom::{Matrix, Path};
use crate::natives::charset::Set;

pub struct Letter {
    /// In ems, y goes up; None: there is nothing to be seen
    pub path: Option<Rc<Path>>,
    /// How far it is to the next one, in ems; and downwards if the text goes down, with the point that is the origin then
    pub width: f32, pub down: Option<(f32, f32, f32)>,
    /// Type 3: a small page of its own
    pub page: Option<Rc<Stream>>,
}
enum Program { True(True), Cff(Cff), One(One), /* one of the system */ None }
enum Sort {
    Simple { names: Vec<Option<Rc<str>>>, /* the file says itself which code is which letter */ said: bool, symbols: bool },
    /// CIDs: from the codes, to the glyphs
    Many { map: Map, gids: Option<Vec<u8>>, wide: Widths, down: Option<([f32; 2], Widths)>, unicode: Option<HashMap<u32, u32>> },
    Three { procs: Dict, names: Vec<Option<Rc<str>>> },
}
/// First and last, and what holds for them
type Widths = Vec<(u32, u32, Vec<f32>)>;
pub struct Face { p: Program, s: Sort, widths: HashMap<u32, f32>, missing: Option<f32>, like: (Kind, bool, bool), /* Type 3: its own measure, and what its letters use */ pub m: Matrix, pub own: Option<Dict>, letters: RefCell<HashMap<u32, Rc<Letter>>> }

/// From codes to CIDs, as the file or a name says it
#[derive(Default)]
struct Map { /* how many bytes, from, to */ spaces: Vec<(u32, u32, u32)>, /* from, to, the first CID */ to: Vec<(u32, u32, u32)>, down: bool, /* two bytes are a character of Unicode */ uni: bool, /* one or two are one of an older set with this name */ old: Option<&'static str> }
impl Map {
    fn named(n: &str) -> Map {
        // the names that everybody knows: what set of characters they begin with
        let old = [("RKSJ", "windows-31j"), ("EUC-", "EUC-JP"), ("GBK", "GBK"), ("GB-", "GBK"), ("GBpc", "GBK"), ("B5", "Big5"), ("KSC", "windows-949")].iter().filter(|_| !n.starts_with("Uni")).find(|(k, _)| if *k == "EUC-" { n.starts_with(k) } else { n.contains(k) }).map(|k| k.1);
        Map { old, spaces: vec![(2, 0, 0xffff)], to: if n.starts_with("Uni") { vec![] } else { vec![(0, 0xffff, 0)] }, down: n.ends_with("-V") || n == "V", uni: n.starts_with("Uni") }
    }
    /// The character that a code is, if the map says that
    fn meant(&self, c: u32) -> Option<u32> { if let Some(o) = self.old { if c < 0x80 { return Some(c); } let b = [(c >> 8) as u8, c as u8]; Set::new(o)?.read(if c < 256 { &b[1..] } else { &b }) } else { self.uni.then_some(c) } }
    fn read(doc: &Doc, s: &Stream, depth: u32) -> Map {
        let d = doc.data(s);
        let mut m = Map { down: doc.at(&s.d, "WMode").int() == Some(1), ..Default::default() };
        if depth < 4 { match doc.at(&s.d, "UseCMap") { Obj::Stream(b) => { let b = Map::read(doc, &b, depth + 1); m.spaces = b.spaces; m.to = b.to; } Obj::Name(n) => { let b = Map::named(&n); m.spaces = b.spaces; m.to = b.to; } _ => {} } }
        let num = |s: &[u8]| s.iter().take(4).fold(0, |v, b| v << 8 | *b as u32);
        each(&d, &mut |kind, v| match (kind, v) {
            ("codespacerange", [Obj::Str(a), Obj::Str(b)]) if !a.is_empty() => m.spaces.push((a.len().min(4) as u32, num(a), num(b))),
            ("cidrange", [Obj::Str(a), Obj::Str(b), Obj::Num(c)]) => m.to.push((num(a), num(b), *c as u32)),
            ("cidchar", [Obj::Str(a), Obj::Num(c)]) => m.to.push((num(a), num(a), *c as u32)),
            _ => {}
        });
        if m.spaces.is_empty() { m.spaces.push((2, 0, 0xffff)); }
        m.to.sort_by_key(|t| t.0);
        m
    }
    fn next(&self, s: &[u8]) -> (u32, usize) {
        if let Some(o) = self.old { let (a, b) = (s[0], s.get(1)); return match b { Some(b) if a > 0x80 && !(o == "windows-31j" && matches!(a, 0xa0..=0xdf)) => ((a as u32) << 8 | *b as u32, 2), _ => (a as u32, 1) }; }
        let mut v = 0;
        for n in 1..=s.len().min(4) {
            v = v << 8 | s[n - 1] as u32;
            // every byte has to lie between those of the first and the last one
            if self.spaces.iter().any(|(l, a, b)| *l == n as u32 && (0..n).all(|k| { let f = |v: u32| v >> (8 * k) & 255; (f(*a)..=f(*b)).contains(&f(v)) })) { return (v, n); }
        }
        let n = self.spaces.iter().map(|s| s.0).min().unwrap_or(1).min(s.len() as u32) as usize;
        (s[..n].iter().fold(0, |v, b| v << 8 | *b as u32), n)
    }
    fn cid(&self, c: u32) -> u32 { let k = self.to.partition_point(|t| t.0 <= c); self.to[..k].iter().rev().take(64).find(|t| c <= t.1).map_or(0, |t| t.2 + c - t.0) }
}
/// Goes through what stands between beginXY and endXY in such a table: two or three things at a time.
fn each(d: &[u8], f: &mut dyn FnMut(&str, &[Obj])) {
    let mut l = Lex::new(d, 0);
    let (mut kind, mut v) = (String::new(), vec![]);
    let mut n = 0;
    while let Some(o) = l.next(false) {
        n += 1;
        if n > 1_000_000 { break; }
        if let Obj::Word(w) = &o { if let Some(k) = w.strip_prefix("begin") { kind = k.to_string(); } else if w.starts_with("end") { kind.clear(); } v.clear(); continue; }
        if kind.is_empty() { continue; }
        v.push(o);
        if v.len() == if kind.ends_with("char") || kind == "codespacerange" { 2 } else { 3 } { f(&kind, &v); v.clear(); }
    }
}
fn unicode(doc: &Doc, s: &Stream) -> HashMap<u32, u32> {
    let d = doc.data(s);
    let mut m = HashMap::new();
    let num = |s: &[u8]| s.iter().take(4).fold(0, |v, b| v << 8 | *b as u32);
    let ch = |s: &[u8]| { let u: Vec<u16> = s.chunks_exact(2).take(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect(); char::decode_utf16(u).next().and_then(|c| c.ok()).map(|c| c as u32) };
    each(&d, &mut |kind, v| match (kind, v) {
        ("bfchar", [Obj::Str(a), Obj::Str(b)]) => if let Some(c) = ch(b) { m.insert(num(a), c); },
        ("bfrange", [Obj::Str(a), Obj::Str(b), Obj::Str(c)]) => if let Some(c) = ch(c) { let (a, b) = (num(a), num(b)); for i in a..=b.min(a.saturating_add(0xffff)) { m.insert(i, c + i - a); } },
        ("bfrange", [Obj::Str(a), Obj::Str(_), Obj::Arr(l)]) => for (i, c) in l.iter().enumerate() { if let Some(c) = ch(c.str()) { m.insert(num(a).wrapping_add(i as u32), c); } },
        _ => {}
    });
    m
}
/// `c [w w w]` and `first last w`, where each w has `n` numbers
fn widths(doc: &Doc, o: &Obj, n: usize) -> Widths {
    let a = doc.get(o);
    let (a, mut v, mut i) = (a.arr(), vec![], 0);
    while i + 1 < a.len() {
        let (c, x) = (doc.get(&a[i]).f().max(0.) as u32, doc.get(&a[i + 1]));
        if let Obj::Arr(l) = &x { let l: Vec<f32> = l.iter().map(|w| doc.get(w).f() / 1000.).collect(); for (k, w) in l.chunks_exact(n).enumerate() { v.push((c + k as u32, c + k as u32, w.to_vec())); } i += 2; }
        else { if i + 2 + n > a.len() { break; } v.push((c, x.f().max(0.) as u32, a[i + 2..i + 2 + n].iter().map(|w| doc.get(w).f() / 1000.).collect())); i += 2 + n; }
    }
    v.sort_by_key(|w| w.0);
    v
}
fn wide(w: &Widths, c: u32) -> Option<&[f32]> { let k = w.partition_point(|w| w.0 <= c); w[..k].iter().rev().take(64).find(|w| c <= w.1).map(|w| &w.2[..]) }

const DINGBATS: u32 = 0x2700;
/// ZapfDingbats: most of its codes lie in Unicode in the same order
fn dingbat(c: u32) -> u32 {
    match c { 0x20 => 0x20, 0x25 => 0x260e, 0x2a => 0x261b, 0x2b => 0x261e, 0x48 => 0x2605, 0x6c => 0x25cf, 0x6e => 0x25a0, 0x73 => 0x25b2, 0x74 => 0x25bc, 0x75 => 0x25c6, 0x77 => 0x25d7, 0x21..=0x7e => DINGBATS + c - 0x20,
        0xa8 => 0x2663, 0xa9 => 0x2666, 0xaa => 0x2665, 0xab => 0x2660, 0xac..=0xb5 => 0x2460 + c - 0xac, 0xd5 => 0x2192, 0xd6 => 0x2194, 0xd7 => 0x2195, 0xa1..=0xfe => DINGBATS + c - 0x40, _ => 0 }
}
impl Face {
    pub fn of(doc: &Doc, d: &Dict) -> Option<Face> {
        let sort = doc.at(d, "Subtype");
        let base = doc.at(d, "BaseFont");
        let name = base.name();
        let name = if name.len() > 7 && name.as_bytes()[6] == b'+' { &name[7..] } else { name };
        // of a font with many letters, the one that has them
        let below = doc.get(doc.at(d, "DescendantFonts").arr().first().unwrap_or(NONE));
        let inner = if sort.name() == "Type0" { below.dict()? } else { d };
        let about = doc.at(inner, "FontDescriptor");
        let none = Dict::default();
        let about = about.dict().unwrap_or(&none);
        let flags = doc.at(about, "Flags").int().unwrap_or(0);
        let low = name.to_ascii_lowercase();
        let any = |l: &[&str]| l.iter().any(|w| low.contains(w));
        let kind = if name == "Symbol" || name.starts_with("Symbol,") || name == "ZapfDingbats" { Kind::Symbols } else if any(&["courier", "mono", "consol", "typewriter"]) || flags & 1 != 0 && !any(&["arial", "helvetica", "times"]) { Kind::Mono }
            else if any(&["helvetica", "arial", "sans", "verdana", "calibri", "tahoma", "roboto"]) { Kind::Sans } else if flags & 2 != 0 || any(&["times", "serif", "roman", "georgia", "garamond", "palatino", "cambria", "bookman", "century", "minion"]) { Kind::Serif } else { Kind::Sans };
        let like = (kind, any(&["bold", "black", "heavy", "demi"]) || flags & 1 << 18 != 0, any(&["italic", "oblique"]) || flags & 64 != 0);
        let file = ["FontFile", "FontFile2", "FontFile3"].into_iter().find_map(|k| if let Obj::Stream(s) = doc.at(about, k) { Some(s) } else { None });
        let p = file.and_then(|s| {
            let b = doc.data(&s);
            // what it is stands at its beginning; what the file says about it is not always true
            Some(match b.get(..4)? { [0, 1, 0, 0] | b"OTTO" | b"true" | b"ttcf" => Program::True(True::open(b)?), [b'%', b'!', ..] | [0x80, ..] => Program::One(One::open(&b)?), [1, 0, ..] => Program::Cff(Cff::open(b)?), _ => One::open(&b).map(Program::One)? })
        }).unwrap_or(Program::None);
        let mut f = Face { p, s: Sort::Three { procs: Dict::default(), names: vec![] }, widths: HashMap::new(), missing: None, like, m: Matrix::ID, own: None, letters: Default::default() };
        if sort.name() == "Type0" {
            let e = doc.at(d, "Encoding");
            let map = match &e { Obj::Stream(s) => Map::read(doc, s, 0), e => Map::named(e.name()) };
            let gids = if let Obj::Stream(s) = doc.at(inner, "CIDToGIDMap") { Some(doc.data(&s)) } else { None };
            let down = map.down.then(|| (<[f32; 2]>::try_from(doc.nums(inner.raw("DW2"))).unwrap_or([880., -1000.]).map(|v| v / 1000.), widths(doc, inner.raw("W2"), 3)));
            f.missing = Some(doc.at(inner, "DW").num().unwrap_or(1000.) as f32 / 1000.);
            // (without all of that the numbers are those of the glyphs, and most fonts have the letters of ASCII in the same order there)
            let u = match (&f.p, doc.at(d, "ToUnicode")) { (Program::None, Obj::Stream(s)) => Some(unicode(doc, &s)), (Program::None, Obj::Name(_)) => Some((0..65536).map(|c| (c, c)).collect()), (Program::None, _) if e.name().starts_with("Identity") => Some((3..98).map(|c| (c, c + 29)).collect()), _ => None };
            f.s = Sort::Many { map, gids, wide: widths(doc, inner.raw("W"), 1), down, unicode: u };
            return Some(f);
        }
        // the names of the letters: from an encoding that everybody knows, or the font's own; and what is different from it
        let e = doc.at(d, "Encoding");
        let known = |n: &str| match n { "WinAnsiEncoding" => Some(names::WIN), "MacRomanEncoding" => Some(names::MAC), "StandardEncoding" => Some(names::STANDARD), _ => None };
        let mut table = known(e.name()).or_else(|| e.dict().and_then(|d| known(doc.at(d, "BaseEncoding").name())));
        let said = table.is_some() || e.dict().is_some();
        if table.is_none() && (matches!(f.p, Program::None) || matches!(f.p, Program::True(_)) && said) { table = Some(if name.starts_with("Symbol") { names::SYMBOL } else { names::STANDARD }); }
        let mut names: Vec<Option<Rc<str>>> = match (table, &f.p) {
            (None, Program::One(o)) => o.codes.iter().map(|n| n.as_deref().map(|n| n.into())).collect(),
            (None, _) => vec![None; 256],
            (Some(t), _) => encoding(t).iter().map(|c| name_of(*c).map(|n| n.into())).collect(),
        };
        if let Some(e) = e.dict() { let mut c = 0usize; for o in doc.at(e, "Differences").arr() { match doc.get(o) { Obj::Num(n) => c = n.max(0.) as usize, Obj::Name(n) => { if let Some(s) = names.get_mut(c) { *s = Some(n); } c += 1; } _ => {} } } }
        let first = doc.at(d, "FirstChar").int().unwrap_or(0).max(0) as u32;
        let three = sort.name() == "Type3";
        if three { f.m = match doc.nums(d.raw("FontMatrix"))[..] { [a, b, c, d, e, g] => Matrix([a, c, e, b, d, g, 0., 0., 1.]), _ => Matrix::scale(0.001, 0.001) }; }
        let one = if three { f.m.0[0] } else { 0.001 };
        for (i, w) in doc.at(d, "Widths").arr().iter().take(256).enumerate() { f.widths.insert(first + i as u32, doc.get(w).f() * one); }
        f.missing = doc.at(about, "MissingWidth").num().map(|v| v as f32 * one);
        if three {
            f.own = doc.at(d, "Resources").dict().cloned();
            f.s = Sort::Three { procs: doc.at(d, "CharProcs").dict()?.clone(), names };
        } else { f.s = Sort::Simple { names, said, symbols: name == "ZapfDingbats" }; }
        Some(f)
    }
    pub fn down(&self) -> bool { matches!(&self.s, Sort::Many { map, .. } if map.down) }
    /// The next code in a text, and how many bytes it has
    pub fn next(&self, s: &[u8]) -> (u32, usize) { if let Sort::Many { map, .. } = &self.s { map.next(s) } else { (s[0] as u32, 1) } }
    pub fn letter(&self, doc: &Doc, fonts: &Fonts, c: u32) -> Rc<Letter> {
        if let Some(l) = self.letters.borrow().get(&c) { return l.clone(); }
        let l = Rc::new(self.make(doc, fonts, c));
        self.letters.borrow_mut().insert(c, l.clone());
        l
    }
    /// A letter of the system in the place of one that is not there
    fn lent(&self, fonts: &Fonts, c: u32, want: Option<f32>) -> (Path, f32) {
        let Some((f, g)) = fonts.find(c, self.like.0, self.like.1, self.like.2).filter(|_| c != 0) else { return (Path::default(), want.unwrap_or(0.5)) };
        let (mut p, a) = (f.outline(g), f.advance(g));
        let w = want.unwrap_or(a);
        // about as wide as the one that is missing, so that words do not run into each other
        let k = if a > 0. && w > 0. { (w / a).clamp(0.6, 1.3) } else { 1. };
        p.transform(&Matrix::scale(k, -1.));
        // there is only one with letters of the same width
        if self.like.0 == Kind::Mono && self.like.2 { p.transform(&Matrix([1., 0.2, 0., 0., 1., 0., 0., 0., 1.])); }
        if self.like.0 == Kind::Mono && self.like.1 { let q = p.clone(); p.add(&q, &Matrix::translate(0.04, 0.)); p.transform(&Matrix::translate(-0.02, 0.)); }
        (p, w)
    }
    fn make(&self, doc: &Doc, fonts: &Fonts, c: u32) -> Letter {
        let own = self.widths.get(&c).copied();
        let end = |p: Path, width: f32| Letter { path: (!p.is_empty()).then(|| Rc::new(p)), width, down: None, page: None };
        match &self.s {
            Sort::Three { procs, names } => {
                let s = names.get(c as usize).and_then(|n| n.as_ref()).map(|n| doc.at(procs, n));
                Letter { path: None, width: own.or(self.missing).unwrap_or(0.), down: None, page: if let Some(Obj::Stream(s)) = s { Some(s) } else { None } }
            }
            Sort::Many { map, gids, wide: w, down, unicode } => {
                let cid = map.cid(c);
                // Nobody here has the lists from characters to CIDs. In all of them those of ASCII come first, and most often they are half as wide as the others.
                let said = map.meant(c);
                let width = if let Some(u) = said { let narrow = matches!(u, 0x20..=0x7e | 0xff61..=0xff9f); if narrow { wide(w, u.wrapping_sub(31)).or_else(|| wide(w, u.wrapping_add(199))).map_or(0.5, |w| w[0]) } else { self.missing.unwrap_or(1.) } } else { wide(w, cid).map(|w| w[0]).or(self.missing).unwrap_or(1.) };
                let mut l = match &self.p {
                    Program::None => { let u = unicode.as_ref().and_then(|u| u.get(&c).copied()).or(said).unwrap_or(0); end(self.lent(fonts, u, Some(width)).0, width) }
                    Program::Cff(f) => end(f.outline(f.of_cid(cid as u16) as usize), width),
                    Program::True(t) => {
                        let g = match (gids, &t.cff) { (Some(m), _) => m.get(2 * cid as usize..2 * cid as usize + 2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]])), (None, Some(f)) => f.of_cid(cid as u16), _ if said.is_some() => t.map(3, 1, said.unwrap()), _ => cid as u16 };
                        end(t.outline(g), width)
                    }
                    Program::One(o) => end(o.codes.get(c as usize).and_then(|n| n.as_ref()).map_or(Path::default(), |n| o.outline(n)), width),
                };
                if let Some((d, w2)) = down { l.down = Some(match wide(w2, cid) { Some([a, x, y]) => (*a, *x, *y), _ => (d[1], width / 2., d[0]) }); }
                l
            }
            Sort::Simple { names, said, symbols } => {
                let n = names.get(c as usize).and_then(|n| n.as_deref());
                let (path, system) = match &self.p {
                    Program::One(o) => (n.filter(|n| o.has(n)).map(|n| o.outline(n)), false),
                    Program::Cff(f) => { let g = n.and_then(|n| f.named(n)).unwrap_or(if f.cid { c as u16 } else { f.codes[c as usize & 255] }); ((g != 0).then(|| f.outline(g as usize)), false) }
                    Program::True(t) => {
                        // names if the file has them, and codes in a font whose letters are signs; if one does not work, then the other
                        let by_name = || n.map_or(0, |n| {
                            let u = meaning(n);
                            let mut g = u.map_or(0, |u| t.map(3, 1, u));
                            if g == 0 { g = u.map_or(0, |u| t.map(0, 99, u)); }
                            if g == 0 && t.has(1, 0) { if let Some(k) = u.and_then(|u| encoding(names::MAC).iter().position(|m| *m == u)) { g = t.map(1, 0, k as u32); } }
                            if g == 0 { g = t.named(n); }
                            if g == 0 { g = t.cff.as_ref().and_then(|f| f.named(n)).unwrap_or(0); }
                            g
                        });
                        let by_code = || { let mut g = [0u32, 0xf000, 0xf100, 0xf200].iter().map(|b| t.map(3, 0, b + c)).find(|g| *g != 0).unwrap_or(0); if g == 0 { g = t.map(1, 0, c); } if g == 0 { g = t.map(3, 1, c); } if g == 0 { g = t.map(0, 99, c); } if g == 0 { if let Some(f) = &t.cff { g = f.codes[c as usize & 255]; } } g };
                        let g = if *said && !t.has(3, 0) { match by_name() { 0 => by_code(), g => g } } else { match by_code() { 0 => by_name(), g => g } };
                        ((g != 0).then(|| t.outline(g)), false)
                    }
                    Program::None => (None, true),
                };
                if !system { return end(path.unwrap_or_default(), own.or(self.missing).unwrap_or(0.)); }
                let u = if *symbols { dingbat(c) } else { n.and_then(meaning).unwrap_or(0) };
                let want = own.or_else(|| {
                    let l = match self.like { (Kind::Symbols, ..) if *symbols => return names::W_DINGBATS.get((c as usize).wrapping_sub(32)).map(|w| *w as f32 / 1000.), (Kind::Symbols, ..) => names::W_SYMBOLS, (Kind::Mono, ..) => return Some(0.6), (Kind::Sans, false, _) => names::W_SANS, (Kind::Sans, true, _) => names::W_SANS_BOLD, (Kind::Serif, false, false) => names::W_SERIF, (Kind::Serif, true, false) => names::W_SERIF_BOLD, (Kind::Serif, false, true) => names::W_SERIF_ITALIC, (Kind::Serif, true, true) => names::W_SERIF_BOLD_ITALIC };
                    l.binary_search_by_key(&u, |w| w.0 as u32).ok().map(|i| l[i].1 as f32 / 1000.)
                }).or(self.missing);
                let (p, w) = self.lent(fonts, u, want);
                end(p, w)
            }
        }
    }
}
