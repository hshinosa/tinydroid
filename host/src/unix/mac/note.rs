//! Notifications of apps among those of this Mac: UserNotifications. The device says what there is (java/tinydroid/Notes.java), by way of the page (window.js), and hears what somebody does with it. macOS asks its
//! user once whether Tinydroid may do this, when the first one comes. All that it refuses goes to the log.
use super::objc::*;
use super::window::{front, js, seen, tell};
use std::ffi::CStr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use tinydroid_core::tr;

/// UNUserNotificationCenter; 0: there is none for us
static CENTER: AtomicUsize = AtomicUsize::new(0);
fn center() -> Id { CENTER.load(Relaxed) as Id }
/// What there is to be, and the number of the wish for it: macOS answers late, and what somebody has taken back or changed by then must not come
static WANTED: Mutex<Vec<(String, usize)>> = Mutex::new(vec![]);
fn wanted(k: &str) -> usize { WANTED.lock().unwrap().iter().find(|x| x.0 == k).map_or(0, |x| x.1) }
/// What macOS says about something that went wrong
unsafe fn why(e: Id) -> String { format!("{} {}, {}", string(send!(e, c"domain")), send!(e, c"code"; isize), string(send!(e, c"localizedDescription"))) }

/// macOS takes them from this program for no reason that its user could change in the settings
static SHUT: AtomicBool = AtomicBool::new(false);
/// What the signature of this program says it is, and whether it holds for what runs here. macOS (usernotificationsd) only listens to a program whose signature has the name of its bundle, whoever has signed it.
/// One that nobody has signed, or that only has what a linker writes, is refused with the same words as one that its user does not want.
unsafe fn signed() -> (String, i32) {
    const S: &CStr = c"/System/Library/Frameworks/Security.framework/Security";
    let (me, about, check) = (far(S, c"SecCodeCopySelf"), far(S, c"SecCodeCopySigningInformation"), far(S, c"SecCodeCheckValidity"));
    if me == 0 || about == 0 || check == 0 { return (String::new(), -1); }
    let (mut c, mut d) = (NIL, NIL);
    let r = std::mem::transmute::<usize, unsafe extern "C" fn(u32, *mut Id) -> i32>(me)(0, &mut c);
    if r != 0 || c.is_null() { return (String::new(), r); }
    std::mem::transmute::<usize, unsafe extern "C" fn(Id, u32, *mut Id) -> i32>(about)(c, 0, &mut d);
    let n = if d.is_null() { String::new() } else { word(d, "identifier") };
    let r = std::mem::transmute::<usize, unsafe extern "C" fn(Id, u32, Id) -> i32>(check)(c, 0, NIL);
    send!(d, c"release"; ()); send!(c, c"release"; ());
    (n, r)
}
unsafe fn name() -> String { string(send!(send!(class(c"NSBundle"), c"mainBundle"), c"bundleIdentifier")) }
/// How things stand, on the main thread and without asking anybody: "ok", "ask" (nobody was asked yet), "no" (whoever uses this Mac does not want them), "sign" (the signature is not one for macOS), "never" (macOS
/// refuses them and does not say why; then the settings of macOS do not know this program either)
fn state(f: impl FnOnce(&'static str) + Send + 'static) {
    unsafe {
        send!(center(), c"getNotificationSettingsWithCompletionHandler:", once(move |s, _| {
            let n = send!(s, c"authorizationStatus"; isize);
            let r = match n { 1 => "no", 0 if signed().0 != name() => "sign", 0 if SHUT.load(Relaxed) => "never", 0 => "ask", _ => "ok" };
            soon(move || f(r));
        }) => Id; ());
    }
}
/// What is left when macOS refuses them: how many there are, on the icon in the Dock, which jumps once for a new one. That needs no permission.
unsafe fn dock(jump: bool) {
    let n = if SHUT.load(Relaxed) { WANTED.lock().unwrap().len() } else { 0 };
    let a = send!(class(c"NSApplication"), c"sharedApplication");
    send!(send!(a, c"dockTile"), c"setBadgeLabel:", if n > 0 { text(&n.to_string()) } else { NIL } => Id; ());
    // NSInformationalRequest
    if jump && n > 0 { send!(a, c"requestUserAttention:", 10 => usize; isize); }
}

/// When the program starts: nobody is asked anything yet, but one of them may be what somebody has started it with.
pub unsafe fn begin() {
    // (a program without a bundle has no notifications, and macOS ends it when it asks for them)
    if super::window::bundle().is_none() || send!(send!(class(c"NSBundle"), c"mainBundle"), c"bundleIdentifier").is_null() { eprintln!("notifications: this program is in no Tinydroid.app"); return; }
    if !load("UserNotifications") { eprintln!("notifications: macOS has no UserNotifications"); return; }
    let c = send!(class(c"UNUserNotificationCenter"), c"currentNotificationCenter");
    if c.is_null() { eprintln!("notifications: macOS has no place for those of this program"); return; }
    let me = send!(send!(make(c"TinydroidNote", METHODS), c"alloc"), c"init");
    send!(c, c"setDelegate:", me => Id; ());
    CENTER.store(c as usize, Relaxed);
}
/// "post <JSON>", "gone <name>", "all <name> <name> ..", "state" for the settings of the device, and "look", for whoever wants to know what macOS thinks of it (docs/building.md)
pub fn ask(l: &str) {
    if center().is_null() { return; }
    let (k, v) = l.split_once(' ').unwrap_or((l, ""));
    match k {
        "post" => post(v.into()),
        "gone" => unsafe { away(&[v.into()]) },
        // what is there from the last time may be over by now
        "all" => { let l: Vec<String> = v.split(' ').map(String::from).collect(); WANTED.lock().unwrap().retain(|x| l.contains(&x.0)); unsafe { dock(false) } there(move |mut n| { n.retain(|n| !l.contains(n)); if !n.is_empty() { unsafe { away(&n) } } }); }
        "state" => state(|r| tell(&format!("sense desk {r}"))),
        "look" => unsafe {
            send!(center(), c"getNotificationSettingsWithCompletionHandler:", once(|s, _| {
                if s.is_null() { eprintln!("notifications: macOS says nothing about what holds for this program"); }
                let f = |n: &'static CStr| { let f: unsafe extern "C" fn(Id, Id) -> isize = std::mem::transmute(calls().send); f(s, sel(n)) };
                eprintln!("notifications: permission {} (0 nobody was asked, 1 no, 2 yes), banners {}, list {}, sound {} (1 no, 2 yes)", f(c"authorizationStatus"), f(c"alertSetting"), f(c"notificationCenterSetting"), f(c"soundSetting"));
            }) => Id; ());
            about();
            there(|n| eprintln!("notifications: macOS shows {}: {}", n.len(), n.join(" ")));
        },
        _ => {}
    }
}
/// For the log: who macOS thinks this is, and where it is
unsafe fn about() { let (n, r) = signed(); eprintln!("notifications: signed as \"{n}\" for {}, valid: {r} (0 yes), in {}", name(), super::window::bundle().unwrap_or_default().display()); }
unsafe fn away(l: &[String]) {
    WANTED.lock().unwrap().retain(|x| !l.contains(&x.0));
    dock(false);
    let a = array(&l.iter().map(|n| text(n)).collect::<Vec<_>>());
    send!(center(), c"removePendingNotificationRequestsWithIdentifiers:", a => Id; ());
    send!(center(), c"removeDeliveredNotificationsWithIdentifiers:", a => Id; ());
}
/// The names of those that macOS shows, on the main thread
fn there(f: impl FnOnce(Vec<String>) + Send + 'static) {
    unsafe {
        send!(center(), c"getDeliveredNotificationsWithCompletionHandler:", once(move |l, _| {
            let n = list(l).into_iter().map(|n| string(send!(send!(n, c"request"), c"identifier"))).collect();
            soon(move || f(n));
        }) => Id; ());
    }
}
unsafe fn parsed(l: &str) -> Id { send!(class(c"NSJSONSerialization"), c"JSONObjectWithData:options:error:", send!(text(l), c"dataUsingEncoding:", 4 => usize) => Id, 0 => usize, std::ptr::null_mut() => *mut Id) }
/// What stands there, NIL if nothing does
unsafe fn get(o: Id, k: &str) -> Id { send!(o, c"objectForKey:", text(k) => Id) }
unsafe fn word(o: Id, k: &str) -> String { string(get(o, k)) }
unsafe fn yes_(o: Id, k: &str) -> bool { !get(o, k).is_null() && send!(get(o, k), c"boolValue"; i8) != 0 }

fn post(l: String) {
    unsafe {
        let o = parsed(&l);
        if o.is_null() { eprintln!("notifications: the device says what nobody understands"); return; }
        let k = word(o, "k");
        // the app is in front and somebody looks at it: that is enough, unless a phone would put it over the app. An older one of this name is over, too
        if yes_(o, "front") && !yes_(o, "heads") && seen() { return away(&[k]); }
        static N: AtomicUsize = AtomicUsize::new(1);
        let me = N.fetch_add(1, Relaxed);
        { let mut w = WANTED.lock().unwrap(); w.retain(|x| x.0 != k); w.push((k.clone(), me)); }
        // one that has nothing new to tell changes what is there, and does not bring back what was taken away. (Before macOS 12 there is no way to do that without a banner)
        if yes_(o, "again") { if send!(class(c"UNMutableNotificationContent"), c"instancesRespondToSelector:", sel(c"setInterruptionLevel:") => Id; i8) != 0 { there(move |n| if n.contains(&k) { put(&l, me) }); } return; }
        // macOS puts the question once. After that it answers at once with what holds now, so that whoever changes something in the settings has not to start Tinydroid anew
        send!(center(), c"requestAuthorizationWithOptions:completionHandler:", /* alert, sound */ 1 << 2 | 1 << 1 => usize, once(move |ok, e| {
            let ok = ok as usize as u8 != 0;
            static LAST: AtomicUsize = AtomicUsize::new(9);
            if !e.is_null() { eprintln!("notifications: not allowed: {}", why(e)); LAST.store(0, Relaxed); } else if LAST.swap(ok as usize, Relaxed) != ok as usize { eprintln!("notifications: {}", if ok { "allowed" } else { "the user of this Mac does not want them" }); }
            if ok { SHUT.store(false, Relaxed); return soon(move || { dock(false); put(&l, me) }); }
            // (the same error for all reasons: the settings say whether it was the user)
            SHUT.store(true, Relaxed);
            state(move |r| {
                static SAID: AtomicBool = AtomicBool::new(false);
                if r == "no" || r == "ok" { SHUT.store(false, Relaxed); } else if !SAID.swap(true, Relaxed) { about(); }
                js(&format!("tiny.unheard('{r}')")); tell(&format!("sense desk {r}"));
                dock(send!(get(parsed(&l), "level"), c"intValue"; i32) == 2);
            });
        }) => Id; ());
    }
}
/// Is the Mac locked, so that anybody can read what comes?
unsafe fn locked() -> bool {
    let f = far(c"/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics", c"CGSessionCopyCurrentDictionary");
    if f == 0 { return false; }
    let d = std::mem::transmute::<usize, unsafe extern "C" fn() -> Id>(f)();
    let r = !d.is_null() && yes_(d, "CGSSessionScreenIsLocked");
    send!(d, c"release"; ());
    r
}
fn put(l: &str, me: usize) {
    unsafe {
        let o = parsed(l);
        let (k, level, again) = (word(o, "k"), send!(get(o, "level"), c"intValue"; i32), yes_(o, "again"));
        if wanted(&k) != me { return; }
        let c = send!(new(c"UNMutableNotificationContent"), c"autorelease");
        // what is not for everybody is not for a locked screen: the app may have other words for that. When it is locked later the settings of macOS say what one sees of it (`kind`)
        let hide = get(o, "hide");
        let shut = !hide.is_null() && locked();
        let from = if shut { hide } else { o };
        send!(c, c"setTitle:", text(&word(from, "title")) => Id; ());
        send!(c, c"setSubtitle:", text(&word(o, "app")) => Id; ());
        send!(c, c"setBody:", text(&word(from, "text")) => Id; ());
        send!(c, c"setThreadIdentifier:", text(&word(o, "thread")) => Id; ());
        if level == 2 && !again { send!(c, c"setSound:", send!(class(c"UNNotificationSound"), c"defaultSound") => Id; ()); }
        // (macOS 12) one that only is there: UNNotificationInterruptionLevelPassive; otherwise a banner: Active
        if knows(c, c"setInterruptionLevel:") { send!(c, c"setInterruptionLevel:", (level > 0 && !again) as usize => usize; ()); }
        // for `will`
        let how = send!(class(c"NSDictionary"), c"dictionaryWithObject:forKey:", text(&format!("{}{}{}", if again { 0 } else { level }, yes_(o, "front") as u8, yes_(o, "heads") as u8)) => Id, text("how") => Id);
        send!(c, c"setUserInfo:", how => Id; ());
        if !shut { if let Some(p) = picture(&word(o, "pic")) { send!(c, c"setAttachments:", array(&[p]) => Id; ()); } }
        let (id, kind) = kind(o);
        send!(c, c"setCategoryIdentifier:", text(&id) => Id; ());
        let r = send!(send!(class(c"UNNotificationRequest"), c"requestWithIdentifier:content:trigger:", text(&k) => Id, c => Id, NIL => Id), c"retain") as usize;
        let kind = send!(kind, c"retain") as usize;
        // macOS has to know the buttons before the notification. All kinds are set at once, those that older ones still need among them, and it does so later: whoever asks again waits for that
        send!(center(), c"getNotificationCategoriesWithCompletionHandler:", once(move |s, _| {
            let old = list(send!(s, c"allObjects"));
            if old.iter().any(|x| string(send!(*x, c"identifier")) == id) { send!(kind as Id, c"release"; ()); return add(r, me); }
            let keep = if old.len() < 100 { &old[..] } else { &[] };
            // (the set keeps it)
            let l: Vec<Id> = keep.iter().copied().chain([kind as Id]).collect();
            send!(center(), c"setNotificationCategories:", send!(class(c"NSSet"), c"setWithArray:", array(&l) => Id) => Id; ());
            send!(kind as Id, c"release"; ());
            send!(center(), c"getNotificationCategoriesWithCompletionHandler:", once(move |_, _| add(r, me)) => Id; ());
        }) => Id; ());
    }
}
unsafe fn add(r: usize, me: usize) {
    let r = r as Id;
    let k = string(send!(r, c"identifier"));
    if wanted(&k) != me { send!(r, c"release"; ()); return; }
    send!(center(), c"addNotificationRequest:withCompletionHandler:", r => Id, once(move |e, _| if e.is_null() { eprintln!("notifications: {k} is there"); if wanted(&k) == 0 { away(&[k]) } } else { eprintln!("notifications: {k} is not there: {}", why(e)) }) => Id; ());
    send!(r, c"release"; ());
}
/// Its buttons and what one sees of it on a locked screen. macOS knows that by a name, and the same has the same name also the next time.
unsafe fn kind(o: Id) -> (String, Id) {
    let (mut l, mut name) = (vec![], String::new());
    for a in list(get(o, "acts")) {
        let (t, r, open) = (word(a, "t"), get(a, "r"), yes_(a, "open"));
        // (a name for the button, which comes back; one that opens something brings the window to the front)
        let id = format!("{}{}", if open { 'o' } else { 'a' }, send!(get(a, "n"), c"intValue"; i32));
        let how = if open { 1usize << 2 } else { 0 };
        name += &format!("{id}\0{t}\0{}\0", if r.is_null() { "-".into() } else { string(r) });
        l.push(if r.is_null() { send!(class(c"UNNotificationAction"), c"actionWithIdentifier:title:options:", text(&id) => Id, text(&t) => Id, how => usize) }
            else { send!(class(c"UNTextInputNotificationAction"), c"actionWithIdentifier:title:options:textInputButtonTitle:textInputPlaceholder:", text(&id) => Id, text(&t) => Id, how => usize, text(tr!("Send")) => Id, r => Id) });
    }
    let hide = get(o, "hide");
    let say = if hide.is_null() { String::new() } else { word(hide, "text") };
    name += &say;
    let id = format!("{:016x}", name.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)));
    // it is to say when one is swept away; one that everybody may read keeps its title
    let how = 1usize | if hide.is_null() { 1 << 2 } else { 0 };
    let c = class(c"UNNotificationCategory");
    let k = if !say.is_empty() && knows(c, c"categoryWithIdentifier:actions:intentIdentifiers:hiddenPreviewsBodyPlaceholder:options:") { send!(c, c"categoryWithIdentifier:actions:intentIdentifiers:hiddenPreviewsBodyPlaceholder:options:", text(&id) => Id, array(&l) => Id, array(&[]) => Id, text(&say) => Id, how => usize) }
        else { send!(c, c"categoryWithIdentifier:actions:intentIdentifiers:options:", text(&id) => Id, array(&l) => Id, array(&[]) => Id, how => usize) };
    (id, k)
}
/// "data:image/png;base64,...": macOS wants a file, and takes it away
unsafe fn picture(d: &str) -> Option<Id> {
    static N: AtomicUsize = AtomicUsize::new(0);
    let (what, d) = d.strip_prefix("data:image/")?.split_once(";base64,")?;
    let b = send!(send!(send!(class(c"NSData"), c"alloc"), c"initWithBase64EncodedString:options:", text(d) => Id, 0 => usize), c"autorelease");
    let f = std::env::temp_dir().join(format!("tinydroid-note-{}-{}.{what}", std::process::id(), N.fetch_add(1, Relaxed)));
    let f = f.to_string_lossy();
    if b.is_null() || send!(b, c"writeToFile:atomically:", text(&f) => Id, 1 => i8; i8) == 0 { eprintln!("notifications: no picture in {f}"); return None; }
    let mut e = NIL;
    let a = send!(class(c"UNNotificationAttachment"), c"attachmentWithIdentifier:URL:options:error:", text("") => Id, send!(class(c"NSURL"), c"fileURLWithPath:", text(&f) => Id) => Id, NIL => Id, &mut e => *mut Id);
    if a.is_null() { eprintln!("notifications: the picture was not taken: {}", why(e)); let _ = std::fs::remove_file(&*f); return None; }
    Some(a)
}

