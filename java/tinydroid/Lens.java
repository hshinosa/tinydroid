// Follows Android's CameraService and Camera3Device (Apache-2.0), see NOTICE
package tinydroid;

import android.graphics.*;
import android.hardware.*;
import android.hardware.camera2.*;
import android.hardware.camera2.impl.*;
import android.hardware.camera2.params.*;
import android.hardware.camera2.utils.*;
import android.location.Location;
import android.os.*;
import android.util.*;
import android.view.Surface;
import java.util.*;

/** The service behind android.hardware.camera2 (media.camera). What a camera can do is what a camera of a computer can: its focus and its exposure are its own affair, and it has no flash. */
public abstract class Lens extends ICameraService.Stub {
    private static final ArrayList<ICameraServiceListener> ears = new ArrayList<>();
    /** One of them was opened, or closed. */
    static void changed(int id, boolean free) {
        ArrayList<ICameraServiceListener> l;
        synchronized (ears) { l = new ArrayList<>(ears); }
        for (ICameraServiceListener e : l) try { e.onStatusChanged(free ? ICameraServiceListener.STATUS_PRESENT : ICameraServiceListener.STATUS_NOT_AVAILABLE, "" + id); } catch (RemoteException x) { }
    }
    static ServiceSpecificException bad(String s) { return new ServiceSpecificException(ERROR_ILLEGAL_ARGUMENT, s); }
    private static int id(String s) { if ("0".equals(s) || "1".equals(s)) return s.charAt(0) - '0'; throw bad("Camera ID \"" + s + "\" not known"); }

    public CameraStatus[] addListener(ICameraServiceListener e) {
        synchronized (ears) { ears.add(e); }
        Eye now = Eye.now();
        CameraStatus[] r = new CameraStatus[2];
        for (int i = 0; i < 2; i++) { r[i] = new CameraStatus(); r[i].cameraId = "" + i; r[i].status = now != null && now.id == i ? ICameraServiceListener.STATUS_NOT_AVAILABLE : ICameraServiceListener.STATUS_PRESENT; }
        return r;
    }
    public void removeListener(ICameraServiceListener e) { synchronized (ears) { ears.removeIf(x -> x.asBinder() == e.asBinder()); } }
    public int getNumberOfCameras(int type) { return 2; }
    public android.hardware.CameraInfo getCameraInfo(int id) { android.hardware.CameraInfo i = new android.hardware.CameraInfo(); Shutter.about(id, i.info); return i; }
    public boolean supportsCameraApi(String id, int version) { return true; }
    public ConcurrentCameraIdCombination[] getConcurrentCameraIds() { return new ConcurrentCameraIdCombination[0]; }
    public void setTorchMode(String id, boolean on, IBinder b) { throw bad("Camera \"" + id + "\" does not have a flash unit"); }
    public CameraMetadataNative getCameraCharacteristics(String id) { return new CameraMetadataNative(about(id(id))); }
    public ICameraDeviceUser connectDevice(ICameraDeviceCallbacks to, String id, String pkg, String feature, int uid) {
        int n = id(id), no = Eye.may();
        if (no == 1) throw new ServiceSpecificException(ERROR_PERMISSION_DENIED, "Caller \"" + pkg + "\" (PID " + android.os.Process.myPid() + ", UID " + Binder.getCallingUid() + ") cannot open camera \"" + id + "\" without camera permission");
        if (no == 2) throw new ServiceSpecificException(ERROR_DISABLED, "Camera \"" + id + "\" disabled by policy");
        Device d = Sys.implement(Device.class);
        d.begin(to, n);
        return d;
    }

