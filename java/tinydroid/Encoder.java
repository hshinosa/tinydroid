// Some texts follow Android (Apache-2.0), see NOTICE
package tinydroid;

import android.media.Image;
import android.media.MediaCodec;
import android.media.MediaCodecInfo;
import android.media.MediaFormat;
import android.view.Surface;
import java.nio.ByteBuffer;
import java.util.ArrayDeque;
import java.util.HashMap;
import java.util.Map;

/**
 * The side of MediaCodec that compresses: buffers that go to the app and come back, and a thread of its own for each. What a kind does with a buffer says a `Kind`: one more in ALL, and
 * MediaCodecList, MediaCodec and MediaRecorder know it. tinydroid.Codec hands everything on to here that is about an encoder.
 */
final class Encoder implements Runnable {
    /** Something that this device can compress */
    abstract static class Kind {
        final String name, mime;
        Kind(String name, String mime) { this.name = name; this.mime = mime; }
        /** Throws IllegalArgumentException with what is wrong if it cannot do that. */
        abstract void check(Map<String, Object> format);
        /** How many bytes an input buffer has, and how many of them there are */
        abstract int room(Map<String, Object> format);
        int rooms() { return 4; }
        /** What MediaCodec.getInputFormat says besides what the app has said */
        void input(Map<String, Object> format) { }
        /** It begins: for `e.format`, which `check` has seen. */
        abstract Work start(Encoder e);
        abstract MediaCodecInfo.CodecCapabilities caps() throws ReflectiveOperationException;
    }
    /** One run of an encoder. Its methods are called on the thread of the encoder, one after the other; only `set` may come from elsewhere in between, and `close` when that thread is done. */
    interface Work {
        /** What lies at an address, and when it is seen or heard, in microseconds; `last`: nothing more comes. What gets ready goes to `to.head` and `to.put`. The end is told by the encoder itself. */
        void eat(Encoder to, long at, int size, long us, boolean last);
        /** Nothing lies in the buffers: is there something from elsewhere, as pictures of a surface? True: it did something. False: it waits until somebody calls `wake`, or so many ms (`rest`). */
        default boolean own(Encoder to) { return false; }
        default long rest() { return 0; }
        /** The time that belongs to the end if it comes without a buffer */
        default long last() { return 0; }
        /** What was begun is forgotten, and the next buffer begins something new. */
        void flush();
        void close();
        /** MediaCodec.setParameters */
        default void set(Map<String, Object> p) { }
        /** MediaCodec.getInputImage for the buffer at an address */
        default Image image(long at, int size) { return null; }
    }
    static final Kind[] ALL = { Tones.AAC, Tones.OPUS, new Avc() };

    static int find(String s, boolean mime) { for (int i = 0; i < ALL.length; i++) if ((mime ? ALL[i].mime : ALL[i].name).equalsIgnoreCase(s)) return i; return -1; }

    private static final sun.misc.Unsafe mem = sun.misc.Unsafe.getUnsafe();
    /** So much may lie there for the app: then it takes nothing more in until the app has taken some. */
    private static final int AHEAD = 8, HELD = 32;
    private static final class In { int i, off, size, flags; long us; }
    private static final class Out { long at, us; int size, flags; Map<String, Object> format; }

    final Kind kind;
    final Codec of;
    Map<String, Object> format = new HashMap<>();
    /** Where pictures come from if they come through a surface (see Avc.window). `lasting`: it is the app's, and goes on after this encoder. */
    long window;
    private boolean lasting;
    private Map<String, Object> out;
    private Work work;
    private long in;
    private int each;
    private boolean[] mine = {};
    private final ArrayDeque<Integer> spare = new ArrayDeque<>();
    private final ArrayDeque<In> todo = new ArrayDeque<>();
    private final ArrayDeque<Out> ready = new ArrayDeque<>();
    private final Out[] held = new Out[HELD];
    private int run, runs, asks;
    private boolean busy, gone;
    Encoder(Codec of, int kind) { this.of = of; this.kind = ALL[kind]; }

    int num(String k, int d) { return num(format, k, d); }
    static int num(Map<String, Object> f, String k, int d) { Object o = f.get(k); return o instanceof Number ? ((Number) o).intValue() : d; }

