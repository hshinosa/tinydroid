//! PDF files of others: what PdfRenderer shows (fw/pdf.rs). Here is the file itself: its objects, where they are, and what lies in its streams. `draw.rs` draws a page, `fonts.rs` and
//! `glyphs.rs` have its letters, `colour.rs` its colours, `picture.rs` its pictures, `shade.rs` what changes from one colour to another.
//!
//! A file can come from anywhere. Nothing here trusts a number in it: what is looked up may be missing, every depth has an end, and `Fuel` counts the work, so that a page that
//! would take for ever stops in the middle.
mod ccitt;
mod colour;
mod draw;
mod filter;
mod fonts;
mod glyphs;
mod jbig2;
#[rustfmt::skip]
mod names;
mod picture;
mod shade;
pub use draw::{Fonts, Kind, Page, FILES};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[derive(Clone, Debug, Default)]
pub enum Obj { #[default] Null, Bool(bool), Num(f64), Str(Rc<[u8]>), Name(Rc<str>), Arr(Rc<Vec<Obj>>), Dict(Rc<Dict>), Stream(Rc<Stream>), Ref(u32, u32), /* a word that is none of these: an operator, for example */ Word(Rc<str>) }
#[derive(Clone, Debug, Default)]
pub struct Dict(Vec<(Rc<str>, Obj)>);
/// `own`: its bytes, if they are not in the file; `id`: which object it is, or belongs to: that is a part of the key
#[derive(Clone, Debug)]
pub struct Stream { pub d: Dict, at: usize, len: usize, own: Option<Rc<Vec<u8>>>, pub id: (u32, u32) }
const NONE: &Obj = &Obj::Null;
impl Dict {
    /// As it stands there, maybe a reference
    pub fn raw(&self, k: &str) -> &Obj { self.0.iter().rev().find(|e| &*e.0 == k).map_or(NONE, |e| &e.1) }
    pub fn has(&self, k: &str) -> bool { !matches!(self.raw(k), Obj::Null) }
    pub fn each(&self) -> impl Iterator<Item = &(Rc<str>, Obj)> { self.0.iter() }
}
impl Obj {
    pub fn num(&self) -> Option<f64> { if let Obj::Num(v) = self { Some(*v) } else { None } }
    pub fn f(&self) -> f32 { self.num().unwrap_or(0.) as f32 }
    pub fn int(&self) -> Option<i64> { self.num().map(|v| v as i64) }
    pub fn name(&self) -> &str { if let Obj::Name(n) = self { n } else { "" } }
    pub fn str(&self) -> &[u8] { if let Obj::Str(s) = self { s } else { &[] } }
    pub fn arr(&self) -> &[Obj] { if let Obj::Arr(a) = self { a } else { &[] } }
    /// Of a stream as well
    pub fn dict(&self) -> Option<&Dict> { match self { Obj::Dict(d) => Some(d), Obj::Stream(s) => Some(&s.d), _ => None } }
    pub fn is(&self) -> bool { !matches!(self, Obj::Null) }
    pub fn yes(&self) -> bool { matches!(self, Obj::Bool(true)) }
}

/// How much more may be done for a page. A letter, a line or a hundred pixels cost about one.
pub struct Fuel(Cell<u64>);
impl Fuel {
    pub fn new(n: u64) -> Fuel { Fuel(Cell::new(n)) }
    /// False: there is not that much left
    pub fn burn(&self, n: usize) -> bool { let l = self.0.get(); self.0.set(l.saturating_sub(n as u64)); l >= n as u64 && l > 0 }
    pub fn out(&self) -> bool { self.0.get() == 0 }
}

// ---- reading ----
pub fn white(b: u8) -> bool { matches!(b, 0 | 9 | 10 | 12 | 13 | 32) }
fn mark(b: u8) -> bool { matches!(b, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%') }
fn hex(b: u8) -> Option<u8> { (b as char).to_digit(16).map(|v| v as u8) }
pub struct Lex<'a> { pub d: &'a [u8], pub at: usize }
impl<'a> Lex<'a> {
    pub fn new(d: &'a [u8], at: usize) -> Lex<'a> { Lex { d, at: at.min(d.len()) } }
    pub fn skip(&mut self) {
        while let Some(&b) = self.d.get(self.at) {
            if b == b'%' { while self.d.get(self.at).is_some_and(|b| !matches!(b, 10 | 13)) { self.at += 1; } } else if white(b) { self.at += 1; } else { break; }
        }
    }
    fn peek(&self) -> u8 { self.d.get(self.at).copied().unwrap_or(0) }
    fn word(&mut self) -> &'a [u8] { let a = self.at; while self.d.get(self.at).is_some_and(|b| !white(*b) && !mark(*b)) { self.at += 1; } &self.d[a..self.at] }
    /// The next thing. None at the end. `refs`: `7 0 R` is one thing (in the file, but not in the contents of a page)
    pub fn next(&mut self, refs: bool) -> Option<Obj> { self.deep(refs, 0) }
    fn deep(&mut self, refs: bool, depth: u32) -> Option<Obj> {
        self.skip();
        let b = *self.d.get(self.at)?;
        // what is nested deeper than this is no document
        if depth > 64 { self.at = self.d.len(); return None; }
        Some(match b {
            b'/' => { self.at += 1; let w = self.word(); Obj::Name(name(w)) }
            b'(' => { self.at += 1; Obj::Str(self.text().into()) }
            b'<' if self.d.get(self.at + 1) == Some(&b'<') => {
                self.at += 2;
                let mut v = vec![];
                loop {
                    self.skip();
                    match self.d.get(self.at) {
                        None => break,
                        Some(b'>') => { self.at += if self.d.get(self.at + 1) == Some(&b'>') { 2 } else { 1 }; break }
                        Some(b'/') => { self.at += 1; let k = name(self.word()); self.skip(); if self.peek() == b'>' { continue; } let was = self.at; match self.deep(refs, depth + 1)? { Obj::Word(w) if &*w == "endobj" || &*w == "stream" => { self.at = was; break } o => v.push((k, o)) } }
                        // no key: something is missing
                        _ => { let was = self.at; if let Obj::Word(w) = self.deep(refs, depth + 1)? { if &*w == "endobj" || &*w == "stream" { self.at = was; break; } } }
                    }
                }
                Obj::Dict(Rc::new(Dict(v)))
            }
            b'<' => {
                self.at += 1;
                let (mut v, mut half) = (vec![], None);
                while let Some(&b) = self.d.get(self.at) { self.at += 1; if b == b'>' { break; } if let Some(h) = hex(b) { match half.take() { None => half = Some(h), Some(a) => v.push(a << 4 | h) } } }
                if let Some(a) = half { v.push(a << 4); }
                Obj::Str(v.into())
            }
            b'[' => {
                self.at += 1;
                let mut v = vec![];
                loop {
                    self.skip();
                    match self.d.get(self.at) { None => break, Some(b']') => { self.at += 1; break } _ => {} }
                    let was = self.at;
                    match self.deep(refs, depth + 1)? { Obj::Word(w) if &*w == "endobj" => { self.at = was; break } o => v.push(o) }
                }
                Obj::Arr(Rc::new(v))
            }
            b'0'..=b'9' | b'+' | b'-' | b'.' => {
                let a = self.at;
                let w = self.word();
                let v = number(w);
                if refs && w.len() < 11 && w.iter().all(|b| b.is_ascii_digit()) {
                    // is it the beginning of `7 0 R`?
                    let end = self.at;
                    self.skip();
                    let g = self.word();
                    if !g.is_empty() && g.len() < 6 && g.iter().all(|b| b.is_ascii_digit()) { self.skip(); if self.peek() == b'R' && self.d.get(self.at + 1).is_none_or(|b| white(*b) || mark(*b)) { self.at += 1; return Some(Obj::Ref(v as u32, number(g) as u32)); } }
                    self.at = end;
                }
                if self.at == a { self.at += 1; }
                Obj::Num(v)
            }
            b')' | b'>' | b']' | b'{' | b'}' => { self.at += 1; Obj::Word((b as char).to_string().into()) }
            _ => match self.word() { b"true" => Obj::Bool(true), b"false" => Obj::Bool(false), b"null" => Obj::Null, w => Obj::Word(String::from_utf8_lossy(&w[..w.len().min(64)]).into()) }
        })
    }
    /// What stands in round brackets, behind the first one
    fn text(&mut self) -> Vec<u8> {
        let (mut v, mut deep) = (vec![], 1);
        while let Some(&b) = self.d.get(self.at) {
            self.at += 1;
            match b {
                b'(' => { deep += 1; v.push(b); }
                b')' => { deep -= 1; if deep == 0 { break; } v.push(b); }
                b'\\' => {
                    let Some(&c) = self.d.get(self.at) else { break };
                    self.at += 1;
                    match c {
                        b'n' => v.push(10), b'r' => v.push(13), b't' => v.push(9), b'b' => v.push(8), b'f' => v.push(12),
                        b'0'..=b'7' => { let mut n = (c - b'0') as u32; for _ in 0..2 { match self.d.get(self.at) { Some(&c @ b'0'..=b'7') => { n = n * 8 + (c - b'0') as u32; self.at += 1; } _ => break } } v.push(n as u8); }
                        // the line goes on
                        13 => if self.d.get(self.at) == Some(&10) { self.at += 1; }, 10 => {}
                        c => v.push(c),
                    }
                }
                13 => { if self.d.get(self.at) == Some(&10) { self.at += 1; } v.push(10); }
                b => v.push(b),
            }
        }
        v
    }
}
fn name(w: &[u8]) -> Rc<str> {
    if w.iter().all(|b| b.is_ascii() && *b != b'#') { return std::str::from_utf8(w).unwrap_or("").into(); }
    let (mut o, mut i) = (String::new(), 0);
    while i < w.len() { match (w[i], w.get(i + 1).and_then(|b| hex(*b)), w.get(i + 2).and_then(|b| hex(*b))) { (b'#', Some(a), Some(b)) => { o.push((a << 4 | b) as char); i += 3; } (b, ..) => { o.push(b as char); i += 1; } } }
    o.into()
}
/// Numbers of others: 1.2.3, --5 and 12-34 come up
fn number(w: &[u8]) -> f64 {
    let (mut v, mut k, mut dot, mut neg, mut any) = (0f64, 1f64, false, false, false);
    for &b in w { match b { b'-' if !any => neg = true, b'+' => {} b'.' if !dot => dot = true, b'0'..=b'9' => { any = true; if dot { k /= 10.; v += (b - b'0') as f64 * k; } else { v = v * 10. + (b - b'0') as f64; } } _ => break } }
    let v = if v.is_finite() { v } else { 0. };
    if neg { -v } else { v }
}

// ---- the file ----
#[derive(Clone, Copy, Debug)]
enum Place { At(usize), /* in the object stream with this number, as the so-and-so-manieth */ In(u32, u32), Free }
pub enum Bytes { Own(Vec<u8>), Map(&'static [u8]) }
impl std::ops::Deref for Bytes { type Target = [u8]; fn deref(&self) -> &[u8] { match self { Bytes::Own(v) => v, Bytes::Map(m) => m } } }
#[derive(Debug, PartialEq)]
pub enum Bad { /* it is no PDF, or too much of it is missing */ Damaged, /* somebody has to know a word */ Locked, /* nobody here knows how it is locked */ Strange }
pub struct Doc {
    d: Bytes, places: RefCell<HashMap<u32, Place>>, pub trailer: Dict, lock: Option<filter::Lock>, pub pages: Vec<Rc<Dict>>,
    seen: RefCell<HashMap<u32, Obj>>, /* objects that are being read: one that leads to itself has no value */ busy: RefCell<HashSet<u32>>,
    /// The last object streams, unpacked: number, its contents, and what is where in it
    packs: RefCell<Vec<(u32, Rc<(Vec<u8>, Vec<(u32, usize)>)>)>>,
    /// Somebody has looked through all of the file already
    rebuilt: Cell<bool>,
}
/// No page of a real document needs more objects than this, and a list of them goes as long as this.
const MANY: usize = 1 << 20;
const PAGES: usize = 200_000;
fn find(d: &[u8], what: &[u8], from: usize) -> Option<usize> { d.get(from..)?.windows(what.len()).position(|w| w == what).map(|p| p + from) }
impl Doc {
    pub fn open(d: Bytes) -> Result<Doc, Bad> {
        // some have a letter in front of it
        let head = find(&d[..d.len().min(1024)], b"%PDF-", 0).ok_or(Bad::Damaged)?;
        let mut o = Doc { d, places: Default::default(), trailer: Dict::default(), lock: None, pages: vec![], seen: Default::default(), busy: Default::default(), packs: Default::default(), rebuilt: Cell::new(false) };
        // (the list of pages can lie in a stream that is locked)
        let ok = o.tables(head).is_some();
        if ok { o.unlock()?; }
        if !ok || !o.true_() || o.root().is_none() { o.rebuild(); o.unlock()?; }
        o.pages = o.tree();
        if o.pages.is_empty() && !o.rebuilt.get() { o.rebuild(); o.unlock()?; o.pages = o.tree(); }
        if o.pages.is_empty() { return Err(Bad::Damaged); }
        Ok(o)
    }
    /// Is every object where the tables say that it is? If one of them is not, who knows about the others.
    fn true_(&self) -> bool { self.places.borrow().iter().all(|(id, p)| if let Place::At(a) = p { let mut l = Lex::new(&self.d, *a); l.skip(); number(l.word()) as u32 == *id } else { true }) }
    fn root(&self) -> Option<Obj> { let r = self.get(self.trailer.raw("Root")); r.dict()?.has("Pages").then_some(r) }
    /// The tables that say where the objects are, from the last one to the first. What a later one says counts.
    fn tables(&mut self, head: usize) -> Option<()> {
        let tail = self.d.len().saturating_sub(2048);
        let s = self.d[tail..].windows(9).rposition(|w| w == b"startxref")? + tail;
        let mut todo = vec![Lex::new(&self.d, s + 9).next(false)?.int()? as usize];
        let (mut been, mut places, mut last) = (HashSet::new(), HashMap::new(), None);
        while let Some(at) = todo.pop() {
            if !been.insert(at) || been.len() > 4096 { continue; }
            // numbers count from the %, but not all writers know that
            let mut l = Lex::new(&self.d, at.checked_add(head)?);
            l.skip();
            let t = if self.d.get(l.at..l.at + 4) == Some(b"xref") { l.at += 4; self.table(&mut l, head, &mut places)? } else { self.table_stream(at.checked_add(head)?, head, &mut places)? };
            for k in ["Prev", "XRefStm"] { if let Some(p) = t.raw(k).int() { todo.push(p as usize); } }
            if last.is_none() { last = Some(t); }
        }
        self.places = RefCell::new(places);
        self.trailer = last?;
        Some(())
    }
    fn table(&self, l: &mut Lex, head: usize, places: &mut HashMap<u32, Place>) -> Option<Dict> {
        loop {
            l.skip();
            match l.next(false)? {
                Obj::Word(w) if &*w == "trailer" => { let Obj::Dict(d) = l.next(true)? else { return None }; return Some((*d).clone()); }
                Obj::Num(mut first) => {
                    let n = l.next(false)?.int()?;
                    if n < 0 || first < 0. { return None; }
                    for i in 0..n as u64 {
                        let (at, _, kind) = (l.next(false)?.int()?, l.next(false)?, l.next(false)?);
                        let Obj::Word(k) = kind else { return None };
                        // some count from 1, and still begin with the one that is always free
                        if (first, i, at, &*k) == (1., 0, 0, "f") { first = 0.; }
                        let id = u32::try_from(first as u64 + i).ok()?;
                        if places.len() > 8 * MANY { return None; }
                        places.entry(id).or_insert(if &*k == "n" && at > 0 { Place::At(at as usize + head) } else { Place::Free });
                    }
                }
                _ => return None,
            }
        }
    }
    fn table_stream(&self, at: usize, head: usize, places: &mut HashMap<u32, Place>) -> Option<Dict> {
        let (_, Obj::Stream(s)) = self.object(at, false)? else { return None };
        let d = self.data(&s);
        let w: Vec<usize> = s.d.raw("W").arr().iter().map(|v| v.int().unwrap_or(0).clamp(0, 16) as usize).collect();
        let [a, b, c] = w[..] else { return None };
        let size = s.d.raw("Size").int().unwrap_or(0) as f64;
        let index = s.d.raw("Index").arr();
        let whole = [Obj::Num(0.), Obj::Num(size)];
        let mut rows = d.chunks_exact((a + b + c).max(1));
        for p in (if index.is_empty() { &whole[..] } else { index }).chunks_exact(2) {
            for id in p[0].int()?..p[0].int()?.checked_add(p[1].int()?)? {
                let Some(r) = rows.next() else { break };
                let n = |r: &[u8]| r.iter().fold(0u64, |v, b| v << 8 | *b as u64);
                let (k, v, i) = (if a == 0 { 1 } else { n(&r[..a]) }, n(&r[a..a + b]), n(&r[a + b..]));
                places.entry(u32::try_from(id).ok()?).or_insert(match k { 1 => Place::At((v as usize).saturating_add(head)), 2 => Place::In(v as u32, i as u32), _ => Place::Free });
            }
        }
        Some(s.d.clone())
    }
    /// The tables are wrong: look at all of the file for what begins like an object.
    fn rebuild(&mut self) {
        self.rebuilt.set(true);
        self.seen.borrow_mut().clear(); self.packs.borrow_mut().clear();
        let (mut places, mut packs, mut last) = (HashMap::new(), vec![], Dict::default());
        let d = &self.d[..];
        let mut i = 0;
        while i < d.len() {
            // the beginning of a word
            if i > 0 && !white(d[i - 1]) && !mark(d[i - 1]) || white(d[i]) { i += 1; continue; }
            if d[i].is_ascii_digit() {
                let mut l = Lex::new(d, i);
                let a = l.word(); l.skip();
                let b = l.word(); l.skip();
                let own = |w: &[u8]| !w.is_empty() && w.len() < 11 && w.iter().all(|b| b.is_ascii_digit());
                if own(a) && own(b) && d.get(l.at..l.at + 3) == Some(b"obj") {
                    let id = number(a) as u32;
                    // (the last one of several with the same number counts)
                    if places.len() < 8 * MANY { places.insert(id, Place::At(i)); }
                    l.at += 3;
                    if let Some(Obj::Dict(h)) = l.next(true) {
                        match h.raw("Type").name() { "ObjStm" => packs.push(id), "XRef" | "" if h.has("Root") => for e in h.each() { last.0.push(e.clone()); }, "Catalog" if !last.has("Root") => last.0.push(("Root".into(), Obj::Ref(id, 0))), _ => {} }
                        // what is in a stream looks like anything
                        l.skip();
                        if d.get(l.at..l.at + 6) == Some(b"stream") { if let Some(e) = find(d, b"endstream", l.at) { l.at = e + 9; } }
                    }
                    i = l.at.max(i + 1);
                    continue;
                }
                i += a.len().max(1);
                continue;
            }
            if d[i..].starts_with(b"trailer") { let mut l = Lex::new(d, i + 7); if let Some(Obj::Dict(h)) = l.next(true) { for e in h.each() { last.0.push(e.clone()); } } i = l.at.max(i + 7); continue; }
            i += 1;
        }
        self.places = RefCell::new(places);
        self.trailer = last;
        // what is in object streams can only be read when the key is known
        let _ = self.unlock();
        for id in packs { if let Some(p) = self.pack(id) { for (k, e) in p.1.iter().enumerate() { self.places.borrow_mut().entry(e.0).or_insert(Place::In(id, k as u32)); } } }
        if self.root().is_none() {
            let ids: Vec<u32> = self.places.borrow().keys().copied().collect();
            if let Some(id) = ids.into_iter().find(|id| self.get(&Obj::Ref(*id, 0)).dict().is_some_and(|d| d.raw("Type").name() == "Catalog")) { self.trailer.0.push(("Root".into(), Obj::Ref(id, 0))); }
        }
        self.seen.borrow_mut().clear();
    }
    /// The object that begins at a place in the file, and its number. `locked`: its texts are
    fn object(&self, at: usize, locked: bool) -> Option<(u32, Obj)> {
        let mut l = Lex::new(&self.d, at);
        let (id, gen) = (l.next(false)?.int()? as u32, l.next(false)?.int()? as u32);
        if !matches!(l.next(false)?, Obj::Word(w) if &*w == "obj") { return None; }
        let o = l.next(true)?;
        let o = match o {
            Obj::Dict(d) => {
                l.skip();
                if self.d.get(l.at..l.at + 6) != Some(b"stream") { Obj::Dict(d) } else {
                    let mut a = l.at + 6;
                    if self.d.get(a) == Some(&13) { a += 1; }
                    if self.d.get(a) == Some(&10) { a += 1; }
                    let end = |n: usize| { let mut l = Lex::new(&self.d, a.checked_add(n)?); l.skip(); (self.d.get(l.at..l.at + 9) == Some(b"endstream")).then_some(n) };
                    let len = self.get(d.raw("Length")).int().and_then(|n| end(usize::try_from(n).ok()?));
                    // its length is not true
                    let len = len.or_else(|| find(&self.d, b"endstream", a).map(|e| { let mut n = e - a; if n > 0 && self.d[a + n - 1] == 10 { n -= 1; } if n > 0 && self.d[a + n - 1] == 13 { n -= 1; } n })).unwrap_or(self.d.len().saturating_sub(a));
                    Obj::Stream(Rc::new(Stream { d: (*d).clone(), at: a, len, own: None, id: (id, gen) }))
                }
            }
            o => o,
        };
        Some((id, match &self.lock { Some(k) if locked => k.texts(&o, (id, gen), 0), _ => o }))
    }
    fn pack(&self, id: u32) -> Option<Rc<(Vec<u8>, Vec<(u32, usize)>)>> {
        if let Some(p) = self.packs.borrow().iter().find(|p| p.0 == id) { return Some(p.1.clone()); }
        let Place::At(at) = *self.places.borrow().get(&id)? else { return None };
        let (_, Obj::Stream(s)) = self.object(at, true)? else { return None };
        let d = self.data(&s);
        let (n, first) = (s.d.raw("N").int()?, s.d.raw("First").int()?);
        let mut l = Lex::new(&d, 0);
        let mut v = vec![];
        for _ in 0..n { let (Some(Obj::Num(i)), Some(Obj::Num(o))) = (l.next(false), l.next(false)) else { break }; v.push((i as u32, (o as usize).saturating_add(first as usize))); }
        let p = Rc::new((d, v));
        let mut all = self.packs.borrow_mut();
        if all.len() >= 8 { all.remove(0); }
        all.push((id, p.clone()));
        Some(p)
    }
    /// What it is, if it is a reference
    pub fn get(&self, o: &Obj) -> Obj {
        let mut o = o.clone();
        for _ in 0..16 {
            let Obj::Ref(id, _) = o else { return o };
            if let Some(v) = self.seen.borrow().get(&id) { o = v.clone(); continue; }
            if !self.busy.borrow_mut().insert(id) { return Obj::Null; }
            let place = self.places.borrow().get(&id).copied();
            let v = match place {
                Some(Place::At(at)) => self.object(at, true).filter(|v| v.0 == id).map(|v| v.1),
                Some(Place::In(p, k)) => self.pack(p).and_then(|p| { let at = p.1.get(k as usize).filter(|e| e.0 == id).or_else(|| p.1.iter().find(|e| e.0 == id))?.1; Lex::new(&p.0, at).next(true) }),
                _ => None,
            }.unwrap_or_default();
            self.busy.borrow_mut().remove(&id);
            // (what is large lies in streams, and those are only places)
            let mut s = self.seen.borrow_mut();
            if s.len() > 20_000 { s.clear(); }
            s.insert(id, v.clone());
            o = v;
        }
        Obj::Null
    }
    pub fn at(&self, d: &Dict, k: &str) -> Obj { self.get(d.raw(k)) }
    /// With a second name, as pictures within the contents have them
    pub fn either(&self, d: &Dict, k: &str, short: &str) -> Obj { let v = self.at(d, k); if v.is() { v } else { self.at(d, short) } }
    pub fn nums(&self, o: &Obj) -> Vec<f32> { self.get(o).arr().iter().map(|v| self.get(v).f()).collect() }
    pub fn rect(&self, o: &Obj) -> Option<[f32; 4]> { let v = self.nums(o); let [a, b, c, d] = v[..] else { return None }; let r = [a.min(c), b.min(d), a.max(c), b.max(d)]; r.iter().all(|v| v.is_finite()).then_some(r) }
    fn unlock(&mut self) -> Result<(), Bad> {
        self.lock = None;
        let e = self.at(&self.trailer, "Encrypt");
        let Some(e) = e.dict() else { return Ok(()) };
        // what it needs may itself be behind references
        let mut all = Dict::default();
        for (k, v) in e.each() { all.0.push((k.clone(), self.get(v))); }
        let id = self.get(self.at(&self.trailer, "ID").arr().first().unwrap_or(NONE)).str().to_vec();
        self.lock = Some(filter::Lock::new(self, &all, &id)?);
        self.seen.borrow_mut().clear(); self.packs.borrow_mut().clear();
        Ok(())
    }
    /// All pages in their order. What a page does not say itself, it has from what it belongs to.
    fn tree(&self) -> Vec<Rc<Dict>> {
        const HEIRS: [&str; 4] = ["Resources", "MediaBox", "CropBox", "Rotate"];
        let Some(root) = self.root() else { return vec![] };
        let (mut out, mut been, mut todo) = (vec![], HashSet::new(), vec![(root.dict().map_or(Obj::Null, |d| d.raw("Pages").clone()), Dict::default(), 0)]);
        while let Some((o, from, depth)) = todo.pop() {
            if let Obj::Ref(id, _) = o { if !been.insert(id) { continue; } }
            let o = self.get(&o);
            let Some(d) = o.dict() else { continue };
            if depth > 64 || out.len() >= PAGES { break; }
            let mut own = from.clone();
            for k in HEIRS { if d.has(k) { own.0.retain(|e| &*e.0 != k); own.0.push((k.into(), d.raw(k).clone())); } }
            let kids = self.at(d, "Kids");
            if kids.arr().is_empty() || d.raw("Type").name() == "Page" { if d.raw("Type").name() != "Pages" { for e in d.each() { if !HEIRS.contains(&&*e.0) { own.0.push(e.clone()); } } out.push(Rc::new(own)); } continue; }
            for k in kids.arr().iter().rev().take(PAGES) { todo.push((k.clone(), own.clone(), depth + 1)); }
        }
        out
    }
    /// The bytes of a stream as they are in the file, but not locked any more
    fn packed(&self, s: &Stream) -> std::borrow::Cow<'_, [u8]> {
        if let Some(v) = &s.own { return v[..].to_vec().into(); }
        let end = s.at.saturating_add(s.len).min(self.d.len());
        let d = &self.d[s.at.min(end)..end];
        match &self.lock { Some(k) if s.d.raw("Type").name() != "XRef" => k.stream(self, s, d).into(), _ => d.into() }
    }
    pub fn data(&self, s: &Stream) -> Vec<u8> { filter::unpack(self, s, false).0 }
    /// May it be made larger for a printer?
    pub fn scales(&self) -> bool { self.root().and_then(|r| r.dict().map(|d| self.at(d, "ViewerPreferences"))).and_then(|v| v.dict().map(|d| self.at(d, "PrintScaling").name() != "None")).unwrap_or(true) }
}
#[cfg(test)]
#[cfg(test)]
mod tests;
