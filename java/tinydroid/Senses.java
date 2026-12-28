package tinydroid;

import java.util.ArrayList;
import java.util.function.Consumer;

/** What the computer lends to the device: a camera, a microphone, where it is. How one asks for them says core/src/fw/senses.rs. */
final class Senses {
    private Senses() { }
    /** Is there anybody who has such things to lend? It stays as it is as long as the process lives. */
    static native boolean there();
    /** False: there is nobody. The answer comes to those who wait for its first word, and to `last`. */
    static native boolean ask(String line);
    /** The last thing that was said about something, null if nothing was since somebody asked for it */
    static native String last(String what);
    /** A picture of the camera that is newer than number `after`, for tinydroid.Codec, which also lets go of it; 0 if none comes in so many ms. Then there is its number, and when it came. */
    static native long look(long after, int ms, long[] number);

    private static final class Ear { final String what; final Consumer<String> to; Ear(String w, Consumer<String> t) { what = w; to = t; } }
    private static final ArrayList<Ear> ears = new ArrayList<>();
    /** @param to hears what is said about it, without the first word, on the main thread */
    static void on(String what, Consumer<String> to) { synchronized (ears) { ears.add(new Ear(what, to)); } }
    static void off(Consumer<String> to) { synchronized (ears) { ears.removeIf(e -> e.to == to); } }
    /** Called by the runtime (main thread) */
    static void said(String line) {
        int k = line.indexOf(' ');
        String what = k < 0 ? line : line.substring(0, k), rest = k < 0 ? "" : line.substring(k + 1);
        ArrayList<Ear> l;
        synchronized (ears) { l = new ArrayList<>(ears); }
        for (Ear e : l) if (e.what.equals(what)) e.to.accept(rest);
    }
}
