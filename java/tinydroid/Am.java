// Some texts follow Android (Apache-2.0), see NOTICE
package tinydroid;

import android.app.*;
import android.content.*;
import android.content.pm.*;
import android.content.res.CompatibilityInfo;
import android.content.res.Configuration;
import android.os.*;
import android.util.Log;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;

/** Activity manager for one app in one process, and for those that live beside it because it talks to them (Guest): services, broadcasts and providers. */
public abstract class Am extends IActivityManager.Stub {
    private static Am me;
    static Am get() { if (me == null) me = Sys.implement(Am.class); return me; }

    IApplicationThread app;
    static final int PROC_TOP = 2;
    /** Memory is short: the app gives back what it only keeps to be quicker, as it would on a small phone. */
    static void shortage(String level) { try { if (get().app != null) get().app.scheduleTrimMemory(Integer.parseInt(level)); } catch (RemoteException e) { } }
    static CompatibilityInfo compat() { return CompatibilityInfo.DEFAULT_COMPATIBILITY_INFO; }

    public void attachApplication(IApplicationThread t, long seq) {
        app = t;
        Probe test = Probe.asked(Boot.intent);
        // (`am instrument` has looked already, but others can start this process, too)
        if (test != null && (test.name == null || !test.name.getPackageName().equals(Pm.get().app.packageName))) {
            Apps.App of = test.name == null ? null : Apps.find(test.name.getPackageName());
            if (of == null || Apps.other(Boot.file, of)) { Log.e("tinydroid", "Permission Denial: starting instrumentation " + test.name + ": it does not have a signature matching the target " + Pm.get().app.packageName); Probe.now = test = null; Boot.intent = ""; }
        }
        if (test != null && !test.name.getPackageName().equals(Pm.get().app.packageName)) try { Pm.get().read(Apps.find(test.name.getPackageName()).file); } catch (Exception e) { Log.e("tinydroid", "instrument", e); }
        // how the device has to be held is up to what it begins with, and the app is to find it like that
        Atm.get().hold();
        if (test == null) Atm.get().begin(Boot.intent);
        try {
            Pm pm = Pm.get();
            ApplicationInfo ai = pm.getApplicationInfo(pm.app.packageName, 0x400 | 0x80, 0);
            Bundle core = new Bundle();
            core.putString("time_12_24", Boot.hours());
            core.putInt("debug_view_attributes", 0);
            t.bindApplication(ai.processName, ai, ProviderInfoList.fromList(pm.providers()), test == null ? null : test.name, null, test == null ? null : test.args, test, test == null ? null : Sys.implement(Probe.Hand.class), Adb.debug(ai), false, false, false, false,
                new Configuration(Boot.config()), compat(), null, core, "unknown", null, null, new long[0]);
        } catch (RemoteException e) { throw new RuntimeException(e); }
        Boot.clock();
        Setelan.moved();
        Atm.get().go();
    }

    /** The app waits for a debugger (`am start -D`), or has got one. */
    public void showWaitingForDebugger(IApplicationThread t, boolean waiting) { if (waiting) Sys.host("toast 9000 " + Sys.tr("The app waits for a debugger")); }

    // ---- tests ----
    public void finishInstrumentation(IApplicationThread t, int code, Bundle results) {
        Probe p = Probe.now;
        if (p == null) return;
        p.instrumentationFinished(p.name, code, results);
        if (SystemProperties.getBoolean("debug.probe", false)) Runtime.getRuntime().halt(0);
        Sys.host("home");
    }
    public void startDelegateShellPermissionIdentity(int uid, String[] perms) { Probe.shell = Probe.now != null; Probe.only = perms == null ? null : new android.util.ArraySet<>(perms); }
    public void stopDelegateShellPermissionIdentity() { Probe.shell = false; Probe.only = null; }

