//! avcenc in.yuv width height rate out.h264 [out.yuv] [fps=30] [gap=0] [cbr] [key=n] [rate=n:bits]: encode raw pictures (4:2:0) and time it.
//! out.yuv is what the encoder thinks that a decoder shows. tests/avcenc.sh compares that with ffmpeg and with our own decoder.
use tinydroid_core::h264::encode::*;
use tinydroid_core::video::Decoder;
use std::io::Write;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (w, h, rate): (usize, usize, u32) = (a[1].parse().unwrap(), a[2].parse().unwrap(), a[3].parse().unwrap());
    let get = |n: &str| a.iter().find_map(|v| v.strip_prefix(n)).map(|v| v.to_string());
    let num = |n: &str, d: f32| get(n).map_or(d, |v| v.parse().unwrap());
    let fps = num("fps=", 30.);
    let d = std::fs::read(&a[0]).unwrap();
    let mut e = Encoder::new(Setup { w, h, rate, fps, gap: num("gap=", 0.) as u32, steady: a.iter().any(|v| v == "cbr"), full: false, bt709: false, sets: true }).unwrap();
    let mut out = std::fs::File::create(&a[4]).unwrap();
    let mut pic = a.get(5).filter(|n| n.ends_with(".yuv")).map(|n| std::io::BufWriter::new(std::fs::File::create(n).unwrap()));
    let (mut time, mut n, mut bytes, mut worst, mut most) = (0., 0, 0, 0f64, 0);
    let (key, change) = (num("key=", -1.) as i32, get("rate=").map(|v| { let (a, b) = v.split_once(':').unwrap(); (a.parse::<usize>().unwrap(), b.parse().unwrap()) }));
    let mut back = Decoder::new();
    let (mut wrong, show) = (0, a.iter().any(|v| v == "-v"));
    let cut = |p: &[u8], st: usize, l: usize, t: usize, w: usize, h: usize, o: &mut Vec<u8>| for y in t..t + h { o.extend(&p[y * st + l..][..w]); };
    for s in d.chunks_exact(w * h * 3 / 2) {
        let mut at = 0;
        for (c, (p, st)) in e.source().into_iter().enumerate() { let (w, h) = if c == 0 { (w, h) } else { (w / 2, h / 2) }; for y in 0..h { p[y * st..][..w].copy_from_slice(&s[at..at + w]); at += w; } }
        if let Some((k, r)) = change { if k == n { e.at_rate(r); } }
        let t = std::time::Instant::now();
        e.begin((n as f64 * 1e6 / fps as f64) as i64, n as i32 == key);
        while !e.work(300) {}
        let (o, k) = e.finish();
        let t = t.elapsed().as_secs_f64() * 1000.;
        if show { println!("{n} {} {} qp {} {t:.1} ms", if k { "key" } else { "" }, o.len(), e.quant()); }
        time += t;
        worst = worst.max(t);
        if n > 0 { most = most.max(o.len()); }
        n += 1;
        bytes += o.len();
        out.write_all(&o).unwrap();
        if let Some(f) = &mut pic {
            let take = |f: &tinydroid_core::video::Frame| { let mut o = vec![]; for c in 0..3 { let (b, st) = f.plane(c); let k = (c > 0) as usize; cut(&f.px[b..], st, 0, 0, w >> k, h >> k, &mut o); } o };
            let mine = take(e.result());
            f.write_all(&mine).unwrap();
            back.push(&o, 0);
            match back.frame() { Some(p) => { p.look(); if take(p.frame()) != mine { wrong += 1; } } None => wrong += 1 }
        }
    }
    println!("{n} pictures, {:.0} kbit/s, {:.2} ms each, at most {worst:.1}; the greatest but the first {most}; {wrong} different in our decoder", bytes as f64 * 8. * fps as f64 / n as f64 / 1000., time / n as f64);
    if wrong > 0 || back.bad() > 0 { std::process::exit(1); }
}
