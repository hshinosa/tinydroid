//! A decoder for VP9: 8, 10 and 12 bits, chroma halved both ways or in full size. Written after the "VP9 Bitstream &
//! Decoding Process Specification" of Google, version 0.7. When which picture is decoded says video.rs.
mod block;
mod edges;
mod entropy;
mod pixels;
mod tables;
use crate::light::Colours;
use crate::video::{Frame, Job, Px, Raw, Reader, Told};
use block::{Tile, Work};
use entropy::{Bool, Probs};
use pixels::{Plane, Sample};
use std::rc::Rc;

/// Width and height of a block in 8x8 samples: 4x4, 4x8, 8x4, 8x8, 8x16 ... 64x64
pub const W8: [u8; 13] = [1, 1, 1, 1, 1, 2, 2, 2, 4, 4, 4, 8, 8];
pub const H8: [u8; 13] = [1, 1, 1, 1, 2, 1, 2, 4, 2, 4, 8, 4, 8];
/// The transform of the colours: that of the brightness, if it fits in half the block
pub fn uv_tx(size: u8, tx: u8) -> u8 { if size < 3 { return 0; } tx.min(match W8[size as usize].min(H8[size as usize]) { 1 => 0, 2 => 1, 4 => 2, _ => 3 }) }

/// Parts of the picture with their own strength, reference and so on
#[derive(Clone, Default)]
pub struct Segs { pub on: bool, pub map: bool, /* from the last picture, if a bit says so */ pub guess: bool, pub tree: [u8; 7], pub pred: [u8; 3], abs: bool, /* strength, filter, reference, nothing added */ pub data: [[Option<i16>; 4]; 8] }
#[derive(Clone, Default)]
pub struct Head {
    pub intra: bool, key: bool, shown: bool, alone: bool, w: usize, h: usize,
    refresh: u8, refs: [usize; 3], pub bias: [bool; 4], pub hp: bool, /* 4: every block says it */ pub filter: u8,
    keep: bool, learn: bool, ctx: usize, level: u8, sharp: u8, q: [i32; 4], pub lossless: bool, pub seg: Segs, cols: u32, rows: u32,
    /// where the second header is, and its size
    at: usize, more: usize,
}
struct Bits<'a> { d: &'a [u8], at: usize }
impl Bits<'_> {
    fn bit(&mut self) -> bool { let v = self.d.get(self.at >> 3).map_or(0, |b| b >> (7 - (self.at & 7)) & 1); self.at += 1; v != 0 }
    fn num(&mut self, n: usize) -> i32 { (0..n).fold(0, |a, _| a << 1 | self.bit() as i32) }
    fn sign(&mut self, n: usize) -> i32 { let v = self.num(n); if self.bit() { -v } else { v } }
    fn may(&mut self, n: usize) -> i32 { if self.bit() { self.sign(n) } else { 0 } }
}
/// The picture that is being decoded
struct Pic {
    to: Rc<Frame>, /* the same memory, to write to */ f: Frame, /* or the samples, if they do not fit in there */ raw: Option<Raw>, d: Vec<u8>, w: Work, from: [Option<Rc<Frame>>; 3],
    tiles: Vec<Tile>, /* the lines in 8x8 where the tiles begin */ lines: Vec<usize>, levels: [[[u8; 2]; 4]; 8],
    row: usize, tile: usize, col: usize, bad: bool,
}
#[derive(Default)]
struct State {
    t: Told, slots: [Option<Rc<Frame>>; 8], ctx: Option<Box<[Probs; 4]>>,
    /// these stay from picture to picture
    segs: Segs, deltas: ([i32; 4], [i32; 2]), says: Colours, /* 0: 8 */ bits: u32, /* the colours have the size of the brightness */ whole: bool,
    /// of the last picture: its size, if it was shown, a key, its motion and segments
    size: (usize, usize), shown: bool, key: bool, motion: Vec<block::Motion>, map: Vec<u8>,
    pic: Option<Box<Pic>>,
}
pub fn reader() -> Box<dyn Reader> { Box::<State>::default() }
/// Several pictures can come in one packet; an index at the end says how long each one is.
fn pictures(d: &[u8]) -> Vec<&[u8]> {
    let l = match d.last() { Some(l) => *l, None => return vec![] };
    let (n, k) = ((l & 7) as usize + 1, (l >> 3 & 3) as usize + 1);
    let size = 2 + n * k;
    if l & 0xe0 != 0xc0 || d.len() < size || d[d.len() - size] != l { return vec![d]; }
    let (mut o, mut at) = (vec![], 0);
    for i in d[d.len() - size + 1..d.len() - 1].chunks_exact(k) {
        let n = i.iter().rev().fold(0, |a, b| a << 8 | *b as usize);
        if n > d.len() - size - at { break; }
        if n > 0 { o.push(&d[at..at + n]); }
        at += n;
    }
    o
}

