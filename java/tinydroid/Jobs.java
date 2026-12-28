// Some texts follow Android (Apache-2.0), see NOTICE
package tinydroid;

import android.app.IServiceConnection;
import android.app.job.*;
import android.content.*;
import android.content.pm.ParceledListSlice;
import android.os.*;
import android.util.Log;
import java.io.File;
import java.util.ArrayList;

/**
 * Work for later. That of the app that is open begins when it is due. That of all others is in a file for each of them; when the time has come it is read, and Later says when its app may come and do it, beside what is
 * open then. What was not finished when a process ends is still in the file, and begins once more.
 */
public abstract class Jobs extends IJobScheduler.Stub {
    static final File DIR = new File("/data/system/jobs");
    private static final int FORMAT = 2;
    /** So many at a time */
    private static final int MOST = 3;
    /** No job begins at once on a phone: apps hand over several pieces of work one after the other, and all of them belong to one round. */
    private static final int SOON = 30;
    static final class Job {
        JobInfo i; long from, until; int fails; /* who wants it */ String pkg = Pm.name(Pm.UID);
        final ArrayList<JobWorkItem> work = new ArrayList<>(), given = new ArrayList<>();
        /** while it runs */
        Run run;
        /** For one that waits until something changes: who looks, what has changed, since when and when last */
        android.database.ContentObserver eye; final java.util.LinkedHashSet<android.net.Uri> seen = new java.util.LinkedHashSet<>(); long first, last;
        boolean ripe(long t) { long wait = i.getTriggerContentUpdateDelay(), most = i.getTriggerContentMaxDelay(); synchronized (seen) { return !seen.isEmpty() && (t >= last + (wait < 0 ? 10_000 : Math.max(wait, 500)) || t >= first + (most < 0 ? 120_000 : Math.max(most, 1000))); } }
    }
    private void look(Job j) {
        if (j.i.getTriggerContentUris() == null) return;
        j.eye = new android.database.ContentObserver(h) {
            @Override public void onChange(boolean self, android.net.Uri u) { long t = now(); synchronized (j.seen) { if (j.seen.isEmpty()) j.first = t; j.last = t; if (u != null && j.seen.size() < 50) j.seen.add(u); } wake(500); }
        };
        for (JobInfo.TriggerContentUri u : j.i.getTriggerContentUris()) Boot.thread.getApplication().getContentResolver().registerContentObserver(u.getUri(), (u.getFlags() & JobInfo.TriggerContentUri.FLAG_NOTIFY_FOR_DESCENDANTS) != 0, j.eye);
    }
    private static void blind(Job j) { if (j.eye != null) { Boot.thread.getApplication().getContentResolver().unregisterContentObserver(j.eye); j.eye = null; } }
    private static Jobs me;
    static synchronized Jobs get() { if (me == null) { Jobs j = Sys.implement(Jobs.class); j.l = new ArrayList<>(); j.h = new Handler(Looper.getMainLooper()); me = j; } return me; }
    private ArrayList<Job> l;
    private Handler h;
    /** Packages whose file was read, or that have none */
    private static final java.util.HashSet<String> here = new java.util.HashSet<>();
    private static final java.util.LinkedHashSet<String> dirty = new java.util.LinkedHashSet<>();