    // ---- what they can do ----
    private static final CameraMetadataNative[] about = new CameraMetadataNative[2];
    private static final Rect WHOLE = new Rect(0, 0, Eye.WIDE, Eye.HIGH);
    private static final float FAR = 3.5f, NEAREST = 4;
    private static final int YUV = 0x23, OPAQUE = 0x22, BLOB = 0x21;
    @SuppressWarnings({ "unchecked", "rawtypes" })
    private static int[] tags(Object... keys) {
        int[] t = new int[keys.length];
        for (int i = 0; i < t.length; i++) t[i] = CameraMetadataNative.getTag(keys[i] instanceof String ? (String) keys[i] : keys[i] instanceof CameraCharacteristics.Key ? ((CameraCharacteristics.Key) keys[i]).getName() : keys[i] instanceof CaptureRequest.Key ? ((CaptureRequest.Key) keys[i]).getName() : ((CaptureResult.Key) keys[i]).getName());
        return t;
    }
    @SuppressWarnings("unchecked")
    private static CameraMetadataNative about(int id) {
        synchronized (about) { if (about[id] != null) return about[id]; }
        CameraMetadataNative m = new CameraMetadataNative();
        int[] off = { 0 }, on = { 1 };
        boolean front = id == Eye.FRONT;
        int n = Eye.SIZES.length;
        int[] fmt = { OPAQUE, YUV, BLOB };
        StreamConfiguration[] c = new StreamConfiguration[3 * n]; StreamConfigurationDuration[] d = new StreamConfigurationDuration[3 * n], s = new StreamConfigurationDuration[3 * n];
        for (int i = 0; i < 3 * n; i++) { Size z = Eye.SIZES[i % n]; int f = fmt[i / n]; c[i] = new StreamConfiguration(f, z.getWidth(), z.getHeight(), false); d[i] = new StreamConfigurationDuration(f, z.getWidth(), z.getHeight(), 33333333); s[i] = new StreamConfigurationDuration(f, z.getWidth(), z.getHeight(), f == BLOB ? 100000000 : 0); }
        Object[] l = {
            CameraCharacteristics.COLOR_CORRECTION_AVAILABLE_ABERRATION_MODES, off,
            CameraCharacteristics.CONTROL_AE_AVAILABLE_ANTIBANDING_MODES, new int[] { CaptureRequest.CONTROL_AE_ANTIBANDING_MODE_AUTO }, CameraCharacteristics.CONTROL_AE_AVAILABLE_MODES, on,
            CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES, new Range[] { new Range<>(15, 15), new Range<>(15, 30), new Range<>(30, 30) },
            CameraCharacteristics.CONTROL_AE_COMPENSATION_RANGE, new Range<>(0, 0), CameraCharacteristics.CONTROL_AE_COMPENSATION_STEP, new Rational(0, 1), CameraCharacteristics.CONTROL_AE_LOCK_AVAILABLE, true,
            CameraCharacteristics.CONTROL_AF_AVAILABLE_MODES, off, CameraCharacteristics.CONTROL_AVAILABLE_EFFECTS, off, CameraCharacteristics.CONTROL_AVAILABLE_MODES, new int[] { 0, 1 }, CameraCharacteristics.CONTROL_AVAILABLE_SCENE_MODES, off,
            CameraCharacteristics.CONTROL_AVAILABLE_VIDEO_STABILIZATION_MODES, off, CameraCharacteristics.CONTROL_AWB_AVAILABLE_MODES, on, CameraCharacteristics.CONTROL_AWB_LOCK_AVAILABLE, true,
            CameraCharacteristics.CONTROL_MAX_REGIONS, new int[] { 0, 0, 0 }, CameraCharacteristics.CONTROL_ZOOM_RATIO_RANGE, new Range<>(1f, NEAREST), CameraCharacteristics.EDGE_AVAILABLE_EDGE_MODES, off, CameraCharacteristics.FLASH_INFO_AVAILABLE, false,
            CameraCharacteristics.HOT_PIXEL_AVAILABLE_HOT_PIXEL_MODES, off, CameraCharacteristics.INFO_SUPPORTED_HARDWARE_LEVEL, CameraCharacteristics.INFO_SUPPORTED_HARDWARE_LEVEL_LIMITED,
            CameraCharacteristics.JPEG_AVAILABLE_THUMBNAIL_SIZES, new Size[] { new Size(0, 0), new Size(160, 120), new Size(320, 180), new Size(320, 240) },
            CameraCharacteristics.LENS_FACING, front ? CameraCharacteristics.LENS_FACING_FRONT : CameraCharacteristics.LENS_FACING_BACK, CameraCharacteristics.LENS_INFO_AVAILABLE_APERTURES, new float[] { 2 }, CameraCharacteristics.LENS_INFO_AVAILABLE_FILTER_DENSITIES, new float[] { 0 },
            CameraCharacteristics.LENS_INFO_AVAILABLE_FOCAL_LENGTHS, new float[] { FAR }, CameraCharacteristics.LENS_INFO_AVAILABLE_OPTICAL_STABILIZATION, off, CameraCharacteristics.LENS_INFO_FOCUS_DISTANCE_CALIBRATION, 0, CameraCharacteristics.LENS_INFO_MINIMUM_FOCUS_DISTANCE, 0f,
            CameraCharacteristics.NOISE_REDUCTION_AVAILABLE_NOISE_REDUCTION_MODES, off, CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES, off, CameraCharacteristics.REQUEST_MAX_NUM_INPUT_STREAMS, 0,
            CameraCharacteristics.REQUEST_MAX_NUM_OUTPUT_STREAMS, new int[] { 0, 3, 1 }, CameraCharacteristics.REQUEST_PARTIAL_RESULT_COUNT, 1, CameraCharacteristics.REQUEST_PIPELINE_MAX_DEPTH, (byte) 4,
            CameraCharacteristics.SCALER_AVAILABLE_MAX_DIGITAL_ZOOM, NEAREST, CameraCharacteristics.SCALER_AVAILABLE_STREAM_CONFIGURATIONS, c, CameraCharacteristics.SCALER_AVAILABLE_MIN_FRAME_DURATIONS, d, CameraCharacteristics.SCALER_AVAILABLE_STALL_DURATIONS, s,
            CameraCharacteristics.SCALER_CROPPING_TYPE, CameraCharacteristics.SCALER_CROPPING_TYPE_CENTER_ONLY, CameraCharacteristics.SENSOR_AVAILABLE_TEST_PATTERN_MODES, off, CameraCharacteristics.SENSOR_INFO_ACTIVE_ARRAY_SIZE, WHOLE, CameraCharacteristics.SENSOR_INFO_PRE_CORRECTION_ACTIVE_ARRAY_SIZE, WHOLE,
            CameraCharacteristics.SENSOR_INFO_PIXEL_ARRAY_SIZE, new Size(Eye.WIDE, Eye.HIGH), /* that of a camera that sees 65 degrees */ CameraCharacteristics.SENSOR_INFO_PHYSICAL_SIZE, new SizeF(4.46f, 2.51f), CameraCharacteristics.SENSOR_INFO_TIMESTAMP_SOURCE, CameraCharacteristics.SENSOR_INFO_TIMESTAMP_SOURCE_REALTIME,
            CameraCharacteristics.SENSOR_ORIENTATION, Eye.sits(id), CameraCharacteristics.STATISTICS_INFO_AVAILABLE_FACE_DETECT_MODES, off, CameraCharacteristics.STATISTICS_INFO_MAX_FACE_COUNT, 0, CameraCharacteristics.SYNC_MAX_LATENCY, CameraCharacteristics.SYNC_MAX_LATENCY_UNKNOWN,
            CameraCharacteristics.TONEMAP_AVAILABLE_TONE_MAP_MODES, on,
        };
        Object[] keys = new Object[l.length / 2];
        for (int i = 0; i < keys.length; i++) { keys[i] = l[2 * i]; m.set((CameraCharacteristics.Key<Object>) l[2 * i], l[2 * i + 1]); }
        m.set(CameraCharacteristics.REQUEST_AVAILABLE_CHARACTERISTICS_KEYS, tags(keys));
        m.set(CameraCharacteristics.REQUEST_AVAILABLE_REQUEST_KEYS, tags(CaptureRequest.CONTROL_AE_ANTIBANDING_MODE, CaptureRequest.CONTROL_AE_EXPOSURE_COMPENSATION, CaptureRequest.CONTROL_AE_LOCK, CaptureRequest.CONTROL_AE_MODE, CaptureRequest.CONTROL_AE_PRECAPTURE_TRIGGER,
            CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE, CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_TRIGGER, CaptureRequest.CONTROL_AWB_LOCK, CaptureRequest.CONTROL_AWB_MODE, CaptureRequest.CONTROL_CAPTURE_INTENT, CaptureRequest.CONTROL_EFFECT_MODE, CaptureRequest.CONTROL_MODE,
            CaptureRequest.CONTROL_SCENE_MODE, CaptureRequest.CONTROL_VIDEO_STABILIZATION_MODE, CaptureRequest.CONTROL_ZOOM_RATIO, CaptureRequest.FLASH_MODE, "android.jpeg.gpsCoordinates", "android.jpeg.gpsProcessingMethod", "android.jpeg.gpsTimestamp", CaptureRequest.JPEG_ORIENTATION, CaptureRequest.JPEG_QUALITY, CaptureRequest.JPEG_THUMBNAIL_QUALITY,
            CaptureRequest.JPEG_THUMBNAIL_SIZE, CaptureRequest.LENS_FOCAL_LENGTH, CaptureRequest.SCALER_CROP_REGION, CaptureRequest.STATISTICS_FACE_DETECT_MODE));
        m.set(CameraCharacteristics.REQUEST_AVAILABLE_RESULT_KEYS, tags(CaptureResult.CONTROL_AE_ANTIBANDING_MODE, CaptureResult.CONTROL_AE_EXPOSURE_COMPENSATION, CaptureResult.CONTROL_AE_LOCK, CaptureResult.CONTROL_AE_MODE, CaptureResult.CONTROL_AE_PRECAPTURE_TRIGGER, CaptureResult.CONTROL_AE_STATE,
            CaptureResult.CONTROL_AE_TARGET_FPS_RANGE, CaptureResult.CONTROL_AF_MODE, CaptureResult.CONTROL_AF_STATE, CaptureResult.CONTROL_AF_TRIGGER, CaptureResult.CONTROL_AWB_LOCK, CaptureResult.CONTROL_AWB_MODE, CaptureResult.CONTROL_AWB_STATE, CaptureResult.CONTROL_CAPTURE_INTENT,
            CaptureResult.CONTROL_EFFECT_MODE, CaptureResult.CONTROL_MODE, CaptureResult.CONTROL_SCENE_MODE, CaptureResult.CONTROL_VIDEO_STABILIZATION_MODE, CaptureResult.CONTROL_ZOOM_RATIO, CaptureResult.FLASH_MODE, CaptureResult.FLASH_STATE, "android.jpeg.gpsCoordinates", "android.jpeg.gpsProcessingMethod", "android.jpeg.gpsTimestamp", CaptureResult.JPEG_ORIENTATION,
            CaptureResult.JPEG_QUALITY, CaptureResult.JPEG_THUMBNAIL_QUALITY, CaptureResult.JPEG_THUMBNAIL_SIZE, CaptureResult.LENS_APERTURE, CaptureResult.LENS_FOCAL_LENGTH, CaptureResult.LENS_FOCUS_DISTANCE, CaptureResult.LENS_STATE, CaptureResult.REQUEST_PIPELINE_DEPTH, CaptureResult.SCALER_CROP_REGION,
            CaptureResult.SENSOR_TIMESTAMP, CaptureResult.STATISTICS_FACE_DETECT_MODE, CaptureResult.STATISTICS_LENS_SHADING_MAP_MODE, CaptureResult.STATISTICS_SCENE_FLICKER));
        m.set(CameraCharacteristics.REQUEST_AVAILABLE_SESSION_KEYS, tags(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE));
        synchronized (about) { return about[id] = m; }
    }

