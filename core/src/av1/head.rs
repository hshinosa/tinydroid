//! The headers: what a stream is made of, and what each picture is like. The names are those of the specification, made shorter.
use super::tables::DIV_MULT;
use super::{Info, Slot};
use crate::light::Colours;

pub struct Bits<'a> { d: &'a [u8], pub at: usize }
impl<'a> Bits<'a> {
    pub fn new(d: &'a [u8]) -> Bits<'a> { Bits { d, at: 0 } }
    pub fn bit(&mut self) -> bool { let v = self.d.get(self.at >> 3).map_or(0, |b| b >> (7 - (self.at & 7)) & 1); self.at += 1; v != 0 }
    pub fn num(&mut self, n: u32) -> u32 { (0..n).fold(0, |a, _| a << 1 | self.bit() as u32) }
    /// With a sign, in n bits
    fn sign(&mut self, n: u32) -> i32 { let v = self.num(n) as i32; if v >> (n - 1) & 1 != 0 { v - (1 << n) } else { v } }
    fn delta(&mut self) -> i32 { if self.bit() { self.sign(7) } else { 0 } }
    /// One of n values
    fn even(&mut self, n: u32) -> u32 {
        let w = 32 - n.leading_zeros();
        let m = (1 << w) - n;
        let v = self.num(w - 1);
        if v < m { v } else { (v << 1) - m + self.bit() as u32 }
    }
    fn many(&mut self) { let n = (0..32).take_while(|_| !self.bit()).count() as u32; self.num(n.min(31)); }
}
/// What holds for all pictures that follow
#[derive(Clone, Default, PartialEq)]
pub struct Seq {
    pub still: bool, /* a still picture with a short header */ brief: bool, /* timing in every header: so many bits */ decoder: Option<[u32; 2]>, steady: bool, points: Vec<(u32, bool)>, wbits: u32, hbits: u32, pub w: usize, pub h: usize,
    /// numbers of the pictures: bits of the difference, and of the number
    ids: Option<(u32, u32)>, pub big: bool, pub fi: bool, pub edge: bool, pub ii: bool, pub masked: bool, warp: bool, pub dual: bool, pub dist: bool, mfmv: bool, screen: u32, integer: u32, /* how many bits the order of the pictures has */ pub order: u32,
    superres: bool, cdef: bool, lr: bool, pub bits: u32, pub mono: bool, pub says: Colours, /* red, green and blue */ pub rgb: bool, split: bool, grain: bool,
}
impl Seq {
    pub fn read(d: &[u8]) -> Option<Seq> {
        let b = &mut Bits::new(d);
        let mut s = Seq::default();
        // only the main profile: the colours have half the size
        if b.num(3) != 0 { return None; }
        (s.still, s.brief) = (b.bit(), b.bit());
        if s.brief { b.num(5); s.points = vec![(0, false)]; } else {
            let mut delay = 0;
            if b.bit() {
                b.num(32); b.num(32);
                s.steady = b.bit();
                if s.steady { b.many(); }
                if b.bit() { delay = b.num(5) + 1; b.num(32); s.decoder = Some([b.num(5) + 1, b.num(5) + 1]); }
            }
            let shown = b.bit();
            for _ in 0..=b.num(5) {
                let idc = b.num(12);
                if b.num(5) > 7 { b.bit(); }
                let model = s.decoder.is_some() && b.bit();
                if model { b.num(delay); b.num(delay); b.bit(); }
                if shown && b.bit() { b.num(4); }
                s.points.push((idc, model));
            }
        }
        (s.wbits, s.hbits) = (b.num(4) + 1, b.num(4) + 1);
        (s.w, s.h) = (b.num(s.wbits) as usize + 1, b.num(s.hbits) as usize + 1);
        if !s.brief && b.bit() { let n = b.num(4) + 2; s.ids = Some((n, n + b.num(3) + 1)); }
        (s.big, s.fi, s.edge) = (b.bit(), b.bit(), b.bit());
        (s.screen, s.integer) = (2, 2);
        if !s.brief {
            (s.ii, s.masked, s.warp, s.dual) = (b.bit(), b.bit(), b.bit(), b.bit());
            let order = b.bit();
            if order { (s.dist, s.mfmv) = (b.bit(), b.bit()); }
            if !b.bit() { s.screen = b.num(1); }
            if s.screen > 0 && !b.bit() { s.integer = b.num(1); }
            if order { s.order = b.num(3) + 1; }
        }
        (s.superres, s.cdef, s.lr) = (b.bit(), b.bit(), b.bit());
        s.bits = if b.bit() { 10 } else { 8 };
        s.mono = b.bit();
        let mut c = (2, 2, 2);
        if b.bit() { c = (b.num(8), b.num(8), b.num(8)); }
        // (red, green and blue without colours are nothing but brightness)
        s.says = Colours { primaries: c.0 as u8, transfer: c.1 as u8, matrix: c.2 as u8, ..Default::default() };
        if s.mono { s.says.full = Some(b.bit()); } else {
            if c == (1, 13, 0) { return None; }
            s.says.full = Some(b.bit());
            b.num(2);
            s.split = b.bit();
        }
        s.rgb = c.2 == 0;
        s.grain = b.bit();
        Some(s)
    }
    /// How much later `a` is shown than `b`
    pub fn far(&self, a: u32, b: u32) -> i32 { if self.order == 0 { return 0; } let (d, m) = (a as i32 - b as i32, 1 << (self.order - 1)); (d & (m - 1)) - (d & m) }
    pub fn point(&self) -> u32 { self.points.first().map_or(0, |p| p.0) }
}
#[derive(Clone, Default)]
pub struct Segs { pub on: bool, pub map: bool, pub guess: bool, /* the segment comes before anything else */ pub first: bool, pub last: u8, /* strength, four filters, reference, nothing added, motion of the whole picture */ pub data: [[Option<i16>; 8]; 8] }
impl Segs { pub fn of(&self, s: u8, k: usize) -> Option<i16> { if self.on { self.data[s as usize & 7][k] } else { None } } }
/// Noise that is made anew here: a grainy film is hard to compress
#[derive(Clone, Default)]
pub struct Grain { pub on: bool, pub seed: u16, pub y: Vec<[u8; 2]>, pub c: [Vec<[u8; 2]>; 2], pub from_luma: bool, pub scale: u32, pub lag: usize, pub ar_y: [i8; 24], pub ar: [[i8; 25]; 2], pub ar_shift: u32, pub less: u32, /* how the colours are mixed: own, brightness, offset */ pub mult: [[i32; 3]; 2], pub overlap: bool, pub clip: bool }
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Kind { #[default] Key, Inter, Intra, Switch }
/// Motion of the whole picture: 0 none, 1 a shift, 2 turned and larger, 3 anything
#[derive(Clone, Copy, PartialEq)]
pub struct Warp { pub kind: u8, pub m: [i32; 6] }
impl Default for Warp { fn default() -> Warp { Warp { kind: 0, m: [0, 0, 1 << 16, 0, 0, 1 << 16] } } }
/// The filter over the edges: the four strengths, and what is added for each reference and kind of motion
#[derive(Clone, Default)]
pub struct Loop { pub level: [u8; 4], pub sharp: u8, pub on: bool, pub refs: [i8; 8], pub modes: [i8; 2] }
#[derive(Clone, Default)]
pub struct Head {
    pub kind: Kind, pub intra: bool, pub shown: bool, pub showable: bool, pub robust: bool, pub still: bool, pub screen: bool, pub integer: bool, pub id: u32, pub order: u32, /* 7: none */ pub primary: usize, pub refresh: u8, pub copy: bool,
    pub refs: [usize; 7], pub orders: [u32; 8], pub bias: [bool; 8], /* of the other pictures, by their name */ pub sizes: [(usize, usize); 8], /* w: before it is made wider */ pub w: usize, pub upw: usize, pub h: usize, pub denom: usize, pub cols: usize, pub rows: usize,
    pub hp: bool, /* 4: every block says it */ pub filter: u8, pub modes: bool, pub mfmv: bool, pub learn: bool,
    /// where the tiles begin
    pub tcols: Vec<usize>, pub trows: Vec<usize>, pub tbits: u32, pub tlearn: usize, pub tsize: usize,
    pub q: u8, /* what is added to it: DC, then DC and AC of the colours */ pub dq: [[i32; 2]; 3], pub qm: Option<[u8; 3]>, pub seg: Segs, pub delta: Option<u32>, pub dlf: Option<(u32, bool)>, pub lossless: [bool; 8], pub all_lossless: bool,
    pub lf: Loop, pub damp: u8, pub cdef: Vec<[u8; 4]>, /* 0 none, 1 Wiener, 2 self guided, 3 every unit says it */ pub lr: [u8; 3], /* the size of the units, as a power of two */ pub lrsize: [u32; 3],
    pub select: bool, pub multi: bool, pub skip: Option<[i8; 2]>, pub warps: bool, pub reduced: bool, pub gm: [Warp; 8], pub grain: Grain,
    /// where the header ends
    pub end: usize,
}
/// Show a picture that is there already.
pub enum What { Again(usize), New(Box<Head>) }

fn log2(size: usize, all: usize) -> u32 { (0..).find(|k| size << k >= all).unwrap_or(0) }
impl Head {
    fn size(&mut self, s: &Seq, b: &mut Bits, own: bool) { if own { self.upw = b.num(s.wbits) as usize + 1; self.h = b.num(s.hbits) as usize + 1; } else { (self.upw, self.h) = (s.w, s.h); } self.scaled(s, b); if b.bit() { b.num(32); } }
    fn scaled(&mut self, s: &Seq, b: &mut Bits) {
        self.denom = if s.superres && b.bit() { b.num(3) as usize + 9 } else { 8 };
        self.w = (self.upw * 8 + self.denom / 2) / self.denom;
        (self.cols, self.rows) = (2 * (self.w + 7 >> 3), 2 * (self.h + 7 >> 3));
    }
    pub fn superres(&self) -> bool { self.w != self.upw }
    pub fn qindex(&self, seg: u8, q: Option<u8>) -> u8 { let q = q.unwrap_or(self.q); self.seg.of(seg, 0).map_or(q, |d| (q as i32 + d as i32).clamp(0, 255) as u8) }
    pub fn read(s: &Seq, slots: &[Option<Slot>; 8], layer: (u32, u32), d: &[u8]) -> Option<What> {
        let b = &mut Bits::new(d);
        let mut h = Head { kind: Kind::Key, shown: true, robust: true, still: true, primary: 7, ..Default::default() };
        let of = |i: usize| slots[i].as_ref().map(|s| &*s.i);
        if !s.brief {
            if b.bit() {
                let k = b.num(3) as usize;
                return Some(What::Again(k));
            }
            h.kind = [Kind::Key, Kind::Inter, Kind::Intra, Kind::Switch][b.num(2) as usize];
            h.shown = b.bit();
            if let (true, Some(d), false) = (h.shown, s.decoder, s.steady) { b.num(d[1]); }
            h.showable = if h.shown { h.kind != Kind::Key } else { b.bit() };
            h.robust = h.kind == Kind::Switch || h.kind == Kind::Key && h.shown || b.bit();
        }
        h.intra = matches!(h.kind, Kind::Key | Kind::Intra);
        let new = h.kind == Kind::Key && h.shown;
        h.still = b.bit();
        h.screen = if s.screen == 2 { b.bit() } else { s.screen == 1 };
        h.integer = h.screen && if s.integer == 2 { b.bit() } else { s.integer == 1 };
        h.integer |= h.intra;
        if let Some((_, n)) = s.ids { h.id = b.num(n); }
        let own = h.kind == Kind::Switch || !s.brief && b.bit();
        h.order = b.num(s.order);
        if !h.intra && !h.robust { h.primary = b.num(3) as usize; }
        if let Some(d) = s.decoder { if b.bit() { for (idc, model) in &s.points { if *model && (*idc == 0 || idc >> layer.0 & 1 != 0 && idc >> (layer.1 + 8) & 1 != 0) { b.num(d[0]); } } } }
        h.refresh = if h.kind == Kind::Switch || new { 255 } else { b.num(8) as u8 };
        // where one of them was lost, nothing can be done about it here
        if (!h.intra || h.refresh != 255) && h.robust && s.order > 0 { for _ in 0..8 { b.num(s.order); } }
        if h.intra {
            h.size(s, b, own);
            h.copy = h.screen && h.w == h.upw && b.bit();
        } else {
            let short = s.order > 0 && b.bit();
            if short { let (l, g) = (b.num(3) as usize, b.num(3) as usize); h.refs = guess(s, &h, |i| of(i).map_or(0, |i| i.order), l, g); }
            for i in 0..7 { if !short { h.refs[i] = b.num(3) as usize; } if let Some((n, _)) = s.ids { b.num(n); } }
            let like = if own && !h.robust { (0..7).find(|_| b.bit()) } else { None };
            if let Some(i) = like { let r = of(h.refs[i])?; (h.upw, h.h) = (r.upw, r.h); h.scaled(s, b); } else { h.size(s, b, own); }
            h.hp = !h.integer && b.bit();
            h.filter = if b.bit() { 4 } else { b.num(2) as u8 };
            h.modes = b.bit();
            h.mfmv = !h.robust && s.mfmv && b.bit();
            for i in 0..7 {
                let r = of(h.refs[i])?;
                if 2 * h.w < r.upw || 2 * h.h < r.h || h.w > 16 * r.upw || h.h > 16 * r.h || (r.bits, r.mono) != (s.bits, s.mono) { return None; }
                (h.orders[i + 1], h.sizes[i + 1]) = (r.order, (r.upw, r.h));
                h.bias[i + 1] = s.far(r.order, h.order) > 0;
            }
        }
        if h.w * h.h > 1 << 26 || h.w < 8 && h.superres() { return None; }
        h.learn = !s.brief && !h.still && !b.bit();
        let was = if h.primary < 7 { Some(of(h.refs[h.primary])?) } else { None };
        h.tiles(s, b)?;
        h.q = b.num(8) as u8;
        h.dq[0][0] = b.delta();
        if !s.mono {
            let apart = s.split && b.bit();
            h.dq[1] = [b.delta(), b.delta()];
            h.dq[2] = if apart { [b.delta(), b.delta()] } else { h.dq[1] };
        }
        if b.bit() { let (y, u) = (b.num(4) as u8, b.num(4) as u8); h.qm = Some([y, u, if s.split { b.num(4) as u8 } else { u }]); }
        h.segments(b, was);
        if h.q > 0 && b.bit() { h.delta = Some(b.num(2)); }
        if h.delta.is_some() && !h.copy && b.bit() { h.dlf = Some((b.num(2), b.bit())); }
        for i in 0..8 { h.lossless[i] = h.qindex(i as u8, None) == 0 && h.dq == [[0; 2]; 3]; }
        h.all_lossless = h.lossless == [true; 8];
        h.filters(s, b, was);
        h.select = !h.all_lossless && b.bit();
        h.multi = !h.intra && b.bit();
        h.skip = if h.multi && s.order > 0 { h.nearest(s) } else { None }.filter(|_| b.bit());
        h.warps = !h.intra && !h.robust && s.warp && b.bit();
        h.reduced = b.bit();
        if !h.intra { for r in 1..8 { h.gm[r] = h.global(b, was.map_or(Warp::default(), |w| w.gm[r])); } }
        if s.grain && (h.shown || h.showable) && b.bit() { h.grain = h.noise(s, b, slots)?; }
        h.end = b.at.div_ceil(8);
        if h.end > d.len() { return None; }
        Some(What::New(Box::new(h)))
    }
    fn tiles(&mut self, s: &Seq, b: &mut Bits) -> Option<()> {
        let k = if s.big { 5 } else { 4 };
        let (cols, rows) = (self.cols.div_ceil(1 << k), self.rows.div_ceil(1 << k));
        let widest = 4096usize >> k + 2;
        let area = 4096 * 2304 >> 2 * (k + 2);
        let (least, most) = (log2(widest, cols), log2(1, cols.min(64)));
        let all = least.max(log2(area, rows * cols));
        let grow = |b: &mut Bits, mut n: u32, most: u32| { while n < most && b.bit() { n += 1; } n };
        let even = |all: usize, n: u32| (0..all).step_by((all + (1 << n) - 1 >> n).max(1)).map(|v| v << k).collect::<Vec<_>>();
        let by = |b: &mut Bits, all: usize, most: usize| { let (mut v, mut at, mut top) = (vec![], 0, 0); while at < all { v.push(at << k); let n = b.even((all - at).min(most) as u32) as usize + 1; top = top.max(n); at += n; } (v, top) };
        let (c, r);
        if b.bit() {
            c = grow(b, least, most);
            self.tcols = even(cols, c);
            r = grow(b, all.saturating_sub(c), log2(1, rows.min(64)));
            self.trows = even(rows, r);
        } else {
            let (v, top) = by(b, cols, widest);
            self.tcols = v;
            c = log2(1, self.tcols.len());
            let area = if all > 0 { rows * cols >> all + 1 } else { rows * cols };
            self.trows = by(b, rows, (area / top).max(1)).0;
            r = log2(1, self.trows.len());
        }
        if self.tcols.len() > 64 || self.trows.len() > 64 { return None; }
        self.tcols.push(self.cols);
        self.trows.push(self.rows);
        self.tbits = c + r;
        if self.tbits > 0 { self.tlearn = b.num(self.tbits) as usize; self.tsize = b.num(2) as usize + 1; }
        Some(())
    }
    fn segments(&mut self, b: &mut Bits, was: Option<&Info>) {
        let s = &mut self.seg;
        s.on = b.bit();
        if !s.on { return; }
        s.map = true;
        let mut new = true;
        if let Some(w) = was {
            s.map = b.bit();
            s.guess = s.map && b.bit();
            new = b.bit();
            s.data = w.seg;
        }
        if new { for d in &mut s.data { for (k, (n, top)) in [(8, 255), (6, 63), (6, 63), (6, 63), (6, 63), (3, 7), (0, 0), (0, 0)].into_iter().enumerate() {
            d[k] = if b.bit() { Some(if k < 5 { b.sign(n + 1).clamp(-top, top) } else { b.num(n) as i32 } as i16) } else { None };
        } } }
        for (i, d) in s.data.iter().enumerate() { if d.iter().any(|v| v.is_some()) { s.last = i as u8; } s.first |= d[5..].iter().any(|v| v.is_some()); }
    }
    /// The filters behind the decoder
    fn filters(&mut self, s: &Seq, b: &mut Bits, was: Option<&Info>) {
        let l = &mut self.lf;
        (l.refs, l.modes) = ([1, 0, 0, 0, -1, 0, -1, -1], [0; 2]);
        self.damp = 3;
        self.cdef = vec![[0; 4]];
        if !self.all_lossless && !self.copy {
            if let Some(w) = was { (l.refs, l.modes) = w.lf; }
            l.level[..2].fill_with(|| b.num(6) as u8);
            if !s.mono && l.level[..2] != [0; 2] { l.level[2..].fill_with(|| b.num(6) as u8); }
            l.sharp = b.num(3) as u8;
            l.on = b.bit();
            if l.on && b.bit() { for d in l.refs.iter_mut().chain(&mut l.modes) { if b.bit() { *d = b.sign(7) as i8; } } }
            if s.cdef {
                self.damp = b.num(2) as u8 + 3;
                let n = 1 << b.num(2);
                self.cdef = (0..n).map(|_| { let mut one = |on: bool| if on { [b.num(4) as u8, match b.num(2) { 3 => 4, v => v as u8 }] } else { [0; 2] }; let (y, c) = (one(true), one(!s.mono)); [y[0], y[1], c[0], c[1]] }).collect();
            } else { self.cdef = vec![]; }
        } else { self.cdef = vec![]; }
        if self.all_lossless && !self.superres() || self.copy || !s.lr { return; }
        for p in 0..if s.mono { 1 } else { 3 } { self.lr[p] = [0, 3, 1, 2][b.num(2) as usize]; }
        if self.lr == [0; 3] { return; }
        let mut n = 6 + b.num(1);
        if s.big { n += 1; } else if n == 7 { n += b.num(1); }
        let c = if self.lr[1] | self.lr[2] != 0 { b.num(1) } else { 0 };
        self.lrsize = [n, n - c, n - c];
    }
    /// The last picture before this one and the next one, or the last two
    fn nearest(&self, s: &Seq) -> Option<[i8; 2]> {
        let (mut a, mut z) = (None::<(usize, u32)>, None::<(usize, u32)>);
        for i in 0..7 {
            let o = self.orders[i + 1];
            let d = s.far(o, self.order);
            if d < 0 { if a.map_or(true, |a| s.far(o, a.1) > 0) { a = Some((i, o)); } } else if d > 0 && z.map_or(true, |z| s.far(o, z.1) < 0) { z = Some((i, o)); }
        }
        let a = a?;
        if z.is_none() { for i in 0..7 { let o = self.orders[i + 1]; if s.far(o, a.1) < 0 && z.map_or(true, |z| s.far(o, z.1) > 0) { z = Some((i, o)); } } }
        let z = z?;
        Some([a.0.min(z.0) as i8 + 1, a.0.max(z.0) as i8 + 1])
    }
    fn global(&self, b: &mut Bits, was: Warp) -> Warp {
        let mut g = Warp::default();
        g.kind = if !b.bit() { return g; } else if b.bit() { 2 } else if b.bit() { 1 } else { 3 };
        let k = g.kind;
        let mut one = |i: usize| {
            let (abs, prec) = if i >= 2 { (12, 15) } else if k == 1 { (9 - !self.hp as u32, 3 - !self.hp as u32) } else { (12, 6) };
            let (less, round, sub) = (16 - prec, if i % 3 == 2 { 1 << 16 } else { 0 }, if i % 3 == 2 { 1 << prec } else { 0 });
            let mx = 1 << abs;
            (near(b, 2 * mx + 1, (was.m[i] >> less) - sub + mx) - mx << less) + round
        };
        if k >= 2 {
            (g.m[2], g.m[3]) = (one(2), one(3));
            if k == 3 { (g.m[4], g.m[5]) = (one(4), one(5)); } else { (g.m[4], g.m[5]) = (-g.m[3], g.m[2]); }
        }
        (g.m[0], g.m[1]) = (one(0), one(1));
        g
    }
    fn noise(&self, s: &Seq, b: &mut Bits, slots: &[Option<Slot>; 8]) -> Option<Grain> {
        let seed = b.num(16) as u16;
        if self.kind == Kind::Inter && !b.bit() { let i = b.num(3) as usize; return Some(Grain { seed, ..slots[i].as_ref()?.i.grain.clone() }); }
        let mut g = Grain { on: true, seed, ..Default::default() };
        let points = |b: &mut Bits, most: u32| { let n = b.num(4); if n > most { return None; } let v: Vec<[u8; 2]> = (0..n).map(|_| [b.num(8) as u8, b.num(8) as u8]).collect(); if v.windows(2).any(|w| w[0][0] >= w[1][0]) { None } else { Some(v) } };
        g.y = points(b, 14)?;
        g.from_luma = !s.mono && b.bit();
        if !s.mono && !g.from_luma && !g.y.is_empty() { for c in &mut g.c { *c = points(b, 10)?; } }
        g.scale = b.num(2) + 8;
        g.lag = b.num(2) as usize;
        let n = 2 * g.lag * (g.lag + 1);
        if !g.y.is_empty() { for v in &mut g.ar_y[..n] { *v = (b.num(8) as i32 - 128) as i8; } }
        for k in 0..2 { if g.from_luma || !g.c[k].is_empty() { for v in &mut g.ar[k][..n + !g.y.is_empty() as usize] { *v = (b.num(8) as i32 - 128) as i8; } } }
        g.ar_shift = b.num(2) + 6;
        g.less = b.num(2);
        for k in 0..2 { if !g.c[k].is_empty() { g.mult[k] = [b.num(8) as i32 - 128, b.num(8) as i32 - 128, b.num(9) as i32 - 256]; } }
        (g.overlap, g.clip) = (b.bit(), b.bit());
        Some(g)
    }
}
pub fn back(r: i32, v: i32) -> i32 { if v > 2 * r { v } else if v & 1 != 0 { r - (v + 1 >> 1) } else { r + (v >> 1) } }
/// A number below `mx` that is likely to be next to `r`
fn near(b: &mut Bits, mx: i32, r: i32) -> i32 {
    let (mut i, mut mk) = (0, 0);
    let v = loop {
        let n = if i > 0 { 2 + i } else { 3 };
        if mx <= mk + (3 << n) { break b.even((mx - mk) as u32) as i32 + mk; }
        if !b.bit() { break b.num(n) as i32 + mk; }
        i += 1;
        mk += 1 << n;
    };
    if r << 1 <= mx { back(r, v) } else { mx - 1 - back(mx - 1 - r, v) }
}
/// Which pictures the others are, if only the last and the golden one are said
fn guess(s: &Seq, h: &Head, of: impl Fn(usize) -> u32, last: usize, gold: usize) -> [usize; 7] {
    let now = 1i32 << (s.order - 1);
    let hints: [i32; 8] = std::array::from_fn(|i| now + s.far(of(i), h.order));
    let (mut refs, mut used) = ([None; 7], [false; 8]);
    (refs[0], refs[3], used[last], used[gold]) = (Some(last), Some(gold), true, true);
    // the last of those that are as late, and the first of those that are as early
    let late = |used: &[bool; 8]| (0..8).filter(|i| !used[*i] && hints[*i] >= now).max_by_key(|i| hints[*i]);
    let early = |used: &[bool; 8]| (0..8).filter(|i| !used[*i] && hints[*i] >= now).min_by_key(|i| hints[*i]);
    if let Some(i) = late(&used) { refs[6] = Some(i); used[i] = true; }
    for k in [4, 5] { if let Some(i) = early(&used) { refs[k] = Some(i); used[i] = true; } }
    for k in [1, 2, 4, 5, 6] { if refs[k].is_none() { if let Some(i) = (0..8).filter(|i| !used[*i] && hints[*i] < now).max_by_key(|i| hints[*i]) { refs[k] = Some(i); used[i] = true; } } }
    let first = (0..8).min_by_key(|i| hints[*i]).unwrap_or(0);
    refs.map(|r| r.unwrap_or(first))
}
/// Motion over `den` pictures, for `num` of them
pub fn project(mv: [i16; 2], num: i32, den: i32) -> [i16; 2] {
    let k = num.clamp(-31, 31) * DIV_MULT[den.clamp(0, 31) as usize] as i32;
    mv.map(|v| { let v = v as i32 * k; (if v < 0 { -(-v + 8192 >> 14) } else { v + 8192 >> 14 }).clamp(-16383, 16383) as i16 })
}
