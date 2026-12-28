package tinydroid;

import android.app.*;
import android.content.Intent;
import android.os.*;
import android.util.Log;
import java.io.File;
import java.util.ArrayList;

/**
 * Alarms of all apps, each with the time of day when it is due. Those of an app are in a file of its own, written whenever one comes or goes: they outlive the app, and this program. The file begins with the time
 * of the first one, so nobody has to read what is due next week. Later.java looks at the clock and sees to it that somebody is there to hear them.
 */
public abstract class Alarms extends IAlarmManager.Stub {
    static final File DIR = new File("/data/system/alarms");
    private static final int FORMAT = 1;
    static final class One {
        String pkg; int type, flags; /* so often somebody has begun to deal with it */ int tries; long at, every, /* so much later is early enough */ win, /* it was late already when it was read: not before this */ hold;
        Am.Pending op; IAlarmListener l; AlarmManager.AlarmClockInfo info;
        long when() { return Math.max(at, hold); }
        /** Counts from when the device was started and not by the time of day */
        boolean runs() { return type == AlarmManager.ELAPSED_REALTIME || type == AlarmManager.ELAPSED_REALTIME_WAKEUP; }
    }
    private static final ArrayList<One> all = new ArrayList<>();
    /** Packages whose file was read, or that have none */
    private static final java.util.HashSet<String> here = new java.util.HashSet<>();
    private static final java.util.LinkedHashSet<String> dirty = new java.util.LinkedHashSet<>();
    private static long now() { return System.currentTimeMillis(); }

    /** One that is set again takes the place of the one before. */
    public void set(String pkg, int type, long at, long win, long every, int flags, PendingIntent op, IAlarmListener l, String tag, WorkSource ws, AlarmManager.AlarmClockInfo info) {
        One o = new One();
        o.pkg = Pm.me(); o.type = type; o.flags = flags; o.every = every; o.op = op == null ? null : (Am.Pending) op.getTarget(); o.l = l; o.info = info;
        long t = now();
        // the clock of the device begins anew with each process
        o.at = o.runs() ? at - SystemClock.elapsedRealtime() + t : at;
        long w = win >= 0 ? win : (every > 0 ? every : Math.max(0, o.at - t)) * 3 / 4;
        o.win = info != null || win < 0 && w < 10_000 ? 0 : Math.min(w, 3600_000);
        here(o.pkg);
        synchronized (all) { drop(o.op, l); all.add(o); }
        changed(o.pkg);
        Later.get().wake(o.at - t);
    }
    public void remove(PendingIntent op, IAlarmListener l) { here(Pm.me()); if (drop(op == null ? null : (Am.Pending) op.getTarget(), l)) changed(Pm.me()); }
    private static boolean drop(Am.Pending op, IAlarmListener l) { synchronized (all) { return all.removeIf(o -> op != null && op == o.op || l != null && o.l != null && l.asBinder() == o.l.asBinder()); } }
    public AlarmManager.AlarmClockInfo getNextAlarmClock(int user) { here(Pm.me()); synchronized (all) { AlarmManager.AlarmClockInfo n = null; for (One o : all) if (o.info != null && (n == null || o.info.getTriggerTime() < n.getTriggerTime())) n = o.info; return n; } }
    public long currentNetworkTimeMillis() { return now(); }

    // ---- for Later ----
    /** The first ones first */
    static ArrayList<One> all() { synchronized (all) { ArrayList<One> l = new ArrayList<>(all); l.sort((a, b) -> Long.compare(a.at, b.at)); return l; } }
    static void drop(One o) { boolean had; synchronized (all) { had = all.remove(o); } if (had) changed(o.pkg); }
    /** Its time has come, and it is about to go off. One that repeats has its next time at once, and goes off once for all that were missed: returns how many that is. `least`: they are at least so far apart */
    static int take(One o, long t, long least) {
        int n = 1;
        synchronized (all) {
            if (o.every > 0) { n += (int) Math.min(100_000, Math.max(0, t - o.at) / o.every); o.at += n * o.every; if (o.at < t + least) o.at = t + least; o.hold = 0; } else if (o.l != null || least == 0) all.remove(o); else o.tries++;
        }
        changed(o.pkg);
        return n;
    }
    /** The clock was set back: what counts from the start of the device goes with it. (Forward it goes when the computer has slept, and that time counts.) */
    static void set(long by) { synchronized (all) { for (One o : all) if (by < 0 && o.runs()) { o.at += by; dirty.add(o.pkg); } } }
    /** What a phone sends along */
    static Intent more(One o, int n) { return o.every > 0 ? new Intent().putExtra(Intent.EXTRA_ALARM_COUNT, n) : null; }
    /** When is the next one of this package? */
    static long next(String pkg) { long n = Long.MAX_VALUE; synchronized (all) { for (One o : all) if (o.pkg.equals(pkg)) n = Math.min(n, o.at); } return n; }
    /** An app is gone, or was ended by somebody (`am force-stop`): a phone forgets its alarms then. */
    static void forget(String pkg) { synchronized (here) { here.add(pkg); } synchronized (all) { all.removeIf(o -> o.pkg.equals(pkg)); dirty.remove(pkg); } clock(pkg, new ArrayList<>()); new File(DIR, pkg).delete(); }
    /** The process of a package is no more, and with it whoever would have been called. */
    static void gone(String pkg) { synchronized (all) { all.removeIf(o -> o.l != null && o.pkg.equals(pkg)); } }