    // ---- one that is open ----
    /** One of the outputs. `to` is null until the app says what it is (deferred). */
    private static final class Out { List<Surface> to; int w, h, fmt; }
    private static final class Req { CaptureRequest r; int id, sub, w, h; boolean again; Out[] outs; /* what every result of it has */ CameraMetadataNative base; float[] window; int fps; }
    private interface Tell { void now(ICameraDeviceCallbacks to) throws RemoteException; }

    /**
     * A thread takes one request after the other and gives each of them the next picture. A second one tells the app about it: on a phone nobody waits for that to be heard, and an app that holds
     * the lock of its CameraDevice while it waits for the camera to come to rest would wait for ever otherwise.
     */
    public static abstract class Device extends ICameraDeviceUser.Stub implements Runnable {
        private ICameraDeviceCallbacks to;
        private int id;
        private Eye eye;
        /** (also for what NdkCamera has to say) */
        Handler mail;
        private final SparseArray<Out> outs = new SparseArray<>();
        private int streams, requests, sound;
        /** What waits for a picture; what follows for ever when nothing does; its number, and that of its last picture so far */
        private final ArrayDeque<Req> queue = new ArrayDeque<>();
        private List<Req> again; private int againId = -1; private long last = -1;
        /** The number of the next picture */
        private long next;
        private boolean busy, idle = true, flush, broken;
        private volatile boolean shut;
        /** Somebody waits until nothing is left to do: whoever has no picture yet gets none if the camera is still closed, as when the browser asks whether we may use it. */
        private int hurry;

