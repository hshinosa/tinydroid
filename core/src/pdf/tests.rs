use super::*;
use crate::gfx::canvas::Target;
use crate::gfx::geom::{IRect, Matrix};
use crate::gfx::paint::Fmt;

fn none() -> Fonts { Fonts { own: vec![], more: Box::new(|_| None) } }
/// Objects from the number 3 on; the first one is the page
fn file(objs: &[&str]) -> Vec<u8> {
    let mut d = b"%PDF-1.4\n".to_vec();
    let mut at = vec![];
    for (i, o) in ["<</Type/Catalog/Pages 2 0 R>>", "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 100 50]>>"].iter().chain(objs).enumerate() { at.push(d.len()); d.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes()); }
    let x = d.len();
    d.extend(format!("xref\n0 {}\n0000000000 65535 f \n{}trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{x}\n%%EOF", at.len() + 1, at.iter().map(|a| format!("{a:010} 00000 n \n")).collect::<String>(), at.len() + 1).bytes());
    d
}
fn stream(head: &str, d: &str) -> String { format!("<<{head}/Length {}>>stream\n{d}\nendstream", d.len()) }
/// The first page, a pixel for each point unless `m` says something else, on white
fn draw(d: &[u8], m: &Matrix) -> Option<(usize, usize, Vec<u8>)> {
    let doc = Doc::open(Bytes::Own(d.to_vec())).ok()?;
    let p = Page::of(&doc, 0)?;
    let (w, h) = ((p.w as usize).clamp(1, 300), (p.h as usize).clamp(1, 300));
    let mut px = vec![255u8; w * h * 4];
    p.draw(&doc, &none(), Target { p: px.as_mut_ptr(), w: w as i32, h: h as i32, stride: w * 4, fmt: Fmt::Rgba }, IRect::new(0, 0, w as i32, h as i32), m);
    Some((w, h, px))
}
fn at(p: &(usize, usize, Vec<u8>), x: usize, y: usize) -> [u8; 3] { p.2[(y * p.0 + x) * 4..][..3].try_into().unwrap() }
const PAGE: &str = "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources<</XObject<</I 5 0 R>>/ExtGState<</H<</ca .5>>/M<</BM/Multiply>>>>>>>>";

