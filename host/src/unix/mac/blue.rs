//! Bluetooth Low Energy for the page in the window: CoreBluetooth does what `navigator.bluetooth` does in Chrome, and window.js makes the latter out of it. The page asks in lines, `blue <number>
//! <what> ...`, and is answered with `tiny.blue(number, right, value)`; what happens by itself comes as `tiny.near`, `tiny.value` and `tiny.gone`. macOS asks its user when an app looks for
//! devices for the first time, and not before.
use super::objc::*;
use super::window::{bundle, js, quoted};
use std::ffi::CStr;
use std::time::Instant;

/// One that was seen: `tree` has its services, characteristics and descriptors in the order of the table, by their handles; `left` is how much of it is still to come. `wait`: what was asked, of
/// which part, and the number of the question. `out`: what is to be written without an answer as soon as there is room
struct Dev { id: String, it: Id, told: Option<Instant>, tree: Vec<(char, Id)>, left: usize, wait: Vec<(char, Id, u32)>, out: Vec<(u32, Id, Id)> }
struct State { manager: Id, me: Id, wait: Vec<u32>, scan: bool, devs: Vec<Dev> }
static mut B: State = State { manager: NIL, me: NIL, wait: vec![], scan: false, devs: vec![] };
#[allow(static_mut_refs)]
fn b() -> &'static mut State { unsafe { &mut B } }
const ON: isize = 5;

