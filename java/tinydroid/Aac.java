package tinydroid;

import android.media.MediaCodecInfo;
import android.media.MediaFormat;
import java.util.ArrayDeque;
import java.util.HashMap;
import java.util.Map;

/** AAC-LC for Encoder: core/src/sound/aac.rs does the work. */
final class Aac extends Encoder.Kind {
    static final int[] RATES = { 96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350 };
    Aac() { super("OMX.tinydroid.aac.encoder", MediaFormat.MIMETYPE_AUDIO_AAC); }
    /** 0 if it cannot do that. Samples of one or two channels; `bits` a second */
    static native long open(int rate, int channels, int bits);
    static native void close(long e);
    /** Samples at an address, 16 bits each or floats; end: what is left over comes out, too. Tells how many packets wait. */
    static native int push(long e, long at, int bytes, boolean floats, boolean end);
    /** How long the next packet is; `take` copies it to an address and lets go of it. */
    static native int size(long e);
    static native void take(long e, long at);
    static native void flush(long e);
    /** What a decoder has to know (AudioSpecificConfig) */
    static native byte[] setup(long e);

    void check(Map<String, Object> f) {
        int rate = Encoder.num(f, MediaFormat.KEY_SAMPLE_RATE, 0), ch = Encoder.num(f, MediaFormat.KEY_CHANNEL_COUNT, 0), bits = Encoder.num(f, MediaFormat.KEY_BIT_RATE, 0), as = Encoder.num(f, MediaFormat.KEY_AAC_PROFILE, 2), pcm = Encoder.num(f, MediaFormat.KEY_PCM_ENCODING, 2);
        boolean known = false;
        for (int r : RATES) known |= r == rate;
        if (!known || ch < 1 || ch > 2) throw new IllegalArgumentException("no AAC of " + ch + " channels at " + rate + " Hz");
        if (bits <= 0) throw new IllegalArgumentException("no bitrate");
        if (as != MediaCodecInfo.CodecProfileLevel.AACObjectLC) throw new IllegalArgumentException("this encoder knows only AAC-LC, not profile " + as);
        if (pcm != 2 && pcm != 4) throw new IllegalArgumentException("samples of a kind that this encoder does not know: " + pcm);
    }
    int room(Map<String, Object> f) { return Math.max(Encoder.num(f, MediaFormat.KEY_MAX_INPUT_SIZE, 0), 2048 * Encoder.num(f, MediaFormat.KEY_CHANNEL_COUNT, 2) * (Encoder.num(f, MediaFormat.KEY_PCM_ENCODING, 2) == 4 ? 2 : 1)); }
    Encoder.Work start(Encoder e) { return new Run(e); }

    private static final class Run implements Encoder.Work {
        private static final sun.misc.Unsafe mem = sun.misc.Unsafe.getUnsafe();
        private final long e; private final int rate, ch, bits; private final boolean floats;
        private boolean told;
        /** Moments that came in, by the number of the first of them, and the time that belongs to it; how many there were, and packets of them */
        private final ArrayDeque<long[]> times = new ArrayDeque<>();
        private long count, packets, before = Long.MIN_VALUE;
        Run(Encoder to) {
            rate = to.num(MediaFormat.KEY_SAMPLE_RATE, 0); ch = to.num(MediaFormat.KEY_CHANNEL_COUNT, 0); bits = to.num(MediaFormat.KEY_BIT_RATE, 0); floats = to.num(MediaFormat.KEY_PCM_ENCODING, 2) == 4;
            e = open(rate, ch, bits);
            if (e == 0) throw new IllegalStateException("start failed");
        }
        public void eat(Encoder to, long at, int size, long us, boolean last) {
            if (!told) { told = true; Map<String, Object> f = new HashMap<>(); f.put(MediaFormat.KEY_SAMPLE_RATE, rate); f.put(MediaFormat.KEY_CHANNEL_COUNT, ch); f.put(MediaFormat.KEY_BIT_RATE, bits); f.put(MediaFormat.KEY_AAC_PROFILE, 2); f.put(MediaFormat.KEY_MAX_INPUT_SIZE, 768 * ch); to.head(f, setup(e)); }
            if (size > 0) times.add(new long[] { count, us });
            count += size / (ch * (floats ? 4 : 2));
            for (int n = push(e, at, size, floats, last); n > 0; n--, packets++) {
                int k = size(e); long p = mem.allocateMemory(k); take(e, p);
                long from = packets * 1024;
                while (times.size() > 1) { long[] a = times.poll(); if (times.peek()[0] > from) { times.addFirst(a); break; } }
                long[] a = times.peek(); long when = a == null ? 0 : a[1] + (from - a[0]) * 1000000 / rate;
                to.put(p, k, before = Math.max(when, before + 1), android.media.MediaCodec.BUFFER_FLAG_KEY_FRAME);
            }
        }
        public void flush() { Aac.flush(e); times.clear(); count = packets = 0; before = Long.MIN_VALUE; }
        public void close() { Aac.close(e); }
    }
    MediaCodecInfo.CodecCapabilities caps() throws ReflectiveOperationException {
        MediaCodecInfo.CodecProfileLevel l = new MediaCodecInfo.CodecProfileLevel(); l.profile = MediaCodecInfo.CodecProfileLevel.AACObjectLC;
        Map<String, Object> f = new HashMap<>(), c = new HashMap<>();
        f.put(MediaFormat.KEY_MIME, mime); c.put(MediaFormat.KEY_MIME, mime);
        c.put("max-channel-count", "2"); c.put("sample-rate-ranges", "7350,8000,11025,12000,16000,22050,24000,32000,44100,48000,64000,88200,96000"); c.put("bitrate-range", "8000-510000"); c.put("max-concurrent-instances", "32");
        c.put("feature-bitrate-modes", "VBR,CBR");
        return Codec.caps(new MediaCodecInfo.CodecProfileLevel[] { l }, new int[0], true, f, c);
    }
}
