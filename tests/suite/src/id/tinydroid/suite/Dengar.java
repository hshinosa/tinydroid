package id.tinydroid.suite;

import android.Manifest.permission;
import android.content.Intent;
import android.media.*;
import android.media.MediaCodecInfo.CodecCapabilities;
import android.media.projection.*;
import android.os.*;
import android.view.*;
import java.io.*;
import java.nio.*;
import java.util.*;
import java.util.concurrent.*;

/** Recording what the device plays (AudioPlaybackCaptureConfiguration), and the screen with it. Everything that plays has a tone of its own. */
class Dengar {
    static void eq(Object a, Object b) { Suite.eq(a, b); }
    static native int aaudio(int hz, int usage, int policy);
    static native int opensl(int hz, int stream);
    static native void quiet();
    interface Rules { void on(AudioPlaybackCaptureConfiguration.Builder b); }
    /** (at least one rule has to be there, as on a phone) */
    static final Rules ANY = b -> b.addMatchingUsage(AudioAttributes.USAGE_MEDIA).addMatchingUsage(AudioAttributes.USAGE_GAME).addMatchingUsage(AudioAttributes.USAGE_UNKNOWN);
    static AudioAttributes.Builder use(int usage) { return new AudioAttributes.Builder().setUsage(usage); }
    /** A tone that goes on, 2500 loud, in the left channel only if `left` */
    static AudioTrack tone(int hz, AudioAttributes a, boolean left) {
        short[] v = new short[960]; for (int i = 0; i < 960; i++) v[i] = left && i % 2 == 1 ? 0 : (short) (2500 * Math.sin(i / 2 * hz * 2 * Math.PI / 48000));
        AudioTrack t = new AudioTrack(a, new AudioFormat.Builder().setSampleRate(48000).setEncoding(AudioFormat.ENCODING_PCM_16BIT).setChannelMask(AudioFormat.CHANNEL_OUT_STEREO).build(), 1920, AudioTrack.MODE_STATIC, AudioManager.AUDIO_SESSION_ID_GENERATE);
        t.write(v, 0, 960); t.setLoopPoints(0, 480, -1); return t;
    }
    static AudioRecord open(MediaProjection p, int rate, int mask, Rules r) {
        AudioPlaybackCaptureConfiguration.Builder b = new AudioPlaybackCaptureConfiguration.Builder(p); r.on(b);
        return new AudioRecord.Builder().setAudioFormat(new AudioFormat.Builder().setSampleRate(rate).setEncoding(AudioFormat.ENCODING_PCM_16BIT).setChannelMask(mask).build()).setAudioPlaybackCaptureConfig(b.build()).build();
    }
    /** So many ms, always as two channels with 16 bits */
    static byte[] take(AudioRecord r, int ms) {
        int ch = r.getChannelCount(), n = r.getSampleRate() / 100 * ms / 10; short[] v = new short[n * ch], o = new short[n * 2]; for (int k = 0; k < v.length; ) { int i = r.read(v, k, v.length - k); if (i <= 0) throw new AssertionError("read " + i); k += i; }
        for (int i = 0; i < o.length; i++) o[i] = v[ch == 2 ? i : i / 2]; return Rekam.bytes(o, o.length);
    }
    /** Which of these tones are there in the left channel, and nothing in between */
    static List<Integer> heard(MediaProjection p, int rate, Rules r, int... hz) {
        AudioRecord a = open(p, rate, AudioFormat.CHANNEL_IN_STEREO, r); eq(a.getState(), AudioRecord.STATE_INITIALIZED); a.startRecording(); eq(a.getRecordingState(), AudioRecord.RECORDSTATE_RECORDING); byte[] x = take(a, 300); a.stop(); a.release();
        List<Integer> l = new ArrayList<>(); for (int h : hz) { int k = Suara.loud(x, 0, h, rate); if (k > 2350 && k < 2650) l.add(h); else if (k > 60) throw new AssertionError(h + " Hz: " + k); } return l;
    }
    /** The yes of somebody to the screen, for which an app has to show that it is there */
    static MediaProjection may(Suite s) throws Exception {
        MediaProjectionManager m = s.getSystemService(MediaProjectionManager.class); eq(Buku.ask(s, new Intent(s, Buku.Minta.class).putExtra("i", m.createScreenCaptureIntent()), "Start now"), "9 -1"); Intent yes = Buku.Minta.back;
        s.getSystemService(android.app.NotificationManager.class).createNotificationChannel(new android.app.NotificationChannel("depan", "depan", 2)); s.startForegroundService(new Intent(s, Kodek.Depan.class)); eq(Kodek.Depan.said.poll(5, TimeUnit.SECONDS), "there");
        return m.getMediaProjection(-1, yes);
    }
    static void over(Suite s, MediaProjection p) { p.stop(); s.stopService(new Intent(s, Kodek.Depan.class)); s.getSystemService(android.app.NotificationManager.class).deleteNotificationChannel("depan"); }
    static void refused(Callable<AudioRecord> c) throws Exception { try { AudioRecord r = c.call(); if (r.getState() == AudioRecord.STATE_INITIALIZED) throw new AssertionError("allowed"); r.release(); } catch (UnsupportedOperationException e) { } }

