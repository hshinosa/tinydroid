package tinydroid;

import android.app.*;
import android.os.*;
import android.util.ArrayMap;
import android.util.Log;
import java.io.File;
import java.util.ArrayList;

/**
 * What apps do while nobody has them open: their alarms (Alarms) and their jobs (Jobs), beside the home screen or beside another app, as a guest there (Guest). docs/architecture.md, "Work in the background", says why
 * it is done that way. The rules, which are close to those of a phone:
 * - One app at a time. An alarm that is due now does not wait for a job: that one stops and goes on later.
 * - An alarm with a certain time goes off then. Everything else waits until nobody has touched the device for a while, and for the end of a game.
 * - 10 seconds for an alarm, 10 minutes for a job (and 10 minutes of jobs in an hour), some seconds between two apps. Who takes longer is ended.
 * - Who falls waits for a minute, then for ten, and the third time until somebody opens the app.
 * - Nothing for an app that was never open, or was stopped by force: there is no file for it then. Nothing for one that the user does not want to work in the background.
 */
final class Later {
    /** Who works right now: if the process ends and this is still there, it was his fault, or may have been. And what is known about those who fell or worked a lot */
    private static final File BUSY = new File("/data/system/busy"), FILE = new File("/data/system/later");
    /** To come up, and to deal with one alarm */
    private static final int UP = 20_000, RING = 10_000;
    private static final long MINUTE = 60_000, HOUR = 60 * MINUTE, NEVER = -1;
    /** For tests, which do not want to wait: everything here goes so many times faster. */
    private static final int FAST = Math.max(1, SystemProperties.getInt("debug.later", 1));
    static long ms(long n) { return n / FAST; }
    private static long now() { return System.currentTimeMillis(); }
    private static Later me;
    static synchronized Later get() { if (me == null) me = new Later(); return me; }
    private final Handler h = new Handler(Looper.getMainLooper());
    private final long born = SystemClock.uptimeMillis();

    /** The app that works in the background now: `rings` while it has alarms to deal with, `o` the one that it is at */
    private static final class Work { final String pkg; final Guest g; final long since = now(); boolean rings; Alarms.One o; Work(String pkg, Guest g) { this.pkg = pkg; this.g = g; } }
    private Work cur;
    private String last = ""; private long over, pause;
    /** When apps were last woken by an alarm */
    private final ArrayMap<String, Long> rang = new ArrayMap<>();
    /** Files that nobody had to read yet, and when that will be */
    private ArrayMap<String, Long> alarms, jobs;

    /** A new process, for an app or the home screen */
    static void begin() {
        String app = Pm.get().app.packageName;
        if (BUSY.exists()) { String p = ""; try { p = Apps.read(BUSY); } catch (java.io.IOException e) { } BUSY.delete(); if (!p.equals(app)) { Log.e("tinydroid", "the last process ended while " + p + " worked in the background"); get().fault(p); } }
        // who is opened begins with a clean sheet
        if (FILE.exists()) get().know(app, null);
        if (some(Alarms.DIR) || some(Jobs.DIR)) get().wake(ms(home() ? 1500 : 4000));
    }
    private static boolean some(File d) { String[] l = d.list(); return l != null && l.length > 0; }
    private static boolean home() { return Pm.get().home(); }
    /** The process ends, and another one takes its place. */
    static void leave() { Alarms.flush(); Jobs.save(); BUSY.delete(); }
    private final Runnable keep = () -> { Alarms.flush(); Jobs.save(); };
    /** Something has changed that has to outlive this process, and maybe more will in a moment. */
    void keep() { if (!h.hasCallbacks(keep)) h.postDelayed(keep, 100); }
    /** From the runtime: the clock on the wall has jumped by so many ms, mostly because the computer has slept. Timers that count the time in between do not know. */
    static void slept(String by) { long n = Long.parseLong(by); if (n < 0) Alarms.set(n); Later l = get(); l.wake(0); l.rest(0); Jobs.wake(); Sync.slept(); }

