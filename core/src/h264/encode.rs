//! An encoder for H.264: Constrained Baseline, a picture made from the one before it, one slice for each.
//! It predicts, adds and smooths with the functions of the decoder, on a picture of the same kind (`Pic`),
//! so that both keep the same picture. Everything else is a choice, and only decides how good the result
//! is for its size. Like the decoder it can be interrupted: `work` does some macroblocks and returns.
use super::mb::*;
use super::measure::*;
use super::pixels::*;
use super::rate::*;
use super::write::*;
use super::*;

#[derive(Clone)]
pub struct Setup {
    pub w: usize, pub h: usize, /* bits a second */ pub rate: u32, pub fps: f32,
    /// so many pictures from one that starts the stream anew to the next; 0: no other one unless somebody asks
    pub gap: u32,
    /// keep close to the bit rate all the time, not only in the long run
    pub steady: bool,
    pub full: bool, pub bt709: bool,
    /// the parameter sets are in front of each picture that starts the stream anew
    pub sets: bool,
}
/// What a bit costs, in the unit of `sad` and `satd`: about 0.85 * 2^((qp - 12) / 6) under a root
const PRICE: [u32; 52] = [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 6, 6, 7, 8, 9, 10, 11, 13, 14, 16, 18, 20, 23, 25, 29, 32, 36, 40, 45, 51, 57, 64, 72, 81, 91];
/// So far may a block stick out of the picture that it comes from
const OUT: i32 = 24;
type Mv = [i16; 2];
/// Levels of a macroblock: the 4x4 blocks line by line, and the DC that are written on their own
#[derive(Default)]
struct Levels { y: [Co; 16], /* blocks that have some */ on: u16, dc: Co, c: [[Co; 4]; 2], cdc: [[i16; 4]; 2], /* 0 none, 1 only DC, 2 all */ chroma: u32 }
pub struct Encoder {
    pub set: Setup, level: u8, /* how far up and down a vector may go */ reach: i32,
    /// the picture to encode, whole macroblocks
    src: Frame, /* the one that everybody has already */ old: Frame, p: Box<Pic>, known: bool,
    b: Put, out: Vec<u8>, l: Box<Levels>,
    /// of the picture: does it start anew, has it only intra macroblocks, its number, and that of the last one that started anew
    key: bool, alone: bool, num: u32, ids: u32, since: u32,
    /// the quantiser that a decoder knows, and the one that the row should have
    qp: usize, want: usize, run: u32,
    /// vectors of the whole macroblocks in the picture before
    mvs: Vec<Mv>,
    rate: Rate, look: Look,
}
fn frame(w: usize, h: usize, crop: [usize; 4]) -> Frame { let _own = Aside::new(); let f = Frame { w, h, crop, px: Px::new(w * h * 3 / 2), ..Default::default() }; f.px.open(&f); f }
/// (level_idc, macroblocks a second, macroblocks of a picture, kbit/s, how far a vector may go), table A-1
const LEVELS: [(u8, u32, u32, u32, i32); 16] = [(10, 1485, 99, 64, 64), (11, 3000, 396, 192, 128), (12, 6000, 396, 384, 128), (13, 11880, 396, 768, 128), (20, 11880, 396, 2000, 128), (21, 19800, 792, 4000, 256), (22, 20250, 1620, 4000, 256), (30, 40500, 1620, 10000, 256),
    (31, 108000, 3600, 14000, 512), (32, 216000, 5120, 20000, 512), (40, 245760, 8192, 20000, 512), (41, 245760, 8192, 50000, 512), (42, 522240, 8704, 50000, 512), (50, 589824, 22080, 135000, 512), (51, 983040, 36864, 240000, 512), (52, 2073600, 36864, 240000, 512)];