        void begin(ICameraDeviceCallbacks to, int id) {
            this.to = to; this.id = id;
            HandlerThread t = new HandlerThread("CameraCallbacks"); t.start(); mail = new Handler(t.getLooper());
            eye = Eye.open(id, () -> fail(ICameraDeviceCallbacks.ERROR_CAMERA_DISCONNECTED));
            new Thread(this, "Camera" + id).start();
        }
        private void tell(Tell t) { if (!shut) mail.post(() -> { try { t.now(to); } catch (RemoteException | RuntimeException e) { Log.w("Lens", "camera " + id, e); } }); }
        private CaptureResultExtras extras(Req r, long frame) { return new CaptureResultExtras(r.id, r.sub, 0, 0, frame, 1, -1, null, frame - 1, -1, -1); }
        /** It is of no use any more. */
        private void fail(int why) {
            synchronized (this) { if (broken || to == null) return; broken = true; queue.clear(); again = null; notifyAll(); }
            tell(c -> c.onDeviceError(why, new CaptureResultExtras(-1, -1, -1, -1, -1, -1, -1, null, -1, -1, -1)));
        }
        private void open() { if (eye == null || broken) throw new ServiceSpecificException(ERROR_DISCONNECTED, "The camera device has been disconnected"); }

        public void disconnect() {
            Eye e;
            synchronized (this) { e = eye; if (e == null) return; eye = null; shut = true; queue.clear(); again = null; notifyAll(); }
            e.close();
            mail.getLooper().quitSafely();
        }
        public CameraMetadataNative getCameraInfo() { return new CameraMetadataNative(about(id)); }
        public void setCameraAudioRestriction(int m) { sound = m; }
        public int getGlobalAudioRestriction() { return sound; }