    // ---- broadcasts ----
    static class Rec { IIntentReceiver r; IntentFilter f; String perm, pkg; }
    final ArrayList<Rec> recs = new ArrayList<>();
    static Intent battery() {
        Intent i = new Intent(Intent.ACTION_BATTERY_CHANGED);
        i.putExtra("level", 80); i.putExtra("scale", 100); i.putExtra("status", 3); i.putExtra("health", 2); i.putExtra("plugged", 0); i.putExtra("present", true); i.putExtra("voltage", 3900); i.putExtra("temperature", 280); i.putExtra("technology", "Li-ion");
        return i;
    }
    public Intent registerReceiverWithFeature(IApplicationThread c, String pkg, String feat, IIntentReceiver r, IntentFilter f, String perm, int user, int flags) {
        Intent sticky = null;
        if (f.hasAction(Intent.ACTION_BATTERY_CHANGED)) sticky = battery();
        else if (f.hasAction("android.net.conn.CONNECTIVITY_CHANGE")) sticky = new Intent("android.net.conn.CONNECTIVITY_CHANGE").putExtra("noConnectivity", !Misc.online());
        if (r != null) {
            Rec k = new Rec(); k.r = r; k.f = f; k.perm = perm; k.pkg = Pm.me(); synchronized (recs) { recs.add(k); }
            if (sticky != null) try { app.scheduleRegisteredReceiver(r, sticky, -1, null, null, false, true, 0, PROC_TOP); } catch (RemoteException e) { }
        }
        return sticky;
    }
    public Intent registerReceiver(IApplicationThread c, String pkg, IIntentReceiver r, IntentFilter f, String perm, int user, int flags) { return registerReceiverWithFeature(c, pkg, null, r, f, perm, user, flags); }
    public void unregisterReceiver(IIntentReceiver r) { synchronized (recs) { for (int i = recs.size() - 1; i >= 0; i--) if (recs.get(i).r.asBinder() == r.asBinder()) recs.remove(i); } }
    public int broadcastIntentWithFeature(IApplicationThread c, String feat, Intent i, String type, IIntentReceiver done, int code, String data, Bundle ex, String[] perms, int op, Bundle opts, boolean serialized, boolean sticky, int user) {
        i = new Intent(i);
        // whoever sends it; null: the system
        String from = c == null ? null : Pm.me();
        ArrayList<Rec> here = new ArrayList<>();
        if (i.getComponent() == null) synchronized (recs) { for (Rec k : recs) if ((i.getPackage() == null || i.getPackage().equals(k.pkg)) && Pm.match(k.f, i, type) >= 0 && holds(from, k.perm, k.pkg) && holds(k.pkg, perms, from)) here.add(k); }
        ArrayList<ResolveInfo> named = new ArrayList<>();
        // since Android 8 a message for everybody reaches only those who listen at the moment, unless it needs a permission that only related apps have
        boolean all = c == null || i.getComponent() != null || i.getPackage() != null || (i.getFlags() & Intent.FLAG_RECEIVER_INCLUDE_BACKGROUND) != 0 || Pm.get().app.applicationInfo.targetSdkVersion < 26 || related(perms);
        if (Pm.get().app != null && all && (i.getFlags() & Intent.FLAG_RECEIVER_REGISTERED_ONLY) == 0) for (ResolveInfo r : Pm.get().receivers(i, type, 0)) {
            // those of other processes would be woken for news from the system; what the app sends to one of them arrives
            if (i.getComponent() == null && Pm.aside(r.activityInfo)) continue;
            if (from != null && !from.equals(r.activityInfo.packageName) && !r.activityInfo.exported) { Log.w("BroadcastQueue", "Permission Denial: broadcasting " + i + " from " + from + ": not exported: receiver " + r.activityInfo.name); continue; }
            if (!holds(r.activityInfo.packageName, perms, from)) continue;
            if (!holds(from, r.activityInfo.permission, r.activityInfo.packageName)) { Log.w("BroadcastQueue", "Permission Denial: broadcasting " + i + " requires " + r.activityInfo.permission + " due to receiver " + r.activityInfo.name); continue; }
            named.add(r);
        }
        if (serialized) {
            // one after the other, each with what the one before has made of it: those with the highest priority first
            Turn t = new Turn();
            t.i = i; t.from = from; t.code = code; t.data = data; t.ex = ex == null ? null : new Bundle(ex); t.done = done;
            t.rest.addAll(here); t.rest.addAll(named);
            t.rest.sort((a, b) -> urgent(b) - urgent(a));
            synchronized (turns) { turns.add(t); if (turns.size() > 1) return 0; }
            step(t);
            return 0;
        }
        try {
            for (Rec k : here) app.scheduleRegisteredReceiver(k.r, over(i, from, k.pkg), code, data, ex, false, false, 0, PROC_TOP);
            for (ResolveInfo r : named) give(r, i, from, code, data, ex, false);
            if (done != null) app.scheduleRegisteredReceiver(done, i, code, data, ex, false, false, 0, PROC_TOP);
        } catch (RemoteException e) { Log.w("tinydroid", "broadcast", e); }
        return 0;
    }
    /** Has `pkg` this permission, which something of `of` asks for? The system has all. */
    private static boolean holds(String pkg, String perm, String of) { return perm == null || pkg == null || (of == null || pkg.equals(of) ? Pm.get().perm(perm, pkg) == 0 : Pm.get().may(pkg, perm, of)); }
    private static boolean holds(String pkg, String[] perms, String of) { if (perms != null) for (String p : perms) if (!holds(pkg, p, of)) return false; return true; }
    /** An intent on its way: the objects in it stay with the one who sends it if somebody else gets it. */
    private static Intent over(Intent i, String from, String to) { if (from == null || from.equals(to)) return new Intent(i); allow(i, to); return Far.copy(i); }
    private static boolean related(String[] perms) {
        if (perms == null || perms.length == 0) return false;
        for (String p : perms) { PermissionInfo x = Pm.permission(Pm.get().app, p); if (x == null || (x.protectionLevel & PermissionInfo.PROTECTION_MASK_BASE) != PermissionInfo.PROTECTION_SIGNATURE) return false; }
        return true;
    }
    private void give(ResolveInfo r, Intent i, String from, int code, String data, Bundle ex, boolean turns) throws RemoteException {
        Intent j = over(i, from, r.activityInfo.packageName); j.setComponent(new ComponentName(r.activityInfo.packageName, r.activityInfo.name));
        Boot.beside(r.activityInfo.applicationInfo);
        app.scheduleReceiver(j, r.activityInfo, compat(), code, data, ex, turns, 0, PROC_TOP);
    }
    /** A broadcast that goes from one to the next */
    private static class Turn { Intent i; String from; int code, n; String data; Bundle ex; IIntentReceiver done; final ArrayList<Object> rest = new ArrayList<>(); IBinder who; }
    private final ArrayDeque<Turn> turns = new ArrayDeque<>();
    private static int urgent(Object o) { return o instanceof Rec ? ((Rec) o).f.getPriority() : ((ResolveInfo) o).priority; }
    private void step(Turn t) {
        while (t != null) {
            try {
                if (!t.rest.isEmpty()) {
                    Object o = t.rest.remove(0);
                    int n = ++t.n;
                    t.who = o instanceof Rec ? ((Rec) o).r.asBinder() : app.asBinder();
                    // one that never says that it is ready does not hold up the others for ever
                    Turn x = t;
                    new Handler(Looper.getMainLooper()).postDelayed(() -> { synchronized (turns) { if (turns.peek() != x || x.n != n) return; x.n++; } step(x); }, 10000);
                    if (o instanceof Rec) app.scheduleRegisteredReceiver(((Rec) o).r, over(t.i, t.from, ((Rec) o).pkg), t.code, t.data, t.ex, true, false, 0, PROC_TOP); else give((ResolveInfo) o, t.i, t.from, t.code, t.data, t.ex, true);
                    return;
                }
                t.who = null;
                if (t.done != null) app.scheduleRegisteredReceiver(t.done, new Intent(t.i), t.code, t.data, t.ex, false, false, 0, PROC_TOP);
            } catch (RemoteException e) { Log.w("tinydroid", "broadcast", e); }
            synchronized (turns) { turns.poll(); t = turns.peek(); }
        }
    }
    public void finishReceiver(IBinder who, int code, String data, Bundle ex, boolean abort, int flags) {
        Turn t;
        synchronized (turns) {
            t = turns.peek();
            if (t == null || t.who != who) return;
            t.who = null; t.n++;
            t.code = code; t.data = data; t.ex = ex;
            if (abort && (t.i.getFlags() & Intent.FLAG_RECEIVER_NO_ABORT) == 0) t.rest.clear();
        }
        step(t);
    }

