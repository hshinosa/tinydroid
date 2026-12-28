package id.tinydroid.suite;

import android.app.Activity;
import android.content.*;
import android.graphics.*;
import android.hardware.Camera;
import android.hardware.camera2.*;
import android.hardware.camera2.params.*;
import android.media.*;
import android.net.Uri;
import android.os.*;
import android.provider.MediaStore;
import android.util.*;
import android.view.*;
import android.widget.LinearLayout;
import java.io.*;
import java.nio.ByteBuffer;
import java.util.*;
import java.util.concurrent.*;

/** The camera: android.hardware.camera2, android.hardware.Camera and the page for a photo. The host shows known colours (host/src/senses.rs): what stands upright is red and green above, blue and a grey that changes below. */
@SuppressWarnings("deprecation")
class Kamera {
    static final String UP = "red green blue grey", MIRROR = "green red grey blue", /* as the camera at the back sees it, in the device that stands */ BACK = "green grey red blue", FRONT = "blue red grey green";
    static void eq(Object a, Object b) { Suite.eq(a, b); }
    static String name(int c) {
        int r = c >> 16 & 255, g = c >> 8 & 255, b = c & 255;
        if (Math.max(r, Math.max(g, b)) - Math.min(r, Math.min(g, b)) < 24) return "grey";
        return r > 200 && g < 60 && b < 60 ? "red" : g > 200 && r < 60 && b < 60 ? "green" : b > 200 && r < 60 && g < 60 ? "blue" : Integer.toHexString(c);
    }
    interface At { int at(float x, float y); }
    /** The four corners, line after line */
    static String corners(At a) { return name(a.at(.2f, .2f)) + " " + name(a.at(.8f, .2f)) + " " + name(a.at(.2f, .8f)) + " " + name(a.at(.8f, .8f)); }
    static String corners(Bitmap b) { return corners((x, y) -> b.getPixel((int) (x * b.getWidth()), (int) (y * b.getHeight()))); }
    static int rgb(int y, int u, int v) { u -= 128; v -= 128; return Color.rgb(clip(y + 1.402 * v), clip(y - .344 * u - .714 * v), clip(y + 1.772 * u)); }
    static int clip(double d) { return (int) Math.max(0, Math.min(255, d + .5)); }
    static int get(Image.Plane p, int x, int y) { return p.getBuffer().get(y * p.getRowStride() + x * p.getPixelStride()) & 255; }
    static String corners(Image i) { Image.Plane[] p = i.getPlanes(); int w = i.getWidth(), h = i.getHeight(); return corners((x, y) -> { int a = (int) (x * w), b = (int) (y * h); return rgb(get(p[0], a, b), get(p[1], a / 2, b / 2), get(p[2], a / 2, b / 2)); }); }
    static String nv21(byte[] d, int w, int h) { return corners((x, y) -> { int a = (int) (x * w), b = (int) (y * h), c = w * h + b / 2 * w + (a & ~1); return rgb(d[b * w + a] & 255, d[c + 1] & 255, d[c] & 255); }); }
    static String yv12(byte[] d, int w, int h) { return corners((x, y) -> { int a = (int) (x * w), b = (int) (y * h), c = w * h + b / 2 * (w / 2) + a / 2; return rgb(d[b * w + a] & 255, d[c + w * h / 4] & 255, d[c] & 255); }); }
    static byte[] bytes(Image i) { ByteBuffer b = i.getPlanes()[0].getBuffer(); byte[] d = new byte[b.remaining()]; b.get(d); return d; }
    static <T> T soon(BlockingQueue<T> q) throws Exception { T t = q.poll(10, TimeUnit.SECONDS); if (t == null) throw new AssertionError("nothing came"); return t; }
    static void allow(Suite s) throws Exception { if (s.checkSelfPermission("android.permission.CAMERA") != 0) eq(Buku.ask(s, Buku.want(s, "android.permission.CAMERA"), "Allow"), "7[0]"); }

    /** Two views for pictures above each other */
    public static class Layar extends Activity {
        static final BlockingQueue<Layar> now = new LinkedBlockingQueue<>();
        TextureView t; SurfaceView v; final CountDownLatch ready = new CountDownLatch(2);
        @Override protected void onCreate(Bundle b) {
            super.onCreate(b);
            LinearLayout l = new LinearLayout(this); l.setOrientation(LinearLayout.VERTICAL);
            l.addView(t = new TextureView(this), new LinearLayout.LayoutParams(300, 400)); l.addView(v = new SurfaceView(this), new LinearLayout.LayoutParams(300, 400));
            v.getHolder().setFixedSize(640, 480);
            v.getHolder().addCallback(new SurfaceHolder.Callback() { public void surfaceCreated(SurfaceHolder h) { ready.countDown(); } public void surfaceChanged(SurfaceHolder h, int f, int w, int x) { } public void surfaceDestroyed(SurfaceHolder h) { } });
            t.setSurfaceTextureListener(new TextureView.SurfaceTextureListener() { public void onSurfaceTextureAvailable(SurfaceTexture s, int w, int h) { ready.countDown(); } public void onSurfaceTextureSizeChanged(SurfaceTexture s, int w, int h) { } public boolean onSurfaceTextureDestroyed(SurfaceTexture s) { return true; } public void onSurfaceTextureUpdated(SurfaceTexture s) { } });
            setContentView(l); now.add(this);
        }
        String seen() throws Exception { FutureTask<Bitmap> f = new FutureTask<>(() -> t.getBitmap()); runOnUiThread(f); return corners(f.get()); }
        /** What stands on the screen where the SurfaceView is */
        String shown() throws Exception {
            Bitmap b = Bitmap.createBitmap(300, 400, Bitmap.Config.ARGB_8888); LinkedBlockingQueue<Integer> r = new LinkedBlockingQueue<>();
            PixelCopy.request(v, b, r::add, new Handler(Looper.getMainLooper())); eq(soon(r), 0); return corners(b);
        }
        void until(Callable<String> c, String want) throws Exception { String got = null; for (int i = 0; i < 200; i++) { got = c.call(); if (got.equals(want)) return; Thread.sleep(20); } eq(got, want); }
    }
    static Layar layar(Suite s) throws Exception { Buku.until(s, () -> s.hasWindowFocus()); s.runOnUiThread(() -> s.startActivity(new Intent(s, Layar.class))); Layar l = soon(Layar.now); eq(l.ready.await(5, TimeUnit.SECONDS), true); return l; }

