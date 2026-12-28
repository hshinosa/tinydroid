//! A decoder for AV1, main profile: 8 and 10 bits, colours of half the size or none. Written after the "AV1 Bitstream & Decoding
//! Process Specification" of the Alliance for Open Media, version 1.0.0 with errata 1. When which picture is decoded says video.rs.
mod block;
mod cdf;
mod grain;
mod head;
mod inter;
mod intra;
mod mv;
mod post;
mod tables;
mod tx;
use crate::light::Colours;
use crate::video::{Frame, Job, Px, Raw, Reader, Told};
use block::{From, In, Scans, Tile, Work};
use cdf::{Cdfs, Sym};
use head::{Bits, Grain, Head, Kind, Seq, Warp, What};
use inter::{Plane, Wedges};
use mv::Mv;
use post::Post;
use std::rc::Rc;
use tables::{TX_H, TX_W};

/// What a sample is kept in: 8 bits, or 16 for those that have 10
pub trait Sample: Copy + Default + PartialEq + 'static {
    const WIDE: bool;
    fn of(v: i32) -> Self;
    fn int(self) -> i32;
    /// Room for so many samples
    fn near(m: &mut [u16]) -> &mut [Self];
    /// Bits beyond eight, and the greatest value
    #[inline(always)] fn more(bits: u32) -> u32 { if Self::WIDE { bits - 8 } else { 0 } }
    #[inline(always)] fn top(bits: u32) -> i32 { (256 << Self::more(bits)) - 1 }
    /// Add something to samples, the same to all of them or eight or four numbers.
    #[inline(always)] fn add(d: &mut [Self], v: i32, top: i32) { for d in d { *d = Self::of((d.int() + v).clamp(0, top)); } }
    #[inline(always)] fn put(d: &mut [Self], v: &[i16; 8], top: i32) { for (d, v) in d.iter_mut().zip(v) { *d = Self::of((d.int() + *v as i32).clamp(0, top)); } }
}
impl Sample for u8 {
    const WIDE: bool = false;
    #[inline(always)] fn of(v: i32) -> u8 { v as u8 }
    #[inline(always)] fn int(self) -> i32 { self as i32 }
    // any two bytes are such a number
    #[inline(always)] fn near(m: &mut [u16]) -> &mut [u8] { let n = m.len(); unsafe { std::slice::from_raw_parts_mut(m.as_mut_ptr() as *mut u8, n) } }
}
impl Sample for u16 {
    const WIDE: bool = true;
    #[inline(always)] fn of(v: i32) -> u16 { v as u16 }
    #[inline(always)] fn int(self) -> i32 { self as i32 }
    #[inline(always)] fn near(m: &mut [u16]) -> &mut [u16] { m }
}

/// Is there AVX2? Everything else that is used every processor has for which this program is built (.cargo/config.toml).
#[cfg(target_arch = "x86_64")]
#[inline]
fn avx() -> bool { std::is_x86_feature_detected!("avx2") }

/// What later pictures need to know of one
#[derive(Clone)]
pub struct Info { pub order: u32, orders: [u32; 8], pub upw: usize, pub h: usize, cols: usize, rows: usize, pub bits: u32, pub mono: bool, intra: bool, key: bool, rgb: bool, pub seg: [[Option<i16>; 8]; 8], pub lf: ([i8; 8], [i8; 2]), pub gm: [Warp; 8], pub grain: Grain }
/// One of the eight pictures that others are made from
#[derive(Clone)]
pub struct Slot { pub i: Rc<Info>, f: Rc<Frame>, c: Option<Rc<Cdfs>>, seg: Option<Rc<Vec<u8>>>, /* motion in every 8x8 samples, and to which picture */ mv: Option<Rc<Vec<(Mv, i8)>>> }
/// The picture that is being decoded
struct Pic {
    to: Rc<Frame>, /* where it is made: that one, or one of its own if noise is laid over what is shown */ own: Rc<Frame>, /* the same memory, to write to */ f: Frame, /* or the samples, if they do not fit in there */ raw: Option<Raw>,
    d: Vec<u8>, w: Work, from: [Option<Slot>; 8], c: Box<Cdfs>, learned: Option<Box<Cdfs>>, /* where each tile lies */ tiles: Vec<(usize, usize)>, tile: Option<Tile>, at: usize,
    room: post::Room, /* what is done after the blocks, and how far that is */ stage: u8, row: usize, bad: bool,
}
#[derive(Default)]
struct State { t: Told, seq: Option<Rc<Seq>>, slots: [Option<Slot>; 8], size: (usize, usize), pic: Option<Box<Pic>>, /* tables that are made once */ fixed: Option<(Rc<Scans>, Rc<Wedges>)>, /* the brightest of the film, and of the screen on which it was made */ notes: (u16, u32) }
pub fn reader() -> Box<dyn Reader> { Box::<State>::default() }

