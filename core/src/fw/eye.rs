// The table of tags follows Android's libcamera_metadata, and some texts its CameraMetadata (Apache-2.0), see NOTICE
//! What java/tinydroid/Eye.java, Lens.java and Shutter.java need from here: the settings and results of android.hardware.camera2, which Java keeps in native memory, what
//! kind of thing a Surface is, and pictures in another size.
use super::view::*;
use super::*;
use crate::gfx::paint::{Bmp, Fmt};
use crate::natives::lang::err;
use crate::video::{Frame, Shot};
use std::collections::BTreeMap;

/// Every section of tags has the numbers from its place in this list << 16 on. The names of its tags are in their order, each with the type of its values.
const TAGS: &[(&str, &str)] = &[
    ("colorCorrection", "mode:b transform:r gains:f aberrationMode:b availableAberrationModes:b"),
    ("control", "aeAntibandingMode:b aeExposureCompensation:i aeLock:b aeMode:b aeRegions:i aeTargetFpsRange:i aePrecaptureTrigger:b afMode:b afRegions:i afTrigger:b awbLock:b awbMode:b awbRegions:i captureIntent:b effectMode:b mode:b sceneMode:b videoStabilizationMode:b aeAvailableAntibandingModes:b aeAvailableModes:b aeAvailableTargetFpsRanges:i aeCompensationRange:i aeCompensationStep:r afAvailableModes:b availableEffects:b availableSceneModes:b availableVideoStabilizationModes:b awbAvailableModes:b maxRegions:i sceneModeOverrides:b aePrecaptureId:i aeState:b afState:b afTriggerId:i awbState:b availableHighSpeedVideoConfigurations:i aeLockAvailable:b awbLockAvailable:b availableModes:b postRawSensitivityBoostRange:i postRawSensitivityBoost:i enableZsl:b afSceneChange:b availableExtendedSceneModeMaxSizes:i availableExtendedSceneModeZoomRatioRanges:f extendedSceneMode:b zoomRatioRange:f zoomRatio:f"),
    ("demosaic", "mode:b"),
    ("edge", "mode:b strength:b availableEdgeModes:b"),
    ("flash", "firingPower:b firingTime:l mode:b colorTemperature:b maxEnergy:b state:b"),
    ("flash.info", "available:b chargeDuration:l"),
    ("hotPixel", "mode:b availableHotPixelModes:b"),
    ("jpeg", "gpsCoordinates:d gpsProcessingMethod:b gpsTimestamp:l orientation:i quality:b thumbnailQuality:b thumbnailSize:i availableThumbnailSizes:i maxSize:i size:i"),
    ("lens", "aperture:f filterDensity:f focalLength:f focusDistance:f opticalStabilizationMode:b facing:b poseRotation:f poseTranslation:f focusRange:f state:b intrinsicCalibration:f radialDistortion:f poseReference:b distortion:f"),
    ("lens.info", "availableApertures:f availableFilterDensities:f availableFocalLengths:f availableOpticalStabilization:b hyperfocalDistance:f minimumFocusDistance:f shadingMapSize:i focusDistanceCalibration:b"),
    ("noiseReduction", "mode:b strength:b availableNoiseReductionModes:b"),
    ("quirks", "meteringCropRegion:b triggerAfWithAuto:b useZslFormat:b usePartialResult:b partialResult:b"),
    ("request", "frameCount:i id:i inputStreams:i metadataMode:b outputStreams:i type:b maxNumOutputStreams:i maxNumReprocessStreams:i maxNumInputStreams:i pipelineDepth:b pipelineMaxDepth:b partialResultCount:i availableCapabilities:b availableRequestKeys:i availableResultKeys:i availableCharacteristicsKeys:i availableSessionKeys:i availablePhysicalCameraRequestKeys:i characteristicKeysNeedingPermission:i"),
    ("scaler", "cropRegion:i availableFormats:i availableJpegMinDurations:l availableJpegSizes:i availableMaxDigitalZoom:f availableProcessedMinDurations:l availableProcessedSizes:i availableRawMinDurations:l availableRawSizes:i availableInputOutputFormatsMap:i availableStreamConfigurations:i availableMinFrameDurations:l availableStallDurations:l croppingType:b availableRecommendedStreamConfigurations:i availableRecommendedInputOutputFormatsMap:i availableRotateAndCropModes:b rotateAndCrop:b"),
    ("sensor", "exposureTime:l frameDuration:l sensitivity:i referenceIlluminant1:b referenceIlluminant2:b calibrationTransform1:r calibrationTransform2:r colorTransform1:r colorTransform2:r forwardMatrix1:r forwardMatrix2:r baseGainFactor:r blackLevelPattern:i maxAnalogSensitivity:i orientation:i profileHueSatMapDimensions:i timestamp:l temperature:f neutralColorPoint:r noiseProfile:d profileHueSatMap:f profileToneCurve:f greenSplit:f testPatternData:i testPatternMode:i availableTestPatternModes:i rollingShutterSkew:l opticalBlackRegions:i dynamicBlackLevel:f dynamicWhiteLevel:i opaqueRawSize:i"),
    ("sensor.info", "activeArraySize:i sensitivityRange:i colorFilterArrangement:b exposureTimeRange:l maxFrameDuration:l physicalSize:f pixelArraySize:i whiteLevel:i timestampSource:b lensShadingApplied:b preCorrectionActiveArraySize:i"),
    ("shading", "mode:b strength:b availableModes:b"),
    ("statistics", "faceDetectMode:b histogramMode:b sharpnessMapMode:b hotPixelMapMode:b faceIds:i faceLandmarks:i faceRectangles:i faceScores:b histogram:i sharpnessMap:i lensShadingCorrectionMap:b lensShadingMap:f predictedColorGains:f predictedColorTransform:r sceneFlicker:b hotPixelMap:i lensShadingMapMode:b oisDataMode:b oisTimestamps:l oisXShifts:f oisYShifts:f"),
    ("statistics.info", "availableFaceDetectModes:b histogramBucketCount:i maxFaceCount:i maxHistogramCount:i maxSharpnessMapValue:i sharpnessMapSize:i availableHotPixelMapModes:b availableLensShadingMapModes:b availableOisDataModes:b"),
    ("tonemap", "curveBlue:f curveGreen:f curveRed:f mode:b maxCurvePoints:i availableToneMapModes:b gamma:f presetCurve:b"),
    ("led", "transmit:b availableLeds:b"),
    ("info", "supportedHardwareLevel:b version:b supportedBufferManagementVersion:b"),
    ("blackLevel", "lock:b"),
    ("sync", "frameNumber:l maxLatency:i"),
    ("reprocess", "effectiveExposureFactor:f maxCaptureStall:i"),
    ("depth", "maxDepthSamples:i availableDepthStreamConfigurations:i availableDepthMinFrameDurations:l availableDepthStallDurations:l depthIsExclusive:b availableRecommendedDepthStreamConfigurations:i availableDynamicDepthStreamConfigurations:i availableDynamicDepthMinFrameDurations:l availableDynamicDepthStallDurations:l"),
    ("logicalMultiCamera", "physicalIds:b sensorSyncType:b activePhysicalId:b"),
    ("distortionCorrection", "mode:b availableModes:b"),
    ("heic", "availableHeicStreamConfigurations:i availableHeicMinFrameDurations:l availableHeicStallDurations:l"),
    ("heic.info", "supported:b maxJpegAppSegmentsCount:b"),
];
/// The types by their letters above, and how many bytes a value has
pub const TYPES: [(u8, usize); 6] = [(b'b', 1), (b'i', 4), (b'f', 4), (b'l', 8), (b'd', 8), (b'r', 8)];
/// "android.sensor.info.activeArraySize"
pub fn tag(name: &str) -> Option<u32> {
    let (sec, name) = name.strip_prefix("android.")?.rsplit_once('.')?;
    let s = TAGS.iter().position(|t| t.0 == sec)?;
    let k = TAGS[s].1.split(' ').position(|t| t[..t.len() - 2] == *name)?;
    Some((s << 16 | k) as u32)
}
/// Which of TYPES the values of a tag have
pub fn kind(tag: u32) -> Option<usize> { let c = TAGS.get(tag as usize >> 16)?.1.split(' ').nth(tag as usize & 0xffff)?.as_bytes(); TYPES.iter().position(|t| t.0 == c[c.len() - 1]) }

