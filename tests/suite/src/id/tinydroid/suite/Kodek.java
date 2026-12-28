package id.tinydroid.suite;

import android.graphics.*;
import android.media.*;
import android.media.MediaCodecInfo.CodecCapabilities;
import android.media.MediaCodecInfo.CodecProfileLevel;
import android.opengl.*;
import android.os.*;
import android.view.Surface;
import java.io.*;
import java.nio.*;
import java.util.*;
import java.util.concurrent.*;

/** The encoder for video. A test picture has four quarters: what comes out of a decoder has to have the same colours in the same places at the same time. */
class Kodek {
    static final int W = 320, H = 240;
    static final int[] C = { 0xffff0000, 0xff00ff00, 0xff0000ff, 0xffffffff, 0xff808080, 0xffffff00, 0xff00ffff, 0xff202020 };
    static void eq(Object a, Object b) { Suite.eq(a, b); }
    static native int ndk();
    interface Do { void run() throws Exception; }
    static void fails(Class<?> c, Do x) throws Exception { try { x.run(); } catch (Exception e) { if (c.isInstance(e)) return; throw e; } throw new AssertionError("no " + c.getSimpleName()); }
    /** The colour of a quarter (0 left above, 1 right above, 2 left below, 3 right below) of picture `n` */
    static int color(int n, int quarter) { return C[(n * 3 + quarter) % C.length]; }
    static MediaFormat format(int w, int h, int color, int rate, int fps, int every) { MediaFormat f = MediaFormat.createVideoFormat("video/avc", w, h); f.setInteger(MediaFormat.KEY_COLOR_FORMAT, color); f.setInteger(MediaFormat.KEY_BIT_RATE, rate); f.setInteger(MediaFormat.KEY_FRAME_RATE, fps); f.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, every); return f; }
    static MediaCodec encoder(MediaFormat f) throws Exception { MediaCodec c = MediaCodec.createEncoderByType("video/avc"); c.configure(f, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE); return c; }

    /** What came out of an encoder */
    static class Film {
        MediaFormat f; List<byte[]> d = new ArrayList<>(); List<MediaCodec.BufferInfo> i = new ArrayList<>(); byte[] setup; boolean end;
        /** Take what there is, for so many ms. True after the end */
        boolean take(MediaCodec c, int ms) {
            MediaCodec.BufferInfo b = new MediaCodec.BufferInfo();
            while (!end) {
                int k = c.dequeueOutputBuffer(b, ms * 1000);
                if (k == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) { eq(f, null); f = c.getOutputFormat(); continue; }
                if (k < 0) return false;
                add(c, k, b);
                b = new MediaCodec.BufferInfo();
            }
            return true;
        }
        void add(MediaCodec c, int k, MediaCodec.BufferInfo b) {
            byte[] x = new byte[b.size]; ByteBuffer o = c.getOutputBuffer(k); if (b.size > 0) o.get(x); c.releaseOutputBuffer(k, false);
            if ((b.flags & MediaCodec.BUFFER_FLAG_CODEC_CONFIG) != 0) { eq(d.size(), 0); setup = x; return; }
            if ((b.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) end = true;
            if (b.size > 0) { d.add(x); i.add(b); }
        }
        String keys() { StringBuilder s = new StringBuilder(); for (MediaCodec.BufferInfo b : i) s.append((b.flags & MediaCodec.BUFFER_FLAG_KEY_FRAME) != 0 ? 'K' : '.'); return s.toString(); }
        /** Decode it again; for each picture its time in us and the colours in the middle of its four quarters */
        List<int[]> look() throws Exception {
            MediaCodec c = MediaCodec.createDecoderByType("video/avc"); int w = f.getInteger(MediaFormat.KEY_WIDTH), h = f.getInteger(MediaFormat.KEY_HEIGHT); ImageReader r = ImageReader.newInstance(w, h, ImageFormat.PRIVATE, 3, android.hardware.HardwareBuffer.USAGE_GPU_SAMPLED_IMAGE);
            c.configure(f, r.getSurface(), null, 0); c.start(); List<int[]> l = new ArrayList<>(); MediaCodec.BufferInfo b = new MediaCodec.BufferInfo();
            for (int in = 0; ; ) {
                if (in <= d.size()) { int k = c.dequeueInputBuffer(1000); if (k >= 0) { if (in < d.size()) { c.getInputBuffer(k).put(d.get(in)); c.queueInputBuffer(k, 0, d.get(in).length, i.get(in).presentationTimeUs, 0); } else c.queueInputBuffer(k, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM); in++; } }
                int k = c.dequeueOutputBuffer(b, 1000); if (k < 0) continue; boolean last = (b.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0; c.releaseOutputBuffer(k, b.size > 0);
                if (b.size > 0) try (Image i = Pembaca.next(r)) { l.add(quarters(i, (int) b.presentationTimeUs)); }
                if (last) break;
            }
            c.release(); r.close(); return l;
        }
    }
    static int[] quarters(Image i, int us) {
        android.hardware.HardwareBuffer q = i.getHardwareBuffer(); Bitmap m = Bitmap.wrapHardwareBuffer(q, null).copy(Bitmap.Config.ARGB_8888, false); q.close(); int w = m.getWidth(), h = m.getHeight();
        return new int[] { us, m.getPixel(w / 4, h / 4), m.getPixel(w * 3 / 4, h / 4), m.getPixel(w / 4, h * 3 / 4), m.getPixel(w * 3 / 4, h * 3 / 4) };
    }
    static void same(int[] got, int n, long us) { if (us >= 0) eq((long) got[0], us); for (int k = 0; k < 4; k++) Gambar.near(got[1 + k], color(n, k), 14); }
    static void check(Film m, int n, long every) throws Exception { List<int[]> l = m.look(); eq(l.size(), n); for (int k = 0; k < n; k++) same(l.get(k), k, k * every); }

    /** YCbCr as BT.601 has it for the colours of a test picture */
    static int[] yuv(int c) { double r = c >> 16 & 255, g = c >> 8 & 255, b = c & 255; return new int[] { (int) Math.round(16 + .257 * r + .504 * g + .098 * b), (int) Math.round(128 - .148 * r - .291 * g + .439 * b), (int) Math.round(128 + .439 * r - .368 * g - .071 * b) }; }
    static void paint(Image i, int n) { Image.Plane[] p = i.getPlanes(); eq(p.length, 3); for (int k = 0; k < 3; k++) { int s = k > 0 ? 1 : 0, w = i.getWidth() >> s, h = i.getHeight() >> s; ByteBuffer b = p[k].getBuffer(); for (int q = 0; q < 4; q++) { byte v = (byte) yuv(color(n, q))[k]; byte[] row = new byte[w / 2]; Arrays.fill(row, v);
        for (int y = q / 2 * h / 2; y < (q / 2 + 1) * h / 2; y++) { int o = y * p[k].getRowStride() + q % 2 * w / 2 * p[k].getPixelStride(); if (p[k].getPixelStride() == 1) { b.position(o); b.put(row); } else for (int x = 0; x < w / 2; x++) b.put(o + x * p[k].getPixelStride(), v); } } } }
    static byte[] bytes(int n, boolean turns, int line, int high) {
        byte[] d = new byte[line * high * 3 / 2];
        for (int y = 0; y < H; y++) for (int q = 0; q < 2; q++) { int[] v = yuv(color(n, y * 2 / H * 2 + q)); Arrays.fill(d, y * line + q * W / 2, y * line + (q + 1) * W / 2, (byte) v[0]); if (y % 2 == 0) { int c = line * high; if (turns) for (int x = q * W / 4; x < (q + 1) * W / 4; x++) { d[c + y / 2 * line + x * 2] = (byte) v[1]; d[c + y / 2 * line + x * 2 + 1] = (byte) v[2]; }
            else for (int k = 0; k < 2; k++) { int o = c + k * line / 2 * high / 2 + y / 2 * line / 2; Arrays.fill(d, o + q * W / 4, o + (q + 1) * W / 4, (byte) v[1 + k]); } } }
        return d;
    }
    /** Put it into the encoder's next buffer and take what is ready meanwhile */
    static void put(MediaCodec c, Film m, byte[] d, long us, int flags) { int k; while ((k = c.dequeueInputBuffer(10000)) < 0) m.take(c, 0); if (d != null) { ByteBuffer b = c.getInputBuffer(k); b.clear(); b.put(d); } c.queueInputBuffer(k, 0, d == null ? 0 : d.length, us, flags); m.take(c, 0); }
    /** With OpenGL, the lower left corner first */
    static void draw(EGLSurface e, int n, long ns) {
        GLES20.glViewport(0, 0, W, H); GLES20.glEnable(GLES20.GL_SCISSOR_TEST);
        for (int q = 0; q < 4; q++) { int c = color(n, q); GLES20.glScissor(q % 2 * W / 2, (1 - q / 2) * H / 2, W / 2, H / 2); GLES20.glClearColor((c >> 16 & 255) / 255f, (c >> 8 & 255) / 255f, (c & 255) / 255f, 1); GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT); }
        GLES20.glDisable(GLES20.GL_SCISSOR_TEST); if (ns >= 0) eq(EGLExt.eglPresentationTimeANDROID(Gl.d, e, ns), true); eq(EGL14.eglSwapBuffers(Gl.d, e), true);
    }
    static EGLSurface window(Surface s) { Gl.open(2); EGLSurface e = EGL14.eglCreateWindowSurface(Gl.d, Gl.f, s, new int[] { EGL14.EGL_NONE }, 0); eq(EGL14.eglMakeCurrent(Gl.d, e, e, Gl.c), true); return e; }
    static void over(EGLSurface e) { EGL14.eglMakeCurrent(Gl.d, Gl.p, Gl.p, Gl.c); EGL14.eglDestroySurface(Gl.d, e); Gl.close(); }
    static void draw(Surface s, int n) { Canvas k = s.lockCanvas(null); Paint p = new Paint(); int w = k.getWidth(), h = k.getHeight(); for (int q = 0; q < 4; q++) { p.setColor(color(n, q)); k.drawRect(q % 2 * w / 2, q / 2 * h / 2, (q % 2 + 1) * w / 2, (q / 2 + 1) * h / 2, p); } s.unlockCanvasAndPost(k); }
    /** Ten pictures drawn with OpenGL, 40 ms apart */
    static Film drawn() throws Exception {
        MediaCodec c = encoder(format(W, H, CodecCapabilities.COLOR_FormatSurface, 1000000, 25, 1)); Surface s = c.createInputSurface(); c.start(); EGLSurface e = window(s); Film m = new Film();
        for (int n = 0; n < 10; n++) { draw(e, n, n * 40000000L); m.take(c, 0); }
        c.signalEndOfInputStream(); for (int k = 0; !m.take(c, 100); k++) eq(k < 50, true);
        over(e); c.stop(); c.release(); s.release(); return m;
    }

    static void all(Suite s) {
        s.test("encoder: what it can do", () -> {
            MediaFormat f = format(1280, 720, CodecCapabilities.COLOR_FormatSurface, 4000000, 30, 1); String name = new MediaCodecList(MediaCodecList.REGULAR_CODECS).findEncoderForFormat(f); eq(name != null, true); MediaCodec c = MediaCodec.createByCodecName(name); MediaCodecInfo i = c.getCodecInfo(); eq(i.isEncoder(), true);
            CodecCapabilities a = i.getCapabilitiesForType("video/avc"); MediaCodecInfo.VideoCapabilities v = a.getVideoCapabilities(); eq(v.areSizeAndRateSupported(1920, 1080, 30), true); eq(v.areSizeAndRateSupported(1080, 1920, 30), true); eq(v.isSizeSupported(3840, 2160), false); eq(v.getBitrateRange().contains(8000000), true);
            eq(a.getEncoderCapabilities().isBitrateModeSupported(MediaCodecInfo.EncoderCapabilities.BITRATE_MODE_CBR), true); boolean plain = false; for (CodecProfileLevel l : a.profileLevels) plain |= l.profile == CodecProfileLevel.AVCProfileBaseline; eq(plain, true);
            List<Integer> l = new ArrayList<>(); for (int x : a.colorFormats) l.add(x); eq(l.containsAll(Arrays.asList(CodecCapabilities.COLOR_FormatSurface, CodecCapabilities.COLOR_FormatYUV420Flexible, CodecCapabilities.COLOR_FormatYUV420Planar, CodecCapabilities.COLOR_FormatYUV420SemiPlanar)), true);
            // what makes no sense
            fails(IllegalArgumentException.class, () -> c.configure(f, null, null, 0)); fails(IllegalArgumentException.class, () -> c.configure(format(9999, 720, CodecCapabilities.COLOR_FormatSurface, 4000000, 30, 1), null, null, 1)); fails(IllegalArgumentException.class, () -> c.configure(MediaFormat.createVideoFormat("video/avc", 1280, 720), null, null, 1));
            fails(IllegalStateException.class, () -> c.createInputSurface()); c.configure(format(W, H, CodecCapabilities.COLOR_FormatYUV420Flexible, 1000000, 30, 1), null, null, 1); fails(IllegalStateException.class, () -> c.createInputSurface()); c.release();
            try { MediaCodec.createEncoderByType("video/hevc"); throw new AssertionError("H.265"); } catch (IOException | IllegalArgumentException e) { }
        });
        s.test("encoder: pictures in buffers", () -> {
            for (int color : new int[] { CodecCapabilities.COLOR_FormatYUV420Planar, CodecCapabilities.COLOR_FormatYUV420SemiPlanar, CodecCapabilities.COLOR_FormatYUV420Flexible }) {
                MediaCodec c = encoder(format(W, H, color, 1000000, 30, 5)); c.start(); Film m = new Film(); MediaFormat in = c.getInputFormat(); boolean any = color == CodecCapabilities.COLOR_FormatYUV420Flexible; boolean turns = in.getInteger(MediaFormat.KEY_COLOR_FORMAT) == CodecCapabilities.COLOR_FormatYUV420SemiPlanar; if (!any) eq(in.getInteger(MediaFormat.KEY_COLOR_FORMAT), color);
                int line = in.getInteger(MediaFormat.KEY_STRIDE), high = in.getInteger(MediaFormat.KEY_SLICE_HEIGHT);
                for (int n = 0; n < 10; n++) {
                    if (n == 6) { Bundle b = new Bundle(); b.putInt(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0); while (m.d.size() < 6) m.take(c, 10); c.setParameters(b); }
                    if (any && n % 2 == 0) { int k; while ((k = c.dequeueInputBuffer(10000)) < 0) m.take(c, 0); Image i = c.getInputImage(k); eq(i.getWidth() + "x" + i.getHeight() + " " + i.getFormat(), W + "x" + H + " 35"); paint(i, n); c.queueInputBuffer(k, 0, line * high * 3 / 2, n * 33333, 0); }
                    else put(c, m, bytes(n, turns, line, high), n * 33333, 0);
                }
                put(c, m, null, 333333, MediaCodec.BUFFER_FLAG_END_OF_STREAM); for (int k = 0; !m.take(c, 100); k++) eq(k < 50, true);
                eq(m.keys(), "K.....K..."); eq(m.f.getString(MediaFormat.KEY_MIME) + " " + m.f.getInteger(MediaFormat.KEY_WIDTH), "video/avc " + W); ByteBuffer a = m.f.getByteBuffer("csd-0"), b = m.f.getByteBuffer("csd-1"); eq(a.get(4) & 31, 7); eq(b.get(4) & 31, 8); eq(m.setup.length, a.remaining() + b.remaining()); check(m, 10, 33333); c.release();
            }
        });
        s.test("encoder: drawn with OpenGL", () -> { Film m = drawn(); eq(m.keys(), "K........."); check(m, 10, 40000); });
        s.test("encoder: drawn on a canvas", () -> {
            // one surface for two encoders, one after the other, the second one with callbacks; the second one has another size than the canvas before it
            Surface p = MediaCodec.createPersistentInputSurface(); eq(p.isValid(), true);
            for (int k = 0; k < 2; k++) {
                MediaCodec c = MediaCodec.createEncoderByType("video/avc"); Film m = new Film(); HandlerThread h = new HandlerThread("kodek"); h.start(); Semaphore over = new Semaphore(0); String[] bad = { null };
                if (k == 1) c.setCallback(new MediaCodec.Callback() {
                    @Override public void onInputBufferAvailable(MediaCodec c, int i) { bad[0] = "an input buffer"; }
                    @Override public void onOutputBufferAvailable(MediaCodec c, int i, MediaCodec.BufferInfo b) { m.add(c, i, b); if (m.end) over.release(); }
                    @Override public void onError(MediaCodec c, MediaCodec.CodecException e) { bad[0] = "" + e; over.release(); }
                    @Override public void onOutputFormatChanged(MediaCodec c, MediaFormat f) { m.f = f; }
                }, new Handler(h.getLooper()));
                MediaFormat f = format(W >> k, H >> k, CodecCapabilities.COLOR_FormatSurface, 1000000, 30, 5); c.configure(f, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE); c.setInputSurface(p); c.start(); long before = System.nanoTime() / 1000;
                for (int n = 0; n < 5; n++) { draw(p, n); if (k == 0) m.take(c, 0); Thread.sleep(5); }
                c.signalEndOfInputStream(); if (k == 1) eq(over.tryAcquire(5, TimeUnit.SECONDS), true); else for (int j = 0; !m.take(c, 100); j++) eq(j < 50, true); eq(bad[0], null);
                eq(m.d.size(), 5); long t = before; for (MediaCodec.BufferInfo b : m.i) { eq(b.presentationTimeUs > t, true); t = b.presentationTimeUs; } eq(t <= System.nanoTime() / 1000, true);
                List<int[]> l = m.look(); eq(l.size(), 5); for (int n = 0; n < 5; n++) same(l.get(n), n, -1); c.stop(); c.release(); h.quit();
            }
            p.release();
            // where nothing changes the last picture comes once more
            MediaFormat f = format(W, H, CodecCapabilities.COLOR_FormatSurface, 1000000, 30, 5); f.setLong(MediaFormat.KEY_REPEAT_PREVIOUS_FRAME_AFTER, 50000); MediaCodec c = encoder(f); Surface q = c.createInputSurface(); c.start(); Film m = new Film(); draw(q, 1); for (long e = System.nanoTime() + 5000000000L; m.d.size() < 4 && System.nanoTime() < e; ) m.take(c, 20); eq(m.d.size() >= 4, true); same(m.look().get(3), 1, -1);
            // stopping does not wait for a picture that does not come, and the surface is gone after that
            long b = System.nanoTime(); c.stop(); Suite.within(b, 500, "stop"); c.release(); eq(q.isValid(), false); q.release();
        });
        s.test("encoder: fed by a decoder", () -> {
            Film m = new Film(); MediaCodec[] d = { null }; MediaCodec c = encoder(format(64, 48, CodecCapabilities.COLOR_FormatSurface, 500000, 10, 1)); Surface p = c.createInputSurface(); c.start(); int n = Pembaca.play(s, p, d, (k, us) -> m.take(c, 0)); c.signalEndOfInputStream(); for (int k = 0; !m.take(c, 100); k++) eq(k < 50, true); c.release();
            eq(n, 10); eq(m.d.size(), 10); for (int k = 0; k < 10; k++) eq(m.i.get(k).presentationTimeUs, k * 100000L); eq(m.look().size(), 10);
        });
        s.test("encoder: the bit rate", () -> {
            MediaFormat f = format(W, H, CodecCapabilities.COLOR_FormatYUV420Planar, 300000, 30, 10); f.setInteger(MediaFormat.KEY_BITRATE_MODE, MediaCodecInfo.EncoderCapabilities.BITRATE_MODE_CBR); MediaCodec c = encoder(f); c.start(); Film m = new Film(); Random r = new Random(1); byte[] d = new byte[W * H * 3 / 2]; int[] sum = new int[2];
            for (int n = 0; n < 90; n++) { for (int i = 0; i < W * H; i += 4) { int v = r.nextInt(); if (n % 3 == 0) d[i] = d[i + 1] = d[i + 2] = d[i + 3] = (byte) (128 + (v & 31)); } if (n == 45) { while (m.d.size() < 45) m.take(c, 10); Bundle b = new Bundle(); b.putInt(MediaCodec.PARAMETER_KEY_VIDEO_BITRATE, 900000); c.setParameters(b); } put(c, m, d, n * 33333, n == 89 ? MediaCodec.BUFFER_FLAG_END_OF_STREAM : 0); }
            for (int k = 0; !m.take(c, 100); k++) eq(k < 50, true); c.release(); eq(m.d.size(), 90); for (int n = 0; n < 90; n++) if (n % 45 >= 15) sum[n / 45] += m.d.get(n).length * 8 / 1000; if (sum[0] > 400 || sum[1] < 600 || sum[1] > 1200) throw new AssertionError("in a second: " + sum[0] + " and " + sum[1] + " kbit");
        });
        if (Kodek.class.getClassLoader().getResource("lib/arm64-v8a/libmedia_uji.so") != null) s.test("encoder: by native code", () -> { System.loadLibrary("media_uji"); eq(ndk(), 0); });
        s.test("a film in a file", () -> {
            Film m = drawn(); File f = new File(s.getFilesDir(), "gambar.mp4"); MediaMuxer x = new MediaMuxer(f.getPath(), MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4); int t = x.addTrack(m.f); x.start(); for (int n = 0; n < 10; n++) x.writeSampleData(t, ByteBuffer.wrap(m.d.get(n)), m.i.get(n)); x.stop(); x.release();
            List<int[]> l = play(f, W, H); eq(l.size() >= 5, true); same(l.get(0), 0, -1); same(l.get(l.size() - 1), 9, -1); f.delete();
        });
        s.test("recording what is drawn", () -> {
            Rekam.may(s);
            for (int kind = 0; kind < 2; kind++) {
                File f = new File(s.getFilesDir(), "rekam.mp4"); MediaRecorder r = new MediaRecorder(); fails(IllegalStateException.class, () -> r.getSurface()); if (kind == 0) r.setAudioSource(MediaRecorder.AudioSource.MIC); r.setVideoSource(MediaRecorder.VideoSource.SURFACE); r.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4); r.setOutputFile(f); r.setVideoEncodingBitRate(1000000); r.setVideoFrameRate(25); r.setVideoSize(W, H); r.setVideoEncoder(MediaRecorder.VideoEncoder.H264);
                if (kind == 0) { r.setAudioEncoder(MediaRecorder.AudioEncoder.AAC); r.setAudioSamplingRate(44100); r.setAudioEncodingBitRate(96000); } Surface own = kind == 1 ? MediaCodec.createPersistentInputSurface() : null; if (own != null) r.setInputSurface(own); r.prepare(); Surface p = own != null ? own : r.getSurface(); draw(p, 7); r.start();
                // (the second kind stands still for a while in between)
                for (int n = 0; n < 16; n++) { if (kind == 1 && n == 8) { r.pause(); Thread.sleep(400); r.resume(); } draw(p, n / 8); Thread.sleep(40); } r.stop(); r.release(); if (own != null) { eq(own.isValid(), true); own.release(); }
                MediaMetadataRetriever i = new MediaMetadataRetriever(); i.setDataSource(f.getPath()); eq(i.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH) + "x" + i.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT), W + "x" + H); eq(i.extractMetadata(MediaMetadataRetriever.METADATA_KEY_HAS_AUDIO) != null, kind == 0); Suara.near(Long.parseLong(i.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)), 680, 330); i.release();
                List<int[]> l = play(f, W, H); eq(l.size() >= 5, true); same(l.get(0), 0, -1); same(l.get(l.size() - 1), 1, -1); f.delete();
            }
            // half as many pictures a second as they are shown: it is over in half of the time
            File f = new File(s.getFilesDir(), "cepat.mp4"); MediaRecorder r = new MediaRecorder(); r.setVideoSource(MediaRecorder.VideoSource.SURFACE); r.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4); r.setOutputFile(f); r.setVideoFrameRate(20); r.setCaptureRate(10); r.setVideoSize(W, H); r.setVideoEncoder(MediaRecorder.VideoEncoder.DEFAULT); r.prepare(); Surface p = r.getSurface(); r.start(); for (int n = 0; n < 16; n++) { draw(p, n); Thread.sleep(50); } r.stop(); r.release();
            MediaExtractor e = new MediaExtractor(); e.setDataSource(f.getPath()); e.selectTrack(0); int n = 0; long last = 0; do { n++; last = e.getSampleTime(); } while (e.advance()); e.release(); f.delete(); if (n < 5 || n > 9 || last < 250000 || last > 600000) throw new AssertionError(n + " pictures until " + last);
            // without a camera there is nothing to record
            MediaRecorder o = new MediaRecorder(); o.setVideoSource(MediaRecorder.VideoSource.CAMERA); o.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4); o.setOutputFile(new File(s.getFilesDir(), "x")); o.setVideoEncoder(MediaRecorder.VideoEncoder.H264); fails(IOException.class, () -> o.prepare()); o.release();
        });
    }
    /** What MediaPlayer shows of it */
    static List<int[]> play(File f, int w, int h) throws Exception {
        ImageReader r = ImageReader.newInstance(w, h, ImageFormat.PRIVATE, 3, android.hardware.HardwareBuffer.USAGE_GPU_SAMPLED_IMAGE); HandlerThread t = new HandlerThread("film"); t.start(); Semaphore over = new Semaphore(0); String[] bad = { null }; List<int[]> l = new ArrayList<>();
        r.setOnImageAvailableListener(x -> { try (Image i = x.acquireNextImage()) { if (i != null) synchronized (l) { l.add(quarters(i, 0)); } } }, new Handler(t.getLooper()));
        MediaPlayer p = new MediaPlayer(); p.setDataSource(f.getPath()); p.setSurface(r.getSurface()); p.setOnCompletionListener(x -> over.release()); p.setOnErrorListener((x, a, b) -> { bad[0] = a + " " + b; over.release(); return true; }); p.prepare(); eq(p.getVideoWidth() + "x" + p.getVideoHeight(), w + "x" + h); p.start();
        // (completion is told on the main thread, or on this one if it has a looper)
        eq(over.tryAcquire(10, TimeUnit.SECONDS), true); eq(bad[0], null); p.release(); Thread.sleep(100); t.quitSafely(); t.join(); r.close(); return l;
    }
}
