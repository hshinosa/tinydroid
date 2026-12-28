package tinydroid;

import android.app.AppOpsManager;
import android.graphics.Bitmap;
import android.location.Location;
import android.os.Build;
import android.util.Size;
import android.view.Surface;
import java.io.ByteArrayOutputStream;
import java.nio.charset.StandardCharsets;
import java.text.SimpleDateFormat;
import java.util.*;

import static tinydroid.Sys.tr;

/**
 * The camera of the computer (Senses "eye") in the hands of whoever has it open: android.hardware.camera2 (Lens) or android.hardware.Camera (Shutter). The device has two, one at the back
 * and one in front, as apps expect, but there is only one picture at a time: whoever opens one last has it, and the one before is told that it is gone.
 */
final class Eye {
    static final int BACK = 0, FRONT = 1;
    /** What one can have, the largest first. All of them are parts of a picture of 1920x1080. */
    static final Size[] SIZES = { new Size(1920, 1080), new Size(1440, 1080), new Size(1280, 960), new Size(1280, 720), new Size(1024, 768), new Size(960, 540), new Size(800, 600), new Size(640, 480), new Size(640, 360), new Size(320, 240) };
    static final int WIDE = 1920, HIGH = 1080;

    /** What takes the pictures: {1: a window, 2: a texture, 3: somebody who empties it, 4: something else; its width, its height, its format (ImageFormat)}. Null: it is gone. */
    static native int[] about(Surface s);
    /** A part of a picture in another size, mirrored or not: a new handle. 0: there is no such part. */
    static native long fit(long f, int left, int top, int width, int height, int w, int h, boolean mirror);
    /** As ImageFormat.NV21 has it, or as YV12 (`apart`). False: it does not fit into `out`. */
    static native boolean bytes(long f, byte[] out, boolean apart);
    /** A photo for an ImageReader that wants JPEG */
    static native void photo(Surface s, byte[] jpeg, long ns);

    private static Eye now;
    static Eye now() { synchronized (Eye.class) { return now; } }
    final int id;
    /** Null: a page of ours, which asks nobody */
    private final String app;
    private final Runnable gone;
    private boolean asked, sees, shut;
    private int w, h, fps, turn;
    private long after, big;
    private final long[] number = new long[2];
    /** Why there are no pictures and will not be any: the browser said so */
    volatile String why;
    /** About the last picture: when it was taken, and by how many degrees one turns it clockwise to see it upright */
    long ns; int up;
    private Eye(int id, String app, Runnable gone) { this.id = id; this.app = app; this.gone = gone; }

    /** The thread in which our own page opens one, for which nobody has to have a permission. (The number of the system is not enough: at times its threads run code of apps.) */
    static volatile Thread page;
    private static boolean ours() { return Thread.currentThread() == page; }
    /** May whoever is asking use the camera? 0: yes, 1: it has no permission, 2: somebody has forbidden it (appops). Which package that is does not come from what it says: another one may live beside the app. */
    static int may() {
        if (ours()) return 0;
        String app = Pm.me();
        if (Pm.get().perm("android.permission.CAMERA", app) != 0) return 1;
        return Ops.get().checkOperation(AppOpsManager.OP_CAMERA, Ops.uid(app), app) == AppOpsManager.MODE_ALLOWED ? 0 : 2;
    }
    /** @param gone somebody else has opened one, and this one is of no use any more */
    static Eye open(int id, Runnable gone) {
        Eye e = new Eye(id, ours() ? null : Pm.me(), gone), old;
        synchronized (Eye.class) { old = now; now = e; }
        if (old != null) { old.close(); old.gone.run(); }
        if (e.app != null) Ops.get().startOperation(null, AppOpsManager.OP_CAMERA, Ops.uid(e.app), e.app, null, true, false, null, false);
        Lens.changed(id, false);
        return e;
    }
    void close() {
        synchronized (this) { if (shut) return; shut = true; }
        // (the next one wants it at once: what it says must not come before this)
        synchronized (Eye.class) { if (now == this) now = null; if (asked) Senses.ask("eye off"); asked = false; }
        if (app != null) Ops.get().finishOperation(null, AppOpsManager.OP_CAMERA, Ops.uid(app), app, null);
        Lens.changed(id, true);
    }
    /** Nobody needs pictures for now: the light of the camera goes out. */
    void rest() { synchronized (Eye.class) { if (asked && !shut) Senses.ask("eye off"); asked = false; } }

