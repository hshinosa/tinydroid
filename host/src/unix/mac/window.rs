//! Tinydroid.app: a window of its own on a Mac, without a browser. The window belongs to a process that does nothing else, and shows the page of `--serve` with the WebKit of the system
//! (window.js says what is different in there). The device is another process, started by this one: it goes on as it does without a window, and may replace itself by the next app (`again`),
//! after which macOS would have closed any window that it had. docs/architecture.md has more about that. Everything here happens on the main thread, so the state is static.
use super::objc::*;
use super::{blue, glass, note, place};
use crate::{os, Opt};
use std::ffi::CStr;
use std::os::fd::AsRawFd;
use std::sync::atomic::*;
use std::time::Instant;
use tinydroid_core::{lang, tr};

struct State {
    me: Id, app: Id, wnd: Id, web: Id, port: u16, /* where the page asks; the device gets it, and the next one if that breaks */ door: i32, /* what the device is started with */ args: Vec<String>, data: String, langs: Vec<(&'static str, String)>,
    /// the process of the device, 0 without one; when it was started; it has broken a moment ago already
    pid: i32, since: Option<Instant>, fell: bool,
    /// the device is to end and to begin anew
    again: bool,
    /// the size of the device, points of the window for one of its pixels, and when nobody has chosen that yet
    dev: (i32, i32), zoom: f64, fresh: bool,
    /// the page is there, and what it is to be told when it is
    up: bool, wait: Vec<String>, net: bool, fps: u32, /* the command line has the size of the screen; its density */ fixed: bool, dots: bool, /* the page has a panel for how the device is held */ tilt: bool, clip: Option<std::time::SystemTime>, shot: String,
}
static mut S: State = State { me: NIL, app: NIL, wnd: NIL, web: NIL, port: 0, door: -1, args: vec![], data: String::new(), langs: vec![], pid: 0, since: None, fell: false, again: false, dev: (0, 0), zoom: 0., fresh: true, up: false, wait: vec![], net: true, fps: 0, fixed: false, dots: false, tilt: false, clip: None, shot: String::new() };
#[allow(static_mut_refs)]
fn s() -> &'static mut State { unsafe { &mut S } }

/// The folder `Contents` of the Tinydroid.app that this program lies in
pub fn bundle() -> Option<std::path::PathBuf> { let p = std::env::current_exe().ok()?; let p = p.canonicalize().unwrap_or(p); let c = p.parent()?.parent()?; (p.parent()?.ends_with("Contents/MacOS") && c.parent()?.extension().is_some_and(|x| x == "app")).then(|| c.to_path_buf()) }
/// Where apps and their data are: beside the program it is as on Linux, but nothing may be written into a Tinydroid.app
pub fn storage() -> Option<String> { bundle()?; Some(format!("{}/Library/Application Support/Tinydroid", std::env::var("HOME").ok().filter(|h| h.starts_with('/'))?)) }

/// The window, until somebody closes it. `args`: what this program was started with, which the device gets as well
pub fn run(o: &mut Opt, args: &[String]) -> ! {
    for l in ["Foundation", "AppKit", "WebKit"] { if !load(l) { eprintln!("macOS has no {l}"); std::process::exit(1); } }
    let t = s();
    unsafe {
        let _pool = new(c"NSAutoreleasePool");
        t.langs = languages();
        let of = |k: &str| t.langs.iter().find(|l| l.0 == k).map_or(String::new(), |l| l.1.clone());
        let set = crate::disk::text(format!("{}/data/system/prefs", o.data)).unwrap_or_default();
        lang::speak(&o.speaks.clone().or_else(|| set.lines().find_map(|l| l.strip_prefix("languages=")).map(String::from)).unwrap_or_else(|| of("LANGUAGE").replace(':', ",")));
        t.app = send!(class(c"NSApplication"), c"sharedApplication");
        // macOS starts a Tinydroid.app once by itself, but there may be a copy of it somewhere else
        if let Some(id) = Some(send!(send!(class(c"NSBundle"), c"mainBundle"), c"bundleIdentifier")).filter(|i| !i.is_null()) {
            for a in list(send!(class(c"NSRunningApplication"), c"runningApplicationsWithBundleIdentifier:", id => Id)) { if send!(a, c"processIdentifier"; i32) != std::process::id() as i32 { send!(a, c"activateWithOptions:", 3 => usize; i8); std::process::exit(0); } }
        }
        send!(t.app, c"setActivationPolicy:", 0 => isize; i8);
        t.data = std::path::absolute(&o.data).map_or(o.data.clone(), |p| p.to_string_lossy().into_owned());
        if let Err(e) = std::fs::create_dir_all(format!("{}/data/app", t.data)) { alert(tr!("Tinydroid can't start."), &format!("{}: {e}", t.data)); std::process::exit(1); }
        // what goes wrong here nobody would see, as the Finder shows no output
        if bundle().is_some() && libc::isatty(2) == 0 { if let Ok(f) = std::fs::File::create(format!("{}/window.log", t.data)) { libc::dup2(f.as_raw_fd(), 2); } }
        t.net = crate::disk::text(format!("{}/network", t.data)).map_or(true, |s| s.trim() != "0");
        // this process keeps the door open: a page finds it whether the device is there already or not
        let l = match std::net::TcpListener::bind(("127.0.0.1", 0)) { Ok(l) => l, Err(e) => { alert(tr!("Tinydroid can't start."), &e.to_string()); std::process::exit(1) } };
        t.port = l.local_addr().map_or(0, |a| a.port());
        t.door = l.as_raw_fd();
        os::inherit(t.door);
        std::mem::forget(l);
        let has = |k: &str| args.iter().any(|a| a == k);
        let mut a = args.iter();
        while let Some(x) = a.next() { match x.as_str() { "--shot" => t.shot = a.next().cloned().unwrap_or_default(), "--data" | "--serve" | "--under" | "--fds" => { a.next(); } "--net" => {} _ => t.args.push(x.clone()) } }
        t.args.extend(["--data".into(), t.data.clone()]);
        if !has("--adb") && !has("--no-adb") { t.args.push("--adb".into()); }
        (t.fixed, t.dots) = (has("--size"), has("--dpi"));
        if t.fixed { t.dev = (o.cfg.w, o.cfg.h); }
        screen();
        t.me = send!(send!(make(c"TinydroidWindow", METHODS), c"alloc"), c"init");
        // a key that is held down repeats, as games want it, instead of offering accents
        let set = send!(class(c"NSDictionary"), c"dictionaryWithObject:forKey:", yes(false) => Id, text("ApplePressAndHoldEnabled") => Id);
        send!(send!(class(c"NSUserDefaults"), c"standardUserDefaults"), c"registerDefaults:", set => Id; ());
        send!(class(c"NSWindow"), c"setAllowsAutomaticWindowTabbing:", 0 => i8; ());
        send!(t.app, c"setDelegate:", t.me => Id; ());
        bar();
        send!(t.app, c"run"; ());
    }
    std::process::exit(0)
}
/// The languages of the user, as a terminal has them in its variables: a program that the Finder starts gets none
unsafe fn languages() -> Vec<(&'static str, String)> {
    let v: Vec<String> = list(send!(class(c"NSLocale"), c"preferredLanguages")).into_iter().map(|l| string(l)).filter(|l| !l.is_empty()).collect();
    let here = string(send!(send!(class(c"NSLocale"), c"currentLocale"), c"localeIdentifier")).split('@').next().unwrap_or("").to_string();
    let Some(first) = v.first() else { return vec![] };
    let v = vec![("LANG", format!("{}.UTF-8", first.replace('-', "_"))), ("LANGUAGE", v.join(":")), ("LC_TIME", format!("{}.UTF-8", here.replace('-', "_")))];
    v.into_iter().filter(|x| std::env::var_os("LC_ALL").is_none() || x.0 == "LANGUAGE").collect()
}
/// The biggest usual screen that fits on this one without scaling: width, height, dots per inch. (On a Retina screen that is about as big as a phone, with twice the pixels.)
unsafe fn fit() -> (i32, i32, i32) {
    let m = send!(class(c"NSScreen"), c"mainScreen");
    if m.is_null() { return (720, 1280, 320); }
    let (a, k) = (rect(m, c"visibleFrame"), send!(m, c"backingScaleFactor"; f64));
    [(900, 1600, 400), (720, 1280, 320), (600, 1066, 266), (540, 960, 240), (480, 854, 213)].into_iter().find(|s| s.0 as f64 <= a.w * k && s.1 as f64 <= (a.h - 28.) * k).unwrap_or((432, 768, 192))
}

/// The screen that somebody has chosen in Settings (`Setelan.screen`, with the same limits), as "1080x2316x450". It may be bigger than this one: then the window shows it smaller.
fn chosen(prefs: &str) -> Option<(i32, i32, i32)> {
    let v: Vec<i32> = prefs.lines().find_map(|l| l.strip_prefix("screen="))?.trim().split('x').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    let &[w, h, d] = &v[..] else { return None };
    (w >= 320 && w <= h && h <= 4096 && h <= w * 3 && (120..=800).contains(&d) && w * 160 / d >= 240).then_some((w, h, d))
}
/// The screen for the next start of the device, unless the command line has one
unsafe fn screen() {
    let t = s();
    if t.fixed { return; }
    let (w, h, d) = chosen(&crate::disk::text(format!("{}/data/system/prefs", t.data)).unwrap_or_default()).unwrap_or_else(|| fit());
    let mut put = |k: &str, v: String| match t.args.iter().position(|a| a == k) { Some(i) => t.args[i + 1] = v, None => t.args.extend([k.into(), v]) };
    put("--size", format!("{w}x{h}"));
    if !t.dots { put("--dpi", d.to_string()); }
    // (the window takes its new shape when the device says that it has it)
    if t.wnd.is_null() { t.dev = (w, h); }
}

// ---- the device ----
/// Start it. `say`: what it tells its user first
fn start(say: Option<String>) {
    use std::process::{Command, Stdio};
    let t = s();
    let log = |new: bool| std::fs::OpenOptions::new().create(true).write(true).truncate(new).append(!new).open(format!("{}/tinydroid.log", t.data)).map_or(Stdio::null(), Stdio::from);
    let mut c = match std::env::current_exe() { Ok(p) => Command::new(p), Err(_) => return };
    c.args(&t.args).args(if t.net { &["--net"][..] } else { &[] }).args(["--serve", &t.port.to_string(), "--under", &format!("{},{}", t.door, std::process::id())]);
    c.envs(t.langs.iter().map(|(k, v)| (k, v))).stdin(Stdio::null()).stdout(log(t.since.is_none())).stderr(log(false));
    match say { Some(x) => c.env("TINYDROID_SAY", x), None => c.env_remove("TINYDROID_SAY") };
    t.since = Some(Instant::now());
    match c.spawn() {
        Ok(mut c) => { t.pid = c.id() as i32; std::thread::spawn(move || { let r = c.wait().ok().and_then(|r| r.code()); OVER.store(c.id() as i32, Ordering::Release); soon(move || gone(r)) }); }
        Err(e) => unsafe { alert(tr!("Tinydroid can't start."), &e.to_string()); std::process::exit(1) },
    }
}
/// The device has ended, with this code or because it broke.
fn gone(code: Option<i32>) {
    let t = s();
    t.pid = 0;
    glass::off();
    if std::mem::take(&mut t.again) { return start(None); }
    let long = t.since.is_some_and(|s| s.elapsed().as_secs() > 30);
    let why = match code {
        Some(0) => std::process::exit(0),
        Some(crate::one::TAKEN) => tr!("Tinydroid is already running on this computer. A computer can only run one."),
        // twice in a row is once too often
        _ if long || !t.fell => { t.fell = !long; return start(Some(format!("{} {}", tr!("The app stopped because of an error."), crate::details()))) }
        _ => crate::details(),
    };
    unsafe { alert(if code == Some(crate::one::TAKEN) { "Tinydroid" } else { tr!("Tinydroid stopped because of an error.") }, why); }
    std::process::exit(1)
}
/// The process of the device that has ended last
static OVER: AtomicI32 = AtomicI32::new(0);
/// It is to end, and may save before that. Whoever does not hear it has to go anyway.
fn end() { let p = s().pid; if p == 0 { return; } unsafe { libc::kill(p, libc::SIGTERM); } later(8000, move || if s().pid == p { unsafe { libc::kill(p, libc::SIGKILL); } }); }

// ---- the page ----
/// Let the page do something
pub fn js(code: &str) { let t = s(); unsafe { if !t.web.is_null() { send!(t.web, c"evaluateJavaScript:completionHandler:", text(code) => Id, NIL => Id; ()); } } }
/// A text as the page writes it
pub fn quoted(x: &str) -> String { let mut o = String::from("\""); for c in x.chars() { match c { '"' | '\\' => { o.push('\\'); o.push(c); } c if c < ' ' || c == '\u{2028}' || c == '\u{2029}' => o += &format!("\\u{:04x}", c as u32), c => o.push(c) } } o.push('"'); o }
/// A line for the device, as the page sends them (serve.rs). It waits until there is somebody.
pub fn tell(line: &str) { let t = s(); if t.up { js(&format!("say({})", quoted(line))); } else { t.wait.push(line.into()); } }
/// A key of the device, with Ctrl or without. (What stands in the field that takes letters has nothing to do with it any more)
fn key(code: i32, ctrl: bool) { js(&format!("$('t').value = last = ''; key({code}, {})", if ctrl { 0x3000 } else { 0 })); }
/// What the page says (window.js): the first word is what it is about
fn heard(m: &str) {
    let t = s();
    let (k, v) = m.split_once(' ').unwrap_or((m, ""));
    if !t.shot.is_empty() && k != "mem" { note(m); }
    match k {
        "up" => { t.up = true; glass::again(); seeing(); for l in std::mem::take(&mut t.wait) { tell(&l); } }
        "down" => t.up = false,
        "shape" => if let Some((w, h)) = v.split_once(' ').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))) { unsafe { shape(w, h) } },
        // (once in a second)
        "mem" => unsafe { if knows(t.wnd, c"setSubtitle:") { let n = v.split(',').next().unwrap_or(""); send!(t.wnd, c"setSubtitle:", text(if n.starts_with("0 ") { "" } else { n }) => Id; ()); } copied(); },
        "fps" => t.fps = v.parse().unwrap_or(0),
        "tilt" => t.tilt = true,
        // another one was chosen in Settings
        "screen" => { unsafe { screen(); } if t.pid != 0 { t.again = true; end(); } }
        "pick" => unsafe { pick() },
        "reveal" => unsafe { show(v) },
        "language" => { lang::speak(v); unsafe { bar(); buttons(); } }
        "place" => place::ask(v),
        "settings" => unsafe { let p = if v == "note" { "notifications" } else { "security?Privacy_LocationServices" }; send!(send!(class(c"NSWorkspace"), c"sharedWorkspace"), c"openURL:", url(&format!("x-apple.systempreferences:com.apple.preference.{p}")) => Id; i8); },
        "note" => note::ask(v),
        "blue" => blue::ask(v),
        _ => {}
    }
}
/// What was copied in the device goes to the clipboard of the Mac while its window is the one in front. (The device keeps it in a file: Misc.Clip)
unsafe fn copied() {
    let t = s();
    let f = format!("{}/data/system/clip", t.data);
    let now = std::fs::metadata(&f).and_then(|m| m.modified()).ok();
    if now == t.clip { return; }
    // what lies there from another day is no news
    let first = t.clip.is_none() && now.zip(t.since).is_some_and(|(n, s)| n.elapsed().is_ok_and(|e| e > s.elapsed()));
    t.clip = now;
    if first || now.is_none() || send!(t.wnd, c"isKeyWindow"; i8) == 0 { return; }
    let Ok(x) = crate::disk::text(&f) else { return };
    let p = send!(class(c"NSPasteboard"), c"generalPasteboard");
    send!(p, c"clearContents"; isize);
    send!(p, c"setString:forType:", text(&x) => Id, text("public.utf8-plain-text") => Id; i8);
}
/// A file or a folder in the Finder
unsafe fn show(p: &str) { let w = send!(class(c"NSWorkspace"), c"sharedWorkspace"); if std::path::Path::new(p).is_dir() { send!(w, c"openURL:", send!(class(c"NSURL"), c"fileURLWithPath:", text(p) => Id) => Id; i8); } else { send!(w, c"selectFile:inFileViewerRootedAtPath:", text(p) => Id, text("") => Id; i8); } }

