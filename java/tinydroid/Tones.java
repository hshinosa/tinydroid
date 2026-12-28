package tinydroid;

import android.media.MediaCodecInfo;
import android.media.MediaFormat;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.ArrayDeque;
import java.util.HashMap;
import java.util.Map;

/** Sound for Encoder: AAC-LC and Opus. core/src/sound/aac.rs and core/src/sound/opus/encode.rs do the work. */
abstract class Tones extends Encoder.Kind {
    /** Rates that it knows, how many moments lie in a packet at one of them, and bits a second at most */
    final int[] rates; final int most;
    Tones(String name, String mime, int most, int... rates) { super(name, mime); this.rates = rates; this.most = most; }
    abstract int each(int rate);
    /** 0 if it cannot do that. Samples of one or two channels; `bits` a second */
    static native long open(boolean opus, int rate, int channels, int bits);
    static native void close(long e);
    /** Samples at an address, 16 bits each or floats; end: what is left over comes out, too. Tells how many packets wait. */
    static native int push(long e, long at, int bytes, boolean floats, boolean end);
    /** How long the next packet is; `take` copies it to an address and lets go of it. */
    static native int size(long e);
    static native void take(long e, long at);
    static native void flush(long e);
    /** What a decoder has to know (AudioSpecificConfig, OpusHead) */
    static native byte[] setup(long e);
    /** That as MediaCodec gives it to the app */
    byte[] csd(byte[] setup) { return setup; }

    void check(Map<String, Object> f) {
        int rate = Encoder.num(f, MediaFormat.KEY_SAMPLE_RATE, 0), ch = Encoder.num(f, MediaFormat.KEY_CHANNEL_COUNT, 0), bits = Encoder.num(f, MediaFormat.KEY_BIT_RATE, 0), pcm = Encoder.num(f, MediaFormat.KEY_PCM_ENCODING, 2);
        boolean known = false;
        for (int r : rates) known |= r == rate;
        if (!known || ch < 1 || ch > 2) throw new IllegalArgumentException("no " + mime + " of " + ch + " channels at " + rate + " Hz");
        if (bits <= 0) throw new IllegalArgumentException("no bitrate");
        if (pcm != 2 && pcm != 4) throw new IllegalArgumentException("samples of a kind that this encoder does not know: " + pcm);
    }
    int room(Map<String, Object> f) { return Math.max(Encoder.num(f, MediaFormat.KEY_MAX_INPUT_SIZE, 0), 2048 * Encoder.num(f, MediaFormat.KEY_CHANNEL_COUNT, 2) * (Encoder.num(f, MediaFormat.KEY_PCM_ENCODING, 2) == 4 ? 2 : 1)); }
    Encoder.Work start(Encoder e) { return new Run(e); }

    static final class Aac extends Tones {
        Aac() { super("OMX.tinydroid.aac.encoder", MediaFormat.MIMETYPE_AUDIO_AAC, 510000, 96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350); }
        int each(int rate) { return 1024; }
        void check(Map<String, Object> f) {
            super.check(f);
            int as = Encoder.num(f, MediaFormat.KEY_AAC_PROFILE, 2);
            if (as != MediaCodecInfo.CodecProfileLevel.AACObjectLC) throw new IllegalArgumentException("this encoder knows only AAC-LC, not profile " + as);
        }
    }
    static final class Opus extends Tones {
        Opus() { super("OMX.tinydroid.opus.encoder", MediaFormat.MIMETYPE_AUDIO_OPUS, 512000, 48000, 24000, 16000, 12000, 8000); }
        int each(int rate) { return rate / 50; }
        /** One buffer with three parts, each with its name and its length before it: OpusHead, and in nanoseconds how late the sound comes and how long a decoder needs after a jump */
        byte[] csd(byte[] h) { return ByteBuffer.allocate(64 + h.length).order(ByteOrder.LITTLE_ENDIAN).put(ascii("AOPUSHDR")).putLong(h.length).put(h).put(ascii("AOPUSDLY")).putLong(8).putLong((h[10] & 255 | (h[11] & 255) << 8) * 1000000000L / 48000).put(ascii("AOPUSPRL")).putLong(8).putLong(80000000).array(); }
        /** OpusHead, also out of such a buffer */
        static byte[] head(byte[] c) { return c != null && c.length > 16 && c[0] == 'A' ? java.util.Arrays.copyOfRange(c, 16, Math.min(c.length, 16 + (c[8] & 255))) : c; }
    }
    static byte[] ascii(String s) { return s.getBytes(java.nio.charset.StandardCharsets.US_ASCII); }
    static final Tones AAC = new Aac(), OPUS = new Opus();