impl Encoder {
    pub fn new(set: Setup) -> Option<Encoder> {
        if set.w < 16 || set.h < 16 || set.w > 4096 || set.h > 4096 || (set.w | set.h) & 1 != 0 || set.rate == 0 { return None; }
        let (mw, mh) = (set.w.div_ceil(16), set.h.div_ceil(16));
        let n = (mw * mh) as u32;
        let l = LEVELS.iter().find(|l| n <= l.2 && n as f32 * set.fps <= l.1 as f32 && set.rate / 1000 <= l.3).unwrap_or(&LEVELS[15]);
        let (w, h, crop) = (mw * 16, mh * 16, [0, 0, set.w, set.h]);
        let p = Box::new(Pic { mw, mh, f: frame(w, h, crop), info: vec![NOTHING; mw * 2], top: [16, 8, 8].map(|k| vec![0; mw * k]), par: vec![(0, 0, 0, [0; 2])], ..Default::default() });
        Some(Encoder { level: l.0, reach: l.4, src: frame(w, h, crop), old: frame(w, h, crop), p, known: false, b: Put::default(), out: vec![], l: Default::default(), key: true, alone: true, num: 0, ids: 0, since: 0, qp: 26, want: 26, run: 0, mvs: vec![[0; 2]; mw * mh], rate: Rate::new(&set), look: Look::new(mw, mh), set })
    }
    /// The parameter sets, each with a start code
    pub fn sets(&self) -> [Vec<u8>; 2] {
        let (s, p) = (&self.set, &self.p);
        let mut b = Put::default();
        let mut o = [vec![], vec![]];
        // Constrained Baseline
        b.u(66, 8); b.u(0xc0, 8); b.u(self.level as u32, 8);
        b.ue(0);
        b.ue(NUM_BITS - 4);
        // pictures are shown in the order in which they come
        b.ue(2);
        b.ue(1); b.u(0, 1);
        b.ue(p.mw as u32 - 1); b.ue(p.mh as u32 - 1);
        b.u(3, 2);
        let (r, d) = ((p.mw * 16 - s.w) as u32 / 2, (p.mh * 16 - s.h) as u32 / 2);
        b.u((r | d != 0) as u32, 1);
        if r | d != 0 { b.ue(0); b.ue(r); b.ue(0); b.ue(d); }
        // about colours, and that no picture has to be kept back
        b.u(1, 1);
        b.u(0, 2);
        b.u(1, 1); b.u(5, 3); b.u(s.full as u32, 1); b.u(1, 1); let c = if s.bt709 { 1 } else { 6 }; b.u(c, 8); b.u(c, 8); b.u(c, 8);
        b.u(0, 5);
        b.u(1, 1); b.u(1, 1); b.ue(0); b.ue(0); b.ue(10); b.ue(10); b.ue(0); b.ue(1);
        b.unit(0x67, &mut o[0]);
        b.ue(0); b.ue(0); b.u(0, 2); b.ue(0); b.ue(0); b.ue(0); b.u(0, 3); b.se(0); b.se(0); b.se(0); b.u(0, 3);
        b.unit(0x68, &mut o[1]);
        o
    }
    /// The bit rate from now on
    pub fn at_rate(&mut self, rate: u32) { self.set.rate = rate.max(1000); self.rate.set(&self.set); }
    /// Where the next picture has to go: three planes of (samples, from line to line). Only as much of them counts as was asked for in `Setup`.
    pub fn source(&mut self) -> [(&mut [u8], usize); 3] {
        let (w, n) = (self.src.w, self.src.w * self.src.h);
        let (y, c) = self.src.px.split_at_mut(n);
        let (u, v) = c.split_at_mut(n / 4);
        [(y, w), (u, w / 2), (v, w / 2)]
    }
    /// What was made of the last picture
    pub fn result(&self) -> &Frame { &self.old }
    pub fn quant(&self) -> usize { self.rate.last() }
    /// Begin with the picture in `source`. `us`: its time. `key`: the stream has to start anew with it.
    pub fn begin(&mut self, us: i64, key: bool) {
        let (w, h) = (self.set.w, self.set.h);
        for (c, (d, st)) in self.source().into_iter().enumerate() {
            let (w, h) = if c == 0 { (w, h) } else { (w / 2, h / 2) };
            if w < st { for r in d.chunks_exact_mut(st).take(h) { let v = r[w - 1]; r[w..].fill(v); } }
            let all = d.len() / st;
            for y in h..all { d.copy_within((h - 1) * st..h * st, y * st); }
        }
        self.key = key || !self.known || self.set.gap != 0 && self.since >= self.set.gap;
        self.look.at(&self.src, self.key);
        // a picture that has nothing in common with the last one is better off without it
        self.alone = self.key || self.look.cut();
        if self.key { self.num = 0; self.ids += 1; self.since = 0; }
        self.since += 1;
        self.want = self.rate.start(us, self.key, self.alone, &self.look) as usize;
        self.qp = self.want;
        self.run = 0;
        self.p.at = 0;
        let b = &mut self.b;
        b.ue(0); b.ue(if self.alone { 7 } else { 5 }); b.ue(0);
        b.u(self.num & (1 << NUM_BITS) - 1, NUM_BITS);
        if self.key { b.ue(self.ids & 1); }
        if !self.alone { b.u(0, 2); }
        if self.key { b.u(0, 2); } else { b.u(0, 1); }
        b.se(self.want as i32 - 26);
    }
    /// Encode up to `n` macroblocks. True if the picture is complete.
    pub fn work(&mut self, n: usize) -> bool {
        let all = self.p.mw * self.p.mh;
        for _ in 0..n {
            if self.p.at == all { return true; }
            self.one();
            if self.p.at % self.p.mw == 0 {
                self.p.row();
                let q = self.rate.row(self.b.bits(), self.p.at / self.p.mw, self.alone, &self.look);
                self.want = (q as usize).min(self.qp + 25);
            }
        }
        self.p.at == all
    }
    /// The picture as an access unit with start codes, and whether the stream starts anew with it
    pub fn finish(&mut self) -> (Vec<u8>, bool) {
        while !self.work(usize::MAX) {}
        if self.run > 0 { self.b.ue(self.run); }
        self.out.clear();
        if self.key && self.set.sets { for s in self.sets() { self.out.extend(s); } }
        self.b.unit(if self.key { 0x65 } else { 0x61 }, &mut self.out);
        std::mem::swap(&mut self.old, &mut self.p.f);
        self.known = true;
        self.num += 1;
        self.rate.end(self.out.len() * 8, self.alone, &self.look);
        (self.out.clone(), self.key)
    }
    /// One macroblock
    fn one(&mut self) {
        let (m, mw) = (self.p.at, self.p.mw);
        let (x, y) = (m % mw, m / mw);
        let mut mb = Mb { m, i: (y & 1) * mw + x, u: (y & 1 ^ 1) * mw + x, x, y, a: x > 0, b: y > 0, c: y > 0 && x + 1 < mw, d: y > 0 && x > 0, nz: [[64; 5]; 5], nc: [[[64; 3]; 3]; 2] };
        self.p.at += 1;
        { let k = &mut self.p.info[mb.i]; k.sl = 0; k.dir = 0; k.cpm = 0; k.grain = 0; k.ipm = [2; 8]; }
        if self.alone { no_motion(&mut self.p, &mb); self.intra(&mut mb, u32::MAX); } else { self.inter(&mut mb); }
    }
    fn place(&self, c: usize, mb: &Mb) -> (usize, usize) { let (o, st) = self.src.plane(c); let n = if c == 0 { 16 } else { 8 }; (o + mb.y * n * st + mb.x * n, st) }