        // the outputs
        public synchronized void beginConfigure() { open(); }
        public synchronized int[] endConfigure(int mode, CameraMetadataNative session) { open(); if (mode != ICameraDeviceUser.NORMAL_MODE) throw bad("Camera " + id + ": operating mode " + mode + " is not supported"); return new int[0]; }
        private static Out out(OutputConfiguration c) {
            Out o = new Out();
            List<Surface> l = c.getSurfaces();
            if (l.isEmpty()) return o;
            for (Surface s : l) {
                int[] a = Eye.about(s);
                if (a == null) throw bad("The surface was abandoned");
                Size z = new Size(a[1], a[2]);
                if (a[0] == 3) { if (a[3] != ImageFormat.YUV_420_888 && a[3] != ImageFormat.JPEG && a[3] != ImageFormat.PRIVATE || !Arrays.asList(Eye.SIZES).contains(z)) throw bad("Size " + z + " or format 0x" + Integer.toHexString(a[3]) + " is not supported"); }
                // a window or a texture gets what is nearest to its size, and stretches it
                else { long best = Long.MAX_VALUE; Size w = z; for (Size x : Eye.SIZES) { long dx = x.getWidth() - w.getWidth(), dy = x.getHeight() - w.getHeight(); if (dx * dx + dy * dy < best) { best = dx * dx + dy * dy; z = x; } } }
                if (o.to != null && (o.w != z.getWidth() || o.h != z.getHeight() || o.fmt != a[3])) throw bad("Shared surfaces have different sizes or formats");
                o.w = z.getWidth(); o.h = z.getHeight(); o.fmt = a[3]; o.to = l;
            }
            return o;
        }
        public int createStream(OutputConfiguration c) { Out o = out(c); synchronized (this) { open(); outs.put(streams, o); return streams++; } }
        public synchronized void deleteStream(int s) { open(); if (outs.indexOfKey(s) < 0) throw bad("Camera " + id + ": no stream " + s); outs.remove(s); }
        public void finalizeOutputConfigurations(int s, OutputConfiguration c) { Out o = out(c); synchronized (this) { open(); if (outs.indexOfKey(s) < 0) throw bad("Camera " + id + ": no stream " + s); outs.put(s, o); } }
        public void updateOutputConfiguration(int s, OutputConfiguration c) { finalizeOutputConfigurations(s, c); }
        public boolean isSessionConfigurationSupported(SessionConfiguration c) {
            if (c.getSessionType() != SessionConfiguration.SESSION_REGULAR || c.getInputConfiguration() != null) return false;
            int n = 0;
            try { for (OutputConfiguration o : c.getOutputConfigurations()) if (out(o).fmt == ImageFormat.JPEG && ++n > 1) return false; } catch (ServiceSpecificException e) { return false; }
            return c.getOutputConfigurations().size() <= 4;
        }
        public int createInputStream(int w, int h, int f) { throw bad("Camera " + id + ": no input is supported"); }
        public Surface getInputSurface() { throw bad("Camera " + id + ": no input is supported"); }
        public void prepare(int s) { tell(c -> c.onPrepared(s)); }
        public void prepare2(int max, int s) { prepare(s); }
        public ICameraOfflineSession switchToOffline(ICameraDeviceCallbacks c, int[] s) { throw bad("Camera " + id + ": no offline session"); }