/// Is a tag in a list that names its sections and tags like TAGS, without the types?
pub fn among(tag: u32, l: &[(&str, &str)]) -> bool { TAGS.get(tag as usize >> 16).and_then(|(s, n)| Some((s, n.split(' ').nth(tag as usize & 0xffff)?))).is_some_and(|(s, n)| l.iter().any(|x| x.0 == *s && x.1.split(' ').any(|x| x == &n[..n.len() - 2]))) }

/// Tags and the bytes of their values: a CameraMetadataNative
pub type Meta = BTreeMap<u32, Vec<u8>>;
pub fn meta(h: i64) -> Result<&'static mut Meta, Trap> { if h == 0 { return err("Ljava/lang/IllegalStateException;", "Metadata object was already closed"); } Ok(unsafe { &mut *(h as usize as *mut Meta) }) }
fn tag_of(vm: &Vm, name: Ref) -> NRes { let s = vm.str_get(name); match tag(&s) { Some(t) => Ok(t as u64), None => err("Ljava/lang/IllegalArgumentException;", format!("Could not find tag for key '{s}')")) } }
fn kind_of(tag: u32) -> Result<usize, Trap> { match kind(tag) { Some(k) => Ok(k), None => err("Ljava/lang/IllegalArgumentException;", format!("Tag ({}) did not have a type", tag as i32)) } }

