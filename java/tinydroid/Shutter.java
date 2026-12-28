// Some texts follow Android (Apache-2.0), see NOTICE
package tinydroid;

import android.graphics.SurfaceTexture;
import android.hardware.Camera;
import android.location.Location;
import android.os.SystemClock;
import android.util.Log;
import android.util.Size;
import android.view.Surface;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.util.*;

/** android.hardware.Camera: its native methods end up here, in static methods of the same name. A thread for each that is open takes the pictures. */
final class Shutter implements Runnable {
    private static final int ERROR = 1, SHUTTER = 2, FOCUS = 4, PREVIEW_FRAME = 0x10, RAW_IMAGE = 0x80, COMPRESSED_IMAGE = 0x100;
    private static final int UNKNOWN = 1, EVICTED = 2, DISABLED = 3;
    private static final Peers<Shutter> all = new Peers<>(Camera.class);
    private static Shutter of(Camera c) { return all.get(c, "Camera is being used after Camera.release() was called"); }
    /** How near one can go, in hundredths */
    private static final int NEAREST = 30, STEP = 10;

    private final Object me; // a weak reference that belongs to the Camera
    private final Eye eye;
    private final int id;
    private boolean open = true, preview, armed, own;
    /** What takePicture wants to be told about; 0: nobody has pressed it */
    private int press;
    private int turn, /* how often the preview has begun or ended: a picture from before is not for whoever listens now */ round;
    private Surface to; private boolean mine;
    private final ArrayDeque<byte[]> bowls = new ArrayDeque<>();
    private final LinkedHashMap<String, String> set = new LinkedHashMap<>();
    private Shutter(Object me, int id) {
        this.me = me; this.id = id;
        StringBuilder s = new StringBuilder(), z = new StringBuilder();
        for (Size x : Eye.SIZES) s.append(s.length() == 0 ? "" : ",").append(x);
        for (int i = 0; i <= NEAREST; i++) z.append(i == 0 ? "" : ",").append(100 + i * STEP);
        String[] l = {
            "preview-size", "640x480", "preview-size-values", s.toString(), "picture-size", "1920x1080", "picture-size-values", s.toString(), "video-size", "1280x720", "video-size-values", s.toString(), "preferred-preview-size-for-video", "1280x720",
            "preview-format", "yuv420sp", "preview-format-values", "yuv420sp,yuv420p", "picture-format", "jpeg", "picture-format-values", "jpeg", "video-frame-format", "yuv420sp",
            "preview-frame-rate", "30", "preview-frame-rate-values", "15,30", "preview-fps-range", "15000,30000", "preview-fps-range-values", "(15000,30000),(30000,30000)",
            "jpeg-quality", "90", "jpeg-thumbnail-width", "320", "jpeg-thumbnail-height", "240", "jpeg-thumbnail-quality", "80", "jpeg-thumbnail-size-values", "320x240,320x180,160x120,0x0", "rotation", "0",
            "focus-mode", "fixed", "focus-mode-values", "fixed", "focus-distances", "0.95,1.9,Infinity", "focal-length", "3.5", "horizontal-view-angle", "65", "vertical-view-angle", "39.4", "max-num-focus-areas", "0", "max-num-metering-areas", "0", "focus-areas", "(0,0,0,0,0)", "metering-areas", "(0,0,0,0,0)",
            "whitebalance", "auto", "whitebalance-values", "auto", "effect", "none", "effect-values", "none", "antibanding", "auto", "antibanding-values", "auto", "scene-mode", "auto", "scene-mode-values", "auto",
            "exposure-compensation", "0", "max-exposure-compensation", "0", "min-exposure-compensation", "0", "exposure-compensation-step", "0", "auto-exposure-lock", "false", "auto-exposure-lock-supported", "true", "auto-whitebalance-lock", "false", "auto-whitebalance-lock-supported", "true",
            "zoom", "0", "zoom-supported", "true", "smooth-zoom-supported", "false", "max-zoom", "" + NEAREST, "zoom-ratios", z.toString(), "recording-hint", "false", "video-snapshot-supported", "true", "video-stabilization", "false", "video-stabilization-supported", "false",
            "max-num-detected-faces-hw", "0", "max-num-detected-faces-sw", "0",
        };
        for (int i = 0; i < l.length; i += 2) set.put(l[i], l[i + 1]);
        eye = Eye.open(id, () -> { synchronized (this) { open = false; notifyAll(); } post(ERROR, EVICTED, null); });
    }
    private static Method post;
    private void post(int what, int arg, Object o) {
        try {
            synchronized (Shutter.class) { if (post == null) { post = Camera.class.getDeclaredMethod("postEventFromNative", Object.class, int.class, int.class, int.class, Object.class); post.setAccessible(true); } }
            post.invoke(null, me, what, arg, 0, o);
        } catch (InvocationTargetException e) { Log.w("Shutter", "camera " + id, e.getCause()); } catch (ReflectiveOperationException e) { throw new RuntimeException(e); }
    }

