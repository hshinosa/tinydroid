// Some texts follow Android (Apache-2.0), see NOTICE
package tinydroid;

import android.media.*;
import android.os.ParcelFileDescriptor;
import android.os.PersistableBundle;
import android.system.Os;
import android.system.OsConstants;
import android.view.Surface;
import java.io.FileDescriptor;
import java.io.FileOutputStream;
import java.io.IOException;
import java.lang.reflect.Method;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.Map;

/**
 * MediaRecorder. Its native methods end up here, in static methods of the same name. What is recorded consists of sides, sound and pictures: each has a thread that brings packets, which come
 * together here and go into the file (Muxer, or packets of AAC with a head of their own each).
 */
final class Recorder {
    /** One of the things that are recorded. It calls `format` once and then `sample`, from whatever thread. */
    abstract static class Side {
        final Recorder of;
        Map<String, Object> f; int track; boolean picture;
        Side(Recorder of) { this.of = of; }
        /** False: it does not go, and nothing has begun. */
        abstract boolean begin();
        /** For a moment nothing is recorded; time stands still for `clock`. */
        abstract void pause();
        abstract void resume();
        /** Everything until now goes to the file, then this comes back. */
        abstract void end();
        /** It is over, whether it has begun or not. */
        abstract void close();
    }
    private static final int IDLE = 0, SOURCES = 1, FORMAT = 2, PREPARED = 3, RECORDING = 4, ERROR = 5;
    private static final Peers<Recorder> all = new Peers<>(MediaRecorder.class);
    private static Recorder of(MediaRecorder r) { return all.get(r, null); }

    private final Object weak;
    private int state;
    /** -1: not said */
    int source = -1, encoder = -1, format = -1, eye = -1, film = -1;
    int width, height, fps;
    /** All others, as MediaRecorder.setParameter has them: "audio-param-sampling-rate" and so on */
    final HashMap<String, String> set = new HashMap<>();
    private ParcelFileDescriptor file, next;
    private Side sound, pictures;
    /** AudioRecord of the sound, for what is asked about it */
    private AudioRecord mic;
    private boolean deaf;

    private Recorder(Object weak) { this.weak = weak; }
    long num(String k, long d) { try { String s = set.get(k); return s == null ? d : (long) Double.parseDouble(s); } catch (NumberFormatException e) { return d; } }
    private void at(int... states) { for (int s : states) if (state == s) return; throw new IllegalStateException(); }
    private RuntimeException bad(String what) { state = ERROR; return new RuntimeException(what + " failed."); }

    static void native_setup(MediaRecorder r, Object weak, String pkg, String op) { all.put(r, new Recorder(weak)); }
    static void native_finalize(MediaRecorder r) { release(r); }
    static void release(MediaRecorder r) { Recorder x = all.remove(r); if (x != null) synchronized (x) { x.clear(); x.state = ERROR; } }
    static void native_reset(MediaRecorder r) { Recorder x = of(r); synchronized (x) { x.clear(); x.state = IDLE; } }
    private void clear() { try { finish(); } catch (RuntimeException e) { } }
    /** As it was in the beginning */
    private void forget() {
        for (Side s : sides()) s.close();
        sound = pictures = null; mic = null; given = null; if (lent) camera.release(); camera = null; lent = false; seen = null; source = encoder = format = eye = film = -1; width = height = fps = 0; set.clear();
        if (file != null) try { file.close(); } catch (IOException e) { }
        if (next != null) try { next.close(); } catch (IOException e) { }
        file = next = null; mux = 0; plain = null; waiting.clear(); begun = 0; stood = 0; still = 0; over = near = false; most = -1; bytes = 0; packets = 0;
    }
    private ArrayList<Side> sides() { ArrayList<Side> l = new ArrayList<>(); if (sound != null) l.add(sound); if (pictures != null) l.add(pictures); return l; }

