//! Pictures: from samples of any kind and depth to pixels, already as small as they are needed. A page of a scanner has some millions of samples, and nobody needs them all at once in colour.
use super::colour::Space;
use super::*;

/// The samples as they are in the file: `n` for each pixel with `bits` each, every line beginning with a new byte
struct Samples { w: usize, h: usize, n: usize, bits: u32, d: Vec<u8> }
/// `alpha` alone for a stencil; else colours as in a bitmap: red first, all multiplied by the last one
pub struct Picture { pub w: usize, pub h: usize, pub px: Vec<u8>, pub stencil: bool }

/// Larger ones are none
const SIDE: i64 = 1 << 16;
fn photo(d: &[u8], n: usize) -> Option<Samples> {
    use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
    let open = |c| zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(d), DecoderOptions::default().set_strict_mode(false).set_max_width(SIDE as usize).set_max_height(SIDE as usize).jpeg_set_out_colorspace(c));
    let mut x = open(ColorSpace::RGB);
    x.decode_headers().ok()?;
    let ((w, h), of) = (x.dimensions()?, x.input_colorspace()?);
    if w * h > 200_000_000 { return None; }
    let (c, k) = match of { ColorSpace::Luma | ColorSpace::LumaA => (ColorSpace::Luma, 1), ColorSpace::CMYK | ColorSpace::YCCK => (ColorSpace::CMYK, 4), _ if n == 1 => (ColorSpace::Luma, 1), _ => (ColorSpace::RGB, 3) };
    let d = open(c).decode().ok()?;
    Some(Samples { w, h, n: k, bits: 8, d })
}
/// How the values of a line become fewer: for each one the place that it goes to, and how much of it goes there; the rest goes to the next one
struct Less { to: Vec<(u32, u32)> }
const ONE: u32 = 256;
impl Less {
    fn new(from: usize, to: usize) -> Less {
        // each one ends at (i + 1) * to / from
        Less { to: (0..from).map(|i| { let (a, b) = (i as u64 * to as u64, (i as u64 + 1) * to as u64); let k = a / from as u64; let edge = (k + 1) * from as u64; (k as u32, if b <= edge { ONE } else { ((edge - a) * ONE as u64 / to as u64) as u32 }) }).collect() }
    }
}
/// Makes a picture smaller while its lines come in; `C` values for each pixel
struct Shrink<const C: usize> { x: Less, y: Less, w: usize, h: usize, line: usize, sum: Vec<[u64; C]>, next: Vec<[u64; C]>, out: Vec<u8>, div: u64, same: bool }
impl<const C: usize> Shrink<C> {
    fn new(w: usize, h: usize, ow: usize, oh: usize) -> Shrink<C> {
        // every pixel that comes out holds from * from / (to * to) of those that go in, each with ONE * ONE parts
        Shrink { x: Less::new(w, ow), y: Less::new(h, oh), w: ow, h: oh, line: 0, sum: vec![[0; C]; ow + 1], next: vec![[0; C]; ow + 1], out: Vec::with_capacity(ow * oh * C), div: 0, same: (w, h) == (ow, oh) }
    }
    fn row(&mut self, r: &[[u8; C]]) {
        if self.same { self.out.extend_from_slice(r.as_flattened()); self.line += 1; return; }
        let Some(&(k, part)) = self.y.to.get(self.line) else { return };
        self.line += 1;
        let _ = k;
        // the line made narrower, then as much of it as belongs to this one
        for (v, (i, p)) in r.iter().zip(&self.x.to) {
            let (i, p) = (*i as usize, *p as u64);
            for c in 0..C { let v = v[c] as u64; self.next[i][c] += v * p; if p < ONE as u64 { self.next[i + 1][c] += v * (ONE as u64 - p); } }
        }
        for (s, n) in self.sum.iter_mut().zip(&self.next) { for c in 0..C { s[c] += n[c] * part as u64; } }
        self.div += part as u64;
        // is it the last one for this line?
        let last = self.y.to.get(self.line).is_none_or(|n| n.0 != k) || part < ONE;
        if last { self.give(); if part < ONE { for (s, n) in self.sum.iter_mut().zip(&self.next) { for c in 0..C { s[c] = n[c] * (ONE - part) as u64; } } self.div = (ONE - part) as u64; } }
        for n in &mut self.next { *n = [0; C]; }
    }
    fn give(&mut self) {
        if self.out.len() >= self.w * self.h * C { return; }
        let d = (self.x.to.len() as u64 * ONE as u64 * self.div / self.w as u64).max(1);
        for s in &self.sum[..self.w] { for c in 0..C { self.out.push(((s[c] + d / 2) / d).min(255) as u8); } }
        for s in &mut self.sum { *s = [0; C]; }
        self.div = 0;
    }
    fn done(mut self) -> Vec<u8> { if self.div > 0 { self.give(); } self.out.resize(self.w * self.h * C, 0); self.out }
}
/// A line of samples as numbers
fn numbers(s: &Samples, y: usize, o: &mut Vec<u16>) {
    let row = (s.w * s.n * s.bits as usize).div_ceil(8);
    let r = s.d.get(y * row..).unwrap_or(&[]);
    let r = &r[..r.len().min(row)];
    let all = s.w * s.n;
    o.clear();
    match s.bits {
        8 => o.extend(r.iter().map(|b| *b as u16)),
        16 => o.extend(r.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]]))),
        1 => for b in r { for k in (0..8).rev() { o.push((b >> k & 1) as u16); } },
        b => { let m = (1u16 << b) - 1; for v in r { for k in (0..8 / b).rev() { o.push((*v >> (k * b)) as u16 & m); } } }
    }
    o.resize(all, 0);
}
fn samples(doc: &Doc, s: &Stream, stencil: bool, n: usize) -> Option<Samples> {
    let (w, h) = (doc.either(&s.d, "Width", "W").int()?, doc.either(&s.d, "Height", "H").int()?);
    if !(1..=SIDE).contains(&w) || !(1..=SIDE).contains(&h) || w * h > 1 << 28 { return None; }
    match filter::unpack(doc, s, true) {
        (d, Some(("DCT", _))) => photo(&d, n),
        // nobody here can read these
        (_, Some(_)) => None,
        (d, None) => {
            let fax = |f: &Obj| matches!(doc.get(f).name(), "CCITTFaxDecode" | "CCF" | "JBIG2Decode");
            let f = doc.either(&s.d, "Filter", "F");
            let bits = if stencil || fax(&f) || f.arr().last().is_some_and(fax) { 1 } else { doc.either(&s.d, "BitsPerComponent", "BPC").int().unwrap_or(8) as u32 };
            if !matches!(bits, 1 | 2 | 4 | 8 | 16) { return None; }
            Some(Samples { w: w as usize, h: h as usize, n, bits, d })
        }
    }
}
/// `want`: so large it is on the screen; `own`: the names of colour spaces on the page; `outer`: the stream is no soft mask of another one
pub fn picture(doc: &Doc, s: &Stream, own: Option<&Dict>, want: (usize, usize), outer: bool, fuel: &Fuel) -> Option<Picture> {
    let stencil = doc.either(&s.d, "ImageMask", "IM").yes();
    let space = if stencil { Space::Grey } else { let c = doc.either(&s.d, "ColorSpace", "CS"); Space::of(doc, &c, own, 0).unwrap_or(Space::Never(0)) };
    let q = samples(doc, s, stencil, space.n().max(1))?;
    // what a photo says itself counts more
    let space = if matches!(space, Space::Never(0)) || space.n() != q.n { match q.n { 1 => Space::Grey, 3 => Space::Rgb, 4 => Space::Cmyk, _ => return None } } else { space };
    if !fuel.burn(q.w * q.h / 50 + 1) { return None; }
    let (ow, oh) = (want.0.clamp(1, q.w), want.1.clamp(1, q.h));
    let dec = doc.nums(&doc.either(&s.d, "Decode", "D"));
    let top = ((1u32 << q.bits) - 1) as f32;
    let mut line = vec![];
    if stencil {
        // 0 is painted, if nobody says something else
        let turned = dec.first().is_some_and(|v| *v >= 0.5);
        let mut z = Shrink::<1>::new(q.w, q.h, ow, oh);
        let mut r = vec![[0u8]; q.w];
        for y in 0..q.h { numbers(&q, y, &mut line); for (o, v) in r.iter_mut().zip(&line) { *o = [if (*v != 0) == turned { 255 } else { 0 }]; } z.row(&r); }
        return Some(Picture { w: ow, h: oh, px: z.done(), stencil: true });
    }
    let span = space.span(q.bits);
    let dec: Vec<[f32; 2]> = if dec.len() >= 2 * q.n { dec.chunks_exact(2).map(|c| [c[0], c[1]]).collect() } else { span.clone() };
    let plain = dec == span;
    // what is seen through: by another picture, by a stencil, or a colour that is not there
    let soft = if outer { match doc.at(&s.d, "SMask") { Obj::Stream(m) => picture(doc, &m, None, want, false, fuel), _ => match doc.at(&s.d, "Mask") { Obj::Stream(m) => picture(doc, &m, None, want, false, fuel), _ => None } } } else { None };
    let key: Vec<u16> = if outer && soft.is_none() { doc.at(&s.d, "Mask").arr().iter().map(|v| doc.get(v).f().clamp(0., 65535.) as u16).collect() } else { vec![] };
    let key = if key.len() >= 2 * q.n { &key[..2 * q.n] } else { &[] };
    let mut z = Shrink::<4>::new(q.w, q.h, ow, oh);
    let mut r = vec![[0u8; 4]; q.w];
    let b = |c: [f32; 3]| c.map(|v| (v * 255. + 0.5) as u8);
    let value = |v: &[u16]| -> [u8; 3] { let mut f = [0f32; 32]; for (i, v) in v.iter().enumerate().take(32) { f[i] = dec[i][0] + *v as f32 / top * (dec[i][1] - dec[i][0]); } b(space.rgb(&f[..v.len().min(32)])) };
    // one number for each pixel: all that there are, in advance
    let table: Option<Vec<[u8; 3]>> = (q.n == 1 && q.bits <= 8).then(|| (0..1u16 << q.bits).map(|v| value(&[v])).collect());
    let direct = q.n == 3 && q.bits == 8 && plain && matches!(space, Space::Rgb);
    // colours come again and again, and some take long to work out
    let mut known = vec![(u64::MAX, [0u8; 3]); 1024];
    for y in 0..q.h {
        numbers(&q, y, &mut line);
        if let Some(t) = &table { for (o, v) in r.iter_mut().zip(&line) { let c = t[*v as usize]; *o = [c[0], c[1], c[2], 255]; } }
        else if direct { for (o, v) in r.iter_mut().zip(line.chunks_exact(3)) { *o = [v[0] as u8, v[1] as u8, v[2] as u8, 255]; } }
        else { for (o, v) in r.iter_mut().zip(line.chunks_exact(q.n)) {
            let k = v.iter().fold(0u64, |a, b| a.rotate_left(16) ^ *b as u64 ^ (a >> 48).wrapping_mul(0x9e37_79b9_7f4a_7c15));
            let e = &mut known[(k.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 54) as usize];
            if e.0 != k || k == u64::MAX || q.n > 4 { *e = (k, value(v)); }
            *o = [e.1[0], e.1[1], e.1[2], 255];
        } }
        if !key.is_empty() { for (o, v) in r.iter_mut().zip(line.chunks_exact(q.n)) { if v.iter().zip(key.chunks_exact(2)).all(|(v, k)| (k[0]..=k[1]).contains(v)) { *o = [0; 4]; } } }
        z.row(&r);
    }
    let (mut w, mut h, mut px) = (ow, oh, z.done());
    if let Some(m) = soft {
        // one of the two can be much finer than the other one
        let (nw, nh) = (w.max(m.w), h.max(m.h));
        if (nw, nh) != (w, h) { let mut o = Vec::with_capacity(nw * nh * 4); for y in 0..nh { let r = &px[y * h / nh * w * 4..][..w * 4]; for x in 0..nw { o.extend_from_slice(&r[x * w / nw * 4..][..4]); } } (w, h, px) = (nw, nh, o); }
        // (a stencil is painted through where the picture is to be seen)
        let c = if m.stencil { 1 } else { 4 };
        for y in 0..h { let r = &m.px[y * m.h / h * m.w * c..][..m.w * c]; for x in 0..w { let a = r[x * m.w / w * c] as u32; if a < 255 { for v in &mut px[(y * w + x) * 4..][..4] { *v = ((*v as u32 * a + 127) / 255) as u8; } } } }
    }
    Some(Picture { w, h, px, stencil: false })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pdf_pictures_become_smaller() {
        for (w, h, ow, oh) in [(10, 10, 10, 10), (10, 7, 3, 2), (100, 50, 33, 49), (7, 9, 1, 1), (640, 3, 639, 1)] {
            let mut z = Shrink::<1>::new(w, h, ow, oh);
            for _ in 0..h { z.row(&vec![[200]; w]); }
            let o = z.done();
            assert!(o.len() == ow * oh && o.iter().all(|v| (*v as i32 - 200).abs() <= 1), "{w}x{h} to {ow}x{oh}: {o:?}");
        }
        let mut z = Shrink::<1>::new(4, 2, 2, 1);
        z.row(&[[0], [100], [200], [200]]); z.row(&[[0], [100], [200], [200]]);
        assert_eq!(z.done(), [50, 200]);
    }
}
