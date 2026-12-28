//! Samples guessed from the ones next to them.
use super::tables::*;
use super::{Sample, TX_H, TX_W};

/// What is above and left of a block; the corner lies at 16. Edges can get twice as many samples.
pub type Edge = [u16; 288];
const O: usize = 16;
/// How a block is to be guessed
#[derive(Clone, Copy)]
pub struct Way { pub mode: u8, /* added to the angle, in steps of 3 degrees */ pub delta: i8, /* one of five filters that go on from what they made */ pub taps: Option<u8>, /* edges are filtered; 1 if a neighbour is smooth */ pub edge: Option<bool> }
/// What there is around it: left, above, to the right of what is above, below what is left; and so many columns and lines to the border
#[derive(Clone, Copy)]
pub struct Around { pub left: bool, pub above: bool, pub right: bool, pub below: bool, pub nx: usize, pub ny: usize }

fn weights(n: usize) -> &'static [u8] { match n { 4 => &SM4, 8 => &SM8, 16 => &SM16, 32 => &SM32, _ => &SM64 } }
/// How strongly an edge is filtered
fn strength(sum: usize, smooth: bool, d: i32) -> usize {
    let d = d.abs();
    if !smooth {
        match sum { 0..=8 => (d >= 56) as usize, 9..=16 => (d >= 40) as usize, 17..=24 => if d >= 32 { 3 } else if d >= 16 { 2 } else { (d >= 8) as usize }, 25..=32 => if d >= 32 { 3 } else if d >= 4 { 2 } else { 1 }, _ => 3 }
    } else {
        match sum { 0..=8 => if d >= 64 { 2 } else { (d >= 40) as usize }, 9..=16 => if d >= 48 { 2 } else { (d >= 20) as usize }, 17..=24 => if d >= 4 { 3 } else { 0 }, _ => 3 }
    }
}
fn twice(sum: usize, smooth: bool, d: i32) -> bool { let d = d.abs(); d > 0 && d < 40 && sum <= if smooth { 8 } else { 16 } }
/// The first n samples from the corner on
fn filter(e: &mut Edge, n: usize, strength: usize) {
    if strength == 0 || n < 2 { return; }
    let k = &KERNEL[strength - 1];
    let mut s = [0u16; 160];
    s[..n].copy_from_slice(&e[O - 1..][..n]);
    // two more on each side say the same as the last one
    let (mut t, last) = ([s[0]; 164], s[n - 1]);
    t[2..n + 2].copy_from_slice(&s[..n]);
    t[n + 2..n + 4].fill(last);
    for i in 1..n { e[O - 1 + i] = ((0..5).map(|j| k[j] as u32 * t[i + j] as u32).sum::<u32>() + 8 >> 4) as u16; }
}
fn double(e: &mut Edge, n: usize, top: i32) {
    let mut d = [0i32; 40];
    d[0] = e[O - 1] as i32;
    for i in 0..=n { d[i + 1] = e[O - 1 + i] as i32; }
    d[n + 2] = e[O + n - 1] as i32;
    e[O - 2] = d[0] as u16;
    for i in 0..n {
        e[O + 2 * i - 1] = (-d[i] + 9 * (d[i + 1] + d[i + 2]) - d[i + 3] + 8 >> 4).clamp(0, top) as u16;
        e[O + 2 * i] = d[i + 2] as u16;
    }
}
/// A block of the size of a transform
#[allow(clippy::too_many_arguments)]
pub fn intra<S: Sample>(px: &mut [S], o: usize, st: usize, tx: u8, y: Way, n: Around, bits: u32) {
    let (lw, lh) = (TX_W[tx as usize] as u32, TX_H[tx as usize] as u32);
    let (w, h) = (1usize << lw, 1usize << lh);
    let (half, top) = (128i32 << (bits - 8), (256i32 << (bits - 8)) - 1);
    let angle = if (1..=8).contains(&y.mode) { ANGLE[y.mode as usize] as i32 + y.delta as i32 * 3 } else { 0 };
    let plain = angle == 0 && y.taps.is_none();
    let (mut a, mut l): (Edge, Edge) = ([0; 288], [0; 288]);
    // only some directions look at more than the block is wide
    let (na, nl) = (if angle > 0 && angle < 90 { w + h } else { w }, if angle > 180 { w + h } else { h });
    if n.above {
        let s = &px[o - st..];
        let have = (if n.right { 2 * w } else { w }).min(n.nx).min(na);
        for i in 0..have { a[O + i] = s[i].int() as u16; }
        let v = a[O + have - 1];
        a[O + have..O + na].fill(v);
    } else { a[O..O + na].fill(if n.left { px[o - 1].int() } else { half - 1 } as u16); }
    if n.left {
        let have = (if n.below { 2 * h } else { h }).min(n.ny).min(nl);
        for i in 0..have { l[O + i] = px[o + i * st - 1].int() as u16; }
        let v = l[O + have - 1];
        l[O + have..O + nl].fill(v);
    } else { l[O..O + nl].fill(if n.above { px[o - st].int() } else { half + 1 } as u16); }
    let corner = match (n.above, n.left) { (true, true) => px[o - st - 1].int(), (true, false) => px[o - st].int(), (false, true) => px[o - 1].int(), _ => half } as u16;
    a[O - 1] = corner;
    l[O - 1] = corner;
    if let Some(k) = y.taps { return recursive(px, o, st, w, h, &a, &l, k, top); }
    if plain { return simple(px, o, st, w, h, &a, &l, y.mode, n, half); }
    if angle == 90 { for i in 0..h { let d = &mut px[o + i * st..][..w]; for x in 0..w { d[x] = S::of(a[O + x] as i32); } } return; }
    if angle == 180 { for i in 0..h { px[o + i * st..][..w].fill(S::of(l[O + i] as i32)); } return; }
    let (mut ua, mut ul) = (0, 0);
    if let Some(smooth) = y.edge {
        if angle > 90 && angle < 180 && w + h >= 24 { let c = (l[O] as u32 * 5 + a[O - 1] as u32 * 6 + a[O] as u32 * 5 + 8 >> 4) as u16; a[O - 1] = c; l[O - 1] = c; }
        if n.above { filter(&mut a, w.min(n.nx) + if angle < 90 { h } else { 0 } + 1, strength(w + h, smooth, angle - 90)); }
        if n.left { filter(&mut l, h.min(n.ny) + if angle > 180 { w } else { 0 } + 1, strength(w + h, smooth, angle - 180)); }
        if twice(w + h, smooth, angle - 90) { ua = 1; double(&mut a, w + if angle < 90 { h } else { 0 }, top); }
        if twice(w + h, smooth, angle - 180) { ul = 1; double(&mut l, h + if angle > 180 { w } else { 0 }, top); }
    }
    let between = |e: &[u16], s: i32| (e[0] as i32 * (32 - s) + e[1] as i32 * s + 16) >> 5;
    if angle < 90 {
        let dx = SLOPE[angle as usize] as usize;
        let most = w + h - 1 << ua;
        let end = a[O + most];
        a[O + most + 1..].fill(end);
        for i in 0..h {
            let k = (i + 1) * dx;
            let (b, s) = (k >> 6 - ua, ((k << ua >> 1) & 31) as i32);
            let d = &mut px[o + i * st..][..w];
            if b >= most { d.fill(S::of(end as i32)); continue; }
            let e = &a[O + b..][..(w << ua) + 1];
            // behind the last one all are alike
            if ua == 0 { for x in 0..w { d[x] = S::of(between(&e[x..], s)); } } else { for x in 0..w { d[x] = S::of(between(&e[2 * x..], s)); } }
        }
    } else if angle < 180 {
        let (dx, dy) = (SLOPE[180 - angle as usize] as i32, SLOPE[angle as usize - 90] as i32);
        for i in 0..h {
            let k = -(i as i32 + 1) * dx;
            let d = &mut px[o + i * st..][..w];
            // from here on the line above is hit
            let first = (((-(1 << 6) - k + 63) >> 6).max(0) as usize).min(w);
            for x in 0..first {
                let k = ((i as i32) << 6) - (x as i32 + 1) * dy;
                let (b, s) = (k >> 6 - ul, ((k << ul) >> 1) & 31);
                d[x] = S::of(between(&l[(O as i32 + b) as usize & 255..], s));
            }
            let s = ((k << ua) >> 1) & 31;
            let b = k >> 6 - ua;
            for x in first..w { d[x] = S::of(between(&a[(O as i32 + b + ((x as i32) << ua)) as usize & 255..], s)); }
        }
    } else {
        let dy = SLOPE[270 - angle as usize] as usize;
        let most = w + h - 1 << ul;
        let end = l[O + most];
        l[O + most + 1..].fill(end);
        for x in 0..w {
            let k = (x + 1) * dy;
            let (b, s) = (k >> 6 - ul, ((k << ul >> 1) & 31) as i32);
            for i in 0..h { px[o + i * st + x] = S::of(between(&l[(O + b + (i << ul)).min(286)..], s)); }
        }
    }
}
/// Each half of 4x2 samples comes from the seven around it.
#[allow(clippy::too_many_arguments)]
fn recursive<S: Sample>(px: &mut [S], o: usize, st: usize, w: usize, h: usize, a: &Edge, l: &Edge, k: u8, top: i32) {
    let t = &TAPS[k as usize % 5];
    let mut m = [[0i32; 33]; 33];
    for x in 0..=w { m[0][x] = a[O - 1 + x] as i32; }
    for y in 0..h { m[y + 1][0] = l[O + y] as i32; }
    for y in (1..=h).step_by(2) { for x in (1..=w).step_by(4) {
        let p = [m[y - 1][x - 1], m[y - 1][x], m[y - 1][x + 1], m[y - 1][x + 2], m[y - 1][x + 3], m[y][x - 1], m[y + 1][x - 1]];
        for i in 0..8 {
            let s: i32 = (0..7).map(|j| t[i][j] as i32 * p[j]).sum();
            m[y + (i >> 2)][x + (i & 3)] = (if s < 0 { -(-s + 8 >> 4) } else { s + 8 >> 4 }).clamp(0, top);
        }
    } }
    for y in 0..h { let d = &mut px[o + y * st..][..w]; for x in 0..w { d[x] = S::of(m[y + 1][x + 1]); } }
}
#[allow(clippy::too_many_arguments)]
fn simple<S: Sample>(px: &mut [S], o: usize, st: usize, w: usize, h: usize, a: &Edge, l: &Edge, mode: u8, n: Around, half: i32) {
    let (up, side) = (&a[O..O + w], &l[O..O + h]);
    match mode {
        0 | 13 => {
            let (s, t): (u32, u32) = (up.iter().map(|v| *v as u32).sum(), side.iter().map(|v| *v as u32).sum());
            let v = match (n.left, n.above) { (true, true) => (s + t + (w + h >> 1) as u32) / (w + h) as u32, (true, false) => (t + h as u32 / 2) / h as u32, (false, true) => (s + w as u32 / 2) / w as u32, _ => half as u32 };
            for y in 0..h { px[o + y * st..][..w].fill(S::of(v as i32)); }
        }
        9 => {
            let (wx, wy, br, bl) = (weights(w), weights(h), up[w - 1] as u32, side[h - 1] as u32);
            for y in 0..h {
                let (d, f, s) = (&mut px[o + y * st..][..w], wy[y] as u32, side[y] as u32);
                for x in 0..w { let g = wx[x] as u32; d[x] = S::of((f * up[x] as u32 + (256 - f) * bl + g * s + (256 - g) * br + 256 >> 9) as i32); }
            }
        }
        10 => { let (wy, bl) = (weights(h), side[h - 1] as u32); for y in 0..h { let (d, f) = (&mut px[o + y * st..][..w], wy[y] as u32); for x in 0..w { d[x] = S::of((f * up[x] as u32 + (256 - f) * bl + 128 >> 8) as i32); } } }
        11 => { let (wx, br) = (weights(w), up[w - 1] as u32); for y in 0..h { let (d, s) = (&mut px[o + y * st..][..w], side[y] as u32); for x in 0..w { let g = wx[x] as u32; d[x] = S::of((g * s + (256 - g) * br + 128 >> 8) as i32); } } }
        _ => {
            let c = a[O - 1] as i32;
            for y in 0..h {
                let (d, s) = (&mut px[o + y * st..][..w], side[y] as i32);
                for x in 0..w {
                    let u = up[x] as i32;
                    // how far each one is from up + left - corner
                    let (pl, pt, pc) = ((u - c).abs(), (s - c).abs(), (u + s - 2 * c).abs());
                    d[x] = S::of(if pl <= pt && pl <= pc { s } else if pt <= pc { u } else { c });
                }
            }
        }
    }
}
/// The colours follow the brightness: `y` is the brightness of the whole block, `have` so many of its columns and lines of colour are there.
#[allow(clippy::too_many_arguments)]
pub fn from_luma<S: Sample>(px: &mut [S], o: usize, st: usize, luma: (usize, usize), w: usize, h: usize, have: (usize, usize), alpha: i32, bits: u32) {
    let mut v = [[0i32; 32]; 32];
    let mut sum = 0;
    for y in 0..h {
        let s = luma.0 + 2 * y.min(have.1 - 1) * luma.1;
        let (a, b) = (&px[s..], &px[s + luma.1..]);
        for x in 0..have.0.min(w) { v[y][x] = 2 * (a[2 * x].int() + a[2 * x + 1].int() + b[2 * x].int() + b[2 * x + 1].int()); }
        for x in have.0..w { v[y][x] = v[y][have.0 - 1]; }
        sum += v[y][..w].iter().sum::<i32>();
    }
    let k = (w * h).trailing_zeros();
    let mean = sum + (1 << k >> 1) >> k;
    let top = (256 << (bits - 8)) - 1;
    for y in 0..h { let d = &mut px[o + y * st..][..w]; for x in 0..w { let s = alpha * (v[y][x] - mean); d[x] = S::of((d[x].int() + ((s.abs() + 32 >> 6) ^ s >> 31) - (s >> 31)).clamp(0, top)); } }
}