/// One unit of the stream: its kind, layers (in time, in size), and where its contents begin and end
struct Obu { kind: u8, layer: (u32, u32), ext: bool, at: usize, end: usize }
fn obu(d: &[u8], at: usize) -> Option<Obu> {
    let h = *d.get(at)?;
    let (mut i, mut layer) = (at + 1, (0, 0));
    let ext = h & 4 != 0;
    if ext { let e = *d.get(i)? as u32; layer = (e >> 5, e >> 3 & 3); i += 1; }
    let mut n = d.len() - i.min(d.len());
    if h & 2 != 0 {
        n = 0;
        for k in 0..8 { let b = *d.get(i)? as usize; i += 1; n |= (b & 127) << 7 * k; if b < 128 { break; } }
    }
    Some(Obu { kind: h >> 3 & 15, layer, ext, at: i, end: i.saturating_add(n) })
}
/// A packet has several pictures, most often one that is seen. Each part begins with its header, or with what holds from there on.
fn pictures(d: &[u8]) -> Vec<&[u8]> {
    // what a file says about the stream: four bytes, and then units like those in a packet. No unit begins with this number.
    let d = if d.first() == Some(&0x81) { d.get(4..).unwrap_or(&[]) } else { d };
    let (mut o, mut at, mut from, mut head, mut seq) = (vec![], 0, 0, false, false);
    while let Some(u) = obu(d, at) {
        let more = matches!(u.kind, 4 | 7);
        if !more {
            // something new, or something that nobody needs
            if head || seq && !matches!(u.kind, 1 | 3 | 5 | 6) { o.push(&d[from..at]); (from, head, seq) = (at, false, false); }
            match u.kind { 1 => seq = true, 3 | 6 => head = true, 5 => {} _ => from = u.end.min(d.len()) }
        }
        if u.end >= d.len() { break; }
        at = u.end;
    }
    if (head || seq) && from < d.len() { o.push(&d[from..]); }
    o
}
fn info(h: &Head, s: &Seq) -> Info { Info { order: h.order, orders: h.orders, upw: h.upw, h: h.h, cols: h.cols, rows: h.rows, bits: s.bits, mono: s.mono, intra: h.intra, key: h.kind == Kind::Key, rgb: s.rgb, seg: h.seg.data, lf: (h.lf.refs, h.lf.modes), gm: h.gm, grain: h.grain.clone() } }