    /** By how many degrees one turns the pictures clockwise to see them upright, the way the device is held now. The camera at the back sits in the case at 90 degrees, the one in front at 270. */
    static int up(int id) { int q = Sys.display()[4] * 90; return id == BACK ? (450 - q) % 360 : (270 + q) % 360; }
    static int sits(int id) { return id == BACK ? 90 : 270; }

    /** The next picture, at least so large, for tinydroid.Codec; 0 if there is none in so many ms. Only the thread that works for this camera calls this. */
    long next(int w, int h, int fps, int ms) {
        int t = up(id);
        long clock = System.nanoTime(), end = clock + ms * 1000000L;
        boolean more = w > this.w || h > this.h;
        synchronized (Eye.class) {
            if (shut) return 0;
            // a photo is larger than the pictures before it and after it: the camera does not change back and forth for each of them
            if (!asked || t != turn || fps != this.fps || more || (w < this.w || h < this.h) && clock - big > 1500000000L) {
                if (asked && more) { w = Math.max(w, this.w); h = Math.max(h, this.h); }
                if (more) big = clock;
                this.w = w; this.h = h; this.fps = fps; turn = t; asked = true; sees = false; why = null;
                Senses.ask("eye " + id + " " + w + " " + h + " " + fps + " " + t);
            } else if (w == this.w && h == this.h) big = clock;
        }
        while (true) {
            String s = Senses.last("eye");
            if (s != null && s.startsWith("no")) {
                if (why == null) { why = s.length() > 3 ? s.substring(3) : ""; android.util.Log.w("Eye", "no camera: " + why); Store.toast(tr("The browser doesn't lend its camera to Tinydroid")); }
                return 0;
            }
            // what came before that belongs to another wish
            if (!sees && s != null) { long f = Senses.look(after, 0, number); if (f != 0) { after = number[0]; free(f); } sees = true; }
            long left = (end - System.nanoTime()) / 1000000;
            long f = Senses.look(after, (int) Math.max(0, Math.min(left, sees ? ms : 10)), number);
            if (f != 0) {
                after = number[0];
                int[] z = Codec.size(f);
                if (sees && z[4] == this.w && z[5] == this.h) { ns = number[1]; up = turn; return f; }
                free(f);
            }
            if (left <= 0 || shut) return 0;
        }
    }
    static void free(long f) { if (f != 0) Codec.free(f); }
    /** The browser has said that nobody may use it; otherwise there is none, or it is gone. */
    boolean forbidden() { String s = why; return s != null && (s.startsWith("NotAllowed") || s.startsWith("Security")); }

    /** The part of a picture that one of `w` x `h` shows, of what lies in this window (left, top, width, height) of the whole 1920x1080: {left, top, width, height}. Its middle stays, and the proportions are right. */
    static int[] part(long f, float l, float t, float cw, float ch, int w, int h) {
        int[] s = Codec.size(f);
        int pw = s[4], ph = s[5];
        // the picture is the middle of the whole, as large as fits
        double k = Math.min((double) WIDE / pw, (double) HIGH / ph), a = (double) w / h, x = l + cw / 2, y = t + ch / 2, u = cw, v = ch;
        if (u / v > a) u = v * a; else v = u / a;
        x = (x - (WIDE - pw * k) / 2) / k; y = (y - (HIGH - ph * k) / 2) / k; u /= k; v /= k;
        double q = Math.min(1, Math.min(pw / u, ph / v));
        int iw = Math.max(2, (int) Math.round(u * q) & ~1), ih = Math.max(2, (int) Math.round(v * q) & ~1);
        return new int[] { Math.max(0, Math.min(pw - iw, (int) Math.round(x - iw / 2.0))) & ~1, Math.max(0, Math.min(ph - ih, (int) Math.round(y - ih / 2.0))) & ~1, iw, ih };
    }
    static long fit(long f, float[] window, int w, int h, boolean mirror) { int[] p = part(f, window[0], window[1], window[2], window[3], w, h); return fit(f, p[0], p[1], p[2], p[3], w, h, mirror); }
    /** The middle of the whole, so many times as near */
    static float[] zoom(float n) { return new float[] { WIDE * (1 - 1 / n) / 2, HIGH * (1 - 1 / n) / 2, WIDE / n, HIGH / n }; }