        // the requests
        public CameraMetadataNative createDefaultRequest(int t) {
            if (t < TEMPLATE_PREVIEW || t > TEMPLATE_ZERO_SHUTTER_LAG) throw bad("Camera " + id + ": Template ID " + t + " is not supported");
            CameraMetadataNative m = new CameraMetadataNative();
            m.set(CaptureRequest.CONTROL_CAPTURE_INTENT, t); m.set(CaptureRequest.CONTROL_MODE, CaptureRequest.CONTROL_MODE_AUTO);
            m.set(CaptureRequest.CONTROL_AE_MODE, CaptureRequest.CONTROL_AE_MODE_ON); m.set(CaptureRequest.CONTROL_AE_ANTIBANDING_MODE, CaptureRequest.CONTROL_AE_ANTIBANDING_MODE_AUTO); m.set(CaptureRequest.CONTROL_AE_EXPOSURE_COMPENSATION, 0); m.set(CaptureRequest.CONTROL_AE_LOCK, false);
            m.set(CaptureRequest.CONTROL_AE_PRECAPTURE_TRIGGER, 0); m.set(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE, t == TEMPLATE_RECORD || t == TEMPLATE_VIDEO_SNAPSHOT ? new Range<>(30, 30) : new Range<>(15, 30));
            m.set(CaptureRequest.CONTROL_AF_MODE, 0); m.set(CaptureRequest.CONTROL_AF_TRIGGER, 0); m.set(CaptureRequest.CONTROL_AWB_MODE, CaptureRequest.CONTROL_AWB_MODE_AUTO); m.set(CaptureRequest.CONTROL_AWB_LOCK, false);
            m.set(CaptureRequest.CONTROL_EFFECT_MODE, 0); m.set(CaptureRequest.CONTROL_SCENE_MODE, 0); m.set(CaptureRequest.CONTROL_VIDEO_STABILIZATION_MODE, 0); m.set(CaptureRequest.CONTROL_ZOOM_RATIO, 1f); m.set(CaptureRequest.FLASH_MODE, 0);
            m.set(CaptureRequest.JPEG_ORIENTATION, 0); m.set(CaptureRequest.JPEG_QUALITY, (byte) 95); m.set(CaptureRequest.JPEG_THUMBNAIL_QUALITY, (byte) 80); m.set(CaptureRequest.JPEG_THUMBNAIL_SIZE, new Size(320, 240));
            m.set(CaptureRequest.LENS_FOCAL_LENGTH, FAR); m.set(CaptureRequest.SCALER_CROP_REGION, WHOLE); m.set(CaptureRequest.STATISTICS_FACE_DETECT_MODE, 0);
            return m;
        }
        private Req req(CaptureRequest r, int n, int sub, boolean again) {
            Req q = new Req();
            q.r = r; q.id = n; q.sub = sub; q.again = again;
            ArrayList<Out> l = new ArrayList<>();
            for (int i = 0; i < outs.size(); i++) {
                Out o = outs.valueAt(i), x = new Out();
                if (o.to == null) continue;
                x.to = new ArrayList<>(o.to); x.to.retainAll(r.getTargets()); x.w = o.w; x.h = o.h; x.fmt = o.fmt;
                if (!x.to.isEmpty()) { l.add(x); q.w = Math.max(q.w, o.w); q.h = Math.max(q.h, o.h); }
            }
            if (l.isEmpty()) throw bad("Camera " + id + ": Requests must have at least one surface target");
            q.outs = l.toArray(new Out[0]);
            CameraMetadataNative m = q.base = r.getNativeCopy();
            Range<Integer> f = r.get(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE);
            q.fps = f == null ? 30 : Math.max(5, Math.min(30, f.getUpper()));
            Rect c = r.get(CaptureRequest.SCALER_CROP_REGION);
            Float z = r.get(CaptureRequest.CONTROL_ZOOM_RATIO);
            Rect w = new Rect(c == null ? WHOLE : c);
            if (!w.intersect(WHOLE) || w.width() < Eye.WIDE / NEAREST - 1 || w.height() < Eye.HIGH / NEAREST - 1) w.set(WHOLE);
            float k = z == null ? 1 : Math.max(1, Math.min(NEAREST, z));
            // the region lies in what is left of the whole after it has come nearer
            q.window = new float[] { Eye.WIDE * (1 - 1 / k) / 2 + w.left / k, Eye.HIGH * (1 - 1 / k) / 2 + w.top / k, w.width() / k, w.height() / k };
            m.set(CaptureResult.SCALER_CROP_REGION, w); m.set(CaptureResult.CONTROL_ZOOM_RATIO, k);
            m.set(CaptureResult.FLASH_STATE, CaptureResult.FLASH_STATE_UNAVAILABLE); m.set(CaptureResult.LENS_STATE, CaptureResult.LENS_STATE_STATIONARY); m.set(CaptureResult.LENS_FOCAL_LENGTH, FAR); m.set(CaptureResult.LENS_APERTURE, 2f); m.set(CaptureResult.LENS_FOCUS_DISTANCE, 0f);
            m.set(CaptureResult.REQUEST_PIPELINE_DEPTH, (byte) 1); m.set(CaptureResult.STATISTICS_SCENE_FLICKER, CaptureResult.STATISTICS_SCENE_FLICKER_NONE); m.set(CaptureResult.STATISTICS_LENS_SHADING_MAP_MODE, 0);
            return q;
        }
        public SubmitInfo submitRequest(CaptureRequest r, boolean again) { return submitRequestList(new CaptureRequest[] { r }, again); }
        public synchronized SubmitInfo submitRequestList(CaptureRequest[] l, boolean streaming) {
            open();
            if (l == null || l.length == 0) throw bad("Camera " + id + ": Sent null request. Rejecting request.");
            int n = requests++;
            ArrayList<Req> q = new ArrayList<>();
            int w = 0, h = 0;
            for (int i = 0; i < l.length; i++) { Req r = req(l[i], n, i, streaming); q.add(r); w = Math.max(w, r.w); h = Math.max(h, r.h); }
            // a list has the same camera for all of it
            for (Req r : q) { r.w = w; r.h = h; }
            long was = last;
            if (streaming) { again = q; againId = n; last = -1; } else { queue.addAll(q); was = next + queue.size() - 1; }
            // (also if all of it is thrown away before the thread gets to it: whoever has asked for something hears when the camera rests again)
            idle = false; notifyAll();
            return new SubmitInfo(n, was);
        }
        public synchronized long cancelRequest(int n) {
            open();
            if (again == null || againId != n) throw bad("Camera " + id + ": Did not find request ID " + n + " in list of streaming requests");
            again = null;
            long l = last; last = -1;
            return l;
        }
        public void waitUntilIdle() {
            synchronized (this) {
                open();
                if (again != null) throw new ServiceSpecificException(ERROR_INVALID_OPERATION, "Attempt to waitUntilIdle when there are active streaming requests");
                hurry++;
                try { while ((busy || !queue.isEmpty()) && !broken && eye != null) wait(); } catch (InterruptedException e) { Thread.currentThread().interrupt(); } finally { hurry--; }
            }
        }
        public long flush() {
            synchronized (this) {
                open();
                again = null;
                long l = last; last = -1;
                // (first those that wait for their turn: when the one that waits for its picture is through, the camera is at rest, and that is the end of it)
                for (Req r; (r = queue.poll()) != null; ) lost(r, next++);
                flush = busy;
                try { while (flush && !broken && eye != null) wait(); } catch (InterruptedException e) { Thread.currentThread().interrupt(); }
                return l;
            }
        }
        private void lost(Req r, long frame) { CaptureResultExtras x = extras(r, frame); tell(c -> c.onDeviceError(ICameraDeviceCallbacks.ERROR_CAMERA_REQUEST, x)); }