    /** One round of a job: the service is bound as long as it takes. */
    private final class Run extends IServiceConnection.Stub {
        final Job j; IJobService s; JobParameters p; boolean over, stops;
        Run(Job j) { this.j = j; }
        /** One of an app that is not open has 8 seconds to say that it has begun, or has stopped (then it is ended), and 10 minutes for its work. */
        private void limit(boolean on) { if (!j.pkg.equals(Pm.get().app.packageName) && !Later.get().rings(j.pkg)) Sys.limit(Pm.uid(j.pkg), on ? 8000 : 0); }
        private final Runnable late = () -> { Log.i("JobServiceContext", "Client timed out while executing (no jobFinished received). Sending onStop"); halt(); };
        /** It is to stop: its time is over, or somebody else is more important. What it has not done yet is done later. */
        void halt() { if (over || stops) return; if (s == null) { end(this, true); return; } stops = true; Log.i("JobServiceContext", "to be stopped: " + j.i.getService().flattenToShortString() + " #" + j.i.getId()); limit(true); try { s.stopJob(p); } catch (RemoteException e) { h.post(() -> end(this, true)); } }
        final IJobCallback.Stub back = new IJobCallback.Stub() {
            public void acknowledgeStartMessage(int id, boolean goes) { if (!stops) limit(false); if (!goes) h.post(() -> end(Run.this, false)); }
            public void acknowledgeStopMessage(int id, boolean again) { limit(false); h.post(() -> end(Run.this, again)); }
            public void jobFinished(int id, boolean again) { h.post(() -> end(Run.this, again)); }
            public JobWorkItem dequeueWork(int id) {
                synchronized (j) {
                    if (over) return null;
                    if (j.work.isEmpty()) { if (j.given.isEmpty()) h.post(() -> end(Run.this, false)); return null; }
                    JobWorkItem w = j.work.remove(0);
                    j.given.add(w);
                    return w;
                }
            }
            public boolean completeWork(int id, int n) { synchronized (j) { return j.given.removeIf(w -> w.getWorkId() == n); } }
        };
        public void connected(ComponentName n, IBinder b, boolean dead) {
            if (dead || b == null) { h.post(() -> end(this, true)); return; }
            if (s != null || over) return;
            s = IJobService.Stub.asInterface(b);
            JobInfo i = j.i;
            android.net.Uri[] uris = null; String[] auths = null;
            synchronized (j.seen) { if (!j.seen.isEmpty()) { uris = j.seen.toArray(new android.net.Uri[0]); java.util.LinkedHashSet<String> a = new java.util.LinkedHashSet<>(); for (android.net.Uri u : uris) a.add(u.getAuthority()); auths = a.toArray(new String[0]); j.seen.clear(); } }
            p = new JobParameters(back, i.getId(), i.getExtras(), i.getTransientExtras(), i.getClipData(), i.getClipGrantFlags(), !i.isPeriodic() && now() >= j.until, uris, auths, null);
            limit(true);
            if (!j.pkg.equals(Pm.get().app.packageName)) h.postDelayed(late, Later.ms(600_000));
            try { s.startJob(p); } catch (RemoteException e) { h.post(() -> end(this, true)); }
        }
    }
    private static long now() { return System.currentTimeMillis(); }

    /** From now on the jobs of this package are known here. */
    static void here(String pkg) {
        synchronized (here) { if (!here.add(pkg)) return; }
        File f = new File(DIR, pkg);
        if (f.exists()) get().read(pkg, f);
    }
    private void read(String pkg, File f) {
        ArrayList<Job> k = new ArrayList<>();
        android.content.pm.PackageParser.Package a = Pm.get().load(pkg);
        Parcel p = Parcel.obtain();
        try {
            byte[] b = java.nio.file.Files.readAllBytes(f.toPath());
            p.unmarshall(b, 0, b.length); p.setDataPosition(0);
            if (p.readInt() != FORMAT) return;
            p.readLong();
            for (int n = p.readInt(); n > 0; n--) {
                Job j = new Job();
                j.pkg = pkg; j.i = JobInfo.CREATOR.createFromParcel(p); j.from = p.readLong(); j.until = p.readLong(); j.fails = p.readInt();
                for (int w = p.readInt(); w > 0; w--) { JobWorkItem x = new JobWorkItem(Atm.intent(p)); synchronized (this) { x.setWorkId(++ids); } j.work.add(x); }
                // (another version of the app may have it no more)
                if (a != null) for (android.content.pm.PackageParser.Service s : a.services) if (s.info.name.equals(j.i.getService().getClassName())) { k.add(j); break; }
            }
        } catch (Exception e) { Log.w("tinydroid", "jobs of " + pkg + ": " + e); } finally { p.recycle(); }
        synchronized (this) { l.addAll(k); }
        // the app has other things to do first
        wake(pkg.equals(Pm.get().app.packageName) ? 4000 : 0);
    }
    private static void changed(String pkg) { synchronized (dirty) { dirty.add(pkg); } Later.get().keep(); }
    static void save() { ArrayList<String> k; synchronized (dirty) { if (dirty.isEmpty()) return; k = new ArrayList<>(dirty); dirty.clear(); } for (String p : k) me.write(p); }
    private void write(String pkg) {
        File f = new File(DIR, pkg);
        ArrayList<Job> k = new ArrayList<>();
        // what holds something alive ends with this process
        synchronized (this) { for (Job j : l) if (j.pkg.equals(pkg) && j.i.getClipData() == null && j.i.getTransientExtras().isEmpty() && j.i.getTriggerContentUris() == null) k.add(j); }
        if (k.isEmpty()) { f.delete(); return; }
        long due = Long.MAX_VALUE;
        for (Job j : k) due = Math.min(due, Math.min(j.from, j.until));
        Parcel p = Parcel.obtain();
        p.writeInt(FORMAT); p.writeLong(due); p.writeInt(k.size());
        for (Job j : k) {
            j.i.writeToParcel(p, 0); p.writeLong(j.from); p.writeLong(j.until); p.writeInt(j.fails);
            ArrayList<JobWorkItem> w; synchronized (j) { w = new ArrayList<>(j.given); w.addAll(j.work); }
            p.writeInt(w.size());
            for (JobWorkItem x : w) Atm.put(p, x.getIntent());
        }
        Apps.write(f, p.marshall());
        p.recycle();
    }