    // ---- the files ----
    private static void changed(String pkg) { synchronized (all) { dirty.add(pkg); } Later.get().keep(); }
    static void flush() { ArrayList<String> l; synchronized (all) { if (dirty.isEmpty()) return; l = new ArrayList<>(dirty); dirty.clear(); } for (String p : l) write(p); }
    private static void write(String pkg) {
        ArrayList<One> l = all();
        // (a listener is an object of the process, and one that was cancelled does nothing)
        l.removeIf(o -> !o.pkg.equals(pkg) || o.op == null || o.op.dead);
        clock(pkg, l);
        File f = new File(DIR, pkg);
        if (l.isEmpty()) { f.delete(); return; }
        Parcel p = Parcel.obtain();
        try {
            p.writeInt(FORMAT); p.writeLong(l.get(0).at); p.writeInt(l.size());
            for (One o : l) {
                p.writeInt(o.type); p.writeInt(o.flags); p.writeInt(o.tries); p.writeLong(o.at); p.writeLong(o.every); p.writeLong(o.win); Atm.put(p, o.op);
                PendingIntent s = o.info == null ? null : o.info.getShowIntent();
                p.writeInt(o.info == null ? 0 : s == null ? 1 : 2);
                if (o.info != null) p.writeLong(o.info.getTriggerTime());
                if (s != null) Atm.put(p, (Am.Pending) s.getTarget());
            }
            Apps.write(f, p.marshall());
        } catch (RuntimeException e) { Log.w("tinydroid", "alarms of " + pkg + ": " + e); } finally { p.recycle(); }
    }
    /** When the alarm clocks of each app go off, for the window: whoever closes it is told that nothing will ring then (host/src/unix/mac/window.rs). */
    private static void clock(String pkg, ArrayList<One> l) {
        File f = new File("/data/system/clocks");
        One o = null;
        for (One x : l) if (o == null && x.info != null) o = x;
        if (o == null && !f.exists()) return;
        StringBuilder b = new StringBuilder();
        if (f.exists()) try { for (String s : Apps.read(f).split("\n")) if (!s.isEmpty() && !s.startsWith(pkg + " ")) b.append(s).append('\n'); } catch (java.io.IOException e) { }
        if (o != null) b.append(pkg).append(' ').append(o.at).append('\n');
        if (b.length() == 0) f.delete(); else Apps.write(f, b.toString().getBytes());
    }
    /** When is the first thing in this file due? For jobs, too: they have the same beginning. */
    static long due(File f) {
        byte[] b = new byte[12];
        try (java.io.FileInputStream i = new java.io.FileInputStream(f)) { return i.read(b) < 12 ? 0 : java.nio.ByteBuffer.wrap(b).order(java.nio.ByteOrder.LITTLE_ENDIAN).getLong(4); } catch (java.io.IOException e) { return Long.MAX_VALUE; }
    }
    /** From now on the alarms of this package are known here, and so are the intents in them: some apps ask for one to find out whether they were stopped by force (WorkManager). */
    static void here(String pkg) {
        synchronized (here) {
            if (!here.add(pkg)) return;
            File f = new File(DIR, pkg);
            if (!f.exists()) return;
            ArrayList<One> l = new ArrayList<>();
            Parcel p = Parcel.obtain();
            try {
                byte[] b = java.nio.file.Files.readAllBytes(f.toPath());
                p.unmarshall(b, 0, b.length); p.setDataPosition(0);
                if (p.readInt() != FORMAT) return;
                p.readLong();
                long t = now();
                for (int n = p.readInt(); n > 0; n--) {
                    One o = new One();
                    o.pkg = pkg; o.type = p.readInt(); o.flags = p.readInt(); o.tries = p.readInt(); o.at = p.readLong(); o.every = p.readLong(); o.win = p.readLong(); o.op = Atm.pending(p);
                    int i = p.readInt();
                    if (i > 0) { long at = p.readLong(); o.info = new AlarmManager.AlarmClockInfo(at, i > 1 ? new PendingIntent(Atm.pending(p)) : null); }
                    // the app has other things to do first
                    if (o.at < t && pkg.equals(Pm.get().app.packageName)) o.hold = t + 2000;
                    l.add(o);
                }
            } catch (Exception e) { Log.w("tinydroid", "alarms of " + pkg + ": " + e); } finally { p.recycle(); }
            synchronized (all) { all.addAll(l); }
        }
        Later.get().wake(0);
    }
}
