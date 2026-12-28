// Some texts follow Android (Apache-2.0), see NOTICE
package tinydroid;

import android.graphics.Bitmap;
import android.media.Image;
import android.media.MediaCodec;
import android.media.MediaCodecInfo;
import android.media.MediaCodecList;
import android.media.MediaCrypto;
import android.media.MediaFormat;
import android.os.IHwBinder;
import android.os.PersistableBundle;
import android.view.Surface;
import java.lang.ref.WeakReference;
import java.lang.reflect.Constructor;
import java.lang.reflect.Method;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.ArrayDeque;
import java.util.HashMap;
import java.util.Map;

/**
 * MediaCodec and MediaCodecList. Their native methods end up here, in static methods of
 * the same name: the decoders for pictures, for H.264, H.265, VP9 and AV1, are part of the runtime. Each
 * MediaCodec has a thread that feeds it, a few macroblocks at a time, and that hands
 * pictures to the surface when their time has come. Those for sound go from packet to packet.
 * What compresses is in Encoder: here it only has the numbers behind those of all decoders.
 */
public final class Codec implements Runnable {
    /** All decoders: the first ones are for pictures, the others for sound (Tune). */
    private static final int VP9 = 2, AV1 = 3, FILMS = 4;
    private static final String[] NAMES = { "OMX.tinydroid.avc.decoder", "OMX.tinydroid.hevc.decoder", "OMX.tinydroid.vp9.decoder", "OMX.tinydroid.av1.decoder", "OMX.tinydroid.aac.decoder", "OMX.tinydroid.mp3.decoder", "OMX.tinydroid.vorbis.decoder", "OMX.tinydroid.raw.decoder", "OMX.tinydroid.flac.decoder", "OMX.tinydroid.opus.decoder" }, MIMES = { MediaFormat.MIMETYPE_VIDEO_AVC, MediaFormat.MIMETYPE_VIDEO_HEVC, MediaFormat.MIMETYPE_VIDEO_VP9, MediaFormat.MIMETYPE_VIDEO_AV1, MediaFormat.MIMETYPE_AUDIO_AAC, MediaFormat.MIMETYPE_AUDIO_MPEG, MediaFormat.MIMETYPE_AUDIO_VORBIS, MediaFormat.MIMETYPE_AUDIO_RAW, MediaFormat.MIMETYPE_AUDIO_FLAC, MediaFormat.MIMETYPE_AUDIO_OPUS };
    /** Which decoder for pictures it is, -1 if there is none */
    static int film(String mime) { int i = find(MIMES, mime); return i < FILMS ? i : -1; }
    private static int find(String[] l, String s) { for (int i = 0; i < l.length; i++) if (l[i].equalsIgnoreCase(s)) return i; return -1; }
    /** Pictures ready for the app before it takes them; the decoder makes them when they are about to be shown. */
    private static final int AHEAD = 2;
    /** So many buffers can be with the app; while it has them all the decoder waits, as on a phone. An app with a callback gets everything at once, and one that
     *  only makes a clip ready keeps it. For pictures there are 32 places: one packet can bring sixteen of them. */
    private static final int MOST = 16, MOST_SOUND = 8;
    /** Is there room for what the next packet brings? */
    private boolean room() { int n = 0; for (Out o : held) if (o != null) n++; return kind >= FILMS ? ready.size() < 6 && n < MOST_SOUND : ready.size() < AHEAD && n < MOST; }
    private static final Peers<Codec> all = new Peers<>(MediaCodec.class);
    private static final boolean LOG = android.os.SystemProperties.getBoolean("debug.codec", false);
    private static void log(MediaCodec c, String s) { android.util.Log.d("Codec", System.identityHashCode(c) % 1000 + " " + Thread.currentThread().getName() + ": " + s); }