fn good(n: u32, v: &str) { js(&format!("tiny.blue({n}, true, {})", quoted(v))); }
unsafe fn bad(n: u32, e: Id) { js(&format!("tiny.blue({n}, false, {}, {})", quoted(&if e.is_null() { "it is gone".into() } else { string(send!(e, c"localizedDescription")) }), if e.is_null() { 0 } else { send!(e, c"code"; isize) })); }
/// A name that the library has for something
unsafe fn named(n: &CStr) -> Id { let p = far(c"/System/Library/Frameworks/CoreBluetooth.framework/CoreBluetooth", n) as *const Id; if p.is_null() { NIL } else { *p } }
/// May Tinydroid use it? 0: nobody has been asked yet, 1 and 2: no, 3: yes. (Without the text in the Info.plist of a Tinydroid.app the system would end this program.)
unsafe fn may() -> isize { if bundle().is_none() || !load("CoreBluetooth") { return 2; } let c = class(c"CBManager"); if knows(c, c"authorization") { send!(c, c"authorization"; isize) } else { 3 } }
unsafe fn state() -> isize { let m = b().manager; if m.is_null() { 0 } else { send!(m, c"state"; isize) } }
unsafe fn begin() {
    let t = b();
    if !t.manager.is_null() || matches!(may(), 1 | 2) { return; }
    t.me = send!(send!(make(c"TinydroidBlue", METHODS), c"alloc"), c"init");
    // (the page says that Bluetooth is off, and only when somebody wants it)
    let how = send!(class(c"NSDictionary"), c"dictionaryWithObject:forKey:", yes(false) => Id, named(c"CBCentralManagerOptionShowPowerAlertKey") => Id);
    t.manager = send!(send!(class(c"CBCentralManager"), c"alloc"), c"initWithDelegate:queue:options:", t.me => Id, NIL => Id, how => Id);
}
unsafe fn look() {
    let t = b();
    if t.manager.is_null() || state() != ON { return; }
    if !t.scan { send!(t.manager, c"stopScan"; ()); return; }
    let how = send!(class(c"NSDictionary"), c"dictionaryWithObject:forKey:", yes(true) => Id, named(c"CBCentralManagerScanOptionAllowDuplicatesKey") => Id);
    send!(t.manager, c"scanForPeripheralsWithServices:options:", NIL => Id, how => Id; ());
}
unsafe fn dev(p: Id) -> Option<&'static mut Dev> { b().devs.iter_mut().find(|d| d.it == p) }
unsafe fn id(p: Id) -> String { string(send!(send!(p, c"identifier"), c"UUIDString")) }
/// The one with this name, also from another day
unsafe fn find(name: &str) -> Option<&'static mut Dev> {
    let t = b();
    if !t.devs.iter().any(|d| d.id == name) && !t.manager.is_null() {
        let u = send!(send!(class(c"NSUUID"), c"alloc"), c"initWithUUIDString:", text(name) => Id);
        if !u.is_null() { for p in list(send!(t.manager, c"retrievePeripheralsWithIdentifiers:", array(&[u]) => Id)) { seen(p); } }
    }
    t.devs.iter_mut().find(|d| d.id == name)
}
unsafe fn seen(p: Id) -> &'static mut Dev {
    let t = b();
    let i = t.devs.iter().position(|d| d.it == p).unwrap_or_else(|| {
        send!(p, c"retain");
        send!(p, c"setDelegate:", t.me => Id; ());
        t.devs.push(Dev { id: id(p), it: p, told: None, tree: vec![], left: 0, wait: vec![], out: vec![] });
        t.devs.len() - 1
    });
    &mut t.devs[i]
}
impl Dev {
    /// The question of this kind that waits longest
    fn asked(&mut self, k: char, of: Id) -> Option<u32> { let i = self.wait.iter().position(|w| w.0 == k && w.1 == of)?; Some(self.wait.remove(i).2) }
    unsafe fn over(&mut self, k: char, of: Id, v: &str, e: Id) { if let Some(n) = self.asked(k, of) { if e.is_null() { good(n, v) } else { bad(n, e) } } }
    unsafe fn forget(&mut self) { for (_, o) in self.tree.drain(..) { send!(o, c"release"; ()); } self.left = 0; }
    /// Everything about its services has come: the table, a word for each of them
    unsafe fn table(&mut self) {
        if self.left > 0 { return; }
        self.forget();
        let mut v = vec![];
        let word = |x: Id| string(send!(send!(x, c"UUID"), c"UUIDString"));
        for s in list(send!(self.it, c"services")) {
            v.push(format!("s:{}", word(s))); self.tree.push(('s', s));
            for c in list(send!(s, c"characteristics")) {
                v.push(format!("c:{}:{}", word(c), send!(c, c"properties"; usize) & 0xff)); self.tree.push(('c', c));
                for d in list(send!(c, c"descriptors")) { v.push(format!("d:{}", word(d))); self.tree.push(('d', d)); }
            }
        }
        for (_, o) in &self.tree { send!(*o, c"retain"); }
        while let Some(n) = self.asked('l', NIL) { good(n, &v.join(" ")); }
    }
    unsafe fn flow(&mut self) {
        while !self.out.is_empty() && (!knows(self.it, c"canSendWriteWithoutResponse") || send!(self.it, c"canSendWriteWithoutResponse"; i8) != 0) {
            let (n, c, d) = self.out.remove(0);
            send!(self.it, c"writeValue:forCharacteristic:type:", d => Id, c => Id, 1 => isize; ());
            send!(d, c"release"; ());
            good(n, "");
        }
    }
}
unsafe fn hex(d: Id) -> String { if d.is_null() { return String::new(); } let (p, n) = (send!(d, c"bytes"; *const u8), send!(d, c"length"; usize)); if n == 0 { String::new() } else { std::slice::from_raw_parts(p, n).iter().map(|b| format!("{b:02x}")).collect() } }
unsafe fn data(h: &str) -> Id { let v: Vec<u8> = (0..h.len() / 2).filter_map(|i| u8::from_str_radix(h.get(2 * i..2 * i + 2)?, 16).ok()).collect(); send!(send!(class(c"NSData"), c"alloc"), c"initWithBytes:length:", v.as_ptr() => *const u8, v.len() => usize) }