fn surf(vm: &Vm, o: Ref) -> Option<SurfRc> { let h = if o == 0 { 0 } else { vm.get_field(o, "mNativeObject") as usize }; if h == 0 { None } else { let s = unsafe { &*(h as *const SurfRc) }; if s.borrow().dead || s.borrow().id == 0 { None } else { Some(s.clone()) } } }
/// What takes the pictures: 1: a window, 2: a texture, 3: somebody who empties it (ImageReader), 4: something else. Then its width and height, and its format as ImageFormat has it
fn about(s: &SurfRc) -> [i32; 4] {
    let s = s.borrow();
    match &s.line { Some(l) => [3, s.w, s.h, l.fmt], _ if s.st != 0 => [2, s.w, s.h, super::hard::PRIVATE], _ if s.parent.is_some() => [1, s.w, s.h, super::hard::PRIVATE], _ => [4, s.w, s.h, super::hard::PRIVATE] }
}

/// One plane in another size: each sample is the mean of as many places as are needed to miss none of the source.
fn stretch(s: &[u8], st: usize, (cw, ch): (usize, usize), o: &mut [u8], (w, h): (usize, usize), mirror: bool) {
    if (cw, ch) == (w, h) {
        for (a, b) in s.chunks(st).zip(o.chunks_exact_mut(w)) { b.copy_from_slice(&a[..w]); if mirror { b.reverse(); } }
        return;
    }
    let many = |from: usize, to: usize| from.div_ceil(to).clamp(1, 4);
    // the two samples beside each place, and how much of the second one, in 1/256
    let places = |from: usize, to: usize, k: usize| -> Vec<(u32, u32, u32)> { (0..to * k).map(|i| { let p = (((2 * i + 1) * from * 128) as i64 / (to * k) as i64 - 128).clamp(0, (from as i64 - 1) << 8) as u32; (p >> 8, ((p >> 8) + 1).min(from as u32 - 1), p & 255) }).collect() };
    let (kx, ky) = (many(cw, w), many(ch, h));
    let (xs, ys) = (places(cw, w, kx), places(ch, h, ky));
    let mut sum = vec![0u32; w];
    let n = (kx * ky) as u32;
    for (l, d) in ys.chunks_exact(ky).zip(o.chunks_exact_mut(w)) {
        sum.fill(0);
        for &(a, b, f) in l {
            let (a, b) = (&s[a as usize * st..][..cw], &s[b as usize * st..][..cw]);
            for (t, p) in sum.iter_mut().zip(xs.chunks_exact(kx)) { for &(i, j, e) in p { let (i, j) = (i as usize, j as usize); *t += ((a[i] as u32 * (256 - e) + a[j] as u32 * e) * (256 - f) + (b[i] as u32 * (256 - e) + b[j] as u32 * e) * f) >> 8; } }
        }
        for (x, t) in sum.iter().enumerate() { d[if mirror { w - 1 - x } else { x }] = ((t / n + 128) >> 8) as u8; }
    }
}
/// This part of a picture as one of w x h with nothing around it: the planes as `Frame::empty` has them
fn fit(f: &Frame, [l, t, cw, ch]: [usize; 4], w: usize, h: usize, mirror: bool) -> Vec<u8> {
    let mut o = vec![0; w * h * 3 / 2];
    let (y, c) = o.split_at_mut(w * h);
    let (v, u) = c.split_at_mut(w * h / 4);
    for (p, o) in [(0, y), (2, v), (1, u)] {
        let (s, (at, st)) = ((p > 0) as usize, f.plane(p));
        stretch(&f.px[at + (t >> s) * st + (l >> s)..], st, (cw >> s, ch >> s), o, (w >> s, h >> s), mirror);
    }
    o
}