impl State {
    /// The first header. Err: show this picture once more.
    fn head(&mut self, d: &[u8]) -> Option<Result<Head, usize>> {
        let b = &mut Bits { d, at: 0 };
        // the marker, then the profile: 1 has the colours in full size, 2 has more bits, 3 has both
        if b.num(2) != 2 { return None; }
        let profile = b.num(1) | b.num(1) << 1;
        if profile == 3 && b.bit() { return None; }
        if b.bit() { return Some(Err(b.num(3) as usize)); }
        let mut h = Head { key: !b.bit(), shown: b.bit(), alone: b.bit(), ..Default::default() };
        let mut reset = 0;
        if h.key {
            if b.num(24) != 0x498342 { return None; }
            self.colours(b, profile)?;
            (h.w, h.h) = size(b);
            h.refresh = 255;
        } else {
            h.intra = !h.shown && b.bit();
            if !h.alone { reset = b.num(2); }
            if h.intra {
                if b.num(24) != 0x498342 { return None; }
                if profile > 0 { self.colours(b, profile)?; } else { (self.bits, self.whole) = (8, false); }
                h.refresh = b.num(8) as u8;
                (h.w, h.h) = size(b);
            } else {
                h.refresh = b.num(8) as u8;
                for i in 0..3 { h.refs[i] = b.num(3) as usize; h.bias[i + 1] = b.bit(); }
                // the size may be that of one of them
                for i in 0..3 { if b.bit() { let [_, _, w, l] = self.slots[h.refs[i]].as_ref()?.crop; (h.w, h.h) = (w, l); break; } }
                if h.w == 0 { (h.w, h.h) = size(b); }
            }
        }
        // the size at which it wants to be shown: whoever shows it knows better
        if b.bit() { b.num(32); }
        if h.w * h.h > 1 << 26 { return None; }
        for r in &h.refs[..if h.key || h.intra { 0 } else { 3 }] { let [_, _, w, l] = self.slots[*r].as_ref()?.crop; if 2 * h.w < w || 2 * h.h < l || h.w > 16 * w || h.h > 16 * l { return None; } }
        if !h.key && !h.intra { h.hp = b.bit(); h.filter = if b.bit() { 4 } else { [1, 0, 2, 3][b.num(2) as usize] }; }
        h.intra |= h.key;
        if !h.alone { h.keep = b.bit(); h.learn = !b.bit(); }
        h.ctx = b.num(2) as usize;
        if h.intra || h.alone {
            (self.segs, self.deltas, self.map) = (Segs::default(), ([1, 0, -1, -1], [0; 2]), vec![]);
            let all = h.key || h.alone || reset == 3;
            match &mut self.ctx { Some(c) => if all { c.fill(Probs::default()); } else if reset == 2 { c[h.ctx] = Probs::default(); }, c => *c = Some(Box::new(std::array::from_fn(|_| Probs::default()))) }
            h.ctx = 0;
        }
        (h.level, h.sharp) = (b.num(6) as u8, b.num(3) as u8);
        let on = b.bit();
        if on && b.bit() { for d in self.deltas.0.iter_mut().chain(&mut self.deltas.1) { if b.bit() { *d = b.sign(6); } } }
        h.q = [b.num(8), b.may(4), b.may(4), b.may(4)];
        h.lossless = h.q == [0; 4];
        let s = &mut self.segs;
        (s.on, s.map, s.guess) = (b.bit(), false, false);
        if s.on {
            s.map = b.bit();
            if s.map {
                for p in &mut s.tree { *p = if b.bit() { b.num(8) as u8 } else { 255 }; }
                s.guess = b.bit();
                for p in &mut s.pred { *p = if s.guess && b.bit() { b.num(8) as u8 } else { 255 }; }
            }
            if b.bit() {
                s.abs = b.bit();
                for f in &mut s.data { for (k, n) in [8, 6, 2, 0].into_iter().enumerate() { f[k] = if b.bit() { let v = b.num(n); Some(if k < 2 && b.bit() { -v } else { v } as i16) } else { None }; } }
            }
        }
        h.seg = s.clone();
        let n = h.w.div_ceil(64);
        while (64 << h.cols) < n { h.cols += 1; }
        while n >> h.cols + 1 >= 4 && b.bit() { h.cols += 1; }
        if b.bit() { h.rows = 1 + b.bit() as u32; }
        h.more = b.num(16) as usize;
        h.at = b.at.div_ceil(8);
        // without delta bits all of them count for nothing
        if !on { h.sharp |= 8; }
        if h.more == 0 { None } else { Some(Ok(h)) }
    }
    /// How many bits a sample has, what the colours mean and how large they are
    fn colours(&mut self, b: &mut Bits, profile: i32) -> Option<()> {
        self.bits = if profile < 2 { 8 } else if b.bit() { 12 } else { 10 };
        let c = b.num(3);
        // red, green and blue: nobody shows that
        if c == 7 { return None; }
        // (5 is BT.2020; its transfer is only known from the file)
        let k = [2, 6, 1, 6, 7, 9, 2, 2][c as usize & 7];
        self.says = Colours { primaries: k, matrix: k, full: Some(b.bit()), ..Default::default() };
        self.whole = profile & 1 != 0;
        // halved in one direction only: hardly anybody has that; the last bit has no meaning
        if self.whole && b.num(3) != 0 { return None; }
        Some(())
    }
    fn frame(&self, h: &Head, pts: i64) -> Frame {
        let (w, l) = (h.w.next_multiple_of(64), h.h.next_multiple_of(64));
        let (says, light, full, bt709) = self.t.mean(self.says, h.w, h.h);
        Frame { w, h: l, crop: [0, 0, h.w, h.h], px: Px::new(w * l * 3 / 2), pts, full, bt709, light, says, key: h.key, poc: self.t.ids as i32, id: self.t.ids, refd: true, ..Default::default() }
    }
    /// Get ready for the blocks.
    fn start(&mut self, h: Head, d: &[u8], to: Rc<Frame>) -> Pic {
        let (cols, rows) = (h.w.div_ceil(8), h.h.div_ceil(8));
        if self.size != (h.w, h.h) { self.map = vec![]; }
        let was = if self.size == (h.w, h.h) && self.shown && !h.alone && !h.intra { std::mem::take(&mut self.motion) } else { vec![] };
        let from = if h.intra { [None, None, None] } else { h.refs.map(|r| self.slots[r].clone()) };
        let raw = if self.bits > 8 || self.whole || to.light.is_some() { Some(Raw::new(self.bits.max(8), !self.whole, to.w, to.h)) } else { None };
        let planes = [0, 1, 2].map(|p| raw.as_ref().map_or_else(|| to.plane(p), |r| r.plane(p)));
        let k = match self.bits { 12 => 2, 10 => 1, _ => 0 };
        to.px.open(&*to);
        let f = Frame { w: to.w, h: to.h, px: to.px.lend(), ..Default::default() };
        let mut w = Work { bits: self.bits.max(8), half: !self.whole, cols, rows, planes, was, p: self.ctx.as_ref().map_or_else(Probs::default, |c| c[h.ctx].clone()), segs: std::mem::take(&mut self.map), ..Default::default() };
        let mut levels = [[[0; 2]; 4]; 8];
        for s in 0..8 {
            let of = |k: usize| if h.seg.on { h.seg.data[s][k] } else { None }.map(|v| v as i32);
            let q = of(0).map_or(h.q[0], |v| if h.seg.abs { v } else { (h.q[0] + v).clamp(0, 255) });
            let at = |d: i32| (q + d).clamp(0, 255) as usize;
            w.quant[s] = [[tables::DC[k][at(h.q[1])] as i32, tables::AC[k][at(0)] as i32], [tables::DC[k][at(h.q[2])] as i32, tables::AC[k][at(h.q[3])] as i32]];
            let l = of(1).map_or(h.level as i32, |v| (if h.seg.abs { v } else { h.level as i32 + v }).clamp(0, 63));
            for r in 0..4 { for m in 0..2 {
                let k = h.level >> 5;
                let d = if h.sharp & 8 != 0 { 0 } else { (self.deltas.0[r] << k) + if r > 0 { self.deltas.1[m] << k } else { 0 } };
                levels[s][r][m] = (l + d).clamp(0, 63) as u8;
            } }
        }
        let end = h.at + h.more;
        // what they are made from has to have the same kind of samples
        let same = from.iter().flatten().all(|f| match (&raw, f.raw.get()) { (None, None) => true, (Some(a), Some(b)) => (a.bits, a.half) == (b.bits, b.half), _ => false });
        let mut bad = true;
        let (mut tiles, mut lines) = (vec![], vec![]);
        if let Some(k) = d.get(h.at..end).filter(|_| same).and_then(|d| entropy::packed(d, &mut w.p, h.lossless, h.intra, h.filter == 4, h.hp, h.bias)) {
            w.k = k;
            let of = |i: usize, n: usize, k: u32| ((i * n.div_ceil(8) >> k) * 8).min(n);
            let mut at = end;
            lines = (0..=1 << h.rows).map(|i| of(i, rows, h.rows)).collect();
            let n = 1 << h.cols + h.rows;
            for i in 0..n {
                let size = if i + 1 == n { d.len().saturating_sub(at) } else { at += 4; d.get(at - 4..at).map_or(0, |b| u32::from_be_bytes(b.try_into().unwrap()) as usize) };
                let c = i & (1 << h.cols) - 1;
                // small pictures can have tiles with nothing in them
                let b = Bool::new(d, at, at.saturating_add(size).min(d.len()));
                if b.is_none() { break; }
                tiles.push(Tile { b: b.unwrap(), from: of(c, cols, h.cols), to: of(c + 1, cols, h.cols), ..Default::default() });
                at = at.saturating_add(size);
            }
            bad = tiles.len() < n;
        }
        w.h = h;
        w.start(&mut tiles);
        Pic { to, f, raw, d: d.to_vec(), w, from, tiles, lines, levels, row: if bad { rows } else { 0 }, tile: 0, col: 0, bad }
    }
}
fn size(b: &mut Bits) -> (usize, usize) { let w = b.num(16) as usize + 1; (w, b.num(16) as usize + 1) }

