//! What a player needs apart from pictures: the tables of an MP4 file, and its sound (sound/lc.rs). The
//! player itself is java/tinydroid/Player.java.
use crate::{h264, h265};
use crate::light::Colours;
use crate::video::{start_codes, Decoder};
use crate::vm::*;
pub use crate::sound::lc::Aac;

// ---- MP4 ----
struct Sample { at: u64, size: u32, late: i32, time: i64, key: bool }
struct Track { video: bool, codec: [u8; 4], w: u32, h: u32, turn: u32, rate: u32, ch: u32, config: Vec<u8>, /* the colours, and the screen on which it was made: red, green, blue and white, its brightest and darkest, the brightest of the film and of its brightest picture */ says: Colours, screen: Option<[f64; 12]>, s: Vec<Sample> }
struct Movie { tracks: Vec<Track>, us: i64 }

fn be32(d: &[u8], o: usize) -> u32 { d.get(o..o + 4).map_or(0, |b| u32::from_be_bytes(b.try_into().unwrap())) }
fn be64(d: &[u8], o: usize) -> u64 { (be32(d, o) as u64) << 32 | be32(d, o + 4) as u64 }
fn be16(d: &[u8], o: usize) -> u32 { d.get(o..o + 2).map_or(0, |b| (b[0] as u32) << 8 | b[1] as u32) }
/// The boxes inside of d
fn boxes(d: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut o = 0;
    std::iter::from_fn(move || {
        if o + 8 > d.len() { return None; }
        let (mut n, mut h) = (be32(d, o) as u64, 8);
        if n == 1 { n = be64(d, o + 8); h = 16; } else if n == 0 { n = (d.len() - o) as u64; }
        if n < h as u64 || o as u64 + n > d.len() as u64 { return None; }
        let r = (&d[o + 4..o + 8], &d[o + h..o + n as usize]);
        o += n as usize;
        Some(r)
    })
}
fn find<'a>(d: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> { let mut d = d; for p in path { d = boxes(d).find(|b| b.0 == &p[..])?.1; } Some(d) }
/// Ticks to microseconds
fn us(t: i64, scale: u32) -> i64 { (t as i128 * 1_000_000 / scale.max(1) as i128) as i64 }
/// Length of an MPEG-4 descriptor: seven bits a byte
fn desc(d: &[u8], o: &mut usize) -> Option<(u8, usize)> { let t = *d.get(*o)?; *o += 1; let mut n = 0usize; for _ in 0..4 { let b = *d.get(*o)?; *o += 1; n = n << 7 | (b & 127) as usize; if b & 128 == 0 { break; } } Some((t, n)) }
fn esds(d: &[u8]) -> Option<Vec<u8>> {
    let mut o = 4;
    if desc(d, &mut o)?.0 != 3 { return None; }
    let f = *d.get(o + 2)?;
    o += 3 + if f & 128 != 0 { 2 } else { 0 } + if f & 64 != 0 { 1 + *d.get(o + 3)? as usize } else { 0 } + if f & 32 != 0 { 2 } else { 0 };
    if desc(d, &mut o)?.0 != 4 { return None; }
    if *d.get(o)? != 0x40 { return None; } // MPEG-4 audio
    o += 13;
    let (t, n) = desc(d, &mut o)?;
    if t != 5 { return None; }
    d.get(o..o + n).map(|x| x.to_vec())
}
fn track(d: &[u8], scale: u32) -> Option<Track> {
    let md = find(d, &[b"mdia"])?;
    let kind = find(md, &[b"hdlr"])?.get(8..12)?;
    let video = match kind { b"vide" => true, b"soun" => false, _ => return None };
    let mh = find(md, &[b"mdhd"])?;
    let ts = if *mh.first()? == 1 { be32(mh, 20) } else { be32(mh, 12) };
    let st = find(md, &[b"minf", b"stbl"])?;
    let (codec, e) = boxes(find(st, &[b"stsd"])?.get(8..)?).next()?;
    let mut t = Track { video, codec: codec.try_into().unwrap(), w: 0, h: 0, turn: 0, rate: 0, ch: 0, config: vec![], says: Colours::default(), screen: None, s: vec![] };
    if video {
        t.w = be16(e, 24); t.h = be16(e, 26);
        for c in [b"avcC", b"hvcC", b"bvcC", b"vpcC", b"av1C"] { if let Some(c) = e.get(78..).and_then(|x| find(x, &[c])) { t.config = c.to_vec(); } }
        let of = |k: &[u8; 4]| e.get(78..).and_then(|x| find(x, &[k]));
        if let Some(c) = of(b"colr").filter(|c| matches!(c.get(..4), Some(b"nclx" | b"nclc"))) { t.says = Colours { primaries: be16(c, 4) as u8, transfer: be16(c, 6) as u8, matrix: be16(c, 8) as u8, full: if &c[..4] == b"nclx" { c.get(10).map(|b| b >> 7 != 0) } else { None }, peak: 0 }; }
        // (VP9 says it here as well, and has boxes of its own for the screen)
        if let (b"vp09", Some(v)) = (&t.codec, t.config.get(6..10)) { t.says = Colours { primaries: v[1], transfer: v[2], matrix: v[3], full: Some(v[0] & 1 != 0), peak: 0 }.or(t.says); }
        let mut m = [0.; 12];
        // (green, blue and red here, and red first there)
        if let Some(c) = of(b"mdcv").filter(|c| c.len() >= 24) { for (i, o) in [2, 3, 4, 5, 0, 1, 6, 7].iter().enumerate() { m[*o] = be16(c, 2 * i) as f64 * 0.00002; } m[8] = be32(c, 16) as f64 / 10000.; m[9] = be32(c, 20) as f64 / 10000.; }
        if let Some(c) = of(b"SmDm").filter(|c| c.len() >= 28) { for i in 0..8 { m[i] = be16(c, 4 + 2 * i) as f64 / 65536.; } m[8] = be32(c, 20) as f64 / 256.; m[9] = be32(c, 24) as f64 / 16384.; }
        for (k, o) in [(b"clli", 0), (b"CoLL", 4)] { if let Some(c) = of(k) { m[10] = be16(c, o) as f64; m[11] = be16(c, o + 2) as f64; } }
        if m != [0.; 12] { t.screen = Some(m); }
        let th = find(d, &[b"tkhd"])?;
        let m = if *th.first()? == 1 { 52 } else { 40 };
        t.turn = match (be32(th, m) as i32 >> 16, be32(th, m + 4) as i32 >> 16) { (0, 1) => 90, (-1, 0) => 180, (0, -1) => 270, _ => 0 };
    } else {
        t.ch = be16(e, 16); t.rate = be32(e, 24) >> 16;
        // QuickTime's version 1 has 16 bytes more, and may wrap the descriptor
        let skip = 28 + if be16(e, 8) == 1 { 16 } else { 0 };
        let x = e.get(skip..)?;
        t.config = find(x, &[b"esds"]).or_else(|| find(x, &[b"wave", b"esds"])).and_then(esds).unwrap_or_default();
    }
    // the box in front of that says what somebody else has made of it: 22050 or 44100 for the same file
    if let Some(a) = Aac::new(&t.config) { (t.rate, t.ch) = a.plain(); }
    // where time starts
    let mut shift = 0;
    if let Some(l) = find(d, &[b"edts", b"elst"]) {
        let v1 = l.first() == Some(&1);
        for i in 0..(be32(l, 4) as usize).min(l.len() / 12) {
            let o = 8 + i * if v1 { 20 } else { 12 };
            let (n, at) = if v1 { (be64(l, o) as i64, be64(l, o + 8) as i64) } else { (be32(l, o) as i64, be32(l, o + 4) as i32 as i64) };
            if at < 0 { shift += us(n, scale); } else { shift -= us(at, ts); break; }
        }
    }
    let sz = find(st, &[b"stsz"])?;
    let n = be32(sz, 8) as usize;
    if n > 4_000_000 || (be32(sz, 4) == 0 && sz.len() < 12 + n * 4) { return None; }
    t.s.reserve_exact(n);
    let (co, wide) = match find(st, &[b"stco"]) { Some(c) => (c, false), None => (find(st, &[b"co64"])?, true) };
    let sc = find(st, &[b"stsc"])?;
    let runs = (be32(sc, 4) as usize).min(sc.len() / 12);
    let mut i = 0;
    for r in 0..runs {
        let (first, per) = (be32(sc, 8 + r * 12), be32(sc, 12 + r * 12));
        let end = if r + 1 < runs { be32(sc, 20 + r * 12) } else { be32(co, 4) + 1 };
        for c in first.max(1)..end {
            let k = c as usize - 1;
            if i >= n || k > co.len() / 4 { break; }
            let mut at = if wide { be64(co, 8 + k * 8) } else { be32(co, 8 + k * 4) as u64 };
            for _ in 0..per { if i >= n { break; } let size = match be32(sz, 4) { 0 => be32(sz, 12 + i * 4), s => s }; t.s.push(Sample { at, size, late: 0, time: 0, key: true }); at += size as u64; i += 1; }
        }
    }
    let tt = find(st, &[b"stts"])?;
    let (mut i, mut time) = (0, 0i64);
    for r in 0..(be32(tt, 4) as usize).min(tt.len() / 8) { let (k, d) = (be32(tt, 8 + r * 8), be32(tt, 12 + r * 8)); for _ in 0..k { if i >= t.s.len() { break; } t.s[i].time = us(time, ts) + shift; time += d as i64; i += 1; } }
    if let Some(c) = find(st, &[b"ctts"]) { let mut i = 0; for r in 0..(be32(c, 4) as usize).min(c.len() / 8) { let (k, d) = (be32(c, 8 + r * 8), be32(c, 12 + r * 8) as i32); for _ in 0..k { if i >= t.s.len() { break; } t.s[i].late = us(d as i64, ts) as i32; i += 1; } } }
    if let Some(k) = find(st, &[b"stss"]) { for s in &mut t.s { s.key = false; } for r in 0..(be32(k, 4) as usize).min(k.len() / 4) { let i = be32(k, 8 + r * 4) as usize; if i > 0 && i <= t.s.len() { t.s[i - 1].key = true; } } }
    Some(t)
}
fn movie(d: &[u8]) -> Option<Movie> {
    let h = find(d, &[b"mvhd"])?;
    let (scale, n) = if *h.first()? == 1 { (be32(h, 20), be64(h, 24) as i64) } else { (be32(h, 12), be32(h, 16) as i64) };
    let tracks: Vec<Track> = boxes(d).filter(|b| b.0 == b"trak").filter_map(|b| track(b.1, scale)).filter(|t| !t.s.is_empty()).collect();
    if tracks.is_empty() { return None; }
    Some(Movie { tracks, us: us(n, scale) })
}

