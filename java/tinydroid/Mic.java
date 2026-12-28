// Some texts follow Android (Apache-2.0), see NOTICE
package tinydroid;

import android.app.AppOpsManager;
import android.media.*;
import android.os.*;
import java.util.ArrayList;
import java.util.List;

/** Who records: what AudioRecord asks for, and what AudioManager says about it. The samples are in core/src/fw/record.rs. */
final class Mic {
    private Mic() { }
    /** May the package that asks listen? The permission, and what the shell has said about it since */
    static native boolean may();
    /** @param weak the reference that AudioRecord has given for what is said to it; answers its session, 0 if there is no microphone */
    private static native int open(AudioRecord r, Object weak, int rate, int channels, int format, int bytes, int source, int session);
    /** For each one that records now: port, session, source, rate, channels, format, whether it hears nothing */
    private static native int[] list();
    /** Everybody hears silence. */
    static native void mute(boolean on);

    /** A page of ours records on this thread, and has asked nobody. */
    static final ThreadLocal<Boolean> ours = new ThreadLocal<>();
    static boolean allowed() { return Boolean.TRUE.equals(ours.get()) || may(); }

    private static final int CHANNELS = -17, FORMAT = -18, FAILED = -20;
    static int native_setup(AudioRecord r, Object weak, Object attributes, int[] rate, int mask, int index, int format, int bytes, int[] session, String pkg, long other) {
        if (session == null || rate == null || attributes == null || other != 0) return AudioRecord.ERROR;
        int ch = Integer.bitCount(index != 0 ? index : mask), source = ((AudioAttributes) attributes).getCapturePreset();
        if (ch < 1 || ch > 8) return CHANNELS;
        if (format != AudioFormat.ENCODING_PCM_16BIT && format != AudioFormat.ENCODING_PCM_8BIT && format != AudioFormat.ENCODING_PCM_FLOAT) return FORMAT;
        if (bytes == 0) return -16;
        boolean may = allowed();
        // what others say on the phone, and what the device itself plays, is not for apps
        if (!may || MediaRecorder.isSystemOnlyAudioSource(source) || source >= MediaRecorder.AudioSource.VOICE_UPLINK && source <= MediaRecorder.AudioSource.VOICE_CALL || source == MediaRecorder.AudioSource.REMOTE_SUBMIX) {
            android.util.Log.e("AudioRecord", may ? "this source is not for apps: " + source : "Request requires android.permission.RECORD_AUDIO");
            return FAILED;
        }
        if (rate[0] == 0) rate[0] = 48000;
        int s = open(r, weak, rate[0], ch, format, bytes, source, session[0]);
        if (s == 0) return FAILED;
        session[0] = s;
        return AudioRecord.SUCCESS;
    }
    static PersistableBundle native_getMetrics(AudioRecord r) {
        PersistableBundle b = new PersistableBundle();
        b.putString(AudioRecord.MetricsConstants.ENCODING, r.getAudioFormat() == 4 ? "AUDIO_FORMAT_PCM_FLOAT" : r.getAudioFormat() == 3 ? "AUDIO_FORMAT_PCM_8_BIT" : "AUDIO_FORMAT_PCM_16_BIT");
        b.putInt(AudioRecord.MetricsConstants.SAMPLERATE, r.getSampleRate()); b.putInt(AudioRecord.MetricsConstants.CHANNELS, r.getChannelCount());
        return b;
    }

    static List<AudioRecordingConfiguration> active() {
        ArrayList<AudioRecordingConfiguration> l = new ArrayList<>(); int[] v = list();
        for (int i = 0; i + 6 < v.length; i += 7) {
            AudioFormat f = new AudioFormat.Builder().setSampleRate(v[i + 3]).setEncoding(v[i + 5]).setChannelMask(v[i + 4] == 1 ? AudioFormat.CHANNEL_IN_MONO : AudioFormat.CHANNEL_IN_STEREO).build(), own = new AudioFormat.Builder().setSampleRate(48000).setEncoding(2).setChannelMask(AudioFormat.CHANNEL_IN_MONO).build();
            // who it is, nobody but the system hears
            l.add(new AudioRecordingConfiguration(-1, v[i + 1], v[i + 2], f, own, 0, "", v[i], v[i + 6] != 0, v[i + 2], new android.media.audiofx.AudioEffect.Descriptor[0], new android.media.audiofx.AudioEffect.Descriptor[0]));
        }
        return l;
    }
    private static final RemoteCallbackList<IRecordingConfigDispatcher> ears = new RemoteCallbackList<>();
    static void on(IRecordingConfigDispatcher d) { if (d != null) ears.register(d); }
    static void off(IRecordingConfigDispatcher d) { if (d != null) ears.unregister(d); }
    private static boolean busy;
    /** Called by the runtime (main thread): somebody has begun or ended, or hears no longer, or again */
    static void changed(String s) {
        List<AudioRecordingConfiguration> l = active();
        if (busy != !l.isEmpty() && Pm.get().app != null) {
            busy = !busy; String p = Pm.get().app.packageName;
            if (busy) Ops.get().startOperation(null, AppOpsManager.OP_RECORD_AUDIO, Ops.uid(p), p, null, false, false, null, false); else Ops.get().finishOperation(null, AppOpsManager.OP_RECORD_AUDIO, Ops.uid(p), p, null);
        }
        synchronized (ears) {
            for (int i = ears.beginBroadcast() - 1; i >= 0; i--) try { ears.getBroadcastItem(i).dispatchRecordingConfigChange(l); } catch (RemoteException e) { }
            ears.finishBroadcast();
        }
    }
}