    // ---- made from this picture ----
    /// Encode it so if that costs less than `limit`.
    fn intra(&mut self, mb: &mut Mb, limit: u32) -> bool {
        let price = PRICE[self.want];
        let (x, y, av) = (mb.x, mb.y, (mb.a, mb.b, mb.d, mb.c));
        let (o, st) = self.place(0, mb);
        swap_top(&mut self.p, x, y);
        // as a whole
        let mut best = (u32::MAX, 0);
        for m in [2, 0, 1, 3] {
            if m == 0 && !av.1 || m == 1 && !av.0 || m == 3 && !(av.0 && av.1 && av.2) { continue; }
            intra16(&mut self.p.f.px, o, st, m, av.0, av.1);
            let n = satd::<16>(At { d: &self.src.px, o, st }, At { d: &self.p.f.px, o, st }, 16) + price * [3, 3, 1, 5][m as usize];
            if n < best.0 { best = (n, m); }
        }
        // block by block, which needs many more bits to say how; it does not save half of all
        let mut modes = [2i8; 16];
        let four = best.0 > 24 * price && best.0 / 3 * 2 < limit && self.four(mb, best.0.min(limit), &mut modes);
        if !four && best.0 >= limit { swap_top(&mut self.p, x, y); return false; }
        if !four { modes = [2; 16]; intra16(&mut self.p.f.px, o, st, best.1, av.0, av.1); self.sixteen(mb); }
        // chroma
        let mut cm = (u32::MAX, 0);
        for m in [0, 1, 2, 3] {
            if m == 2 && !av.1 || m == 1 && !av.0 || m == 3 && !(av.0 && av.1 && av.2) { continue; }
            let mut n = price * ue_bits(m);
            for c in 1..3 { let (o, st) = self.place(c, mb); intra_chroma(&mut self.p.f.px, o, st, m as u8, av.0, av.1); n += satd::<8>(At { d: &self.src.px, o, st }, At { d: &self.p.f.px, o, st }, 8); }
            if n < cm.0 { cm = (n, m); }
        }
        for c in 1..3 { let (o, st) = self.place(c, mb); intra_chroma(&mut self.p.f.px, o, st, cm.1 as u8, av.0, av.1); }
        self.chroma(mb, false);
        swap_top(&mut self.p, x, y);
        // and write it
        let k = &mut self.p.info[mb.i];
        k.ty = if four { INTRA4 } else { INTRA16 };
        k.cpm = cm.1 as u8;
        k.ipm = [modes[12], modes[13], modes[14], modes[15], modes[3], modes[7], modes[11], modes[15]];
        if !self.alone { self.b.ue(self.run); self.run = 0; }
        let from = if self.alone { 0 } else { 5 };
        let l = &self.l;
        if four {
            self.b.ue(from);
            for k in 0..16 {
                let (bx, by) = (BX[k], BY[k]);
                let (v, g) = (modes[by * 4 + bx], self.guess(mb, &modes, bx, by));
                if v == g { self.b.u(1, 1); } else { self.b.u(if v < g { v } else { v - 1 } as u32, 4); }
            }
            self.b.ue(cm.1);
            let mut cbp = l.chroma << 4;
            for k in 0..4 { if l.on & 0x33 << (k & 2) * 4 + (k & 1) * 2 != 0 { cbp |= 1 << k; } }
            self.b.ue(CBP_NUMBERS[0][cbp as usize] as u32);
            self.residual(mb, cbp, false);
        } else {
            let cbp = l.chroma << 4 | if l.on != 0 { 15 } else { 0 };
            self.b.ue(from + 1 + best.1 as u32 + 4 * l.chroma + if l.on != 0 { 12 } else { 0 });
            self.b.ue(cm.1);
            self.residual(mb, cbp, true);
        }
        true
    }
    /// The mode that a decoder expects for a 4x4 block
    fn guess(&self, mb: &Mb, modes: &[i8; 16], bx: usize, by: usize) -> i8 {
        // the neighbours of other kinds count as mode 2, and so do both if one is missing
        let side = |on: bool, k: usize, i: usize| if !on { -1 } else { self.p.info[k].ipm[i] };
        let l = if bx > 0 { modes[by * 4 + bx - 1] } else { side(mb.a, mb.i.wrapping_sub(1), 4 + by) };
        let u = if by > 0 { modes[by * 4 - 4 + bx] } else { side(mb.b, mb.u, bx) };
        if l < 0 || u < 0 { 2 } else { l.min(u) }
    }
    /// Predict the 4x4 blocks one after the other, which needs each one complete before the next. False as soon as that costs more than `limit`.
    fn four(&mut self, mb: &Mb, limit: u32, modes: &mut [i8; 16]) -> bool {
        let price = PRICE[self.want];
        let s = &STEPS[self.want];
        let (o, st) = self.place(0, mb);
        let av = (mb.a, mb.b, mb.d, mb.c);
        let mut cost = 16 * price;
        self.l.on = 0;
        for k in 0..16 {
            let (bx, by) = (BX[k], BY[k]);
            let tr = if by == 0 { if bx < 3 { av.1 } else { av.3 } } else { bx < 3 && ORDER[by * 4 - 4 + bx + 1] < k as u8 };
            let w = (bx > 0 || av.0, by > 0 || av.1, if bx > 0 && by > 0 { true } else if bx > 0 { av.1 } else if by > 0 { av.0 } else { av.2 }, tr);
            let q = o + by * 4 * st + bx * 4;
            let e = edges::<4>(&self.p.f.px, q, st, w);
            let g = self.guess(mb, modes, bx, by);
            let src: Small = std::array::from_fn(|y| *row::<4>(&self.src.px, q + y * st));
            let t = ways(&e, (w.0, w.1));
            let mut best = (u32::MAX, 2);
            // those that look at samples which are not there are not allowed
            let some: &[i8] = match (w.0, w.1, w.2) { (true, true, true) => &[2, 0, 1, 3, 4, 5, 6, 7, 8, 8], (true, true, _) => &[2, 0, 1, 3, 7, 8], (_, true, _) => &[2, 0, 3, 7], (true, _, _) => &[2, 1, 8, 8], _ => &[2, 2] };
            for m in some.chunks_exact(2) {
                let n = pair(&src, &t[m[0] as usize], &t[m[1] as usize]);
                for i in 0..2 { let n = n[i] + if m[i] == g { price } else { 4 * price }; if n < best.0 { best = (n, m[i]); } }
            }
            cost += best.0;
            if cost >= limit { return false; }
            modes[by * 4 + bx] = best.1;
            // the transform takes two blocks: the other one is empty
            let (mut a, mut b) = ([0u8; 32], [0u8; 32]);
            for y in 0..4 { a[y * 8..][..4].copy_from_slice(&src[y]); b[y * 8..][..4].copy_from_slice(&t[best.1 as usize][y]); self.p.f.px[q + y * st..][..4].copy_from_slice(&t[best.1 as usize][y]); }
            let [mut c, _] = forward(At { d: &a, o: 0, st: 8 }, At { d: &b, o: 0, st: 8 });
            if round(&mut c, s, false) {
                self.l.on |= 1 << (by * 4 + bx);
                self.l.y[by * 4 + bx] = c;
                worth(&mut c, s);
                back(&mut b, 0, 8, [&c, &[0; 16]], self.want > COARSEST);
                for y in 0..4 { self.p.f.px[q + y * st..][..4].copy_from_slice(&b[y * 8..][..4]); }
            }
        }
        true
    }
    /// Levels of a macroblock that is predicted as a whole, and what a decoder makes of them
    fn sixteen(&mut self, mb: &Mb) {
        let (o, st) = self.place(0, mb);
        let s = &STEPS[self.want];
        let l = &mut *self.l;
        let mut dc = [0i32; 16];
        l.on = 0;
        for k in (0..16).step_by(2) {
            let q = o + k / 4 * 4 * st + k % 4 * 4;
            for (i, mut c) in forward(At { d: &self.src.px, o: q, st }, At { d: &self.p.f.px, o: q, st }).into_iter().enumerate() {
                dc[k + i] = c[0] as i32;
                c[0] = 0;
                if round(&mut c, s, false) { l.on |= 1 << (k + i); }
                l.y[k + i] = c;
            }
        }
        // a few ones here and there are not worth their bits
        if (0..16).filter(|k| l.on >> k & 1 != 0).map(|k| score(&l.y[k])).sum::<u32>() < 6 { l.on = 0; }
        let turn = |dc: &mut [i32; 16]| for k in 0..2 { let (a, b) = if k == 0 { (1, 4) } else { (4, 1) }; for i in 0..4 { let g = |j: usize| dc[i * b + j * a]; let (x, y, z, w) = (g(0) + g(1), g(0) - g(1), g(2) + g(3), g(2) - g(3)); let o = [x + z, x - z, y - w, y + w]; for j in 0..4 { dc[i * b + j * a] = o[j]; } } };
        turn(&mut dc);
        let mut any = false;
        for k in 0..16 { let v = round_dc(dc[k] + 1 >> 1, s, false).clamp(-MOST, MOST); dc[k] = v; any |= v != 0; l.dc[k / 4 + k % 4 * 4] = v as i16; }
        if any {
            turn(&mut dc);
            let (q, v) = (self.want / 6, 16 * STEPS[self.want % 6].worth[0] as i32);
            for d in &mut dc { *d = if q >= 6 { *d * v << (q - 6) } else { *d * v + (1 << (5 - q)) >> (6 - q) }; }
        }
        for k in (0..16).step_by(2) {
            if l.on >> k & 3 == 0 && dc[k] | dc[k + 1] == 0 { continue; }
            let c = [0, 1].map(|i| { let mut c = if l.on >> (k + i) & 1 != 0 { l.y[k + i] } else { [0; 16] }; worth(&mut c, s); c[0] = dc[k + i] as i16; c });
            back(&mut self.p.f.px, o + k / 4 * 4 * st + k % 4 * 4, st, [&c[0], &c[1]], self.want > COARSEST);
        }
        if l.on != 0 { for k in 0..16 { if l.on >> k & 1 == 0 { l.y[k] = [0; 16]; } } }
    }
    /// Levels of both chroma planes. The prediction is in its place.
    fn chroma(&mut self, mb: &Mb, inter: bool) {
        let qp = QPC[self.want] as usize;
        let s = &STEPS[qp];
        let at = [self.place(1, mb), self.place(2, mb)];
        let l = &mut *self.l;
        l.chroma = 0;
        let mut dcs = [[0i32; 4]; 2];
        let mut on = [0u8; 2];
        for c in 0..2 {
            let (o, st) = at[c];
            for k in [0, 2] {
                let q = o + k * 2 * st;
                for (i, mut b) in forward(At { d: &self.src.px, o: q, st }, At { d: &self.p.f.px, o: q, st }).into_iter().enumerate() {
                    dcs[c][k + i] = b[0] as i32;
                    b[0] = 0;
                    if round(&mut b, s, inter) { on[c] |= 1 << (k + i); }
                    l.c[c][k + i] = b;
                }
            }
            if (0..4).filter(|k| on[c] >> k & 1 != 0).map(|k| score(&l.c[c][k])).sum::<u32>() < 7 { on[c] = 0; }
            let turn = |d: [i32; 4]| [d[0] + d[1] + d[2] + d[3], d[0] - d[1] + d[2] - d[3], d[0] + d[1] - d[2] - d[3], d[0] - d[1] - d[2] + d[3]];
            let d = turn(dcs[c]).map(|v| round_dc(v, s, inter).clamp(-MOST, MOST));
            l.cdc[c] = d.map(|v| v as i16);
            if d != [0; 4] { l.chroma = l.chroma.max(1); }
            dcs[c] = turn(d).map(|v| (v * 16 * STEPS[qp % 6].worth[0] as i32) << (qp / 6) >> 5);
        }
        if on != [0; 2] { l.chroma = 2; }
        if l.chroma == 0 { return; }
        for c in 0..2 {
            let (o, st) = at[c];
            for k in 0..4 { if on[c] >> k & 1 == 0 { l.c[c][k] = [0; 16]; } }
            for k in [0, 2] {
                if on[c] >> k & 3 == 0 && dcs[c][k] | dcs[c][k + 1] == 0 { continue; }
                let b = [0, 1].map(|i| { let mut b = l.c[c][k + i]; worth(&mut b, s); b[0] = dcs[c][k + i] as i16; b });
                back(&mut self.p.f.px, o + k * 2 * st, st, [&b[0], &b[1]], qp > COARSEST);
            }
        }
    }
    /// The quantiser if it changes, and all levels. `cbp` as it is written, `whole`: the DC are on their own.
    fn residual(&mut self, mb: &mut Mb, cbp: u32, whole: bool) {
        if cbp != 0 || whole { self.b.se(self.want as i32 - self.qp as i32); self.qp = self.want; }
        let k = &mut self.p.info[mb.i];
        k.qp = self.qp as u8;
        k.cbp = cbp as u16;
        k.nz = [0; 24];
        if cbp == 0 && !whole { return; }
        borders(&self.p, mb);
        let (l, b, k) = (&*self.l, &mut self.b, &mut self.p.info[mb.i]);
        let near = |a: u8, b: u8| match (a, b) { (64, 64) => 0, (64, b) => b, (a, 64) => a, _ => (a + b + 1) >> 1 };
        let scan = |c: &Co| -> [i16; 16] { std::array::from_fn(|i| c[SCAN[i] as usize]) };
        if whole { block(b, &scan(&l.dc), near(mb.nz[1][0], mb.nz[0][1])); }
        for j in 0..16 {
            let (x, y) = (BX[j], BY[j]);
            if cbp >> (j / 4) & 1 == 0 { mb.nz[y + 1][x + 1] = 0; continue; }
            let r = y * 4 + x;
            let z = if l.on >> r & 1 != 0 { scan(&l.y[r]) } else { [0; 16] };
            let n = block(b, &z[whole as usize..], near(mb.nz[y + 1][x], mb.nz[y][x + 1]));
            mb.nz[y + 1][x + 1] = n;
            k.nz[r] = n;
        }
        if cbp >> 4 != 0 { for c in 0..2 { block(b, &l.cdc[c], 64); } }
        if cbp >> 4 == 2 {
            for c in 0..2 { for j in 0..4 {
                let (x, y) = (j & 1, j >> 1);
                let n = block(b, &scan(&l.c[c][j])[1..], near(mb.nc[c][y + 1][x], mb.nc[c][y][x + 1]));
                mb.nc[c][y + 1][x + 1] = n;
                k.nz[16 + c * 4 + j] = n;
            } }
        }
    }