    static int getNumberOfCameras() { return Senses.there() ? 2 : 0; }
    static void _getCameraInfo(int id, Camera.CameraInfo i) { if (id < 0 || id >= getNumberOfCameras()) throw new RuntimeException("Fail to get camera info"); about(id, i); }
    static void about(int id, Camera.CameraInfo i) { i.facing = id == Eye.FRONT ? Camera.CameraInfo.CAMERA_FACING_FRONT : Camera.CameraInfo.CAMERA_FACING_BACK; i.orientation = Eye.sits(id); i.canDisableShutterSound = true; }
    static int native_setup(Camera c, Object weak, int id, int hal, String pkg) {
        if (id < 0 || id >= getNumberOfCameras()) return -19 /* ENODEV */;
        if (Eye.may() != 0) return -13 /* EACCES */;
        Shutter s = new Shutter(weak, id);
        all.put(c, s);
        new Thread(s, "Camera" + id).start();
        return 0;
    }
    static void native_release(Camera c) {
        Shutter s = all.remove(c);
        if (s == null) return;
        synchronized (s) { s.open = false; s.notifyAll(); }
        s.eye.close();
        s.surface(null, false);
    }
    // (somebody who records would use it from another process)
    static void unlock(Camera c) { of(c); }
    static void lock(Camera c) { of(c); }
    static void reconnect(Camera c) { of(c); }

    private void surface(Surface s, boolean ours) { Surface old; synchronized (this) { old = mine ? to : null; to = s; mine = ours; } if (old != null) old.release(); }
    static void setPreviewSurface(Camera c, Surface s) { of(c).surface(s, false); }
    static void setPreviewTexture(Camera c, SurfaceTexture t) { of(c).surface(t == null ? null : new Surface(t), true); }
    static void setPreviewCallbackSurface(Camera c, Surface s) { of(c); }
    static void startPreview(Camera c) { Shutter s = of(c); synchronized (s) { if (!s.open) throw new RuntimeException("startPreview failed"); if (!s.preview) s.round++; s.preview = true; s.notifyAll(); } }
    // ---- for a film: the same pictures once more, as the camera sees them; the file says how they are turned ----
    private Surface film; private int filmW, filmH, filmFps;
    static void show(Camera c, Surface to, int w, int h, int fps) { Shutter s = of(c); synchronized (s) { if (!s.open) throw new RuntimeException("start failed"); if (!s.preview) s.round++; s.preview = true; s.film = to; s.filmW = w; s.filmH = h; s.filmFps = fps; s.notifyAll(); } }
    static void leave(Camera c, Surface to) { Shutter s; try { s = of(c); } catch (RuntimeException e) { /* it is closed already */ return; } synchronized (s) { if (s.film == to) s.film = null; } }
    static void _stopPreview(Camera c) { Shutter s = of(c); synchronized (s) { s.preview = false; s.round++; s.bowls.clear(); } }
    static boolean previewEnabled(Camera c) { Shutter s = of(c); synchronized (s) { return s.preview; } }
    /** @param own the app brings the memory for them; otherwise it says after each one that it wants another */
    static void setHasPreviewCallback(Camera c, boolean on, boolean own) { Shutter s = of(c); synchronized (s) { s.armed = on; s.own = on && own; if (!s.own) s.bowls.clear(); } }
    static void _addCallbackBuffer(Camera c, byte[] b, int type) { Shutter s = of(c); if (type == PREVIEW_FRAME && b != null) synchronized (s) { s.bowls.add(b); } }
    /** It is always as sharp as it can be. */
    static void native_autoFocus(Camera c) { Shutter s = of(c); synchronized (s) { if (!s.preview) throw new RuntimeException("autoFocus failed"); } s.post(FOCUS, 1, null); }
    static void native_cancelAutoFocus(Camera c) { of(c); }
    static void enableFocusMoveCallback(Camera c, int on) { of(c); }
    static void native_takePicture(Camera c, int what) { Shutter s = of(c); synchronized (s) { if (!s.preview || s.press != 0) throw new RuntimeException("takePicture failed"); s.press = what | 1 << 30; s.notifyAll(); } }
    static void startSmoothZoom(Camera c, int v) { of(c); throw new IllegalArgumentException("start smooth zoom failed"); }
    static void stopSmoothZoom(Camera c) { of(c); }
    static void setDisplayOrientation(Camera c, int d) { if (d < 0 || d > 270 || d % 90 != 0) throw new RuntimeException("set display orientation failed"); Shutter s = of(c); synchronized (s) { s.turn = d; } }
    static boolean _enableShutterSound(Camera c, boolean on) { of(c); return true; }
    static void _startFaceDetection(Camera c, int type) { of(c); throw new IllegalArgumentException("invalid face detection type=" + type); }
    static void _stopFaceDetection(Camera c) { of(c); }
    static void setAudioRestriction(Camera c, int m) { of(c); }
    static int getAudioRestriction(Camera c) { of(c); return 0; }

