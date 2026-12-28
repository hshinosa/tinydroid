//! The runtime's side of java/tinydroid/Codec.java, and the way natives of the framework's
//! media classes get there.
use super::view::*;
use crate::class::*;
use crate::gfx::paint::Bmp;
use crate::light::Colours;
use crate::video::*;
use crate::vm::*;
use std::rc::Rc;

/// Answer a native method with the static Java method of the same name in a class of ours.
fn java(vm: &mut Vm, a: A) -> NRes { ours(vm, a, "Ltinydroid/Codec;") }
fn player(vm: &mut Vm, a: A) -> NRes { ours(vm, a, "Ltinydroid/Player;") }
fn extract(vm: &mut Vm, a: A) -> NRes { ours(vm, a, "Ltinydroid/Extract;") }
fn mux(vm: &mut Vm, a: A) -> NRes { ours(vm, a, "Ltinydroid/Muxer;") }
fn recorder(vm: &mut Vm, a: A) -> NRes { ours(vm, a, "Ltinydroid/Recorder;") }
fn meta(vm: &mut Vm, a: A) -> NRes { ours(vm, a, "Ltinydroid/Meta;") }
pub fn ours(vm: &mut Vm, a: A, class: &str) -> NRes {
    let m = vm.cm;
    let to = match vm.ext.fw.java.get(&m) { Some(t) => *t, None => {
        let n = String::from_utf8_lossy(vm.mname(m)).into_owned();
        let d = String::from_utf8_lossy(&vm.mdesc(m)).into_owned();
        let d = if vm.mth(m).access() & ACC_STATIC != 0 { d } else { format!("({}{}", String::from_utf8_lossy(vm.cls(vm.mth(m).class).desc()), &d[1..]) };
        let c = vm.boot(class);
        let t = vm.method(c, &n, &d);
        vm.ext.fw.java.insert(m, t);
        t
    } };
    let c = vm.mth(to).class;
    let t = vm.t();
    vm.ensure_init(t, c)?;
    let n: usize = vm.mshorty(to)[1..].iter().map(|c| if matches!(c, b'J' | b'D') { 2 } else { 1 }).sum();
    let args: Vec<u32> = (0..n).map(|i| a.u(i)).collect();
    Err(Trap::call(to, &args))
}
fn dec(h: i64) -> &'static mut Decoder { unsafe { &mut *(h as usize as *mut Decoder) } }
fn pic(h: i64) -> &'static Rc<Shot> { unsafe { &*(h as usize as *const Rc<Shot>) } }
fn open(kind: u32) -> Decoder { match kind { 1 => Decoder::hevc(), 2 => Decoder::vp9(), 3 => Decoder::av1(), _ => Decoder::new() } }
pub fn register(n: &mut Nats) {
    n.class("Landroid/media/MediaCodecList;");
    for s in ["native_init", "native_getCodecCount", "getCodecName", "getCanonicalName", "getAttributes", "getSupportedTypes", "findCodecByName", "native_getGlobalSettings", "getCodecCapabilities"] { n.n(s, java); }
    n.class("Landroid/media/MediaCodec;");
    // (what it gives back is of a class that only the package can name)
    n.n("native_createPersistentInputSurface", |vm, _| { let c = vm.boot("Ltinydroid/Codec;"); let m = vm.method(c, "lasting", "()Ljava/lang/Object;"); let t = vm.t(); vm.ensure_init(t, c)?; Err(Trap::call(m, &[])) });
    for s in ["native_init", "native_setup", "native_finalize", "native_release", "native_reset", "native_setCallback", "native_enableOnFrameRenderedListener", "native_configure", "native_setSurface", "native_setInputSurface", "createInputSurface", "native_releasePersistentInputSurface", "native_start", "native_stop", "native_flush",
        "native_dequeueInputBuffer", "native_queueInputBuffer", "native_dequeueOutputBuffer", "releaseOutputBuffer(IZZJ)V", "getBuffer", "getBuffers", "getImage", "getFormatNative", "getOutputFormatNative", "native_getMetrics", "getOwnCodecInfo", "getCanonicalName", "setParameters([Ljava/lang/String;[Ljava/lang/Object;)V", "signalEndOfInputStream"] { n.n(s, java); }
    n.n("setVideoScalingMode", |_, _| Ok(0));

    n.class("Landroid/media/MediaPlayer;");
    n.n("native_init", |_, _| Ok(0));
    for s in ["_getAudioStreamType", "_notifyAt", "_pause", "_prepare", "_release", "_reset", "_seekTo", "_setAudioStreamType", "_setAuxEffectSendLevel", "_setDataSource(Landroid/media/MediaDataSource;)V", "_setDataSource(Ljava/io/FileDescriptor;JJ)V", "_setVideoSurface", "_setVolume", "_start", "_stop",
        "nativeSetDataSource", "native_applyVolumeShaper", "native_enableDeviceCallback", "native_finalize", "native_getMetadata", "native_getMetrics", "native_getRoutedDeviceId", "native_getVolumeShaperState", "native_invoke", "native_setMetadataFilter", "native_setOutputDevice", "native_setRetransmitEndpoint",
        "native_setup", "setParameter", "attachAuxEffect", "getAudioSessionId", "getCurrentPosition", "getDuration", "getPlaybackParams", "getSyncParams", "getVideoHeight", "getVideoWidth", "isLooping", "isPlaying", "prepareAsync", "setAudioSessionId", "setLooping(Z)V", "setNextMediaPlayer", "setPlaybackParams", "setSyncParams"] { n.n(s, player); }

    n.class("Landroid/media/MediaExtractor;");
    n.n("native_init", |_, _| Ok(0));
    for s in ["getFileFormatNative", "getTrackFormatNative", "nativeSetDataSource", "nativeSetMediaCas", "native_finalize", "native_getAudioPresentations", "native_getMetrics", "native_setup", "advance", "getCachedDuration", "getSampleCryptoInfo", "getSampleFlags", "getSampleSize", "getSampleTime",
        "getSampleTrackIndex", "getTrackCount", "hasCacheReachedEndOfStream", "readSampleData", "release", "seekTo", "selectTrack", "setDataSource(Landroid/media/MediaDataSource;)V", "setDataSource(Ljava/io/FileDescriptor;JJ)V", "unselectTrack"] { n.n(s, extract); }

    n.class("Landroid/media/MediaMuxer;");
    for s in ["nativeSetup", "nativeRelease", "nativeStart", "nativeStop", "nativeAddTrack", "nativeSetOrientationHint", "nativeSetLocation", "nativeWriteSampleData"] { n.n(s, mux); }

    n.class("Landroid/media/MediaRecorder;");
    for s in ["native_init", "native_enableDeviceCallback", "native_getActiveMicrophones"] { n.n(s, |_, _| Ok(0)); }
    for s in ["native_setPreferredMicrophoneDirection", "native_setPreferredMicrophoneFieldDimension"] { n.n(s, |_, _| Ok(-3i64 as u64)); }
    n.n("native_setInputDevice", |_, _| Ok(1));
    for s in ["native_setup", "native_reset", "native_finalize", "release", "setParameter(Ljava/lang/String;)V", "setAudioSource", "setVideoSource", "setOutputFormat", "setAudioEncoder", "setVideoEncoder", "setVideoSize", "setVideoFrameRate", "setMaxDuration", "setMaxFileSize", "_setOutputFile", "_setNextOutputFile", "getMaxAmplitude",
        "setPrivacySensitive", "isPrivacySensitive", "setCamera", "native_setInputSurface", "_prepare", "start", "stop", "pause", "resume", "getSurface", "native_getPortId", "native_getRoutedDeviceId", "native_getMetrics"] { n.n(s, recorder); }

    n.class("Landroid/media/MediaMetadataRetriever;");
    n.n("native_init", |_, _| Ok(0));
    for s in ["_setDataSource", "setDataSource(Ljava/io/FileDescriptor;JJ)V", "nativeExtractMetadata", "getEmbeddedPicture(I)[B", "native_setup", "native_finalize", "release",
        "_getFrameAtTime", "_getFrameAtIndex", "_getImageAtIndex", "getThumbnailImageAtIndex"] { n.n(s, meta); }

    n.class("Ltinydroid/Codec;");
    n.n("open", |_, a| Ok(crate::handle(open(a.u(0)))));
    n.n("fits", |_, a| { let d = dec(a.j(0)); Ok(if d.size().is_some() { 1 } else if d.bad() > 0 { -1i64 as u64 } else { 0 }) });
    n.n("close", |_, a| { unsafe { drop(Box::from_raw(dec(a.j(0)))) } Ok(0) });
    n.n("push", |_, a| { dec(a.j(0)).push(unsafe { std::slice::from_raw_parts(a.j(2) as usize as *const u8, a.u(4) as usize) }, a.j(5)); Ok(0) });
    n.n("work", |_, a| Ok(dec(a.j(0)).work(a.u(2) as usize) as u64));
    n.n("due", |_, a| Ok(dec(a.j(0)).due() as u64));
    n.n("drain", |_, a| { dec(a.j(0)).drain(); Ok(0) });
    n.n("flush", |_, a| { dec(a.j(0)).flush(); Ok(0) });
    n.n("next", |_, a| Ok(dec(a.j(0)).frame().map_or(0, crate::handle)));
    n.n("time", |_, a| Ok(pic(a.j(0)).pts as u64));
    n.n("size", |vm, a| { let f = pic(a.j(0)); let c = f.crop; Ok(vm.arr_ints(&[f.w as i32, f.h as i32, c[0] as i32, c[1] as i32, c[2] as i32, c[3] as i32]) as u64) });
    n.n("say(JIII[B)V", |vm, a| { let i: &[u8] = if a.r(5) == 0 { &[] } else { vm.heap.bytes(a.r(5)) }; dec(a.j(0)).say(Colours::from_android(a.i(2), a.i(3), a.i(4), i)); Ok(0) });
    // of a picture: of the samples in the stream, or of what is shown
    n.n("colours(JZ)[I", |vm, a| { let c = pic(a.j(0)).names(a.z(2)); Ok(vm.arr_ints(&c) as u64) });
    // of a film: what the file says, and where that is nothing the parameter sets
    n.n("colours(I[B[I)[I", |vm, a| {
        let v: [i32; 4] = std::array::from_fn(|i| vm.heap.r32(a.r(2), 8 + 4 * i as u32) as i32);
        let mut c = Colours { primaries: v[0] as u8, transfer: v[1] as u8, matrix: v[2] as u8, full: match v[3] { 0 => Some(false), 1 => Some(true), _ => None }, peak: 0 };
        if a.r(1) != 0 && matches!(a.u(0), 1 | 3) { let mut d = open(a.u(0)); d.push(vm.heap.bytes(a.r(1)), 0); d.work(1); c = c.or(d.says()); }
        Ok(vm.arr_ints(&c.android()) as u64)
    });
    n.n("want", |_, a| { pic(a.j(0)).want(); Ok(0) });
    // as a bitmap, which holds on to the picture
    n.n("picture", |vm, a| { let f = pic(a.j(0)).clone(); f.look(); super::graphics::new_bitmap(vm, Bmp::video(f), 160, None, false) });
    n.n("free(J)V", |_, a| { unsafe { drop(Box::from_raw(a.j(0) as usize as *mut Rc<Shot>)) } Ok(0) });
    n.n("show(JLandroid/view/Surface;JI)V", |vm, a| {
        let h = vm.get_field(a.r(2), "mNativeObject") as usize;
        if h == 0 { return Ok(0); }
        let s = unsafe { &*(h as *const SurfRc) }.clone();
        let now = vm.host.now();
        // an app that looks at every picture is given the time for it
        if s.borrow().line.as_ref().is_some_and(|l| l.full(now)) { vm.t().wake_at = now + 1_000_000; return Err(Trap::Block(Wait::Sleep)); }
        // an ImageReader gets it as it is
        let turn = if s.borrow().line.is_some() { 0 } else { (a.i(5) / 90) as u8 & 3 };
        let f = pic(a.j(0));
        queue_at(vm, &s, Rc::new(Bmp::video(if turn != 0 { f.turned(turn) } else { f.clone() })), a.j(3));
        Ok(0)
    });
    n.n("beat", |vm, a| Ok(super::pulse::near(vm, a.j(0).max(0) as u64)));
    n.n("every", |vm, _| { super::pulse::next(vm); Ok(vm.ext.fw.pulse.every()) });
    n.n("rest(Landroid/view/Surface;)V", |vm, a| { let h = if a.r(0) == 0 { 0 } else { vm.get_field(a.r(0), "mNativeObject") as usize }; if h != 0 { super::view::rest(unsafe { &*(h as *const SurfRc) }); } Ok(0) });
    n.n("copy", |vm, a| {
        let f = pic(a.j(0));
        f.look();
        let p = vm.get_field(a.r(2), "address") as usize;
        // colours are for two samples each, also at the end of an odd line
        let [l, t, w, h] = f.crop;
        let (w, h) = ((w + 1 & !1).min(f.w - l), (h + 1 & !1).min(f.h - t));
        if (vm.get_field(a.r(2), "capacity") as usize) < w * h * 3 / 2 { return Ok(0); }
        let o = unsafe { std::slice::from_raw_parts_mut(p as *mut u8, w * h * 3 / 2) };
        // an app that takes the samples themselves gets those of the stream, and is told what they mean
        let own = f.told();
        let px = own.as_deref().unwrap_or(&f.px[..]);
        let mut at = 0;
        for k in 0..3 { let s = (k > 0) as usize; let (b, st) = f.plane(k); for y in 0..h >> s { let n = w >> s; o[at..at + n].copy_from_slice(&px[b + ((t >> s) + y) * st + (l >> s)..][..n]); at += n; } }
        Ok(at as u64)
    });
}
