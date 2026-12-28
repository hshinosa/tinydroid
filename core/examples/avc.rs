//! avc in.h264 [out.yuv]: decode a raw H.264 stream (or H.265, if its name ends so, or VP9 or AV1 in a .ivf) and time it.
//! tests/avc.sh, tests/hevc.sh, tests/vp9.sh and tests/av1.sh compare the result with ffmpeg's.
//! avc in.h265 out.yuv --shown: with more than 8 bits or the colours of HDR, not the samples of the stream but what is shown (tests/hdr.sh)
//! avc in.h265 --sum: compare the pictures with the checksums that the encoder put into the stream
//! avc in.h264 --player: again as a player does it, with a queue of pictures that are not looked at
//! yet and some that are dropped; what it looks at has to be the same.
//! avc in.h264 --lost: with units missing, cut short or damaged. That must not disturb what has
//! nothing to do with them, there is a picture for every promise, and nothing panics.
use tinydroid_core::video::*;
use std::hash::Hasher;
use std::io::Write;
fn hevc() -> bool { std::env::args().nth(1).is_some_and(|n| n.ends_with("265")) }
/// Packets instead of units with start codes: VP9 or AV1
fn packets() -> bool { std::env::args().nth(1).is_some_and(|n| n.ends_with("ivf")) }
/// The name of the format is at the beginning of the file.
fn av1() -> bool { thread_local! { static IS: bool = { let mut b = [0; 12]; std::io::Read::read_exact(&mut std::fs::File::open(std::env::args().nth(1).unwrap()).unwrap(), &mut b).is_ok() && b.ends_with(b"AV01") }; } IS.with(|i| *i) }
fn decoder() -> Decoder { if packets() { if av1() { Decoder::av1() } else { Decoder::vp9() } } else if hevc() { Decoder::hevc() } else { Decoder::new() } }
fn all(v: &mut Decoder, d: &[u8]) { if packets() { for (i, u) in units(d).iter().enumerate() { v.push(u, i as i64); } } else { v.push(d, 0); } v.drain(); }
/// Of a unit without its start code: is it a slice, the first one of a picture, something that comes before the slices of a picture, a slice that no other picture needs?
fn slice(u: &[u8]) -> bool { if hevc() { u[0] >> 1 & 63 < 32 } else { matches!(u[0] & 31, 1 | 5) } }
fn opens(u: &[u8]) -> bool { slice(u) && u.get(if hevc() { 2 } else { 1 }).is_some_and(|b| b & 128 != 0) }
fn before(u: &[u8]) -> bool { if hevc() { matches!(u[0] >> 1 & 63, 32..=35 | 39) } else { matches!(u[0] & 31, 6..=9) } }
fn spare(u: &[u8]) -> bool { slice(u) && if hevc() { u[0] >> 1 & 63 < 16 && u[0] >> 1 & 1 == 0 } else { u[0] & 96 == 0 } }
fn hash(f: &Shot) -> u64 { f.look(); let mut h = std::collections::hash_map::DefaultHasher::new(); h.write(&f.px); if let Some(r) = f.raw.get() { for v in &r.px { h.write_u16(*v); } } h.finish() }
/// The stream in access units: a new one starts with the first slice of a picture, or with what comes before it.
fn units(d: &[u8]) -> Vec<&[u8]> {
    if packets() {
        // a header of 32 bytes; before each packet its length and the time
        let (mut v, mut i) = (vec![], 32);
        while i + 12 <= d.len() { let n = u32::from_le_bytes(d[i..i + 4].try_into().unwrap()) as usize; i += 12; v.push(&d[i..(i + n).min(d.len())]); i += n; }
        return v;
    }
    let at: Vec<usize> = (0..d.len() - 3).filter(|i| d[*i..i + 3] == [0, 0, 1]).collect();
    let (mut v, mut start, mut slices) = (vec![], 0, false);
    for i in at { let u = &d[i + 3..]; if slices && (opens(u) || before(u)) { v.push(&d[start..i]); start = i; slices = false; } slices |= slice(u); }
    v.push(&d[start..]);
    v
}
fn player(d: &[u8]) {
    let mut v = decoder();
    all(&mut v, d);
    let mut all = vec![];
    while let Some(f) = v.frame() { all.push(hash(&f)); }
    drop(v);
    let (mut worst, mut bad, mut seen) = (0, 0, 0);
    for (hold, skip, close) in [(1, 0, 0), (8, 0, 0), (8, 3, 0), (8, 2, 0), (3, 7, 20), (12, 5, 9)] {
        let mut v = Some(decoder());
        let mut q = std::collections::VecDeque::new();
        let (mut n, mut most) = (0, 0);
        let u = units(d);
        let mut turn = |q: &mut std::collections::VecDeque<(usize, std::rc::Rc<Shot>)>| { let (k, f) = q.pop_front().unwrap(); if skip == 0 || k % skip != 0 { seen += 1; if hash(&f) != all[k] { bad += 1; } } most = most.max(alive().0); };
        for (i, a) in u.iter().enumerate() {
            let w = v.as_mut().unwrap();
            w.push(a, i as i64);
            if i + 1 == u.len() { w.drain(); }
            while !w.work(200) {}
            while let Some(f) = w.frame() { q.push_back((n, f)); n += 1; }
            while q.len() > hold { turn(&mut q); }
            // the decoder goes before its pictures do
            if close != 0 && i == close { break; }
        }
        v = None;
        while !q.is_empty() { turn(&mut q); }
        if close == 0 && n != all.len() { println!("{n} pictures of {}", all.len()); bad += 1; }
        if alive().0 != 0 { println!("{} pictures left over", alive().0); bad += 1; }
        worst = worst.max(most);
        let _ = v;
    }
    println!("{} pictures, {seen} looked at, {bad} wrong, at most {worst} at a time", all.len());
    if bad != 0 { std::process::exit(1); }
}
/// Checksums of the three planes of each picture, in the order of the stream (H.265, the messages after a picture)
fn sums(d: &[u8]) -> Vec<[u32; 3]> {
    let at: Vec<usize> = (0..d.len() - 3).filter(|i| d[*i..i + 3] == [0, 0, 1]).collect();
    let mut v = vec![];
    for i in at {
        if d[i + 3] >> 1 & 63 != 40 { continue; }
        let (mut m, mut z) = (vec![], 0);
        for b in d[i + 5..].iter().take(40) { if z >= 2 && *b == 3 { z = 0; continue; } z = if *b == 0 { z + 1 } else { 0 }; m.push(*b); }
        // kind 132, its length, and 2 for a checksum
        if m.len() >= 15 && m[0] == 132 && m[2] == 2 { v.push(std::array::from_fn(|c| u32::from_be_bytes(m[3 + c * 4..7 + c * 4].try_into().unwrap()))); }
    }
    v
}
fn sum(d: &[u8]) {
    let want = sums(d);
    let mut v = decoder();
    v.push(d, 0);
    v.drain();
    let (mut n, mut bad) = (0, 0);
    let (w, h) = v.size().map_or((0, 0), |s| (s.0, s.1));
    // the pictures end where the sequence says, and that can be before the end of a line in memory
    let wide = std::env::args().nth(3).and_then(|w| w.parse().ok()).unwrap_or(w);
    while let Some(f) = v.frame() {
        f.look();
        let got: [u32; 3] = std::array::from_fn(|c| { let k = (c > 0) as usize; let (o, st) = f.plane(c); let mut s = 0u32; for y in 0..h >> k { for x in 0..wide >> k {
            let m = ((x & 255) ^ (y & 255) ^ (x >> 8) ^ (y >> 8)) as u32;
            // both bytes of a sample with more bits
            s = s.wrapping_add(match f.raw.get() { Some(r) => { let v = r.px[o + y * st + x] as u32; (v & 255 ^ m) + (v >> 8 ^ m) } None => f.px[o + y * st + x] as u32 ^ m });
        } } s });
        if want.get(f.id as usize - 1) != Some(&got) { bad += 1; }
        n += 1;
    }
    println!("{n} pictures, {} checksums, {bad} wrong", want.len());
    if bad != 0 || n != want.len() || n == 0 { std::process::exit(1); }
}
/// Packets of VP9 or AV1 that are missing, cut short or damaged. Pictures made from them are wrong too, but there is one for every promise.
fn harmed(d: &[u8]) {
    let mut x = 12345u32;
    let mut any = |n: usize| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x as usize % n.max(1) };
    let (mut n, mut bad, mut wrong) = (0, 0, 0);
    for round in 0..30 {
        let mut v = decoder();
        for u in units(d) {
            let mut u = u.to_vec();
            // the headers are at the beginning, and most of a packet is something else
            if any(6) == 0 { match round % 4 { 0 => continue, 1 => u.truncate(any(u.len())), k => { let i = any(if k == 2 { u.len() } else { 150.min(u.len()) }); u[i] ^= 1 << any(8); } } }
            v.push(&u, 0);
            while !v.work(300) {}
            while let Some(f) = v.frame() { f.look(); n += 1; if f.px.len() != f.bytes() { wrong += 1; } }
        }
        bad += v.bad();
        drop(v);
        if alive().0 != 0 { println!("{} pictures left over", alive().0); wrong += 1; }
    }
    println!("{n} pictures from damaged streams, {bad} broken units, {wrong} wrong");
    if wrong != 0 { std::process::exit(1); }
}
fn lost(d: &[u8]) {
    if packets() { return harmed(d); }
    let at: Vec<usize> = (0..d.len() - 3).filter(|i| d[*i..i + 3] == [0, 0, 1]).collect();
    let nal = |k: usize| &d[at[k]..at.get(k + 1).copied().unwrap_or(d.len())];
    // slices, and those of pictures that no other one is made from
    let all: Vec<usize> = (0..at.len()).filter(|k| slice(&nal(*k)[3..])).collect();
    let free: Vec<usize> = all.iter().copied().filter(|k| spare(&nal(*k)[3..])).collect();
    let decode = |d: &[u8], see: &mut dyn FnMut(&Shot)| -> u32 {
        let mut v = decoder();
        for u in units(d) { v.push(u, 0); while !v.work(300) {} while let Some(f) = v.frame() { f.look(); see(&f); } }
        v.drain();
        while let Some(f) = v.frame() { f.look(); see(&f); }
        v.bad()
    };
    let mut wrong = 0;
    // one slice is missing: one picture differs, and only there
    let mut whole = vec![];
    decode(d, &mut |f| whole.push(f.px.to_vec()));
    let per = all.len() / whole.len().max(1);
    let (mut one, mut worst) = (0, 0);
    for k in free.iter().filter(|_| per > 1).step_by(free.len() / 12 + 1) {
        let (mut n, mut other) = (0, 0);
        decode(&[&d[..at[*k]], &d[at.get(k + 1).copied().unwrap_or(d.len())..]].concat(), &mut |f| { let y = &whole[n]; if f.px[..] != y[..] { other += 1; worst = worst.max((0..f.h).filter(|r| f.px[r * f.w..][..f.w] != y[r * f.w..][..f.w]).count() * 100 / f.h); } n += 1; });
        if n != whole.len() || other > 1 { println!("without unit {k}: {n} pictures, {other} differ"); wrong += 1; }
        one += 1;
    }
    if worst > 100 / per.max(1) + 15 { println!("{worst} % of the lines differ"); wrong += 1; }
    // any harm: missing, cut short, a bit turned over
    let mut x = 12345u32;
    let mut any = |n: usize| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x as usize % n.max(1) };
    let (mut n, mut bad) = (0, 0);
    for round in 0..30 {
        let mut a = vec![];
        for k in 0..at.len() {
            let mut u = nal(k).to_vec();
            if all.contains(&k) && any(6) == 0 { match round % 3 { 0 => continue, 1 => u.truncate(4 + any(u.len() - 4)), _ => { let i = 4 + any(u.len() - 4); if i < u.len() { u[i] ^= 1 << any(8); } } } }
            a.extend(u);
        }
        bad += decode(&a, &mut |_| n += 1);
        if alive().0 != 0 { println!("{} pictures left over", alive().0); wrong += 1; }
    }
    println!("{one} times one slice less: {worst} % of a picture's lines differ; {n} pictures from damaged streams, {bad} broken units, {wrong} wrong");
    if wrong != 0 { std::process::exit(1); }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let d = std::fs::read(&a[1]).unwrap();
    if a.get(2).map_or(false, |x| x == "--lost") { return lost(&d); }
    if a.get(2).map_or(false, |x| x == "--player") { return player(&d); }
    if a.get(2).map_or(false, |x| x == "--sum") { return sum(&d); }
    let mut o = a.get(2).map(|p| std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(p).unwrap()));
    let shown = a.get(3).is_some_and(|x| x == "--shown");
    let mut v = decoder();
    all(&mut v, &d);
    let (mut n, mut spent) = (0, 0u128);
    loop {
        let t = std::time::Instant::now();
        let end = v.work(500);
        // what was not due yet is decoded when it is looked at
        while let Some(f) = v.frame() {
            f.look();
            n += 1;
            if let Some(o) = &mut o {
                let [l, t, w, h] = f.crop;
                // more than 8 bits, or the colours in full size: as they are in the stream
                if let Some(r) = f.raw.get().filter(|_| !shown) {
                    for p in 0..3 { let k = (p > 0 && r.half) as usize; let (at, st) = r.plane(p); for y in t >> k..(t + h + k) >> k { for v in &r.px[at + y * st + (l >> k)..][..(w + k) >> k] { if r.bits > 8 { o.write_all(&v.to_le_bytes()).unwrap(); } else { o.write_all(&[*v as u8]).unwrap(); } } } }
                    continue;
                }
                for p in 0..3 { let k = (p > 0) as usize; let (at, st) = f.plane(p); for y in t >> k..(t + h + k) >> k { o.write_all(&f.px[at + y * st + (l >> k)..][..(w + k) >> k]).unwrap(); } }
            }
        }
        spent += t.elapsed().as_nanos();
        if end { break; }
    }
    println!("{n} pictures, {:.2} ms each, {} broken", spent as f64 / 1e6 / n.max(1) as f64, v.bad());
}