    // ---- CamcorderProfile: what one records with such a camera ----
    private static final int[][] FILMS = { { 640, 480, 2500000 }, { 1920, 1080, 12000000 }, { 0 }, { 0 }, { 640, 480, 2500000 }, { 1280, 720, 6000000 }, { 1920, 1080, 12000000 } };
    static void native_init() { }
    static boolean native_has_camcorder_profile(int id, int q) { return Senses.there() && id >= 0 && id < 2 && q >= 0 && q < FILMS.length && FILMS[q][0] > 0; }
    static android.media.CamcorderProfile native_get_camcorder_profile(int id, int q) {
        if (!native_has_camcorder_profile(id, q)) throw new RuntimeException("Error retrieving camcorder profile params");
        try {
            Class<?>[] i = new Class<?>[12]; Arrays.fill(i, int.class);
            java.lang.reflect.Constructor<android.media.CamcorderProfile> c = android.media.CamcorderProfile.class.getDeclaredConstructor(i);
            c.setAccessible(true);
            // for so many seconds, quality, MP4, H.264, bits, pictures, size, AAC, bits, samples, channels
            return c.newInstance(60, q, 2, 2, FILMS[q][2], 30, FILMS[q][0], FILMS[q][1], 3, 96000, 48000, 1);
        } catch (ReflectiveOperationException e) { throw new RuntimeException(e); }
    }

    // ---- the parameters: key=value;key=value ----
    static String native_getParameters(Camera c) { Shutter s = of(c); StringBuilder b = new StringBuilder(); synchronized (s) { for (Map.Entry<String, String> e : s.set.entrySet()) b.append(b.length() == 0 ? "" : ";").append(e.getKey()).append('=').append(e.getValue()); } return b.toString(); }
    /** What may only have one of the values that stand in a list */
    private static final String[] LISTED = { "preview-size", "picture-size", "preview-format", "picture-format", "focus-mode", "whitebalance", "effect", "antibanding", "scene-mode", "flash-mode" };
    static void native_setParameters(Camera c, String t) {
        Shutter s = of(c);
        LinkedHashMap<String, String> n = new LinkedHashMap<>();
        for (String p : t.split(";")) { int k = p.indexOf('='); if (k > 0) n.put(p.substring(0, k), p.substring(k + 1)); }
        synchronized (s) {
            for (String k : LISTED) if (n.containsKey(k) && !n.get(k).equals(s.set.get(k)) && !Arrays.asList(s.set.getOrDefault(k + "-values", "").split(",")).contains(n.get(k))) throw bad(k, n);
            int q = num(n, "jpeg-quality", 90), z = num(n, "zoom", 0), r = num(n, "rotation", 0);
            if (q < 1 || q > 100) throw bad("jpeg-quality", n);
            if (z < 0 || z > NEAREST) throw bad("zoom", n);
            if (r % 90 != 0) throw bad("rotation", n);
            if (!n.getOrDefault("preview-fps-range", "").equals(s.set.get("preview-fps-range"))) { String[] f = n.getOrDefault("preview-fps-range", "").split(","); try { if (Integer.parseInt(f[0].trim()) < 0 || Integer.parseInt(f[0].trim()) > Integer.parseInt(f[1].trim())) throw bad("preview-fps-range", n); } catch (NumberFormatException | ArrayIndexOutOfBoundsException e) { throw bad("preview-fps-range", n); } }
            // what an app has taken out is not set any more; what we can do stays as it is
            s.set.keySet().removeIf(k -> k.startsWith("gps-") && !n.containsKey(k));
            for (Map.Entry<String, String> e : n.entrySet()) if (!e.getKey().endsWith("-values") && !e.getKey().endsWith("-supported") && !e.getKey().startsWith("max-")) s.set.put(e.getKey(), e.getValue());
        }
    }
    private static RuntimeException bad(String k, Map<String, String> n) { Log.e("Shutter", "not possible: " + k + "=" + n.get(k)); return new RuntimeException("setParameters failed"); }
    private static int num(Map<String, String> m, String k, int d) { try { return Integer.parseInt(m.getOrDefault(k, "" + d).trim()); } catch (NumberFormatException e) { return d; } }
    private Location where() {
        String a = set.get("gps-latitude"), o = set.get("gps-longitude");
        if (a == null || o == null) return null;
        Location l = new Location("camera");
        try { l.setLatitude(Double.parseDouble(a)); l.setLongitude(Double.parseDouble(o)); l.setAltitude(Double.parseDouble(set.getOrDefault("gps-altitude", "0"))); l.setTime(Long.parseLong(set.getOrDefault("gps-timestamp", "" + System.currentTimeMillis() / 1000)) * 1000); return l; } catch (NumberFormatException e) { return null; }
    }

