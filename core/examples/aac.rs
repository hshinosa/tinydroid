//! aac in.m4a [out.pcm]: decode the sound of an MP4 file, or of an .aac file with headers of its own (ADTS), and time it. tests/aac.sh compares the result with ffmpeg's.
//! aac a.pcm b.pcm --like CHANNELS: how much they are the same, in dB.
use std::io::Write;
use tinydroid_core::sound::{lc::Aac, open};
fn like(a: &str, b: &str, ch: usize) {
    let read = |p: &str| -> Vec<f32> { std::fs::read(p).unwrap().chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32).collect() };
    let (x, y) = (read(a), read(b));
    let n = x.len().min(y.len()) / ch;
    let (mut l, mut e) = (0f64, 1f64);
    for i in 0..n * ch { l += (y[i] * y[i]) as f64; e += ((x[i] - y[i]) * (x[i] - y[i])) as f64; }
    println!("{:.1} dB, {} and {} samples", 10. * (l / e).log10(), x.len() / ch, y.len() / ch);
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    if let Some(i) = a.iter().position(|x| x == "--like") { return like(&a[1], &a[2], a[i + 1].parse().unwrap()); }
    let d = std::fs::read(&a[1]).unwrap();
    let most = if a.iter().any(|x| x == "--two") { 2 } else { 8 };
    let mut all: Vec<i16> = vec![];
    let t = std::time::Instant::now();
    let (rate, ch, bad);
    if let Some((_, c, s)) = tinydroid_core::fw::media::packets(&d, false) {
        let mut a = Aac::with(&c, most).expect("no decoder for this");
        let (mut o, mut n) = (vec![0i16; 2048 * 8], 0);
        // as a player does it: the first ones say what the sound is like, and then it stays so
        for p in s.iter().take(4) { if !a.sure() { a.decode(p, &mut o); } }
        a.pin();
        a.reset();
        for p in s { let k = a.decode(p, &mut o); n += (k == 0) as u32; all.extend(&o[..k]); }
        (rate, ch, bad) = (a.rate, a.ch, n);
    } else {
        let mut s = &d[..];
        let mut a = open(&mut s, d.len() as u64).expect("no sound in this");
        while a.next(&mut s, &mut all) {}
        (rate, ch, bad) = (a.info().rate, a.info().ch, 0);
    }
    let ms = t.elapsed().as_secs_f64() * 1000.;
    println!("{rate} Hz, {ch} channels, {} samples, {bad} broken packets, {:.2} ms for a second", all.len() / ch as usize, ms / (all.len() as f64 / ch as f64 / rate as f64));
    if let Some(p) = a.get(2).filter(|p| !p.starts_with("--")) { let mut f = std::io::BufWriter::new(std::fs::File::create(p).unwrap()); for v in all { f.write_all(&v.to_le_bytes()).unwrap(); } }
}