    // ---- what is to be recorded ----
    static void setAudioSource(MediaRecorder r, int s) {
        if (s < 0 || s > MediaRecorder.getAudioSourceMax() && s != MediaRecorder.AudioSource.RADIO_TUNER) throw new IllegalArgumentException("Invalid audio source");
        Recorder x = of(r);
        synchronized (x) {
            x.at(IDLE, SOURCES); if (x.source >= 0) throw new IllegalStateException();
            x.state = SOURCES;
            x.deaf = !Mic.allowed();
            if (x.deaf) { android.util.Log.e("MediaRecorder", "Request requires android.permission.RECORD_AUDIO"); throw x.bad("setAudioSource"); }
            x.source = s;
        }
    }
    static void setVideoSource(MediaRecorder r, int s) {
        if (s < 0 || s > MediaRecorder.VideoSource.SURFACE) throw new IllegalArgumentException("Invalid video source");
        Recorder x = of(r); synchronized (x) { x.at(IDLE, SOURCES); if (x.eye >= 0) throw new IllegalStateException(); x.state = SOURCES;
            if (s != MediaRecorder.VideoSource.SURFACE && Eye.may() != 0) { android.util.Log.e("MediaRecorder", "Request requires android.permission.CAMERA"); throw x.bad("setVideoSource"); }
            x.eye = s; }
    }
    static void setOutputFormat(MediaRecorder r, int f) {
        if (f < 0 || f > MediaRecorder.OutputFormat.OGG) throw new IllegalArgumentException("Invalid output format");
        Recorder x = of(r); synchronized (x) { x.at(SOURCES); if (x.eye >= 0 && f >= MediaRecorder.OutputFormat.AMR_NB && f <= MediaRecorder.OutputFormat.AAC_ADTS) throw new IllegalStateException(); x.format = f; x.state = FORMAT; }
    }
    static void setAudioEncoder(MediaRecorder r, int e) {
        if (e < 0 || e > MediaRecorder.AudioEncoder.OPUS) throw new IllegalArgumentException("Invalid audio encoder");
        Recorder x = of(r); synchronized (x) { x.at(FORMAT); if (x.source < 0 || x.encoder >= 0) throw new IllegalStateException(); x.encoder = e; }
    }
    static void setVideoEncoder(MediaRecorder r, int e) {
        if (e < 0 || e > MediaRecorder.VideoEncoder.HEVC) throw new IllegalArgumentException("Invalid video encoder");
        Recorder x = of(r); synchronized (x) { x.at(FORMAT); if (x.eye < 0 || x.film >= 0) throw new IllegalStateException(); x.film = e; }
    }
    static void setVideoSize(MediaRecorder r, int w, int h) { Recorder x = of(r); if (w <= 0 || h <= 0) throw new IllegalArgumentException("invalid video size"); synchronized (x) { x.at(FORMAT); if (x.eye < 0) throw new IllegalStateException(); x.width = w; x.height = h; } }
    static void setVideoFrameRate(MediaRecorder r, int n) { if (n <= 0) throw new IllegalArgumentException("invalid frame rate"); Recorder x = of(r); synchronized (x) { x.at(FORMAT); if (x.eye < 0) throw new IllegalStateException(); x.fps = n; } }
    static void setMaxDuration(MediaRecorder r, int ms) { of(r).put("max-duration", String.valueOf(ms), "setMaxDuration"); }
    static void setMaxFileSize(MediaRecorder r, long n) { of(r).put("max-filesize", String.valueOf(n), "setMaxFileSize"); }
    static void setParameter(MediaRecorder r, String s) { for (String p : s.split(";")) { int k = p.indexOf('='); if (k > 0) of(r).put(p.substring(0, k).trim(), p.substring(k + 1).trim(), "setParameter"); } }
    private synchronized void put(String k, String v, String who) {
        at(IDLE, SOURCES, FORMAT);
        long n; try { n = (long) Double.parseDouble(v); } catch (NumberFormatException e) { throw new RuntimeException(who + " failed."); }
        boolean ok = k.equals("max-duration") ? n <= 0 || n > 100 : k.equals("max-filesize") ? n <= 0 || n > 1024 : !k.startsWith("audio-param-") && !k.equals("video-param-encoding-bitrate") || n > 0;
        if (!ok) throw new RuntimeException(who + " failed.");
        set.put(k, v);
    }
    static void setPrivacySensitive(MediaRecorder r, boolean on) { Recorder x = of(r); synchronized (x) { x.at(SOURCES); if (x.source < 0) throw new IllegalStateException(); x.set.put("private", on ? "1" : "0"); } }
    static boolean isPrivacySensitive(MediaRecorder r) { Recorder x = of(r); synchronized (x) { x.at(SOURCES); if (x.source < 0) throw new IllegalStateException(); return x.num("private", x.source == MediaRecorder.AudioSource.VOICE_COMMUNICATION || x.source == MediaRecorder.AudioSource.CAMCORDER ? 1 : 0) != 0; } }
    private static ParcelFileDescriptor out(FileDescriptor fd) throws IOException {
        if (fd == null) throw new IllegalArgumentException();
        try { if ((Os.fcntlInt(fd, OsConstants.F_GETFL, 0) & (OsConstants.O_WRONLY | OsConstants.O_RDWR)) == 0) throw new IOException("setOutputFile failed."); } catch (android.system.ErrnoException e) { throw new IOException("setOutputFile failed."); }
        return ParcelFileDescriptor.dup(fd);
    }
    static void _setOutputFile(MediaRecorder r, FileDescriptor fd) throws IOException { Recorder x = of(r); synchronized (x) { x.at(FORMAT); if (x.file != null) throw new IllegalStateException(); x.file = out(fd); } }
    static void _setNextOutputFile(MediaRecorder r, FileDescriptor fd) throws IOException {
        Recorder x = of(r);
        synchronized (x) { if (x.state != RECORDING || x.mux == 0 || x.next != null) throw new IllegalStateException(); x.next = out(fd); }
    }