    static void all(Suite s) {
        s.test("recording what the device plays", () -> {
            int media = AudioAttributes.USAGE_MEDIA, game = AudioAttributes.USAGE_GAME, none = AudioAttributes.USAGE_UNKNOWN; AudioManager m = s.getSystemService(AudioManager.class); MediaProjection p = may(s);
            if (s.checkSelfPermission(permission.RECORD_AUDIO) != 0) refused(() -> open(p, 48000, AudioFormat.CHANNEL_IN_MONO, ANY)); Rekam.may(s);
            // nothing plays: that is silence, which takes as long as it does
            AudioRecord r = open(p, 44100, AudioFormat.CHANNEL_IN_MONO, ANY); r.startRecording(); long t = System.nanoTime(); for (byte b : take(r, 400)) eq(b, (byte) 0); Suara.near((System.nanoTime() - t) / 1000000, 400, 60);
            AudioTimestamp at = new AudioTimestamp(); eq(r.getTimestamp(at, AudioTimestamp.TIMEBASE_MONOTONIC), 0); Suara.near((at.nanoTime - t) / 1000000 - at.framePosition * 1000 / 44100, 0, 30); eq(m.getActiveRecordingConfigurations().size(), 0); r.release();

            // everybody plays: music, a game, somebody who does not say what it is; an alarm and a call; and music that nobody may have
            AudioTrack[] l = { tone(400, use(media).build(), true), tone(1000, use(game).build(), false), tone(1500, use(none).build(), false), tone(2000, use(AudioAttributes.USAGE_ALARM).build(), false), tone(2500, use(AudioAttributes.USAGE_VOICE_COMMUNICATION).build(), false),
                tone(3000, use(media).setAllowedCapturePolicy(AudioAttributes.ALLOW_CAPTURE_BY_SYSTEM).build(), false), tone(3500, use(game).setAllowedCapturePolicy(AudioAttributes.ALLOW_CAPTURE_BY_NONE).build(), false) }; int[] hz = { 400, 1000, 1500, 2000, 2500, 3000, 3500, 700, 1200 };
            for (AudioTrack x : l) x.play();
            eq(heard(p, 48000, ANY, hz), Arrays.asList(400, 1000, 1500)); eq(heard(p, 44100, b -> b.addMatchingUsage(game), hz), Arrays.asList(1000)); eq(heard(p, 22050, b -> b.addMatchingUsage(media).addMatchingUsage(none), hz), Arrays.asList(400, 1500)); eq(heard(p, 48000, b -> b.excludeUsage(media).excludeUsage(none), hz), Arrays.asList(1000));
            eq(heard(p, 48000, b -> b.addMatchingUsage(AudioAttributes.USAGE_ALARM), hz), Arrays.asList()); int me = android.os.Process.myUid(); eq(heard(p, 48000, b -> b.excludeUid(me), hz), Arrays.asList()); eq(heard(p, 48000, b -> b.addMatchingUid(me).addMatchingUsage(media), hz), Arrays.asList(400)); eq(heard(p, 48000, b -> b.addMatchingUid(me + 1), hz), Arrays.asList());
            // on the side where it is, and in the middle of a single channel half as loud; two that record at the same time have what each of them wants
            AudioRecord a = open(p, 48000, AudioFormat.CHANNEL_IN_STEREO, ANY), b = open(p, 48000, AudioFormat.CHANNEL_IN_MONO, c -> c.addMatchingUsage(media)); a.startRecording(); b.startRecording(); byte[] x = take(a, 300), y = take(b, 300); a.release(); b.release();
            Suara.near(Suara.loud(x, 0, 400, 48000), 2500, 100); Suara.near(Suara.loud(x, 1, 400, 48000), 0, 30); Suara.near(Suara.loud(x, 1, 1000, 48000), 2500, 100); Suara.near(Suara.loud(y, 0, 400, 48000), 1250, 50); Suara.near(Suara.loud(y, 0, 1000, 48000), 0, 30);
            // how loud the device is makes no difference, how loud an app wants to be does
            int was = m.getStreamVolume(AudioManager.STREAM_MUSIC); m.setStreamVolume(AudioManager.STREAM_MUSIC, 0, 0); try { eq(heard(p, 48000, ANY, hz), Arrays.asList(400, 1000, 1500)); } finally { m.setStreamVolume(AudioManager.STREAM_MUSIC, was, 0); }
            l[1].setVolume(0); Thread.sleep(50); eq(heard(p, 48000, ANY, hz), Arrays.asList(400, 1500)); for (AudioTrack q : l) q.release();

            // the app says it for all that it plays from now on, or its manifest does
            eq(m.getAllowedCapturePolicy(), AudioAttributes.ALLOW_CAPTURE_BY_ALL); m.setAllowedCapturePolicy(AudioAttributes.ALLOW_CAPTURE_BY_NONE); eq(m.getAllowedCapturePolicy(), AudioAttributes.ALLOW_CAPTURE_BY_NONE); AudioTrack q = tone(400, use(media).build(), false); q.play(); eq(heard(p, 48000, ANY, 400), Arrays.asList()); q.release();
            m.setAllowedCapturePolicy(AudioAttributes.ALLOW_CAPTURE_BY_ALL); q = tone(400, use(media).build(), false); q.play(); eq(heard(p, 48000, ANY, 400), Arrays.asList(400));
            Object pm = call("tinydroid.Pm", "get"), pkg = field(pm, "app"), info = field(pkg, "applicationInfo"); java.lang.reflect.Field f = info.getClass().getField("privateFlags"); int flags = f.getInt(info); eq(flags >> 27 & 1, 1); f.setInt(info, flags & ~(1 << 27)); try { eq(heard(p, 48000, ANY, 400), Arrays.asList()); } finally { f.setInt(info, flags); } q.release();

            // a film or a song that MediaPlayer plays, and with what SoundPool plays
            for (int u : new int[] { media, AudioAttributes.USAGE_ALARM }) for (boolean pool : new boolean[] { false, true }) {
                MediaPlayer v = new MediaPlayer(); SoundPool o = null;
                if (pool) { CountDownLatch in = new CountDownLatch(1); o = new SoundPool.Builder().setAudioAttributes(use(u).build()).build(); o.setOnLoadCompleteListener((z, i, k) -> in.countDown()); int i = o.load(s, R.raw.wav_dua, 1); eq(in.await(5, TimeUnit.SECONDS), true); eq(o.play(i, 1, 1, 1, -1, 1) > 0, true); }
                else { try (android.content.res.AssetFileDescriptor d = s.getResources().openRawResourceFd(R.raw.wav_dua)) { v.setDataSource(d.getFileDescriptor(), d.getStartOffset(), d.getLength()); } v.setAudioAttributes(use(u).build()); v.setLooping(true); v.prepare(); v.start(); }
                a = open(p, 48000, AudioFormat.CHANNEL_IN_STEREO, ANY); a.startRecording(); take(a, 200); x = take(a, 300); a.release(); int k = Suara.loud(x, 0, 440, 48000); if (u == media ? k < 1000 : k > 0) throw new AssertionError("pool " + pool + ", usage " + u + ": " + k); v.release(); if (o != null) o.release();
            }

            // native code: whether it says nothing, that it is an alarm, or that nobody may have it
            if (Dengar.class.getClassLoader().getResource("lib/arm64-v8a/libdengar.so") != null) {
                System.loadLibrary("dengar");
                eq(aaudio(500, 0, 0), 0); eq(opensl(1300, -1), 0); eq(heard(p, 48000, ANY, 500, 1300, 900), Arrays.asList(500, 1300)); quiet(); eq(aaudio(500, 14, 1), 0); eq(opensl(1300, 3), 0); eq(heard(p, 48000, b1 -> b1.addMatchingUsage(game), 500, 1300, 900), Arrays.asList(500)); quiet();
                eq(aaudio(500, 4, 0), 0); eq(opensl(1300, 4), 0); eq(heard(p, 48000, ANY, 500, 1300), Arrays.asList()); quiet(); eq(aaudio(500, 1, 3), 0); eq(heard(p, 48000, ANY, 500), Arrays.asList()); quiet();
            }

            // the yes is over: silence for whoever still records, and nothing for anybody else
            q = tone(400, use(media).build(), false); q.play(); a = open(p, 48000, AudioFormat.CHANNEL_IN_STEREO, ANY); a.startRecording(); Suara.near(Suara.loud(take(a, 200), 0, 400, 48000), 2500, 100); over(s, p); take(a, 300); eq(Suara.loud(take(a, 200), 0, 400, 48000), 0); a.release(); q.release(); refused(() -> open(p, 48000, AudioFormat.CHANNEL_IN_STEREO, ANY));
        });
        s.test("recording the screen with its sound", () -> film(s));
    }
    static Object call(String c, String m) throws Exception { java.lang.reflect.Method x = Class.forName(c).getDeclaredMethod(m); x.setAccessible(true); return x.invoke(null); }
    static Object field(Object o, String n) throws Exception { for (Class<?> c = o.getClass(); ; c = c.getSuperclass()) try { java.lang.reflect.Field f = c.getDeclaredField(n); f.setAccessible(true); return f.get(o); } catch (NoSuchFieldException e) { if (c == Object.class) throw e; } }