pub fn ask(line: &str) {
    let w: Vec<&str> = line.split(' ').collect();
    let Some(n) = w.first().and_then(|n| n.parse::<u32>().ok()) else { return };
    let at = |i: usize| w.get(i).copied().unwrap_or("");
    unsafe {
        match at(1) {
            // before anybody has asked for a device nobody has to decide anything: it is there, as far as one can say
            "there" => match may() { 1 | 2 => good(n, ""), 0 => good(n, "yes"), _ => { begin(); if state() < 2 { b().wait.push(n) } else { good(n, if state() == ON { "yes" } else { "" }) } } },
            "scan" => { b().scan = at(2) == "on"; if b().scan { begin(); } look(); good(n, &if may() == 2 || may() == 1 { 3 } else { state() }.to_string()); }
            what => {
                let Some(d) = find(at(2)) else { return bad(n, NIL) };
                let part = at(3).parse::<usize>().ok().and_then(|i| d.tree.get(i)).copied();
                match (what, part) {
                    ("open", _) => { d.wait.push(('o', NIL, n)); send!(b().manager, c"connectPeripheral:options:", d.it => Id, NIL => Id; ()); }
                    ("close", _) => { send!(b().manager, c"cancelPeripheralConnection:", d.it => Id; ()); while let Some(o) = d.asked('o', NIL) { bad(o, NIL); } good(n, ""); }
                    ("list", _) => { d.wait.push(('l', NIL, n)); send!(d.it, c"discoverServices:", NIL => Id; ()); }
                    ("read", Some(('c', o))) => { d.wait.push(('r', o, n)); send!(d.it, c"readValueForCharacteristic:", o => Id; ()); }
                    ("read", Some(('d', o))) => { d.wait.push(('r', o, n)); send!(d.it, c"readValueForDescriptor:", o => Id; ()); }
                    ("write", Some(('c', o))) if at(4) == "0" => { d.out.push((n, o, data(at(5)))); d.flow(); }
                    ("write", Some((k, o))) => {
                        let v = data(at(5));
                        d.wait.push(('w', o, n));
                        if k == 'c' { send!(d.it, c"writeValue:forCharacteristic:type:", v => Id, o => Id, 0 => isize; ()); } else { send!(d.it, c"writeValue:forDescriptor:", v => Id, o => Id; ()); }
                        send!(v, c"release"; ());
                    }
                    ("tell", Some(('c', o))) => { d.wait.push(('n', o, n)); send!(d.it, c"setNotifyValue:forCharacteristic:", (at(4) == "1") as i8 => i8, o => Id; ()); }
                    _ => bad(n, NIL),
                }
            }
        }
    }
}