    // ---- the way of a recording ----
    static void _prepare(MediaRecorder r) throws IOException {
        Recorder x = of(r);
        synchronized (x) {
            x.at(FORMAT); x.seen = preview(r);
            if (x.source >= 0 != x.encoder >= 0 || x.eye >= 0 != x.film >= 0 || x.file == null) throw new IllegalStateException();
            boolean ok = false;
            try {
                String no = x.wrong();
                if (no != null) android.util.Log.e("MediaRecorder", no);
                else { if (x.source >= 0) x.sound = x.listen(); if (x.eye >= 0) x.pictures = x.look(); ok = (x.source < 0 || x.sound != null) && (x.eye < 0 || x.pictures != null); }
            } catch (RuntimeException e) { android.util.Log.e("MediaRecorder", "prepare", e); }
            if (!ok) { x.state = ERROR; for (Side s : x.sides()) s.close(); x.sound = x.pictures = null; if (x.lent) x.camera.release(); if (x.lent) x.camera = null; x.lent = false; throw new IOException("prepare failed."); }
            x.state = PREPARED;
        }
    }
    /** What this device does not have: a sentence for the log, or null */
    private String wrong() {
        if (format != MediaRecorder.OutputFormat.DEFAULT && format != MediaRecorder.OutputFormat.THREE_GPP && format != MediaRecorder.OutputFormat.MPEG_4 && format != MediaRecorder.OutputFormat.AAC_ADTS && format != MediaRecorder.OutputFormat.OGG) return "Unsupported output file format: " + format;
        boolean ogg = format == MediaRecorder.OutputFormat.OGG;
        if (ogg && eye >= 0) return "Unsupported output file format for pictures: " + format;
        if (source >= 0 && (encoder == MediaRecorder.AudioEncoder.OPUS) != ogg) return "Unsupported audio encoder for this format: " + encoder;
        if (!ogg && encoder > MediaRecorder.AudioEncoder.AAC_ELD) return "Unsupported audio encoder: " + encoder;
        if (format == MediaRecorder.OutputFormat.AAC_ADTS && encoder < MediaRecorder.AudioEncoder.AAC) return "Unsupported audio encoder for this format: " + encoder;
        return null;
    }
    private Side listen() {
        boolean amr = encoder < MediaRecorder.AudioEncoder.AAC, opus = encoder == MediaRecorder.AudioEncoder.OPUS; Tones by = opus ? Tones.OPUS : Tones.AAC;
        if (encoder != MediaRecorder.AudioEncoder.AAC && !opus) android.util.Log.w("MediaRecorder", (amr ? "there is no encoder for AMR" : "of AAC there is only the plain kind (LC)") + ": the sound is recorded as AAC-LC");
        int rate = (int) num("audio-param-sampling-rate", 8000), ch = (int) Math.min(2, num("audio-param-number-of-channels", 1)), bits = (int) num("audio-param-encoding-bitrate", 12200), best = 48000;
        // the next one that there is; between 8000 and 48000, as on phones
        for (int v : by.rates) if (v >= 8000 && v <= 48000 && Math.abs(v - rate) < Math.abs(best - rate)) best = v;
        AudioRecord a = new AudioRecord(source, best, ch == 1 ? AudioFormat.CHANNEL_IN_MONO : AudioFormat.CHANNEL_IN_STEREO, AudioFormat.ENCODING_PCM_16BIT, best / 5 * 2 * ch);
        if (a.getState() != AudioRecord.STATE_INITIALIZED) { a.release(); return null; }
        mic = a;
        return new Sound(this, a, by, best, ch, Math.max(bits, amr || opus ? 24000 : 8000));
    }
    /** The pictures, as `film` (VideoEncoder), `width`, `height`, `fps` and `set` say. Null: that does not go, and `prepare` fails. */
    private Side look() {
        if (film != MediaRecorder.VideoEncoder.DEFAULT && film != MediaRecorder.VideoEncoder.H264) {
            if (film != MediaRecorder.VideoEncoder.H263 && film != MediaRecorder.VideoEncoder.MPEG_4_SP) { android.util.Log.e("MediaRecorder", "Unsupported video encoder: " + film); return null; }
            android.util.Log.w("MediaRecorder", "there is no encoder for " + (film == MediaRecorder.VideoEncoder.H263 ? "H.263" : "MPEG-4") + ": the pictures are recorded as H.264");
        }
        // whoever names no camera gets the one at the back
        if (eye != MediaRecorder.VideoSource.SURFACE && camera == null) { camera = android.hardware.Camera.open(0); lent = true; }
        Map<String, Object> f = new HashMap<>();
        f.put(MediaFormat.KEY_MIME, MediaFormat.MIMETYPE_VIDEO_AVC); f.put(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface);
        f.put(MediaFormat.KEY_WIDTH, width == 0 ? 176 : width); f.put(MediaFormat.KEY_HEIGHT, height == 0 ? 144 : height); f.put(MediaFormat.KEY_FRAME_RATE, fps == 0 ? 30 : fps);
        f.put(MediaFormat.KEY_BIT_RATE, (int) num("video-param-encoding-bitrate", 192000)); f.put(MediaFormat.KEY_I_FRAME_INTERVAL, (int) num("video-param-i-frames-interval", 1));
        return new Film(this, f, given);
    }
    /** The app's own Surface that pictures come from (setInputSurface) */
    private Surface given;
    static void native_setInputSurface(MediaRecorder r, Surface s) { Recorder x = of(r); synchronized (x) { x.at(IDLE, SOURCES, FORMAT); x.given = s; } }
    static Surface getSurface(MediaRecorder r) {
        Recorder x = of(r);
        synchronized (x) { x.at(PREPARED, RECORDING); if (x.eye != MediaRecorder.VideoSource.SURFACE || x.given != null || !(x.pictures instanceof Film)) throw new IllegalStateException("failed to get surface"); return Avc.surface(((Film) x.pictures).window); }
    }
    /** For VideoSource.CAMERA. `lent`: it was opened for this recording, and nobody else knows it. */
    private android.hardware.Camera camera; private boolean lent;
    static void setCamera(MediaRecorder r, android.hardware.Camera c) { Recorder x = of(r); if (c == null) throw new IllegalArgumentException("camera object is null"); synchronized (x) { x.at(IDLE); x.camera = c; } }
    /** What setPreviewDisplay has been given */
    private Surface seen;
    private static Surface preview(MediaRecorder r) { try { java.lang.reflect.Field f = MediaRecorder.class.getDeclaredField("mSurface"); f.setAccessible(true); return (Surface) f.get(r); } catch (ReflectiveOperationException e) { return null; } }

