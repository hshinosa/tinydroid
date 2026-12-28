// Follows Android's libcamera2ndk (Apache-2.0), see NOTICE
//! libcamera2ndk: the camera for native code. What only holds something is here: tags and their values (ACameraMetadata), requests, targets and outputs. What has to do with a camera
//! goes to java/tinydroid/NdkCamera.java, which speaks with the same service as android.hardware.camera2 does (Lens.java), so frames, results and permissions are the same.
use super::hle::*;
use super::proc::*;
use crate::fw::eye::{self, Meta};
use crate::fw::view::SurfRc;
use crate::vm::*;

const WRONG: u64 = -10001i32 as u32 as u64;
const NOT_FOUND: u64 = -10004i32 as u32 as u64;
const NOT_NOW: u64 = -10008i32 as u32 as u64;

/// ACameraMetadata. `l`: what ACameraMetadata_getAllTags has shown
struct Info { m: Meta, l: Vec<u32> }
/// A window as the app names it, and what it stands for: that stays, also when the app has given the window back already
type Target = (u64, SurfRc);
/// ACaptureRequest
struct Req { set: Info, to: Vec<Target>, context: u64 }
/// ACaptureSessionOutput: `shared` ones have several windows. `part`: it wants the pictures of one of the cameras that make up this one
#[derive(Clone)]
struct Out { to: Vec<Target>, shared: bool, part: bool }

/// What a request may say; anything else is refused
const ASKED: &[(&str, &str)] = &[
    ("colorCorrection", "mode transform gains aberrationMode"), ("control", "aeAntibandingMode aeExposureCompensation aeLock aeMode aeRegions aeTargetFpsRange aePrecaptureTrigger afMode afRegions afTrigger awbLock awbMode awbRegions captureIntent effectMode mode sceneMode videoStabilizationMode postRawSensitivityBoost enableZsl extendedSceneMode zoomRatio"),
    ("edge", "mode"), ("flash", "mode"), ("hotPixel", "mode"), ("jpeg", "gpsCoordinates gpsProcessingMethod gpsTimestamp orientation quality thumbnailQuality thumbnailSize"), ("lens", "aperture filterDensity focalLength focusDistance opticalStabilizationMode"), ("noiseReduction", "mode"), ("scaler", "cropRegion"),
    ("sensor", "exposureTime frameDuration sensitivity testPatternData testPatternMode"), ("shading", "mode"), ("statistics", "faceDetectMode hotPixelMapMode lensShadingMapMode oisDataMode"), ("tonemap", "curveBlue curveGreen curveRed mode gamma presetCurve"), ("blackLevel", "lock"), ("distortionCorrection", "mode"),
];
/// What the list of all tags does not show
const HIDDEN: &[(&str, &str)] = &[
    ("control", "sceneModeOverrides aePrecaptureId afTriggerId"), ("demosaic", "mode"), ("edge", "strength"), ("flash", "firingPower firingTime colorTemperature maxEnergy"), ("flash.info", "chargeDuration"), ("jpeg", "maxSize size"), ("noiseReduction", "strength"), ("quirks", "meteringCropRegion triggerAfWithAuto useZslFormat"),
    ("request", "inputStreams metadataMode outputStreams type maxNumReprocessStreams"), ("scaler", "availableRawMinDurations availableRawSizes"), ("sensor", "baseGainFactor profileHueSatMapDimensions temperature profileHueSatMap profileToneCurve opaqueRawSize"), ("shading", "strength"), ("statistics", "histogramMode sharpnessMapMode histogram sharpnessMap"),
    ("statistics.info", "histogramBucketCount maxHistogramCount maxSharpnessMapValue sharpnessMapSize"), ("info", "supportedBufferManagementVersion"), ("depth", "maxDepthSamples"), ("heic.info", "supported maxJpegAppSegmentsCount"),
];