// ---- files for the device ----
unsafe fn pick() {
    let p = send!(class(c"NSOpenPanel"), c"openPanel");
    send!(p, c"setAllowsMultipleSelection:", 1 => i8; ());
    send!(p, c"setMessage:", text(tr!("Open APK")) => Id; ());
    if send!(p, c"runModal"; isize) == 1 { take(send!(p, c"URLs")); }
}
/// Files from the panel, the Finder or the Dock. An app is installed, everything else goes to the Download folder of the device.
unsafe fn take(urls: Id) {
    let l: Vec<String> = list(urls).into_iter().filter(|u| send!(*u, c"isFileURL"; i8) != 0).map(|u| string(send!(u, c"path"))).filter(|p| !p.is_empty()).collect();
    if l.is_empty() { return; }
    let d = s().data.clone();
    // (a file from another disk takes its time)
    std::thread::spawn(move || { let r = bring(&d, &l); soon(move || for x in r { tell(&x); }) });
}
/// Copies them, and says what the device is to be told
fn bring(d: &str, files: &[String]) -> Vec<String> {
    fn copy(a: &std::path::Path, b: &std::path::Path) -> std::io::Result<()> {
        if !a.is_dir() { return std::fs::copy(a, b).map(|_| ()); }
        std::fs::create_dir_all(b)?;
        for e in std::fs::read_dir(a)? { let e = e?; copy(&e.path(), &b.join(e.file_name()))?; }
        Ok(())
    }
    let (mut app, mut kept, mut r) = (None, vec![], vec![]);
    for f in files {
        let p = std::path::Path::new(f);
        let part = |x: Option<&std::ffi::OsStr>| x.map_or(String::new(), |x| x.to_string_lossy().into_owned());
        let is = !p.is_dir() && (part(p.extension()).eq_ignore_ascii_case("apk") || crate::parts::archive(p));
        let to = format!("{d}/{}", if is { "data/app" } else { "storage/emulated/0/Download" });
        let (a, z) = if p.is_dir() { (part(p.file_name()), String::new()) } else { (part(p.file_stem()), p.extension().map_or(String::new(), |x| format!(".{}", x.to_string_lossy()))) };
        let a = if is { a.chars().map(|c| if c.is_alphanumeric() || " ._-()".contains(c) { c } else { '_' }).collect::<String>().trim().to_string() } else { a };
        // an app that is there already is replaced once the new file has shown who signed it (Apps.arrive)
        let (mut n, mut k) = (format!("{a}{z}"), 1);
        let same = std::fs::canonicalize(p).ok().is_some_and(|x| std::fs::canonicalize(format!("{to}/{n}")).ok() == Some(x));
        while !same && std::path::Path::new(&format!("{to}/{n}")).exists() { k += 1; n = if is { format!("{a}-{k}{z}") } else { format!("{a} ({}){z}", k - 1) }; }
        // it gets its name when all of it is there
        let half = format!("{to}/.{n}.part");
        let ok = same || std::fs::create_dir_all(&to).and_then(|_| copy(p, half.as_ref())).and_then(|_| std::fs::rename(&half, format!("{to}/{n}"))).is_ok();
        if !ok { let _ = std::fs::remove_file(&half); r.push(format!("toast {}", tr!("The file can't be copied"))); } else if is { app = Some(n); } else { kept.push(n); }
    }
    match kept.len() { 0 => {} 1 => r.push(format!("toast {}", tr!("Copied to Downloads: {0}", kept[0]))), n => r.push(format!("toast {}", tr!("{0} {0|file|files} copied to Downloads", n))) }
    r.extend(app.map(|n| format!("open {n}")));
    r
}