    static void start(MediaRecorder r) {
        Recorder x = of(r);
        ArrayList<Side> l;
        synchronized (x) {
            x.at(PREPARED);
            try {
                if (x.format == MediaRecorder.OutputFormat.AAC_ADTS) { x.plain = new FileOutputStream(x.file.getFileDescriptor()); Os.ftruncate(x.file.getFileDescriptor(), 0); } else x.mux = x.open(x.file);
            } catch (IOException | android.system.ErrnoException e) { throw x.bad("start"); }
            x.begun = System.nanoTime();
            l = x.sides(); x.state = RECORDING;
        }
        // (a packet may come before all of them have begun)
        for (Side s : l) if (!s.begin()) { for (Side o : l) o.close(); synchronized (x) { x.close(); throw x.bad("start"); } }
    }
    static void pause(MediaRecorder r) { Recorder x = of(r); ArrayList<Side> l; synchronized (x) { x.at(RECORDING); if (x.still != 0) return; x.still = System.nanoTime(); l = x.sides(); } for (Side s : l) s.pause(); }
    static void resume(MediaRecorder r) { Recorder x = of(r); ArrayList<Side> l; synchronized (x) { x.at(RECORDING); if (x.still == 0) return; x.stood += System.nanoTime() - x.still; x.still = 0; l = x.sides(); } for (Side s : l) s.resume(); }
    static void stop(MediaRecorder r) { Recorder x = of(r); synchronized (x) { x.at(RECORDING); } x.finish(); }
    private void finish() {
        ArrayList<Side> l;
        boolean on; synchronized (this) { on = state == RECORDING; l = sides(); }
        // each of them brings what it still has: that needs the lock
        if (on) for (Side s : l) s.end();
        synchronized (this) {
            boolean ok = !on || close();
            forget();
            state = ok ? IDLE : ERROR;
            if (!ok) throw new RuntimeException("stop failed.");
        }
    }
    /** What has been recorded is a file now. False: there is nothing in it. */
    private boolean close() {
        boolean ok = packets > 0;
        if (mux != 0) { try { if (ok) Muxer.nativeStop(mux); } catch (IllegalStateException e) { ok = false; } Muxer.nativeRelease(mux); mux = 0; }
        plain = null;
        return ok;
    }