    // ---- when it is time ----
    private final Runnable turn = this::turn;
    private long at = Long.MAX_VALUE;
    /** Look again in so many ms, or earlier if that was said before. */
    synchronized void wake(long ms) {
        long t = SystemClock.uptimeMillis(), n = t + Math.min(Math.max(ms, 0), HOUR);
        if (n >= at) return;
        at = n;
        h.removeCallbacks(turn); h.postAtTime(turn, n);
    }
    private static ArrayMap<String, Long> files(File d) { ArrayMap<String, Long> m = new ArrayMap<>(); File[] l = d.listFiles(); if (l != null) for (File f : l) if (!f.getName().endsWith("~")) m.put(f.getName(), Alarms.due(f)); return m; }
    private void turn() {
        synchronized (this) { at = Long.MAX_VALUE; }
        if (Atm.get().going()) return;
        if (alarms == null) { alarms = files(Alarms.DIR); jobs = files(Jobs.DIR); }
        long t = now(), next = Long.MAX_VALUE;
        for (int i = alarms.size() - 1; i >= 0; i--) if (alarms.valueAt(i) <= t) { String p = alarms.keyAt(i); alarms.removeAt(i); Alarms.here(p); } else next = Math.min(next, alarms.valueAt(i));
        for (int i = jobs.size() - 1; i >= 0; i--) if (jobs.valueAt(i) <= t) { String p = jobs.keyAt(i); jobs.removeAt(i); Jobs.here(p); } else next = Math.min(next, jobs.valueAt(i));
        String app = Pm.get().app.packageName;
        for (Alarms.One o : Alarms.all()) {
            if (o.when() > t) { next = Math.min(next, o.when()); continue; }
            if (o.l != null || o.pkg.equals(app)) {
                int n = Alarms.take(o, t, 0);
                if (o.every > 0) next = Math.min(next, o.at);
                try { if (o.l != null) o.l.doAlarm(new IAlarmCompleteListener.Stub() { public void alarmComplete(IBinder b) { } }); else o.op.fire(0, Alarms.more(o, n), null, 0, null, 0, 0, null); } catch (RemoteException | RuntimeException e) { Log.w("AlarmManager", "Failure sending alarm.", e); }
                continue;
            }
            if (cur != null && cur.pkg.equals(o.pkg)) { if (!cur.rings) { cur.rings = true; h.post(this::ring); } continue; }
            long w = may(o.pkg, t < o.at + o.win, o.info != null);
            if (w == NEVER) continue;
            // (one that has to be on time stops the job of somebody else)
            if (w == 0 && cur != null) { Jobs.halt(cur.pkg); w = 100; }
            if (w > 0) { next = Math.min(next, t + w); continue; }
            if (begin(o.pkg)) { cur.rings = true; h.post(this::ring); }
        }
        if (next != Long.MAX_VALUE) wake(next - t);
    }
    /** May this package, which is not open, do something now? 0: yes; ms: ask again then; NEVER: not in this process. `soft`: it can wait. `clock`: somebody has set an alarm clock */
    private long may(String pkg, boolean soft, boolean clock) {
        if (Atm.get().going()) return 1000;
        Guest g = Guest.of(pkg);
        if (g != null && g.over()) { rest(2000); return NEVER; }
        if (!Setelan.works(pkg)) return NEVER;
        long t = now(), up = SystemClock.uptimeMillis();
        long[] k = know(pkg);
        if (k[0] >= 3) return NEVER;
        if (k[0] > 0 && t < k[1]) return k[1] - t;
        // the one that is open uses it right now: then it is not in the background
        if (g != null && !g.hidden && (cur == null || cur.pkg.equals(pkg)) && Am.get().busy(pkg)) return 0;
        // the app that somebody has just opened comes first
        long young = born + ms(home() ? 1500 : 4000) - up;
        if (young > 0) return young;
        if (cur != null) return cur.pkg.equals(pkg) ? 0 : soft || cur.rings ? 500 : 0;
        boolean same = pkg.equals(last) && up - over < ms(10_000);
        if (!same && up < pause) return pause - up;
        if (!soft) { Long r = rang.get(pkg); return clock || r == null ? 0 : Math.max(0, r + ms(10_000) - up); }
        // it was woken a moment ago, and that has given it something to do
        if (same) return 0;
        if (Setelan.playing) return 30_000;
        if (!home() && g == null) { int n = 0; for (Guest x : Guest.all()) if (x.hidden) n++; if (n >= 2) return 5 * MINUTE; }
        return Math.max(0, ms(home() ? 2000 : 30_000) - Sys.idle());
    }
    /** It is loaded, if it is not there yet. What is sent to the main thread after this finds it there. */
    private boolean begin(String pkg) {
        boolean was = Guest.of(pkg) != null;
        Apps.write(BUSY, pkg.getBytes());
        Guest g = Guest.call(pkg);
        if (g == null) { Log.w("tinydroid", "nobody is there any more to work in the background: " + pkg); BUSY.delete(); forget(pkg); return false; }
        if (!was) g.hidden = true;
        cur = new Work(pkg, g);
        Sys.limit(g.uid, UP);
        return true;
    }
    /** The next alarm of the one who works now */
    private void ring() {
        Work w = cur;
        if (w == null || !w.rings || w.o != null) return;
        long t = now();
        Alarms.One o = null;
        for (Alarms.One x : Alarms.all()) if (o == null && x.l == null && x.pkg.equals(w.pkg) && x.when() <= t) o = x;
        if (o == null) { w.rings = false; Sys.limit(w.g.uid, 0); check(); return; }
        // the process has ended twice while this one went off: enough
        if (o.tries > 1) { Alarms.drop(o); h.post(this::ring); return; }
        w.o = o;
        int n = Alarms.take(o, t, ms(MINUTE));
        Alarms.flush();
        rang.put(w.pkg, SystemClock.uptimeMillis());
        Log.i("tinydroid", "alarm of " + w.pkg + (t - o.at > 1000 && o.every == 0 ? ", late by " + (t - o.at) / 1000 + " s" : ""));
        Sys.limit(w.g.uid, (int) ms(RING));
        Alarms.One x = o;
        Am.get().ring(o.op, Alarms.more(o, n), () -> h.post(() -> { if (cur != w || w.o != x) return; if (x.every == 0) Alarms.drop(x); w.o = null; ring(); }));
    }