    /** Something has changed among the apps. */
    void news(String what, String pkg, boolean again) {
        if (app == null) return;
        Intent i = new Intent(what, android.net.Uri.fromParts("package", pkg, null)).putExtra(Intent.EXTRA_UID, Pm.uid(pkg)).putExtra(Intent.EXTRA_USER, 0).putExtra("android.intent.extra.user_handle", 0);
        if (again) i.putExtra(Intent.EXTRA_REPLACING, true);
        tell(i);
    }
    /** For everybody who has said in his manifest that he wants to know, too */
    void news(Intent i) { if (app != null) tell(i.addFlags(Intent.FLAG_RECEIVER_INCLUDE_BACKGROUND | Intent.FLAG_RECEIVER_REPLACE_PENDING)); }
    /** News from the system. */
    void tell(Intent i) { broadcastIntentWithFeature(null, null, i, null, null, 0, null, null, null, 0, null, false, false, 0); }

    // ---- services ----
    /** What a service answered to one kind of intent: it is asked once for each, as long as it lives. */
    static class Bind { Intent i; IBinder b; boolean asked, got, again, off; final ArrayList<Conn> conns = new ArrayList<>(); }
    static class Conn { IServiceConnection c; int flags; String pkg; }
    static class Svc extends Binder {
        ServiceInfo info; ComponentName n; boolean started; int id, /* its notification while it is in the foreground, and as what it is there */ note, kind; final ArrayList<Bind> binds = new ArrayList<>();
        int conns() { int k = 0; for (Bind b : binds) k += b.conns.size(); return k; }
        boolean needed() { if (started) return true; for (Bind b : binds) for (Conn c : b.conns) if ((c.flags & Context.BIND_AUTO_CREATE) != 0) return true; return false; }
        Bind bind(Intent i) { for (Bind b : binds) if (b.i.filterEquals(i)) return b; Bind b = new Bind(); b.i = new Intent(i); binds.add(b); return b; }
    }
    /** What is to be said to those who are bound: after the lock is given back, for with an executor of its own the app hears it right here. */
    private static final class Say { final IServiceConnection c; /* c null: this one stops, when all have heard it */ Svc stop; final ComponentName n; final IBinder b; final boolean dead; Say(IServiceConnection c, ComponentName n, IBinder b, boolean dead) { this.c = c; this.n = n; this.b = b; this.dead = dead; } }
    private void say(List<Say> l) { for (Say s : l) try { if (s.c != null) s.c.connected(s.n, s.b, s.dead); else app.scheduleStopService(s.stop); } catch (RemoteException e) { } }
    /** Those that run, and those that somebody waits for although nothing may start them. All that changes them has the lock of `svcs`: messages to the app wait for its queue, and
     *  a service must not be there twice, or be asked before it is made. */
    final HashMap<ComponentName, Svc> svcs = new HashMap<>(), idle = new HashMap<>();
    private ServiceInfo find(Intent i, String type) { List<ResolveInfo> l = Pm.get().services(i, type, 0x80); return l.isEmpty() ? null : l.get(0).serviceInfo; }
    /** Why may `from` not use this service of somebody else? Null: it may. */
    private static String closed(ServiceInfo s, String from) {
        if (s.packageName.equals(from)) return null;
        String why = !s.exported ? "not exported from uid " + s.applicationInfo.uid : holds(from, s.permission, s.packageName) ? null : s.permission;
        if (why != null) Log.w("ActivityManager", "Permission Denial: Accessing service " + s.packageName + "/" + s.name + " from " + from + ": " + (s.exported ? "requires " : "") + why);
        return why;
    }
    /** Whoever has it is there, or will be when the main thread gets to what comes next. (Reading its manifest takes a while: not behind the lock.) */
    private static boolean there(String pkg) { if (pkg.equals(Pm.get().app.packageName) || pkg.equals("android")) return true; Guest g = Guest.call(pkg); if (g != null && !pkg.equals(Pm.me())) g.hidden = false; return g != null; }
    private Svc svc(ServiceInfo s) throws RemoteException {
        ComponentName n = new ComponentName(s.packageName, s.name);
        Svc v = svcs.get(n);
        if (v != null) return v;
        v = idle.remove(n);
        if (v == null) { v = new Svc(); v.info = s; v.n = n; }
        svcs.put(n, v);
        Boot.beside(s.applicationInfo);
        app.scheduleCreateService(v, s, compat(), PROC_TOP);
        for (Bind b : v.binds) ask(v, b, false);
        return v;
    }
    private void ask(Svc s, Bind b, boolean again) throws RemoteException { if (b.asked && !again || b.conns.isEmpty()) return; b.asked = true; b.off = b.again = false; app.scheduleBindService(s, b.i, again, PROC_TOP); }
    /**
     * There is one process. A service that an app wants to have in another one (push, crash reports) works for itself there, and nobody
     * in this one sees whether it does: it is not started. Whoever binds to it wants to talk to it, though, and gets it here.
     */
    private final HashMap<ComponentName, Intent> put = new HashMap<>();
    public ComponentName startService(IApplicationThread c, Intent i, String type, boolean fg, String pkg, String feat, int user) {
        try {
            ServiceInfo x = find(i, type);
            if (x == null) return null;
            String from = Pm.me(), why = closed(x, from);
            if (why != null) return new ComponentName("!", why);
            if (!there(x.packageName)) return null;
            ComponentName n = new ComponentName(x.packageName, x.name);
            synchronized (svcs) { if (Pm.aside(x) && !svcs.containsKey(n)) { Log.i("tinydroid", "service of a second process not started: " + n.flattenToShortString() + " in " + x.processName); put.put(n, new Intent(i)); return n; } }
            synchronized (svcs) {
                Svc s = svc(x);
                s.started = true;
                ArrayList<ServiceStartArgs> a = new ArrayList<>();
                a.add(new ServiceStartArgs(false, ++s.id, 0, over(i, from, x.packageName)));
                app.scheduleServiceArgs(s, new ParceledListSlice<>(a));
                return s.n;
            }
        } catch (RemoteException e) { return null; }
    }
    private void drop(Svc s, List<Say> l) {
        if (s.needed() || svcs.remove(s.n) == null) return;
        if (s.note != 0) Notes.remove(s.n.getPackageName(), null, s.note, true);
        for (Bind b : s.binds) for (Conn k : b.conns) l.add(new Say(k.c, s.n, null, true));
        Say x = new Say(null, s.n, null, true); x.stop = s; l.add(x);
    }
    /** A service that somebody sees, by its notification. Without an id it goes back to being an ordinary one. */
    public void setServiceForeground(ComponentName n, IBinder t, int id, Notification x, int flags, int kind) {
        Svc s; int was;
        synchronized (svcs) {
            s = svcs.get(n);
            if (s == null || s != t) return;
            was = s.note;
            if (id != 0) {
                if (x == null) throw new IllegalArgumentException("null notification");
                if (s.info.applicationInfo.targetSdkVersion >= 28 && Pm.get().perm("android.permission.FOREGROUND_SERVICE", n.getPackageName()) != 0) throw new SecurityException("Permission Denial: startForeground from pid=" + android.os.Process.myPid() + ", uid=" + Pm.UID + " requires android.permission.FOREGROUND_SERVICE");
                int may = s.info.getForegroundServiceType();
                if (kind != -1 && (kind & may) != kind) throw new IllegalArgumentException(String.format("foregroundServiceType 0x%08X is not a subset of foregroundServiceType attribute 0x%08X in service element of manifest file", kind, may));
                s.kind = kind == -1 ? may : kind;
            } else s.kind = 0;
            s.note = id;
        }
        if (was != 0 && was != id) { if (id != 0 || (flags & android.app.Service.STOP_FOREGROUND_REMOVE) != 0) Notes.remove(n.getPackageName(), null, was, true); else Notes.release(n.getPackageName(), was); }
        if (id != 0) Notes.put(n.getPackageName(), n.getPackageName(), null, id, x, Notification.FLAG_FOREGROUND_SERVICE);
    }
    /** Has this package a service in the foreground as this? */
    boolean front(String pkg, int kind) { synchronized (svcs) { for (Svc s : svcs.values()) if (s.n.getPackageName().equals(pkg) && s.note != 0 && (s.kind & kind) != 0) return true; return false; } }
    public int getForegroundServiceType(ComponentName n, IBinder t) { synchronized (svcs) { Svc s = svcs.get(n); return s == null ? 0 : s.kind; } }
    public int stopService(IApplicationThread c, Intent i, String type, int user) {
        ArrayList<Say> l = new ArrayList<>(); int n = 0;
        for (ResolveInfo r : Pm.get().services(i, type, 0)) if (closed(r.serviceInfo, Pm.me()) != null) return -1; else synchronized (svcs) { ComponentName c1 = new ComponentName(r.serviceInfo.packageName, r.serviceInfo.name); put.remove(c1); Svc s = svcs.get(c1); if (s != null) { s.started = false; drop(s, l); n = 1; break; } }
        say(l);
        return n;
    }
    public boolean stopServiceToken(ComponentName n, IBinder t, int id) { ArrayList<Say> l = new ArrayList<>(); synchronized (svcs) { Svc s = svcs.get(n); if (s == null || id >= 0 && id != s.id) return false; s.started = false; drop(s, l); } say(l); return true; }
    public int bindIsolatedService(IApplicationThread c, IBinder token, Intent i, String type, IServiceConnection conn, int flags, String inst, String pkg, int user) {
        try {
            ServiceInfo x = find(i, type);
            if (x == null) return 0;
            String from = Pm.me();
            if (closed(x, from) != null) return -1;
            if (!there(x.packageName)) return 0;
            i = over(i, from, x.packageName);
            ComponentName n = new ComponentName(x.packageName, x.name);
            Say said = null;
            Svc s; Bind b;
            synchronized (svcs) {
            s = svcs.get(n);
            // it should run in another process by now, and here is somebody who wants to talk to it only if it does
            Intent was = put.remove(n);
            if (was != null && s == null && (flags & Context.BIND_AUTO_CREATE) == 0) { svc(x); startService(c, was, type, false, pkg, null, user); s = svcs.get(n); }
            if (s == null && (flags & Context.BIND_AUTO_CREATE) == 0) { s = idle.get(n); if (s == null) { s = new Svc(); s.info = x; s.n = n; idle.put(n, s); } }
            if (s == null) { if (Pm.aside(x)) Log.i("tinydroid", "service of a second process runs in this one: " + n.flattenToShortString() + " in " + x.processName); s = svc(x); }
            b = s.bind(i);
            Conn k = new Conn(); k.c = conn; k.flags = flags; k.pkg = from;
            b.conns.add(k);
            if (!svcs.containsKey(n)) return 1;
            if (b.got) { said = new Say(conn, s.n, b.b, false); }
            else ask(s, b, false);
            }
            if (said != null) { say(java.util.Collections.singletonList(said)); synchronized (svcs) { if (b.again && b.conns.size() == 1) ask(s, b, true); } }
            return 1;
        } catch (RemoteException e) { return 0; }
    }
    public int bindService(IApplicationThread c, IBinder token, Intent i, String type, IServiceConnection conn, int flags, String pkg, int user) { return bindIsolatedService(c, token, i, type, conn, flags, null, pkg, user); }
    /** The same for what the system does itself: a job, an account. It asks nobody whether it may. */
    int bind(ComponentName n, String action, IServiceConnection conn, int flags) { int[] r = new int[1]; Far.as(Pm.uid(n.getPackageName()), () -> r[0] = bindIsolatedService(app, null, new Intent(action).setComponent(n), null, conn, flags, null, n.getPackageName(), 0)); return r[0]; }
    /** A guest is no longer there (Guest.end): whoever is bound to it hears that. */
    void gone(String pkg) {
        ArrayList<Say> l = new ArrayList<>();
        synchronized (recs) { recs.removeIf(k -> k.pkg.equals(pkg)); }
        synchronized (svcs) {
            for (Svc s : new ArrayList<>(svcs.values())) {
                if (s.n.getPackageName().equals(pkg)) { svcs.remove(s.n); for (Bind b : s.binds) for (Conn k : b.conns) if (!k.pkg.equals(pkg)) l.add(new Say(k.c, s.n, null, true)); }
                else { boolean had = false; for (Bind b : s.binds) had |= b.conns.removeIf(k -> k.pkg.equals(pkg)); if (had) drop(s, l); }
            }
        }
        say(l);
        Notes.left(pkg);
    }
    public void publishService(IBinder t, Intent i, IBinder o) { ArrayList<Say> l = new ArrayList<>(); synchronized (svcs) { Svc s = (Svc) t; Bind b = s.bind(i); b.b = o; b.got = true; for (Conn k : b.conns) l.add(new Say(k.c, s.n, o, false)); } say(l); }
    public boolean unbindService(IServiceConnection c) {
        boolean any = false;
        ArrayList<Say> l = new ArrayList<>();
        synchronized (svcs) {
        for (HashMap<ComponentName, Svc> m : new HashMap[] { svcs, idle }) for (Svc s : new ArrayList<>(m.values())) {
            boolean hit = false;
            for (Bind b : s.binds) {
                int n = b.conns.size();
                for (int i = n - 1; i >= 0; i--) if (b.conns.get(i).c.asBinder() == c.asBinder()) b.conns.remove(i);
                if (b.conns.size() == n) continue;
                hit = true;
                if (b.conns.isEmpty() && b.asked && !b.off && m == svcs) { b.off = true; b.again = false; try { app.scheduleUnbindService(s, b.i); } catch (RemoteException e) { } }
            }
            if (!hit) continue;
            any = true;
            if (m == svcs) drop(s, l); else if (s.conns() == 0) idle.remove(s.n);
        }
        }
        say(l);
        return any;
    }
    /** The service wants to hear when somebody binds to it again; maybe somebody has done so meanwhile. */
    public void unbindFinished(IBinder t, Intent i, boolean again) { synchronized (svcs) { Svc s = (Svc) t; Bind b = s.bind(i); b.again = again; if (again && !b.conns.isEmpty() && svcs.get(s.n) == s) try { ask(s, b, true); } catch (RemoteException e) { } } }
    public IBinder peekService(Intent i, String type, String pkg) { for (ResolveInfo r : Pm.get().services(i, type, 0)) synchronized (svcs) { Svc s = svcs.get(new ComponentName(r.serviceInfo.packageName, r.serviceInfo.name)); if (s != null) for (Bind b : s.binds) if (b.got && b.i.filterEquals(i)) return b.b; } return null; }
    public List<ActivityManager.RunningServiceInfo> getServices(int max, int flags) {
        ArrayList<ActivityManager.RunningServiceInfo> l = new ArrayList<>();
        String me = Pm.me();
        synchronized (svcs) { for (Svc s : svcs.values()) { if (l.size() >= max) break; if (!s.n.getPackageName().equals(me)) continue; ActivityManager.RunningServiceInfo r = new ActivityManager.RunningServiceInfo(); r.service = s.n; r.foreground = s.note != 0; r.process = s.info.processName; r.pid = android.os.Process.myPid(); r.uid = Pm.uid(me); r.started = s.started; r.clientCount = s.conns(); l.add(r); } }
        return l;
    }