const METHODS: &[(&CStr, *const (), &CStr)] = &[
    (c"centralManagerDidUpdateState:", changed as *const (), c"v@:@"), (c"centralManager:didDiscoverPeripheral:advertisementData:RSSI:", near as *const (), c"v@:@@@@"),
    (c"centralManager:didConnectPeripheral:", open as *const (), c"v@:@@"), (c"centralManager:didFailToConnectPeripheral:error:", closed as *const (), c"v@:@@@"), (c"centralManager:didDisconnectPeripheral:error:", closed as *const (), c"v@:@@@"),
    (c"peripheral:didDiscoverServices:", services as *const (), c"v@:@@"), (c"peripheral:didDiscoverCharacteristicsForService:error:", parts as *const (), c"v@:@@@"), (c"peripheral:didDiscoverDescriptorsForCharacteristic:error:", more as *const (), c"v@:@@@"),
    (c"peripheral:didUpdateValueForCharacteristic:error:", value as *const (), c"v@:@@@"), (c"peripheral:didUpdateValueForDescriptor:error:", noted as *const (), c"v@:@@@"),
    (c"peripheral:didWriteValueForCharacteristic:error:", written as *const (), c"v@:@@@"), (c"peripheral:didWriteValueForDescriptor:error:", written as *const (), c"v@:@@@"),
    (c"peripheral:didUpdateNotificationStateForCharacteristic:error:", hears as *const (), c"v@:@@@"), (c"peripheralIsReadyToSendWriteWithoutResponse:", room as *const (), c"v@:@"), (c"peripheral:didModifyServices:", other as *const (), c"v@:@@"),
];
extern "C" fn changed(_: Id, _: Id, _: Id) {
    unsafe {
        let s = state();
        if s < 2 { return; }
        for n in std::mem::take(&mut b().wait) { good(n, if s == ON { "yes" } else { "" }); }
        // (without a radio everything is gone, and nobody says so)
        if s != ON { for d in &mut b().devs { closed(NIL, NIL, NIL, d.it, NIL); } }
        look();
        js(&format!("tiny.radio({s})"));
    }
}
extern "C" fn near(_: Id, _: Id, _: Id, p: Id, a: Id, rssi: Id) {
    unsafe {
        let d = seen(p);
        // some say it a hundred times a second
        if d.told.is_some_and(|t| t.elapsed().as_millis() < 300) { return; }
        d.told = Some(Instant::now());
        let of = |k| send!(a, c"objectForKey:", named(k) => Id);
        let name = Some(string(of(c"CBAdvertisementDataLocalNameKey"))).filter(|n| !n.is_empty()).unwrap_or_else(|| string(send!(p, c"name")));
        let l: Vec<String> = [c"CBAdvertisementDataServiceUUIDsKey", c"CBAdvertisementDataOverflowServiceUUIDsKey"].into_iter().flat_map(|k| list(of(k))).map(|u| quoted(&string(send!(u, c"UUIDString")))).collect();
        js(&format!("tiny.near({}, {}, {}, [{}], '{}')", quoted(&d.id), quoted(&name), send!(rssi, c"integerValue"; isize), l.join(", "), hex(of(c"CBAdvertisementDataManufacturerDataKey"))));
    }
}
extern "C" fn open(_: Id, _: Id, _: Id, p: Id) { unsafe { if let Some(d) = dev(p) { let n = send!(p, c"maximumWriteValueLengthForType:", 1 => isize; usize); while let Some(q) = d.asked('o', NIL) { good(q, &n.to_string()); } } } }
extern "C" fn closed(_: Id, _: Id, _: Id, p: Id, e: Id) {
    unsafe {
        let Some(d) = dev(p) else { return };
        d.forget();
        for (_, _, n) in std::mem::take(&mut d.wait) { bad(n, e); }
        for (n, _, v) in std::mem::take(&mut d.out) { send!(v, c"release"; ()); bad(n, e); }
        js(&format!("tiny.gone({})", quoted(&d.id)));
    }
}
extern "C" fn services(_: Id, _: Id, p: Id, e: Id) {
    unsafe {
        let Some(d) = dev(p) else { return };
        if !e.is_null() { return d.over('l', NIL, "", e); }
        let l = list(send!(p, c"services"));
        d.left = l.len();
        for s in l { send!(p, c"discoverCharacteristics:forService:", NIL => Id, s => Id; ()); }
        d.table();
    }
}
// (a part that does not want to be looked at is empty, and the others count)
extern "C" fn parts(_: Id, _: Id, p: Id, s: Id, _: Id) { unsafe { if let Some(d) = dev(p) { let l = list(send!(s, c"characteristics")); d.left += l.len(); d.left = d.left.saturating_sub(1); for c in l { send!(p, c"discoverDescriptorsForCharacteristic:", c => Id; ()); } d.table(); } } }
extern "C" fn more(_: Id, _: Id, p: Id, _: Id, _: Id) { unsafe { if let Some(d) = dev(p) { d.left = d.left.saturating_sub(1); d.table(); } } }
/// Something that was asked for, or that comes by itself: macOS says both in the same way.
extern "C" fn value(_: Id, _: Id, p: Id, c: Id, e: Id) {
    unsafe {
        let Some(d) = dev(p) else { return };
        let v = hex(send!(c, c"value"));
        if d.wait.iter().any(|w| w.0 == 'r' && w.1 == c) { d.over('r', c, &v, e); } else if e.is_null() { if let Some(i) = d.tree.iter().position(|t| t.1 == c) { js(&format!("tiny.value({}, {i}, '{v}')", quoted(&d.id))); } }
    }
}
/// The value of a descriptor is a text, a number or bytes, whatever macOS makes of it.
extern "C" fn noted(_: Id, _: Id, p: Id, o: Id, e: Id) {
    unsafe {
        let v = send!(o, c"value");
        let h = if knows(v, c"bytes") { hex(v) } else if knows(v, c"UTF8String") { string(v).bytes().map(|b| format!("{b:02x}")).collect() } else if knows(v, c"unsignedShortValue") { let n = send!(v, c"unsignedShortValue"; u16); format!("{:02x}{:02x}", n & 255, n >> 8) } else { String::new() };
        if let Some(d) = dev(p) { d.over('r', o, &h, e); }
    }
}
extern "C" fn written(_: Id, _: Id, p: Id, o: Id, e: Id) { unsafe { if let Some(d) = dev(p) { d.over('w', o, "", e); } } }
extern "C" fn hears(_: Id, _: Id, p: Id, o: Id, e: Id) { unsafe { if let Some(d) = dev(p) { d.over('n', o, "", e); } } }
extern "C" fn room(_: Id, _: Id, p: Id) { unsafe { if let Some(d) = dev(p) { d.flow(); } } }
/// It has other services now: whoever holds one of the old ones has nothing in his hands. The page asks for the table again.
extern "C" fn other(_: Id, _: Id, p: Id, _: Id) { unsafe { if let Some(d) = dev(p) { d.forget(); js(&format!("tiny.other({})", quoted(&d.id))); } } }