    /** Is this package dealing with an alarm? */
    boolean rings(String pkg) { return cur != null && cur.o != null && cur.pkg.equals(pkg); }

    // ---- jobs (Jobs) ----
    /** May a job of this package begin now? 0: yes, and it counts from now on */
    long job(String pkg) {
        if (cur != null && cur.pkg.equals(pkg)) return 0;
        long w = may(pkg, true, false), t = now();
        if (w != 0) return w;
        long[] k = know(pkg);
        if (!Setelan.stays(pkg) && t - k[2] < HOUR && t >= k[2] && k[3] > 10 * MINUTE) return k[2] + HOUR - t;
        return begin(pkg) ? 0 : NEVER;
    }
    /** One of its jobs is done. */
    void check() {
        Work w = cur;
        if (w == null || w.rings || Jobs.runs(w.pkg)) return;
        cur = null;
        long t = now();
        long[] k = know(w.pkg);
        if (t - k[2] >= HOUR || t < k[2]) { k[2] = t; k[3] = 0; }
        k[3] += t - w.since;
        k[0] = k[1] = 0;
        // (nobody has to write down that somebody has worked for a second)
        know(w.pkg, k[3] > MINUTE ? k : null);
        done(w);
    }
    private void done(Work w) {
        BUSY.delete();
        Sys.limit(w.g.uid, 0);
        last = w.pkg; over = SystemClock.uptimeMillis(); pause = over + ms(3000);
        h.removeCallbacks(still); h.postDelayed(still, ms(MINUTE));
        wake(0); Jobs.wake(); rest(ms(20_000));
    }
    private final Runnable still = () -> { if (cur == null) for (Guest g : Guest.all()) if (g.hidden && !g.over() && !Atm.get().shows(g.pkg)) Am.get().still(g.pkg); };