    // ---- providers ----
    public ContentProviderHolder getContentProvider(IApplicationThread c, String pkg, String auth, int user, boolean stable) {
        if ("settings".equals(auth)) {
            ProviderInfo p = new ProviderInfo(); p.authority = auth; p.name = "Settings"; p.packageName = "android"; p.applicationInfo = new ApplicationInfo(); p.applicationInfo.packageName = "android"; p.applicationInfo.uid = 1000;
            ContentProviderHolder h = new ContentProviderHolder(p);
            h.provider = Settings.get(); h.noReleaseNeeded = true;
            return h;
        }
        ProviderInfo p = Pm.get().resolveContentProvider(auth, 0x80, 0);
        if (p == null) return null;
        ContentProviderHolder h = new ContentProviderHolder(p);
        if (Store.ours(p.name)) h.provider = Store.provider(auth);
        else if (!p.packageName.equals(Pm.get().app.packageName) || !Pm.me().equals(p.packageName)) {
            String me = Pm.me();
            boolean some; synchronized (let) { some = let.stream().anyMatch(x -> { String[] w = x.split(" ", 3); return w[0].equals(me) && w[2].startsWith("content://" + auth + "/"); }); }
            if (!me.equals(p.packageName) && !p.exported && !some) throw new SecurityException("Permission Denial: opening provider " + p.name + " from " + me + " that is not exported from UID " + p.applicationInfo.uid);
            if (!some && !me.equals(p.packageName) && !holds(me, p.readPermission, p.packageName) && !holds(me, p.writePermission, p.packageName)) throw new SecurityException("Permission Denial: opening provider " + p.name + " from " + me + " requires " + p.readPermission + " or " + p.writePermission);
            h.provider = Guest.provider(p.packageName, auth);
            if (h.provider == null) return null;
        } // (what of the app is there the framework finds itself)
        h.noReleaseNeeded = true;
        return h;
    }
    /** The resolver asks here for providers that are not in use yet. */
    public String getProviderMimeType(android.net.Uri u, int user) { try (ContentProviderClient c = Boot.thread.getApplication().getContentResolver().acquireContentProviderClient(u)) { return c == null ? null : c.getType(u); } catch (RemoteException e) { return null; } }
    public void getProviderMimeTypeAsync(android.net.Uri u, int user, RemoteCallback cb) { Bundle b = new Bundle(); b.putString("result", getProviderMimeType(u, user)); cb.sendResult(b); }