// ---- the window ----
unsafe fn open() {
    let t = s();
    let k = send!(send!(class(c"NSScreen"), c"mainScreen"), c"backingScaleFactor"; f64).max(1.);
    let size = Rect { x: 0., y: 0., w: t.dev.0 as f64 / k, h: t.dev.1 as f64 / k };
    // with a title, to be closed, put away and made bigger
    t.wnd = send!(send!(class(c"NSWindow"), c"alloc"), c"initWithContentRect:styleMask:backing:defer:", size => Rect, 15 => usize, 2 => usize, 0 => i8);
    send!(t.wnd, c"setReleasedWhenClosed:", 0 => i8; ());
    send!(t.wnd, c"setTitle:", text("Tinydroid") => Id; ());
    let blue = send!(class(c"NSColor"), c"colorWithSRGBRed:green:blue:alpha:", 11. / 255. => f64, 42. / 255. => f64, 111. / 255. => f64, 1. => f64);
    send!(t.wnd, c"setBackgroundColor:", blue => Id; ());
    send!(t.wnd, c"setDelegate:", t.me => Id; ());
    buttons();
    let c = new(c"WKWebViewConfiguration");
    // nothing of the page has to be there the next time
    send!(c, c"setWebsiteDataStore:", send!(class(c"WKWebsiteDataStore"), c"nonPersistentDataStore") => Id; ());
    // a device makes sounds without being asked
    send!(c, c"setMediaTypesRequiringUserActionForPlayback:", 0 => usize; ());
    let p = send!(c, c"preferences");
    send!(p, c"setJavaScriptCanOpenWindowsAutomatically:", 1 => i8; ());
    // the page brings the sound of an alarm, also when the window is hidden or lies under others. (The first is there since macOS 14 and says it to everybody, the other is what WebKit itself looks at.)
    let (a, b) = (knows(p, c"setInactiveSchedulingPolicy:"), knows(p, c"_setPageVisibilityBasedProcessSuppressionEnabled:"));
    if a { send!(p, c"setInactiveSchedulingPolicy:", 2 => isize; ()); }
    if b { send!(p, c"_setPageVisibilityBasedProcessSuppressionEnabled:", 0 => i8; ()); }
    eprintln!("the page goes on when nobody sees it: {a} {b}");
    if knows(p, c"_setMediaDevicesEnabled:") { send!(p, c"_setMediaDevicesEnabled:", 1 => i8; ()); }
    let u = send!(c, c"userContentController");
    send!(u, c"addScriptMessageHandler:name:", t.me => Id, text("tiny") => Id; ());
    let x = send!(send!(class(c"WKUserScript"), c"alloc"), c"initWithSource:injectionTime:forMainFrameOnly:", text(&lang::page(include_str!("window.js"))) => Id, 0 => isize, 1 => i8);
    send!(u, c"addUserScript:", x => Id; ());
    t.web = send!(send!(class(c"WKWebView"), c"alloc"), c"initWithFrame:configuration:", size => Rect, c => Id);
    send!(t.web, c"setUIDelegate:", t.me => Id; ());
    send!(t.web, c"setNavigationDelegate:", t.me => Id; ());
    // what is behind the page is seen until there is one
    if knows(t.web, c"_setDrawsBackground:") { send!(t.web, c"_setDrawsBackground:", 0 => i8; ()); }
    send!(t.wnd, c"setContentView:", glass::behind(t.web, size) => Id; ());
    send!(t.wnd, c"makeFirstResponder:", t.web => Id; i8);
    let old = send!(t.wnd, c"setFrameUsingName:", text("Tinydroid") => Id; i8) != 0;
    send!(t.wnd, c"setFrameAutosaveName:", text("Tinydroid") => Id; i8);
    let (w, h) = t.dev;
    if old { zoomed(); } else { t.zoom = 1. / k; }
    shape(w, h);
    if !old { send!(t.wnd, c"center"; ()); }
    load_page();
    send!(t.wnd, c"makeKeyAndOrderFront:", NIL => Id; ());
    send!(t.app, c"activateIgnoringOtherApps:", 1 => i8; ());
}
/// Can somebody see the window, or a part of it? (For the pictures of a test it is all the same.)
pub fn visible() -> bool { let t = s(); !t.shot.is_empty() || t.wnd.is_null() || unsafe { send!(t.wnd, c"occlusionState"; usize) } & 2 != 0 }
extern "C" fn looked(_: Id, _: Id, _: Id) { seeing(); }
/// The page tells the device (window.js), which slows its apps down while nobody can see them.
fn seeing() { let v = visible(); eprintln!("window: {}", if v { "seen" } else { "not seen" }); js(&format!("tiny.seen({v})")); }
unsafe fn load_page() { let t = s(); t.up = false; send!(t.web, c"loadRequest:", send!(class(c"NSURLRequest"), c"requestWithURL:", url(&format!("http://127.0.0.1:{}/", t.port)) => Id) => Id); }
unsafe fn full() -> bool { send!(s().wnd, c"styleMask"; usize) & 1 << 14 != 0 }
/// How much room there is for the device in the window now
unsafe fn room() -> Rect { let t = s(); rect_of(t.wnd, c"contentRectForFrameRect:", rect(t.wnd, c"frame")) }
/// From now on somebody wants it in this size, whichever way the device is held.
unsafe fn zoomed() { let (t, r) = (s(), room()); if !full() { t.zoom = r.w.min(r.h) / t.dev.0.min(t.dev.1).max(1) as f64; } }
/// Give the window the shape of the device: its title stays where it is, as far as there is room on the screen.
unsafe fn shape(w: i32, h: i32) {
    let t = s();
    if w <= 0 || h <= 0 { return; }
    let same = !t.fresh && t.dev == (w, h);
    t.dev = (w, h);
    if same { return; }
    t.fresh = false;
    fitted();
}
unsafe fn fitted() {
    let t = s();
    let (w, h) = (t.dev.0 as f64, t.dev.1 as f64);
    send!(t.wnd, c"setContentAspectRatio:", Size { w, h } => Size; ());
    send!(t.wnd, c"setContentMinSize:", if w < h { Size { w: 200., h: 200. * h / w } } else { Size { w: 200. * w / h, h: 200. } } => Size; ());
    if full() { return; }
    let (f, m) = (rect(t.wnd, c"frame"), send!(t.wnd, c"screen"));
    let a = rect(if m.is_null() { send!(class(c"NSScreen"), c"mainScreen") } else { m }, c"visibleFrame");
    let bar = f.h - room().h;
    let k = t.zoom.min(a.w / w).min((a.h - bar) / h).max(0.1);
    let (fw, fh) = ((w * k).round(), (h * k).round() + bar);
    let x = (f.x + (f.w - fw) / 2.).min(a.x + a.w - fw).max(a.x);
    let y = (f.y + f.h - fh).min(a.y + a.h - fh).max(a.y);
    send!(t.wnd, c"setFrame:display:", Rect { x, y, w: fw, h: fh } => Rect, 1 => i8; ());
}
unsafe fn scale(by: f64) { let t = s(); let k = send!(t.wnd, c"backingScaleFactor"; f64).max(1.); t.zoom = if by == 0. { 1. / k } else { (t.zoom * by).clamp(0.2 / k, 8. / k) }; fitted(); let r = room(); if by > 1. { t.zoom = t.zoom.min(r.w.min(r.h) / t.dev.0.min(t.dev.1) as f64); } }
/// Back, home and turning, in the title of the window: a device has no buttons of its own
unsafe fn buttons() {
    let t = s();
    let old = send!(t.wnd, c"titlebarAccessoryViewControllers");
    for _ in list(old) { send!(t.wnd, c"removeTitlebarAccessoryViewControllerAtIndex:", 0 => isize; ()); }
    let v = send!(send!(class(c"NSView"), c"alloc"), c"initWithFrame:", Rect { x: 0., y: 0., w: 104., h: 28. } => Rect);
    for (i, (sign, name, tag)) in [("chevron.backward", tr!("Back"), BACK), ("circle", tr!("Home"), HOME), ("rotate.right", tr!("Rotate screen"), TURN)].into_iter().enumerate() {
        let p = send!(class(c"NSImage"), c"imageWithSystemSymbolName:accessibilityDescription:", text(sign) => Id, text(name) => Id);
        let b = if p.is_null() { send!(class(c"NSButton"), c"buttonWithTitle:target:action:", text(name) => Id, t.me => Id, sel(c"act:") => Id) } else { send!(class(c"NSButton"), c"buttonWithImage:target:action:", p => Id, t.me => Id, sel(c"act:") => Id) };
        send!(b, c"setBordered:", 0 => i8; ());
        send!(b, c"setTag:", tag => isize; ());
        send!(b, c"setToolTip:", text(name) => Id; ());
        send!(b, c"setRefusesFirstResponder:", 1 => i8; ());
        send!(b, c"setFrame:", Rect { x: 4. + 32. * i as f64, y: 0., w: 32., h: 28. } => Rect; ());
        send!(v, c"addSubview:", b => Id; ());
    }
    let a = new(c"NSTitlebarAccessoryViewController");
    send!(a, c"setView:", v => Id; ());
    // (at the right end)
    send!(a, c"setLayoutAttribute:", 2 => isize; ());
    send!(t.wnd, c"addTitlebarAccessoryViewController:", a => Id; ());
}