    /** An open camera2, with what it says */
    static final class Two implements AutoCloseable {
        final CameraManager m; final HandlerThread t = new HandlerThread("kamera"); final Handler h;
        final LinkedBlockingQueue<Object> said = new LinkedBlockingQueue<>(); final LinkedBlockingQueue<TotalCaptureResult> results = new LinkedBlockingQueue<>(); final LinkedBlockingQueue<String> turns = new LinkedBlockingQueue<>();
        CameraDevice d; CameraCaptureSession c; final String id;
        Two(Suite s, String id) throws Exception {
            m = s.getSystemService(CameraManager.class); this.id = id; t.start(); h = new Handler(t.getLooper());
            m.openCamera(id, new CameraDevice.StateCallback() { public void onOpened(CameraDevice d) { said.add(d); } public void onDisconnected(CameraDevice d) { said.add("gone"); } public void onError(CameraDevice d, int e) { said.add("error " + e); } public void onClosed(CameraDevice d) { said.add("closed"); } }, h);
            d = (CameraDevice) soon(said);
        }
        CameraCaptureSession session(Surface... l) throws Exception {
            d.createCaptureSession(Arrays.asList(l), new CameraCaptureSession.StateCallback() { public void onConfigured(CameraCaptureSession c) { said.add(c); } public void onConfigureFailed(CameraCaptureSession c) { said.add("failed"); } }, h);
            Object o = soon(said); if (!(o instanceof CameraCaptureSession)) throw new AssertionError("" + o); return c = (CameraCaptureSession) o;
        }
        final CameraCaptureSession.CaptureCallback back = new CameraCaptureSession.CaptureCallback() {
            @Override public void onCaptureStarted(CameraCaptureSession c, CaptureRequest r, long ns, long n) { turns.add("start"); }
            @Override public void onCaptureCompleted(CameraCaptureSession c, CaptureRequest r, TotalCaptureResult t) { results.add(t); turns.add("done"); }
            @Override public void onCaptureFailed(CameraCaptureSession c, CaptureRequest r, CaptureFailure f) { turns.add("failed " + f.getReason()); }
            @Override public void onCaptureSequenceCompleted(CameraCaptureSession c, int id, long n) { turns.add("all"); }
            @Override public void onCaptureSequenceAborted(CameraCaptureSession c, int id) { turns.add("none"); }
        };
        CaptureRequest.Builder ask(int what, Surface... l) throws Exception { CaptureRequest.Builder b = d.createCaptureRequest(what); for (Surface x : l) b.addTarget(x); return b; }
        @Override public void close() throws Exception { d.close(); for (Object o; !"closed".equals(o = soon(said)); ) if (o instanceof String) throw new AssertionError(o); t.quitSafely(); }
    }
    /** All that come, and the last ones if nobody looks */
    static LinkedBlockingQueue<Image> images(ImageReader r, Handler h) { LinkedBlockingQueue<Image> q = new LinkedBlockingQueue<>(); r.setOnImageAvailableListener(x -> { for (Image o; q.size() >= x.getMaxImages() - 1 && (o = q.poll()) != null; ) o.close(); Image i = x.acquireNextImage(); if (i != null) q.add(i); }, h); return q; }
    static int exif(byte[] j) throws IOException { return new ExifInterface(new ByteArrayInputStream(j)).getAttributeInt("Orientation", 0); }

    // libcamera2ndk: jni/kamera_uji.c
    static native int denied();
    static native int begin(int id, Surface a, Surface b);
    static native int step(int next);
    static native int end();
    static void until(int want) throws Exception { int k = 0; for (int i = 0; i < 6000 && (k = step(0)) != want && k >= 0; i++) Thread.sleep(5); eq(k, want); }
    static final boolean NATIVE = Kamera.class.getClassLoader().getResource("lib/arm64-v8a/libkamera_uji.so") != null;