    // ---- for Later ----
    /** Look now what can begin. */
    static void wake() { if (me != null) me.wake(0); }
    static boolean runs(String pkg) { if (me == null) return false; synchronized (me) { for (Job j : me.l) if (j.run != null && j.pkg.equals(pkg)) return true; return false; } }
    private ArrayList<Run> all(String pkg) { ArrayList<Run> r = new ArrayList<>(); synchronized (this) { for (Job j : l) if (j.run != null && j.pkg.equals(pkg)) r.add(j.run); } return r; }
    static void halt(String pkg) { if (me != null) for (Run r : me.all(pkg)) r.halt(); }
    /** The process of a package is no more. As on a phone, what it was at is tried again, later each time. */
    static void gone(String pkg) { if (me != null) for (Run r : me.all(pkg)) me.end(r, true); }
    /** When can the next job of this package begin? */
    static long next(String pkg) { long n = Long.MAX_VALUE; if (me != null) synchronized (me) { for (Job j : me.l) if (j.pkg.equals(pkg) && j.eye == null) n = Math.min(n, Math.min(j.from, j.until)); } return n; }
    static void forget(String pkg) {
        synchronized (here) { here.add(pkg); }
        if (me != null) synchronized (me) { for (Job j : new ArrayList<>(me.l)) if (j.pkg.equals(pkg)) me.drop(j); }
        synchronized (dirty) { dirty.remove(pkg); }
        new File(DIR, pkg).delete();
    }

    private Job find(int id) { String me = Pm.me(); here(me); for (Job j : l) if (j.i.getId() == id && j.pkg.equals(me)) return j; return null; }
    private synchronized int put(JobInfo i, JobWorkItem w) {
        ComponentName n = i.getService();
        android.content.pm.ServiceInfo s = Pm.get().getServiceInfo(n, 0, 0);
        if (s == null || !s.packageName.equals(Pm.me())) throw new IllegalArgumentException("No such service " + n);
        if (!android.Manifest.permission.BIND_JOB_SERVICE.equals(s.permission)) throw new IllegalArgumentException("Scheduled service " + n + " does not require android.permission.BIND_JOB_SERVICE permission");
        Job old = find(i.getId());
        if (w != null && old != null) { synchronized (old) { w.setWorkId(++ids); old.work.add(w); } changed(old.pkg); wake(SOON); return JobScheduler.RESULT_SUCCESS; }
        cancel(i.getId());
        Job j = new Job();
        j.i = i; j.pkg = Pm.me();
        long t = now();
        // (one more: `t` may have begun almost a millisecond ago, and a job never starts too early)
        j.from = t + (i.isPeriodic() ? i.getIntervalMillis() - i.getFlexMillis() : i.hasEarlyConstraint() && i.getMinLatencyMillis() > 0 ? i.getMinLatencyMillis() + 1 : 0);
        j.until = !i.isPeriodic() && i.hasLateConstraint() ? t + i.getMaxExecutionDelayMillis() : Long.MAX_VALUE;
        if (w != null) { w.setWorkId(++ids); j.work.add(w); }
        l.add(j);
        changed(j.pkg);
        look(j);
        wake(SOON);
        return JobScheduler.RESULT_SUCCESS;
    }
    private int ids;
    public int schedule(JobInfo i) { return put(i, null); }
    public int enqueue(JobInfo i, JobWorkItem w) { return put(i, w); }
    public int scheduleAsPackage(JobInfo i, String pkg, int user, String tag) { return put(i, null); }
    public synchronized void cancel(int id) { Job j = find(id); if (j != null) drop(j); }
    private void drop(Job j) { l.remove(j); blind(j); changed(j.pkg); if (j.run != null) stop(j.run); }
    public synchronized void cancelAll() { { String me = Pm.me(); here(me); for (Job j : new ArrayList<>(l)) if (j.pkg.equals(me)) cancel(j.i.getId()); } }
    public synchronized ParceledListSlice getAllPendingJobs() { ArrayList<JobInfo> r = new ArrayList<>(); { String me = Pm.me(); here(me); for (Job j : l) if (j.pkg.equals(me)) r.add(j.i); } return new ParceledListSlice<>(r); }
    public synchronized JobInfo getPendingJob(int id) { Job j = find(id); return j == null ? null : j.i; }