    // ---- pending intents ----
    static class Pending extends IIntentSender.Stub {
        int type, code, flags; Intent[] is; IBinder token; String pkg; boolean dead;
        public void send(int rc, Intent fill, String t, IBinder wl, IIntentReceiver done, String perm, Bundle opts) { fire(rc, fill, null, 0, null, 0, 0, opts); if (done != null) try { done.performReceive(is[is.length - 1], 0, null, null, false, false, 0); } catch (RemoteException e) { } }
        /** For whoever sends it himself; null: it cannot be sent any more */
        Pending take() { synchronized (get().pend) { if (dead) return null; if ((flags & PendingIntent.FLAG_ONE_SHOT) != 0) { dead = true; get().pend.remove(this); } return this; } }
        int fire(int rc, Intent fill, IBinder to, int req, String who, int mask, int vals, Bundle opts) {
            // what it does is done by whoever has made it
            int by = Pm.uid(pkg);
            if (Sys.who() != by) { int[] r = new int[1]; Atm t = Atm.get(); Thread was = t.sender; t.sender = Thread.currentThread(); try { Far.as(by, () -> r[0] = fire(rc, fill, to, req, who, mask, vals, opts)); } finally { t.sender = was; } return r[0]; }
            Am am = get();
            // one that works once is used up now, not when it has arrived: somebody else may send it meanwhile
            if (take() == null) return -96;
            Intent i = new Intent(is[is.length - 1]);
            if (fill != null && (flags & PendingIntent.FLAG_IMMUTABLE) == 0) i.fillIn(fill, 0);
            switch (type) {
                case ActivityManager.INTENT_SENDER_ACTIVITY: Atm.get().start(i, null, to, req, who, null); break;
                case ActivityManager.INTENT_SENDER_BROADCAST: am.broadcastIntentWithFeature(am.app, null, i, i.getType(), null, rc, null, null, null, 0, null, false, false, 0); break;
                case ActivityManager.INTENT_SENDER_SERVICE: case ActivityManager.INTENT_SENDER_FOREGROUND_SERVICE: am.startService(am.app, i, i.getType(), false, pkg, null, 0); break;
            }
            return 0;
        }
    }
    /** An alarm of an app that is not open (Later). `done` is called when its receivers have dealt with it; a service or an activity goes its own way. */
    void ring(Pending p, Intent more, Runnable done) {
        IIntentReceiver heard = new IIntentReceiver.Stub() { public void performReceive(Intent i, int c, String d, Bundle b, boolean o, boolean s, int u) { done.run(); } };
        Far.as(Pm.uid(p.pkg), () -> {
            boolean dead;
            synchronized (pend) { dead = p.dead; if ((p.flags & PendingIntent.FLAG_ONE_SHOT) != 0) { p.dead = true; pend.remove(p); } }
            if (dead) { done.run(); return; }
            Intent i = new Intent(p.is[p.is.length - 1]);
            if (more != null && (p.flags & PendingIntent.FLAG_IMMUTABLE) == 0) i.fillIn(more, 0);
            if (p.type != ActivityManager.INTENT_SENDER_BROADCAST) { if (p.type == ActivityManager.INTENT_SENDER_ACTIVITY) Atm.get().start(i, i.getType(), null, -1); else startService(app, i, i.getType(), p.type == ActivityManager.INTENT_SENDER_FOREGROUND_SERVICE, p.pkg, null, 0); done.run(); return; }
            // an old app hears its own messages without saying whom they are for
            if (i.getComponent() == null && i.getPackage() == null && Pm.get().load(p.pkg).applicationInfo.targetSdkVersion < 26) i.setPackage(p.pkg);
            broadcastIntentWithFeature(app, null, i, i.getType(), heard, 0, null, null, null, 0, null, true, false, 0);
        });
    }
    /** Does this package do something that others see or need: a service in the foreground, or one that somebody else is bound to? */
    boolean busy(String pkg) { synchronized (svcs) { for (Svc s : svcs.values()) if (s.n.getPackageName().equals(pkg)) { if (s.note != 0) return true; for (Bind b : s.binds) for (Conn c : b.conns) if (!c.pkg.equals(pkg)) return true; } return false; } }
    /** An app that nobody sees has services for a minute after it was woken, as on a phone: then those stop that show no notification. */
    void still(String pkg) {
        ArrayList<Say> l = new ArrayList<>();
        synchronized (svcs) { for (Svc s : new ArrayList<>(svcs.values())) if (s.n.getPackageName().equals(pkg) && s.started && s.note == 0) { Log.w("ActivityManager", "Stopping service due to app idle: " + s.n.flattenToShortString()); s.started = false; drop(s, l); } }
        say(l);
    }
    final ArrayList<Pending> pend = new ArrayList<>();
    public IIntentSender getIntentSenderWithFeature(int type, String pkg, String feat, IBinder token, String who, int code, Intent[] is, String[] types, int flags, Bundle opts, int user) { if (pkg == null) pkg = Pm.me(); Alarms.here(pkg); synchronized (pend) {
        for (Pending p : pend) if (!p.dead && p.type == type && p.pkg.equals(pkg) && p.code == code && p.is[0].filterEquals(is[0])) {
            if ((flags & PendingIntent.FLAG_CANCEL_CURRENT) != 0) { p.dead = true; pend.remove(p); break; }
            if ((flags & PendingIntent.FLAG_UPDATE_CURRENT) != 0) p.is = is;
            return p;
        }
        if ((flags & PendingIntent.FLAG_NO_CREATE) != 0) return null;
        Pending p = new Pending(); p.type = type; p.code = code; p.is = is; p.flags = flags; p.token = token; p.pkg = pkg;
        pend.add(p);
        return p;
    } }
    public IIntentSender getIntentSender(int type, String pkg, IBinder token, String who, int code, Intent[] is, String[] types, int flags, Bundle opts, int user) { return getIntentSenderWithFeature(type, pkg, null, token, who, code, is, types, flags, opts, user); }
    public void cancelIntentSender(IIntentSender s) { synchronized (pend) { ((Pending) s).dead = true; pend.remove(s); } }
    public int sendIntentSender(IIntentSender s, IBinder wl, int code, Intent i, String type, IIntentReceiver done, String perm, Bundle opts) { int r = ((Pending) s).fire(code, i, null, 0, null, 0, 0, opts); if (done != null) try { done.performReceive(((Pending) s).is[0], code, null, null, false, false, 0); } catch (RemoteException e) { } return r; }
    public String getPackageForIntentSender(IIntentSender s) { return ((Pending) s).pkg; }
    public int getUidForIntentSender(IIntentSender s) { return Pm.uid(((Pending) s).pkg); }
    public boolean isIntentSenderAnActivity(IIntentSender s) { return ((Pending) s).type == 2; }
    // (as strange as it is there: one that names a class is none, one that names nothing is)
    public boolean isIntentSenderTargetedToPackage(IIntentSender s) { if (!(s instanceof Pending)) return false; for (Intent i : ((Pending) s).is) if (i.getPackage() != null && i.getComponent() != null) return false; return true; }

