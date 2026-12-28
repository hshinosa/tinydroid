//! Noise that belongs to a film: it was taken away before the film was compressed, and is made anew from a few numbers when it is shown.
use super::head::Grain;
use super::tables::DATA;
use super::Sample;

struct Dice(u16);
impl Dice { fn roll(&mut self, bits: u32) -> usize { let r = self.0; let b = (r ^ r >> 1 ^ r >> 3 ^ r >> 12) & 1; self.0 = r >> 1 | b << 15; (self.0 >> (16 - bits)) as usize } }
#[inline(always)] fn round(v: i32, n: u32) -> i32 { v + (1 << n >> 1) >> n }

/// Copies a picture and lays the noise over it. `planes`: where each one lies in both, and from line to line
#[allow(clippy::too_many_arguments)]
pub fn grain<S: Sample>(g: &Grain, s: &[S], d: &mut [S], planes: [(usize, usize); 3], w: usize, h: usize, bits: u32, mono: bool, rgb: bool) {
    let k = S::more(bits);
    let (low, high) = (-128 << k, (128 << k) - 1);
    let on = [!g.y.is_empty(), !mono && (g.from_luma || !g.c[0].is_empty()), !mono && (g.from_luma || !g.c[1].is_empty())];
    // a piece of noise for each plane, 82 samples wide, in which every one depends on those before
    let mut noise = [[[0i32; 82]; 73]; 3];
    for p in 0..3 {
        if p == 0 && g.y.is_empty() || p > 0 && !on[p] { continue; }
        let (nw, nh) = if p == 0 { (82, 73) } else { (44, 38) };
        let mut r = Dice(g.seed ^ [0, 0xb524, 0x49d8][p]);
        for y in 0..nh { for x in 0..nw { let i = 31200 + 2 * r.roll(11); noise[p][y][x] = round(i16::from_le_bytes([DATA[i], DATA[i + 1]]) as i32, 4 - k + g.less); } }
        let lag = g.lag as isize;
        let ar: &[i8] = if p == 0 { &g.ar_y } else { &g.ar[p - 1] };
        for y in 3..nh { for x in 3..nw - 3 {
            let (mut sum, mut i) = (0, 0);
            for dy in -lag..=0 { for dx in -lag..=lag { if dy == 0 && dx == 0 { break; } sum += noise[p][(y as isize + dy) as usize][(x as isize + dx) as usize] * ar[i] as i32; i += 1; } }
            if p > 0 && on[0] { let (x, y) = ((x - 3) * 2 + 3, (y - 3) * 2 + 3); let l = &noise[0]; sum += round(l[y][x] + l[y][x + 1] + l[y + 1][x] + l[y + 1][x + 1], 2) * ar[i] as i32; }
            noise[p][y][x] = (noise[p][y][x] + round(sum, g.ar_shift)).clamp(low, high);
        } }
    }
    let (least, most, colour) = if g.clip { (16 << k, 235 << k, if rgb { 235 << k } else { 240 << k }) } else { (0, (256 << k) - 1, (256 << k) - 1) };
    let top = (256 << k) - 1;
    for p in 0..if mono { 1 } else { 3 } {
        let ss = (p > 0) as usize;
        let ((o, st), pw, ph) = (planes[p], w + ss >> ss, h + ss >> ss);
        if !on[p] { for y in 0..ph { d[o + y * st..][..pw].copy_from_slice(&s[o + y * st..][..pw]); } continue; }
        let much = scale(if p == 0 || g.from_luma { &g.y } else { &g.c[p - 1] }, k);
        // the noise of 32 lines, and what goes on into the next ones
        let (n, line, over) = (32 >> ss, pw + 34, 2 >> ss);
        let mut now = vec![0i32; line * (n + over)];
        let mut was = vec![0i32; line * over];
        for stripe in 0..ph.div_ceil(n) {
            was.copy_from_slice(&now[line * n..]);
            let mut r = Dice(g.seed ^ ((stripe * 37 + 178 & 255) << 8 | stripe * 173 + 105 & 255) as u16);
            for x in (0..pw).step_by(n) {
                let v = r.roll(8);
                let at = |v: usize| if ss == 1 { 6 + v } else { 9 + v * 2 };
                let (ox, oy) = (at(v >> 4), at(v & 15));
                for i in 0..n + over {
                    let (s, d) = (&noise[p][oy + i][ox..][..n + over], &mut now[i * line + x..][..n + over]);
                    for j in 0..n + over { d[j] = if g.overlap && x > 0 && j < over { mix(d[j], s[j], j, ss, low, high) } else { s[j] }; }
                }
            }
            for i in 0..n.min(ph - stripe * n) {
                let y = stripe * n + i;
                let l = &mut now[i * line..][..pw];
                if g.overlap && stripe > 0 && i < over { for (l, w) in l.iter_mut().zip(&was[i * line..]) { *l = mix(*w, *l, i, ss, low, high); } }
                let (src, d) = (&s[o + y * st..][..pw], &mut d[o + y * st..][..pw]);
                if p == 0 { for x in 0..pw { let v = src[x].int(); d[x] = S::of((v + round(much[(v & top) as usize] * l[x], g.scale)).clamp(least, most)); } continue; }
                let luma = &s[planes[0].0 + 2 * y * planes[0].1..][..w];
                let [own, bright, add] = g.mult[p - 1];
                for x in 0..pw {
                    let v = src[x].int();
                    let mean = luma[2 * x].int() + luma[(2 * x + 1).min(w - 1)].int() + 1 >> 1;
                    let by = if g.from_luma { mean } else { ((mean * bright + v * own >> 6) + (add << k)).clamp(0, top) };
                    d[x] = S::of((v + round(much[(by & top) as usize] * l[x], g.scale)).clamp(least, colour));
                }
            }
        }
    }
}
/// Where two pieces meet, one goes over into the other.
fn mix(a: i32, b: i32, i: usize, ss: usize, low: i32, high: i32) -> i32 { let (p, q) = if ss == 1 { (23, 22) } else if i == 0 { (27, 17) } else { (17, 27) }; round(a * p + b * q, 5).clamp(low, high) }
/// How strong the noise is for each brightness: straight lines between a few points
fn scale(points: &[[u8; 2]], k: u32) -> Vec<i32> {
    let mut t = [0i32; 257];
    if let (Some(a), Some(z)) = (points.first(), points.last()) {
        t[..a[0] as usize].fill(a[1] as i32);
        for p in points.windows(2) {
            let (dx, dy) = (p[1][0] as i32 - p[0][0] as i32, p[1][1] as i32 - p[0][1] as i32);
            let delta = dy * ((65536 + (dx >> 1)) / dx.max(1));
            for x in 0..dx { t[(p[0][0] as i32 + x) as usize] = p[0][1] as i32 + (x * delta + 32768 >> 16); }
        }
        t[z[0] as usize..].fill(z[1] as i32);
    }
    // the last one has no next one
    t[256] = t[255];
    (0..256usize << k).map(|v| { let (x, rem) = (v >> k, (v & (1 << k) - 1) as i32); t[x] + round((t[x + 1] - t[x]) * rem, k) }).collect()
}