fn mv(h: i64) -> &'static Movie { unsafe { &*(h as usize as *const Movie) } }
fn aac(h: i64) -> &'static mut Aac { unsafe { &mut *(h as usize as *mut Aac) } }
fn vid(h: i64) -> &'static mut Decoder { unsafe { &mut *(h as usize as *mut Decoder) } }
impl Track {
    /// H.265; some files call it `bvc1`
    fn hevc(&self) -> bool { matches!(&self.codec, b"hvc1" | b"hev1" | b"bvc1") && self.config.len() > 22 }
    fn vp9(&self) -> bool { &self.codec == b"vp09" && self.config.len() > 6 }
    fn av1(&self) -> bool { &self.codec == b"av01" && self.config.len() > 3 }
    /// Its packets go to the decoder as they are, without start codes.
    fn whole(&self) -> bool { self.vp9() || self.av1() }
    fn sort(&self) -> u64 { if self.av1() { 3 } else if self.vp9() { 2 } else { self.hevc() as u64 } }
    /// Is there a decoder for these pictures? For H.265 with 8 to 12 bits, for AV1 only the main profile, and colours for every second sample.
    fn known(&self) -> bool { matches!(&self.codec, b"avc1" | b"avc3") && self.config.len() > 6 || self.vp9() && self.config[4] < 4 && self.config[6] >> 1 & 7 != 2 || self.av1() && self.config[1] >> 5 == 0 || self.hevc() && self.config[16] & 3 == 1 && self.config[17] & 7 < 5 && self.config[17] & 7 == self.config[18] & 7 }
    /// Bytes that hold the length of a unit, and the parameter sets with start codes
    fn sets(&self) -> (usize, Vec<u8>) { if self.vp9() { (0, vec![]) } else if self.av1() { (0, self.config.clone()) } else if self.hevc() { h265::config(&self.config) } else { h264::config(&self.config) } }
}
fn bytes(vm: &Vm, r: u32, n: usize) -> &'static [u8] { let b = vm.heap.bytes(r); &b[..n.min(b.len())] }
pub fn register(n: &mut Nats) {
    n.class("Ltinydroid/Player;");
    n.n("movie", |vm, a| Ok(movie(bytes(vm, a.r(0), a.u(1) as usize)).map_or(0, crate::handle)));
    n.n("closeMovie", |_, a| { unsafe { drop(Box::from_raw(a.j(0) as usize as *mut Movie)) } Ok(0) });
    n.n("duration", |_, a| Ok(mv(a.j(0)).us as u64));
    n.n("track", |vm, a| {
        let m = mv(a.j(0));
        let i = match m.tracks.iter().position(|t| t.video == a.z(2)) { Some(i) => i, None => return Ok(0) };
        let t = &m.tracks[i];
        let ok = if t.video { t.known() } else { &t.codec == b"mp4a" && !t.config.is_empty() };
        Ok(vm.arr_ints(&[i as i32, t.s.len() as i32, t.w as i32, t.h as i32, t.turn as i32, ok as i32, t.rate as i32, t.ch as i32]) as u64)
    });
    // place in the file, size, time, whether decoding can start here
    n.n("sample", |vm, a| {
        let s = &mv(a.j(0)).tracks[a.u(2) as usize].s[a.u(3) as usize];
        for (i, v) in [s.at as i64, s.size as i64, s.time + s.late as i64, s.key as i64].iter().enumerate() { vm.heap.w64(a.r(4), 8 + i as u32 * 8, *v as u64); }
        Ok(0)
    });
    // the sample from which decoding has to start to show the time asked for
    n.n("find", |_, a| {
        let t = &mv(a.j(0)).tracks[a.u(2) as usize];
        let us = a.j(3);
        let i = t.s.partition_point(|s| s.time <= us).saturating_sub(1);
        // what comes later in the file than it is seen would show something after that time
        Ok((0..=i).rev().find(|k| t.s[*k].key && t.s[*k].time + t.s[*k].late as i64 <= us).unwrap_or(0) as u64)
    });
    n.n("codec", |vm, a| { let s = String::from_utf8_lossy(&mv(a.j(0)).tracks[a.u(2) as usize].codec).into_owned(); Ok(vm.str_new(&s) as u64) });
    n.n("configure", |_, a| { let t = &mv(a.j(2)).tracks[a.u(4) as usize]; let (_, c) = t.sets(); let d = vid(a.j(0)); d.say(Colours { peak: t.screen.map_or(0, |m| crate::light::peak(m[10] as u16, m[8] as u32)), ..t.says }); d.push(&c, 0); d.work(1); Ok(0) });
    n.n("picture", |vm, a| {
        let t = &mv(a.j(2)).tracks[a.u(4) as usize];
        let b = bytes(vm, a.r(5), a.u(6) as usize);
        if t.whole() { vid(a.j(0)).push(b, a.j(7)); return Ok(0); }
        vid(a.j(0)).push(&start_codes(b, (t.config[if t.hevc() { 21 } else { 4 }] & 3) as usize + 1), a.j(7));
        Ok(0)
    });
    // the numbers of H.273: primaries, transfer, matrix, full range (-1: nobody knows)
    n.n("colours", |vm, a| { let c = mv(a.j(0)).tracks[a.u(2) as usize].says; Ok(vm.arr_ints(&[c.primaries as i32, c.transfer as i32, c.matrix as i32, c.full.map_or(-1, |f| f as i32)]) as u64) });
    n.n("screen", |vm, a| Ok(mv(a.j(0)).tracks[a.u(2) as usize].screen.map_or(0, |m| { for (i, v) in m.iter().enumerate() { vm.heap.w64(a.r(3), 8 + i as u32 * 8, v.to_bits()); } 1 })));
    n.n("config", |vm, a| { let c = &mv(a.j(0)).tracks[a.u(2) as usize].config; Ok(vm.arr_bytes(c) as u64) });
    n.n("sort", |_, a| Ok(mv(a.j(0)).tracks[a.u(2) as usize].sort()));
    n.n("sets", |vm, a| { let c = mv(a.j(0)).tracks[a.u(2) as usize].sets().1; Ok(vm.arr_bytes(&c) as u64) });
    n.n("sound", |_, a| Ok(Aac::new(&mv(a.j(0)).tracks[a.u(2) as usize].config).map_or(0, crate::handle)));
    n.n("sure", |_, a| Ok(aac(a.j(0)).sure() as u64));
    n.n("settle", |_, a| { aac(a.j(0)).pin(); aac(a.j(0)).reset(); Ok(0) });
    n.n("rate", |_, a| Ok(aac(a.j(0)).rate as u64));
    n.n("channels", |_, a| Ok(aac(a.j(0)).ch as u64));
    n.n("closeSound", |_, a| { unsafe { drop(Box::from_raw(a.j(0) as usize as *mut Aac)) } Ok(0) });
    n.n("resetSound", |_, a| { aac(a.j(0)).reset(); Ok(0) });
    n.n("decode", |vm, a| {
        let p = bytes(vm, a.r(2), a.u(3) as usize);
        let o = vm.heap.bytes(a.r(4));
        let o = unsafe { std::slice::from_raw_parts_mut(o.as_mut_ptr() as *mut i16, o.len() / 2) };
        Ok(aac(a.j(0)).decode(p, o) as u64)
    });
}