    // ---- questions about the system ----
    public Configuration getConfiguration() { return new Configuration(Boot.config()); }
    public UserInfo getCurrentUser() { return new UserInfo(0, "Owner", UserInfo.FLAG_PRIMARY | UserInfo.FLAG_ADMIN); }
    public int handleIncomingUser(int pid, int uid, int user, boolean all, boolean full, String n, String pkg) { return user; }
    public boolean isUserRunning(int u, int f) { return true; }
    public int checkPermission(String p, int pid, int uid) { return Pm.get().checkUidPermission(p, uid); }
    public int checkPermissionWithToken(String p, int pid, int uid, IBinder t) { return checkPermission(p, pid, uid); }
    /** What one package has let another one look at: package, right (1 to read, 2 to write), address. It holds as long as this process lives. What our own providers have is theirs to decide. */
    private static final java.util.HashSet<String> let = new java.util.HashSet<>();
    static void allow(Intent i, String to) {
        int f = i.getFlags() & (Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
        if (f == 0) return;
        if (i.getData() != null) allow(i.getData(), f, to);
        ClipData c = i.getClipData();
        if (c != null) for (int k = 0; k < c.getItemCount(); k++) if (c.getItemAt(k).getUri() != null) allow(c.getItemAt(k).getUri(), f, to);
    }
    private static void allow(android.net.Uri u, int f, String to) {
        ProviderInfo p = "content".equals(u.getScheme()) ? Pm.get().resolveContentProvider(u.getAuthority(), 0, 0) : null;
        // (one can only hand on what is one's own)
        if (p == null || !p.packageName.equals(Pm.me()) || !p.grantUriPermissions) return;
        synchronized (let) { for (int b = 1; b <= 2; b++) if ((f & b) != 0) let.add(to + " " + b + " " + u); }
    }
    public void grantUriPermission(IApplicationThread c, String to, android.net.Uri u, int mode, int user) { allow(u, mode, to); }
    public void revokeUriPermission(IApplicationThread c, String to, android.net.Uri u, int mode, int user) { synchronized (let) { let.removeIf(s -> { String[] w = s.split(" ", 3); return (to == null || w[0].equals(to)) && (mode & Integer.parseInt(w[1])) != 0 && w[2].startsWith(u.toString()); }); } }
    public int checkUriPermission(android.net.Uri u, int pid, int uid, int mode, int user, IBinder t) {
        String n = Pm.name(uid);
        if (Guest.all().isEmpty() || uid == 1000 || n == null) return 0;
        ProviderInfo p = Pm.get().resolveContentProvider(u.getAuthority(), 0, 0);
        if (p == null || Store.ours(p.name) || p.packageName.equals(n)) return 0;
        synchronized (let) { for (int b = 1; b <= 2; b++) if ((mode & b) != 0 && !let.contains(n + " " + b + " " + u)) return -1; }
        return 0;
    }
    public void getMemoryInfo(ActivityManager.MemoryInfo m) { m.totalMem = android.os.Process.getTotalMemory(); m.availMem = android.os.Process.getFreeMemory(); m.threshold = 32 << 20; m.lowMemory = false; }
    private ActivityManager.RunningAppProcessInfo proc() { ApplicationInfo a = Pm.get().app.applicationInfo; ActivityManager.RunningAppProcessInfo i = new ActivityManager.RunningAppProcessInfo(a.processName, android.os.Process.myPid(), new String[] { a.packageName }); i.uid = Pm.UID; i.importance = 100; i.processState = PROC_TOP; return i; }
    private ActivityManager.RunningAppProcessInfo proc(Guest g) { ActivityManager.RunningAppProcessInfo i = new ActivityManager.RunningAppProcessInfo(g.pkg, 4321 + g.uid - Pm.UID, new String[] { g.pkg }); i.uid = g.uid; i.importance = 100; i.processState = PROC_TOP; return i; }
    public List<ActivityManager.RunningAppProcessInfo> getRunningAppProcesses() { ArrayList<ActivityManager.RunningAppProcessInfo> l = new ArrayList<>(); String me = Pm.me(); for (Guest g : Guest.all()) if (g.pkg.equals(me)) l.add(proc(g)); if (l.isEmpty()) l.add(proc()); return l; }
    public void getMyMemoryState(ActivityManager.RunningAppProcessInfo i) { i.pid = android.os.Process.myPid(); i.uid = Sys.who(); i.importance = 100; i.lastTrimLevel = 0; }
    public Debug.MemoryInfo[] getProcessMemoryInfo(int[] pids) { Debug.MemoryInfo[] r = new Debug.MemoryInfo[pids.length]; for (int i = 0; i < r.length; i++) { r[i] = new Debug.MemoryInfo(); Debug.getMemoryInfo(r[i]); } return r; }
    public List<ActivityManager.RunningTaskInfo> getTasks(int max) { return Atm.get().getTasks(max); }
    public int getUidProcessState(int uid, String pkg) { return PROC_TOP; }
    public int getPackageProcessState(String p, String q) { return PROC_TOP; }
    public boolean isUidActive(int uid, String pkg) { return true; }
    public void handleApplicationCrash(IBinder a, ApplicationErrorReport.ParcelableCrashInfo c) { Atm.get().crashed = true; Log.e("tinydroid", "app crashed: " + c.exceptionClassName + ": " + c.exceptionMessage + "\n" + c.stackTrace); Sys.host("crash " + c.exceptionClassName + ": " + c.exceptionMessage); }
    public boolean handleApplicationWtf(IBinder a, String tag, boolean sys, ApplicationErrorReport.ParcelableCrashInfo c, int pid) { Log.e("tinydroid", "wtf " + tag + ": " + c.exceptionMessage); return false; }
    /**
     * Why did this app end the last times? Many ask that (WorkManager, libraries that report crashes, readers that will not open a book again on which they fell). Somebody went home or to another app: the system
     * ended it, and not because of anything it did (a phone says the same when too many are in the background). What it takes, and when that was, is written down anyway when an app is left (Atm.gone); a crash leaves a file of its own (fell). A process
     * that was killed from outside, or fell in native code, leaves nothing.
     */
    public ParceledListSlice getHistoricalProcessExitReasons(String p, int pid, int max, int user) {
        ArrayList<ApplicationExitInfo> l = new ArrayList<>();
        android.content.pm.ApplicationInfo me = Pm.get().getApplicationInfo(Pm.get().app.packageName, 0, 0);
        if (p == null || p.equals(me.packageName)) for (String e : new String[] { ".ram", ".end" }) {
            java.io.File f = new java.io.File(Apps.DIR, Apps.key(Boot.file) + e);
            if (!f.exists()) continue;
            ApplicationExitInfo x = new ApplicationExitInfo();
            boolean fell = e.equals(".end");
            x.setPid(android.os.Process.myPid()); x.setRealUid(me.uid); x.setPackageUid(me.uid); x.setDefiningUid(me.uid); x.setPackageName(me.packageName); x.setProcessName(me.processName);
            x.setReason(fell ? ApplicationExitInfo.REASON_CRASH : ApplicationExitInfo.REASON_OTHER); x.setImportance(fell ? ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND : ActivityManager.RunningAppProcessInfo.IMPORTANCE_CACHED); x.setTimestamp(f.lastModified());
            try { String t = Apps.read(f); if (fell) x.setDescription(t); else x.setRss(Long.parseLong(t.trim())); } catch (java.io.IOException | NumberFormatException n) { }
            l.add(x);
        }
        l.sort((a, b) -> Long.compare(b.getTimestamp(), a.getTimestamp()));
        return new ParceledListSlice<>(max > 0 && l.size() > max ? new ArrayList<>(l.subList(0, max)) : l);
    }
    static void fell(String why) { Apps.write(new java.io.File(Apps.DIR, Apps.key(Boot.file) + ".end"), (why.length() > 200 ? why.substring(0, 200) : why).getBytes()); }
    public ParceledListSlice getRecentTasks(int m, int f, int u) { return new ParceledListSlice<>(new ArrayList<ActivityManager.RecentTaskInfo>()); }
    // the pre-10 entry points still used by libraries
    public int startActivity(IApplicationThread c, String pkg, Intent i, String type, IBinder to, String who, int req, int flags, ProfilerInfo pi, Bundle o) { return Atm.get().start(i, type, to, req, who, null); }
    public boolean finishActivity(IBinder t, int code, Intent data, int task) { return Atm.get().finishActivity(t, code, data, task); }
    public void setRequestedOrientation(IBinder t, int o) { }
    public int getTaskForActivity(IBinder t, boolean root) { return 1; }
    public boolean moveActivityTaskToBack(IBinder t, boolean n) { Sys.host("home"); return true; }
}