impl State {
    fn fixed(&mut self) -> (Rc<Scans>, Rc<Wedges>) { self.fixed.get_or_insert_with(|| (Rc::new(Scans::new()), Rc::new(Wedges::new()))).clone() }
    /// The header of the picture in here, if it belongs to those that are wanted, and where its tiles are
    fn head(&mut self, d: &[u8]) -> Option<Option<(What, Rc<Seq>, bool, Vec<(usize, usize)>)>> {
        let (mut at, mut found, mut tiles) = (0, None, vec![]);
        while at < d.len() {
            let u = obu(d, at)?;
            let end = u.end.min(d.len());
            at = u.end;
            let part = d.get(u.at..end)?;
            if u.kind == 5 { self.note(part); continue; }
            if u.kind == 1 { self.seq = None; self.seq = Some(Rc::new(Seq::read(part)?)); continue; }
            if !matches!(u.kind, 3 | 4 | 6) { continue; }
            let s = self.seq.clone()?;
            let idc = s.point();
            if idc != 0 && u.ext && (idc >> u.layer.0 & 1 == 0 || idc >> (u.layer.1 + 8) & 1 == 0) { continue; }
            let mut from = u.at;
            if u.kind != 4 {
                if found.is_some() { continue; }
                let w = Head::read(&s, &self.slots, u.layer, part)?;
                if let What::New(h) = &w { from += h.end; }
                // of several sizes the largest one is shown
                let best = idc >> 8 == 0 || u.layer.1 == (idc >> 8).ilog2();
                found = Some((w, s, best));
                if u.kind == 3 { continue; }
            }
            if let Some((What::New(h), ..)) = &found { groups(h, d, from, end, &mut tiles); }
        }
        Some(found.map(|(w, s, best)| (w, s, best, tiles)))
    }
    /// How bright the film is (metadata of the kinds 1 and 2)
    fn note(&mut self, d: &[u8]) {
        match (d.first(), d.get(1..)) {
            (Some(1), Some(m)) if m.len() >= 4 => self.notes.0 = u16::from_be_bytes([m[0], m[1]]),
            // (16 numbers for the colours of the screen; then its brightest with eight bits behind the point)
            (Some(2), Some(m)) if m.len() >= 24 => self.notes.1 = u32::from_be_bytes(m[16..20].try_into().unwrap()) >> 8,
            _ => {}
        }
    }
    fn frame(&self, h: &Head, s: &Seq, pts: i64) -> Frame {
        let (w, l) = (h.w.max(h.upw).next_multiple_of(64), h.h.next_multiple_of(64));
        let mut says = s.says;
        says.peak = crate::light::peak(self.notes.0, self.notes.1);
        let (says, light, full, bt709) = self.t.mean(says, h.upw, h.h);
        Frame { w, h: l, crop: [0, 0, h.upw, h.h], px: Px::new(w * l * 3 / 2), pts, full, bt709, light, says, key: h.kind == Kind::Key, poc: self.t.ids as i32, id: self.t.ids, refd: true, ..Default::default() }
    }
    /// Get ready for the blocks.
    fn start(&mut self, h: Head, s: Rc<Seq>, d: &[u8], tiles: Vec<(usize, usize)>, shown: bool, to: Rc<Frame>) -> Pic {
        let own = if h.grain.on && shown { Rc::new(Frame { w: to.w, h: to.h, crop: to.crop, px: Px::new(to.bytes()), full: to.full, bt709: to.bt709, ..Default::default() }) } else { to.clone() };
        let mut raw = if s.bits > 8 || to.light.is_some() { Some(Raw::new(s.bits, true, to.w, to.h)) } else { None };
        let planes = [0, 1, 2].map(|p| raw.as_ref().map_or_else(|| own.plane(p), |r| r.plane(p)));
        if raw.is_none() || Rc::ptr_eq(&own, &to) { own.px.open(&*own); }
        let mut f = Frame { w: to.w, h: to.h, px: own.px.lend(), ..Default::default() };
        if s.mono { let n = to.w * to.h; if let Some(r) = &mut raw { r.px[n..].fill(1 << s.bits - 1); } else { f.px[n..].fill(128); } }
        let from: [Option<Slot>; 8] = std::array::from_fn(|i| if h.intra || i == 0 { None } else { self.slots[h.refs[i - 1]].clone() });
        // what the chances were after another picture, or as every stream begins
        let first = if h.primary < 7 { from[h.primary + 1].clone() } else { None };
        let mut c = Box::<Cdfs>::default();
        match first.as_ref().and_then(|f| f.c.as_ref()) { Some(k) => (*c).clone_from(k), None => { c.modes(); c.coefs(h.q); } }
        let bad = tiles.len() + 1 != h.tcols.len().saturating_sub(1) * h.trows.len().saturating_sub(1) + 1 || from.iter().flatten().any(|f| if raw.is_some() { f.f.raw.get().is_none_or(|r| r.bits != s.bits) } else { f.f.px.is_empty() });
        let (scans, wedges) = self.fixed();
        let mut w = Work::new(Rc::new(h), s, planes, (to.w, to.h), scans, wedges);
        w.was = first.filter(|f| (f.i.cols, f.i.rows) == (w.h.cols, w.h.rows)).and_then(|f| f.seg);
        if w.h.mfmv { w.field = field(&w.h, &w.seq, &from); }
        Pic { to, own, f, raw, d: d.to_vec(), w, from, c, learned: None, tiles, tile: None, at: 0, room: Default::default(), stage: if bad { 9 } else { 0 }, row: 0, bad }
    }
    /// A picture that is there already is shown now, perhaps with noise over it.
    fn again(&mut self, k: usize, pts: i64) -> Option<()> {
        let s = self.slots[k & 7].clone()?;
        let old = &s.f;
        self.t.ids += 1;
        let id = self.t.ids;
        let new = || Frame { w: old.w, h: old.h, crop: old.crop, px: Px::new(old.bytes()), pts, full: old.full, bt709: old.bt709, light: old.light, says: old.says, key: s.i.key, poc: id as i32, id, refd: true, ..Default::default() };
        // a stream can go on from here as from any other one that needs nothing
        if s.i.key { for i in 0..8 { self.slots[i] = Some(s.clone()); } }
        if self.t.job == Job::Plan { let f = self.t.promise(new()); self.t.wait.push(f); self.t.show(0); return Some(()); }
        let to = self.t.promised(new);
        if to.bytes() != old.bytes() { return None; }
        to.px.open(&*to);
        if s.i.grain.on { grainy(&s.i, old, old.raw.get(), &to); } else {
            if old.px.len() != to.bytes() { return None; }
            to.px.lend().copy_from_slice(&old.px);
            if let Some(r) = old.raw.get() { let _ = to.raw.set(r.clone()); }
        }
        self.t.kept(&to);
        Some(())
    }
}
/// Where the tiles are
fn groups(h: &Head, d: &[u8], from: usize, end: usize, tiles: &mut Vec<(usize, usize)>) -> Option<()> {
    let n = (h.tcols.len() - 1) * (h.trows.len() - 1);
    let b = &mut Bits::new(d.get(from..end)?);
    let (mut first, mut last) = (0, n - 1);
    if n > 1 && b.bit() { first = b.num(h.tbits) as usize; last = b.num(h.tbits) as usize; }
    if first != tiles.len() || last < first || last >= n { return None; }
    let mut at = from + b.at.div_ceil(8);
    for i in first..=last {
        let size = if i == last { end.checked_sub(at)? } else { at += h.tsize; d.get(at - h.tsize..at)?.iter().rev().fold(0, |a, b| a << 8 | *b as usize) + 1 };
        if at + size > end { return None; }
        tiles.push((at, at + size));
        at += size;
    }
    Some(())
}
/// Follow the motion in other pictures to this one: what goes through each 8x8 samples, and over how many pictures?
fn field(h: &Head, s: &Seq, from: &[Option<Slot>; 8]) -> Vec<(Mv, i8)> {
    let (w, l) = (h.cols >> 1, h.rows >> 1);
    let mut o = vec![([0; 2], 0i8); w * l];
    let mut follow = |k: usize, sign: i32| -> bool {
        let r = match &from[k] { Some(r) => r, None => return false };
        let mv = match &r.mv { Some(m) if !r.i.intra && (r.i.cols, r.i.rows) == (h.cols, h.rows) => m, _ => return false };
        let to = s.far(h.orders[k], h.order);
        if to.abs() > 31 { return true; }
        for y in 0..l { for x in 0..w {
            let (v, to_ref) = mv[y * w + x];
            if to_ref <= 0 { continue; }
            let over = s.far(h.orders[k], r.i.orders[to_ref as usize & 7]);
            if over <= 0 || over > 31 { continue; }
            let p = head::project(v, to * sign, over);
            let go = |at: usize, v: i16, all: usize, far: i32| { let n = (v.unsigned_abs() >> 6) as i32; let (base, at) = ((at as i32) & !7, at as i32 + sign * if v < 0 { -n } else { n }); if at < 0 || at >= all as i32 || at < base - far || at >= base + 8 + far { None } else { Some(at as usize) } };
            if let (Some(y), Some(x)) = (go(y, p[0], l, 0), go(x, p[1], w, 8)) { o[y * w + x] = (v, over as i8); }
        } }
        true
    };
    let last = from[1].as_ref().map_or(0, |r| r.i.orders[7]);
    if last != h.orders[4] { follow(1, -1); }
    let mut left = 1;
    if s.far(h.orders[5], h.order) > 0 && follow(5, 1) { left -= 1; }
    if s.far(h.orders[6], h.order) > 0 && follow(6, 1) { left -= 1; }
    if left >= 0 && s.far(h.orders[7], h.order) > 0 && follow(7, 1) { left -= 1; }
    if left >= 0 { follow(2, -1); }
    o
}
/// Show a picture with the noise that belongs to it.
fn grainy(i: &Info, f: &Frame, raw: Option<&Rc<Raw>>, to: &Frame) {
    let [_, _, w, h] = f.crop;
    if let Some(r) = raw {
        let mut n = Raw::new(r.bits, true, r.w, r.h);
        let planes = [0, 1, 2].map(|p| r.plane(p));
        n.px.copy_from_slice(&r.px);
        grain::grain(&i.grain, &r.px[..], &mut n.px[..], planes, w, h, i.bits, i.mono, i.rgb);
        to.made(Rc::new(n));
    } else if f.px.len() == to.bytes() {
        let mut d = to.px.lend();
        d.copy_from_slice(&f.px);
        grain::grain(&i.grain, &f.px[..], &mut d[..], [0, 1, 2].map(|p| f.plane(p)), w, h, i.bits, i.mono, i.rgb);
    }
}
/// The planes of the other pictures. `at`: where they lie
fn from<'a, S: Sample>(slots: &'a [Option<Slot>; 8], h: &Head, at: impl Fn(&'a Frame, usize) -> Option<(&'a [S], (usize, usize))>) -> [Option<From<'a, S>>; 8] {
    std::array::from_fn(|i| {
        let r = slots[i].as_ref()?;
        let one = |p: usize| { let (px, (o, st)) = at(&r.f, p)?; let s = (p > 0) as usize; Some(Plane { px, o, st, w: (r.i.upw + s >> s) as i32, h: (r.i.h + s >> s) as i32 }) };
        Some(From { planes: [one(0)?, one(1)?, one(2)?], scale: ((((r.i.upw << 14) + h.w / 2) / h.w) as i64, (((r.i.h << 14) + h.h / 2) / h.h) as i64) })
    })
}
impl Pic {
    /// Some more of the work, about `n` blocks of 16x16. True if nothing is left.
    fn step(&mut self, n: &mut usize) -> bool {
        while self.stage < 9 {
            if *n == 0 { return false; }
            if self.stage == 0 { *n = n.saturating_sub(if self.w.seq.big { 64 } else { 16 }); if self.square().is_none() { self.bad = true; self.stage = 9; } continue; }
            *n = n.saturating_sub(self.w.h.cols / 4);
            let w = &self.w;
            let post = Post { h: &w.h, bits: w.seq.bits, mono: w.seq.mono, planes: w.planes, grid: &w.grid, mi: &w.mi, tx: [&w.tx[0], &w.tx[1]], cdef: &w.cdef, units: &w.units };
            let end = if let Some(r) = &mut self.raw { after(&post, &mut r.px[..], self.stage, self.row, &mut self.room) } else { after(&post, &mut self.f.px[..], self.stage, self.row, &mut self.room) };
            self.row += 1;
            if end { self.stage += 1; self.row = 0; if self.stage > 4 { self.stage = 9; } }
        }
        true
    }
    /// One square of a tile
    fn square(&mut self) -> Option<()> {
        let h = self.w.h.clone();
        let across = h.tcols.len() - 1;
        if self.tile.is_none() {
            let (at, end) = *self.tiles.get(self.at)?;
            let (r, c) = (self.at / across, self.at % across);
            let t = Tile::new(Sym::new(&self.d, at, end, h.still), self.c.clone(), (h.trows[r], h.trows[r + 1]), (h.tcols[c], h.tcols[c + 1]), h.q);
            self.w.begin(&t);
            self.tile = Some(t);
        }
        let t = self.tile.as_mut()?;
        if let Some(r) = &mut self.raw { self.w.square(&In { d: &self.d, from: from(&self.from, &h, |f, p| { let r = f.raw.get()?; Some((&r.px, r.plane(p))) }) }, &mut r.px[..], t)?; }
        else { self.w.square(&In { d: &self.d, from: from(&self.from, &h, |f, p| Some((&f.px, f.plane(p)))) }, &mut self.f.px[..], t)?; }
        if t.at.0 < t.rows.1 { return Some(()); }
        if h.learn && self.at == h.tlearn { self.learned = self.tile.take().map(|t| t.c); }
        self.tile = None;
        self.at += 1;
        if self.at == self.tiles.len() { self.stage = 1; }
        Some(())
    }
}
/// The filters: edges, ringing, a wider picture, units that are restored. True if this one is done.
fn after<S: Sample>(p: &Post, px: &mut [S], stage: u8, row: usize, m: &mut post::Room) -> bool {
    match stage {
        1 => { p.edges(px, row * 16); if (row + 1) * 16 < p.h.rows { return false; } p.save(px, m); }
        2 => { p.cdef(px, row * 2, m); return (row + 1) * 2 >= p.h.rows; }
        3 => p.superres(px),
        _ => { p.restore(px, row, m); return (row + 1) * 64 - 8 >= p.h.h; }
    }
    true
}
impl Reader for State {
    fn told(&mut self) -> &mut Told { &mut self.t }
    fn heard(&self) -> &Told { &self.t }
    fn fresh(&self, same: bool) -> Box<dyn Reader> { Box::new(State { seq: if same { self.seq.clone() } else { None }, notes: if same { self.notes } else { (0, 0) }, ..Default::default() }) }
    fn split<'a>(&self, d: &'a [u8]) -> Option<Vec<&'a [u8]>> { Some(pictures(d)) }
    fn nal(&mut self, d: &[u8], pts: i64) -> Option<()> {
        self.pic = None;
        let (h, s, best, tiles) = match self.head(d)? { Some((What::Again(k), ..)) => return self.again(k, pts), Some((What::New(h), s, best, tiles)) => (*h, s, best, tiles), None => return Some(()) };
        self.t.ids += 1;
        let f = self.frame(&h, &s, pts);
        let shown = h.shown && best;
        if self.t.job == Job::Plan {
            let f = self.t.promise(f);
            if shown { self.t.wait.push(f.clone()); self.t.show(0); }
            let i = Rc::new(info(&h, &s));
            for k in 0..8 { if h.refresh >> k & 1 != 0 { self.slots[k] = Some(Slot { i: i.clone(), f: f.clone(), c: None, seg: None, mv: None }); } }
            self.size = (h.upw, h.h);
            return Some(());
        }
        let (n, crop) = (f.bytes(), f.crop);
        let to = self.t.promised(|| f);
        if to.bytes() != n || to.crop != crop { return None; }
        let p = self.start(h, s, d, tiles, shown, to);
        let bad = p.bad;
        self.pic = Some(Box::new(p));
        if bad { None } else { Some(()) }
    }
    fn first(&self, _: &[u8]) -> bool { true }
    fn step(&mut self, n: &mut usize) -> bool {
        let p = match &mut self.pic { Some(p) => p, None => return true };
        let was = p.bad;
        let done = p.step(n);
        if p.bad && !was { self.t.bad += 1; }
        done
    }
    fn now(&self) -> Option<&Rc<Frame>> { self.pic.as_ref().map(|p| &p.to) }
    fn finish(&mut self) {
        let p = match self.pic.take() { Some(p) => p, None => return };
        let (mut w, h) = (p.w, &*p.to);
        let head = w.h.clone();
        let i = Rc::new(info(&head, &w.seq));
        if !Rc::ptr_eq(&p.own, &p.to) {
            let raw = p.raw.map(Rc::new);
            h.px.open(h);
            grainy(&i, &p.own, raw.as_ref(), h);
            if let Some(r) = raw { let _ = p.own.raw.set(r); }
        } else if let Some(r) = p.raw { h.made(Rc::new(r)); }
        if head.refresh != 0 {
            let seg = if head.seg.on && !head.seg.map { w.was.take() } else if head.seg.on { Some(Rc::new(std::mem::take(&mut w.seg))) } else { None };
            let mut c = p.learned.unwrap_or(p.c);
            c.fresh();
            let mv = if head.intra { None } else { Some(Rc::new(motion(&w))) };
            let s = Slot { i, f: p.own, c: Some(Rc::new(*c)), seg, mv };
            for k in 0..8 { if head.refresh >> k & 1 != 0 { self.slots[k] = Some(s.clone()); } }
        }
        self.size = (head.upw, head.h);
        self.t.kept(&p.to);
    }
    fn says(&self) -> Colours { self.seq.as_ref().map_or(Colours::default(), |s| s.says) }
    fn size(&self) -> Option<(usize, usize, [usize; 4])> { let (w, h) = self.size; if w == 0 { None } else { Some((w.next_multiple_of(64), h.next_multiple_of(64), [0, 0, w, h])) } }
}
/// The motion in every 8x8 samples, if it leads to an earlier picture
fn motion(w: &Work) -> Vec<(Mv, i8)> {
    let h = &w.h;
    let early: [bool; 8] = std::array::from_fn(|r| r > 0 && w.seq.far(h.orders[r], h.order) < 0);
    let mut o = Vec::with_capacity(h.cols * h.rows / 4);
    for r in (1..h.rows).step_by(2) { for c in (1..h.cols).step_by(2) {
        let m = w.at(r, c);
        let k = (0..2).rev().find(|k| m.refs[*k] > 0 && early[m.refs[*k] as usize & 7] && m.mv[*k].iter().all(|v| v.unsigned_abs() <= 4095));
        o.push(k.map_or(([0; 2], 0), |k| (m.mv[k], m.refs[k])));
    } }
    o
}