pub fn register(n: &mut Nats) {
    n.class("Landroid/hardware/camera2/impl/CameraMetadataNative;");
    n.n("nativeAllocate", |_, _| Ok(crate::handle(Meta::new())));
    n.n("nativeAllocateCopy", |_, a| Ok(crate::handle(meta(a.j(0))?.clone())));
    n.n("nativeClose", |_, a| { crate::free::<Meta>(a.j(0)); Ok(0) });
    n.n("nativeSwap", |_, a| { if a.j(0) != 0 && a.j(2) != 0 && a.j(0) != a.j(2) { std::mem::swap(meta(a.j(0))?, meta(a.j(2))?); } Ok(0) });
    n.n("nativeIsEmpty", |_, a| Ok(meta(a.j(0))?.is_empty() as u64));
    n.n("nativeGetEntryCount", |_, a| Ok(meta(a.j(0))?.len() as u64));
    n.n("nativeGetBufferSize", |_, a| Ok(meta(a.j(0))?.values().map(|v| 16 + v.len() as u64).sum()));
    n.n("nativeReadValues", |vm, a| { kind_of(a.u(0))?; Ok(match meta(a.j(1))?.get(&a.u(0)) { Some(v) => vm.arr_bytes(v) as u64, None => 0 }) });
    n.n("nativeWriteValues", |vm, a| {
        let (t, m) = (kind_of(a.u(0))?, meta(a.j(2))?);
        if a.r(1) == 0 { m.remove(&a.u(0)); return Ok(0); }
        let v = vm.heap.bytes(a.r(1)).to_vec();
        if v.len() % TYPES[t].1 != 0 { return err("Ljava/lang/IllegalArgumentException;", "Src byte array was poorly formed"); }
        m.insert(a.u(0), v);
        Ok(0)
    });
    n.n("nativeDump", |vm, a| { let l: Vec<String> = meta(a.j(0))?.iter().map(|(t, v)| format!("{:08x} {}.{}: {} bytes", t, TAGS[*t as usize >> 16].0, TAGS[*t as usize >> 16].1.split(' ').nth(*t as usize & 0xffff).unwrap_or(""), v.len())).collect(); for s in l { vm.log(3, "CameraMetadata", &s); } Ok(0) });
    n.n("nativeGetTagFromKey", |vm, a| tag_of(vm, a.r(0)));
    n.n("nativeGetTagFromKeyLocal", |vm, a| tag_of(vm, a.r(2)));
    n.n("nativeGetTypeFromTag", |_, a| Ok(kind_of(a.u(0))? as u64));
    n.n("nativeGetTypeFromTagLocal", |_, a| Ok(kind_of(a.u(2))? as u64));
    // there are none of a vendor
    for s in ["nativeSetupGlobalVendorTagDescriptor", "nativeGetAllVendorKeys"] { n.n(s, |_, _| Ok(0)); }
    n.n("nativeWriteToParcel", |vm, a| {
        let p = super::os::pc(vm.get_field(a.r(0), "mNativePtr") as i64);
        let m = meta(a.j(1))?;
        p.put(&(m.len() as u32).to_le_bytes());
        for (t, v) in m.iter() { p.put(&t.to_le_bytes()); p.put(&(v.len() as u32).to_le_bytes()); p.put(v); }
        Ok(0)
    });
    n.n("nativeReadFromParcel", |vm, a| {
        let p = super::os::pc(vm.get_field(a.r(0), "mNativePtr") as i64);
        let m = meta(a.j(1))?;
        let mut read = || -> Option<Meta> {
            let mut u = |p: &mut super::os::Parcel| Some(u32::from_le_bytes(p.take(4)?.try_into().ok()?));
            let n = u(p)?;
            (0..n).map(|_| { let t = u(p)?; let k = kind(t)?; let l = u(p)? as usize; let v = p.take(l)?.to_vec(); if v.len() != l || l % TYPES[k].1 != 0 { return None; } Some((t, v)) }).collect()
        };
        match read() { Some(v) => { *m = v; Ok(0) } None => err("Ljava/lang/IllegalStateException;", "Failed to read from parcel (error code -22)") }
    });

    // what android.hardware.camera2 asks a Surface; -19: it is gone
    n.class("Landroid/hardware/camera2/legacy/LegacyCameraDevice;");
    const GONE: u64 = -19i32 as u32 as u64;
    n.n("nativeDetectSurfaceType", |vm, a| Ok(match surf(vm, a.r(0)).map(|s| about(&s)) { Some([3, _, _, 256]) => 0x21, Some([_, _, _, f]) => f as u64, None => GONE }));
    n.n("nativeDetectSurfaceDataspace", |vm, a| Ok(match surf(vm, a.r(0)).map(|s| about(&s)) { Some([3, _, _, 256]) => 0x8c2_0000, Some(_) => 0, None => GONE }));
    n.n("nativeDetectSurfaceDimens", |vm, a| Ok(match surf(vm, a.r(0)).map(|s| about(&s)) { Some([_, w, h, _]) => { vm.heap.w32(a.r(1), 8, w as u32); vm.heap.w32(a.r(1), 12, h as u32); 0 } None => GONE }));
    // read often by the processor, a texture, a window or a texture, an encoder
    n.n("nativeDetectSurfaceUsageFlags", |vm, a| Ok(match surf(vm, a.r(0)).map(|s| about(&s)[0]) { Some(3) => 3, Some(2) => 0x100, Some(1) => 0x900, Some(_) => 0x1_0000, None => GONE }));
    n.n("nativeGetSurfaceId", |vm, a| Ok(surf(vm, a.r(0)).map_or(0, |s| s.borrow().id)));

    n.class("Ltinydroid/Eye;");
    n.n("about(Landroid/view/Surface;)[I", |vm, a| Ok(match surf(vm, a.r(0)) { Some(s) => { let v = about(&s); vm.arr_ints(&v) as u64 } None => 0 }));
    n.n("fit(JIIIIIIZ)J", |vm, a| {
        // picture, left, top, width and height of a part of it, width and height of the new one, mirrored
        let f = unsafe { &*(a.j(0) as usize as *const Rc<Shot>) };
        let [l, t, cw, ch, w, h] = [2, 3, 4, 5, 6, 7].map(|k| a.i(k).max(0) as usize & !1);
        let v = match crate::hands::back::<Vec<u8>>(vm)? { Some(v) => v, None => {
            let c = f.crop;
            if cw < 2 || ch < 2 || w < 2 || h < 2 || l + cw > c[2] || t + ch > c[3] { return Ok(0); }
            let (part, mirror) = ([c[0] + l, c[1] + t, cw, ch], a.z(8));
            if (part, w, h, mirror) == (c, cw, ch, false) { return Ok(crate::handle(f.clone())); }
            // Java holds the picture until this is over
            let p = a.j(0) as usize;
            crate::hands::ship(vm, w * h > 400_000, move || fit(unsafe { &*(p as *const Rc<Shot>) }.frame(), part, w, h, mirror))?
        } };
        let Some(v) = v else { return Ok(0) };
        let o = Frame::empty(w, w, h);
        o.fill(&v);
        Ok(crate::handle(o.shot().part([0, 0, w, h], true, false)))
    });
    // as the preview callback of android.hardware.Camera has it: brightness, then V and U in turns, or one after the other. False: there is not enough room
    n.n("bytes", |vm, a| {
        let (f, o) = (unsafe { &*(a.j(0) as usize as *const Rc<Shot>) }, a.r(2));
        let [l, t, w, h] = f.crop;
        if o == 0 || (vm.heap.len(o) as usize) < w * h * 3 / 2 { return Ok(0); }
        let d = vm.heap.bytes(o);
        for (y, r) in d[..w * h].chunks_exact_mut(w).enumerate() { r.copy_from_slice(&f.px[(t + y) * f.w + l..][..w]); }
        let ((u, st), (v, _)) = (f.plane(1), f.plane(2));
        let (n, w, h, from) = (w * h, w / 2, h / 2, t / 2 * st + l / 2);
        for y in 0..h {
            let (v, u) = (&f.px[v + from + y * st..][..w], &f.px[u + from + y * st..][..w]);
            if a.z(3) { d[n + y * w..][..w].copy_from_slice(v); d[n + n / 4 + y * w..][..w].copy_from_slice(u); }
            else { for (o, (v, u)) in d[n + y * 2 * w..][..2 * w].chunks_exact_mut(2).zip(v.iter().zip(u)) { (o[0], o[1]) = (*v, *u); } }
        }
        Ok(1)
    });
    // a photo for an ImageReader: surface, its bytes, when it was taken
    n.n("photo", |vm, a| {
        let Some(s) = surf(vm, a.r(0)) else { return Ok(0) };
        let now = vm.host.now();
        if s.borrow().line.as_ref().is_some_and(|l| l.full(now)) { vm.t().wake_at = now + 1_000_000; return Err(Trap::Block(Wait::Sleep)); }
        let d = vm.heap.bytes(a.r(1)).to_vec();
        queue_at(vm, &s, Rc::new(Bmp::with(d.len() as i32, 1, Fmt::A8, d)), a.j(2));
        Ok(0)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tags() {
        // numbers and types from camera_metadata_tags.h
        for (n, t, k) in [("android.colorCorrection.mode", 0, 0), ("android.control.zoomRatio", 0x1002f, 2), ("android.flash.info.available", 0x5_0000, 0), ("android.jpeg.orientation", 0x7_0003, 1), ("android.sensor.timestamp", 0xe_0010, 3), ("android.sensor.info.activeArraySize", 0xf_0000, 1), ("android.info.supportedHardwareLevel", 0x15_0000, 0)] {
            assert_eq!((tag(n), kind(t)), (Some(t), Some(k)), "{n}");
        }
        for n in ["", "android", "android.jpeg", "android.jpeg.x", "org.jpeg.orientation"] { assert_eq!(tag(n), None); }
        assert_eq!((kind(0x7fff_ffff), kind(2 << 16 | 1)), (None, None));
        assert_eq!(TAGS.iter().map(|t| t.1.split(' ').count()).sum::<usize>(), 256);
    }
    #[test]
    fn sizes() {
        // left dark, right bright; what is grey is as grey in any size
        let (w, h) = (64usize, 32usize);
        let d: Vec<u8> = (0..w * h).map(|i| if i % w < w / 2 { 40 } else { 200 }).chain((0..w * h / 4).map(|_| 90)).chain((0..w * h / 4).map(|_| 30)).collect();
        let f = Frame::empty(w, w, h);
        f.fill(&d);
        let whole = [0, 0, w, h];
        assert_eq!(fit(&f, whole, w, h, false), d);
        for (tw, th) in [(16usize, 8usize), (128, 64), (40, 30), (8, 32)] {
            for m in [false, true] {
                let o = fit(&f, whole, tw, th, m);
                let (l, r) = if m { (200, 40) } else { (40, 200) };
                assert_eq!((o[0], o[tw - 1], o[tw * th - tw], o[tw * th - 1]), (l, r, l, r), "{tw}x{th}");
                assert!(o[tw * th..][..tw * th / 4].iter().all(|v| *v == 90) && o[tw * th * 5 / 4..].iter().all(|v| *v == 30));
            }
        }
        // only the bright half
        assert!(fit(&f, [32, 0, 32, 32], 16, 16, false)[..256].iter().all(|v| *v == 200));
    }
}