/// The planes of the other pictures. `at`: where they lie
fn from<'a, S: Sample>(from: &'a [Option<Rc<Frame>>; 3], h: &Head, half: bool, at: impl Fn(&'a Frame, usize) -> Option<(&'a [S], (usize, usize))>) -> [Option<block::From<'a, S>>; 4] {
    std::array::from_fn(|i| {
        let f = from.get(i.wrapping_sub(1))?.as_ref()?;
        let [_, _, rw, rh] = f.crop;
        let one = |p: usize| { let (px, (o, st)) = at(f, p)?; let s = (p > 0 && half) as usize; Some(Plane { px, o, st, w: (rw + s >> s) as i32, h: (rh + s >> s) as i32 }) };
        Some(block::From { planes: [one(0)?, one(1)?, one(2)?], scale: (((rw << 14) / h.w) as i64, ((rh << 14) / h.h) as i64) })
    })
}
impl Pic {
    fn edges(&mut self, row: usize) {
        let h = &self.w.h;
        if h.level == 0 { return; }
        let e = edges::Edges { cols: self.w.cols, rows: self.w.rows, levels: &self.levels, sharp: h.sharp & 7, mi: &self.w.mi, planes: self.w.planes, bits: self.w.bits, half: self.w.half };
        for c in (0..self.w.cols).step_by(8) { if let Some(r) = &mut self.raw { e.square(&mut r.px[..], row, c); } else { e.square(&mut self.f.px[..], row, c); } }
    }
    /// One square of 64x64, or the end of a line. None if it is damaged.
    fn square(&mut self) -> Option<()> {
        // empty ones between two that begin at the same line
        let k = self.lines[1..].iter().position(|l| self.row < *l).unwrap_or(0);
        let across = 1 << self.w.h.cols;
        let t = &mut self.tiles[k * across + self.tile];
        if self.col < t.to {
            if let Some(r) = &mut self.raw {
                let half = r.half;
                let from = from(&self.from, &self.w.h, half, |f, p| { let r = f.raw.get()?; Some((&r.px, r.plane(p))) });
                self.w.square(&self.d, &mut r.px[..], &from, t, self.row, self.col)?;
            } else {
                let from = from(&self.from, &self.w.h, true, |f, p| Some((&f.px, f.plane(p))));
                self.w.square(&self.d, &mut self.f.px[..], &from, t, self.row, self.col)?;
            }
            self.col += 8;
        }
        if self.col < t.to { return Some(()); }
        t.line();
        self.tile += 1;
        if self.tile == across {
            (self.tile, self.col) = (0, 0);
            // the blocks below were guessed from samples that the filter had not touched
            if self.row > 0 { self.edges(self.row - 8); }
            self.row += 8;
            if self.row >= self.w.rows { self.edges(self.row - 8); }
        }
        Some(())
    }
}
impl Reader for State {
    fn told(&mut self) -> &mut Told { &mut self.t }
    fn heard(&self) -> &Told { &self.t }
    // every picture that starts a stream brings all there is to know
    fn fresh(&self, _: bool) -> Box<dyn Reader> { reader() }
    fn split<'a>(&self, d: &'a [u8]) -> Option<Vec<&'a [u8]>> { Some(pictures(d)) }
    fn nal(&mut self, d: &[u8], pts: i64) -> Option<()> {
        self.pic = None;
        let plan = self.t.job == Job::Plan;
        let h = match self.head(d)? {
            Ok(h) => h,
            Err(k) => {
                // it has a time of its own, so it is another picture
                let old = self.slots[k].clone()?;
                self.t.ids += 1;
                let id = self.t.ids;
                let new = || Frame { w: old.w, h: old.h, crop: old.crop, px: Px::new(old.bytes()), pts, full: old.full, bt709: old.bt709, poc: id as i32, id, refd: true, ..Default::default() };
                if plan { let f = self.t.promise(new()); self.t.wait.push(f); self.t.show(0); return Some(()); }
                let to = self.t.promised(new);
                if to.bytes() != old.bytes() { return None; }
                to.px.open(&*to);
                to.px.lend().copy_from_slice(&old.px);
                if let Some(r) = old.raw.get() { let _ = to.raw.set(r.clone()); }
                self.t.kept(&to);
                return Some(());
            }
        };
        self.t.ids += 1;
        let f = self.frame(&h, pts);
        if plan {
            let f = self.t.promise(f);
            if h.shown { self.t.wait.push(f.clone()); self.t.show(0); }
            for i in 0..8 { if h.refresh >> i & 1 != 0 { self.slots[i] = Some(f.clone()); } }
            self.size = (h.w, h.h);
            return Some(());
        }
        let (n, crop) = (f.bytes(), f.crop);
        let to = self.t.promised(|| f);
        if to.bytes() != n || to.crop != crop { return None; }
        let p = self.start(h, d, to);
        let bad = p.bad;
        self.pic = Some(Box::new(p));
        if bad { None } else { Some(()) }
    }
    fn first(&self, _: &[u8]) -> bool { true }
    fn step(&mut self, n: &mut usize) -> bool {
        let p = match &mut self.pic { Some(p) => p, None => return true };
        while p.row < p.w.rows {
            if *n == 0 { return false; }
            *n = n.saturating_sub(16);
            if p.square().is_none() { p.bad = true; p.row = p.w.rows; self.t.bad += 1; }
        }
        true
    }
    fn now(&self) -> Option<&Rc<Frame>> { self.pic.as_ref().map(|p| &p.to) }
    fn finish(&mut self) {
        let p = match self.pic.take() { Some(p) => p, None => return };
        let (h, w) = (p.w.h, p.w.p);
        if let (Some(c), false) = (&mut self.ctx, p.bad) { if h.keep {
            let mut q = c[h.ctx].clone();
            if h.learn {
                entropy::learn_coefs(&mut q, &p.w.c, if !h.intra && self.key { 128 } else { 112 });
                if h.intra { q = Probs { coef: q.coef, ..w }; } else {
                    let (any, tx) = (h.filter == 4, p.w.k.tx == 4);
                    entropy::learn(&mut q, &p.w.c, any, tx, h.hp);
                    if !any { q.filt = w.filt; }
                    if !tx { q.tx = w.tx; }
                    if !h.hp { (q.hp0, q.hp) = (w.hp0, w.hp); }
                }
            } else { q = w; }
            c[h.ctx] = q;
        } }
        if let Some(r) = p.raw { p.to.made(Rc::new(r)); }
        for i in 0..8 { if h.refresh >> i & 1 != 0 { self.slots[i] = Some(p.to.clone()); } }
        (self.size, self.shown, self.key, self.motion) = ((h.w, h.h), h.shown, h.key, p.w.now);
        self.map = if h.seg.on && h.seg.map { p.w.new } else { p.w.segs };
        self.t.kept(&p.to);
    }
    fn size(&self) -> Option<(usize, usize, [usize; 4])> { let (w, h) = self.size; if w == 0 { None } else { Some((w.next_multiple_of(64), h.next_multiple_of(64), [0, 0, w, h])) } }
}