    synchronized void configure(Map<String, Object> f, Surface s) {
        end(true);
        if (s != null) throw new IllegalArgumentException("an encoder shows nothing");
        away();
        kind.check(f);
        format = f;
    }
    private boolean drawn() { return num(MediaFormat.KEY_COLOR_FORMAT, 0) == MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface; }
    private void place(long w, boolean last) {
        if (gone || run != 0 || window != 0 || !drawn()) { if (w != 0) Avc.leave(w, !last); throw new IllegalStateException("an input surface comes after configure() for COLOR_FormatSurface and before start(), and only once"); }
        window = w; lasting = last;
    }
    /** MediaCodec.createInputSurface */
    synchronized Surface surface() { place(Avc.window(num(MediaFormat.KEY_WIDTH, 0), num(MediaFormat.KEY_HEIGHT, 0)), false); return Avc.surface(window); }
    /** MediaCodec.setInputSurface */
    synchronized void surface(Surface s) { long w = Avc.adopt(s, num(MediaFormat.KEY_WIDTH, 0), num(MediaFormat.KEY_HEIGHT, 0)); if (w == 0) throw new IllegalArgumentException("not a surface of createPersistentInputSurface()"); place(w, true); }
    private void away() { if (window != 0) Avc.leave(window, !lasting); window = 0; }
    synchronized void start() {
        if (gone) throw new IllegalStateException("codec is released already");
        if (work == null) work = kind.start(this);
        if (in == 0) { each = kind.room(format) + 63 & ~63; mine = new boolean[kind.rooms()]; in = mem.allocateMemory((long) each * mine.length); }
        java.util.Arrays.fill(mine, false);
        spare.clear();
        run = ++runs;
        over = false;
        // with a surface the app has no buffers to fill
        if (!drawn()) for (int i = 0; i < mine.length; i++) free(i);
        Thread t = new Thread(null, this, "encoder", 256 << 10);
        t.setDaemon(true);
        t.start();
    }
    private void free(int i) { if (of.calls()) { mine[i] = true; of.post(1, i, null); } else spare.add(i); notifyAll(); }
    /** Stop the thread and forget all buffers; close: and the encoder as well */
    synchronized void end(boolean close) {
        run = 0;
        notifyAll();
        if (window != 0) Avc.stir(window);
        boolean hit = false;
        while (busy) try { wait(); } catch (InterruptedException e) { hit = true; }
        if (hit) Thread.currentThread().interrupt();
        for (Out o : ready) if (o.at != 0) mem.freeMemory(o.at);
        for (int i = 0; i < held.length; i++) if (held[i] != null) { if (held[i].at != 0) mem.freeMemory(held[i].at); held[i] = null; }
        ready.clear(); todo.clear(); spare.clear();
        if (work == null) return;
        if (!close) { work.flush(); return; }
        work.close(); work = null; out = null; mem.freeMemory(in); in = 0;
    }
    synchronized void release() { gone = true; end(true); away(); }
    void flush() { boolean on; synchronized (this) { on = run != 0; } end(false); if (on && !of.calls()) start(); }
    synchronized void reset() { end(true); away(); format = new HashMap<>(); }
    /** There is something from elsewhere, see Work.own */
    synchronized void wake() { asks++; notifyAll(); if (window != 0) Avc.stir(window); }
    synchronized void set(Map<String, Object> p) { if (work != null) work.set(p); }
    /** MediaCodec.signalEndOfInputStream */
    private boolean over;
    synchronized void over() { if (window == 0 || run == 0) throw new IllegalStateException("there is no input surface"); over = true; wake(); }