fn at<T>(h: u64) -> &'static mut T { unsafe { &mut *(h as usize as *mut T) } }
fn done<T>(h: u64) -> NRes { crate::free::<T>(h as i64); Ok(0) }
fn target(w: u64) -> Target { (w, super::ndk::window_surface(w)) }
fn mark(s: &SurfRc) -> i64 { std::rc::Rc::as_ptr(s) as usize as i64 }
impl Info {
    fn new(m: Meta) -> Info { Info { m, l: vec![] } }
    fn get(&self, tag: u32, to: u64) -> NRes {
        let (Some(v), Some(k)) = (self.m.get(&tag).filter(|v| !v.is_empty()), eye::kind(tag)) else { return Ok(NOT_FOUND) };
        // {tag, type, how many, where}
        w32(to, tag); w32(to + 4, k as u32); w32(to + 8, (v.len() / eye::TYPES[k].1) as u32); w64(to + 16, v.as_ptr() as usize as u64);
        Ok(0)
    }
    fn tags(&mut self, n: u64, to: u64) -> NRes {
        if self.l.is_empty() { self.l = self.m.keys().copied().filter(|t| !eye::among(*t, HIDDEN)).collect(); }
        w32(n, self.l.len() as u32); w64(to, self.l.as_ptr() as usize as u64);
        Ok(0)
    }
    /// The values of a tag, of the type with this number in eye::TYPES
    fn set(&mut self, k: usize, tag: u32, n: u32, from: u64) -> NRes {
        if n > 0 && from == 0 || !eye::among(tag, ASKED) || eye::kind(tag) != Some(k) { return Ok(WRONG); }
        self.l.clear();
        if n == 0 { self.m.remove(&tag); } else { self.m.insert(tag, unsafe { std::slice::from_raw_parts(from as usize as *const u8, n as usize * eye::TYPES[k].1) }.to_vec()); }
        Ok(0)
    }
}
/// What a camera can do, as native code sees it: a photo has the format JPEG, which is only the name of a block of bytes in the service. The times have both names, as on a phone.
fn shown(m: &mut Meta) {
    let format = |r: &[u8]| r.iter().rev().skip_while(|b| **b == 0).eq([0x21u8].iter());
    if let Some(v) = eye::tag("android.scaler.availableStreamConfigurations").and_then(|t| m.get_mut(&t)) { for r in v.chunks_exact_mut(16) { if format(&r[..4]) { r[..4].copy_from_slice(&256u32.to_le_bytes()); } } }
    for n in ["android.scaler.availableMinFrameDurations", "android.scaler.availableStallDurations"] {
        if let Some(v) = eye::tag(n).and_then(|t| m.get_mut(&t)) { *v = v.chunks_exact(32).flat_map(|r| { let mut o = r.to_vec(); if format(&r[..8]) { o.extend(256u64.to_le_bytes()); o.extend(&r[8..]); } o }).collect(); }
    }
}

/// What java/tinydroid/NdkCamera.java does, in the order of its numbers
const FNS: &[&str] = &[
    "ACameraManager_getCameraIdList", "ACameraManager_getCameraCharacteristics", "ACameraManager_openCamera", "ACameraManager_registerAvailabilityCallback", "ACameraManager_unregisterAvailabilityCallback", "ACameraManager_registerExtendedAvailabilityCallback", "ACameraManager_unregisterExtendedAvailabilityCallback",
    "ACameraManager_deleteCameraIdList", "ACameraDevice_close", "ACameraDevice_getId", "ACameraDevice_createCaptureRequest", "ACameraDevice_createCaptureRequest_withPhysicalIds", "ACameraDevice_createCaptureSession", "ACameraDevice_createCaptureSessionWithSessionParameters", "ACameraDevice_isSessionConfigurationSupported",
    "ACameraCaptureSession_close", "ACameraCaptureSession_getDevice", "ACameraCaptureSession_capture", "ACameraCaptureSession_logicalCamera_capture", "ACameraCaptureSession_setRepeatingRequest", "ACameraCaptureSession_logicalCamera_setRepeatingRequest", "ACameraCaptureSession_stopRepeating", "ACameraCaptureSession_abortCaptures",
    "ACameraCaptureSession_updateSharedOutput",
];
const CLASS: &str = "Ltinydroid/NdkCamera;";
fn go(vm: &mut Vm, c: &mut Ctx) -> NRes {
    fn call(vm: &mut Vm, op: u32) -> NRes { let x = std::array::from_fn(|i| vm.ctx().unwrap().cpu.x[i]); super::mediandk::ask(vm, CLASS, op, x) }
    let n = name(unsafe { *((c.cpu.pc - 4) as usize as *const u32) >> 5 & 0xffff } as u16);
    let op = FNS.iter().position(|f| *f == n).unwrap() as u32;
    // (first of all, as in mediandk.rs)
    super::jni::ready(vm, CLASS)?;
    if vm.t().peer != 0 { call(vm, op) } else { super::jni::with_java(vm, c, op, call) }
}