#[test]
fn pdf_page() {
    let c = stream("", "1 0 0 rg 10 10 30 20 re f q 1 0 0 1 50 0 cm 0 0 1 rg 0 0 10 10 re f Q /H gs 0 g 20 20 10 5 re f");
    let p = draw(&file(&[PAGE, &c]), &Matrix::ID).unwrap();
    assert_eq!((p.0, p.1), (100, 50));
    // y goes up in the file
    assert_eq!([at(&p, 11, 39), at(&p, 11, 41), at(&p, 39, 21), at(&p, 40, 21), at(&p, 51, 49), at(&p, 1, 49)], [[255, 0, 0], [255; 3], [255, 0, 0], [255; 3], [0, 0, 255], [255; 3]]);
    assert!((126..=129).contains(&at(&p, 25, 27)[0]));
    // turned, and only a part of the paper
    let turned = PAGE.replace("/Contents", "/Rotate 90/CropBox[0 0 50 50]/Contents");
    let p = draw(&file(&[&turned, &c]), &Matrix::ID).unwrap();
    assert_eq!((p.0, p.1, at(&p, 11, 11), at(&p, 9, 11), at(&p, 29, 39), at(&p, 29, 41)), (50, 50, [255, 0, 0], [255; 3], [255, 0, 0], [255; 3]));
    // as an app wants it: twice as large, and somewhere else
    let p = draw(&file(&[PAGE, &c]), &Matrix::translate(-20., -40.).mul(&Matrix::scale(2., 2.))).unwrap();
    assert_eq!([at(&p, 1, 1), at(&p, 59, 1), at(&p, 61, 1)], [[255, 0, 0], [255, 0, 0], [255; 3]]);
}
/// Round points: dashes without a length, the first one where the line begins
#[test]
fn pdf_dots() {
    let p = draw(&file(&[PAGE, &stream("", "1 J 8 w [0 20] 0 d 20 25 m 95 25 l S")]), &Matrix::ID).unwrap();
    assert_eq!([20, 30, 40, 50, 80].map(|x| at(&p, x, 25)[0]), [0, 255, 0, 255, 0]);
}
#[test]
fn pdf_picture() {
    let c = stream("", "q 20 0 0 20 10 10 cm /I Do Q /M gs 0 1 0 rg 0 0 20 50 re f");
    let i = stream("/Type/XObject/Subtype/Image/Width 2/Height 2/BitsPerComponent 8/ColorSpace/DeviceRGB/Filter/ASCIIHexDecode", "ff0000 00ff00 0000ff ffffff>");
    let p = draw(&file(&[PAGE, &c, &i]), &Matrix::ID).unwrap();
    // the left half is multiplied by green
    assert_eq!([at(&p, 12, 22), at(&p, 28, 22), at(&p, 12, 38), at(&p, 28, 38), at(&p, 31, 22), at(&p, 2, 2)], [[0; 3], [0, 255, 0], [0; 3], [255; 3], [255; 3], [0, 255, 0]]);
}
/// Whoever wrote it, the pages are found: without a table, with a wrong one, with things in front of it.
#[test]
fn pdf_damaged_tables() {
    let good = file(&[PAGE, &stream("", "0 0 100 50 re f")]);
    let s = String::from_utf8(good.clone()).unwrap();
    for (n, t) in [("as it is", s.clone()), ("cut off", s[..s.find("xref").unwrap()].into()), ("moved", s.replace("%PDF-1.4\n", "%PDF-1.4\n% and a few more words that moved everything\n")), ("in front", format!("xx\n{s}")), ("no end", s.replace("startxref", "")), ("length", s.replace("/Length 15", "/Length 999"))] {
        assert_eq!(draw(t.as_bytes(), &Matrix::ID).map(|p| at(&p, 50, 25)), Some([0; 3]), "{n}");
    }
    assert_eq!(Doc::open(Bytes::Own(b"no such thing".to_vec())).err(), Some(Bad::Damaged));
    assert_eq!(Doc::open(Bytes::Own(b"%PDF-1.4\nand nothing else".to_vec())).err(), Some(Bad::Damaged));
}
/// Things that lead to themselves, and numbers that nobody needs: it ends, and soon.
#[test]
fn pdf_endless() {
    let t = std::time::Instant::now();
    let huge = "/Type/XObject/Subtype/Image/Width 65536/Height 65536/BitsPerComponent 16/ColorSpace/DeviceCMYK";
    for (n, page, c, x) in [
        ("a form in itself", PAGE.into(), stream("", "/I Do"), stream("/Type/XObject/Subtype/Form/BBox[0 0 100 50]/Resources<</XObject<</I 5 0 R>>>>", "/I Do /I Do /I Do /I Do 0 0 1 1 re f")),
        ("a pattern in itself", PAGE.replace("/XObject", "/Pattern<</P 5 0 R>>/XObject"), stream("", "/Pattern cs /P scn 0 0 100 50 re f"), stream("/PatternType 1/PaintType 1/TilingType 1/BBox[0 0 1 1]/XStep .0001/YStep .0001/Resources<</Pattern<</P 5 0 R>>>>", "/Pattern cs /P scn 0 0 100 50 re f")),
        ("a page without an end", PAGE.replace("4 0 R", "3 0 R").replace("2 0 R", "3 0 R"), stream("", ""), String::new()),
        ("an enormous picture", PAGE.into(), stream("", "100 0 0 100 0 0 cm /I Do /I Do /I Do"), stream(huge, "")),
        ("numbers", PAGE.into(), stream("", "1e38 0 0 1e38 1e38 -1e38 cm 1e38 w [1e-30] 0 d 0 0 m 1e30 1e38 l 9 9 9 9 -1e38 1e38 c S 1e-38 0 0 1e-38 0 0 cm 0 0 1 1 re B* /I Do"), stream(huge, "")),
        ("dashes", PAGE.into(), stream("", "[.0001 .0001] 0 d 0 0 m 1e6 1e6 l S 1e6 0 l S"), String::new()),
        ("brackets", PAGE.into(), stream("", &"[".repeat(100_000)), "<<".repeat(100_000)),
    ] { let _ = draw(&file(&[&page, &c, &x]), &Matrix::scale(1., 1.)); println!("{n}: {:?}", t.elapsed()); }
    assert!(t.elapsed().as_secs() < 20);
}
#[test]
fn pdf_blank_password() {
    // what a program with another name made of an empty page with one rectangle: AES with 256 bits, and no word for those who read
    let d = include_bytes!("locked.pdf");
    let p = draw(d, &Matrix::ID).unwrap();
    assert_eq!((at(&p, 15, 35), at(&p, 5, 35)), ([255, 0, 0], [255; 3]));
}
/// All files of a folder (TINYDROID_PDFS), damaged in many ways: nothing panics, and nothing takes long. TINYDROID_ROUNDS: how often each one
#[test]
#[ignore]
fn pdf_fuzz() {
    let mut r = 0x1234_5678_9abc_def0u64;
    let mut next = || { r ^= r << 13; r ^= r >> 7; r ^= r << 17; r as usize };
    let rounds = std::env::var("TINYDROID_ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(10);
    let (mut n, mut worst) = (0, (std::time::Duration::ZERO, String::new()));
    let mut all: Vec<_> = std::fs::read_dir(std::env::var("TINYDROID_PDFS").unwrap()).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "pdf")).collect();
    all.sort();
    for f in all {
        let d = std::fs::read(&f).unwrap();
        if d.len() > 400_000 { continue; }
        for k in 0..rounds {
            let mut e = d.clone();
            for _ in 0..1 + next() % 20 {
                if e.len() < 20 { break; }
                let i = next() % e.len();
                match next() % 6 {
                    0 => e[i] = next() as u8, 1 => e[i] ^= 1 << (next() % 8), 2 => { let n = next() % 40; e.drain(i..(i + n).min(d.len()).min(e.len()).max(i)); }
                    3 => { let j = next() % e.len(); let n = (next() % 200).min(e.len() - i.max(j)); let c = e[j..j + n].to_vec(); e[i..i + n].copy_from_slice(&c); }
                    // a number becomes another one
                    4 => { if let Some(p) = e[i..].iter().position(|b| b.is_ascii_digit()) { e[i + p] = b'0' + (next() % 10) as u8; if next() % 4 == 0 { e.splice(i + p..i + p, *b"99999"); } } }
                    _ => if next() % 8 == 0 { e.truncate(i) } else { e[i] = b"0<>[]()/ -%"[next() % 11] },
                }
            }
            let t = std::time::Instant::now();
            let g = e.clone();
            if std::panic::catch_unwind(move || { let _ = draw(&g, &Matrix::ID); }).is_err() { let p = std::env::temp_dir().join("tinydroid-pdf-panic.pdf"); std::fs::write(&p, &e).unwrap(); panic!("{} round {k}: see {}", f.display(), p.display()); }
            n += 1;
            if t.elapsed() > worst.0 { worst = (t.elapsed(), format!("{} round {k}", f.display())); if worst.0.as_secs() > 5 { std::fs::write(std::env::temp_dir().join("tinydroid-pdf-slow.pdf"), &e).unwrap(); } }
        }
    }
    println!("{n} files, the slowest one took {:?}: {}", worst.0, worst.1);
}