    // ---- made from the picture before ----
    /// Take samples of the picture before for an area in 4x4 blocks.
    fn fetch(&mut self, mb: &Mb, c: usize, bx: usize, by: usize, w: usize, h: usize, v: Mv) {
        let u = if c == 0 { 4 } else { 2 };
        let (o, st) = self.src.plane(c);
        let (x, y) = ((mb.x * 4 + bx) * u, (mb.y * 4 + by) * u);
        fetch(&mut Out { d: &mut self.p.f.px, o: o + y * st + x, st }, &self.old, c, x as i32, y as i32, v, w * u, h * u);
    }
    /// Levels of what is left of luma after the prediction that is in its place. False if there is nothing.
    fn rest(&mut self, mb: &Mb) -> bool {
        let (o, st) = self.place(0, mb);
        let s = &STEPS[self.want];
        let l = &mut *self.l;
        l.on = 0;
        for k in (0..16).step_by(2) {
            let q = o + k / 4 * 4 * st + k % 4 * 4;
            for (i, mut c) in forward(At { d: &self.src.px, o: q, st }, At { d: &self.p.f.px, o: q, st }).into_iter().enumerate() {
                if round(&mut c, s, true) { l.on |= 1 << (k + i); l.y[k + i] = c; }
            }
        }
        // a few ones here and there are not worth their bits
        let mut all = 0;
        for k in 0..4 {
            let m = 0x33u16 << (k & 2) * 4 + (k & 1) * 2;
            if l.on & m == 0 { continue; }
            let n: u32 = (0..16).filter(|k| (l.on & m) >> k & 1 != 0).map(|k| score(&l.y[k])).sum();
            if n < 4 { l.on &= !m; } else { all += n; }
        }
        if all < 6 { l.on = 0; }
        l.on != 0
    }
    /// Add what `rest` has found.
    fn add(&mut self, mb: &Mb) {
        let (o, st) = self.place(0, mb);
        let s = &STEPS[self.want];
        let l = &*self.l;
        for k in (0..16).step_by(2) {
            if l.on >> k & 3 == 0 { continue; }
            let c = [0, 1].map(|i| if l.on >> (k + i) & 1 != 0 { let mut c = l.y[k + i]; worth(&mut c, s); c } else { [0; 16] });
            back(&mut self.p.f.px, o + k / 4 * 4 * st + k % 4 * 4, st, [&c[0], &c[1]], self.want > COARSEST);
        }
    }
    fn skip(&mut self, mb: &Mb, v: Mv) {
        set(&mut self.p, mb, 0, 0, 0, 4, 4, 0, 0, v);
        set(&mut self.p, mb, 1, 0, 0, 4, 4, -1, 255, [0; 2]);
        let k = &mut self.p.info[mb.i];
        k.ty = SKIP; k.nz = [0; 24]; k.cbp = 0; k.qp = self.qp as u8;
        self.run += 1;
        self.mvs[mb.m] = v;
    }
    fn inter(&mut self, mb: &mut Mb) {
        let price = PRICE[self.want];
        let (o, st) = self.place(0, mb);
        let (x, y) = (mb.x as i32 * 16, mb.y as i32 * 16);
        // nothing to write at all? That is most of many pictures.
        let sv = skip_vector(&self.p, mb);
        self.fetch(mb, 0, 0, 0, 4, 4, sv);
        let near = sad::<16>(At { d: &self.src.px, o, st }, At { d: &self.p.f.px, o, st }, 16);
        if near < 72 * price && !self.rest(mb) {
            for c in 1..3 { self.fetch(mb, c, 0, 0, 4, 4, sv); }
            self.chroma(mb, true);
            if self.l.chroma == 0 { return self.skip(mb, sv); }
        }
        // where does it come from?
        let mvp = predict(&self.p, mb, 0, 0, 0, 4, 0, 0);
        let mw = self.p.mw;
        let mut from = [mvp; 8];
        let mut n = 1;
        for (on, i, k) in [(mb.a, mb.i.wrapping_sub(1), 3), (mb.b, mb.u, 12), (mb.c, mb.u + 1, 12)] { if on { from[n] = self.p.info[i].mv[0][k]; n += 1; } }
        for v in [self.mvs.get(mb.m), self.mvs.get(mb.m + mw + 1), Some(&self.look.all)].into_iter().flatten() { from[n] = *v; n += 1; }
        let view = View { s: At { d: &self.src.px, o, st }, f: &self.old, x, y, h: 16, price, reach: self.reach };
        let whole = view.seek::<16>(mvp, &from[..n]);
        let mut best = view.refine::<16>(mvp, whole.0);
        let mut parts = [best.0; 4];
        let mut shape = 0;
        // if this leaves nothing to write, nothing else can be better
        self.fetch(mb, 0, 0, 0, 4, 4, best.0);
        let mut left = self.rest(mb);
        let mut there = true;
        // in quarters, and in halves if two of them agree
        if left && best.1 > 100 * price {
            let mut cost = 9 * price;
            let mut got = [[0i16; 2]; 4];
            set(&mut self.p, mb, 0, 0, 0, 4, 4, 0, 0, best.0);
            for k in 0..4 {
                let (bx, by) = (k & 1, k >> 1);
                let mvp = predict(&self.p, mb, 0, bx * 2, by * 2, 2, 0, 0);
                let view = View { s: At { d: &self.src.px, o: o + by * 8 * st + bx * 8, st }, f: &self.old, x: x + bx as i32 * 8, y: y + by as i32 * 8, h: 8, price, reach: self.reach };
                let mut from = [mvp, best.0, [0; 2], [0; 2], [0; 2]];
                let mut n = 2;
                for v in &got[..k] { from[n] = *v; n += 1; }
                let v = view.seek::<8>(mvp, &from[..n]);
                let v = view.refine::<8>(mvp, v.0);
                got[k] = v.0;
                cost += v.1;
                if cost >= best.1 { break; }
                set(&mut self.p, mb, 0, bx * 2, by * 2, 2, 2, 0, 0, v.0);
            }
            if cost < best.1 { there = false; best.1 = cost; parts = got; shape = if got[0] == got[1] && got[2] == got[3] { 1 } else if got[0] == got[2] && got[1] == got[3] { 2 } else { 3 }; if got == [got[0]; 4] { shape = 0; } }
        }
        // something new came into the picture
        if left && best.1 > 120 * price {
            no_motion(&mut self.p, mb);
            there = false;
            if self.intra(mb, best.1) { self.mvs[mb.m] = [0; 2]; return; }
        }
        // write it, with the vectors as differences from what a decoder expects
        set(&mut self.p, mb, 1, 0, 0, 4, 4, -1, 255, [0; 2]);
        set(&mut self.p, mb, 0, 0, 0, 4, 4, 0, 0, [0; 2]);
        let list: &[(usize, usize, usize, usize, u8, usize)] = match shape { 0 => &[(0, 0, 4, 4, 0, 0)], 1 => &[(0, 0, 4, 2, 1, 0), (0, 2, 4, 2, 2, 2)], 2 => &[(0, 0, 2, 4, 3, 0), (2, 0, 2, 4, 4, 1)], _ => &[(0, 0, 2, 2, 0, 0), (2, 0, 2, 2, 0, 1), (0, 2, 2, 2, 0, 2), (2, 2, 2, 2, 0, 3)] };
        let mut diff = [[0i32; 2]; 4];
        for (i, &(bx, by, w, h, side, k)) in list.iter().enumerate() {
            let p = predict(&self.p, mb, 0, bx, by, w, 0, side);
            let v = parts[k];
            diff[i] = [v[0] as i32 - p[0] as i32, v[1] as i32 - p[1] as i32];
            set(&mut self.p, mb, 0, bx, by, w, h, 0, 0, v);
            for c in there as usize..3 { self.fetch(mb, c, bx, by, w, h, v); }
        }
        self.mvs[mb.m] = parts[0];
        if !there { left = self.rest(mb); }
        if left { self.add(mb); }
        self.chroma(mb, true);
        let l = &self.l;
        let mut cbp = l.chroma << 4;
        for k in 0..4 { if l.on & 0x33 << (k & 2) * 4 + (k & 1) * 2 != 0 { cbp |= 1 << k; } }
        if cbp == 0 && shape == 0 && parts[0] == sv { return self.skip(mb, sv); }
        { let k = &mut self.p.info[mb.i]; k.ty = 0; k.grain = (shape != 0) as u8; }
        self.b.ue(self.run);
        self.run = 0;
        self.b.ue(shape);
        if shape == 3 { self.b.u(15, 4); }
        for d in &diff[..list.len()] { self.b.se(d[0]); self.b.se(d[1]); }
        self.b.ue(CBP_NUMBERS[1][cbp as usize] as u32);
        self.residual(mb, cbp, false);
    }
}
const NUM_BITS: u32 = 8;
/// What stands for a pattern of coded blocks, in intra macroblocks and in others: tables.rs the other way round
static CBP_NUMBERS: [[u8; 48]; 2] = { let mut t = [[0; 48]; 2]; let mut i = 0; while i < 48 { t[0][CBP_I[i] as usize] = i as u8; t[1][CBP_P[i] as usize] = i as u8; i += 1; } t };
/// How much a block of levels is worth: nothing much, if it has only ones with many zeros around them
fn score(c: &Co) -> u32 {
    const BY_RUN: [u8; 16] = [3, 2, 2, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let (mut n, mut run) = (0, 0);
    for i in SCAN { match c[i as usize] { 0 => run += 1, 1 | -1 => { n += BY_RUN[run] as u32; run = 0; } _ => return 9 } }
    n
}
/// A block that is looked for in the picture before
struct View<'a> { s: At<'a>, f: &'a Frame, x: i32, y: i32, h: i32, price: u32, reach: i32 }
impl View<'_> {
    fn bits(&self, v: [i32; 2], p: Mv) -> u32 { self.price * (se_bits(v[0] - p[0] as i32) + se_bits(v[1] - p[1] as i32)) }
    /// Look in whole samples, beginning at `from` (in quarters).
    fn seek<const W: usize>(&self, p: Mv, from: &[Mv]) -> ([i32; 2], u32) {
        let (w, h, wide) = (self.f.w as i32, self.f.h as i32, W as i32);
        let (lo, hi) = ([-OUT - self.x, (-OUT - self.y).max(2 - self.reach)], [w + OUT - wide - self.x, (h + OUT - self.h - self.y).min(self.reach - 2)]);
        let cost = |v: [i32; 2]| -> u32 {
            let (x, y) = (self.x + v[0], self.y + v[1]);
            let n = if x >= 0 && y >= 0 && x + wide <= w && y + self.h <= h { sad::<W>(self.s, At { d: &self.f.px, o: y as usize * w as usize + x as usize, st: w as usize }, self.h as usize) } else {
                let mut t = [[0; 16]; 16];
                sad::<W>(self.s, At { d: patch(&mut t, &self.f.px, w as usize, w, h, x, y, wide, self.h), o: 0, st: 16 }, self.h as usize)
            };
            n + self.bits([v[0] * 4, v[1] * 4], p)
        };
        let inside = |v: [i32; 2]| [v[0].clamp(lo[0], hi[0]), v[1].clamp(lo[1], hi[1])];
        let mut best = ([0; 2], u32::MAX);
        let mut seen = [[i32::MAX; 2]; 8];
        for (i, v) in from.iter().enumerate() {
            let v = inside([v[0] as i32 + 2 >> 2, v[1] as i32 + 2 >> 2]);
            if seen[..i].contains(&v) { continue; }
            seen[i] = v;
            let n = cost(v);
            if n < best.1 { best = (v, n); }
        }
        let ring = |best: &mut ([i32; 2], u32), r: &[[i32; 2]]| { let c = best.0; for d in r { let v = [c[0] + d[0], c[1] + d[1]]; if inside(v) != v { continue; } let n = cost(v); if n < best.1 { *best = (v, n); } } best.0 != c };
        if best.1 > 2 * W as u32 * self.price && W == 16 { for _ in 0..12 { if !ring(&mut best, &[[-2, 0], [2, 0], [-1, -2], [1, -2], [-1, 2], [1, 2]]) { break; } } }
        for _ in 0..2 { if !ring(&mut best, &[[0, -1], [0, 1], [-1, 0], [1, 0]]) { break; } }
        best
    }
    /// Look between the samples around `v`. The answer is in quarters, with what it costs by `satd`.
    fn refine<const W: usize>(&self, p: Mv, v: [i32; 2]) -> (Mv, u32) {
        let (w, h) = (self.f.w as i32, self.f.h as i32);
        let (x, y) = (self.x + v[0], self.y + v[1]);
        // everything half way between them, from one before the block to one behind it; the lines are filled in pieces of 8
        const ST: usize = 24;
        let wide = W as i32 + 8;
        let mut t = [[0u8; 32]; 32];
        let (s, o, st) = if x >= 3 && y >= 3 && x + wide + 2 <= w && y + self.h + 4 <= h { (&self.f.px[..], (y * w + x) as usize, w as usize) } else { (patch(&mut t, &self.f.px, w as usize, w, h, x - 3, y - 3, wide + 5, self.h + 7), 3 * 32 + 3, 32) };
        let mut half = [[0u8; ST * 18]; 3];
        let n = self.h as usize + 2;
        let q = o - st - 1;
        let [a, b, c] = &mut half;
        if W == 16 { half_h::<24>(&mut Out { d: a, o: 0, st: ST }, s, q, st, n); half_v::<24>(&mut Out { d: b, o: 0, st: ST }, s, q, st, n); half_hv::<24>(&mut Out { d: c, o: 0, st: ST }, s, q, st, n); }
        else { half_h::<16>(&mut Out { d: a, o: 0, st: ST }, s, q, st, n); half_v::<16>(&mut Out { d: b, o: 0, st: ST }, s, q, st, n); half_hv::<16>(&mut Out { d: c, o: 0, st: ST }, s, q, st, n); }
        let cost = |d: [i32; 2]| -> u32 {
            let (fx, fy, dx, dy) = ((d[0] >> 2) as isize, (d[1] >> 2) as isize, d[0] & 3, d[1] & 3);
            let (right, below) = ((dx == 3) as isize, (dy == 3) as isize);
            let full = |x: isize, y: isize| At { d: s, o: (o as isize + (fy + y) * st as isize + fx + x) as usize, st };
            let at = |k: usize, x: isize, y: isize| At { d: &half[k], o: ((fy + y + 1) * ST as isize + fx + x + 1) as usize, st: ST };
            // as `luma` in pixels.rs puts them together
            let (one, two) = match (dx, dy) {
                (0, 0) => (full(0, 0), None),
                (_, 0) => (at(0, 0, 0), if dx != 2 { Some(full(right, 0)) } else { None }),
                (0, _) => (at(1, 0, 0), if dy != 2 { Some(full(0, below)) } else { None }),
                (2, 2) => (at(2, 0, 0), None),
                (2, _) => (at(2, 0, 0), Some(at(0, 0, below))),
                (_, 2) => (at(2, 0, 0), Some(at(1, right, 0))),
                _ => (at(0, 0, below), Some(at(1, right, 0))),
            };
            let n = match two { None => satd::<W>(self.s, one, self.h as usize), Some(two) => satd::<W>(self.s, At { d: &between::<W>(one, two, self.h as usize), o: 0, st: 16 }, self.h as usize) };
            n + self.bits([v[0] * 4 + d[0], v[1] * 4 + d[1]], p)
        };
        let mut best = ([0; 2], cost([0; 2]));
        for step in [2, 1] { let c = best.0; for d in [[0, -step], [0, step], [-step, 0], [step, 0]] { let d = [c[0] + d[0], c[1] + d[1]]; let n = cost(d); if n < best.1 { best = (d, n); } } }
        ([(v[0] * 4 + best.0[0]) as i16, (v[1] * 4 + best.0[1]) as i16], best.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup(w: usize, h: usize, rate: u32) -> Setup { Setup { w, h, rate, fps: 30., gap: 0, steady: false, full: false, bt709: false, sets: true } }
    /// A picture with a bit of everything: a slope, stripes, a square that moves, and something like chance in a corner
    fn draw(e: &mut Encoder, t: usize, w: usize, h: usize) {
        for (c, (d, st)) in e.source().into_iter().enumerate() {
            let k = (c > 0) as usize;
            for y in 0..h >> k { for x in 0..w >> k {
                let (x, y) = (x << k, y << k);
                let mut v = x + y / 2 + c * 30;
                if y > h / 2 && x / 8 % 2 == 0 { v += 60; }
                if (t * 3..t * 3 + 24).contains(&x) && (20..44).contains(&y) { v = 200 - c * 40; }
                if x > w - 24 && y > h - 24 { v = (x * 7919 + y * 104729 + t * 1299709 >> 3) & 255; }
                d[(y >> k) * st + (x >> k)] = v.min(255) as u8;
            } }
        }
    }
    fn sum(d: &[u8]) -> u32 { d.iter().fold(0x811c9dc5, |h, b| (h ^ *b as u32).wrapping_mul(0x01000193)) }
    #[test]
    fn a_decoder_sees_what_the_encoder_thinks() {
        // sizes that are no whole macroblocks, too, down to the smallest one
        for (w, h, rate) in [(98, 66, 200_000), (16, 16, 20_000), (64, 64, 3_000_000), (176, 144, 10_000)] {
            let mut e = Encoder::new(setup(w, h, rate)).unwrap();
            let mut d = Decoder::new();
            for t in 0..12 {
                draw(&mut e, t, w, h);
                e.begin(t as i64 * 33333, t == 7);
                while !e.work(5) {}
                let (o, key) = e.finish();
                assert_eq!(key, t == 0 || t == 7);
                d.push(&o, t as i64);
                let f = d.frame().expect("a picture for each");
                f.look();
                assert_eq!((f.crop, f.key, f.full, f.bt709, f.pts), ([0, 0, w, h], key, false, false, t as i64));
                assert!(f.px[..] == e.result().px[..], "{w}x{h}: picture {t} is another one");
            }
            assert_eq!(d.bad(), 0);
        }
    }
    #[test]
    fn it_writes_the_same_everywhere() {
        // what tests/avcenc.sh has found right: processors with and without vectors have to agree
        let mut e = Encoder::new(setup(98, 66, 200_000)).unwrap();
        let mut o = vec![];
        for t in 0..12 { draw(&mut e, t, 98, 66); e.begin(t as i64 * 33333, false); o.extend(e.finish().0); }
        assert_eq!((o.len(), sum(&o)), (12742, 3053377417));
    }
    #[test]
    fn it_keeps_to_its_rate() {
        // from easy to something that is another picture every time
        for steady in [false, true] {
            let (w, h) = (320, 240);
            let mut e = Encoder::new(Setup { steady, ..setup(w, h, 500_000) }).unwrap();
            let mut n = vec![];
            for t in 0..120 {
                if t < 40 { draw(&mut e, t, w, h); } else { for (d, _) in e.source() { for (i, d) in d.iter_mut().enumerate() { *d = 128 + (((i % 320 / 4 + i / 320 / 4 * 80 + t * 777).wrapping_mul(2654435761) >> 20) & 31) as u8; } } }
                if t == 80 { e.at_rate(1_000_000); }
                e.begin(t as i64 * 33333, false);
                n.push(e.finish().0.len() * 8);
            }
            let of = |r: std::ops::Range<usize>| n[r.clone()].iter().sum::<usize>() * 30 / r.len() / 1000;
            assert!((250..650).contains(&of(0..80)), "{} kbit/s", of(0..80));
            assert!((800..1250).contains(&of(90..120)), "{} kbit/s", of(90..120));
            // no picture may stop everything
            let most = *n.iter().max().unwrap();
            assert!(most < if steady { 400_000 } else { 700_000 }, "a picture of {most} bits");
        }
    }
    #[test]
    fn what_cannot_be_is_refused() {
        for (w, h) in [(0, 0), (15, 16), (33, 32), (32, 5000)] { assert!(Encoder::new(setup(w, h, 1000)).is_none()); }
        assert_eq!([(176, 144), (1280, 720), (1920, 1080)].map(|(w, h)| Encoder::new(setup(w, h, 2_000_000)).unwrap().level), [20, 31, 40]);
    }
}