    // ---- packets ----
    private long mux, begun, stood, still, bytes, packets;
    private FileOutputStream plain;
    private boolean over, near;
    private static final class Packet { Side s; ByteBuffer b; long us; int flags; }
    /** Packets that came before the format of the other side was known */
    private final ArrayDeque<Packet> waiting = new ArrayDeque<>();
    /** How long it has been recording, without the pauses, in microseconds: what the times of `sample` count from */
    long clock() { return clock(System.nanoTime()); }
    synchronized long clock(long ns) { return ((still != 0 ? Math.min(ns, still) : ns) - begun - stood) / 1000; }
    private long open(ParcelFileDescriptor f) throws IOException {
        long m = Muxer.nativeSetup(f.getFileDescriptor(), format == MediaRecorder.OutputFormat.OGG ? MediaMuxer.OutputFormat.MUXER_OUTPUT_OGG : format == MediaRecorder.OutputFormat.MPEG_4 ? MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4 : MediaMuxer.OutputFormat.MUXER_OUTPUT_3GPP);
        int turn = (int) num("video-param-rotation-angle-degrees", 0); if (turn != 0) Muxer.nativeSetOrientationHint(m, turn);
        if (set.containsKey("param-geotag-latitude")) Muxer.nativeSetLocation(m, (int) num("param-geotag-latitude", 0), (int) num("param-geotag-longitude", 0));
        return m;
    }
    private boolean known() { for (Side s : sides()) if (s.f == null) return false; return true; }
    private void tracks() { for (Side s : sides()) s.track = Muxer.nativeAddTrack(mux, s.f.keySet().toArray(new String[0]), s.f.values().toArray()); Muxer.nativeStart(mux); bytes = 1000; near = false; }
    /** What a side brings: as MediaFormat has it, with csd-0 and so on */
    synchronized void format(Side s, Map<String, Object> f) {
        if (s.f != null) return;
        s.f = f; s.picture = String.valueOf(f.get(MediaFormat.KEY_MIME)).startsWith("video/");
        if (mux == 0 || !known()) return;
        tracks();
        for (Packet p; (p = waiting.poll()) != null; ) write(p.s, p.b, p.us, p.flags);
    }
    /** @param b what lies between its position and its limit; it is used at once. us: counts from the beginning (`clock`) */
    synchronized void sample(Side s, ByteBuffer b, long us, int flags) {
        if (over || mux == 0 && plain == null) return;
        if (plain == null && !known()) { Packet p = new Packet(); p.s = s; p.b = ByteBuffer.allocate(b.remaining()); p.b.put(b).flip(); p.us = us; p.flags = flags; waiting.add(p); return; }
        write(s, b, us, flags);
    }
    private void write(Side s, ByteBuffer b, long us, int flags) {
        if (over) return;
        int n = b.remaining();
        long time = num("max-duration", 0) * 1000, size = num("max-filesize", 0);
        if (time > 0 && us >= time) { over = true; info(MediaRecorder.MEDIA_RECORDER_INFO_MAX_DURATION_REACHED); return; }
        // each packet has a place in the tables as well
        if (size > 0) {
            if (mux != 0 && !near && bytes + n > size * 9 / 10) { near = true; info(MediaRecorder.MEDIA_RECORDER_INFO_MAX_FILESIZE_APPROACHING); }
            if (bytes + n + 12 > size) {
                // another file goes on where this one ends; with pictures at one that needs no other
                if (next == null) { over = true; info(MediaRecorder.MEDIA_RECORDER_INFO_MAX_FILESIZE_REACHED); return; }
                if (pictures == null || s.picture && (flags & MediaCodec.BUFFER_FLAG_KEY_FRAME) != 0) try {
                    Muxer.nativeStop(mux); Muxer.nativeRelease(mux); mux = 0;
                    file.close(); file = next; next = null; mux = open(file); tracks();
                    info(MediaRecorder.MEDIA_RECORDER_INFO_NEXT_OUTPUT_FILE_STARTED);
                } catch (IOException | IllegalStateException e) { over = true; error(e); return; }
            }
        }
        try {
            if (plain != null) {
                byte[] d = new byte[7 + n]; int rate = 0; while (Tones.AAC.rates[rate] != (Integer) s.f.get(MediaFormat.KEY_SAMPLE_RATE)) rate++;
                int ch = (Integer) s.f.get(MediaFormat.KEY_CHANNEL_COUNT), k = d.length;
                d[0] = -1; d[1] = (byte) 0xf1; d[2] = (byte) (1 << 6 | rate << 2 | ch >> 2); d[3] = (byte) (ch << 6 | k >> 11); d[4] = (byte) (k >> 3); d[5] = (byte) (k << 5 | 31); d[6] = (byte) 0xfc;
                b.get(d, 7, n); plain.write(d);
            } else Muxer.nativeWriteSampleData(mux, s.track, b, b.position(), n, us, flags);
            bytes += n + 12; packets++;
        } catch (IOException | IllegalStateException e) { over = true; error(e); }
    }
    private void error(Exception e) { android.util.Log.e("MediaRecorder", "the file", e); post(1, MediaRecorder.MEDIA_RECORDER_ERROR_UNKNOWN); }
    private void info(int what) { post(2, what); }
    private static Method post;
    private void post(int kind, int what) {
        try {
            if (post == null) { post = MediaRecorder.class.getDeclaredMethod("postEventFromNative", Object.class, int.class, int.class, int.class, Object.class); post.setAccessible(true); }
            post.invoke(null, weak, kind, what, 0, null);
        } catch (ReflectiveOperationException e) { throw new RuntimeException(e); }
    }