    private final Runnable pump = this::pump;
    private void wake(long ms) { h.removeCallbacks(pump); h.postDelayed(pump, ms); }
    /** (nobody at it for half an hour: that is what "idle" means on a phone that lies there) */
    private static boolean may(JobInfo i) { return (i.getRequiredNetwork() == null || Misc.online() && i.getRequiredNetwork().networkCapabilities.satisfiedByNetworkCapabilities(Misc.Net.caps())) && (!i.isRequireDeviceIdle() || Sys.idle() > Later.ms(1800_000)); }
    private synchronized void pump() {
        long t = now(), next = Long.MAX_VALUE;
        String app = Pm.get().app.packageName;
        if (Atm.get().going()) return;
        int n = 0;
        for (Job j : l) if (j.run != null) n++;
        for (Job j : new ArrayList<>(l)) {
            if (j.run != null) continue;
            boolean due = t >= j.until || t >= j.from && may(j.i) && (j.eye == null || j.ripe(t));
            if (!due) { long w = Math.min(j.from, j.until); next = Math.min(next, w > t ? w - t : j.eye != null ? j.seen.isEmpty() ? Long.MAX_VALUE : 250 : 15_000); continue; }
            if (n >= MOST) continue;
            // an app that is not open does it when it suits everybody
            if (!j.pkg.equals(app)) { long w = Later.get().job(j.pkg); if (w != 0) { if (w > 0) next = Math.min(next, w); continue; } }
            n++;
            j.run = new Run(j);
            Am am = Am.get();
            if (am.bind(j.i.getService(), null, j.run, Context.BIND_AUTO_CREATE) == 0) { j.run = null; l.remove(j); changed(j.pkg); if (!j.pkg.equals(app)) h.post(() -> Later.get().check()); }
        }
        if (next != Long.MAX_VALUE) wake(Math.min(next, 3600_000));
    }
    private void stop(Run r) { if (r.over) return; if (r.s != null) try { r.s.stopJob(r.p); } catch (RemoteException e) { } end(r, false); }
    private synchronized void end(Run r, boolean again) {
        if (r.over) return;
        r.over = true;
        h.removeCallbacks(r.late);
        Job j = r.j;
        Far.as(Pm.uid(j.pkg), () -> Am.get().unbindService(r));
        if (j.run == r) j.run = null;
        changed(j.pkg);
        if (!j.pkg.equals(Pm.get().app.packageName)) h.post(() -> Later.get().check());
        if (!l.contains(j)) { wake(0); return; }
        long t = now();
        synchronized (j) { j.work.addAll(0, j.given); j.given.clear(); }
        if (again) {
            JobInfo i = j.i;
            long d = i.getInitialBackoffMillis();
            d = i.getBackoffPolicy() == JobInfo.BACKOFF_POLICY_LINEAR ? d * (j.fails + 1) : d << Math.min(j.fails, 20);
            j.fails++;
            j.from = t + Math.min(Math.max(d, 10_000), 5 * 3600_000L); j.until = Long.MAX_VALUE;
        } else if (j.i.isPeriodic()) { j.fails = 0; j.from = t + j.i.getIntervalMillis(); }
        else if (j.work.isEmpty()) { l.remove(j); blind(j); }
        wake(0);
    }
}