    /** As an app that records the screen does it: a virtual display into one encoder, what plays into another, and both into a file, with the times of the clock of the device. Three times the screen turns green and a tone begins at the same moment. */
    static void film(Suite s) throws Exception {
        MediaProjection p = may(s); Rekam.may(s); Buku.until(s, () -> s.hasWindowFocus() && Touch.windows().size() == 1); android.graphics.Point z = new android.graphics.Point(); s.getWindowManager().getDefaultDisplay().getRealSize(z); View v = new View(s); v.setBackgroundColor(0xffff0000); s.runOnUiThread(() -> s.addContentView(v, new ViewGroup.LayoutParams(-1, -1))); Thread.sleep(300);
        int w = z.x / 2 & ~15, h = z.y / 2 & ~15, rate = 44100; MediaCodec c = Kodek.encoder(Kodek.format(w, h, CodecCapabilities.COLOR_FormatSurface, 2000000, 30, 1)); Surface to = c.createInputSurface(); c.start();
        MediaFormat f = MediaFormat.createAudioFormat("audio/mp4a-latm", rate, 2); f.setInteger(MediaFormat.KEY_AAC_PROFILE, 2); f.setInteger(MediaFormat.KEY_BIT_RATE, 128000); MediaCodec e = MediaCodec.createEncoderByType("audio/mp4a-latm"); e.configure(f, null, null, 1); e.start();
        AudioRecord r = open(p, rate, AudioFormat.CHANNEL_IN_STEREO, ANY); Kodek.Film a = new Kodek.Film(), o = new Kodek.Film(); AudioTrack t = tone(600, use(AudioAttributes.USAGE_GAME).build(), false); boolean[] stop = { false }; Exception[] bad = { null };
        r.startRecording(); android.hardware.display.VirtualDisplay d = p.createVirtualDisplay("film", w, h, 160, 0, to, null, null);
        Thread ear = new Thread(() -> { try {
            short[] q = new short[2048]; long n = 0; AudioTimestamp at = new AudioTimestamp(); long first = -1;
            while (!stop[0]) { int k = r.read(q, 0, q.length); eq(k, q.length); if (first < 0) { eq(r.getTimestamp(at, AudioTimestamp.TIMEBASE_MONOTONIC), 0); first = at.nanoTime / 1000 - at.framePosition * 1000000 / rate; } Kodek.put(e, a, Rekam.bytes(q, k), first + n * 1000000 / rate, 0); n += k / 2; }
            Kodek.put(e, a, null, first + n * 1000000 / rate, MediaCodec.BUFFER_FLAG_END_OF_STREAM); while (!a.take(e, 100)) { }
        } catch (Exception | Error x) { bad[0] = new Exception(x); } }, "ear"); ear.start();
        long go = System.nanoTime(); boolean[] on = { false };
        for (int i = 0; System.nanoTime() - go < 2700000000L; ) { if (System.nanoTime() - go > 400000000L * (i + 1) && i < 6) { boolean now = i++ % 2 == 0; s.runOnUiThread(() -> { v.setBackgroundColor(now ? 0xff00ff00 : 0xffff0000); if (now) t.play(); else t.pause(); }); } o.take(c, 5); }
        c.signalEndOfInputStream(); while (!o.take(c, 100)) { } stop[0] = true; ear.join(5000); if (bad[0] != null) throw bad[0]; d.release(); r.release(); t.release(); c.release(); e.release(); to.release(); s.runOnUiThread(() -> ((ViewGroup) v.getParent()).removeView(v)); over(s, p);

        File g = new File(s.getCacheDir(), "layar.mp4"); MediaMuxer m = new MediaMuxer(g.getPath(), MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4); int vt = m.addTrack(o.f), at = m.addTrack(a.f); m.start(); long from = Math.min(o.i.get(0).presentationTimeUs, a.i.get(0).presentationTimeUs);
        for (Kodek.Film x : new Kodek.Film[] { o, a }) for (int i = 0; i < x.d.size(); i++) { MediaCodec.BufferInfo b = x.i.get(i); b.set(0, x.d.get(i).length, b.presentationTimeUs - from, b.flags & ~MediaCodec.BUFFER_FLAG_END_OF_STREAM); m.writeSampleData(x == o ? vt : at, ByteBuffer.wrap(x.d.get(i)), b); } m.stop(); m.release();
        // out of the file again: when it turns green, and when one hears something
        List<Long> seen = new ArrayList<>(), heard = new ArrayList<>(); MediaExtractor x = new MediaExtractor(); x.setDataSource(g.getPath()); eq(x.getTrackCount(), 2); Kodek.Film b = new Kodek.Film(); long start = -1;
        for (int i = 0; i < 2; i++) { x.selectTrack(i); boolean pictures = x.getTrackFormat(i).getString(MediaFormat.KEY_MIME).startsWith("video/"); if (pictures) b.f = x.getTrackFormat(i); else start = x.getSampleTime(); while (pictures && x.getSampleTime() >= 0) { ByteBuffer y = ByteBuffer.allocate(1 << 20); int n = x.readSampleData(y, 0); MediaCodec.BufferInfo q = new MediaCodec.BufferInfo(); q.set(0, n, x.getSampleTime(), 0); b.d.add(Arrays.copyOf(y.array(), n)); b.i.add(q); x.advance(); } x.unselectTrack(i); } x.release();
        boolean green = false; for (int[] q : b.look()) { boolean is = (q[1] & 0xffffff) >> 16 < 60 && (q[1] >> 8 & 255) > 200; if (is && !green) seen.add((long) q[0] / 1000); green = is; }
        byte[] pcm = Rekam.decode(g, 2, new int[3]); ShortBuffer q = ByteBuffer.wrap(pcm).order(ByteOrder.LITTLE_ENDIAN).asShortBuffer(); int still = 1 << 20; for (int i = 0; i < q.remaining(); i += 2) if (Math.abs(q.get(i)) > 400) { if (still > rate / 10) heard.add((start + i / 2 * 1000000L / rate) / 1000); still = 0; } else still++;
        if (seen.size() != 3 || heard.size() != 3) throw new AssertionError("seen " + seen + ", heard " + heard); for (int i = 0; i < 3; i++) { long late = heard.get(i) - seen.get(i); android.util.Log.i("Suite", "green at " + seen.get(i) + " ms, sound " + late + " ms after that"); if (Math.abs(late) > 60) throw new AssertionError("seen " + seen + ", heard " + heard); } g.delete();
    }
}
