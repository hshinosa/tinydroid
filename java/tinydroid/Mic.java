// Some texts follow Android (Apache-2.0), see NOTICE
package tinydroid;

import android.app.AppOpsManager;
import android.media.*;
import android.media.audiopolicy.*;
import android.media.projection.*;
import android.os.*;
import java.util.*;

/** Who records: what AudioRecord asks for, the microphone or what the device plays, and what AudioManager says about it. The samples are in core/src/fw/record.rs. */
final class Mic {
    private Mic() { }
    /** May the package that asks listen? The permission, and what the shell has said about it since */
    static native boolean may();
    /**
     * @param weak the reference that AudioRecord has given for what is said to it
     * @param tap number of the `Tap`, whose packages may be heard with these usages; `pkgs` is null for the microphone
     * @return its session, 0 if there is no microphone
     */
    private static native int open(AudioRecord r, Object weak, int rate, int channels, int format, int bytes, int source, int session, int tap, String[] pkgs, int usages);
    private static native void still(int tap);
    /** What the app that asks plays from now on: may nobody record it? */
    private static native void shy(boolean on);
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
        boolean may = allowed(); AudioMix mix = null; Tap tap = null;
        for (String t : ((AudioAttributes) attributes).getTags()) if (t.startsWith("addr=")) for (Tap x : Tap.now()) if (t.startsWith("addr=" + x.name + "mix")) { tap = x; mix = x.what; }
        // what others say on the phone is not for apps, and what the device itself plays only with a yes to it
        if (!may || mix == null && MediaRecorder.isSystemOnlyAudioSource(source) || source >= MediaRecorder.AudioSource.VOICE_UPLINK && source <= MediaRecorder.AudioSource.VOICE_CALL) {
            android.util.Log.e("AudioRecord", may ? "this source is not for apps: " + source : "Request requires android.permission.RECORD_AUDIO");
            return FAILED;
        }
        if (rate[0] == 0) rate[0] = 48000;
        int s = open(r, weak, rate[0], ch, format, bytes, source, session[0], tap == null ? 0 : tap.id, mix == null ? null : heard(mix.getRule()), mix == null ? 0 : usages(mix.getRule()));
        if (s == 0) return FAILED;
        session[0] = s;
        return AudioRecord.SUCCESS;
    }
    /** The yes to hear what the device plays (AudioPlaybackCaptureConfiguration): an AudioPolicy with the right to the screen behind it. When that is over, whoever still records hears nothing more. */
    private static final class Tap extends IMediaProjectionCallback.Stub {
        private static final ArrayList<Tap> all = new ArrayList<>(); private static int last;
        final int id; final String name; final IBinder of; final AudioMix what; final IMediaProjection by;
        /** `name`: the app makes the address from it that it wants to record. */
        Tap(IBinder of, AudioMix what, IMediaProjection by) { synchronized (all) { id = ++last; } name = Pm.me() + ":ap:" + id; this.of = of; this.what = what; this.by = by; }
        static ArrayList<Tap> now() { synchronized (all) { return new ArrayList<>(all); } }
        void end() { synchronized (all) { if (!all.remove(this)) return; } still(id); try { by.unregisterCallback(this); } catch (RemoteException e) { } }
        public void onStop() { end(); }
    }
    /** What AudioService.registerAudioPolicy answers: a name for it, null if the app may not. Everything but this one thing is for the system. */
    static String tap(AudioPolicyConfig c, IAudioPolicyCallback of, boolean more, IMediaProjection by) throws RemoteException {
        boolean ok = !more && c.getMixes().size() == 1 && by != null && Mirror.Leave.mine(by) && by.canProjectAudio();
        for (AudioMix m : c.getMixes()) ok &= m.getRouteFlags() == (AudioMix.ROUTE_FLAG_LOOP_BACK | AudioMix.ROUTE_FLAG_RENDER) && !m.getRule().allowPrivilegedPlaybackCapture();
        for (Tap t : Tap.now()) ok &= t.of != of.asBinder();
        if (!ok) { android.util.Log.w("AudioService", "Permission denied to register audio policy for " + Pm.me()); return null; }
        Tap t = new Tap(of.asBinder(), c.getMixes().get(0), by); by.registerCallback(t); synchronized (Tap.all) { Tap.all.add(t); }
        return t.name;
    }
    static void untap(IAudioPolicyCallback of) { if (of != null) for (Tap t : Tap.now()) if (t.of == of.asBinder()) t.end(); }
    /** Does one of the rules of this kind fit, and none of those that shut something out? Without a rule of the kind everything fits. */
    private static boolean fits(AudioMixingRule r, int match, int exclude, java.util.function.Predicate<AudioMixingRule.AudioMixMatchCriterion> is) {
        boolean asked = false, found = false;
        for (AudioMixingRule.AudioMixMatchCriterion c : r.getCriteria()) { if (c.getRule() == exclude && is.test(c)) return false; if (c.getRule() == match) { asked = true; found |= is.test(c); } }
        return found || !asked;
    }
    /** Nothing else than this may ever be heard. */
    private static int usages(AudioMixingRule r) { int b = 0; for (int u : new int[] { AudioAttributes.USAGE_UNKNOWN, AudioAttributes.USAGE_MEDIA, AudioAttributes.USAGE_GAME }) if (fits(r, AudioMixingRule.RULE_MATCH_ATTRIBUTE_USAGE, AudioMixingRule.RULE_EXCLUDE_ATTRIBUTE_USAGE, c -> c.getAudioAttributes().getUsage() == u)) b |= 1 << u; return b; }
    /** Those of the packages that are alive whose manifest lets others record what they play (android:allowAudioPlaybackCapture; without a word those for Android 10 and later do), as far as the rules want them */
    private static String[] heard(AudioMixingRule r) {
        TreeMap<String, android.content.pm.ApplicationInfo> l = new TreeMap<>(); Pm pm = Pm.get();
        if (pm.app != null) l.put(pm.app.packageName, pm.app.applicationInfo);
        synchronized (pm.pkgs) { for (android.content.pm.PackageParser.Package p : pm.pkgs.values()) l.put(p.packageName, p.applicationInfo); }
        return l.values().stream().filter(a -> a.isAudioPlaybackCaptureAllowed() && fits(r, AudioMixingRule.RULE_MATCH_UID, AudioMixingRule.RULE_EXCLUDE_UID, c -> c.getIntProp() == a.uid)).map(a -> a.packageName).toArray(String[]::new);
    }

    /** AudioManager.setAllowedCapturePolicy: each app for itself, as long as the device runs */
    private static final java.util.concurrent.ConcurrentHashMap<String, Integer> policy = new java.util.concurrent.ConcurrentHashMap<>();
    static int policy() { return policy.getOrDefault(Pm.me(), AudioAttributes.ALLOW_CAPTURE_BY_ALL); }
    static int policy(int p) { boolean on = AudioAttributes.capturePolicyToFlags(p, 0) != 0; policy.put(Pm.me(), p); shy(on); return AudioSystem.AUDIO_STATUS_OK; }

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