    static void all(Suite s) {
        s.sense("camera: what it says about itself", () -> {
            android.content.pm.PackageManager p = s.getPackageManager();
            for (String f : new String[] { "", ".any", ".front" }) eq(p.hasSystemFeature("android.hardware.camera" + f), true); for (String f : new String[] { ".flash", ".autofocus" }) eq(p.hasSystemFeature("android.hardware.camera" + f), false);
            CameraManager m = s.getSystemService(CameraManager.class);
            eq(Arrays.toString(m.getCameraIdList()), "[0, 1]"); eq(Camera.getNumberOfCameras(), 2);
            for (int i = 0; i < 2; i++) {
                CameraCharacteristics c = m.getCameraCharacteristics("" + i); Camera.CameraInfo o = new Camera.CameraInfo(); Camera.getCameraInfo(i, o);
                eq(c.get(CameraCharacteristics.LENS_FACING), 1 - i); eq(c.get(CameraCharacteristics.SENSOR_ORIENTATION), i == 0 ? 90 : 270); eq(o.facing, i); eq(o.orientation, i == 0 ? 90 : 270);
                eq(c.get(CameraCharacteristics.INFO_SUPPORTED_HARDWARE_LEVEL), CameraCharacteristics.INFO_SUPPORTED_HARDWARE_LEVEL_LIMITED); eq(Arrays.toString(c.get(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES)), "[0]");
                eq(c.get(CameraCharacteristics.SENSOR_INFO_ACTIVE_ARRAY_SIZE), new Rect(0, 0, 1920, 1080)); eq(c.get(CameraCharacteristics.FLASH_INFO_AVAILABLE), false); eq(c.get(CameraCharacteristics.CONTROL_ZOOM_RATIO_RANGE), new Range<>(1f, 4f));
                StreamConfigurationMap k = c.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP);
                eq(k.isOutputSupportedFor(ImageFormat.JPEG) && k.isOutputSupportedFor(ImageFormat.YUV_420_888) && k.isOutputSupportedFor(SurfaceTexture.class) && k.isOutputSupportedFor(SurfaceHolder.class) && k.isOutputSupportedFor(ImageReader.class), true); eq(k.isOutputSupportedFor(ImageFormat.RAW_SENSOR), false);
                for (int f : new int[] { ImageFormat.JPEG, ImageFormat.YUV_420_888 }) { List<Size> l = Arrays.asList(k.getOutputSizes(f)); eq(l.contains(new Size(1920, 1080)) && l.contains(new Size(1280, 720)) && l.contains(new Size(640, 480)) && l.contains(new Size(320, 240)), true); eq(k.getOutputMinFrameDuration(f, new Size(1920, 1080)), 33333333L); }
                eq(Arrays.asList(k.getOutputSizes(SurfaceTexture.class)).contains(new Size(1440, 1080)), true);
                eq(c.getKeys().contains(CameraCharacteristics.LENS_FACING), true); eq(c.getAvailableCaptureRequestKeys().contains(CaptureRequest.JPEG_ORIENTATION), true); eq(c.getAvailableCaptureResultKeys().contains(CaptureResult.CONTROL_AF_STATE), true); for (CameraCharacteristics.Key<?> x : c.getKeys()) if (c.get(x) == null) throw new AssertionError(x);
                eq(c.get(CameraCharacteristics.SCALER_MANDATORY_STREAM_COMBINATIONS).length > 5, true); eq(CamcorderProfile.hasProfile(i, CamcorderProfile.QUALITY_720P), true); eq(CamcorderProfile.get(i, CamcorderProfile.QUALITY_HIGH).videoFrameWidth, 1920); eq(CamcorderProfile.hasProfile(i, CamcorderProfile.QUALITY_2160P), false);
            }
            try { m.getCameraCharacteristics("7"); eq(1, 2); } catch (IllegalArgumentException e) { }
            try { m.setTorchMode("0", true); eq(1, 2); } catch (IllegalArgumentException e) { }
            eq(p.queryIntentActivities(new Intent(MediaStore.ACTION_IMAGE_CAPTURE), 0).size(), 1); eq(p.queryIntentActivities(new Intent(MediaStore.ACTION_VIDEO_CAPTURE), 0).size(), 1);
        });
        s.sense("camera: only with permission", () -> {
            if (s.checkSelfPermission("android.permission.CAMERA") == 0) return;
            CameraManager m = s.getSystemService(CameraManager.class);
            try { m.openCamera("0", new CameraDevice.StateCallback() { public void onOpened(CameraDevice d) { } public void onDisconnected(CameraDevice d) { } public void onError(CameraDevice d, int e) { } }, new Handler(Looper.getMainLooper())); eq(1, 2); } catch (SecurityException e) { }
            try { Camera.open(0); eq(1, 2); } catch (RuntimeException e) { eq(e.getMessage(), "Fail to connect to camera service"); }
            if (NATIVE) { System.loadLibrary("kamera_uji"); eq(denied(), 0); }
            // an app that says that it uses the camera may not let others do it instead
            try { s.startActivity(new Intent(MediaStore.ACTION_IMAGE_CAPTURE)); eq(1, 2); } catch (SecurityException e) { }
        });
        s.sense("camera2: YUV, JPEG and a texture at a time", () -> {
            allow(s);
            LinkedBlockingQueue<String> free = new LinkedBlockingQueue<>();
            CameraManager.AvailabilityCallback a = new CameraManager.AvailabilityCallback() { @Override public void onCameraAvailable(String id) { free.add("free " + id); } @Override public void onCameraUnavailable(String id) { free.add("taken " + id); } };
            CameraManager m = s.getSystemService(CameraManager.class); m.registerAvailabilityCallback(a, new Handler(Looper.getMainLooper())); eq(new TreeSet<>(Arrays.asList(soon(free), soon(free))).toString(), "[free 0, free 1]");
            Layar l = layar(s);
            for (String id : new String[] { "0", "1" }) {
                boolean front = id.equals("1");
                ImageReader y = ImageReader.newInstance(640, 480, ImageFormat.YUV_420_888, 12), j = ImageReader.newInstance(1280, 720, ImageFormat.JPEG, 2);
                try (Two c = new Two(s, id)) {
                    eq(soon(free), "taken " + id);
                    SurfaceTexture x = l.t.getSurfaceTexture(); x.setDefaultBufferSize(640, 480); Surface t = new Surface(x), v = l.v.getHolder().getSurface();
                    LinkedBlockingQueue<Image> ys = images(y, c.h), js = images(j, c.h);
                    c.session(t, v, y.getSurface(), j.getSurface());
                    CaptureRequest.Builder b = c.ask(CameraDevice.TEMPLATE_PREVIEW, t, v, y.getSurface()); b.setTag("tanda");
                    c.c.setRepeatingRequest(b.build(), c.back, c.h);
                    long was = 0;
                    for (int i = 0; i < 5; i++) {
                        Image k = soon(ys); TotalCaptureResult r = soon(c.results);
                        long ns = r.get(CaptureResult.SENSOR_TIMESTAMP);
                        eq(k.getTimestamp(), ns); eq(ns > was, true); was = ns; eq(Math.abs(SystemClock.elapsedRealtimeNanos() - ns) < 5000000000L, true); eq(r.getRequest().getTag(), "tanda"); eq(r.getFrameNumber(), (long) i);
                        eq(k.getWidth() + "x" + k.getHeight() + " " + k.getFormat() + " " + k.getPlanes().length, "640x480 35 3"); eq(corners(k), front ? FRONT : BACK);
                        // as nearly every phone has it, and many apps expect: V and U in turns
                        ByteBuffer vu = k.getPlanes()[2].getBuffer(); eq(k.getPlanes()[1].getPixelStride(), 2); eq(vu.remaining(), 640 * 240 - 1); eq(vu.get(1), k.getPlanes()[1].getBuffer().get(0));
                        k.close();
                        eq(r.get(CaptureResult.CONTROL_AE_STATE), CaptureResult.CONTROL_AE_STATE_CONVERGED); eq(r.get(CaptureResult.CONTROL_AWB_STATE), CaptureResult.CONTROL_AWB_STATE_CONVERGED); eq(r.get(CaptureResult.SCALER_CROP_REGION), new Rect(0, 0, 1920, 1080));
                    }
                    // the screen shows it upright, and the camera in front like a mirror
                    l.until(l::seen, front ? MIRROR : UP); l.until(l::shown, front ? MIRROR : UP);
                    CaptureRequest.Builder p = c.ask(CameraDevice.TEMPLATE_STILL_CAPTURE, j.getSurface()); p.set(CaptureRequest.JPEG_ORIENTATION, front ? 270 : 90); p.set(CaptureRequest.JPEG_QUALITY, (byte) 90);
                    android.location.Location g = new android.location.Location("x"); g.setLatitude(-6.2); g.setLongitude(106.8); g.setTime(1600000000000L); p.set(CaptureRequest.JPEG_GPS_LOCATION, g);
                    LinkedBlockingQueue<Long> at = new LinkedBlockingQueue<>();
                    c.c.capture(p.build(), new CameraCaptureSession.CaptureCallback() { @Override public void onCaptureCompleted(CameraCaptureSession q, CaptureRequest r, TotalCaptureResult t) { at.add(t.get(CaptureResult.SENSOR_TIMESTAMP)); eq(t.get(CaptureResult.JPEG_ORIENTATION), front ? 270 : 90); } }, c.h);
                    Image k = soon(js); eq(k.getTimestamp(), soon(at)); eq(k.getFormat(), ImageFormat.JPEG); eq(k.getWidth(), 1280); eq(k.getPlanes().length, 1);
                    byte[] d = bytes(k); k.close();
                    Bitmap q = BitmapFactory.decodeByteArray(d, 0, d.length); eq(q.getWidth() + "x" + q.getHeight(), "1280x720"); eq(corners(q), front ? FRONT : BACK); eq(exif(d), front ? 8 : 6);
                    ExifInterface e = new ExifInterface(new ByteArrayInputStream(d)); float[] w = new float[2]; eq(e.getLatLong(w), true); eq(Math.abs(w[0] + 6.2) < .001 && Math.abs(w[1] - 106.8) < .001, true); eq(e.getThumbnailBitmap().getWidth(), 320); eq(e.getAttributeInt("PixelXDimension", 0), 1280);
                }
                eq(soon(free), "free " + id); y.close(); j.close();
            }
            m.unregisterAvailabilityCallback(a); s.runOnUiThread(l::finish);
        });
        if (NATIVE) s.sense("camera: for native code", () -> {
            allow(s); System.loadLibrary("kamera_uji"); Layar l = layar(s);
            for (int id = 0; id < 2; id++) {
                boolean front = id == 1; SurfaceTexture x = l.t.getSurfaceTexture(); x.setDefaultBufferSize(640, 480); Surface t = new Surface(x); eq(begin(id, t, l.v.getHolder().getSurface()), 0); t.release();
                until(2); l.until(l::seen, front ? MIRROR : UP); l.until(l::shown, front ? MIRROR : UP); step(1);
                until(3); try (Two c = new Two(s, "" + (1 - id))) { eq(end(), 0); }
            }
            s.runOnUiThread(l::finish);
        });
        s.sense("camera2: bursts, triggers, zoom and flush", () -> {
            allow(s);
            ImageReader y = ImageReader.newInstance(320, 240, ImageFormat.YUV_420_888, 8), o = ImageReader.newInstance(640, 480, ImageFormat.PRIVATE, 2);
            try (Two c = new Two(s, "0")) {
                LinkedBlockingQueue<Image> ys = images(y, c.h), os = images(o, c.h);
                // what is not on the list is not possible
                ImageReader odd = ImageReader.newInstance(642, 480, ImageFormat.YUV_420_888, 2);
                try { c.session(odd.getSurface()); eq(1, 2); } catch (AssertionError e) { eq(e.getMessage(), "failed"); }
                c.session(y.getSurface(), o.getSurface());
                CaptureRequest.Builder b = c.ask(CameraDevice.TEMPLATE_PREVIEW, y.getSurface());
                c.c.captureBurst(Arrays.asList(b.build(), b.build(), b.build()), c.back, c.h);
                String t = ""; for (int i = 0; i < 7; i++) t += soon(c.turns) + " "; eq(t, "start done start done start done all ");
                TreeSet<Long> ns = new TreeSet<>(); for (int i = 0; i < 3; i++) { Image k = soon(ys); ns.add(k.getTimestamp()); k.close(); } eq(ns.size(), 3); c.results.clear();
                // an app that waits until it is sharp, and then for a time in which the brightness is measured
                b.set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE); c.c.setRepeatingRequest(b.build(), c.back, c.h);
                eq(soon(c.results).get(CaptureResult.CONTROL_AF_STATE), CaptureResult.CONTROL_AF_STATE_PASSIVE_FOCUSED);
                b.set(CaptureRequest.CONTROL_AF_TRIGGER, CaptureRequest.CONTROL_AF_TRIGGER_START); b.set(CaptureRequest.CONTROL_AE_PRECAPTURE_TRIGGER, CaptureRequest.CONTROL_AE_PRECAPTURE_TRIGGER_START);
                c.c.capture(b.build(), c.back, c.h);
                for (TotalCaptureResult r; (r = soon(c.results)).get(CaptureResult.CONTROL_AF_STATE) != CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED; ) while (!ys.isEmpty()) ys.poll().close();
                int before = 1; for (TotalCaptureResult r; (r = soon(c.results)).get(CaptureResult.CONTROL_AE_STATE) == CaptureResult.CONTROL_AE_STATE_PRECAPTURE; before++) { eq(r.get(CaptureResult.CONTROL_AF_STATE), CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED); while (!ys.isEmpty()) ys.poll().close(); } eq(before, 3);
                c.c.stopRepeating(); Thread.sleep(200); while (!ys.isEmpty()) ys.poll().close(); c.results.clear(); c.turns.clear();
                // four times as near, and only what lies at the left above in the sensor: green
                b.set(CaptureRequest.CONTROL_AE_PRECAPTURE_TRIGGER, 0); b.set(CaptureRequest.SCALER_CROP_REGION, new Rect(0, 0, 480, 270)); c.c.capture(b.build(), c.back, c.h);
                Image k = soon(ys); eq(corners(k), "green green green green"); k.close(); eq(soon(c.results).get(CaptureResult.SCALER_CROP_REGION), new Rect(0, 0, 480, 270));
                b.set(CaptureRequest.SCALER_CROP_REGION, new Rect(0, 0, 1920, 1080)); b.set(CaptureRequest.CONTROL_ZOOM_RATIO, 2f); c.c.capture(b.build(), c.back, c.h);
                k = soon(ys); eq(corners(k), BACK); k.close(); eq(soon(c.results).get(CaptureResult.CONTROL_ZOOM_RATIO), 2f);
                CaptureRequest.Builder p = c.ask(CameraDevice.TEMPLATE_PREVIEW, o.getSurface()); c.c.capture(p.build(), null, null); k = soon(os); eq(k.getFormat(), ImageFormat.PRIVATE); eq(k.getWidth(), 640); eq(k.getHardwareBuffer() != null, true); k.close();
                // what waits for its turn when everything is thrown away hears of it
                c.turns.clear(); b.set(CaptureRequest.CONTROL_ZOOM_RATIO, 1f); List<CaptureRequest> many = new ArrayList<>(); for (int i = 0; i < 20; i++) many.add(b.build());
                c.c.captureBurst(many, c.back, c.h); c.c.abortCaptures();
                int failed = 0, done = 0; for (String x; failed + done < 20; ) if ((x = soon(c.turns)).startsWith("failed")) { eq(x, "failed " + CaptureFailure.REASON_FLUSHED); failed++; } else if (x.equals("done")) done++;
                eq(failed > 10, true); c.turns.clear();
            }
            // the browser says no: 960x540 is what the camera of the tests does not lend
            ImageReader no = ImageReader.newInstance(960, 540, ImageFormat.YUV_420_888, 2);
            try (Two c = new Two(s, "0")) {
                CaptureRequest.Builder b = c.ask(CameraDevice.TEMPLATE_PREVIEW, no.getSurface()); b.set(CaptureRequest.JPEG_ORIENTATION, 180); b.set(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE, new Range<>(15, 15)); c.session(no.getSurface());
                Parcel p = Parcel.obtain(); b.build().writeToParcel(p, 0); p.setDataPosition(0); CaptureRequest r = CaptureRequest.CREATOR.createFromParcel(p); p.recycle();
                eq(r.get(CaptureRequest.JPEG_ORIENTATION), 180); eq(r.get(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE), new Range<>(15, 15)); eq(r.getKeys().equals(b.build().getKeys()), true);
                c.c.setRepeatingRequest(b.build(), c.back, c.h); eq(soon(c.said), "error " + CameraDevice.StateCallback.ERROR_CAMERA_DISABLED);
            }
            HandlerThread w = new HandlerThread("kamera"); w.start(); LinkedBlockingQueue<Integer> wrong = new LinkedBlockingQueue<>();
            FutureTask<Camera> f = new FutureTask<>(() -> Camera.open(1)); new Handler(w.getLooper()).post(f); Camera bad = f.get(); bad.setErrorCallback((e, x) -> wrong.add(e));
            Camera.Parameters q = bad.getParameters(); q.setPreviewSize(960, 540); bad.setParameters(q); bad.startPreview(); eq(soon(wrong), Camera.CAMERA_ERROR_EVICTED); bad.release(); w.quitSafely(); no.close();
            // the last one who opens it has it
            Two c = new Two(s, "0"); Camera old = Camera.open(1); eq(soon(c.said), "gone"); old.release(); c.d.close();
            y.close(); o.close();
        });
        s.sense("camera: a SurfaceView that is scaled", () -> {
            // this is how libraries for cameras put a picture that lies on its side into a view that stands
            Layar l = layar(s); int[] at = new int[2];
            Callable<String> where = () -> Tabel.read(l.v, SurfaceView.class, "mRTLastReportedPosition").toString();
            eq(where.call(), "Rect(0, 0 - 0, 0)");
            l.runOnUiThread(() -> { l.v.setPivotX(0); l.v.setPivotY(0); l.v.setScaleX(.5f); l.v.setScaleY(2); l.v.getLocationInWindow(at); });
            Buku.until(s, () -> { try { return !where.call().equals("Rect(0, 0 - 0, 0)"); } catch (Exception e) { throw new AssertionError(e); } });
            l.until(where, "Rect(" + at[0] + ", " + at[1] + " - " + (at[0] + 150) + ", " + (at[1] + 800) + ")");
            // from here on every move comes the same way, and the end of it as well
            l.runOnUiThread(() -> { l.v.setScaleX(1); l.v.setScaleY(1); l.v.setTranslationX(20); });
            l.until(where, "Rect(" + (at[0] + 20) + ", " + at[1] + " - " + (at[0] + 320) + ", " + (at[1] + 400) + ")");
            l.finish();
        });
        s.sense("camera: held another way", () -> {
            allow(s);
            ImageReader y = ImageReader.newInstance(640, 480, ImageFormat.YUV_420_888, 3);
            Buku.until(s, () -> s.hasWindowFocus());
            Putar.log.clear(); s.startActivity(new Intent(s, Putar.Datar.class)); eq(soon(Putar.log), "Datar made: lies lies lies 1"); Putar p = Putar.now;
            for (String id : new String[] { "0", "1" }) try (Two c = new Two(s, id)) {
                LinkedBlockingQueue<Image> ys = images(y, c.h);
                c.session(y.getSurface()); c.c.setRepeatingRequest(c.ask(CameraDevice.TEMPLATE_PREVIEW, y.getSurface()).build(), null, null);
                // the camera at the back is upright by itself in a device that lies on its right side, the one in front as well
                Image k = soon(ys); eq(corners(k), UP); k.close();
                if (id.equals("1")) break;
                p.runOnUiThread(() -> p.setRequestedOrientation(android.content.pm.ActivityInfo.SCREEN_ORIENTATION_PORTRAIT));
                String got = null; for (int i = 0; i < 100 && !BACK.equals(got); i++) { k = soon(ys); got = corners(k); k.close(); } eq(got, BACK);
                p.runOnUiThread(() -> p.setRequestedOrientation(android.content.pm.ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE));
                for (int i = 0; i < 100 && !UP.equals(got); i++) { k = soon(ys); got = corners(k); k.close(); } eq(got, UP);
            }
            p.runOnUiThread(p::finish); Buku.until(s, () -> s.hasWindowFocus() && s.getWindowManager().getDefaultDisplay().getRotation() == 0); y.close(); Putar.log.clear();
        });
        s.sense("android.hardware.Camera", () -> {
            allow(s);
            Layar l = layar(s);
            HandlerThread t = new HandlerThread("kamera"); t.start(); Handler h = new Handler(t.getLooper());
            for (int id = 0; id < 2; id++) {
                int n = id; boolean front = id == 1;
                FutureTask<Camera> f = new FutureTask<>(() -> Camera.open(n)); h.post(f); Camera c = f.get();
                Camera.Parameters p = c.getParameters(); eq(p.getPreviewFormat(), ImageFormat.NV21); eq(p.getSupportedFocusModes().toString(), "[fixed]"); eq(p.getSupportedFlashModes(), null); eq(p.isZoomSupported(), true);
                boolean has = false; for (Camera.Size z : p.getSupportedPreviewSizes()) has |= z.width == 1280 && z.height == 720; eq(has, true);
                p.setPreviewSize(643, 480); try { c.setParameters(p); eq(1, 2); } catch (RuntimeException e) { eq(e.getMessage(), "setParameters failed"); }
                p.setPreviewSize(640, 480); p.setPictureSize(1280, 720); p.setRotation(front ? 270 : 90); c.setParameters(p); eq(c.getParameters().getPictureSize().width, 1280);
                try { c.takePicture(null, null, null); eq(1, 2); } catch (RuntimeException e) { eq(e.getMessage(), "takePicture failed"); }
                LinkedBlockingQueue<byte[]> q = new LinkedBlockingQueue<>(), photo = new LinkedBlockingQueue<>(); LinkedBlockingQueue<String> said = new LinkedBlockingQueue<>();
                // with memory of its own: only as long as there is some
                byte[] mine = new byte[640 * 480 * 3 / 2]; c.addCallbackBuffer(mine); c.setPreviewCallbackWithBuffer((d, x) -> q.add(d));
                // where one would turn it so that it stands upright: a mirror turns the other way
                c.setDisplayOrientation(90); if (front) c.setPreviewDisplay(l.v.getHolder()); else c.setPreviewTexture(l.t.getSurfaceTexture());
                c.startPreview(); byte[] d = soon(q); eq(d == mine, true); eq(nv21(d, 640, 480), front ? FRONT : BACK); eq(q.poll(300, TimeUnit.MILLISECONDS), null); c.addCallbackBuffer(mine); eq(soon(q) == mine, true);
                l.until(front ? l::shown : l::seen, front ? MIRROR : UP);
                c.setPreviewCallback((x, y) -> q.add(x)); eq(soon(q) != soon(q), true); q.clear(); c.setOneShotPreviewCallback((x, y) -> q.add(x)); soon(q); eq(q.size() < 2, true);
                c.autoFocus((ok, x) -> said.add("focus " + ok)); eq(soon(said), "focus true"); c.cancelAutoFocus();
                c.stopPreview(); p = c.getParameters(); p.setPreviewFormat(ImageFormat.YV12); c.setParameters(p); FutureTask<Integer> all = new FutureTask<>(() -> 0); h.post(all); all.get(); q.clear(); c.startPreview(); c.setOneShotPreviewCallback((x, y) -> q.add(x)); eq(yv12(soon(q), 640, 480), front ? FRONT : BACK);
                c.takePicture(() -> said.add("click"), (x, y) -> said.add("raw " + (x == null)), (x, y) -> { said.add("jpeg"); photo.add(x); });
                eq(soon(said) + ", " + soon(said) + ", " + soon(said), "click, raw true, jpeg"); d = soon(photo); Bitmap b = BitmapFactory.decodeByteArray(d, 0, d.length); eq(b.getWidth() + "x" + b.getHeight(), "1280x720"); eq(corners(b), front ? FRONT : BACK); eq(exif(d), front ? 8 : 6);
                // it stands still after a photo
                q.clear(); c.setOneShotPreviewCallback((x, y) -> q.add(x)); eq(q.poll(300, TimeUnit.MILLISECONDS), null); c.startPreview(); soon(q);
                // a film gets the pictures as the sensor has them, in its own size, and goes on when somebody takes a photo meanwhile
                Class<?> k = Class.forName("tinydroid.Shutter"); java.lang.reflect.Method show = k.getDeclaredMethod("show", Camera.class, Surface.class, int.class, int.class, int.class), leave = k.getDeclaredMethod("leave", Camera.class, Surface.class); show.setAccessible(true); leave.setAccessible(true);
                ImageReader film = ImageReader.newInstance(1280, 720, ImageFormat.YUV_420_888, 3); LinkedBlockingQueue<Image> fs = images(film, h);
                show.invoke(null, c, film.getSurface(), 1280, 720, 30); Image i = soon(fs); eq(i.getWidth() + " " + corners(i), "1280 " + (front ? FRONT : BACK)); i.close();
                c.takePicture(null, null, (x, y) -> photo.add(x)); soon(photo); while (!fs.isEmpty()) fs.poll().close(); for (int g = 0; g < 3; g++) soon(fs).close();
                leave.invoke(null, c, film.getSurface()); Thread.sleep(200); while (!fs.isEmpty()) fs.poll().close(); eq(fs.poll(200, TimeUnit.MILLISECONDS), null); film.close();
                c.stopPreview(); c.release(); try { c.startPreview(); eq(1, 2); } catch (RuntimeException e) { } c.release();
            }
            t.quitSafely(); s.runOnUiThread(l::finish);
        });
        s.sense("a photo from the camera app", () -> {
            allow(s);
            ContentResolver r = s.getContentResolver();
            ContentValues v = new ContentValues(); v.put("_display_name", "potret.jpg"); v.put("mime_type", "image/jpeg"); Uri u = r.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, v);
            Intent i = new Intent(MediaStore.ACTION_IMAGE_CAPTURE);
            for (Uri to : new Uri[] { u, null }) {
                Buku.until(s, () -> s.hasWindowFocus() && Touch.windows().size() == 1); Buku.Minta.got.clear(); Buku.Minta.back = null;
                Intent x = new Intent(i); if (to != null) x.putExtra(MediaStore.EXTRA_OUTPUT, to); s.runOnUiThread(() -> s.startActivity(new Intent(s, Buku.Minta.class).putExtra("i", x)));
                press(s); Touch.tap(s, "Try again"); press(s); Touch.tap(s, "Use this photo");
                eq(soon(Buku.Minta.got), "9 -1");
                if (to != null) { byte[] d = Suite.all(r.openInputStream(to)); Bitmap b = BitmapFactory.decodeByteArray(d, 0, d.length); eq(b.getWidth(), 1920); eq(corners(b), BACK); eq(exif(d), 6); }
                else { Bitmap b = Buku.Minta.back.getParcelableExtra("data"); eq(b.getHeight() > b.getWidth() && b.getHeight() < 400, true); eq(corners(b), UP); }
            }
            eq(r.delete(u, null, null), 1);
            Buku.until(s, () -> s.hasWindowFocus() && Touch.windows().size() == 1); eq(Buku.ask(s, new Intent(s, Buku.Minta.class).putExtra("i", i), "Cancel"), "9 0");
        });
    }
    static String corners(int[] q) { return name(q[1]) + " " + name(q[2]) + " " + name(q[3]) + " " + name(q[4]); }
    /** A film of a camera that is `turn` degrees from upright, with the tone of the microphone if it has sound; how many pictures one sees of it */
    static void film(File f, int w, int h, int turn, String want, boolean loud) throws Exception {
        MediaMetadataRetriever i = new MediaMetadataRetriever(); i.setDataSource(f.getPath()); eq(i.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH) + "x" + i.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT) + " " + i.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_ROTATION), w + "x" + h + " " + turn); eq(corners(i.getFrameAtTime(0)), UP); i.release();
        // the decoder shows it as the camera has seen it
        MediaExtractor e = new MediaExtractor(); e.setDataSource(f.getPath()); eq(e.getTrackCount(), loud ? 2 : 1); int t = 0; while (!e.getTrackFormat(t).getString(MediaFormat.KEY_MIME).startsWith("video/")) t++; e.selectTrack(t);
        Kodek.Film m = new Kodek.Film(); m.f = e.getTrackFormat(t); eq(m.f.getInteger(MediaFormat.KEY_ROTATION, 0), turn); m.f.setInteger(MediaFormat.KEY_ROTATION, 0); ByteBuffer b = ByteBuffer.allocate(1 << 20);
        do { b.clear(); byte[] d = new byte[e.readSampleData(b, 0)]; b.get(d); MediaCodec.BufferInfo n = new MediaCodec.BufferInfo(); n.presentationTimeUs = e.getSampleTime(); m.d.add(d); m.i.add(n); } while (e.advance()); e.release();
        List<int[]> l = m.look(); eq(l.size(), m.d.size()); if (l.size() < 5) throw new AssertionError(l.size() + " pictures"); for (int[] q : l) eq(corners(q), want);
        if (loud) { int[] a = new int[3]; byte[] d = Rekam.decode(f, 2, a); eq(Suara.tones(d, a[1], a[0]), a[1] == 2 ? "440 440" : "440"); }
        eq(Kodek.play(f, turn % 180 == 0 ? w : h, turn % 180 == 0 ? h : w).size() >= 3, true); f.delete();
    }
    static MediaRecorder recorder(File f, int eye, boolean loud) { MediaRecorder r = new MediaRecorder(); if (loud) r.setAudioSource(MediaRecorder.AudioSource.CAMCORDER); r.setVideoSource(eye); return r; }
    static void films(Suite s) {
        s.sense("filming with camera2", () -> {
            allow(s); Rekam.may(s); File f = new File(s.getFilesDir(), "film.mp4"); StreamConfigurationMap k = s.getSystemService(CameraManager.class).getCameraCharacteristics("0").get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP); eq(k.isOutputSupportedFor(MediaRecorder.class) && k.isOutputSupportedFor(MediaCodec.class), true); eq(Arrays.asList(k.getOutputSizes(MediaRecorder.class)).contains(new Size(1280, 720)), true);
            for (String id : new String[] { "0", "1" }) try (Two c = new Two(s, id)) {
                boolean front = id.equals("1"); int turn = front ? 270 : 90; ImageReader y = ImageReader.newInstance(640, 480, ImageFormat.YUV_420_888, 4); LinkedBlockingQueue<Image> ys = images(y, c.h);
                MediaRecorder r = recorder(f, MediaRecorder.VideoSource.SURFACE, true); r.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4); r.setOutputFile(f); r.setVideoSize(640, 480); r.setVideoFrameRate(30); r.setVideoEncodingBitRate(1500000); r.setVideoEncoder(MediaRecorder.VideoEncoder.H264); r.setAudioEncoder(MediaRecorder.AudioEncoder.AAC); r.setAudioSamplingRate(48000); r.setOrientationHint(turn); r.prepare();
                Surface to = r.getSurface(); c.session(y.getSurface(), to); c.c.setRepeatingRequest(c.ask(CameraDevice.TEMPLATE_RECORD, y.getSurface(), to).build(), c.back, c.h); soon(ys); r.start(); Thread.sleep(700); r.stop(); c.c.stopRepeating(); r.release(); film(f, 640, 480, turn, front ? FRONT : BACK, true); y.close();
            }
            // and into an encoder of one's own, with the times of the pictures
            try (Two c = new Two(s, "0")) {
                MediaCodec e = Kodek.encoder(Kodek.format(1280, 720, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface, 3000000, 30, 1)); Surface to = e.createInputSurface(); e.start(); Kodek.Film m = new Kodek.Film(); c.session(to); c.c.setRepeatingRequest(c.ask(CameraDevice.TEMPLATE_RECORD, to).build(), c.back, c.h);
                for (long end = System.nanoTime() + 5000000000L; m.d.size() < 6 && System.nanoTime() < end; ) m.take(e, 20); c.c.stopRepeating(); while (!"all".equals(soon(c.turns))) { } e.signalEndOfInputStream(); for (int i = 0; !m.take(e, 100); i++) eq(i < 50, true); e.release();
                List<int[]> l = m.look(); eq(l.size() >= 6, true); for (int[] q : l) eq(corners(q), BACK); List<Long> at = new ArrayList<>(); for (TotalCaptureResult r : c.results) at.add(r.get(CaptureResult.SENSOR_TIMESTAMP) / 1000); for (MediaCodec.BufferInfo i : m.i) eq(at.contains(i.presentationTimeUs), true);
            }
        });
        s.sense("filming with android.hardware.Camera", () -> {
            allow(s); Rekam.may(s); Layar l = layar(s); File f = new File(s.getFilesDir(), "film.mp4"); HandlerThread t = new HandlerThread("film"); t.start(); Handler h = new Handler(t.getLooper());
            for (int id = 0; id < 2; id++) {
                boolean front = id == 1; int turn = front ? 270 : 90, n = id; FutureTask<Camera> o = new FutureTask<>(() -> Camera.open(n)); h.post(o); Camera c = o.get(); LinkedBlockingQueue<byte[]> q = new LinkedBlockingQueue<>(); c.setPreviewDisplay(l.v.getHolder()); c.setDisplayOrientation(90); c.startPreview(); c.setOneShotPreviewCallback((d, x) -> q.add(d)); soon(q);
                c.unlock(); MediaRecorder r = new MediaRecorder(); r.setCamera(c); r.setAudioSource(MediaRecorder.AudioSource.CAMCORDER); r.setVideoSource(MediaRecorder.VideoSource.CAMERA); CamcorderProfile p = CamcorderProfile.get(id, CamcorderProfile.QUALITY_480P); r.setProfile(p); r.setOutputFile(f.getPath()); r.setOrientationHint(turn); r.setPreviewDisplay(l.v.getHolder().getSurface()); r.prepare(); r.start(); Thread.sleep(300); l.until(l::shown, front ? MIRROR : UP); Thread.sleep(400); r.stop(); r.release(); c.reconnect();
                // it is still there afterwards
                c.setOneShotPreviewCallback((d, x) -> q.add(d)); soon(q); c.lock(); c.stopPreview(); c.release(); film(f, 640, 480, turn, front ? FRONT : BACK, true);
            }
            // whoever names none gets the one at the back, and it is free again afterwards; at another speed
            MediaRecorder r = recorder(f, MediaRecorder.VideoSource.DEFAULT, false); r.setOutputFormat(MediaRecorder.OutputFormat.THREE_GPP); r.setVideoEncoder(MediaRecorder.VideoEncoder.DEFAULT); r.setVideoSize(320, 240); r.setVideoFrameRate(15); r.setOutputFile(f); r.setOrientationHint(90); r.prepare(); r.start(); Thread.sleep(700); r.stop(); r.release(); film(f, 320, 240, 90, BACK, false);
            FutureTask<Camera> o = new FutureTask<>(() -> Camera.open(0)); h.post(o); o.get().release();
            // one that is closed already films nothing
            Camera c = Camera.open(0); c.release(); MediaRecorder x = new MediaRecorder(); x.setCamera(c); x.setVideoSource(MediaRecorder.VideoSource.CAMERA); x.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4); x.setVideoEncoder(MediaRecorder.VideoEncoder.H264); x.setOutputFile(f); x.prepare(); try { x.start(); eq(1, 2); } catch (RuntimeException e) { } x.release(); f.delete();
            t.quitSafely(); s.runOnUiThread(l::finish);
        });
        s.sense("a video from the camera app", () -> {
            allow(s); Rekam.may(s); ContentResolver r = s.getContentResolver(); File f = new File(s.getFilesDir(), "film.mp4"); ContentValues v = new ContentValues(); v.put("_display_name", "pendek.mp4"); v.put("mime_type", "video/mp4"); Uri u = r.insert(MediaStore.Video.Media.EXTERNAL_CONTENT_URI, v);
            for (Uri to : new Uri[] { u, null }) {
                Buku.until(s, () -> s.hasWindowFocus() && Touch.windows().size() == 1); Buku.Minta.got.clear(); Buku.Minta.back = null;
                Intent x = new Intent(MediaStore.ACTION_VIDEO_CAPTURE); if (to != null) x.putExtra(MediaStore.EXTRA_OUTPUT, to).putExtra(MediaStore.EXTRA_DURATION_LIMIT, 1).putExtra(MediaStore.EXTRA_VIDEO_QUALITY, 0); s.runOnUiThread(() -> s.startActivity(new Intent(s, Buku.Minta.class).putExtra("i", x)));
                // once it ends by itself, once somebody ends it
                press(s, "Record a video"); if (to == null) { Thread.sleep(600); View[] b = { null }; Buku.until(s, () -> { for (View w : Touch.windows()) { ArrayList<View> l = new ArrayList<>(); w.findViewsWithText(l, "Stop", View.FIND_VIEWS_WITH_CONTENT_DESCRIPTION); if (!l.isEmpty()) { b[0] = l.get(0); return true; } } return false; }); s.runOnUiThread(b[0]::performClick); }
                Touch.tap(s, "Use this video"); eq(soon(Buku.Minta.got), "9 -1"); Uri d = Buku.Minta.back.getData(); if (to != null) eq(d, to);
                try (android.database.Cursor c = r.query(d, new String[] { "relative_path", "mime_type" }, null, null, null)) { eq(c.moveToFirst(), true); eq(c.getString(1), "video/mp4"); if (to == null) eq(c.getString(0), "DCIM/Camera/"); }
                try (InputStream i = r.openInputStream(d); OutputStream o = new FileOutputStream(f)) { o.write(Suite.all(i)); } eq(r.delete(d, null, null), 1); if (to != null) { MediaPlayer p = new MediaPlayer(); p.setDataSource(f.getPath()); p.prepare(); if (p.getDuration() < 700 || p.getDuration() > 1300) throw new AssertionError("a second takes " + p.getDuration() + " ms"); p.release(); }
                film(f, to != null ? 640 : 1280, to != null ? 480 : 720, 90, BACK, true);
            }
            Buku.until(s, () -> s.hasWindowFocus() && Touch.windows().size() == 1); eq(Buku.ask(s, new Intent(s, Buku.Minta.class).putExtra("i", new Intent(MediaStore.ACTION_VIDEO_CAPTURE)), "Cancel"), "9 0");
        });
    }
    static void press(Suite s) throws Exception { press(s, "Take a photo"); }
    /** The round button, once there is a picture to be seen */
    static void press(Suite s, String what) throws Exception {
        View[] f = new View[1];
        Buku.until(s, () -> { for (View w : Touch.windows()) { ArrayList<View> l = new ArrayList<>(); w.findViewsWithText(l, what, View.FIND_VIEWS_WITH_CONTENT_DESCRIPTION); for (View v : l) if (w.hasWindowFocus()) { f[0] = v; return true; } } return false; });
        TextureView[] t = new TextureView[1];
        Buku.until(s, () -> { ViewGroup g = (ViewGroup) ((ViewGroup) f[0].getParent().getParent()).getChildAt(0); t[0] = (TextureView) g.getChildAt(0); Bitmap b = t[0].getBitmap(); return b != null && corners(b).equals(UP); });
        s.runOnUiThread(f[0]::performClick);
    }
}