        @Override public void run() {
            while (true) {
                Req r; long n; Eye e;
                synchronized (this) {
                    busy = flush = false;
                    notifyAll();
                    if (queue.isEmpty() && again != null) { queue.addAll(again); last = next + again.size() - 1; }
                    if (eye == null) return;
                    r = queue.poll();
                    if (r == null) {
                        // (not if there is something to do again by the time that the app would hear of it: it would believe that nothing is left to throw away)
                        if (!idle) { idle = true; tell(c -> { synchronized (this) { if (!idle) return; } c.onDeviceIdle(); }); }
                        try { wait(2000); } catch (InterruptedException x) { }
                        if (queue.isEmpty() && again == null && eye != null) eye.rest();
                        continue;
                    }
                    n = next++; busy = true; idle = false; e = eye;
                    if (queue.isEmpty() && again == null) tell(ICameraDeviceCallbacks::onRequestQueueEmpty);
                }
                try { take(e, r, n); } catch (RuntimeException x) { Log.w("Lens", "camera " + id, x); lost(r, n); }
            }
        }
        private void take(Eye e, Req r, long n) {
            long f, from = SystemClock.elapsedRealtime();
            while ((f = e.next(r.w, r.h, r.fps, 50)) == 0) {
                if (e.why != null) { fail(e.forbidden() ? ICameraDeviceCallbacks.ERROR_CAMERA_DISABLED : ICameraDeviceCallbacks.ERROR_CAMERA_DEVICE); return; }
                synchronized (this) { if (eye == null || broken) return; if (flush || hurry > 0 && SystemClock.elapsedRealtime() - from > 300) { lost(r, n); return; } }
            }
            CaptureResultExtras x = extras(r, n);
            long ns = e.ns;
            tell(c -> c.onCaptureStarted(x, ns));
            try {
                boolean front = id == Eye.FRONT;
                for (Out o : r.outs) for (Surface s : o.to) {
                    int[] a = Eye.about(s);
                    if (a == null) continue;
                    if (a[0] == 3 && a[3] == ImageFormat.JPEG) {
                        long p = Eye.fit(f, r.window, o.w, o.h, false);
                        Byte q = r.r.get(CaptureRequest.JPEG_QUALITY); Integer t = r.r.get(CaptureRequest.JPEG_ORIENTATION);
                        try { Eye.photo(s, Eye.jpeg(p, q == null ? 95 : q, t == null ? 0 : t, r.r.get(CaptureRequest.JPEG_THUMBNAIL_SIZE), r.r.get(CaptureRequest.JPEG_GPS_LOCATION)), ns); } finally { Eye.free(p); }
                        continue;
                    }
                    // what people look at is turned for them, and mirrored in front: a window follows the way the device is held, a texture does not, and the app turns that one
                    boolean seen = a[0] < 3;
                    int turn = a[0] == 1 ? e.up : a[0] == 2 ? Eye.sits(id) : 0;
                    long p = Eye.fit(f, r.window, o.w, o.h, front && seen);
                    if (p != 0) try { Codec.show(p, s, ns, front ? (360 - turn) % 360 : turn); } finally { Eye.free(p); }
                }
            } finally { Eye.free(f); }
            CameraMetadataNative m = new CameraMetadataNative(r.base);
            m.set(CaptureResult.SENSOR_TIMESTAMP, ns);
            states(r.r, m);
            tell(c -> c.onResultReceived(m, x, new PhysicalCaptureResultInfo[0]));
        }

