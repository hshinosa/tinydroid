package id.tinydroid.suite;

import android.Manifest.permission;
import android.content.pm.PackageManager;
import android.media.*;
import android.os.*;
import java.io.*;
import java.nio.*;
import java.util.*;
import java.util.concurrent.*;

/** The microphone: what hears it says 440 Hz, a quarter as loud as can be (host/src/senses.rs). */
class Rekam {
    static void eq(Object a, Object b) { Suite.eq(a, b); }
    static void fails(Class<?> c, Callable<?> x) throws Exception { try { x.call(); } catch (Exception e) { if (c.isInstance(e)) return; throw e; } throw new AssertionError("no " + c.getSimpleName()); }
    static native int rekam(int allowed);
    static void may(Suite s) throws Exception { if (s.checkSelfPermission(permission.RECORD_AUDIO) != 0) eq(Buku.ask(s, Buku.want(s, permission.RECORD_AUDIO), "Allow"), "7[0]"); }
    static AudioRecord open(int rate, int mask, int enc) { AudioRecord r = new AudioRecord(MediaRecorder.AudioSource.MIC, rate, mask, enc, AudioRecord.getMinBufferSize(rate, mask, enc) * 2); eq(r.getState(), AudioRecord.STATE_INITIALIZED); return r; }
    static byte[] bytes(short[] v, int n) { ByteBuffer b = ByteBuffer.allocate(n * 2).order(ByteOrder.LITTLE_ENDIAN); b.asShortBuffer().put(v, 0, n); return b.array(); }
    static int most(short[] v) { int m = 0; for (short x : v) m = Math.max(m, Math.abs(x)); return m; }
    /** All samples of the first track, and how long the file says that it is */
    static byte[] decode(File f, int[] about) throws Exception { return decode(f, 1, about); }
    /** That of the sound, if there are pictures as well */
    static byte[] decode(File f, int tracks, int[] about) throws Exception {
        MediaExtractor e = new MediaExtractor(); e.setDataSource(f.getPath()); eq(e.getTrackCount(), tracks); int t = 0; while (!e.getTrackFormat(t).getString(MediaFormat.KEY_MIME).startsWith("audio/")) t++; MediaFormat m = e.getTrackFormat(t); e.selectTrack(t);
        MediaCodec c = MediaCodec.createDecoderByType(m.getString(MediaFormat.KEY_MIME)); c.configure(m, null, null, 0); c.start(); ByteArrayOutputStream o = new ByteArrayOutputStream(); MediaCodec.BufferInfo b = new MediaCodec.BufferInfo(); boolean in = true; long last = 0;
        for (long end = System.nanoTime() + 5_000_000_000L; System.nanoTime() < end; ) {
            if (in) { int i = c.dequeueInputBuffer(10000); if (i >= 0) { int n = e.readSampleData(c.getInputBuffer(i), 0); if (n >= 0) { eq(e.getSampleTime() >= last, true); last = e.getSampleTime(); c.queueInputBuffer(i, 0, n, last, 0); e.advance(); } else { c.queueInputBuffer(i, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM); in = false; } } }
            int i = c.dequeueOutputBuffer(b, 10000); if (i < 0) continue; byte[] x = new byte[b.size]; c.getOutputBuffer(i).get(x); o.write(x); c.releaseOutputBuffer(i, false); if ((b.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) break;
        }
        about[0] = m.getInteger(MediaFormat.KEY_SAMPLE_RATE); about[1] = m.getInteger(MediaFormat.KEY_CHANNEL_COUNT); about[2] = (int) (last / 1000); c.release(); e.release(); return o.toByteArray();
    }

    static void all(Suite s) {
        System.loadLibrary("rekam");
        if (Suite.prop("debug.senses").equals("0")) s.test("no microphone and no camera", () -> { PackageManager p = s.getPackageManager(); eq(p.hasSystemFeature(PackageManager.FEATURE_MICROPHONE), false); eq(p.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY), false); eq(s.getSystemService(android.hardware.camera2.CameraManager.class).getCameraIdList().length, 0); });
        s.sense("recording, not allowed", () -> {
            eq(s.getPackageManager().hasSystemFeature(PackageManager.FEATURE_MICROPHONE), true);
            if (s.checkSelfPermission(permission.RECORD_AUDIO) == 0) return;
            AudioRecord r = new AudioRecord(MediaRecorder.AudioSource.MIC, 44100, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, 8192); eq(r.getState(), AudioRecord.STATE_UNINITIALIZED); fails(IllegalStateException.class, () -> { r.startRecording(); return 0; }); eq(r.read(new byte[100], 0, 100), AudioRecord.ERROR_INVALID_OPERATION); r.release();
            MediaRecorder m = new MediaRecorder(); fails(RuntimeException.class, () -> { m.setAudioSource(MediaRecorder.AudioSource.MIC); return 0; }); m.release();
            eq(rekam(0), 0);
        });
        s.sense("recording", () -> {
            may(s);
            int in1 = AudioFormat.CHANNEL_IN_MONO, in2 = AudioFormat.CHANNEL_IN_STEREO;
            int[][] kinds = { { 48000, in1, 2 }, { 44100, in2, 2 }, { 8000, in1, 2 }, { 16000, in1, 3 }, { 11025, in2, 3 }, { 48000, in2, 4 }, { 22050, in1, 4 }, { 96000, in1, 2 }, { 192000, in2, 2 } };
            // all at the same time: one microphone is enough for everybody
            AudioRecord[] l = new AudioRecord[kinds.length]; for (int i = 0; i < l.length; i++) { l[i] = open(kinds[i][0], kinds[i][1], kinds[i][2]); eq(l[i].getRecordingState(), AudioRecord.RECORDSTATE_STOPPED); }
            ExecutorService x = Executors.newCachedThreadPool(); List<Future<String>> got = new ArrayList<>();
            for (int i = 0; i < l.length; i++) { AudioRecord r = l[i]; int rate = kinds[i][0], ch = r.getChannelCount(), enc = kinds[i][2], n = rate / 10 * ch; got.add(x.submit(() -> {
                r.startRecording(); if (r.getRecordingState() != AudioRecord.RECORDSTATE_RECORDING) return "it does not begin"; short[] v = new short[n * 4]; long t = System.nanoTime();
                for (int k = 0; k < 4; k++) {
                    int c;
                    if (enc == 4) { float[] b = new float[n]; if (k % 2 == 0) c = r.read(b, 0, n, AudioRecord.READ_BLOCKING); else { ByteBuffer d = ByteBuffer.allocateDirect(n * 4).order(ByteOrder.nativeOrder()); c = r.read(d, n * 4) / 4; d.asFloatBuffer().get(b); } for (int j = 0; j < n; j++) v[k * n + j] = (short) (b[j] * 32767); }
                    else if (enc == 3) { byte[] b = new byte[n]; c = r.read(b, 0, n); for (int j = 0; j < n; j++) v[k * n + j] = (short) ((b[j] & 255) - 128 << 8); }
                    else if (k % 2 == 0) c = r.read(v, k * n, n); else { byte[] b = new byte[n * 2]; c = r.read(b, 0, n * 2) / 2; ByteBuffer.wrap(b).order(ByteOrder.LITTLE_ENDIAN).asShortBuffer().get(v, k * n, n); }
                    if (c != n) return "of " + n + " there were " + c;
                }
                long ms = (System.nanoTime() - t) / 1000000; r.stop(); if (r.getRecordingState() != AudioRecord.RECORDSTATE_STOPPED) return "it does not end"; if (ms < 330 || ms > 1500) return "0.4 s took " + ms + " ms"; int m = most(v); if (m < 7300 || m > 8300) return "loud: " + m;
                // (for 8 bits a tone of a quarter has 64 steps, and hardly crosses zero twice)
                return Suara.tones(bytes(v, v.length), ch, rate); })); }
            for (int i = 0; i < l.length; i++) { eq(got.get(i).get(10, TimeUnit.SECONDS), l[i].getChannelCount() == 2 ? "440 440" : "440"); l[i].release(); eq(l[i].getState(), AudioRecord.STATE_UNINITIALIZED); } x.shutdown();
            eq(AudioRecord.getMinBufferSize(48000, in1, 2) > 0, true); eq(AudioRecord.getMinBufferSize(3000, in1, 2), AudioRecord.ERROR_BAD_VALUE); fails(IllegalArgumentException.class, () -> new AudioRecord(1, 44100, in1, 2, 0));
            // what others say on the phone is nobody's business
            AudioRecord r = new AudioRecord(MediaRecorder.AudioSource.VOICE_CALL, 44100, in1, 2, 8192); eq(r.getState(), AudioRecord.STATE_UNINITIALIZED); r.release();
        });
        s.sense("recording without waiting, places and times", () -> {
            may(s);
            HandlerThread h = new HandlerThread("rekam"); h.start(); BlockingQueue<String> said = new LinkedBlockingQueue<>();
            AudioRecord r = new AudioRecord.Builder().setAudioSource(MediaRecorder.AudioSource.VOICE_RECOGNITION).setAudioFormat(new AudioFormat.Builder().setEncoding(2).setSampleRate(16000).setChannelMask(AudioFormat.CHANNEL_IN_MONO).build()).setBufferSizeInBytes(16000).build();
            eq(r.getBufferSizeInFrames(), 8000); eq(r.getAudioSessionId() > 0, true); eq(r.getRoutedDevice() == null, true);
            r.setRecordPositionUpdateListener(new AudioRecord.OnRecordPositionUpdateListener() { public void onMarkerReached(AudioRecord x) { said.add("marker"); } public void onPeriodicNotification(AudioRecord x) { said.add("period"); } }, new Handler(h.getLooper()));
            eq(r.setNotificationMarkerPosition(3000), 0); eq(r.getNotificationMarkerPosition(), 3000); eq(r.setPositionNotificationPeriod(1600), 0); eq(r.getPositionNotificationPeriod(), 1600);
            AudioTimestamp ts = new AudioTimestamp(); eq(r.getTimestamp(ts, AudioTimestamp.TIMEBASE_MONOTONIC), AudioRecord.ERROR_INVALID_OPERATION);
            short[] v = new short[16000]; eq(r.read(v, 0, 100, AudioRecord.READ_BLOCKING), 0);
            r.startRecording(); int n = r.read(v, 0, v.length, AudioRecord.READ_NON_BLOCKING); eq(n >= 0 && n < 1600, true); Thread.sleep(350); int k = r.read(v, 0, v.length, AudioRecord.READ_NON_BLOCKING); if (k < 4000 || k > 8000) throw new AssertionError("in 0.35 s there were " + k);
            eq(r.getTimestamp(ts, AudioTimestamp.TIMEBASE_MONOTONIC), 0); eq(ts.framePosition >= n + k, true); eq(Math.abs(System.nanoTime() - ts.nanoTime) < 200_000_000L, true); eq(r.getRoutedDevice().getType(), AudioDeviceInfo.TYPE_BUILTIN_MIC); eq(r.getActiveMicrophones().size() <= 1, true);
            for (int i = 0; i < 200 && (Collections.frequency(said, "period") < 2 || !said.contains("marker")); i++) Thread.sleep(10); eq(Collections.frequency(said, "marker"), 1); eq(Collections.frequency(said, "period") >= 2, true);
            // whoever does not come for a while finds what was there first, and no more than there is room for
            Thread.sleep(900); k = r.read(v, 0, v.length, AudioRecord.READ_NON_BLOCKING); eq(k >= 8000 && k < 12000, true); eq(Suara.tones(bytes(v, k), 1, 16000), "440");
            // somebody who waits comes back when it is over
            Thread t = new Thread(() -> { try { Thread.sleep(150); } catch (InterruptedException e) { } r.stop(); }); t.start(); long at = System.nanoTime(); k = r.read(new short[160000], 0, 160000); eq(k > 0 && k < 16000, true); eq(System.nanoTime() - at < 1_000_000_000L, true); t.join(); r.release(); h.quit();
        });
        s.sense("who records, and a mute microphone", () -> {
            may(s);
            AudioManager a = s.getSystemService(AudioManager.class); BlockingQueue<Integer> said = new LinkedBlockingQueue<>(); AudioManager.AudioRecordingCallback cb = new AudioManager.AudioRecordingCallback() { @Override public void onRecordingConfigChanged(List<AudioRecordingConfiguration> l) { said.add(l.size()); } };
            a.registerAudioRecordingCallback(cb, new Handler(Looper.getMainLooper())); eq(a.getActiveRecordingConfigurations().size(), 0); AudioRecord r = open(44100, AudioFormat.CHANNEL_IN_STEREO, 2); r.startRecording(); eq(said.poll(5, TimeUnit.SECONDS), 1);
            AudioRecordingConfiguration c = a.getActiveRecordingConfigurations().get(0); eq(c.getClientAudioSessionId(), r.getAudioSessionId()); eq(c.getClientAudioSource(), MediaRecorder.AudioSource.MIC); eq(c.getClientFormat().getSampleRate(), 44100); eq(c.isClientSilenced(), false); eq(r.getActiveRecordingConfiguration().getClientAudioSessionId(), r.getAudioSessionId());
            boolean mic = false; for (AudioDeviceInfo d : a.getDevices(AudioManager.GET_DEVICES_INPUTS)) mic |= d.getType() == AudioDeviceInfo.TYPE_BUILTIN_MIC; eq(mic, true);
            short[] v = new short[44100 / 5]; r.read(v, 0, v.length); eq(most(v) > 7000, true); eq(a.isMicrophoneMute(), false); a.setMicrophoneMute(true); eq(a.isMicrophoneMute(), true); eq(a.getActiveRecordingConfigurations().get(0).isClientSilenced(), true);
            for (int i = 0; i < 4; i++) r.read(v, 0, v.length); eq(most(v), 0); a.setMicrophoneMute(false); for (int i = 0; i < 4; i++) r.read(v, 0, v.length); eq(most(v) > 7000, true);
            r.release(); for (int i = 0; i < 300 && !a.getActiveRecordingConfigurations().isEmpty(); i++) Thread.sleep(10); eq(a.getActiveRecordingConfigurations().size(), 0); Integer last = null; for (Integer i; (i = said.poll(500, TimeUnit.MILLISECONDS)) != null; ) last = i; eq(last, 0); a.unregisterAudioRecordingCallback(cb);
        });
        s.test("an encoder for AAC", () -> {
            MediaCodecInfo info = null; for (MediaCodecInfo i : new MediaCodecList(MediaCodecList.REGULAR_CODECS).getCodecInfos()) if (i.isEncoder() && Arrays.asList(i.getSupportedTypes()).contains("audio/mp4a-latm")) info = i;
            MediaCodecInfo.AudioCapabilities can = info.getCapabilitiesForType("audio/mp4a-latm").getAudioCapabilities(); eq(can.getMaxInputChannelCount(), 2); eq(can.isSampleRateSupported(44100) && can.isSampleRateSupported(8000), true); eq(can.getBitrateRange().contains(128000), true);
            MediaFormat f = MediaFormat.createAudioFormat("audio/mp4a-latm", 44100, 2); f.setInteger(MediaFormat.KEY_AAC_PROFILE, MediaCodecInfo.CodecProfileLevel.AACObjectLC);
            MediaCodec bad = MediaCodec.createEncoderByType("audio/mp4a-latm"); fails(IllegalArgumentException.class, () -> { bad.configure(f, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE); return 0; }); bad.release(); f.setInteger(MediaFormat.KEY_BIT_RATE, 128000);
            eq(new MediaCodecList(MediaCodecList.REGULAR_CODECS).findEncoderForFormat(f), info.getName());
            for (boolean calls : new boolean[] { false, true }) {
                MediaCodec e = MediaCodec.createByCodecName(info.getName()), d = MediaCodec.createDecoderByType("audio/mp4a-latm"); ByteArrayOutputStream pcm = new ByteArrayOutputStream(); MediaFormat[] out = { null }; List<byte[]> packets = Collections.synchronizedList(new ArrayList<>()); int[] at = { 0, 0 }; long[] time = { -1 }; int all = 44100;
                CountDownLatch over = new CountDownLatch(1); List<Throwable> wrong = Collections.synchronizedList(new ArrayList<>());
                // two tones, half a second of them, in pieces as large as the buffers
                java.util.function.IntConsumer fill = i -> { ByteBuffer b = e.getInputBuffer(i); int n = Math.min(b.remaining() / 4, all - at[0]); long us = at[0] * 1000000L / 44100; b.order(ByteOrder.nativeOrder()); for (int k = 0; k < n; k++, at[0]++) { b.putShort((short) (Math.sin(at[0] * 440 * 2 * Math.PI / 44100) * 8000)); b.putShort((short) (Math.sin(at[0] * 880 * 2 * Math.PI / 44100) * 8000)); } if (at[1] == 0) e.queueInputBuffer(i, 0, n * 4, us, at[0] == all ? MediaCodec.BUFFER_FLAG_END_OF_STREAM : 0); if (at[0] == all) at[1] = 1; };
                java.util.function.BiConsumer<Integer, MediaCodec.BufferInfo> take = (i, b) -> { byte[] x = new byte[b.size]; e.getOutputBuffer(i).get(x); e.releaseOutputBuffer(i, false); if ((b.flags & MediaCodec.BUFFER_FLAG_CODEC_CONFIG) != 0) { eq(x.length, 2); eq(out[0] != null && packets.isEmpty(), true); } else if (x.length > 0) { eq(b.presentationTimeUs > time[0], true); time[0] = b.presentationTimeUs; packets.add(x); } if ((b.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) over.countDown(); };
                HandlerThread h = new HandlerThread("aac"); h.start();
                if (calls) e.setCallback(new MediaCodec.Callback() {
                    public void onInputBufferAvailable(MediaCodec c, int i) { try { if (at[1] == 0) fill.accept(i); } catch (Throwable t) { wrong.add(t); } } public void onOutputBufferAvailable(MediaCodec c, int i, MediaCodec.BufferInfo b) { try { take.accept(i, b); } catch (Throwable t) { wrong.add(t); } }
                    public void onError(MediaCodec c, MediaCodec.CodecException x) { wrong.add(x); } public void onOutputFormatChanged(MediaCodec c, MediaFormat m) { out[0] = m; } }, new Handler(h.getLooper()));
                e.configure(f, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE); e.start();
                if (!calls) { MediaCodec.BufferInfo b = new MediaCodec.BufferInfo(); for (long end = System.nanoTime() + 5_000_000_000L; over.getCount() > 0 && System.nanoTime() < end; ) { int i = at[1] == 0 ? e.dequeueInputBuffer(0) : -1; if (i >= 0) fill.accept(i); i = e.dequeueOutputBuffer(b, 5000); if (i == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) out[0] = e.getOutputFormat(); else if (i >= 0) take.accept(i, b); } }
                eq(over.await(5, TimeUnit.SECONDS), true); if (!wrong.isEmpty()) throw new AssertionError(wrong.get(0)); int size = 0; for (byte[] p : packets) size += p.length; eq(packets.size(), 45); Suara.near(size * 8L, 128000, 26000); eq(out[0].getInteger(MediaFormat.KEY_SAMPLE_RATE), 44100); eq(out[0].getByteBuffer("csd-0").remaining(), 2);
                d.configure(out[0], null, null, 0); d.start(); MediaCodec.BufferInfo b = new MediaCodec.BufferInfo(); int in = 0; for (long end = System.nanoTime() + 5_000_000_000L; System.nanoTime() < end; ) { if (in <= packets.size()) { int i = d.dequeueInputBuffer(5000); if (i >= 0) { if (in < packets.size()) { d.getInputBuffer(i).put(packets.get(in)); d.queueInputBuffer(i, 0, packets.get(in).length, in * 23220L, 0); } else d.queueInputBuffer(i, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM); in++; } } int i = d.dequeueOutputBuffer(b, 5000); if (i < 0) continue; byte[] x = new byte[b.size]; d.getOutputBuffer(i).get(x); pcm.write(x); d.releaseOutputBuffer(i, false); if ((b.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) break; }
                eq(Suara.tones(pcm.toByteArray(), 2, 44100), "440 880"); eq(pcm.size(), 45 * 4096);
                // from the beginning, after something was forgotten
                if (!calls) { e.flush(); int i = e.dequeueInputBuffer(1000000); eq(i >= 0, true); e.queueInputBuffer(i, 0, 4000, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM); int n = 0; for (long end = System.nanoTime() + 5_000_000_000L; System.nanoTime() < end; ) { i = e.dequeueOutputBuffer(b, 5000); if (i < 0) continue; if (b.size > 0) n++; e.releaseOutputBuffer(i, false); if ((b.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) break; } eq(n, 2); e.stop(); fails(IllegalStateException.class, () -> e.dequeueInputBuffer(0)); }
                e.release(); d.release(); h.quit();
            }
        });
        s.test("an encoder for Opus", () -> {
            String mime = "audio/opus"; MediaFormat f = MediaFormat.createAudioFormat(mime, 48000, 2); f.setInteger(MediaFormat.KEY_BIT_RATE, 96000); String name = new MediaCodecList(MediaCodecList.REGULAR_CODECS).findEncoderForFormat(f); eq(name != null, true); f.setInteger(MediaFormat.KEY_SAMPLE_RATE, 44100); eq(new MediaCodecList(MediaCodecList.REGULAR_CODECS).findEncoderForFormat(f), null);
            MediaCodec bad = MediaCodec.createEncoderByType(mime); fails(IllegalArgumentException.class, () -> { bad.configure(f, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE); return 0; }); bad.release();
            File g = new File(s.getCacheDir(), "opus"); int[] about = new int[3];
            for (int[] k : new int[][] { { 48000, 2, 96000, 2 }, { 16000, 1, 32000, 4 }, { 8000, 1, 24000, 2 } }) {
                int rate = k[0], ch = k[1], all = rate / 2, each = ch * (k[3] == 4 ? 4 : 2); f.setInteger(MediaFormat.KEY_SAMPLE_RATE, rate); f.setInteger(MediaFormat.KEY_CHANNEL_COUNT, ch); f.setInteger(MediaFormat.KEY_BIT_RATE, k[2]); f.setInteger(MediaFormat.KEY_PCM_ENCODING, k[3]);
                MediaCodec e = MediaCodec.createByCodecName(name); e.configure(f, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE); e.start(); MediaCodec.BufferInfo b = new MediaCodec.BufferInfo(); List<byte[]> l = new ArrayList<>(); List<Long> times = new ArrayList<>(); MediaFormat out = null; byte[] setup = null; int at = 0; boolean fed = false;
                // it begins at three seconds
                for (long end = System.nanoTime() + 5_000_000_000L; System.nanoTime() < end; ) {
                    int i = fed ? -1 : e.dequeueInputBuffer(0); if (i >= 0) { ByteBuffer d = e.getInputBuffer(i).order(ByteOrder.nativeOrder()); int n = Math.min(d.remaining() / each, all - at); long us = 3000000 + at * 1000000L / rate; for (int j = 0; j < n; j++, at++) for (int c = 0; c < ch; c++) { double v = Math.sin(at * (c == 0 ? 440 : 880) * 2 * Math.PI / rate) / 4; if (k[3] == 4) d.putFloat((float) v); else d.putShort((short) (v * 32768)); } fed = at == all; e.queueInputBuffer(i, 0, n * each, us, fed ? MediaCodec.BUFFER_FLAG_END_OF_STREAM : 0); }
                    i = e.dequeueOutputBuffer(b, 5000); if (i == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) out = e.getOutputFormat(); if (i < 0) continue; byte[] x = new byte[b.size]; e.getOutputBuffer(i).get(x); if ((b.flags & MediaCodec.BUFFER_FLAG_CODEC_CONFIG) != 0) setup = x; else if (x.length > 0) { l.add(x); times.add(b.presentationTimeUs); } e.releaseOutputBuffer(i, false); if ((b.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) break;
                }
                // half a second is 25 packets, and one more has the last of it, because a decoder begins a little late
                e.release(); eq(l.size(), 26); int size = 0; for (byte[] x : l) size += x.length; Suara.near(size * 50L * 8 / 26, k[2], k[2] / 10); for (int i = 0; i < 26; i++) Suara.near(times.get(i), 3000000 + i * 20000, 1); eq(new String(setup, 0, 8, "ISO-8859-1") + new String(setup, 16, 8, "ISO-8859-1"), "AOPUSHDROpusHead"); eq(out.getByteBuffer("csd-0"), ByteBuffer.wrap(setup)); eq(out.getInteger(MediaFormat.KEY_SAMPLE_RATE), rate); String want = ch == 2 ? "440 880" : "440";
                for (int to : new int[] { MediaMuxer.OutputFormat.MUXER_OUTPUT_OGG, MediaMuxer.OutputFormat.MUXER_OUTPUT_WEBM }) {
                    MediaMuxer m = new MediaMuxer(g.getPath(), to); int t = m.addTrack(out); if (to == MediaMuxer.OutputFormat.MUXER_OUTPUT_OGG) { MediaFormat more = out; fails(IllegalStateException.class, () -> m.addTrack(more)); } m.start(); for (int i = 0; i < 26; i++) { b.set(0, l.get(i).length, times.get(i), 0); m.writeSampleData(t, ByteBuffer.wrap(l.get(i)), b); } m.stop(); m.release();
                    byte[] pcm = decode(g, about); eq(about[1], ch); Suara.near(about[2], 500, 20); Suara.near(pcm.length / 2 / ch, 24000 + 840, 960); eq(Suara.tones(Arrays.copyOf(pcm, 48000 * ch), ch, 48000), want); MediaPlayer p = new MediaPlayer(); p.setDataSource(g.getPath()); p.prepare(); Suara.near(p.getDuration(), 510, 20); p.release();
                }
                // what the encoder says is all that a decoder needs
                MediaCodec d = MediaCodec.createDecoderByType(mime); d.configure(out, null, null, 0); d.start(); ByteArrayOutputStream o = new ByteArrayOutputStream(); int in = 0; for (long end = System.nanoTime() + 5_000_000_000L; System.nanoTime() < end; ) { int i = in <= 26 ? d.dequeueInputBuffer(0) : -1; if (i >= 0) { int n = in < 26 ? l.get(in).length : 0; if (n > 0) d.getInputBuffer(i).put(l.get(in)); d.queueInputBuffer(i, 0, n, in * 20000L, in++ < 26 ? 0 : MediaCodec.BUFFER_FLAG_END_OF_STREAM); } i = d.dequeueOutputBuffer(b, 5000); if (i < 0) continue; byte[] x = new byte[b.size]; d.getOutputBuffer(i).get(x); o.write(x); d.releaseOutputBuffer(i, false); if ((b.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) break; }
                d.release(); eq(Suara.tones(Arrays.copyOf(o.toByteArray(), 48000 * ch), ch, 48000), want);
            }
            g.delete();
        });
        s.sense("MediaRecorder", () -> {
            may(s);
            File f = new File(s.getCacheDir(), "rekaman"); int[] a = new int[3];
            int[][] kinds = { { MediaRecorder.OutputFormat.MPEG_4, MediaRecorder.AudioEncoder.AAC, 44100, 2, 128000 }, { MediaRecorder.OutputFormat.AAC_ADTS, MediaRecorder.AudioEncoder.AAC, 48000, 1, 96000 }, { MediaRecorder.OutputFormat.OGG, MediaRecorder.AudioEncoder.OPUS, 48000, 2, 96000 }, { MediaRecorder.OutputFormat.OGG, MediaRecorder.AudioEncoder.OPUS, 8000, 1, 0 }, { MediaRecorder.OutputFormat.THREE_GPP, MediaRecorder.AudioEncoder.AMR_NB, 8000, 1, 0 } };
            for (int[] k : kinds) {
                MediaRecorder m = new MediaRecorder(); fails(IllegalStateException.class, () -> { m.setOutputFormat(k[0]); return 0; }); eq(m.getMaxAmplitude(), 0); m.setAudioSource(MediaRecorder.AudioSource.MIC); m.setOutputFormat(k[0]); m.setAudioEncoder(k[1]); if (k[4] > 0) { m.setAudioEncodingBitRate(k[4]); m.setAudioSamplingRate(k[2]); m.setAudioChannels(k[3]); }
                m.setOutputFile(f.getPath()); fails(IllegalStateException.class, () -> { m.start(); return 0; }); m.prepare(); m.start(); eq(m.getMaxAmplitude(), 0); Thread.sleep(400); int n = m.getMaxAmplitude(); eq(n > 7000 && n < 8300, true);
                // half a second that nobody hears of
                m.pause(); Thread.sleep(500); m.resume(); Thread.sleep(300); m.stop(); m.release();
                // (Opus comes out at 48000 whatever went in)
                if (k[0] == MediaRecorder.OutputFormat.OGG) k[2] = 48000; byte[] pcm = decode(f, a); eq(a[0] + " " + a[1], k[2] + " " + k[3]); eq(Suara.tones(pcm, k[3], k[2]), k[3] == 2 ? "440 440" : "440"); if (k[0] != MediaRecorder.OutputFormat.AAC_ADTS) Suara.near(a[2], 700, 260); Suara.near(pcm.length / 2 / k[3] * 1000L / k[2], 750, 260);
            }
            MediaPlayer p = new MediaPlayer(); p.setDataSource(f.getPath()); p.prepare(); Suara.near(p.getDuration(), 750, 280); p.release();
            MediaRecorder m = new MediaRecorder(); BlockingQueue<Integer> said = new LinkedBlockingQueue<>(); m.setOnInfoListener((x, what, extra) -> said.add(what));
            // it ends by itself, and is a file only after stop
            for (boolean size : new boolean[] { false, true }) {
                m.setAudioSource(MediaRecorder.AudioSource.DEFAULT); m.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4); m.setAudioEncoder(MediaRecorder.AudioEncoder.AAC); m.setAudioSamplingRate(48000); m.setAudioEncodingBitRate(192000); m.setOutputFile(f); if (size) m.setMaxFileSize(12000); else m.setMaxDuration(300); fails(RuntimeException.class, () -> { m.setMaxDuration(50); return 0; });
                m.prepare(); m.start(); if (size) eq(said.poll(5, TimeUnit.SECONDS), MediaRecorder.MEDIA_RECORDER_INFO_MAX_FILESIZE_APPROACHING); eq(said.poll(5, TimeUnit.SECONDS), size ? MediaRecorder.MEDIA_RECORDER_INFO_MAX_FILESIZE_REACHED : MediaRecorder.MEDIA_RECORDER_INFO_MAX_DURATION_REACHED); m.stop(); decode(f, a); if (size) eq(f.length() <= 12000, true); else Suara.near(a[2], 280, 40);
            }
            // nothing was recorded; and what this device does not have
            m.setAudioSource(MediaRecorder.AudioSource.MIC); m.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4); m.setAudioEncoder(MediaRecorder.AudioEncoder.AAC); m.setOutputFile(f); m.prepare(); m.start(); m.pause(); m.reset();
            m.setAudioSource(MediaRecorder.AudioSource.MIC); m.setOutputFormat(MediaRecorder.OutputFormat.AMR_NB); m.setAudioEncoder(MediaRecorder.AudioEncoder.AMR_NB); m.setOutputFile(f); fails(IOException.class, () -> { m.prepare(); return 0; }); fails(IllegalStateException.class, () -> { m.start(); return 0; }); m.reset();
            for (boolean ogg : new boolean[] { false, true }) { m.setAudioSource(MediaRecorder.AudioSource.MIC); m.setOutputFormat(ogg ? MediaRecorder.OutputFormat.OGG : MediaRecorder.OutputFormat.MPEG_4); m.setAudioEncoder(ogg ? MediaRecorder.AudioEncoder.AAC : MediaRecorder.AudioEncoder.OPUS); m.setOutputFile(f); fails(IOException.class, () -> { m.prepare(); return 0; }); m.reset(); } m.release(); f.delete();
        });
        s.sense("a page that records", () -> {
            Buku.until(s, () -> s.hasWindowFocus() && Touch.windows().size() == 1); Buku.Minta.got.clear(); Buku.Minta.back = null;
            android.content.Intent i = new android.content.Intent(android.provider.MediaStore.Audio.Media.RECORD_SOUND_ACTION); eq(i.resolveActivity(s.getPackageManager()) != null, true); s.runOnUiThread(() -> s.startActivity(new android.content.Intent(s, Buku.Minta.class).putExtra("i", i)));
            Touch.tap(s, "Record"); Thread.sleep(700); Touch.tap(s, "Stop"); Touch.tap(s, "Done"); eq(Buku.Minta.got.poll(10, TimeUnit.SECONDS), "9 -1");
            android.net.Uri u = Buku.Minta.back.getData(); File f = new File(s.getCacheDir(), "rekaman"); try (InputStream in = s.getContentResolver().openInputStream(u); FileOutputStream o = new FileOutputStream(f)) { o.write(Suite.all(in)); } int[] a = new int[3]; eq(Suara.tones(decode(f, a), 1, 44100), "440"); eq(a[2] > 350, true); f.delete(); s.getContentResolver().delete(u, null, null);
        });
        s.sense("native recording", () -> { may(s); eq(rekam(1), 0); });
    }
}