    @Override public void run() {
        while (true) {
            Size s, big, thumb; int fps, q, r, near, d, press, now; Surface to, film; Size z; Location where; boolean apart;
            synchronized (this) {
                if (open && !preview) { try { wait(2000); } catch (InterruptedException e) { } if (open && !preview) { eye.rest(); continue; } }
                if (!open) return;
                s = Size.parseSize(set.get("preview-size")); big = Size.parseSize(set.get("picture-size")); thumb = new Size(num(set, "jpeg-thumbnail-width", 0), num(set, "jpeg-thumbnail-height", 0)); apart = "yuv420p".equals(set.get("preview-format"));
                String[] f = set.get("preview-fps-range").split(",");
                fps = Math.max(5, Math.min(30, num(Collections.singletonMap("f", f[f.length - 1]), "f", 30000) / 1000)); q = num(set, "jpeg-quality", 90); r = num(set, "rotation", 0); near = 100 + num(set, "zoom", 0) * STEP; where = where();
                press = this.press; d = turn; to = this.to; now = round; film = this.film; z = film == null ? s : new Size(Math.max(filmW, s.getWidth()), Math.max(filmH, s.getHeight())); if (film != null) fps = Math.max(fps, Math.min(30, filmFps));
            }
            Size w = press != 0 ? big : z;
            long f = eye.next(w.getWidth(), w.getHeight(), fps, 50);
            if (f == 0) {
                if (eye.why == null) continue;
                synchronized (this) { preview = false; this.press = 0; if (!open) return; }
                post(ERROR, eye.forbidden() ? DISABLED : UNKNOWN, null);
                continue;
            }
            float[] window = Eye.zoom(near / 100f);
            try {
                if (press != 0) {
                    // the preview stands still from now on, unless somebody films
                    synchronized (this) { if (film == null) { preview = false; round++; bowls.clear(); } this.press = 0; if (!open) return; }
                    if ((press & SHUTTER) != 0) post(SHUTTER, 0, null);
                    long p = Eye.fit(f, window, w.getWidth(), w.getHeight(), false);
                    byte[] b;
                    try { b = (press & COMPRESSED_IMAGE) != 0 ? Eye.jpeg(p, q, (r % 360 + 360) % 360, thumb, where) : null; } finally { Eye.free(p); }
                    // nobody gets the picture as it was before it became a file
                    if ((press & RAW_IMAGE) != 0) post(RAW_IMAGE, 0, null);
                    if (b != null) post(COMPRESSED_IMAGE, 0, b);
                    continue;
                }
                boolean front = id == Eye.FRONT;
                if (film != null && film.isValid()) { int fw, fh; synchronized (this) { fw = filmW; fh = filmH; } long p = Eye.fit(f, window, fw, fh, false); if (p != 0) try { Codec.show(p, film, eye.ns, 0); } finally { Eye.free(p); } }
                if (to != null && to.isValid() && Eye.about(to) != null) { long p = Eye.fit(f, window, s.getWidth(), s.getHeight(), front); if (p != 0) try { Codec.show(p, to, eye.ns, d); } finally { Eye.free(p); } }
                byte[] b = null;
                int n = s.getWidth() * s.getHeight() * 3 / 2;
                synchronized (this) {
                    if (round != now || !armed) continue;
                    if (own) { while (b == null && !bowls.isEmpty()) { b = bowls.poll(); if (b.length < n) { Log.e("Shutter", "Manually set buffer was too small! Expected " + n + " bytes, but got " + b.length + "!"); b = null; } } if (b == null) continue; }
                    else { armed = false; b = new byte[n]; }
                }
                long p = Eye.fit(f, window, s.getWidth(), s.getHeight(), false);
                try { if (Eye.bytes(p, b, apart)) synchronized (this) { if (round == now) post(PREVIEW_FRAME, 0, b); } } finally { Eye.free(p); }
            } catch (RuntimeException e) { Log.w("Shutter", "camera " + id, e); } finally { Eye.free(f); }
        }
    }
}