    @Override public void run() {
        int id, seen;
        android.os.Process.setThreadPriority(-8);
        synchronized (this) { id = run; }
        while (true) {
            In i = null;
            Work w;
            boolean last = false;
            synchronized (this) {
                while (true) {
                    if (run != id || id == 0) return;
                    if (ready.size() < AHEAD) { i = todo.poll(); break; }
                    try { wait(); } catch (InterruptedException e) { return; }
                }
                seen = asks; w = work; busy = true;
            }
            boolean did = i != null, stop = false;
            try {
                if (i != null) { last = (i.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0; if (i.size > 0 || last) w.eat(this, in + (long) each * i.i + i.off, i.size, i.us, last); }
                else {
                    did = w.own(this);
                    synchronized (this) { if (!did && over) { over = false; stop = true; } }
                    if (stop) { w.eat(this, 0, 0, -1, true); last = did = true; }
                }
            } catch (RuntimeException e) { android.util.Log.e("Encoder", kind.name, e); }
            synchronized (this) {
                busy = false;
                notifyAll();
                if (run != id) return;
                if (last) { Out o = new Out(); o.us = i != null ? i.us : w.last(); o.flags = MediaCodec.BUFFER_FLAG_END_OF_STREAM; add(o); }
                if (i != null) free(i.i);
                if (!did && todo.isEmpty() && seen == asks) try { wait(w.rest()); } catch (InterruptedException e) { return; }
            }
        }
    }
    /** What comes out, with csd-0 and so on: before the first `put`. The setup is there as a buffer of its own as well. */
    void head(Map<String, Object> f, byte[]... setup) {
        for (int i = 0; i < setup.length; i++) f.put("csd-" + i, ByteBuffer.wrap(setup[i]));
        if (!f.containsKey(MediaFormat.KEY_MIME)) f.put(MediaFormat.KEY_MIME, kind.mime);
        synchronized (this) { out = f; if (of.calls()) of.post(4, 0, new HashMap<>(f)); else { Out o = new Out(); o.format = f; ready.add(o); notifyAll(); } }
        if (setup.length > 0) { int n = 0; for (byte[] b : setup) n += b.length; long at = mem.allocateMemory(n); int k = 0; for (byte[] b : setup) for (byte v : b) mem.putByte(at + k++, v); put(at, n, 0, MediaCodec.BUFFER_FLAG_CODEC_CONFIG); }
    }
    /** @param at memory of Unsafe.allocateMemory that belongs to the encoder from now on */
    synchronized void put(long at, int size, long us, int flags) { Out o = new Out(); o.at = at; o.size = size; o.us = us; o.flags = flags; add(o); }
    private synchronized void add(Out o) {
        if (of.calls()) { MediaCodec.BufferInfo b = new MediaCodec.BufferInfo(); int i; while ((i = hold(o, b)) < 0 && run != 0) try { wait(); } catch (InterruptedException e) { break; } if (i >= 0) of.post(2, i, b); else if (o.at != 0) mem.freeMemory(o.at); }
        else ready.add(o);
        notifyAll();
    }
    private int hold(Out o, MediaCodec.BufferInfo b) {
        for (int i = 0; i < held.length; i++) if (held[i] == null) { held[i] = o; b.set(0, o.size, o.us, o.flags); return i; }
        return -1;
    }

    // ---- buffers ----
    private boolean pause(long us, long end) {
        if (us == 0 || run == 0) return false;
        long left = us < 0 ? 0 : (end - System.nanoTime() + 999999) / 1000000;
        if (us > 0 && left <= 0) return false;
        try { wait(left); } catch (InterruptedException e) { Thread.currentThread().interrupt(); return false; }
        return true;
    }
    synchronized int input(long us) {
        long end = System.nanoTime() + us * 1000;
        if (run == 0) throw new IllegalStateException("not running");
        for (int id = run; spare.isEmpty(); ) if (run != id || !pause(us, end)) return MediaCodec.INFO_TRY_AGAIN_LATER;
        int i = spare.poll();
        mine[i] = true;
        return i;
    }
    synchronized void queue(int i, int off, int size, long us, int flags) {
        if (run == 0 || i < 0 || i >= mine.length || !mine[i]) throw new IllegalStateException("input buffer " + i + " is not yours");
        if (off < 0 || size < 0 || off + size > each) throw new IllegalArgumentException("outside of the buffer");
        mine[i] = false;
        In n = new In(); n.i = i; n.off = off; n.size = size; n.us = us; n.flags = flags;
        todo.add(n);
        notifyAll();
    }
    synchronized int output(MediaCodec.BufferInfo b, long us) {
        long end = System.nanoTime() + us * 1000;
        if (run == 0) throw new IllegalStateException("not running");
        while (true) {
            for (int id = run; ready.isEmpty(); ) if (run != id || !pause(us, end)) return MediaCodec.INFO_TRY_AGAIN_LATER;
            if (ready.peek().format != null) { ready.poll(); notifyAll(); return MediaCodec.INFO_OUTPUT_FORMAT_CHANGED; }
            int i = hold(ready.peek(), b);
            if (i >= 0) { ready.poll(); notifyAll(); return i; }
            if (!pause(us, end)) return MediaCodec.INFO_TRY_AGAIN_LATER;
        }
    }
    synchronized void done(int i) {
        Out o = i < 0 || i >= held.length ? null : held[i];
        if (o == null) { if (run == 0) return; throw new IllegalStateException("output buffer " + i + " is not yours"); }
        held[i] = null;
        if (o.at != 0) mem.freeMemory(o.at);
        notifyAll();
    }
    synchronized ByteBuffer buffer(boolean input, int i) {
        if (input) return in == 0 || i < 0 || i >= mine.length ? null : Codec.view(in + (long) each * i, each);
        Out o = i < 0 || i >= held.length ? null : held[i];
        return o == null ? null : Codec.view(o.at == 0 ? in : o.at, o.size);
    }
    synchronized ByteBuffer[] buffers(boolean input) { ByteBuffer[] r = new ByteBuffer[input ? mine.length : held.length]; if (input) for (int i = 0; i < r.length; i++) r[i] = buffer(true, i); return r; }
    synchronized Image image(int i) { return work == null || in == 0 || i < 0 || i >= mine.length || !mine[i] ? null : work.image(in + (long) each * i, each); }
    synchronized Map<String, Object> format(boolean input) {
        if (!input && out != null) return new HashMap<>(out);
        Map<String, Object> m = new HashMap<>(format);
        if (input) { m.put(MediaFormat.KEY_MIME, kind.mime.startsWith("audio/") ? MediaFormat.MIMETYPE_AUDIO_RAW : MediaFormat.MIMETYPE_VIDEO_RAW); if (each != 0) m.put(MediaFormat.KEY_MAX_INPUT_SIZE, each); kind.input(m); }
        return m;
    }
}