    private final class Run implements Encoder.Work {
        private final sun.misc.Unsafe mem = sun.misc.Unsafe.getUnsafe();
        private final long e; private final int rate, ch, bits, each; private final boolean floats;
        private boolean told;
        /** Moments that came in, by the number of the first of them, and the time that belongs to it; how many there were, and packets of them */
        private final ArrayDeque<long[]> times = new ArrayDeque<>();
        private long count, packets, before = Long.MIN_VALUE;
        Run(Encoder to) {
            rate = to.num(MediaFormat.KEY_SAMPLE_RATE, 0); ch = to.num(MediaFormat.KEY_CHANNEL_COUNT, 0); bits = to.num(MediaFormat.KEY_BIT_RATE, 0); floats = to.num(MediaFormat.KEY_PCM_ENCODING, 2) == 4;
            each = each(rate); e = open(Tones.this == OPUS, rate, ch, bits);
            if (e == 0) throw new IllegalStateException("start failed");
        }
        public void eat(Encoder to, long at, int size, long us, boolean last) {
            if (!told) { told = true; Map<String, Object> f = new HashMap<>(); f.put(MediaFormat.KEY_SAMPLE_RATE, rate); f.put(MediaFormat.KEY_CHANNEL_COUNT, ch); f.put(MediaFormat.KEY_BIT_RATE, bits); if (Tones.this == AAC) f.put(MediaFormat.KEY_AAC_PROFILE, 2); f.put(MediaFormat.KEY_MAX_INPUT_SIZE, Tones.this == AAC ? 768 * ch : 1276); to.head(f, csd(setup(e))); }
            if (size > 0) times.add(new long[] { count, us });
            count += size / (ch * (floats ? 4 : 2));
            for (int n = push(e, at, size, floats, last); n > 0; n--, packets++) {
                int k = size(e); long p = mem.allocateMemory(k); take(e, p);
                long from = packets * each;
                while (times.size() > 1) { long[] a = times.poll(); if (times.peek()[0] > from) { times.addFirst(a); break; } }
                long[] a = times.peek(); long when = a == null ? 0 : a[1] + (from - a[0]) * 1000000 / rate;
                to.put(p, k, before = Math.max(when, before + 1), android.media.MediaCodec.BUFFER_FLAG_KEY_FRAME);
            }
        }
        public void flush() { Tones.flush(e); times.clear(); count = packets = 0; before = Long.MIN_VALUE; }
        public void close() { Tones.close(e); }
    }
    MediaCodecInfo.CodecCapabilities caps() throws ReflectiveOperationException {
        MediaCodecInfo.CodecProfileLevel l = new MediaCodecInfo.CodecProfileLevel(); l.profile = MediaCodecInfo.CodecProfileLevel.AACObjectLC;
        Map<String, Object> f = new HashMap<>(), c = new HashMap<>();
        StringBuilder r = new StringBuilder(); for (int i = rates.length - 1; i >= 0; i--) r.append(rates[i]).append(i > 0 ? "," : "");
        f.put(MediaFormat.KEY_MIME, mime); c.put(MediaFormat.KEY_MIME, mime);
        c.put("max-channel-count", "2"); c.put("sample-rate-ranges", r.toString()); c.put("bitrate-range", (this == AAC ? "8000-" : "6000-") + most); c.put("max-concurrent-instances", "32");
        c.put("feature-bitrate-modes", this == AAC ? "VBR,CBR" : "CBR");
        return Codec.caps(this == AAC ? new MediaCodecInfo.CodecProfileLevel[] { l } : new MediaCodecInfo.CodecProfileLevel[0], new int[0], true, f, c);
    }
}
