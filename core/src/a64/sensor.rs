//! The sensors for native code (android/sensor.h): the same ones as for Java, fw/motion.rs. An ASensor is a place in the list there, an ASensorEventQueue the number of a queue.
use super::hle::*;
use super::proc::*;
use crate::fw::motion::{self, Kind, ALL};
use crate::fw::os::{wake_looper, Watch};
use crate::vm::*;
use std::ffi::CString;

/// Texts and the list as C wants them, once somebody asks
struct C { name: Vec<CString>, text: Vec<CString>, list: Vec<u64> }
fn c_side() -> &'static C {
    static S: std::sync::OnceLock<C> = std::sync::OnceLock::new();
    let s = |t: &str| CString::new(t).unwrap_or_default();
    S.get_or_init(|| C { name: ALL.iter().map(|k| s(k.name)).collect(), text: ALL.iter().map(|k| s(k.text)).collect(), list: ALL.iter().map(|k| k as *const Kind as usize as u64).collect() })
}
fn place(p: u64) -> Option<usize> { c_side().list.iter().position(|x| *x == p) }
fn find(vm: &mut Vm, id: i32) -> Option<u64> { if !crate::fw::senses::there(vm) { return None; } ALL.iter().position(|k| k.id == id).map(|i| c_side().list[i]) }
const BAD: u64 = -22i32 as u32 as u64;
/// Bytes of an ASensorEvent
const EVENT: u64 = 104;

pub fn functions(r: &mut dyn Table) {
    macro_rules! x { ($c:ident, $i:expr) => { $c.cpu.x[$i] } }
    for n in ["ASensorManager_getInstance", "ASensorManager_getInstanceForPackage"] { r.f(n, |_, _| Ok(4096)); }
    r.f("ASensorManager_getSensorList", |vm, c| { let l = &c_side().list; if x!(c, 1) != 0 { w64(x!(c, 1), l.as_ptr() as usize as u64); } Ok(if crate::fw::senses::there(vm) { l.len() as u64 } else { 0 }) });
    // the one that wakes the device is the usual one only for what speaks once
    r.f("ASensorManager_getDefaultSensor", |vm, c| Ok(find(vm, x!(c, 1) as i32).unwrap_or(0)));
    r.f("ASensorManager_getDefaultSensorEx", |vm, c| { let wake = x!(c, 2) as u8 != 0; Ok(find(vm, x!(c, 1) as i32).filter(|p| place(*p).is_some_and(|i| ALL[i].once == wake)).unwrap_or(0)) });
    for n in ["ASensorManager_createSharedMemoryDirectChannel", "ASensorManager_createHardwareBufferDirectChannel", "ASensorManager_destroyDirectChannel", "ASensorManager_configureDirectReport"] { r.f(n, |_, _| Ok(0)); }
    // ASensorEventQueue* (manager, looper, ident, callback, data)
    r.f("ASensorManager_createEventQueue", |vm, c| {
        let l = x!(c, 1) as usize;
        if l == 0 || l >= vm.ext.fw.loopers.len() { return Ok(0); }
        let n = motion::open(vm, l as u32, 0, true);
        let fd = motion::queue(vm, n).map_or(-1, |q| q.fd);
        vm.ext.fw.loopers[l].fds.push(Watch { fd, ident: if x!(c, 3) != 0 { -2 } else { x!(c, 2) as i32 }, call: x!(c, 3), data: x!(c, 4) });
        wake_looper(vm, l as u32);
        Ok(n as u64 + 1)
    });
    r.f("ASensorManager_destroyEventQueue", |vm, c| { if x!(c, 1) != 0 { motion::close(vm, x!(c, 1) as usize - 1); } Ok(0) });
    fn on(vm: &mut Vm, q: u64, s: u64, us: i32) -> NRes { let (Some(i), true) = (place(s), q != 0) else { return Ok(BAD) }; Ok(motion::enable(vm, q as usize - 1, i as i32 + 1, us) as u32 as u64) }
    r.f("ASensorEventQueue_registerSensor", |vm, c| on(vm, x!(c, 0), x!(c, 1), x!(c, 2) as i32));
    r.f("ASensorEventQueue_enableSensor", |vm, c| on(vm, x!(c, 0), x!(c, 1), 200_000));
    r.f("ASensorEventQueue_setEventRate", |vm, c| on(vm, x!(c, 0), x!(c, 1), x!(c, 2) as i32));
    r.f("ASensorEventQueue_disableSensor", |vm, c| { let (Some(i), true) = (place(x!(c, 1)), x!(c, 0) != 0) else { return Ok(BAD) }; Ok(motion::disable(vm, x!(c, 0) as usize - 1, i as i32 + 1) as u32 as u64) });
    r.f("ASensorEventQueue_requestAdditionalInfoEvents", |_, _| Ok(0));
    r.f("ASensorEventQueue_hasEvents", |vm, c| Ok(if x!(c, 0) == 0 { BAD } else { motion::due(vm, x!(c, 0) as usize - 1) as u64 }));
    // ssize_t (queue, events, how many there is room for)
    r.f("ASensorEventQueue_getEvents", |vm, c| {
        if x!(c, 0) == 0 || x!(c, 1) == 0 { return Ok(-22i64 as u64); }
        let (n, mut k) = (x!(c, 0) as usize - 1, 0);
        while k < x!(c, 2) {
            let Some((i, at, v)) = motion::take(vm, n) else { break };
            let e = x!(c, 1) + k * EVENT;
            for (o, v) in [(0, EVENT as u32), (4, i as u32 + 1), (8, ALL[i].id as u32), (12, 0), (88, 0), (92, 0), (96, 0), (100, 0)] { w32(e + o, v); }
            w64(e + 16, at);
            for (j, x) in v.iter().enumerate() { w32(e + 24 + j as u64 * 4, x.to_bits()); }
            // how sure it is stands behind the three numbers
            if matches!(ALL[i].id, 1 | 2 | 3 | 4 | 9 | 10) { w32(e + 36, 3); }
            k += 1;
        }
        motion::rearm(vm, n);
        Ok(k)
    });
    macro_rules! of { ($($n:expr, $i:ident => $v:expr, $no:expr;)*) => { $(r.f($n, |_, c| Ok(place(x!(c, 0)).map_or($no, |$i| ($v) as u64)));)* } }
    of! { "ASensor_getName", i => c_side().name[i].as_ptr() as usize, 0; "ASensor_getVendor", _i => c"Tinydroid".as_ptr() as usize, 0; "ASensor_getStringType", i => c_side().text[i].as_ptr() as usize, 0;
        "ASensor_getType", i => ALL[i].id, -1i32 as u32 as u64; "ASensor_getMinDelay", i => ALL[i].min() as u32, i32::MIN as u32 as u64; "ASensor_getHandle", i => i + 1, -1i32 as u32 as u64;
        "ASensor_getReportingMode", i => ALL[i].flags() >> 1, -1i32 as u32 as u64; "ASensor_isWakeUpSensor", i => ALL[i].flags() & 1, 0; }
    for n in ["ASensor_getFifoMaxEventCount", "ASensor_getFifoReservedEventCount", "ASensor_isDirectChannelTypeSupported", "ASensor_getHighestDirectReportRateLevel"] { r.f(n, |_, _| Ok(0)); }
    r.f("ASensor_getResolution", |_, c| { let v = place(x!(c, 0)).map_or(f32::NAN, |i| ALL[i].step); c.cpu.v[0] = [v.to_bits() as u64, 0]; Ok(x!(c, 0)) });
}
