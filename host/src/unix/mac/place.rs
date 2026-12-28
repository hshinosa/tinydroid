//! Where this Mac is, for the page in the window (window.js has a `navigator.geolocation` that asks here): CoreLocation, which asks the user of the Mac once whether Tinydroid may know it.
use super::objc::*;
use super::window::js;
use std::ffi::CStr;
use std::sync::OnceLock;

/// The one that finds it, and whom it tells; made when somebody wants to know for the first time
static WHO: OnceLock<usize> = OnceLock::new();
/// "on", "fine" with whatever finds it best, or "off"
pub fn ask(how: &str) {
    if how == "off" && WHO.get().is_none() { return; }
    unsafe {
        let m = *WHO.get_or_init(|| {
            if !load("CoreLocation") { return 0; }
            let me = send!(send!(make(c"TinydroidPlace", METHODS), c"alloc"), c"init");
            let m = new(c"CLLocationManager");
            send!(m, c"setDelegate:", me => Id; ());
            m as usize
        }) as Id;
        if m.is_null() { return js("tiny.lost(2)"); }
        if how == "off" { send!(m, c"stopUpdatingLocation"; ()); return; }
        // kCLLocationAccuracyBest, and a hundred metres
        send!(m, c"setDesiredAccuracy:", if how == "fine" { -1. } else { 100. } => f64; ());
        if knows(m, c"requestWhenInUseAuthorization") { send!(m, c"requestWhenInUseAuthorization"; ()); }
        send!(m, c"startUpdatingLocation"; ());
    }
}
const METHODS: &[(&CStr, *const (), &CStr)] = &[(c"locationManager:didUpdateLocations:", at as *const (), c"v@:@@"), (c"locationManager:didFailWithError:", lost as *const (), c"v@:@@")];
extern "C" fn at(_: Id, _: Id, _: Id, l: Id) {
    unsafe {
        let l = send!(l, c"lastObject");
        if l.is_null() { return; }
        let p = send!(l, c"coordinate"; Point);
        let f = |s: &'static CStr| { let f: unsafe extern "C" fn(Id, Id) -> f64 = std::mem::transmute(calls().send); f(l, sel(s)) };
        // less than nothing: it does not know
        let some = |v: f64, sure: bool| if sure { v.to_string() } else { "null".into() };
        let (up, speed, course) = (f(c"verticalAccuracy"), f(c"speed"), f(c"course"));
        let t = send!(send!(l, c"timestamp"), c"timeIntervalSince1970"; f64);
        js(&format!("tiny.place({}, {}, {}, {}, {}, {}, {}, {})", p.x, p.y, f(c"horizontalAccuracy"), some(f(c"altitude"), up > 0.), some(up, up > 0.), some(speed, speed >= 0.), some(course, course >= 0.), (t * 1000.).round()));
    }
}
/// kCLErrorDenied is 1, and so is PERMISSION_DENIED; it goes on looking after all others.
extern "C" fn lost(_: Id, _: Id, _: Id, e: Id) { js(&format!("tiny.lost({})", if unsafe { send!(e, c"code"; isize) } == 1 { 1 } else { 2 })) }
