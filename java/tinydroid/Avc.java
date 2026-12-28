package tinydroid;

import android.media.Image;
import android.media.MediaCodec;
import android.media.MediaCodecInfo;
import android.media.MediaCodecInfo.CodecCapabilities;
import android.media.MediaCodecInfo.CodecProfileLevel;
import android.media.MediaFormat;
import android.view.Surface;
import java.util.HashMap;
import java.util.Map;

/**
 * H.264 for Encoder, Constrained Baseline: core/src/h264/encode.rs does the work, and core/src/fw/film.rs brings the pictures there. They come in buffers, or from a surface
 * (`window` of the encoder): what an app draws there, what a camera or a decoder shows in it.
 */
final class Avc extends Encoder.Kind {
    private static final int PLANAR = CodecCapabilities.COLOR_FormatYUV420Planar, TURNS = CodecCapabilities.COLOR_FormatYUV420SemiPlanar, ANY = CodecCapabilities.COLOR_FormatYUV420Flexible, SURFACE = CodecCapabilities.COLOR_FormatSurface;
    private static final String OFTEN = "max-fps-to-encoder", SETS = "prepend-sps-pps-to-idr-frames";
    /** More than this nobody gets from it: level 4 */
    private static final int LONG = 1920, BLOCKS = 8192, RATE = 20000000;
    Avc() { super("OMX.tinydroid.avc.encoder", MediaFormat.MIMETYPE_VIDEO_AVC); }

    /** fps: in 1000 seconds; gap: pictures from one that starts the stream anew to the next, 0 if there is only the first one; full, bt709: -1 if nobody has said it; look: then the first picture says it; sets: csd in front of each such picture */
    static native long open(int w, int h, int rate, int fps, int gap, boolean steady, int full, int bt709, boolean look, boolean sets);
    static native void close(long f);
    static native boolean fill(long f, long at, int size, boolean turns, int line, int high);
    static native void begin(long f, long us, boolean key);
    /** Some macroblocks. True if there are no more. */
    static native boolean work(long f, int n);
    /** How many bytes it became; `take` puts them there and says whether the stream starts anew with them. */
    static native int finish(long f);
    static native boolean take(long f, long at);
    static native byte[] sets(long f, int i);
    static native int[] colours(long f);
    static native void rate(long f, int bits);

    static native long window(int w, int h);
    /** A Surface for the app */
    static native Surface surface(long win);
    static native void persist(Surface s);
    /** The window of such a Surface, 0 if it is another one */
    static native long adopt(Surface s, int w, int h);
    static native void leave(long win, boolean gone);
    static native void stir(long win);
    static native long pull(long win, long f, int ms);

    private static int color(Map<String, Object> f) { int c = Encoder.num(f, MediaFormat.KEY_COLOR_FORMAT, 0); return c == ANY ? TURNS : c; }
    private static int line(Map<String, Object> f) { int w = Encoder.num(f, MediaFormat.KEY_WIDTH, 0), s = Encoder.num(f, MediaFormat.KEY_STRIDE, 0); return s >= w ? s : w; }
    private static int high(Map<String, Object> f) { int h = Encoder.num(f, MediaFormat.KEY_HEIGHT, 0), s = Encoder.num(f, MediaFormat.KEY_SLICE_HEIGHT, 0); return s >= h ? s : h; }
    /** A number that may have a point: such ones as 29.97 */
    private static float real(Map<String, Object> f, String k, float d) { Object o = f.get(k); return o instanceof Number ? ((Number) o).floatValue() : d; }
    void check(Map<String, Object> f) {
        int w = Encoder.num(f, MediaFormat.KEY_WIDTH, 0), h = Encoder.num(f, MediaFormat.KEY_HEIGHT, 0), c = color(f);
        if (w < 16 || h < 16 || Math.max(w, h) > LONG || (w + 15) / 16 * ((h + 15) / 16) > BLOCKS || (w & 1) != 0 || (h & 1) != 0) throw new IllegalArgumentException("no video of " + w + " x " + h + ": both sides have to be even, and at most 1920 x 1088");
        if (c != PLANAR && c != TURNS && c != SURFACE) throw new IllegalArgumentException(c == 0 ? "no color-format" : "color-format " + c + " is not known to this encoder");
        if (Encoder.num(f, MediaFormat.KEY_BIT_RATE, 0) <= 0) throw new IllegalArgumentException("no bitrate");
        if (c != SURFACE && real(f, MediaFormat.KEY_FRAME_RATE, 0) <= 0) throw new IllegalArgumentException("no frame-rate");
        if (!f.containsKey(MediaFormat.KEY_I_FRAME_INTERVAL)) throw new IllegalArgumentException("no i-frame-interval");
    }
    int room(Map<String, Object> f) { return Math.max(line(f) * high(f) * 3 / 2, Encoder.num(f, MediaFormat.KEY_MAX_INPUT_SIZE, 0)); }
    void input(Map<String, Object> f) { f.put(MediaFormat.KEY_COLOR_FORMAT, color(f)); f.put(MediaFormat.KEY_STRIDE, line(f)); f.put(MediaFormat.KEY_SLICE_HEIGHT, high(f)); }
    Encoder.Work start(Encoder e) { return new Run(e); }