/// For programs that test the decoders: the track with sound or pictures of an MP4 file, what it says about how to decode it, and its packets
pub fn packets(d: &[u8], video: bool) -> Option<([u8; 4], Vec<u8>, Vec<&[u8]>)> {
    let t = movie(find(d, &[b"moov"])?)?.tracks.into_iter().find(|t| t.video == video)?;
    Some((t.codec, t.config, t.s.iter().filter_map(|s| d.get(s.at as usize..)?.get(..s.size as usize)).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// MP4=file cargo test sound_of_a_file: writes the sound next to it, for a comparison
    #[test]
    fn sound_of_a_file() {
        let p = match std::env::var("MP4") { Ok(p) => p, Err(_) => return };
        let d = std::fs::read(&p).unwrap();
        let m = movie(find(&d, &[b"moov"]).unwrap()).unwrap();
        for t in &m.tracks { println!("{} {}x{} turn {} {} Hz {} ch, {} samples, {} key, {} us", String::from_utf8_lossy(&t.codec), t.w, t.h, t.turn, t.rate, t.ch, t.s.len(), t.s.iter().filter(|s| s.key).count(), m.us); }
        let t = m.tracks.iter().find(|t| !t.video).unwrap();
        let mut a = Aac::new(&t.config).unwrap();
        let (mut o, mut all) = ([0i16; 4096], vec![]);
        for s in &t.s { let n = a.decode(&d[s.at as usize..][..s.size as usize], &mut o); all.extend(o[..n].iter().flat_map(|v| v.to_le_bytes())); }
        println!("{} Hz {} ch, {} bytes, first time {} us", a.rate, a.ch, all.len(), t.s[0].time);
        std::fs::write(p + ".pcm", all).unwrap();
    }
    /// MP4=file cargo test pictures_of_a_file: writes the pictures next to it, for a comparison
    #[test]
    fn pictures_of_a_file() {
        let p = match std::env::var("MP4") { Ok(p) => p, Err(_) => return };
        let d = std::fs::read(&p).unwrap();
        let m = movie(find(&d, &[b"moov"]).unwrap()).unwrap();
        let t = m.tracks.iter().find(|t| t.video).unwrap();
        assert!(t.known());
        let mut v = match t.sort() { 3 => Decoder::av1(), 2 => Decoder::vp9(), 1 => Decoder::hevc(), _ => Decoder::new() };
        v.push(&t.sets().1, 0);
        for s in &t.s { let b = &d[s.at as usize..][..s.size as usize]; if t.whole() { v.push(b, s.time) } else { v.push(&start_codes(b, (t.config[if t.hevc() { 21 } else { 4 }] & 3) as usize + 1), s.time) } }
        v.drain();
        while !v.work(500) {}
        let mut all = vec![];
        while let Some(f) = v.frame() { f.look(); let [l, u, w, h] = f.crop; for p in 0..3 { let k = (p > 0) as usize; let (at, st) = f.plane(p); for y in u >> k..(u + h + k) >> k { all.extend(&f.px[at + y * st + (l >> k)..][..(w + k) >> k]); } } }
        std::fs::write(p + ".yuv", all).unwrap();
    }
}