    // ---- the decoder: core/src/fw/codec.rs ----
    /** 0: H.264, 1: H.265, 2: VP9, 3: AV1 */
    static native long open(int kind);
    /** Were there parameter sets, and does it know everything that they ask for? 0: there were none, 1: yes, -1: no */
    static native int fits(long d);
    static native void close(long d);
    static native void push(long d, long at, int size, long time);
    /** Decode up to n macroblocks; true when every picture that will soon be seen is there. */
    static native boolean work(long d, int n);
    /** Is there anything to do for `work`? That changes when a picture is shown or given back. */
    static native boolean due(long d);
    static native void drain(long d);
    static native void flush(long d);
    static native long next(long d);
    static native long time(long f);
    /** What the file or the app says about the colours: KEY_COLOR_STANDARD, KEY_COLOR_TRANSFER, KEY_COLOR_RANGE (0: nothing), KEY_HDR_STATIC_INFO or null. Before the first packet */
    private static native void say(long d, int standard, int transfer, int range, byte[] info);
    static void say(long d, Map<String, Object> f) {
        Object i = f.get(MediaFormat.KEY_HDR_STATIC_INFO); byte[] b = null;
        if (i instanceof ByteBuffer) { b = new byte[((ByteBuffer) i).remaining()]; ((ByteBuffer) i).duplicate().get(b); }
        int[] v = new int[3]; for (int k = 0; k < 3; k++) { Object o = f.get(COLOURS[k]); if (o instanceof Number) v[k] = ((Number) o).intValue(); }
        say(d, v[0], v[1], v[2], b);
    }
    private static final String[] COLOURS = { MediaFormat.KEY_COLOR_STANDARD, MediaFormat.KEY_COLOR_TRANSFER, MediaFormat.KEY_COLOR_RANGE };
    /** The three of a picture: `own`: of the samples in the stream; or of what is shown, for which films with more brightness and colours than a normal screen has become normal ones */
    private static native int[] colours(long f, boolean own);
    /** The three of a film, from what its file says (primaries, transfer, matrix as H.273 numbers them, 2 for nothing; full range or -1) or else its parameter sets */
    private static native int[] colours(int kind, byte[] csd, int[] says);
    /** Puts what a file says about its colours into the format of the track. `on`: the screen on which it was made, x and y of red, green, blue and white, its brightest and
     *  darkest in candela per square metre, then the brightest of the film and of its brightest picture; or null */
    static void paint(Map<String, Object> f, int[] says, double[] on) {
        int kind = film((String) f.get(MediaFormat.KEY_MIME)); Object c = f.get("csd-0");
        int[] v = colours(kind, c instanceof ByteBuffer ? ((ByteBuffer) c).array() : null, says);
        for (int i = 0; i < 3; i++) if (v[i] != 0) f.put(COLOURS[i], v[i]);
        if (v[1] != MediaFormat.COLOR_TRANSFER_ST2084) return;
        if (on != null) {
            // as CTA-861.3 has it
            ByteBuffer b = ByteBuffer.allocate(25).order(ByteOrder.LITTLE_ENDIAN);
            b.put((byte) 0);
            for (int i = 0; i < 12; i++) b.putShort((short) Math.max(0, Math.min(65535, Math.round(i < 8 ? on[i] * 50000 : i == 9 ? on[i] * 10000 : on[i]))));
            b.clear();
            f.put(MediaFormat.KEY_HDR_STATIC_INFO, b);
        }
        Object p = f.get(MediaFormat.KEY_PROFILE);
        if (kind == VP9 && p instanceof Integer && (Integer) p >= 4) f.put(MediaFormat.KEY_PROFILE, (Integer) p << 10);
        if (kind == AV1 && p instanceof Integer && (Integer) p == 2) f.put(MediaFormat.KEY_PROFILE, MediaCodecInfo.CodecProfileLevel.AV1ProfileMain10HDR10);
    }
    /** {stride, rows, left, top, width, height} */
    static native int[] size(long f);
    /** ns: the time that belongs to it, for whoever takes it from the surface; turn: degrees clockwise until it stands upright */
    static native void show(long f, Surface s, long ns, int turn);
    /** It will be shown soon: `work` makes it now. */
    static native void want(long f);
    /** Which beat of the screen is the nearest to this time, and how long is it from one to the next? In ns */
    static native long beat(long ns);
    static native long every();
    /** Nothing more comes for this surface for now. */
    static native void rest(Surface s);
    static native int copy(long f, ByteBuffer out);
    static native Bitmap picture(long f);
    static native void free(long f);

    private static final class In { int i, off, size, flags; long time; }
    private static final class Out { long f, time, at, ns; int flags, i = -1, size; boolean format; ByteBuffer b; long[] pcm; }
    private final WeakReference<MediaCodec> me;
    private boolean calls; // the app is told by a callback; that one is not kept, it may hold the codec
    private Surface surface;
    private Map<String, Object> format = new HashMap<>(), out;
    /** The input buffers, `each` bytes one after the other. Native memory: it is only there where something was written, and the collector does not count it. */
    private long in;
    private int each;
    private static final sun.misc.Unsafe mem = sun.misc.Unsafe.getUnsafe();
    private final boolean[] mine = new boolean[4]; // input buffers the app holds
    private final ArrayDeque<Integer> spare = new ArrayDeque<>();
    private final ArrayDeque<In> todo = new ArrayDeque<>();
    private final ArrayDeque<Out> ready = new ArrayDeque<>(), shows = new ArrayDeque<>();
    private final Out[] held = new Out[32];
    private int[] dims;
    private long dec;
    private int run; // which start() the thread belongs to; 0: not running
    private int runs;
    private boolean told, rendered, decoding;
    /** Which one of NAMES; the decoder if it is for sound; memory for samples that nobody has at the moment: address, size */
    private final int kind;
    private long ear;
    private final ArrayDeque<long[]> bowls = new ArrayDeque<>();
    /** Not null: this one compresses, and all that there is to do does it. */
    private final Encoder enc;
    private Codec(MediaCodec c, int kind) { me = new WeakReference<>(c); this.kind = kind; enc = kind < NAMES.length ? null : new Encoder(this, kind - NAMES.length); }
    boolean calls() { return calls; }
    private static Codec of(MediaCodec c) { return all.get(c, "codec is released already"); }