    // ---- sound ----
    /** The loudest sample since somebody asked; -1: nobody has asked so far, and the first answer is 0 */
    private int most = -1;
    static int getMaxAmplitude(MediaRecorder r) { Recorder x = of(r); synchronized (x) { x.at(IDLE, SOURCES, FORMAT, PREPARED, RECORDING); if (x.state != RECORDING) return 0; int n = Math.max(0, x.most); x.most = 0; return n; } }
    private synchronized void loud(short[] v, int n) { if (most >= 0) for (int i = 0; i < n; i++) most = Math.max(most, Math.min(32767, Math.abs(v[i]))); }

    private static final class Sound extends Side implements Runnable {
        private static final sun.misc.Unsafe mem = sun.misc.Unsafe.getUnsafe();
        private final AudioRecord a; private final Tones by; private final int rate, ch, bits;
        private long e; private Thread t; private boolean on, last, closed;
        /** Moments since it went on the last time, when that was, and packets that came out; each of them stands for `by.each` moments */
        private long n, base, packets; private final ArrayDeque<long[]> from = new ArrayDeque<>(); private long all;
        Sound(Recorder of, AudioRecord a, Tones by, int rate, int ch, int bits) { super(of); this.a = a; this.by = by; this.rate = rate; this.ch = ch; this.bits = bits; }
        boolean begin() {
            e = Tones.open(by == Tones.OPUS, rate, ch, bits);
            if (e == 0) return false;
            Map<String, Object> f = new HashMap<>();
            f.put(MediaFormat.KEY_MIME, by.mime); f.put(MediaFormat.KEY_SAMPLE_RATE, rate); f.put(MediaFormat.KEY_CHANNEL_COUNT, ch); f.put(MediaFormat.KEY_BIT_RATE, bits); f.put("csd-0", ByteBuffer.wrap(Tones.setup(e)));
            of.format(this, f);
            if (!go()) return false;
            t = new Thread(null, this, "recorder", 256 << 10); t.setDaemon(true); t.start();
            return true;
        }
        private boolean go() { a.startRecording(); if (a.getRecordingState() != AudioRecord.RECORDSTATE_RECORDING) return false; long now = Math.max(0, of.clock()); synchronized (this) { from.add(new long[] { all, now }); on = true; notifyAll(); } return true; }
        void pause() { synchronized (this) { on = false; } a.stop(); }
        void resume() { go(); }
        void end() {
            synchronized (this) { last = true; on = false; notifyAll(); }
            a.stop();
            boolean hit = false;
            while (t != null && t.isAlive()) try { t.join(); } catch (InterruptedException x) { hit = true; }
            if (hit) Thread.currentThread().interrupt();
        }
        void close() { if (closed) return; closed = true; end(); if (e != 0) Tones.close(e); e = 0; a.release(); }
        @Override public void run() {
            android.os.Process.setThreadPriority(-16);
            short[] v = new short[1024 * ch];
            long p = mem.allocateMemory(v.length * 2);
            ByteBuffer out = ByteBuffer.allocateDirect(2048 * ch).order(ByteOrder.nativeOrder()); long at = ((sun.nio.ch.DirectBuffer) out).address();
            while (true) {
                int k = a.read(v, 0, v.length);
                boolean end = false;
                // (0 while nothing is recorded: what was there before has been read by then)
                if (k <= 0) synchronized (this) { if (last) end = true; else if (!on) { try { wait(); } catch (InterruptedException x) { } continue; } }
                if (k > 0) { of.loud(v, k); for (int i = 0; i < k; i++) mem.putShort(p + 2 * i, v[i]); synchronized (this) { all += k / ch; } } else if (!end) { try { Thread.sleep(5); } catch (InterruptedException x) { } continue; }
                for (int c = Tones.push(e, p, Math.max(k, 0) * 2, false, end); c > 0; c--, packets++) {
                    int size = Tones.size(e); Tones.take(e, at);
                    out.limit(size).position(0);
                    of.sample(this, out, when(packets * by.each(rate)), MediaCodec.BUFFER_FLAG_KEY_FRAME);
                }
                if (end) break;
            }
            mem.freeMemory(p);
        }
        private synchronized long when(long moment) { while (from.size() > 1) { long[] a = from.poll(); if (from.peek()[0] > moment) { from.addFirst(a); break; } } long[] a = from.peek(); return a[1] + (moment - a[0]) * 1000000 / rate; }
    }