    // ---- photos ----
    private static byte[] small(long f, int quality) { Bitmap b = Codec.picture(f); ByteArrayOutputStream o = new ByteArrayOutputStream(); b.compress(Bitmap.CompressFormat.JPEG, quality, o); b.recycle(); return o.toByteArray(); }
    /** A file for this picture. As on most phones the points lie as the camera sees them, and the file says how to turn them.
     *  @param thumb the size of a small one in it, or null */
    static byte[] jpeg(long f, int quality, int turn, Size thumb, Location where) {
        byte[] p = small(f, quality), t = null;
        int[] s = Codec.size(f);
        if (thumb != null && thumb.getWidth() > 1 && thumb.getHeight() > 1) { long k = fit(f, zoom(1), thumb.getWidth() & ~1, thumb.getHeight() & ~1, false); if (k != 0) { t = small(k, 80); free(k); } }
        byte[] x = exif(s[4], s[5], turn, t, where);
        if (x.length + 8 > 65535) x = exif(s[4], s[5], turn, null, where);
        byte[] o = new byte[p.length + x.length + 10];
        byte[] head = { (byte) 0xff, (byte) 0xd8, (byte) 0xff, (byte) 0xe1, (byte) (x.length + 8 >> 8), (byte) (x.length + 8), 'E', 'x', 'i', 'f', 0, 0 };
        System.arraycopy(head, 0, o, 0, 12); System.arraycopy(x, 0, o, 12, x.length); System.arraycopy(p, 2, o, 12 + x.length, p.length - 2);
        return o;
    }
    /** Tags with their types and values: 2 text, 3 short, 4 int, 5 fractions, 7 bytes */
    private static final class Tags {
        final TreeMap<Integer, Object[]> all = new TreeMap<>();
        Tags put(int tag, int type, int count, byte[] v) { all.put(tag, new Object[] { type, count, v }); return this; }
        Tags text(int tag, String s) { byte[] b = Arrays.copyOf(s.getBytes(StandardCharsets.US_ASCII), s.length() + 1); return put(tag, 2, b.length, b); }
        Tags word(int tag, int v) { return put(tag, 3, 1, new byte[] { (byte) (v >> 8), (byte) v, 0, 0 }); }
        Tags num(int tag, int v) { return put(tag, 4, 1, four(v)); }
        Tags parts(int tag, int... v) { byte[] b = new byte[v.length * 4]; for (int i = 0; i < v.length; i++) System.arraycopy(four(v[i]), 0, b, i * 4, 4); return put(tag, 5, v.length / 2, b); }
        int size() { int n = 6 + 12 * all.size(); for (Object[] e : all.values()) { int l = ((byte[]) e[2]).length; if (l > 4) n += l + 1 & ~1; } return n; }
        /** @param at where it is in the file, @param next where the next one is */
        void write(ByteArrayOutputStream o, int at, int next) {
            ByteArrayOutputStream rest = new ByteArrayOutputStream();
            int far = at + 6 + 12 * all.size();
            o.write(all.size() >> 8); o.write(all.size());
            for (Map.Entry<Integer, Object[]> e : all.entrySet()) {
                byte[] v = (byte[]) e.getValue()[2];
                o.write(e.getKey() >> 8); o.write(e.getKey()); o.write(0); o.write((Integer) e.getValue()[0]); o.write(four((Integer) e.getValue()[1]), 0, 4);
                if (v.length <= 4) o.write(Arrays.copyOf(v, 4), 0, 4); else { o.write(four(far + rest.size()), 0, 4); rest.write(v, 0, v.length); if ((v.length & 1) != 0) rest.write(0); }
            }
            o.write(four(next), 0, 4); byte[] r = rest.toByteArray(); o.write(r, 0, r.length);
        }
    }
    private static byte[] four(int v) { return new byte[] { (byte) (v >> 24), (byte) (v >> 16), (byte) (v >> 8), (byte) v }; }
    /** Degrees, minutes, seconds */
    private static int[] arc(double d) { d = Math.abs(d); int g = (int) d, m = (int) ((d - g) * 60); return new int[] { g, 1, m, 1, (int) Math.round(((d - g) * 60 - m) * 600000), 10000 }; }
    private static byte[] exif(int w, int h, int turn, byte[] thumb, Location g) {
        String date = new SimpleDateFormat("yyyy:MM:dd HH:mm:ss", Locale.US).format(new Date());
        Tags a = new Tags(), b = new Tags(), c = new Tags(), d = new Tags();
        a.num(0x100, w).num(0x101, h).text(0x10f, Build.MANUFACTURER).text(0x110, Build.MODEL).word(0x112, turn == 90 ? 6 : turn == 180 ? 3 : turn == 270 ? 8 : 1).parts(0x11a, 72, 1).parts(0x11b, 72, 1).word(0x128, 2).text(0x132, date).num(0x8769, 0);
        // (no flash, the brightness is chosen by itself)
        b.put(0x9000, 7, 4, "0220".getBytes()).text(0x9003, date).text(0x9004, date).put(0x9101, 7, 4, new byte[] { 1, 2, 3, 0 }).word(0x9209, 0x20).put(0xa000, 7, 4, "0100".getBytes()).word(0xa001, 1).num(0xa002, w).num(0xa003, h).word(0xa402, 0);
        if (g != null) {
            a.num(0x8825, 0);
            Calendar t = Calendar.getInstance(TimeZone.getTimeZone("UTC")); t.setTimeInMillis(g.getTime());
            c.put(0, 1, 4, new byte[] { 2, 3, 0, 0 }).text(1, g.getLatitude() < 0 ? "S" : "N").parts(2, arc(g.getLatitude())).text(3, g.getLongitude() < 0 ? "W" : "E").parts(4, arc(g.getLongitude()));
            c.put(5, 1, 1, new byte[] { (byte) (g.getAltitude() < 0 ? 1 : 0) }).parts(6, (int) Math.round(Math.abs(g.getAltitude()) * 1000), 1000).parts(7, t.get(Calendar.HOUR_OF_DAY), 1, t.get(Calendar.MINUTE), 1, t.get(Calendar.SECOND), 1).text(0x1d, String.format(Locale.US, "%tY:%<tm:%<td", t));
        }
        if (thumb != null) d.word(0x103, 6).parts(0x11a, 72, 1).parts(0x11b, 72, 1).word(0x128, 2).num(0x201, 0).num(0x202, thumb.length);
        int atB = 8 + a.size(), atC = atB + b.size(), atD = atC + (g == null ? 0 : c.size()), end = atD + d.size();
        a.num(0x8769, atB); if (g != null) a.num(0x8825, atC); if (thumb != null) d.num(0x201, end);
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        o.write(new byte[] { 'M', 'M', 0, 42, 0, 0, 0, 8 }, 0, 8);
        a.write(o, 8, thumb == null ? 0 : atD); b.write(o, atB, 0); if (g != null) c.write(o, atC, 0);
        if (thumb != null) { d.write(o, atD, 0); o.write(thumb, 0, thumb.length); }
        return o.toByteArray();
    }
}