    static void native_init() { }
    static void native_setup(MediaCodec c, String name, boolean type, boolean encoder) {
        int k = encoder || !type ? Encoder.find(name, type) : -1;
        k = k >= 0 ? k + NAMES.length : encoder ? -1 : find(type ? MIMES : NAMES, name);
        if (k < 0) throw new IllegalArgumentException("Failed to initialize " + name + ", error 0xfffffffe");
        android.util.Log.i("Codec", (k < NAMES.length ? "decoder" : "encoder") + " for " + name);
        all.put(c, new Codec(c, k));
    }
    static void native_finalize(MediaCodec c) { native_release(c); }
    static void native_release(MediaCodec c) { if (LOG) log(c, "release"); Codec x = all.remove(c); if (x == null) return; if (x.enc != null) x.enc.release(); else synchronized (x) { x.gone = true; x.end(true); } }
    /** Released, maybe in the middle of a flush on another thread: it does not start again. */
    private boolean gone;
    static void native_reset(MediaCodec c) { Codec x = of(c); if (x.enc != null) { x.enc.reset(); x.calls = false; return; } x.end(true); synchronized (x) { x.surface = null; x.calls = false; x.format = new HashMap<>(); } }
    static void native_setCallback(MediaCodec c, MediaCodec.Callback cb) { of(c).calls = cb != null; }
    static void native_enableOnFrameRenderedListener(MediaCodec c, boolean on) { of(c).rendered = on; }
    static void native_configure(MediaCodec c, String[] k, Object[] v, Surface s, MediaCrypto crypto, IHwBinder d, int flags) {
        Codec x = of(c);
        if ((flags & MediaCodec.CONFIGURE_FLAG_ENCODE) != 0 != (x.enc != null)) throw new IllegalArgumentException(x.enc == null ? "this codec cannot encode" : "this codec can only encode");
        if (x.enc != null) { Map<String, Object> f = new HashMap<>(); for (int i = 0; i < k.length; i++) f.put(k[i], v[i]); x.enc.configure(f, s); return; }
        x.end(true);
        x.format = new HashMap<>();
        for (int i = 0; i < k.length; i++) x.format.put(k[i], v[i]);
        x.surface = s;
        if (LOG) log(c, "configure " + x.format + " " + s);
    }
    static void native_setSurface(MediaCodec c, Surface s) { if (LOG) log(c, "surface " + s); Codec x = of(c); if (x.enc != null) throw new IllegalStateException("an encoder shows nothing"); synchronized (x) { x.surface = s; } }
    private static Encoder enc(MediaCodec c) { Codec x = of(c); if (x.enc == null) throw new IllegalStateException("this codec cannot encode"); return x.enc; }
    static void native_setInputSurface(MediaCodec c, Surface s) { enc(c).surface(s); }
    static Surface createInputSurface(MediaCodec c) { return enc(c).surface(); }
    static Object lasting() {
        try { Constructor<?> k = Class.forName("android.media.MediaCodec$PersistentSurface").getDeclaredConstructor(); k.setAccessible(true); Surface s = (Surface) k.newInstance(); Avc.persist(s); return s; }
        catch (ReflectiveOperationException e) { throw new RuntimeException(e); }
    }
    static void native_releasePersistentInputSurface(Surface s) { }
    private int num(String k, int d) { Object o = format.get(k); return o instanceof Number ? ((Number) o).intValue() : d; }
    static void native_start(MediaCodec c) { Codec x = of(c); if (x.enc != null) x.enc.start(); else x.start(); }
    static void setParameters(MediaCodec c, String[] k, Object[] v) { Codec x = of(c); if (x.enc == null) return; Map<String, Object> f = new HashMap<>(); for (int i = 0; i < k.length; i++) f.put(k[i], v[i]); x.enc.set(f); }
    static void signalEndOfInputStream(MediaCodec c) { Codec x = of(c); if (x.enc == null) throw new IllegalStateException("this codec cannot encode"); x.enc.over(); }
    private byte[] csd(int i) { Object o = format.get("csd-" + i); if (!(o instanceof ByteBuffer)) return null; byte[] b = new byte[((ByteBuffer) o).remaining()]; ((ByteBuffer) o).duplicate().get(b); return b; }
    /** Is it of a kind that the decoder for VP9 or AV1 knows? Of AV1 that is the main profile, of VP9 all but those with colours halved in one direction only. What a file says about VP9 is no part of the stream: number, length and value of each
     *  thing, and the fourth is how large the colours are. */
    static boolean known(Map<String, Object> f) {
        Object c = f.get("csd-0"); ByteBuffer b = c instanceof ByteBuffer ? ((ByteBuffer) c).slice() : null;
        if (b != null && MediaFormat.MIMETYPE_VIDEO_VP9.equals(f.get(MediaFormat.KEY_MIME)) && b.limit() > 2 && b.get(0) == 1 && b.get(1) == 1) for (int i = 0; i + 2 < b.limit(); i += 2 + (b.get(i + 1) & 255)) if (b.get(i) == 4) return b.get(i + 2) != 2;
        if (b != null && MediaFormat.MIMETYPE_VIDEO_AV1.equals(f.get(MediaFormat.KEY_MIME)) && b.limit() > 3 && b.get(0) == (byte) 0x81) return (b.get(1) & 0xe0) == 0;
        return true;
    }
    private synchronized void start() {
        if (gone) throw new IllegalStateException("codec is released already");
        if (kind >= FILMS) { if (ear == 0) ear = Tune.start(MIMES[kind], num(MediaFormat.KEY_SAMPLE_RATE, 44100), num(MediaFormat.KEY_CHANNEL_COUNT, 2), csd(0), csd(1)); if (ear == 0) throw new IllegalStateException("start failed"); }
        else if (dec == 0) {
            if (kind >= VP9 && !known(format)) throw new IllegalStateException("start failed: " + MIMES[kind] + " of a kind that this decoder does not know");
            dec = open(kind);
            say(dec, format);
            for (int i = 0; i < 3 && kind != VP9; i++) { Object o = format.get("csd-" + i); if (o instanceof ByteBuffer) { byte[] b = new byte[((ByteBuffer) o).remaining()]; ((ByteBuffer) o).duplicate().get(b); long p = mem.allocateMemory(b.length + 1); for (int k = 0; k < b.length; k++) mem.putByte(p + k, b[k]); push(dec, p, b.length, 0); mem.freeMemory(p); } }
            work(dec, 1);
            // colours in full size, for example: the app has to know now that it needs something else
            if (fits(dec) < 0) { close(dec); dec = 0; throw new IllegalStateException("start failed: " + MIMES[kind] + " of a kind that this decoder does not know"); }
        }
        if (in == 0) {
            int n = num(MediaFormat.KEY_MAX_INPUT_SIZE, 0);
            if (kind >= FILMS) n = Math.max(n, 32 << 10); else if (n <= 0) n = Math.max(256 << 10, num(MediaFormat.KEY_WIDTH, 1280) * num(MediaFormat.KEY_HEIGHT, 720) * 3 / 4);
            each = n + 63 & ~63;
            in = mem.allocateMemory((long) each * mine.length);
        }
        java.util.Arrays.fill(mine, false);
        spare.clear();
        for (int i = 0; i < mine.length; i++) free(i);
        run = ++runs;
        Thread t = new Thread(null, this, "codec", 256 << 10);
        t.setDaemon(true);
        t.start();
    }
    /** An input buffer is empty again. */
    private void free(int i) { if (calls) { mine[i] = true; post(1, i, null); } else spare.add(i); notifyAll(); }
    private static Method post;
    void post(int what, int i, Object o) {
        MediaCodec c = me.get();
        if (c == null) return;
        try {
            if (post == null) { post = MediaCodec.class.getDeclaredMethod("postEventFromNative", int.class, int.class, int.class, Object.class); post.setAccessible(true); }
            if (what > 0) post.invoke(c, 1, what, i, o); else post.invoke(c, -what, 0, 0, o);
        } catch (ReflectiveOperationException e) { throw new RuntimeException(e); }
    }
    static void native_stop(MediaCodec c) { Codec x = of(c); if (x.enc != null) x.enc.end(true); else x.end(true); }
    static void native_flush(MediaCodec c) { if (LOG) log(c, "flush"); Codec x = of(c); if (x.enc != null) { x.enc.flush(); return; } boolean on;
        synchronized (x) { on = x.run != 0; x.between = on && !x.calls; }
        try {
            x.end(false);
            // On a phone it takes a few milliseconds, and a thread that was just about to wait for output comes back at once. If it came
            // right after a flush that takes no time it would wait for ever: VLC gives it nothing to decode until it has come back.
            if (x.between) synchronized (x) { for (long left = 3_000_000, end = System.nanoTime() + left; x.taker != null && x.taker != Thread.currentThread() && left > 0; left = end - System.nanoTime()) try { x.wait(left / 1000000 + 1); } catch (InterruptedException e) { Thread.currentThread().interrupt(); break; } }
            if (on && !x.calls) x.start();
        } finally { synchronized (x) { x.between = false; } }
    }
    private boolean strange;
    /** In the middle of a flush: for another thread that asks for a buffer just now it runs all the time. */
    private boolean between;
    /** Who takes what comes out */
    private Thread taker;
    /** Stop the thread and forget all buffers. */
    private synchronized void end(boolean close) {
        run = 0;
        notifyAll();
        // the thread may be in the middle of its work with what is given back below: somebody who is cancelled waits for that, too
        boolean hit = false;
        while (decoding) try { wait(); } catch (InterruptedException e) { hit = true; }
        if (hit) Thread.currentThread().interrupt();
        for (Out o : ready) free(o); for (Out o : shows) free(o);
        for (int i = 0; i < held.length; i++) if (held[i] != null) { free(held[i]); held[i] = null; }
        ready.clear(); shows.clear(); todo.clear(); spare.clear();
        if (ear != 0) { if (close) { Tune.stop(ear); ear = 0; mem.freeMemory(in); in = 0; dims = null; out = null; for (long[] b : bowls) mem.freeMemory(b[0]); bowls.clear(); } else Tune.restart(ear); return; }
        if (dec == 0) return;
        if (close) { close(dec); dec = 0; mem.freeMemory(in); in = 0; told = false; dims = null; if (surface != null) rest(surface); } else flush(dec);
    }
    private void free(Out o) { if (o.f != 0) { free(o.f); o.f = 0; } else if (o.pcm != null) { bowls.add(o.pcm); o.pcm = null; } }
    /** Sound: one packet after the other, a few of them before the app takes them */
    private void hear(int id) {
        while (true) {
            In i;
            synchronized (this) {
                while (run == id && (todo.isEmpty() || !room())) try { wait(); } catch (InterruptedException e) { return; }
                if (run != id) return;
                i = todo.poll();
                decoding = true;
            }
            boolean last = (i.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0;
            // the setup may come as a packet as well
            int n = i.size > 0 && (i.flags & MediaCodec.BUFFER_FLAG_CODEC_CONFIG) == 0 ? Tune.packet(ear, in + (long) each * i.i + i.off, i.size) : 0;
            Out o = null;
            if (n > 0 || last) {
                o = new Out();
                o.time = i.time; o.size = n; o.flags = last ? MediaCodec.BUFFER_FLAG_END_OF_STREAM : 0;
                if (n > 0) { synchronized (this) { o.pcm = bowls.poll(); } if (o.pcm != null && o.pcm[1] < n) { mem.freeMemory(o.pcm[0]); o.pcm = null; } if (o.pcm == null) { int k = Math.max(n, 8192); o.pcm = new long[] { mem.allocateMemory(k), k }; } Tune.take(ear, o.pcm[0]); }
            }
            synchronized (this) {
                decoding = false;
                notifyAll();
                if (run != id) { if (o != null) free(o); return; }
                free(i.i);
                if (o != null) add(o);
            }
        }
    }

    @Override public void run() {
        int id;
        android.os.Process.setThreadPriority(-8);
        synchronized (this) { id = run; }
        if (kind >= FILMS) { if (id != 0) hear(id); return; }
        while (true) {
            In i;
            long d;
            synchronized (this) {
                while (true) {
                    if (run != id || id == 0) return;
                    long now = System.nanoTime(), wait = 0;
                    while (!shows.isEmpty() && shows.peek().at <= now + 1000000) show(shows.poll(), now);
                    if (!shows.isEmpty()) wait = Math.max(1, (shows.peek().at - now) / 1000000);
                    if (!todo.isEmpty() && room() || due(dec)) break;
                    try { wait(wait); } catch (InterruptedException e) { return; }
                }
                i = room() ? todo.poll() : null;
                d = dec;
                decoding = true;
            }
            if (i != null && i.size > 0 && (kind != VP9 || (i.flags & MediaCodec.BUFFER_FLAG_CODEC_CONFIG) == 0)) push(d, in + (long) each * i.i + i.off, i.size, i.time);
            boolean last = i != null && (i.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0;
            if (last) drain(d);
            while (!work(d, 300)) { if (!shows.isEmpty()) synchronized (this) { long now = System.nanoTime(); while (!shows.isEmpty() && shows.peek().at <= now + 1000000) show(shows.poll(), now); } Thread.yield(); }
            // nothing said so when it started
            if (kind >= VP9 && kind < FILMS && !strange && fits(d) < 0) { strange = true; android.util.Log.w("Codec", MIMES[kind] + " of a kind that this decoder does not know"); }
            synchronized (this) {
                decoding = false;
                notifyAll();
                if (run != id) return;
                if (i != null) free(i.i);
                for (long f; (f = next(d)) != 0; ) { Out o = new Out(); o.f = f; o.time = time(f); add(o); }
                if (last) { Out o = new Out(); o.time = i.time; o.flags = MediaCodec.BUFFER_FLAG_END_OF_STREAM; add(o); }
            }
        }
    }
    private void add(Out o) {
        if (o.pcm != null) {
            int[] s = { Tune.rate(ear), Tune.channels(ear) };
            if (dims == null || !java.util.Arrays.equals(s, dims)) {
                dims = s;
                Map<String, Object> m = new HashMap<>();
                m.put(MediaFormat.KEY_MIME, MediaFormat.MIMETYPE_AUDIO_RAW); m.put(MediaFormat.KEY_SAMPLE_RATE, s[0]); m.put(MediaFormat.KEY_CHANNEL_COUNT, s[1]); m.put(MediaFormat.KEY_PCM_ENCODING, 2);
                out = m;
                if (calls) post(4, 0, m); else { Out n = new Out(); n.format = true; ready.add(n); }
            }
        }
        if (o.f != 0) {
            int[] s = size(o.f), c = colours(o.f, surface == null);
            s = new int[] { s[0], s[1], s[2], s[3], s[4], s[5], c[0], c[1], c[2] };
            if (dims == null || !java.util.Arrays.equals(s, dims)) {
                dims = s;
                Map<String, Object> m = new HashMap<>();
                m.put(MediaFormat.KEY_MIME, MediaFormat.MIMETYPE_VIDEO_RAW);
                m.put(MediaFormat.KEY_WIDTH, s[4]); m.put(MediaFormat.KEY_HEIGHT, s[5]);
                m.put(MediaFormat.KEY_STRIDE, even(s[4])); m.put(MediaFormat.KEY_SLICE_HEIGHT, even(s[5]));
                m.put("crop-left", 0); m.put("crop-top", 0); m.put("crop-right", s[4] - 1); m.put("crop-bottom", s[5] - 1);
                m.put(MediaFormat.KEY_COLOR_FORMAT, surface != null ? MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface : MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Planar);
                for (int i = 0; i < 3; i++) m.put(COLOURS[i], c[i]);
                if (surface == null && c[1] == MediaFormat.COLOR_TRANSFER_ST2084 && format.get(MediaFormat.KEY_HDR_STATIC_INFO) != null) m.put(MediaFormat.KEY_HDR_STATIC_INFO, format.get(MediaFormat.KEY_HDR_STATIC_INFO));
                out = m;
                if (calls) post(4, 0, m); else { Out n = new Out(); n.format = true; ready.add(n); }
            }
        }
        if (calls) { MediaCodec.BufferInfo b = new MediaCodec.BufferInfo(); int i = hold(o, b); post(2, i, b); } else ready.add(o);
        notifyAll();
    }
    /** How much a picture takes. It need not be as large as the newest one. */
    private static int bytes(Out o) { int[] s = size(o.f); return even(s[4]) * even(s[5]) * 3 / 2; }
    /** Pictures of VP9 and AV1 may have an odd size; the colours are for two samples each */
    private static int even(int n) { return n + 1 & ~1; }
    private int hold(Out o, MediaCodec.BufferInfo b) {
        int i = 0;
        while (i < held.length - 1 && held[i] != null) i++;
        if (held[i] != null) free(held[i]);
        held[i] = o; o.i = i;
        b.set(0, kind >= FILMS ? o.size : o.f == 0 ? 0 : surface != null ? 8 : bytes(o), o.time, o.flags);
        return i;
    }
    private void show(Out o, long now) {
        if (surface != null && surface.isValid()) show(o.f, surface, o.ns, num(MediaFormat.KEY_ROTATION, 0));
        if (rendered) { Map<String, Object> m = new HashMap<>(); m.put("0-media-time-us", o.time); m.put("0-system-nano", now); post(-3, 0, m); }
        free(o);
    }

    // ---- buffers ----
    private boolean pause(long us, long end) {
        if (us == 0 || run == 0) return false;
        long left = us < 0 ? 0 : (end - System.nanoTime() + 999999) / 1000000;
        if (us > 0 && left <= 0) return false;
        try { wait(left); } catch (InterruptedException e) { Thread.currentThread().interrupt(); return false; }
        return true;
    }
    /** Who is called has nothing to ask for. */
    private void asked() { if (calls) throw new IllegalStateException("this codec has a callback"); }
    static int native_dequeueInputBuffer(MediaCodec c, long us) {
        Codec x = of(c); x.asked(); if (x.enc != null) return x.enc.input(us);
        long end = System.nanoTime() + us * 1000;
        synchronized (x) {
            if (x.run == 0 && !x.between) throw new IllegalStateException("not running");
            // who waits when it is flushed has waited long enough: players with a thread that waits without an end count on that
            for (int id = x.run; x.spare.isEmpty(); ) if (x.run != id || !x.pause(us, end)) return MediaCodec.INFO_TRY_AGAIN_LATER;
            int i = x.spare.poll();
            x.mine[i] = true;
            return i;
        }
    }
    static void native_queueInputBuffer(MediaCodec c, int i, int off, int size, long time, int flags) {
        Codec x = of(c); if (x.enc != null) { x.enc.queue(i, off, size, time, flags); return; }
        synchronized (x) {
            if (x.run == 0 || i < 0 || i >= x.mine.length || !x.mine[i]) throw new IllegalStateException("input buffer " + i + " is not yours");
            if (off < 0 || size < 0 || off + size > x.each) throw new IllegalArgumentException("outside of the buffer");
            x.mine[i] = false;
            In n = new In(); n.i = i; n.off = off; n.size = size; n.time = time; n.flags = flags;
            x.todo.add(n);
            if (LOG) log(c, "in " + i + ": " + size + " bytes at " + time + " flags " + flags);
            x.notifyAll();
        }
    }
    static int native_dequeueOutputBuffer(MediaCodec c, MediaCodec.BufferInfo b, long us) {
        Codec x = of(c); x.asked(); if (x.enc != null) { int i = x.enc.output(b, us); if (i >= 0) x.old(c, i); return i; }
        long end = System.nanoTime() + us * 1000;
        synchronized (x) {
            if (x.run == 0 && !x.between) throw new IllegalStateException("not running");
            // who waits when it is flushed has waited long enough: players with a thread that waits without an end count on that
            x.taker = Thread.currentThread();
            for (int id = x.run; x.ready.isEmpty(); ) if (x.run != id || !x.pause(us, end)) return MediaCodec.INFO_TRY_AGAIN_LATER;
            Out o = x.ready.poll();
            x.notifyAll();
            int i = o.format ? MediaCodec.INFO_OUTPUT_FORMAT_CHANGED : x.hold(o, b);
            if (i >= 0) x.old(c, i);
            if (LOG) log(c, o.format ? "format " + x.out : "out " + i + ": at " + o.time + " flags " + o.flags);
            return i;
        }
    }
    static void releaseOutputBuffer(MediaCodec c, int i, boolean render, boolean timed, long ns) {
        if (LOG) log(c, "done with " + i + (render ? ", show" + (timed ? " in " + (ns - System.nanoTime()) / 1000000 + " ms" : "") : ""));
        Codec x = of(c); if (x.enc != null) { x.enc.done(i); return; }
        synchronized (x) {
            Out o = i < 0 || i >= x.held.length ? null : x.held[i];
            if (o == null) { if (x.run == 0) return; throw new IllegalStateException("output buffer " + i + " is not yours"); }
            x.held[i] = null;
            long now = System.nanoTime();
            o.ns = timed ? ns : o.time * 1000;
            if (!render || o.f == 0) x.free(o);
            else if (timed && ns > now + 2000000 && ns < now + 1000000000L) { o.at = ns; x.shows.add(o); want(o.f); }
            else { while (!x.shows.isEmpty()) x.show(x.shows.poll(), now); x.show(o, now); }
            x.notifyAll();
        }
    }
    private static Constructor<?> direct;
    /** A buffer on this memory; MediaCodec closes those it hands out one by one. */
    static ByteBuffer view(long at, int size) {
        try {
            if (direct == null) { direct = Class.forName("java.nio.DirectByteBuffer").getDeclaredConstructor(long.class, int.class); direct.setAccessible(true); }
            return ((ByteBuffer) direct.newInstance(at, size)).order(ByteOrder.nativeOrder());
        } catch (ReflectiveOperationException e) { throw new RuntimeException(e); }
    }
    /** The same for several pieces: address and size of each (hard.rs) */
    static ByteBuffer[] views(long[] at) { ByteBuffer[] r = new ByteBuffer[at.length / 2]; for (int i = 0; i < r.length; i++) r[i] = view(at[2 * i], (int) at[2 * i + 1]); return r; }
    static ByteBuffer getBuffer(MediaCodec c, boolean input, int i) {
        Codec x = of(c); if (x.enc != null) return x.enc.buffer(input, i);
        synchronized (x) {
            if (input) { if (x.in == 0 || i < 0 || i >= x.mine.length) return null; return view(x.in + (long) x.each * i, x.each); }
            Out o = i < 0 || i >= x.held.length ? null : x.held[i];
            if (x.kind >= FILMS) return o == null ? null : view(o.pcm == null ? x.in : o.pcm[0], o.size);
            if (o == null || x.surface != null || o.f == 0) return null;
            if (o.b == null) { o.b = ByteBuffer.allocateDirect(bytes(o)).order(ByteOrder.nativeOrder()); copy(o.f, o.b); }
            // one of its own for whoever asks: MediaCodec closes the last one when the app asks for the same picture again, as an Image for example
            return view(((sun.nio.ch.DirectBuffer) o.b).address(), o.b.capacity());
        }
    }
    /** Apps that still use getOutputBuffers() look into the array that they got once: that is where a buffer has to be, too. */
    private void old(MediaCodec c, int i) {
        ByteBuffer[] l = (ByteBuffer[]) mem.getObject(c, CACHED);
        if (l == null || i >= l.length) return;
        l[i] = getBuffer(c, false, i);
    }
    private static final long CACHED;
    static { try { CACHED = mem.objectFieldOffset(MediaCodec.class.getDeclaredField("mCachedOutputBuffers")); } catch (NoSuchFieldException e) { throw new RuntimeException(e); } }
    static ByteBuffer[] getBuffers(MediaCodec c, boolean input) {
        Codec x = of(c); if (x.enc != null) return x.enc.buffers(input);
        synchronized (x) {
            ByteBuffer[] r = new ByteBuffer[input ? x.mine.length : x.held.length];
            if (input) for (int i = 0; i < r.length; i++) r[i] = getBuffer(c, true, i);
            return r;
        }
    }
    private static Constructor<?> image;
    /** Three planes in a buffer. Brightness is in front, `line` bytes from line to line; `uv`: where U begins, from sample to sample, from line to line, and the same of V */
    static Image image(ByteBuffer b, boolean only, long us, int w, int h, int line, int[] uv) {
        ByteBuffer f = ByteBuffer.allocate(104).order(ByteOrder.nativeOrder());
        // what MediaImage2 says: YUV, planes, size, bits; then for each plane where it begins, its steps, and how much coarser it is
        for (int v : new int[] { 1, 3, w, h, 8, 8, 0, 1, line, 1, 1, uv[0], uv[1], uv[2], 2, 2, uv[3], uv[4], uv[5], 2, 2 }) f.putInt(v);
        f.clear();
        try {
            if (image == null) { image = Class.forName("android.media.MediaCodec$MediaImage").getDeclaredConstructor(ByteBuffer.class, ByteBuffer.class, boolean.class, long.class, int.class, int.class, android.graphics.Rect.class); image.setAccessible(true); }
            return (Image) image.newInstance(b, f, only, us, 0, 0, null);
        } catch (ReflectiveOperationException e) { throw new RuntimeException(e); }
    }
    /** A decoded picture without a surface: three planes, one after the other */
    static Image getImage(MediaCodec c, boolean input, int i) {
        Codec x = of(c); if (x.enc != null) return input ? x.enc.image(i) : null;
        synchronized (x) {
            ByteBuffer b = input || x.kind >= FILMS ? null : getBuffer(c, false, i);
            if (b == null) return null;
            int[] s = size(x.held[i].f); int w = s[4], h = s[5], line = even(w), n = line * even(h);
            return image(b, true, x.held[i].time, w, h, line, new int[] { n, 1, line / 2, n + n / 4, 1, line / 2 });
        }
    }
    static Map<String, Object> getFormatNative(MediaCodec c, boolean input) {
        Codec x = of(c); if (x.enc != null) return x.enc.format(input);
        if (!input && x.out != null) return new HashMap<>(x.out);
        Map<String, Object> m = new HashMap<>(x.format);
        if (!input) m.put(MediaFormat.KEY_MIME, x.kind >= FILMS ? MediaFormat.MIMETYPE_AUDIO_RAW : MediaFormat.MIMETYPE_VIDEO_RAW);
        return m;
    }
    static Map<String, Object> getOutputFormatNative(MediaCodec c, int i) { return getFormatNative(c, false); }
    static PersistableBundle native_getMetrics(MediaCodec c) { return new PersistableBundle(); }
    static String getCanonicalName(MediaCodec c) { return getCodecName(of(c).kind); }
    static MediaCodecInfo getOwnCodecInfo(MediaCodec c) { return MediaCodecList.getCodecInfoAt(of(c).kind); }

    // ---- MediaCodecList ----
    static int native_getCodecCount() { return NAMES.length + Encoder.ALL.length; }
    static String getCodecName(int i) { return i < NAMES.length ? NAMES[i] : Encoder.ALL[i - NAMES.length].name; }
    static String getCanonicalName(int i) { return getCodecName(i); }
    static int getAttributes(int i) { return i >= NAMES.length ? 1 | (Encoder.ALL[i - NAMES.length].mime.startsWith("video/") ? 2 | 8 : 4) : i >= FILMS ? 4 : 2 | 8; /* from the vendor, as quick as hardware; those for sound are only software */ }
    static String[] getSupportedTypes(int i) { return new String[] { i < NAMES.length ? MIMES[i] : Encoder.ALL[i - NAMES.length].mime }; }
    static int findCodecByName(String n) { int e = Encoder.find(n, false); return e >= 0 ? NAMES.length + e : find(NAMES, n); }
    static Map<String, Object> native_getGlobalSettings() { return new HashMap<>(); }
    static MediaCodecInfo.CodecCapabilities getCodecCapabilities(int i, String type) throws ReflectiveOperationException {
        android.util.Log.d("Codec", "asked for " + type);
        if (i >= NAMES.length) return Encoder.ALL[i - NAMES.length].caps();
        if (i >= FILMS) {
            MediaCodecInfo.CodecProfileLevel[] l = new MediaCodecInfo.CodecProfileLevel[i == FILMS ? 3 : 0];
            for (int k = 0; k < l.length; k++) { l[k] = new MediaCodecInfo.CodecProfileLevel(); l[k].profile = new int[] { 2, 5, 29 }[k]; }
            Map<String, Object> f = new HashMap<>(), c = new HashMap<>();
            f.put(MediaFormat.KEY_MIME, MIMES[i]);
            c.put(MediaFormat.KEY_MIME, MIMES[i]); c.put("max-channel-count", "8"); c.put("sample-rate-ranges", "7350,8000,11025,12000,16000,22050,24000,32000,44100,48000,64000,88200,96000"); c.put("bitrate-range", "1-21000000"); c.put("max-concurrent-instances", "32");
            return caps(l, new int[0], false, f, c);
        }
        int[] p = i == AV1 ? new int[] { MediaCodecInfo.CodecProfileLevel.AV1ProfileMain8, MediaCodecInfo.CodecProfileLevel.AV1ProfileMain10, MediaCodecInfo.CodecProfileLevel.AV1ProfileMain10HDR10, MediaCodecInfo.CodecProfileLevel.AV1ProfileMain10HDR10Plus } : i == VP9 ? new int[] { MediaCodecInfo.CodecProfileLevel.VP9Profile0, MediaCodecInfo.CodecProfileLevel.VP9Profile1, MediaCodecInfo.CodecProfileLevel.VP9Profile2, MediaCodecInfo.CodecProfileLevel.VP9Profile3, MediaCodecInfo.CodecProfileLevel.VP9Profile2HDR, MediaCodecInfo.CodecProfileLevel.VP9Profile3HDR } : i == 1 ? new int[] { MediaCodecInfo.CodecProfileLevel.HEVCProfileMain, MediaCodecInfo.CodecProfileLevel.HEVCProfileMain10, MediaCodecInfo.CodecProfileLevel.HEVCProfileMain10HDR10, MediaCodecInfo.CodecProfileLevel.HEVCProfileMain10HDR10Plus } : new int[] { MediaCodecInfo.CodecProfileLevel.AVCProfileBaseline, MediaCodecInfo.CodecProfileLevel.AVCProfileMain, MediaCodecInfo.CodecProfileLevel.AVCProfileHigh, 0x10000, 0x80000 };
        MediaCodecInfo.CodecProfileLevel[] l = new MediaCodecInfo.CodecProfileLevel[p.length];
        for (int k = 0; k < p.length; k++) { l[k] = new MediaCodecInfo.CodecProfileLevel(); l[k].profile = p[k]; l[k].level = i == AV1 ? MediaCodecInfo.CodecProfileLevel.AV1Level41 : i == VP9 ? MediaCodecInfo.CodecProfileLevel.VP9Level41 : i == 1 ? MediaCodecInfo.CodecProfileLevel.HEVCMainTierLevel41 : MediaCodecInfo.CodecProfileLevel.AVCLevel41; }
        int[] colors = { MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface, MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible, MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Planar };
        Map<String, Object> f = new HashMap<>(), c = new HashMap<>();
        f.put(MediaFormat.KEY_MIME, MIMES[i]);
        c.put(MediaFormat.KEY_MIME, MIMES[i]);
        c.put("size-range", "16x16-1920x1920"); c.put("alignment", "2x2"); c.put("block-size", "16x16"); c.put("blocks-per-second-range", "1-489600"); c.put("block-count-range", "1-8192"); c.put("frame-rate-range", "1-120"); c.put("bitrate-range", "1-40000000");
        c.put("max-concurrent-instances", "8"); c.put("feature-adaptive-playback", 0);
        return caps(l, colors, false, f, c);
    }
    static MediaCodecInfo.CodecCapabilities caps(MediaCodecInfo.CodecProfileLevel[] l, int[] colors, boolean encoder, Map<String, Object> f, Map<String, Object> c) throws ReflectiveOperationException {
        Constructor<MediaCodecInfo.CodecCapabilities> k = MediaCodecInfo.CodecCapabilities.class.getDeclaredConstructor(MediaCodecInfo.CodecProfileLevel[].class, int[].class, boolean.class, Map.class, Map.class);
        k.setAccessible(true);
        return k.newInstance(l, colors, encoder, f, c);
    }
}