pub fn functions(r: &mut dyn Table) {
    macro_rules! x { ($c:ident, $i:expr) => { $c.cpu.x[$i] } }
    /// Nothing may be missing among these arguments
    macro_rules! need { ($c:ident, $($i:expr),*) => { if false $(|| x!($c, $i) == 0)* { return Ok(WRONG); } } }
    for n in FNS { r.f(n, go); }
    // (there is nothing in it: everybody asks the same service)
    r.f("ACameraManager_create", |_, _| Ok(4096));
    r.f("ACameraManager_delete", |_, _| Ok(0));

    // ---- tags ----
    r.f("ACameraMetadata_getConstEntry", |_, c| { need!(c, 0, 2); at::<Info>(x!(c, 0)).get(x!(c, 1) as u32, x!(c, 2)) });
    r.f("ACameraMetadata_getAllTags", |_, c| { need!(c, 0, 1, 2); at::<Info>(x!(c, 0)).tags(x!(c, 1), x!(c, 2)) });
    r.f("ACameraMetadata_copy", |_, c| Ok(if x!(c, 0) == 0 { 0 } else { crate::handle(Info::new(at::<Info>(x!(c, 0)).m.clone())) }));
    r.f("ACameraMetadata_free", |_, c| done::<Info>(x!(c, 0)));
    // (no camera here consists of several)
    r.f("ACameraMetadata_isLogicalMultiCamera", |_, _| Ok(0));
    // (env, a CameraCharacteristics or a CaptureResult)
    r.f("ACameraMetadata_fromCameraMetadata", |vm, c| {
        let o = super::jni::deref(vm, c, x!(c, 1));
        if o == 0 { return Ok(0); }
        let k = vm.heap.class_of(o);
        let Some((n, f)) = ["mProperties", "mResults"].into_iter().find_map(|n| vm.find_field(k, n.as_bytes(), Some(b"Landroid/hardware/camera2/impl/CameraMetadataNative;")).map(|f| (n, f))) else { return Ok(0) };
        let o = vm.load(o, f.off(), f.ty()) as u32;
        if o == 0 { return Ok(0); }
        let mut m = eye::meta(vm.get_field(o, "mMetadataPtr") as i64)?.clone();
        if n == "mProperties" { shown(&mut m); }
        Ok(crate::handle(Info::new(m)))
    });

    // ---- requests ----
    r.f("ACameraOutputTarget_create", |_, c| { need!(c, 0, 1); w64(x!(c, 1), crate::handle::<Target>(target(x!(c, 0)))); Ok(0) });
    r.f("ACameraOutputTarget_free", |_, c| done::<Target>(x!(c, 0)));
    r.f("ACaptureRequest_addTarget", |_, c| { need!(c, 0, 1); let (r, t) = (at::<Req>(x!(c, 0)), at::<Target>(x!(c, 1))); if !r.to.iter().any(|x| x.0 == t.0) { r.to.push(t.clone()); } Ok(0) });
    r.f("ACaptureRequest_removeTarget", |_, c| { need!(c, 0, 1); let w = at::<Target>(x!(c, 1)).0; at::<Req>(x!(c, 0)).to.retain(|x| x.0 != w); Ok(0) });
    r.f("ACaptureRequest_getConstEntry", |_, c| { need!(c, 0, 2); at::<Req>(x!(c, 0)).set.get(x!(c, 1) as u32, x!(c, 2)) });
    r.f("ACaptureRequest_getAllTags", |_, c| { need!(c, 0, 1, 2); at::<Req>(x!(c, 0)).set.tags(x!(c, 1), x!(c, 2)) });
    macro_rules! set { ($($n:expr, $k:expr;)*) => { $(r.f(concat!("ACaptureRequest_setEntry_", $n), |_, c| { need!(c, 0); at::<Req>(x!(c, 0)).set.set($k, x!(c, 1) as u32, x!(c, 2) as u32, x!(c, 3)) }); r.f(concat!("ACaptureRequest_setEntry_physicalCamera_", $n), |_, _| Ok(WRONG));)* } }
    set! { "u8", 0; "i32", 1; "float", 2; "i64", 3; "double", 4; "rational", 5; }
    r.f("ACaptureRequest_getConstEntry_physicalCamera", |_, _| Ok(WRONG));
    r.f("ACaptureRequest_setUserContext", |_, c| { need!(c, 0); at::<Req>(x!(c, 0)).context = x!(c, 1); Ok(0) });
    r.f("ACaptureRequest_getUserContext", |_, c| { need!(c, 0, 1); w64(x!(c, 1), at::<Req>(x!(c, 0)).context); Ok(0) });
    r.f("ACaptureRequest_copy", |_, c| Ok(if x!(c, 0) == 0 { 0 } else { copy(x!(c, 0)) }));
    r.f("ACaptureRequest_free", |_, c| done::<Req>(x!(c, 0)));

    // ---- where the pictures of a session go ----
    r.f("ACaptureSessionOutputContainer_create", |_, c| { need!(c, 0); w64(x!(c, 0), crate::handle::<Vec<Out>>(vec![])); Ok(0) });
    r.f("ACaptureSessionOutputContainer_free", |_, c| done::<Vec<Out>>(x!(c, 0)));
    // what the app does to an output later on does not change the one that is in there
    r.f("ACaptureSessionOutputContainer_add", |_, c| { need!(c, 0, 1); let (l, o) = (at::<Vec<Out>>(x!(c, 0)), at::<Out>(x!(c, 1))); if !l.iter().any(|x| same(x, o)) { l.push(o.clone()); } Ok(0) });
    r.f("ACaptureSessionOutputContainer_remove", |_, c| { need!(c, 0, 1); let o = at::<Out>(x!(c, 1)); at::<Vec<Out>>(x!(c, 0)).retain(|x| !same(x, o)); Ok(0) });
    fn new(w: u64, to: u64, shared: bool, part: bool) -> NRes { w64(to, crate::handle(Out { to: vec![target(w)], shared, part })); Ok(0) }
    r.f("ACaptureSessionOutput_create", |_, c| { need!(c, 0, 1); new(x!(c, 0), x!(c, 1), false, false) });
    r.f("ACaptureSessionSharedOutput_create", |_, c| { need!(c, 0, 1); new(x!(c, 0), x!(c, 1), true, false) });
    r.f("ACaptureSessionPhysicalOutput_create", |_, c| { need!(c, 0, 1, 2); new(x!(c, 0), x!(c, 2), false, true) });
    r.f("ACaptureSessionOutput_free", |_, c| done::<Out>(x!(c, 0)));
    // the first window always stays
    r.f("ACaptureSessionSharedOutput_add", |_, c| { need!(c, 0, 1); let o = at::<Out>(x!(c, 0)); if !o.shared { return Ok(NOT_NOW); } if o.to.iter().any(|t| t.0 == x!(c, 1)) { return Ok(WRONG); } o.to.push(target(x!(c, 1))); Ok(0) });
    r.f("ACaptureSessionSharedOutput_remove", |_, c| { need!(c, 0, 1); let o = at::<Out>(x!(c, 0)); if !o.shared { return Ok(NOT_NOW); } match o.to.iter().skip(1).position(|t| t.0 == x!(c, 1)) { Some(i) => { o.to.remove(i + 1); Ok(0) } None => Ok(WRONG) } });
}
fn same(a: &Out, b: &Out) -> bool { a.shared == b.shared && a.part == b.part && a.to.iter().map(|t| t.0).eq(b.to.iter().map(|t| t.0)) }
fn copy(h: u64) -> u64 { let r = at::<Req>(h); crate::handle(Req { set: Info::new(r.set.m.clone()), to: r.to.clone(), context: r.context }) }