        private int focus, light;
        private static boolean on(Boolean b) { return b != null && b; }
        /**
         * The lens is always as sharp as it can be, and the brightness follows by itself. Many apps wait until both say so, with steps in between: focused after they have asked for it, and a short while of
         * measuring before a photo.
         */
        private void states(CaptureRequest r, CameraMetadataNative m) {
            Integer af = r.get(CaptureRequest.CONTROL_AF_MODE), t = r.get(CaptureRequest.CONTROL_AF_TRIGGER), p = r.get(CaptureRequest.CONTROL_AE_PRECAPTURE_TRIGGER), ae = r.get(CaptureRequest.CONTROL_AE_MODE);
            int mode = af == null ? 0 : af;
            boolean always = mode == CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE || mode == CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_VIDEO;
            if (t != null && t == CaptureRequest.CONTROL_AF_TRIGGER_START) focus = CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED;
            else if (t != null && t == CaptureRequest.CONTROL_AF_TRIGGER_CANCEL || focus != CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED) focus = always ? CaptureResult.CONTROL_AF_STATE_PASSIVE_FOCUSED : CaptureResult.CONTROL_AF_STATE_INACTIVE;
            m.set(CaptureResult.CONTROL_AF_STATE, focus);
            if (p != null && p == CaptureRequest.CONTROL_AE_PRECAPTURE_TRIGGER_START) light = 3; else if (p != null && p == CaptureRequest.CONTROL_AE_PRECAPTURE_TRIGGER_CANCEL) light = 0;
            m.set(CaptureResult.CONTROL_AE_STATE, ae != null && ae == 0 ? CaptureResult.CONTROL_AE_STATE_INACTIVE : light > 0 ? CaptureResult.CONTROL_AE_STATE_PRECAPTURE : on(r.get(CaptureRequest.CONTROL_AE_LOCK)) ? CaptureResult.CONTROL_AE_STATE_LOCKED : CaptureResult.CONTROL_AE_STATE_CONVERGED);
            if (light > 0) light--;
            m.set(CaptureResult.CONTROL_AWB_STATE, on(r.get(CaptureRequest.CONTROL_AWB_LOCK)) ? CaptureResult.CONTROL_AWB_STATE_LOCKED : CaptureResult.CONTROL_AWB_STATE_CONVERGED);
        }
    }
}