const METHODS: &[(&CStr, *const (), &CStr)] = &[(c"userNotificationCenter:willPresentNotification:withCompletionHandler:", will as *const (), c"v@:@@@?"), (c"userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:", did as *const (), c"v@:@@@?")];
/// What macOS is to show of it while Tinydroid is the program in front; nobody asks for that otherwise. `how`: level, whether its app is in front, whether a phone would put it over that app
fn shows(how: &[u8]) -> isize {
    // in the list, a banner, a sound
    const LIST: isize = 1 << 3;
    const BANNER: isize = 1 << 4;
    const SOUND: isize = 1 << 1;
    match how { [_, b'1', b'0'] => 0, [b'1', ..] => LIST | BANNER, [b'2', ..] => LIST | BANNER | SOUND, _ => LIST }
}
extern "C" fn will(_: Id, _: Id, _: Id, n: Id, done: Id) { unsafe { let i = send!(send!(send!(n, c"request"), c"content"), c"userInfo"); answer(done, shows(word(i, "how").as_bytes())) } }
/// Somebody has done something with one of them. That may be what macOS has started the program for: the line waits until the device is there.
extern "C" fn did(_: Id, _: Id, _: Id, r: Id, done: Id) {
    unsafe {
        let k = string(send!(send!(send!(r, c"notification"), c"request"), c"identifier"));
        let a = string(send!(r, c"actionIdentifier"));
        let t = if knows(r, c"userText") { string(send!(r, c"userText")) } else { String::new() };
        eprintln!("notifications: {k}: {}", a.rsplit('.').next().unwrap_or(""));
        soon(move || match a.as_str() {
            "com.apple.UNNotificationDefaultActionIdentifier" => { front(); tell(&format!("sense note tap {k}")); }
            "com.apple.UNNotificationDismissActionIdentifier" => tell(&format!("sense note drop {k}")),
            _ => { if a.starts_with('o') { front(); } if let Some(n) = a.get(1..).and_then(|n| n.parse::<u32>().ok()) { tell(&format!("sense note do {k} {n} {t}")); } }
        });
        answer(done, 0)
    }
}