pub fn register(n: &mut Nats) {
    n.class(CLASS);
    fn java(vm: &Vm, o: crate::heap::Ref) -> Result<&'static mut Meta, Trap> { eye::meta(vm.get_field(o, "mMetadataPtr") as i64) }
    // an ACameraMetadata with what a CameraMetadataNative has, which is empty afterwards. The second one: the number of the picture that this is a result of, or -1 for what a camera can do
    n.n("info", |vm, a| {
        let mut m = std::mem::take(java(vm, a.r(0))?);
        if a.j(1) < 0 { shown(&mut m); } else { for (t, v) in [("android.sync.frameNumber", a.j(1)), ("android.lens.info.shadingMapSize", 0)] { m.insert(eye::tag(t).unwrap(), v.to_le_bytes().to_vec()); } }
        Ok(crate::handle(Info::new(m)))
    });
    n.n("request", |vm, a| { let m = std::mem::take(java(vm, a.r(0))?); Ok(crate::handle(Req { set: Info::new(m), to: vec![], context: 0 })) });
    n.n("settings", |vm, a| { let m = at::<Req>(a.j(0) as u64).set.m.clone(); *java(vm, a.r(2))? = m; Ok(0) });
    n.n("copy", |_, a| Ok(copy(a.j(0) as u64)));
    n.n("drop", |_, a| if a.z(2) { done::<Req>(a.j(0) as u64) } else { done::<Info>(a.j(0) as u64) });
    // a number for each surface that a request is for
    n.n("targets", |vm, a| { let l: Vec<i64> = at::<Req>(a.j(0) as u64).to.iter().map(|t| mark(&t.1)).collect(); Ok(vm.arr_longs(&l) as u64) });
    // the outputs of a container, or a single one: {what kind, how many surfaces, for each its number and what a Surface of Java holds}
    n.n("outputs", |vm, a| {
        let h = a.j(0) as u64;
        let l = if a.z(2) { std::slice::from_ref(at::<Out>(h)) } else { &at::<Vec<Out>>(h)[..] };
        let l: Vec<i64> = l.iter().flat_map(|o| [o.shared as i64 | (o.part as i64) << 1, o.to.len() as i64].into_iter().chain(o.to.iter().flat_map(|t| [mark(&t.1), crate::handle(t.1.clone()) as i64]))).collect();
        Ok(vm.arr_longs(&l) as u64)
    });
    // a function of the app
    n.n("run", |vm, a| { let x: Vec<u64> = (0..vm.heap.len(a.r(2))).map(|i| vm.heap.r64(a.r(2), 8 + i * 8)).collect(); super::proc::call(vm, a.j(0) as u64, &x, |_, _, _| Ok(0), &[]) });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn n(s: &str) -> u32 { eye::tag(s).unwrap() }
    #[test]
    fn a_photo_is_a_jpeg_for_native_code() {
        let mut m = Meta::new();
        let i = |v: &[u32]| -> Vec<u8> { v.iter().flat_map(|v| v.to_le_bytes()).collect() };
        let l = |v: &[u64]| -> Vec<u8> { v.iter().flat_map(|v| v.to_le_bytes()).collect() };
        let (c, d) = (n("android.scaler.availableStreamConfigurations"), n("android.scaler.availableStallDurations"));
        m.insert(c, i(&[0x23, 640, 480, 0, 0x21, 640, 480, 0]));
        m.insert(d, l(&[0x23, 640, 480, 0, 0x21, 640, 480, 7]));
        shown(&mut m);
        assert_eq!((&m[&c], &m[&d]), (&i(&[0x23, 640, 480, 0, 256, 640, 480, 0]), &l(&[0x23, 640, 480, 0, 0x21, 640, 480, 7, 256, 640, 480, 7])));
    }
    #[test]
    fn what_a_request_may_say() {
        let mut r = Info::new(Meta::new());
        let v = [90i32, 0];
        let p = v.as_ptr() as usize as u64;
        // (its type, its tag, whether it is allowed at all, the values)
        assert_eq!(r.set(1, n("android.jpeg.orientation"), 1, p).ok(), Some(0));
        assert_eq!(r.set(0, n("android.jpeg.orientation"), 1, p).ok(), Some(WRONG));
        assert_eq!(r.set(1, n("android.sensor.orientation"), 1, p).ok(), Some(WRONG));
        assert_eq!(r.set(1, n("android.jpeg.orientation"), 1, 0).ok(), Some(WRONG));
        assert_eq!(r.set(1, 0x8000_0001, 1, p).ok(), Some(WRONG));
        let mut e = [0u64; 3];
        let to = e.as_mut_ptr() as usize as u64;
        assert_eq!(r.get(n("android.jpeg.orientation"), to).ok(), Some(0));
        let e = unsafe { std::ptr::read_volatile(&e) };
        assert_eq!((e[0] as u32, (e[0] >> 32) as u8, e[1] as u32, unsafe { *(e[2] as usize as *const i32) }), (0x7_0003, 1, 1, 90));
        assert_eq!(r.set(1, n("android.jpeg.orientation"), 0, 0).ok(), Some(0));
        assert_eq!(r.get(n("android.jpeg.orientation"), to).ok(), Some(NOT_FOUND));
        for l in [ASKED, HIDDEN] { for (s, t) in l { for t in t.split(' ') { assert!(eye::tag(&format!("android.{s}.{t}")).is_some_and(|t| eye::among(t, l)), "{s}.{t}"); } } }
    }
}