    private static final class Run implements Encoder.Work {
        private static final sun.misc.Unsafe mem = sun.misc.Unsafe.getUnsafe();
        private final long f; private final Map<String, Object> as; private final boolean turns, drawn; private final int line, high;
        private boolean told;
        /** For the next picture: the bit rate if it is another one, and whether it starts the stream anew. None is taken at the moment. */
        private volatile int rate; private volatile boolean key, off;
        /** From a surface: the time of the last picture, and when it came, in us; so long until it is written once more if no other one comes; and at least so long from one to the next */
        private long last = Long.MIN_VALUE, came; private final long again, least;
        Run(Encoder to) {
            as = to.format; drawn = color(as) == SURFACE; turns = color(as) == TURNS; line = line(as); high = high(as);
            float fps = Math.max(1, Math.min(240, real(as, MediaFormat.KEY_FRAME_RATE, 30))), gap = real(as, MediaFormat.KEY_I_FRAME_INTERVAL, 1);
            Object r = as.get(MediaFormat.KEY_REPEAT_PREVIOUS_FRAME_AFTER); again = drawn && r instanceof Number ? Math.max(0, ((Number) r).longValue()) : 0;
            float most = drawn ? real(as, OFTEN, 0) : 0; least = most > 0 ? (long) (900000 / most) : 0;
            int range = to.num(MediaFormat.KEY_COLOR_RANGE, 0), standard = to.num(MediaFormat.KEY_COLOR_STANDARD, 0);
            f = open(to.num(MediaFormat.KEY_WIDTH, 0), to.num(MediaFormat.KEY_HEIGHT, 0), to.num(MediaFormat.KEY_BIT_RATE, 0), (int) (fps * 1000), gap < 0 ? 0 : Math.max(1, Math.round(Math.min(gap, 100000) * fps)),
                to.num(MediaFormat.KEY_BITRATE_MODE, MediaCodecInfo.EncoderCapabilities.BITRATE_MODE_VBR) == MediaCodecInfo.EncoderCapabilities.BITRATE_MODE_CBR, range == 0 ? -1 : range == MediaFormat.COLOR_RANGE_FULL ? 1 : 0,
                standard == 0 ? -1 : standard == MediaFormat.COLOR_STANDARD_BT709 ? 1 : 0, drawn, to.num(SETS, 0) != 0);
            if (f == 0) throw new IllegalStateException("start failed");
        }
        public void eat(Encoder to, long at, int size, long us, boolean end) {
            if (size == 0) return;
            if (!fill(f, at, size, turns, line, high)) { android.util.Log.e("Avc", "a picture of " + size + " bytes instead of " + line * high * 3 / 2); return; }
            write(to, us);
        }
        public boolean own(Encoder to) {
            if (to.window == 0) return false;
            long now = System.nanoTime() / 1000, left = again > 0 && last != Long.MIN_VALUE ? came + again - now : 1000000;
            if (left <= 0) { came = now; write(to, last + again); return true; }
            long ns = pull(to.window, f, (int) Math.min(1000, left / 1000 + 1));
            if (ns == Long.MIN_VALUE) return false;
            long us = ns / 1000;
            if (off || last != Long.MIN_VALUE && us >= last && us - last < least) return true;
            came = System.nanoTime() / 1000;
            write(to, us);
            return true;
        }
        public long rest() { return drawn ? 1 : 0; }
        public long last() { return last == Long.MIN_VALUE ? 0 : last; }
        private void write(Encoder to, long us) {
            int r = rate; if (r != 0) { rate = 0; Avc.rate(f, r); }
            boolean k = key; key = false; last = us;
            begin(f, us, k);
            while (!work(f, 150)) { }
            int n = finish(f);
            if (!told) { told = true; tell(to); }
            long p = mem.allocateMemory(n); k = take(f, p);
            to.put(p, n, us, k ? MediaCodec.BUFFER_FLAG_KEY_FRAME : 0);
        }
        private void tell(Encoder to) {
            Map<String, Object> o = new HashMap<>(); int[] c = colours(f); byte[] s = sets(f, 0);
            for (String k : new String[] { MediaFormat.KEY_WIDTH, MediaFormat.KEY_HEIGHT, MediaFormat.KEY_BIT_RATE, MediaFormat.KEY_FRAME_RATE, MediaFormat.KEY_I_FRAME_INTERVAL, MediaFormat.KEY_BITRATE_MODE }) if (as.containsKey(k)) o.put(k, as.get(k));
            o.put(MediaFormat.KEY_PROFILE, CodecProfileLevel.AVCProfileConstrainedBaseline); o.put(MediaFormat.KEY_LEVEL, level(s[7]));
            o.put(MediaFormat.KEY_COLOR_RANGE, c[0] != 0 ? MediaFormat.COLOR_RANGE_FULL : MediaFormat.COLOR_RANGE_LIMITED); o.put(MediaFormat.KEY_COLOR_STANDARD, c[1] != 0 ? MediaFormat.COLOR_STANDARD_BT709 : MediaFormat.COLOR_STANDARD_BT601_NTSC); o.put(MediaFormat.KEY_COLOR_TRANSFER, MediaFormat.COLOR_TRANSFER_SDR_VIDEO);
            to.head(o, s, sets(f, 1));
        }
        public void set(Map<String, Object> p) {
            if (p.containsKey(MediaCodec.PARAMETER_KEY_VIDEO_BITRATE)) rate = Math.max(1, Encoder.num(p, MediaCodec.PARAMETER_KEY_VIDEO_BITRATE, 1));
            if (p.containsKey(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME)) key = true;
            if (p.containsKey(MediaCodec.PARAMETER_KEY_SUSPEND)) off = Encoder.num(p, MediaCodec.PARAMETER_KEY_SUSPEND, 0) != 0;
        }
        public Image image(long at, int size) {
            if (drawn) return null;
            int w = Encoder.num(as, MediaFormat.KEY_WIDTH, 0), h = Encoder.num(as, MediaFormat.KEY_HEIGHT, 0), n = line * high, half = (line + 1) / 2;
            return Codec.image(Codec.view(at, size), false, 0, w, h, line, turns ? new int[] { n, 2, line, n + 1, 2, line } : new int[] { n, 1, half, n + half * ((high + 1) / 2), 1, half });
        }
        public void flush() { key = true; last = Long.MIN_VALUE; }
        public void close() { Avc.close(f); }
    }
    /** level_idc as the constant that Android has for it */
    private static int level(int idc) { int[] all = { 10, 11, 12, 13, 20, 21, 22, 30, 31, 32, 40, 41, 42, 50, 51, 52 }; for (int i = 0; i < all.length; i++) if (all[i] == idc) return i == 0 ? 1 : 2 << i; return 1; }
    CodecCapabilities caps() throws ReflectiveOperationException {
        CodecProfileLevel[] l = { new CodecProfileLevel(), new CodecProfileLevel() };
        l[0].profile = CodecProfileLevel.AVCProfileBaseline; l[1].profile = CodecProfileLevel.AVCProfileConstrainedBaseline; l[0].level = l[1].level = CodecProfileLevel.AVCLevel4;
        Map<String, Object> f = new HashMap<>(), c = new HashMap<>();
        f.put(MediaFormat.KEY_MIME, mime); c.put(MediaFormat.KEY_MIME, mime);
        c.put("size-range", "16x16-" + LONG + "x" + LONG); c.put("alignment", "2x2"); c.put("block-size", "16x16"); c.put("block-count-range", "1-" + BLOCKS); c.put("blocks-per-second-range", "1-245760"); c.put("frame-rate-range", "1-120"); c.put("bitrate-range", "1-" + RATE);
        c.put("max-concurrent-instances", "8"); c.put("feature-bitrate-modes", "VBR,CBR");
        return Codec.caps(l, new int[] { SURFACE, ANY, TURNS, PLANAR }, true, f, c);
    }
}
