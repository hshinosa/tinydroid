//! pdf in.pdf <dots per inch> <out> [<page>]: draws all pages, or this one, with the reader of PdfRenderer, as <out>-1.ppm and so on, and says how long each one takes.
//! tests/pdf.sh compares them with those of other readers. TINYDROID_FONTS: where the fonts of the system are (image/system/fonts); TINYDROID_MORE: one for all characters that they do not have
use std::rc::Rc;
use tinydroid_core::gfx::{canvas::Target, font::Font, geom::{IRect, Matrix}, paint::Fmt};
use tinydroid_core::pdf::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = std::env::var("TINYDROID_FONTS").unwrap_or("image/system/fonts".into());
    let own = FILES.iter().enumerate().map(|(i, n)| std::fs::read(format!("{dir}/{n}")).ok().and_then(|d| Font::open(Vec::leak(d), 0, n, i as u32)).map(Rc::new)).collect();
    let fonts = Fonts { own, more: { let f = std::env::var("TINYDROID_MORE").ok().and_then(|p| Font::open(Vec::leak(std::fs::read(&p).ok()?), 0, "more", 99)).map(Rc::new); Box::new(move |_| f.clone()) } };
    let doc = match Doc::open(Bytes::Own(std::fs::read(&a[1]).unwrap())) { Ok(d) => d, Err(e) => { println!("not opened: {e:?}"); std::process::exit(1) } };
    let z = a[2].parse::<f32>().unwrap() / 72.;
    let one = a.get(4).map(|n| n.parse::<usize>().unwrap());
    for i in 0..doc.pages.len() {
        if one.is_some_and(|n| n != i + 1) { continue; }
        let t = std::time::Instant::now();
        let Some(p) = Page::of(&doc, i) else { println!("no page {}", i + 1); continue };
        // like pdftoppm
        let (w, h) = ((p.w * z).ceil() as i32, (p.h * z).ceil() as i32);
        let mut px = vec![255u8; (w * h * 4) as usize];
        p.draw(&doc, &fonts, Target { p: px.as_mut_ptr(), w, h, stride: w as usize * 4, fmt: Fmt::Rgba }, IRect::new(0, 0, w, h), &Matrix::scale(z, z));
        println!("page {} {w}x{h} {:.1} ms", i + 1, t.elapsed().as_secs_f64() * 1000.);
        let mut o = format!("P6 {w} {h} 255\n").into_bytes();
        o.extend(px.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]));
        std::fs::write(format!("{}-{}.ppm", a[3], i + 1), o).unwrap();
    }
}