#[cfg(test)]
mod tests {
    use crate::video::{Decoder, Shot};
    fn hex(s: &str) -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect() }
    fn all(l: &[Vec<u8>], mut each: impl FnMut(usize, &Shot)) -> u32 {
        let mut d = Decoder::av1();
        for (i, p) in l.iter().enumerate() { d.push(p, i as i64); }
        d.drain();
        while !d.work(100) {}
        let mut n = 0;
        while let Some(f) = d.frame() { f.look(); each(n, &f); n += 1; }
        d.bad()
    }
    fn sum(v: impl Iterator<Item = u32>) -> u32 { v.fold(0u32, |a, v| a.wrapping_mul(31).wrapping_add(v)) }
    // four pictures of 18x10 from libaom each time, and what libdav1d makes of them
    fn eight() -> Vec<Vec<u8>> {
        [
            concat!("12000a0a000000021c64fff9804032ab011000a60000024acc02fdce77638115e754bcbbf1ad6ac051cffff2c6aa65ff9e4b56ae71d6b87dc48543c9191b5c399bdc3d3fdff143a54fa9c4baf5d79ed81584fb04e68d7c2f9e6d129c4e0235a7c8dff9fc",
                "c70e4f29db53a141fa05e2ea0164638ce7207bd221e51edaba90f9397c68cc417810e1ca423023fc388987ccaf7704c218dbacf0b7d20a79709efdec7b0bd12f209c7582fb5c109ecb86388aa6da191be776917d4d485b80"),
            "120032163003c080000046aa00000245c8008000bc9f309924a0",
            "1200321e3005c104000006b08000024282008000fe01c6630f6e451c29b6bb360d80",
            "1200321230060204040006bc0000024000008000b290",
        ].map(hex).to_vec()
    }
    #[test]
    fn a_small_stream() {
        let mut seen = 0;
        let bad = all(&eight(), |i, f| {
            assert_eq!((f.crop, f.pts), ([0, 0, 18, 10], i as i64));
            let got = sum((0..3).flat_map(|p| { let k = (p > 0) as usize; let (at, st) = f.plane(p); (0..10 >> k).flat_map(move |y| f.px[at + y * st..][..18 >> k].iter().map(|b| *b as u32)) }));
            assert_eq!(got, [0xcf909841, 0x780aaf5a, 0x48ff80db, 0x48ff80db][i], "picture {i}");
            seen += 1;
        });
        assert_eq!((seen, bad), (4, 0));
    }
    /// 10 bits, and noise that is laid over the pictures
    #[test]
    fn more_bits_and_grain() {
        let l = [
            concat!("12000a0a000000021c64fff9c0c032fb011000bd8000024df702d857900607fe0080203fe0080203fe03e12060e0205f621f61da6059e01da19bdf2d69215edbe230a11e60a1231d215e21a21b5c24dd9fa455ae9f9ce2639730e0211e60a1231d215e21",
                "a21b5c24dd9fa455ae9f9ce2639730e016030201018100c0f04de573141e91cd91233a378ca4885749177ebff8de55ab7c4f167a45d7ae6f0e7687abb58ef72db2e8a15acf3ddf6159fa21edae12da21c4b50f790b3fcbf86c672df7dd716991403873a8",
                "4e410c11810778e16d1b6bdb4f930f8acfc95f8efde5354fe037c9631d15e73e9c44eada1883adf5d1bbdab9611e0e6792bff169e547a2d0b5f27a91f33f371c42f04a50"),
            concat!("120032733003c080000006c5800002800000806f79240181ff8020080ff8020080ff80f84818380817d887d876981678076866f7cb5a4857b6f88c2847982848c74857886886d7093767e9156ba7e73898e5cc380847982848c74857886886d7093767e9",
                "156ba7e73898e5cc380580c08040604030b030"),
            concat!("120032733005c104000006c48000028000008072c6640181ff8020080ff8020080ff80f84818380817d887d876981678076866f7cb5a4857b6f88c2847982848c74857886886d7093767e9156ba7e73898e5cc380847982848c74857886886d7093767e9",
                "156ba7e73898e5cc380580c08040604030b4b0"),
            concat!("1200327330060204040006d0000002800000807613a40181ff8020080ff8020080ff80f84818380817d887d876981678076866f7cb5a4857b6f88c2847982848c74857886886d7093767e9156ba7e73898e5cc380847982848c74857886886d7093767e9",
                "156ba7e73898e5cc380580c08040604030a7c0"),
        ].map(hex);
        let mut seen = 0;
        let bad = all(&l, |i, f| {
            let r = f.raw.get().expect("all the bits");
            let got = sum((0..3).flat_map(|p| { let k = (p > 0) as usize; let (at, st) = r.plane(p); (0..10 >> k).flat_map(move |y| r.px[at + y * st..][..18 >> k].iter().map(|b| *b as u32)) }));
            assert_eq!(got, [0x6252ee84, 0x2db64ad9, 0xaba0268f, 0x60b85973][i], "picture {i}");
            assert_eq!(f.px[0] as u16, (r.px[0] + 2 >> 2).min(255));
            seen += 1;
        });
        assert_eq!((seen, bad), (4, 0));
    }
    /// Whatever is in a packet, there is a picture for every promise.
    #[test]
    fn damaged() {
        let good = eight();
        let mut x = 1u32;
        let mut any = |n: usize| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x as usize % n };
        for _ in 0..1000 {
            let mut l = good.clone();
            let p = &mut l[any(4)];
            let at = any(p.len());
            if any(5) == 0 { p.truncate(at); } else { p[at] ^= 1 << any(8); }
            all(&l, |_, f| assert_eq!(f.px.len(), f.bytes()));
        }
        assert_eq!(crate::video::alive().0, 0);
    }
    /// What a file says about the stream comes before the first packet.
    #[test]
    fn from_a_file() {
        let mut l = eight();
        l.insert(0, [&[0x81, 0, 12, 0][..], &l[0][2..14]].concat());
        l[1].drain(2..14);
        let mut seen = 0;
        assert_eq!(all(&l, |_, _| seen += 1), 0);
        assert_eq!(seen, 4);
    }
}
