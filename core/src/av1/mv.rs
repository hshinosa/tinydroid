//! Motion that is likely, because blocks next to this one or an earlier picture have it.
use super::block::{Block, Mi, Tile, Work};
use super::head::project;
use super::inter::{divide, shear, signed};
use super::tables::*;

/// Down and to the right, in eighths of a sample
pub type Mv = [i16; 2];
/// What was found: at most eight, and the contexts that follow from it
#[derive(Default)]
pub struct Stack { pub n: usize, pub mv: [[Mv; 2]; 12], weight: [u32; 12], pub whole: [Mv; 2], pub new: usize, pub zero: usize, pub refs: usize, pub drl: [u8; 12], hit: bool, news: usize }
fn neg(v: Mv) -> Mv { [v[0].wrapping_neg(), v[1].wrapping_neg()] }

impl Stack {
    fn add(&mut self, mv: [Mv; 2], both: bool, weight: u32) {
        let same = |a: &[Mv; 2]| a[0] == mv[0] && (!both || a[1] == mv[1]);
        if let Some(i) = self.mv[..self.n].iter().position(same) { self.weight[i] += weight; } else if self.n < 8 { self.mv[self.n] = mv; self.weight[self.n] = weight; self.n += 1; }
    }
    fn sort(&mut self, from: usize, mut to: usize) {
        while to > from {
            let mut end = from;
            for i in from + 1..to { if self.weight[i - 1] < self.weight[i] { self.weight.swap(i - 1, i); self.mv.swap(i - 1, i); end = i; } }
            to = end;
        }
    }
}
impl Work {
    fn lower(&self, v: Mv) -> Mv {
        if self.h.hp { return v; }
        v.map(|v| if self.h.integer { let a = (v.unsigned_abs() as i32 + 3 >> 3) << 3; (if v > 0 { a } else { -a }) as i16 } else if v & 1 != 0 { v - v.signum() } else { v })
    }
    /// Where the middle of the block goes when the whole picture moves
    fn global(&self, b: &Block, r: i8) -> Mv {
        if r <= 0 { return [0; 2]; }
        let g = &self.h.gm[r as usize];
        self.lower(match g.kind {
            0 => [0; 2],
            1 => [(g.m[0] >> 13) as i16, (g.m[1] >> 13) as i16],
            _ => {
                let (x, y) = ((b.c * 4 + b.w4 * 2) as i64 - 1, (b.r * 4 + b.h4 * 2) as i64 - 1);
                let m = g.m.map(|v| v as i64);
                let (xc, yc) = ((m[2] - 65536) * x + m[3] * y + m[0], m[4] * x + (m[5] - 65536) * y + m[1]);
                if self.h.hp { [signed(yc, 13) as i16, signed(xc, 13) as i16] } else { [signed(yc, 14) as i16 * 2, signed(xc, 14) as i16 * 2] }
            }
        })
    }
    fn candidate(&self, s: &mut Stack, m: &Mi, refs: [i8; 2], weight: u32) {
        if !m.inter { return; }
        let whole = |k: usize| self.h.gm[refs[k].max(0) as usize].kind > 1;
        let news = matches!(m.mode, 17 | 20..=23 | 25) as usize;
        if refs[1] <= 0 {
            let large = W4[m.size as usize].min(H4[m.size as usize]) >= 2;
            for l in 0..2 { if m.refs[l] == refs[0] {
                let v = if matches!(m.mode, 16 | 24) && whole(0) && large { s.whole[0] } else { m.mv[l] };
                s.news += news;
                s.hit = true;
                s.add([self.lower(v), [0; 2]], false, weight);
            } }
        } else if m.refs == refs {
            let v = std::array::from_fn(|k| self.lower(if m.mode == 24 && whole(k) { s.whole[k] } else { m.mv[k] }));
            s.news += news;
            s.hit = true;
            s.add(v, true, weight);
        }
    }
    /// Blocks above, `up` lines away
    fn above(&self, t: &Tile, b: &Block, s: &mut Stack, up: usize) -> bool {
        s.hit = false;
        let (up, right) = if up > 1 { (up - (b.r & 1), 1 - (b.c & 1)) } else { (1, 0) };
        let end = b.w4.min(self.h.cols - b.c).min(16);
        let mut i = 0;
        while i < end {
            let (r, c) = (b.r as isize - up as isize, b.c + right + i);
            if r < t.rows.0 as isize || c >= t.cols.1 { break; }
            let m = self.at(r as usize, c);
            let mut n = b.w4.min(W4[m.size as usize] as usize);
            if up > 1 { n = n.max(2); }
            if b.w4 >= 16 { n = n.max(4); }
            self.candidate(s, m, b.m.refs, 2 * n as u32);
            i += n;
        }
        s.hit
    }
    fn left(&self, t: &Tile, b: &Block, s: &mut Stack, left: usize) -> bool {
        s.hit = false;
        let (left, down) = if left > 1 { (left - (b.c & 1), 1 - (b.r & 1)) } else { (1, 0) };
        let end = b.h4.min(self.h.rows - b.r).min(16);
        let mut i = 0;
        while i < end {
            let (r, c) = (b.r + down + i, b.c as isize - left as isize);
            if c < t.cols.0 as isize || r >= t.rows.1 { break; }
            let m = self.at(r, c as usize);
            let mut n = b.h4.min(H4[m.size as usize] as usize);
            if left > 1 { n = n.max(2); }
            if b.h4 >= 16 { n = n.max(4); }
            self.candidate(s, m, b.m.refs, 2 * n as u32);
            i += n;
        }
        s.hit
    }
    /// One block that may be there already
    fn point(&self, t: &Tile, b: &Block, s: &mut Stack, c: isize) -> bool {
        s.hit = false;
        if b.r > t.rows.0 && c >= t.cols.0 as isize && c < t.cols.1 as isize { self.candidate(s, self.at(b.r - 1, c as usize), b.m.refs, 4); }
        s.hit
    }
    /// Motion of an earlier picture that goes through this place
    fn earlier(&self, t: &Tile, b: &Block, s: &mut Stack, dr: usize, dc: isize) {
        let (r, c) = (b.r + dr | 1, b.c as isize + dc | 1);
        if r >= t.rows.1 || c < t.cols.0 as isize || c >= t.cols.1 as isize { return; }
        let here = dr == 0 && dc == 0;
        if here { s.zero = 1; }
        let (mv, den) = self.field[(r >> 1) * (self.h.cols >> 1) + (c as usize >> 1)];
        if den == 0 { return; }
        let both = b.m.refs[1] > 0;
        let v: [Mv; 2] = std::array::from_fn(|k| if k == 1 && !both { [0; 2] } else { self.lower(project(mv, self.seq.far(self.h.order, self.h.orders[b.m.refs[k] as usize & 7]), den as i32)) });
        if here { s.zero = (0..1 + both as usize).any(|k| (0..2).any(|i| (v[k][i] as i32 - s.whole[k][i] as i32).abs() >= 16)) as usize; }
        s.add(v, both, 2);
    }
    pub fn stack(&self, t: &Tile, b: &Block) -> Stack {
        let mut s = Stack::default();
        let both = b.m.refs[1] > 0;
        s.whole[0] = self.global(b, b.m.refs[0]);
        if both { s.whole[1] = self.global(b, b.m.refs[1]); }
        let mut up = self.above(t, b, &mut s, 1);
        let mut side = self.left(t, b, &mut s, 1);
        if b.w4.max(b.h4) <= 16 { up |= self.point(t, b, &mut s, (b.c + b.w4) as isize); }
        let close = up as usize + side as usize;
        let (near, news) = (s.n, s.news);
        for w in &mut s.weight[..near] { *w += 640; }
        if self.h.mfmv {
            let step = |n: usize| if n >= 16 { 4 } else { 2 };
            for r in (0..b.h4.min(16)).step_by(step(b.h4)) { for c in (0..b.w4.min(16)).step_by(step(b.w4)) { self.earlier(t, b, &mut s, r, c as isize); } }
            if (2..16).contains(&b.h4) && (2..16).contains(&b.w4) {
                for (r, c) in [(b.h4, -2), (b.h4, b.w4 as isize), (b.h4 - 2, b.w4 as isize)] {
                    // only within the same 64x64
                    if (b.r & 15) + r < 16 && (0..16).contains(&((b.c & 15) as isize + c)) { self.earlier(t, b, &mut s, r, c); }
                }
            }
        }
        up |= self.point(t, b, &mut s, b.c as isize - 1);
        up |= self.above(t, b, &mut s, 3);
        side |= self.left(t, b, &mut s, 3);
        if b.h4 > 1 { up |= self.above(t, b, &mut s, 5); }
        if b.w4 > 1 { side |= self.left(t, b, &mut s, 5); }
        let all = up as usize + side as usize;
        s.sort(0, near);
        s.sort(near, s.n);
        if s.n < 2 { self.extra(t, b, &mut s, both); }
        for i in 0..s.n {
            s.drl[i] = if i + 1 < s.n { let (a, b) = (s.weight[i], s.weight[i + 1]); if a < 640 { 2 } else { (b < 640) as u8 } } else { 0 };
            for v in &mut s.mv[i][..1 + both as usize] { *v = self.clamp(b, *v); }
        }
        (s.new, s.refs) = match close { 0 => (all.min(1), all), 1 => (3 - news.min(1), 2 + all), _ => (5 - news.min(1), 5) };
        s
    }
    /// Not too far beyond the border of the picture
    fn clamp(&self, b: &Block, v: Mv) -> Mv {
        let one = |v: i16, at: usize, n: usize, all: usize| { let far = (128 + n * 32) as i32; (v as i32).clamp(-(at as i32 * 32) - far, (all as i32 - n as i32 - at as i32) * 32 + far) as i16 };
        [one(v[0], b.r, b.h4, self.h.rows), one(v[1], b.c, b.w4, self.h.cols)]
    }
    /// There was hardly anything, so motion to other pictures counts too.
    fn extra(&self, t: &Tile, b: &Block, s: &mut Stack, both: bool) {
        let n = b.w4.min(16).min(self.h.cols - b.c).min(b.h4.min(16).min(self.h.rows - b.r));
        let bias = |r: i8| self.h.bias[r.max(0) as usize & 7];
        // for each of both pictures: motion to it, and to others
        let mut own = [([[0; 2]; 2], 0); 2];
        let mut other = own;
        for side in 0..2 {
            let mut i = 0;
            while i < n && s.n < 2 {
                if if side == 0 { b.r <= t.rows.0 } else { b.c <= t.cols.0 } { break; }
                let m = if side == 0 { self.at(b.r - 1, b.c + i) } else { self.at(b.r + i, b.c - 1) };
                for l in 0..2 {
                    if m.refs[l] <= 0 { continue; }
                    if both {
                        for k in 0..2 {
                            if m.refs[l] == b.m.refs[k] && own[k].1 < 2 { own[k].0[own[k].1] = m.mv[l]; own[k].1 += 1; }
                            else if other[k].1 < 2 { other[k].0[other[k].1] = if bias(m.refs[l]) != bias(b.m.refs[k]) { neg(m.mv[l]) } else { m.mv[l] }; other[k].1 += 1; }
                        }
                    } else {
                        let v = if bias(m.refs[l]) != bias(b.m.refs[0]) { neg(m.mv[l]) } else { m.mv[l] };
                        if !s.mv[..s.n].iter().any(|a| a[0] == v) { s.mv[s.n] = [v, [0; 2]]; s.weight[s.n] = 2; s.n += 1; }
                    }
                }
                i += if side == 0 { W4[m.size as usize] } else { H4[m.size as usize] } as usize;
            }
        }
        if !both { for i in s.n..2 { s.mv[i][0] = s.whole[0]; } return; }
        let mut mix = [[[0; 2]; 2]; 2];
        for k in 0..2 { for (i, v) in own[k].0[..own[k].1].iter().chain(&other[k].0[..other[k].1]).chain([&s.whole[k]; 2]).take(2).enumerate() { mix[i][k] = *v; } }
        if s.n == 1 { s.mv[1] = if mix[0] == s.mv[0] { mix[1] } else { mix[0] }; } else { s.mv[..2].copy_from_slice(&mix); }
        for i in s.n..2 { s.weight[i] = 2; }
        s.n = 2;
    }
    /// A block next to this one is made from another picture too.
    pub fn overlaps(&self, t: &Tile, b: &Block) -> bool {
        b.r > t.rows.0 && (b.c..self.h.cols.min(b.c + b.w4)).step_by(2).any(|c| self.at(b.r - 1, c | 1).refs[0] > 0) || b.c > t.cols.0 && (b.r..self.h.rows.min(b.r + b.h4)).step_by(2).any(|r| self.at(r | 1, b.c - 1).refs[0] > 0)
    }
    /// Middles of blocks next to this one and where they came from: at most eight of them
    pub fn samples(&self, t: &Tile, b: &Block) -> (usize, [[i32; 4]; 8]) {
        let (mut n, mut seen, mut o) = (0, 0, [[0; 4]; 8]);
        let most = (b.w4.max(b.h4) as i32 * 4).clamp(16, 112);
        let mut add = |r: isize, c: isize| {
            if seen >= 8 || r < t.rows.0 as isize || r >= t.rows.1 as isize || c < t.cols.0 as isize || c >= t.cols.1 as isize { return; }
            let (r, c) = (r as usize, c as usize);
            let m = self.at(r, c);
            if m.refs[0] != b.m.refs[0] || m.refs[1] != -1 || self.grid[r * self.h.cols + c] == 0 { return; }
            let (w, h) = (W4[m.size as usize] as usize, H4[m.size as usize] as usize);
            let (y, x) = (((r & !(h - 1)) * 4 + h * 2) as i32 - 1, ((c & !(w - 1)) * 4 + w * 2) as i32 - 1);
            let mv = m.mv[0].map(|v| v as i32);
            let ok = (mv[0] - b.m.mv[0][0] as i32).abs() + (mv[1] - b.m.mv[0][1] as i32).abs() <= most;
            seen += 1;
            if !ok && seen > 1 { return; }
            o[n] = [y * 8, x * 8, y * 8 + mv[0], x * 8 + mv[1]];
            n += ok as usize;
        };
        let (r, c) = (b.r as isize, b.c as isize);
        let (mut corner, mut right) = (true, true);
        if b.r > t.rows.0 {
            let w = W4[self.at(b.r - 1, b.c).size as usize] as usize;
            if b.w4 <= w { let off = b.c & (w - 1); if off > 0 { corner = false; } if w - off > b.w4 { right = false; } add(r - 1, c); }
            else { let mut i = 0; while i < b.w4.min(self.h.cols - b.c) { let w = W4[self.at(b.r - 1, b.c + i).size as usize] as usize; add(r - 1, c + i as isize); i += w.min(b.w4); } }
        }
        if b.c > t.cols.0 {
            let h = H4[self.at(b.r, b.c - 1).size as usize] as usize;
            if b.h4 <= h { if b.r & (h - 1) > 0 { corner = false; } add(r, c - 1); }
            else { let mut i = 0; while i < b.h4.min(self.h.rows - b.r) { let h = H4[self.at(b.r + i, b.c - 1).size as usize] as usize; add(r + i as isize, c - 1); i += h.min(b.h4); } }
        }
        if corner { add(r - 1, c - 1); }
        if right && b.w4.max(b.h4) <= 16 { add(r - 1, c + b.w4 as isize); }
        if n == 0 && seen > 0 { n = 1; }
        (n, o)
    }
    /// How the picture is bent here, as those samples say
    pub fn bent(&self, b: &Block, list: &[[i32; 4]]) -> Option<([i32; 6], [i32; 4])> {
        let (mut a, mut bx, mut by) = ([0i64; 3], [0i64; 2], [0i64; 2]);
        let (y, x) = ((b.r * 4 + b.h4 * 2) as i32 - 1, (b.c * 4 + b.w4 * 2) as i32 - 1);
        let mv = b.m.mv[0].map(|v| v as i32);
        let mul = |a: i32, b: i32| ((a * b >> 2) + a + b) as i64;
        for l in list {
            let (sy, sx) = (l[0] - y * 8, l[1] - x * 8);
            let (dy, dx) = (l[2] - y * 8 - mv[0], l[3] - x * 8 - mv[1]);
            if (sx - dx).abs() >= 256 || (sy - dy).abs() >= 256 { continue; }
            a[0] += mul(sx, sx) + 8; a[1] += mul(sx, sy) + 4; a[2] += mul(sy, sy) + 8;
            bx[0] += mul(sx, dx) + 8; bx[1] += mul(sy, dx) + 4;
            by[0] += mul(sx, dy) + 4; by[1] += mul(sy, dy) + 8;
        }
        let det = a[0] * a[2] - a[1] * a[1];
        if det == 0 { return None; }
        let (s, f) = divide(det);
        let (s, f) = if s < 16 { (0, f << (16 - s)) } else { (s - 16, f) };
        let one = |v: i64, mid: i64| { let v = v as i128 * f as i128; let v = if s == 0 { v } else if v < 0 { -(-v + (1 << (s - 1)) >> s) } else { v + (1 << (s - 1)) >> s }; v.clamp(mid as i128 - 8191, mid as i128 + 8191) as i64 };
        let m2 = one(a[2] * bx[0] - a[1] * bx[1], 65536);
        let m3 = one(-a[1] * bx[0] + a[0] * bx[1], 0);
        let m4 = one(a[2] * by[0] - a[1] * by[1], 0);
        let m5 = one(-a[1] * by[0] + a[0] * by[1], 65536);
        let (x, y) = (x as i64, y as i64);
        let vx = mv[1] as i64 * 8192 - (x * (m2 - 65536) + y * m3);
        let vy = mv[0] as i64 * 8192 - (x * m4 + y * (m5 - 65536));
        let far = |v: i64| v.clamp(-(1 << 23), (1 << 23) - 1) as i32;
        let m = [far(vx), far(vy), m2 as i32, m3 as i32, m4 as i32, m5 as i32];
        Some((m, shear(&m)?))
    }
}
