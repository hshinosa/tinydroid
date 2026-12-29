//! `--gl check`: does the graphics card of this computer draw what the processor draws, and how long does a picture take on its way back? For whoever has a computer that we do not have.
use tinydroid_core::gl::{self, api, host, scenes, tex::F, Context, Surface, SurfaceRc};

struct Own(Box<Context>, SurfaceRc);
impl scenes::Calls for Own { fn call(&mut self, n: &str, i: &[i64], f: &[f32]) -> u64 { let Some(k) = api::find(n) else { panic!("no {n}") }; let mut a = api::A::default(); for (o, v) in a.i.iter_mut().zip(i) { *o = *v as u64; } a.f[..f.len()].copy_from_slice(f); api::call(&mut self.0, k, &a) } }
fn own(ver: u8, w: i32, h: i32, card: bool) -> Option<Own> {
    let s = std::rc::Rc::new(std::cell::UnsafeCell::new(Surface::new(w, h, F::Rgba8, true, true)));
    let mut c = Box::new(Context::new(ver, None));
    if card { if let Some(m) = host::join(&mut c, None, || crate::os::gl::open(host::desktop())) { println!("{m}"); } if c.gpu.is_none() { return None; } }
    c.attach(Some(s.clone()), Some(s.clone()));
    Some(Own(c, s))
}
/// The number of things that were not as they should be
pub fn run() -> i32 {
    host::way("gpu");
    let mut bad = 0;
    let n = scenes::SIZE as i32;
    for (name, ver, f, _) in scenes::SCENES.iter().filter(|s| s.1 > 1) {
        let mut p = vec![];
        for card in [false, true] {
            let Some(mut o) = own(*ver, n, n, card) else { println!("FAILED: there is no graphics card that could draw"); return 1; };
            // a shader that does not become a program ends the scene
            let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&mut o))).is_ok();
            let mut v = vec![0u8; (n * n * 4) as usize];
            scenes::Calls::call(&mut o, "glReadPixels", &[0, 0, n as i64, n as i64, 0x1908, 0x1401, v.as_mut_ptr() as i64], &[]);
            p.push((v, ok, scenes::Calls::call(&mut o, "glGetError", &[], &[])));
        }
        let d: Vec<i32> = p[0].0.chunks(4).zip(p[1].0.chunks(4)).map(|(a, b)| (0..4).map(|k| (a[k] as i32 - b[k] as i32).abs()).max().unwrap()).collect();
        let (some, far) = (d.iter().filter(|d| **d > 2).count(), d.iter().filter(|d| **d > 24).count());
        // edges may lie a pixel apart, and no two cards mix colours alike
        let ok = p[1].1 && p[1].2 == 0 && far * 25 < d.len();
        bad += !ok as i32;
        println!("{}: {name}: {some} of {} pixels differ by more than 2, {far} by more than 24, at most {}; error {:x}", if ok { "ok" } else { "FAILED" }, d.len(), d.iter().max().unwrap(), p[1].2);
    }
    #[cfg(target_os = "macos")]
    match crate::os::mac::glass::through() { Ok(()) => println!("ok: a surface goes through a port"), Err(e) => { bad += 1; println!("FAILED: a surface does not go through a port: {e}"); } }
    // what a phone in a window of a Mac has
    let (w, h) = (900, 1600);
    let Some(mut o) = own(3, w, h, true) else { return bad + 1 };
    for l in host::measure(&mut o.0, &o.1) { println!("{l}"); }
    println!("{bad} things are wrong, {} scenes", scenes::SCENES.iter().filter(|s| s.1 > 1).count());
    let _ = gl::surf(&o.1);
    bad
}