#[cfg(test)]
mod tests {
    use crate::video::Decoder;
    fn hex(s: &str) -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect() }
    /// Two pictures of 18x10 from libvpx, then the first of the references once more, and each time what ffmpeg makes of it
    #[test]
    fn a_small_stream() {
        let first = hex(concat!("8249834200011000960038241c18c600002020006a8efff9af376269bcd660c7c5c1a97b42d03c97d7dfabe92143fb2a5d8e1e24a7fa99a88d927188c7baad30d5969fa7f695d0af",
            "e874315f2a3f9c23c034f41b030b610216acb2ec36a7b3767dfffbce6aaff35ad2e43106f7f81f08652f7da25a45e066b8eff7cb226ffcb13d4f6e37363ceca2ec943feca86dc318",
            "78d6bd1f4c2be7cddd3e99d95bdc59339d9cf205e3687f023fa82ef02cfff2da3d146ae6bcd9c9103167cd04884359b214fcc4d57202f000"));
        let mut d = Decoder::vp9();
        for (i, p) in [&first[..], &hex("860040929c00568000032000001624"), &[0x88]].iter().enumerate() { d.push(p, i as i64); }
        d.drain();
        while !d.work(100) {}
        for i in 0..3 {
            let f = d.frame().expect("a picture");
            f.look();
            assert_eq!((f.crop, f.pts), ([0, 0, 18, 10], i));
            let mut sum = 0u32;
            for p in 0..3 { let k = (p > 0) as usize; let (at, st) = f.plane(p); for y in 0..10 >> k { for b in &f.px[at + y * st..][..18 >> k] { sum = sum.wrapping_mul(31).wrapping_add(*b as u32); } } }
            assert_eq!(sum, 0x93ca4747, "picture {i}");
        }
        assert!(d.frame().is_none() && d.bad() == 0);
    }
    /// The same with 10 bits, and with 12 and the colours in full size. What is shown is that with 8 bits.
    #[test]
    fn more_bits() {
        let ten = [concat!("92498342000088004b041c120e0c49000010200076271fffd791e62dbacf3a0d48af239f086be6575a3825dbf87cee0539a9719c35321483c89ea21bff9fa5074d3f17e0819246d2aaf910e1089cb71219fa068890803d7b48533332dd916fa4f0faf3aa",
            "1f149d1348982636ed598fff8c611ffffe50777bcfecc29655cf58776cfc0c87e727b726ef003ff1b8907d548cb915e8e3016a84cb634f1eb8300deadfabbee7627ec2a3b644b928a98cd739a1f1bc6cf56eb47c343dda2be5adfb8bb4b64d8cce423e09",
            "cfff7c82976f091a74280068ef42f25a252c1f255dc43f9e0c6e4000"), "960040929c10540000032000001624"];
        let twelve = [concat!("b124c1a14000088004b041c120e0c4a0000100200076282ffffaf23cc5b759e741a915e473e10d7ccade133aedfc3e77029cd4b8cd23df5039bcd8290f85b306deca2e3fff737a324dbd614cdc6f8fe57f8608e1f40de905885d1f7ffc4873263d275bf1",
            "7ec4a48ff295e6e9a4d8fd0b7241a88b30dfe2b41695810b7fe0830fc1c1e74680090a6a59740f3f7fcc37ed508f02d8891314f4f7540d20b41c9887853f08446d0fb6be85fc7ffffe79e8cbac8db2ffffdb8ac97fc9306758adfe37a326099abbcc13f5",
            "73a50a29786ff11af5b9d9fffaa02465623aeb709d71a3fae576b196806c70f6610a8c33bb1f3e7d029061a5fff0ee7ba41fd65d5dd85fea6187766edc7a0517ffec56f23f813c017fafdfe19c9549658f73bfe0c04a02428b7af1e0213f717a21f17ae4",
            "68b18fdc30ff560f090b7a3757e373966307028b94c869a526b7681e97ffff823058579c5753c47260126eeff119337eccd5b1ff6af6c2eb9c799a0cabb57efff0fac7a91f1f529f3c75c32b8a275c356f573ffbe414cc8d178e8a46b91bfc338daf8404",
            "7769efe8219bf91fa1d23e4abb887f3986d9e09605ffce7d5885b3fffcb021885b081800"), "b30020494e002a0000018020000050ec00"];
        for (l, bits, half, want) in [(ten, 10, true, 0xaf26ba6e_u32), (twelve, 12, false, 0xd8e8c320)] {
            let mut d = Decoder::vp9();
            for p in l { d.push(&hex(p), 0); }
            d.drain();
            for i in 0..2 {
                let f = d.frame().expect("a picture");
                f.look();
                let r = f.raw.get().expect("more bits");
                assert_eq!((r.bits, r.half), (bits, half));
                let (mut sum, more) = (0u32, bits - 8);
                for p in 0..3 { let k = (p > 0 && half) as usize; let (at, st) = r.plane(p); for y in 0..10 >> k { for v in &r.px[at + y * st..][..18 >> k] { sum = sum.wrapping_mul(31).wrapping_add(*v as u32); } } }
                assert_eq!(sum, want, "picture {i}");
                for p in 0..3 { let k = (p > 0) as usize; let ((a, s), (b, t)) = (r.plane(p), f.plane(p)); for y in 0..10 >> k { for x in 0..18 >> k {
                    let v = f.px[b + y * t + x] as i32;
                    let n = if half || k == 0 { r.px[a + y * s + x] as i32 } else { [0, 1, s, s + 1].iter().map(|o| r.px[a + 2 * y * s + 2 * x + o] as i32).sum::<i32>() / 4 };
                    assert!(((v << more) - n).abs() <= 1 << more, "{p} {x} {y}: {v} {n}");
                } } }
            }
            assert!(d.frame().is_none() && d.bad() == 0);
        }
    }
}
