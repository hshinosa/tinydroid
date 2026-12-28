//! Where this Mac is, for the page in the window (window.js has a `navigator.geolocation` that asks here): CoreLocation, which asks the user of the Mac once whether Tinydroid may know it.
use super::objc::*;
use super::window::js;
use std::ffi::CStr;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::OnceLock;

/// The one that finds it; made when somebody wants to know for the first time
static WHO: OnceLock<usize> = OnceLock::new();
/// Does anybody want to know now?
static WANTED: AtomicBool = AtomicBool::new(false);
/// What the user of the Mac has said: 0 nothing yet, 1 and 2 no, 3 and 4 yes
unsafe fn may(m: Id) -> i32 { if knows(m, c"authorizationStatus") { send!(m, c"authorizationStatus"; i32) } else { send!(class(c"CLLocationManager"), c"authorizationStatus"; i32) } }
/// "on", "fine" with whatever finds it best, or "off"
pub fn ask(how: &str) {
    WANTED.store(how != "off", Relaxed);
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
        eprintln!("location: wanted, permission {}", may(m));
        // kCLLocationAccuracyBest, and a hundred metres
        send!(m, c"setDesiredAccuracy:", if how == "fine" { -1. } else { 100. } => f64; ());
        go(m);
    }
}
/// The question of macOS, if nobody has answered it, and the search. Both can be asked for again at any time, so that whoever changes something in the settings does not have to start Tinydroid anew.
unsafe fn go(m: Id) {
    if may(m) == 0 && knows(m, c"requestWhenInUseAuthorization") { send!(m, c"requestWhenInUseAuthorization"; ()); }
    send!(m, c"startUpdatingLocation"; ());
}
const METHODS: &[(&CStr, *const (), &CStr)] = &[(c"locationManager:didUpdateLocations:", at as *const (), c"v@:@@"), (c"locationManager:didFailWithError:", lost as *const (), c"v@:@@"), (c"locationManagerDidChangeAuthorization:", said as *const (), c"v@:@")];
/// The user has answered, or has changed it in the settings. It also comes once when the manager is made, with what holds then.
extern "C" fn said(_: Id, _: Id, m: Id) {
    unsafe {
        eprintln!("location: permission is {} now", may(m));
        if WANTED.load(Relaxed) && !matches!(may(m), 1 | 2) { go(m); }
    }
}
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
/// It goes on looking after all errors but kCLErrorDenied, which is 1. That one has three reasons: the user has said no; Location Services are turned off for the whole Mac, then macOS puts no
/// question at all and nobody has refused anything; or the question is still open, then whoever gave up now would take it away. What is turned on may take a while to find out, so Apple wants
/// that asked on another thread.
extern "C" fn lost(_: Id, _: Id, m: Id, e: Id) {
    unsafe {
        let code = send!(e, c"code"; isize);
        eprintln!("location: {} {code}, {}, permission {}", string(send!(e, c"domain")), string(send!(e, c"localizedDescription")), may(m));
        if code != 1 { return js("tiny.lost(2)"); }
        std::thread::spawn(|| {
            let on = send!(class(c"CLLocationManager"), c"locationServicesEnabled"; i8) != 0;
            soon(move || {
                let Some(&m) = WHO.get() else { return };
                let may = may(m as Id);
                eprintln!("location: services {}, permission {may}", if on { "on" } else { "off" });
                if !WANTED.load(Relaxed) || on && !matches!(may, 1 | 2) { return; }
                // (the next one who asks begins anew)
                send!(m as Id, c"stopUpdatingLocation"; ());
                // PERMISSION_DENIED only if somebody has refused it, otherwise POSITION_UNAVAILABLE
                js(&format!("tiny.refused({on}); tiny.lost({})", if on { 1 } else { 2 }));
            });
        });
    }
}