    // ---- pictures ----
    private static final class Film extends Side implements Runnable {
        private static final sun.misc.Unsafe mem = sun.misc.Unsafe.getUnsafe();
        final long window; private final boolean mine; private final Map<String, Object> as; private final int fps;
        /** Of pictures that are taken faster or slower than they are shown: how many a second. 0: as they come */
        private final double taken;
        private long e; private Thread t; private Surface shown; private volatile boolean on, last; private boolean closed;
        Film(Recorder of, Map<String, Object> f, Surface given) {
            super(of); as = f; new Avc().check(f);
            int w = Encoder.num(f, MediaFormat.KEY_WIDTH, 0), h = Encoder.num(f, MediaFormat.KEY_HEIGHT, 0); fps = Encoder.num(f, MediaFormat.KEY_FRAME_RATE, 30);
            double c = 0; try { if (of.num("time-lapse-enable", 0) != 0) c = Double.parseDouble(of.set.getOrDefault("time-lapse-fps", "0")); } catch (NumberFormatException x) { }
            taken = c > 0 && c != fps ? c : 0;
            window = given == null ? Avc.window(w, h) : Avc.adopt(given, w, h); mine = given == null;
            if (window == 0) throw new IllegalArgumentException("not a surface of createPersistentInputSurface()");
        }
        boolean begin() {
            int w = Encoder.num(as, MediaFormat.KEY_WIDTH, 0), h = Encoder.num(as, MediaFormat.KEY_HEIGHT, 0), gap = Encoder.num(as, MediaFormat.KEY_I_FRAME_INTERVAL, 1);
            e = Avc.open(w, h, Encoder.num(as, MediaFormat.KEY_BIT_RATE, 0), fps * 1000, gap < 0 ? 0 : Math.max(1, gap * fps), false, -1, -1, true, false);
            if (e == 0) return false;
            on = true;
            t = new Thread(null, this, "recorder", 256 << 10); t.setDaemon(true); t.start();
            if (of.eye != MediaRecorder.VideoSource.SURFACE) try {
                if (of.seen != null) Shutter.setPreviewSurface(of.camera, of.seen);
                Shutter.show(of.camera, shown = Avc.surface(window), w, h, fps);
            } catch (RuntimeException x) { android.util.Log.e("MediaRecorder", "the camera", x); return false; }
            return true;
        }
        void pause() { on = false; }
        void resume() { on = true; }
        void end() {
            if (shown != null) { Shutter.leave(of.camera, shown); shown.release(); shown = null; }
            last = true; Avc.stir(window);
            boolean hit = false;
            while (t != null && t.isAlive()) try { t.join(); } catch (InterruptedException x) { hit = true; }
            if (hit) Thread.currentThread().interrupt();
        }
        void close() { if (closed) return; closed = true; end(); if (e != 0) Avc.close(e); e = 0; Avc.leave(window, mine); }
        @Override public void run() {
            android.os.Process.setThreadPriority(-8);
            long before = -1, room = 0, at = 0;
            while (true) {
                boolean stop = last;
                long ns = Avc.pull(window, e, stop ? 0 : 1000), now = System.nanoTime();
                if (ns == Long.MIN_VALUE) { if (stop) break; continue; }
                // times that do not count like the clock of the device say nothing about when that was
                long us = of.clock(Math.abs(ns - now) > 5_000_000_000L ? now : ns);
                if (!on || us < 0) continue;
                if (taken > 0) { us = (long) (us * taken / fps); if (before >= 0 && us - before < 900000 / fps) continue; }
                if (us <= before) us = before + 1;
                before = us;
                Avc.begin(e, us, false);
                while (!Avc.work(e, 150)) { }
                int n = Avc.finish(e);
                if (f == null) { int[] c = Avc.colours(e); as.put("csd-0", ByteBuffer.wrap(Avc.sets(e, 0))); as.put("csd-1", ByteBuffer.wrap(Avc.sets(e, 1))); as.put(MediaFormat.KEY_COLOR_RANGE, c[0] != 0 ? 1 : 2); as.put(MediaFormat.KEY_COLOR_STANDARD, c[1] != 0 ? 1 : 4); as.put(MediaFormat.KEY_COLOR_TRANSFER, 3); of.format(this, as); }
                if (n > room) { if (at != 0) mem.freeMemory(at); room = n * 3 / 2; at = mem.allocateMemory(room); }
                boolean key = Avc.take(e, at);
                of.sample(this, Codec.view(at, n), us, key ? MediaCodec.BUFFER_FLAG_KEY_FRAME : 0);
            }
            if (at != 0) mem.freeMemory(at);
        }
    }
    static int getPortId(AudioRecord a) { return a == null ? 0 : a.getPortId(); }
    static int native_getPortId(MediaRecorder r) { AudioRecord a = of(r).mic; if (a == null) throw new IllegalStateException(); return getPortId(a); }
    static int native_getRoutedDeviceId(MediaRecorder r) { AudioRecord a = of(r).mic; return a != null && a.getRecordingState() == AudioRecord.RECORDSTATE_RECORDING ? 2 : 0; }
    static PersistableBundle native_getMetrics(MediaRecorder r) { return new PersistableBundle(); }
}