    // ---- those that fall ----
    /** A guest is no longer there. `fault`: it did not want that */
    static void ended(Guest g, boolean fault) {
        Later l = get();
        Alarms.gone(g.pkg);
        Work w = l.cur;
        boolean mine = w != null && w.g == g;
        if (mine) { l.cur = null; if (w.o != null && w.o.every == 0) Alarms.drop(w.o); }
        if (fault && (mine || g.hidden)) l.fault(g.pkg);
        l.h.post(() -> { Jobs.gone(g.pkg); if (mine) l.done(w); else l.rest(2000); });
    }
    private void fault(String pkg) {
        long[] k = know(pkg);
        k[0]++; k[1] = now() + ms(k[0] == 1 ? MINUTE : 10 * MINUTE);
        know(pkg, k);
        Log.w("tinydroid", pkg + (k[0] < 3 ? " may work in the background again in " + (k[1] - now()) / 1000 + " s" : " has fallen three times in the background, and does nothing there until it is opened"));
    }
    /** Is this a guest that nobody sees or uses? */
    static boolean hidden(String pkg) { Guest g = Guest.of(pkg); return g != null && g.hidden && !Atm.get().shows(pkg); }
    /** How often it has fallen, when it may go on, when an hour of jobs began, how long they have worked in it */
    private static long[] know(String pkg) {
        long[] k = new long[4];
        if (FILE.exists()) try { for (String s : Apps.read(FILE).split("\n")) if (s.startsWith(pkg + " ")) { String[] w = s.split(" "); for (int i = 0; i < 4; i++) k[i] = Long.parseLong(w[i + 1]); } } catch (java.io.IOException | RuntimeException e) { }
        return k;
    }
    private void know(String pkg, long[] k) {
        ArrayList<String> l = new ArrayList<>();
        boolean had = false;
        if (FILE.exists()) try { for (String s : Apps.read(FILE).split("\n")) if (s.startsWith(pkg + " ")) had = true; else if (!s.isEmpty()) l.add(s); } catch (java.io.IOException e) { }
        if (k == null && !had) return;
        if (k != null) l.add(pkg + " " + k[0] + " " + k[1] + " " + k[2] + " " + k[3]);
        if (l.isEmpty()) FILE.delete(); else Apps.write(FILE, String.join("\n", l).getBytes());
    }

    // ---- afterwards ----
    private final Runnable tidy = this::tidy;
    private void rest(long ms) { if (!home() || Guest.all().isEmpty()) return; h.removeCallbacks(tidy); h.postDelayed(tidy, ms); }
    /**
     * What a guest has loaded stays with its process, and that of the home screen is a small one that is there for hours. So when the work is done, nobody is at it and nothing more is to come soon, the home screen begins
     * anew: that takes a moment, nobody sees it, and all is as if nobody had been there. Beside another app the guest stays until that one is left.
     */
    private void tidy() {
        if (!home() || cur != null || Guest.all().isEmpty() || Atm.get().going()) return;
        boolean gone = false;
        long t = now(), next = Long.MAX_VALUE;
        for (Guest g : Guest.all()) {
            if (g.over()) { gone = true; continue; }
            if (Am.get().busy(g.pkg) || Atm.get().shows(g.pkg)) { rest(ms(10_000)); return; }
            next = Math.min(next, Math.min(Alarms.next(g.pkg), Jobs.next(g.pkg)));
        }
        long calm = ms(gone ? 2000 : 10_000) - Sys.idle();
        if (calm > 0 || !Atm.get().rests()) { rest(Math.max(calm, 1000)); return; }
        if (!gone && next - t < ms(2 * MINUTE)) { rest(Math.max(next - t, 1000) + ms(20_000)); return; }
        Log.i("tinydroid", "the work in the background is done, and the home screen begins anew");
        leave();
        Sys.host("home");
    }

    // ---- what happens to apps ----
    /** It was removed, its data were deleted, or it was stopped by force. */
    static void forget(String pkg) {
        Alarms.forget(pkg); Jobs.forget(pkg);
        Later l = get();
        l.know(pkg, null);
        if (l.alarms != null) { l.alarms.remove(pkg); l.jobs.remove(pkg); }
        end(pkg);
    }
    /** Its files are about to be others, or it is to do nothing more. */
    static void end(String pkg) { if (Guest.of(pkg) != null) Guest.ends(Pm.uid(pkg)); }

    /** From Notes. An app that rings wants to show a page over everything else, which a phone does if it lies there and nobody uses it: here, if the home screen is in front and nobody is at it. Otherwise there is the notification. */
    static void show(String pkg, Notification n) {
        if (n.fullScreenIntent == null || !hidden(pkg) || !home() || !Atm.get().rests() || Sys.idle() < ms(10_000)) return;
        Object p = n.fullScreenIntent.getTarget();
        if (p instanceof Am.Pending && ((Am.Pending) p).type == ActivityManager.INTENT_SENDER_ACTIVITY) get().h.post(() -> { if (hidden(pkg) && Atm.get().rests()) Atm.get().show(pkg, (Am.Pending) p); });
    }
}