// ---- the menu ----
const BACK: isize = 1;
const HOME: isize = 2;
const TURN: isize = 3;
const METER: isize = 4;
const PICK: isize = 5;
const FILES: isize = 6;
const CUT: isize = 7;
const COPY: isize = 8;
const PASTE: isize = 9;
const ALL: isize = 10;
const REAL: isize = 11;
const BIGGER: isize = 12;
const SMALLER: isize = 13;
const NET: isize = 14;
const TILT: isize = 15;
const QUIT: isize = 16;
const RATE: isize = 100;
const CMD: usize = 1 << 20;
const SHIFT: usize = 1 << 17;
const CTRL: usize = 1 << 18;
const ALT: usize = 1 << 19;
/// What is in a menu: our own things, things that the system does by itself, a menu in the menu, a line
enum Item<'a> { Own(&'a str, isize, &'a str, usize), Sys(&'a str, &'a CStr, &'a str, usize), Menu(&'a str, Id), Line }
unsafe fn menu(name: &str, l: &[Item]) -> Id {
    let m = send!(send!(class(c"NSMenu"), c"alloc"), c"initWithTitle:", text(name) => Id);
    for i in l {
        let new = |n: &str, a: Id, k: &str, how: usize| { let x = send!(send!(class(c"NSMenuItem"), c"alloc"), c"initWithTitle:action:keyEquivalent:", text(n) => Id, a => Id, text(k) => Id); send!(x, c"setKeyEquivalentModifierMask:", how => usize; ()); send!(m, c"addItem:", x => Id; ()); x };
        match i {
            Item::Own(n, tag, k, how) => { let x = new(n, sel(c"act:"), k, *how); send!(x, c"setTarget:", s().me => Id; ()); send!(x, c"setTag:", *tag => isize; ()); }
            Item::Sys(n, a, k, how) => { new(n, sel(a), k, *how); }
            Item::Menu(n, sub) => { let x = new(n, NIL, "", 0); send!(x, c"setSubmenu:", *sub => Id; ()); }
            Item::Line => { send!(m, c"addItem:", send!(class(c"NSMenuItem"), c"separatorItem") => Id; ()); }
        }
    }
    m
}
unsafe fn bar() {
    use Item::*;
    let t = s();
    let quit = tr!("Quit {0}", "Tinydroid");
    let hide = tr!("Hide {0}", "Tinydroid");
    let about = tr!("About {0}", "Tinydroid");
    let app = menu("Tinydroid", &[Sys(&about, c"orderFrontStandardAboutPanel:", "", 0), Line, Sys(&hide, c"hide:", "h", CMD), Sys(tr!("Hide others"), c"hideOtherApplications:", "h", CMD | ALT), Sys(tr!("Show all"), c"unhideAllApplications:", "", 0), Line, Own(&quit, QUIT, "q", CMD)]);
    let file = menu(tr!("File"), &[Own(tr!("Open APK"), PICK, "o", CMD), Own(tr!("Open folder on the computer"), FILES, "", 0), Line, Sys(tr!("Close"), c"performClose:", "w", CMD)]);
    let edit = menu(tr!("Edit"), &[Own(tr!("Cut"), CUT, "x", CMD), Own(tr!("Copy"), COPY, "c", CMD), Own(tr!("Paste"), PASTE, "v", CMD), Own(tr!("Select all"), ALL, "a", CMD)]);
    let rates = menu("", &[Own(tr!("Dynamic FPS"), RATE, "", 0), Own("30 FPS", RATE + 30, "", 0), Own("60 FPS", RATE + 60, "", 0), Own("90 FPS", RATE + 90, "", 0), Own("120 FPS", RATE + 120, "", 0)]);
    let dev = menu(tr!("Device"), &[Own(tr!("Back"), BACK, "[", CMD), Own(tr!("Home"), HOME, "h", CMD | SHIFT), Own(tr!("Rotate screen"), TURN, "r", CMD), Own(tr!("Tilt and shake"), TILT, "t", CMD), Line, Menu(tr!("Frames per second"), rates), Own(tr!("Show FPS"), METER, "", 0), Line, Own(tr!("Network on"), NET, "", 0)]);
    let view = menu(tr!("View"), &[Own(tr!("Actual size"), REAL, "0", CMD), Own(tr!("Larger"), BIGGER, "+", CMD), Own(tr!("Smaller"), SMALLER, "-", CMD), Line, Sys(tr!("Full screen"), c"toggleFullScreen:", "f", CMD | CTRL)]);
    let wnd = menu(tr!("Window"), &[Sys(tr!("Minimize"), c"performMiniaturize:", "m", CMD), Sys(tr!("Zoom"), c"performZoom:", "", 0), Line, Sys(tr!("Bring all to front"), c"arrangeInFront:", "", 0)]);
    send!(t.app, c"setMainMenu:", menu("", &[Menu("Tinydroid", app), Menu(tr!("File"), file), Menu(tr!("Edit"), edit), Menu(tr!("Device"), dev), Menu(tr!("View"), view), Menu(tr!("Window"), wnd)]) => Id; ());
    send!(t.app, c"setWindowsMenu:", wnd => Id; ());
}
extern "C" fn act(_: Id, _: Id, from: Id) {
    let t = s();
    unsafe {
        match send!(from, c"tag"; isize) {
            BACK => key(4, false), HOME => key(3, false), TURN => tell("turn"), METER => tell("meter"), PICK => pick(),
            FILES => { crate::folders(&t.data); show(&format!("{}/storage/emulated/0", t.data)) }
            CUT => key(52, true), COPY => key(31, true), ALL => key(29, true),
            PASTE => { let x = string(send!(send!(class(c"NSPasteboard"), c"generalPasteboard"), c"stringForType:", text("public.utf8-plain-text") => Id)); if !x.is_empty() { tell(&format!("x {x}")); } }
            REAL => scale(0.), BIGGER => scale(1.2), SMALLER => scale(1. / 1.2),
            // whether apps have a network is settled when the device begins
            NET => { t.net = !t.net; let _ = std::fs::write(format!("{}/network", t.data), if t.net { "1" } else { "0" }); if t.pid != 0 { t.again = true; end(); } }
            TILT => js("$('tb').click()"),
            QUIT => { if leave() { send!(t.app, c"terminate:", NIL => Id; ()); } }
            n if n >= RATE => { t.fps = (n - RATE) as u32; tell(&format!("fps {}", t.fps)); }
            _ => {}
        }
    }
}
/// Can it be chosen now? And is it on?
extern "C" fn valid(_: Id, _: Id, i: Id) -> i8 {
    let t = s();
    unsafe {
        let n = send!(i, c"tag"; isize);
        if n == NET || n >= RATE { send!(i, c"setState:", (if n == NET { t.net } else { t.fps == (n - RATE) as u32 }) as isize => isize; ()); }
        (n != TILT || t.tilt) as i8
    }
}

// ---- what the system asks ----
const METHODS: &[(&CStr, *const (), &CStr)] = &[
    (c"applicationDidFinishLaunching:", began as *const (), c"v@:@"), (c"applicationShouldTerminate:", quit as *const (), c"Q@:@"), (c"applicationShouldHandleReopen:hasVisibleWindows:", reopen as *const (), c"c@:@c"),
    (c"applicationSupportsSecureRestorableState:", sure as *const (), c"c@:@"), (c"application:openURLs:", files as *const (), c"v@:@@"),
    (c"windowShouldClose:", close as *const (), c"c@:@"), (c"windowDidEndLiveResize:", resized as *const (), c"v@:@"), (c"windowDidChangeOcclusionState:", looked as *const (), c"v@:@"), (c"windowDidExitFullScreen:", small as *const (), c"v@:@"), (c"window:willUseFullScreenContentSize:", whole as *const (), c"{CGSize=dd}@:@{CGSize=dd}"),
    (c"act:", act as *const (), c"v@:@"), (c"validateMenuItem:", valid as *const (), c"c@:@"),
    (c"userContentController:didReceiveScriptMessage:", message as *const (), c"v@:@@"),
    (c"webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:", media as *const (), c"v@:@@@q@?"),
    (c"webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:", confirm as *const (), c"v@:@@@@?"),
    (c"webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:", outside as *const (), c"@@:@@@@"),
    (c"webView:decidePolicyForNavigationAction:decisionHandler:", go as *const (), c"v@:@@@?"), (c"webViewWebContentProcessDidTerminate:", broken as *const (), c"v@:@"),
];
extern "C" fn began(_: Id, _: Id, _: Id) { unsafe { /* (before this is over, or macOS does not say which notification it was started for) */ note::begin(); stay(); open(); start(None); picture(); } }
/// macOS slows down a program whose window nobody sees ("App Nap"): its timers come late by minutes, and maybe those of the device, which is a child of this one. But then is when an alarm has to go off.
/// The Mac itself may go to sleep all the same: the number is NSActivityUserInitiatedAllowingIdleSystemSleep.
unsafe fn stay() {
    let a = send!(send!(class(c"NSProcessInfo"), c"processInfo"), c"beginActivityWithOptions:reason:", 0xef_ffff => u64, text("Alarms of apps go off on time") => Id);
    // it lasts as long as this object
    send!(a, c"retain");
    eprintln!("no App Nap: {}", if a.is_null() { "macOS has not answered".into() } else { string(send!(a, c"description")) });
}
/// However it ends, by the menu, the red button, the Dock or because somebody logs out: the window goes, and this waits until the device has saved. (Everything happens in here: the answer
/// "later" would depend on a loop of the system that does not run in every case.)
extern "C" fn quit(_: Id, _: Id, _: Id) -> usize {
    let t = s();
    unsafe { send!(t.wnd, c"orderOut:", NIL => Id; ()); }
    if t.pid == 0 { return 1; }
    let begin = Instant::now();
    unsafe { libc::kill(t.pid, libc::SIGTERM); }
    while OVER.load(Ordering::Acquire) != t.pid {
        if begin.elapsed().as_secs() >= 6 { eprintln!("the device does not end"); unsafe { libc::kill(t.pid, libc::SIGKILL); } break; }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    1
}
extern "C" fn reopen(_: Id, _: Id, _: Id, _: i8) -> i8 { front(); 0 }
/// Whatever covers it, it is to be seen now.
pub fn front() { unsafe { let w = s().wnd; send!(w, c"deminiaturize:", NIL => Id; ()); send!(w, c"makeKeyAndOrderFront:", NIL => Id; ()); send!(s().app, c"activateIgnoringOtherApps:", 1 => i8; ()); } }
/// Does somebody look at it and work with it?
pub fn seen() -> bool { unsafe { send!(s().app, c"isActive"; i8) != 0 && send!(s().wnd, c"isVisible"; i8) != 0 && send!(s().wnd, c"isMiniaturized"; i8) == 0 } }
extern "C" fn sure(_: Id, _: Id, _: Id) -> i8 { 1 }
extern "C" fn files(_: Id, _: Id, _: Id, l: Id) { unsafe { take(l) } }
extern "C" fn close(_: Id, _: Id, _: Id) -> i8 { unsafe { if leave() { send!(s().app, c"terminate:", NIL => Id; ()); } } 0 }
/// When the next alarm clock goes off that somebody has set in an app, in ms (Alarms.java)
fn clock(data: &str) -> Option<u64> { let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64; crate::disk::text(format!("{data}/data/system/clocks")).ok()?.lines().filter_map(|l| l.split(' ').nth(1)?.parse().ok()).filter(|n| *n > t).min() }
/// May the window go? With it goes the device, and with that every alarm: whoever has set an alarm clock may not know. (When somebody logs out or turns off the Mac nobody is asked: that would hold it up.)
unsafe fn leave() -> bool {
    let Some(n) = clock(&s().data) else { return true };
    // the day only if it is not in the next hours
    let at = send!(class(c"NSDate"), c"dateWithTimeIntervalSince1970:", n as f64 / 1000. => f64);
    let near = send!(at, c"timeIntervalSinceNow"; f64) < 20. * 3600.;
    let at = string(send!(class(c"NSDateFormatter"), c"localizedStringFromDate:dateStyle:timeStyle:", at => Id, if near { 0 } else { 2 } => usize, 1 => usize));
    let a = question(&tr!("An alarm is set for {0}. Quit anyway?", at), tr!("Alarms only go off while Tinydroid is open and the Mac is awake."));
    send!(a, c"addButtonWithTitle:", text(tr!("Cancel")) => Id);
    send!(a, c"addButtonWithTitle:", text(&tr!("Quit {0}", "Tinydroid")) => Id);
    send!(a, c"runModal"; isize) == 1001
}
extern "C" fn resized(_: Id, _: Id, _: Id) { unsafe { zoomed() } }
// (it may have been turned meanwhile)
extern "C" fn small(_: Id, _: Id, _: Id) { unsafe { fitted() } }
extern "C" fn whole(_: Id, _: Id, _: Id, z: Size) -> Size { z }
extern "C" fn message(_: Id, _: Id, _: Id, m: Id) { heard(&unsafe { string(send!(m, c"body")) }) }
/// Is it our own page that asks?
unsafe fn ours(host: &str, port: isize) -> bool { host == "127.0.0.1" && port == s().port as isize }
/// Camera and microphone: the device has asked its user already which app may have them, and macOS asks once whether Tinydroid may. (macOS 12; before that WebKit asks each time)
extern "C" fn media(_: Id, _: Id, _: Id, o: Id, _: Id, _: isize, done: Id) { unsafe { answer(done, if ours(&string(send!(o, c"host")), send!(o, c"port"; isize)) { 1 } else { 2 }) } }
extern "C" fn confirm(_: Id, _: Id, _: Id, m: Id, _: Id, done: Id) {
    unsafe {
        let x = string(m);
        let (q, rest) = x.split_once("\n\n").unwrap_or((&x, ""));
        let a = question(q, rest);
        send!(a, c"addButtonWithTitle:", text(tr!("Open")) => Id);
        send!(a, c"addButtonWithTitle:", text(tr!("Cancel")) => Id);
        answer(done, (send!(a, c"runModal"; isize) == 1000) as isize)
    }
}
/// The page wants another window: an app opens something in the browser, and the user has said yes.
extern "C" fn outside(_: Id, _: Id, _: Id, _: Id, a: Id, _: Id) -> Id {
    unsafe { let u = send!(send!(a, c"request"), c"URL"); if matches!(string(send!(u, c"scheme")).as_str(), "http" | "https") { send!(send!(class(c"NSWorkspace"), c"sharedWorkspace"), c"openURL:", u => Id; i8); } }
    NIL
}
/// Nothing else is ever shown in here.
extern "C" fn go(_: Id, _: Id, _: Id, a: Id, done: Id) {
    unsafe {
        let u = send!(send!(a, c"request"), c"URL");
        let p = send!(u, c"port");
        let new = send!(a, c"targetFrame").is_null();
        answer(done, (new || !p.is_null() && ours(&string(send!(u, c"host")), send!(p, c"integerValue"; isize))) as isize)
    }
}
extern "C" fn broken(_: Id, _: Id, _: Id) { unsafe { load_page() } }
unsafe fn question(q: &str, more: &str) -> Id { let a = new(c"NSAlert"); send!(a, c"setMessageText:", text(q) => Id; ()); send!(a, c"setInformativeText:", text(more) => Id; ()); a }
unsafe fn alert(q: &str, more: &str) { eprintln!("{q} {more}"); send!(s().app, c"activateIgnoringOtherApps:", 1 => i8; ()); send!(question(q, more), c"runModal"; isize); }

/// For whoever makes the pictures
fn note(x: &str) { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(format!("{}/check.txt", s().shot)) { let _ = writeln!(f, "{x}"); } }
/// For tests (`--shot <folder>[,<ms>]`): after some seconds, pictures of the page and of the window and what the page has and has said, then the end
fn picture() {
    let t = s();
    if !cfg!(feature = "trace") || t.shot.is_empty() { return; }
    let (d, ms) = t.shot.rsplit_once(',').and_then(|(d, n)| Some((d.to_string(), n.parse::<u64>().ok()?))).unwrap_or((t.shot.clone(), 8000));
    t.shot = d;
    let _ = std::fs::create_dir_all(&t.shot);
    unsafe extern "C" fn page(_: Id, i: Id, _: Id) { save(send!(class(c"NSBitmapImageRep"), c"imageRepWithData:", send!(i, c"TIFFRepresentation") => Id), "page.png"); }
    unsafe fn save(r: Id, n: &str) { let d = send!(r, c"representationUsingType:properties:", 4 => usize, send!(class(c"NSDictionary"), c"dictionary") => Id); send!(d, c"writeToFile:atomically:", text(&format!("{}/{n}", s().shot)) => Id, 1 => i8; i8); }
    // (whoever tries something else puts it there)
    if let Ok(x) = std::fs::read_to_string(format!("{}/do.js", t.shot)) { later(3000, move || js(&x)); }
    // (and this file: nobody is to see the window from the sixth second on, which is how macOS finds out that it may slow it down)
    if std::path::Path::new(&format!("{}/hide", t.shot)).exists() { later(6000, || unsafe { send!(s().app, c"hide:", NIL => Id; ()) }); }
    later(ms, || unsafe {
        let t = s();
        js("tiny.check()");
        note(&glass::check(&format!("{}/glass.ppm", t.shot)));
        send!(t.web, c"takeSnapshotWithConfiguration:completionHandler:", NIL => Id, block(page as *const ()) => Id; ());
        let v = send!(send!(t.wnd, c"contentView"), c"superview");
        let b = rect(v, c"bounds");
        let r = send!(v, c"bitmapImageRepForCachingDisplayInRect:", b => Rect);
        send!(v, c"cacheDisplayInRect:toBitmapImageRep:", b => Rect, r => Id; ());
        save(r, "window.png");
        let f = rect(t.wnd, c"frame");
        note(&format!("window {}x{} at {},{}; device {}x{}; {} pixels for a point", f.w, f.h, f.x, f.y, t.dev.0, t.dev.1, send!(t.wnd, c"backingScaleFactor"; f64)));
    });
    later(ms + 3000, || unsafe { send!(s().app, c"terminate:", NIL => Id; ()) });
}
