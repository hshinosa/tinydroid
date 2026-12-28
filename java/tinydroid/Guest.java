package tinydroid;

import android.app.*;
import android.content.*;
import android.content.pm.*;
import android.os.*;
import android.util.ArrayMap;
import android.util.Log;
import java.lang.ref.WeakReference;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/**
 * Another app beside the one that is open, because that one talks to it: it has bound to a service of it, asked its provider, or waits for an answer from one of its pages. On a phone each would have a process.
 * Here both live in this one, and the guest has what belongs to it alone: its class loader and with that its classes and static fields, its Application, resources, folder, number (uid), permissions and
 * threads. The runtime knows whose code runs (core/src/fw/guests.rs), and what goes from one to the other goes as messages (Far). They share the main thread, the memory of native code and
 * the way to files, so this keeps two honest apps apart and holds back nobody who wants to look at the other one.
 */
final class Guest {
    final String pkg; final int uid;
    private final PackageParser.Package p;
    private LoadedApk apk;
    private Application app;
    private ClassLoader loader;
    private volatile boolean ready, gone;
    /** It is here to work in the background (Later), and nobody sees or uses it. */
    volatile boolean hidden;
    private final ArrayMap<String, IContentProvider> provs = new ArrayMap<>();
    private final ArrayList<IBinder.DeathRecipient> mourn = new ArrayList<>();
    private static final ArrayMap<String, Guest> all = new ArrayMap<>();
    /** Code of others that the app has loaded to run it itself */
    private static final ArrayMap<String, LoadedApk> codes = new ArrayMap<>();

    private Guest(PackageParser.Package p, int uid) { this.p = p; this.uid = uid; pkg = p.packageName; }

    static Guest of(String pkg) { synchronized (all) { return all.get(pkg); } }
    private static Guest of(int uid) { synchronized (all) { for (Guest g : all.values()) if (g.uid == uid) return g; return null; } }
    static List<Guest> all() { synchronized (all) { return new ArrayList<>(all.values()); } }
    static boolean is(int uid) { return of(uid) != null; }
    boolean over() { return gone; }
    static boolean gone(int uid) { Guest g = of(uid); return g != null && g.gone; }
    static ClassLoader loader(int uid) { Guest g = of(uid); return g != null ? g.loader : Boot.thread == null || Boot.thread.getApplication() == null ? null : Boot.thread.getApplication().getClassLoader(); }
    /** For the runtime, in place of what ActivityThread says about the app: whoever asks is a guest. */
    static Application app() { Guest g = of(Sys.who()); return g == null ? null : g.app; }
    static String name() { return Pm.name(Sys.who()); }

    /** It is to come. What is sent to the main thread after this finds it there. Null: it cannot, or it has fallen before. */
    static Guest call(String pkg) {
        Guest g;
        synchronized (all) {
            g = all.get(pkg);
            if (g != null) return g.gone ? null : g;
            PackageParser.Package p = Pm.get().guest(pkg);
            if (p == null) return null;
            if (all.isEmpty()) { StringBuilder s = new StringBuilder(); for (ProviderInfo q : Pm.get().providers(Pm.get().app)) if (q.authority != null) s.append(q.authority).append(';'); Sys.ours(s.toString()); }
            all.put(pkg, g = new Guest(p, Pm.uid(pkg)));
            Sys.guest(pkg, g.uid, null);
        }
        Log.i("tinydroid", "beside " + Pm.get().app.packageName + ": " + pkg + " as " + g.uid);
        new Handler(Looper.getMainLooper()).post(g::start);
        return g;
    }
    /** The same, for somebody who cannot go on without it */
    static Guest need(String pkg) {
        Guest g = call(pkg);
        if (g == null || g.ready) return g;
        Guest h = g;
        if (Looper.getMainLooper().isCurrentThread()) g.start(); else if (!Far.main(g::start)) synchronized (h) { long end = SystemClock.uptimeMillis() + 20000, t; while (!h.ready && !h.gone && (t = end - SystemClock.uptimeMillis()) > 0) try { h.wait(t); } catch (InterruptedException e) { Thread.currentThread().interrupt(); break; } }
        return g.ready ? g : null;
    }
    private boolean began;
    /** As ActivityThread.handleBindApplication does it for the app. On the main thread */
    private void start() {
        if (began) return;
        began = true;
        try { Far.as(uid, () -> { try { make(); } catch (Exception e) { throw e instanceof RuntimeException ? (RuntimeException) e : new RuntimeException(e); } }); }
        catch (Throwable e) { Log.e("tinydroid", pkg + " could not start", e); end(true); }
        synchronized (this) { ready = !gone; notifyAll(); }
    }
    @SuppressWarnings("unchecked") private static <T> T field(Class<?> c, Object o, String n) throws ReflectiveOperationException { java.lang.reflect.Field f = c.getDeclaredField(n); f.setAccessible(true); return (T) f.get(o); }
    private void make() throws Exception {
        ApplicationInfo i = Pm.get().getApplicationInfo(pkg, 0x400 | 0x80, 0);
        ArrayMap<String, WeakReference<LoadedApk>> known = field(ActivityThread.class, Boot.thread, "mPackages");
        // the app may have loaded code of it already: that stays with the app
        WeakReference<LoadedApk> was = known.get(pkg);
        if (was != null && was.get() != null) synchronized (codes) { codes.put(pkg, was.get()); }
        apk = load(i);
        known.put(pkg, new WeakReference<>(apk));
        loader = apk.getClassLoader();
        Sys.guest(pkg, uid, loader);
        Class<?> x = Class.forName("android.app.ContextImpl");
        java.lang.reflect.Method m = x.getDeclaredMethod("createAppContext", ActivityThread.class, LoadedApk.class), o = x.getDeclaredMethod("setOuterContext", Context.class);
        m.setAccessible(true); o.setAccessible(true);
        Context c = (Context) m.invoke(null, Boot.thread, apk);
        ClassLoader before = Thread.currentThread().getContextClassLoader();
        Thread.currentThread().setContextClassLoader(loader);
        try {
            app = Boot.thread.getInstrumentation().newApplication(loader, i.className == null ? "android.app.Application" : i.className, c);
            o.invoke(c, app);
            java.lang.reflect.Field f = LoadedApk.class.getDeclaredField("mApplication");
            f.setAccessible(true); f.set(apk, app);
            Guest.<ArrayList<Application>>field(ActivityThread.class, Boot.thread, "mAllApplications").add(app);
            List<ProviderInfo> l = Pm.get().providers(p);
            soon = new ArrayList<>(l);
            for (ProviderInfo q : l) serve(q);
            soon = null;
            Boot.thread.getInstrumentation().callApplicationOnCreate(app);
        } finally { Thread.currentThread().setContextClassLoader(before); }
    }
    /** Providers that are still to be made. One of them may ask another one while it is, as it may on a phone. */
    private ArrayList<ProviderInfo> soon;
    private void serve(ProviderInfo q) throws ReflectiveOperationException {
        if (!soon.remove(q)) return;
        ContentProvider v = apk.getAppFactory().instantiateProvider(loader, q.name);
        v.attachInfo(app, q);
        synchronized (provs) { for (String a : q.authority.split(";")) provs.put(a, v.getIContentProvider()); }
    }
    /** A copy of the classes of a package. ApplicationLoaders would give everybody the same one. */
    private static LoadedApk load(ApplicationInfo i) throws ReflectiveOperationException {
        LoadedApk k = new LoadedApk(Boot.thread, i, Am.compat(), null, false, (i.flags & ApplicationInfo.FLAG_HAS_CODE) != 0, false);
        ApplicationLoaders a = ApplicationLoaders.getDefault();
        ArrayMap<String, ClassLoader> l = field(ApplicationLoaders.class, a, "mLoaders");
        synchronized (l) {
            ArrayMap<String, ClassLoader> kept = new ArrayMap<>(l);
            l.clear();
            try { k.getClassLoader(); } finally { l.putAll((android.util.ArrayMap<String, ClassLoader>) kept); }
        }
        return k;
    }
    /** For the runtime: Context.createPackageContext by somebody else. What he loads from there runs in his name, with static fields of its own. */
    static LoadedApk code(String pkg) {
        synchronized (codes) {
            LoadedApk k = codes.get(pkg);
            if (k == null) try { codes.put(pkg, k = load(Pm.get().getApplicationInfo(pkg, 0x400 | 0x80, 0))); } catch (ReflectiveOperationException e) { throw new RuntimeException(e); }
            return k;
        }
    }
    /** What answers for this name; null: nobody does */
    static IContentProvider provider(String pkg, String auth) {
        IContentProvider p;
        if (pkg.equals(Pm.get().app.packageName)) { IContentProvider[] r = new IContentProvider[1]; Far.as(Pm.UID, () -> r[0] = Boot.thread.acquireExistingProvider(Boot.thread.getApplication(), auth, 0, true)); p = r[0]; }
        else {
            Guest g = call(pkg);
            if (g != null && g.soon != null && Looper.getMainLooper().isCurrentThread()) { for (ProviderInfo q : new ArrayList<>(g.soon)) if ((";" + q.authority + ";").contains(";" + auth + ";")) try { g.serve(q); } catch (ReflectiveOperationException e) { throw new RuntimeException(e); } } else g = need(pkg);
            if (g == null) return null;
            if (!pkg.equals(Pm.me())) g.hidden = false;
            synchronized (g.provs) { p = g.provs.get(auth); }
        }
        // (as somebody in another process has it, also for the guest itself: the framework keeps one for all who ask)
        try { java.lang.reflect.Constructor<?> k = Class.forName("android.content.ContentProviderProxy").getConstructor(IBinder.class); k.setAccessible(true); return p == null ? null : (IContentProvider) k.newInstance(p.asBinder()); } catch (ReflectiveOperationException e) { throw new RuntimeException(e); }
    }

    /** For the runtime: a guest wants a provider that the app has. The framework would hand it over itself, without asking whether that is for others. */
    static IContentProvider ours(String auth) { android.app.ContentProviderHolder h = Am.get().getContentProvider(null, Pm.me(), auth, 0, true); return h == null ? null : h.provider; }

    // ---- the end ----
    /** For the runtime: does somebody want to hear when that package is no longer there? */
    static void wake(int uid, IBinder.DeathRecipient r) throws RemoteException { Guest g = of(uid); if (g == null) return; synchronized (g.mourn) { if (!g.gone) { g.mourn.add(r); return; } } throw new DeadObjectException(); }
    static boolean sleep(int uid, IBinder.DeathRecipient r) { Guest g = of(uid); if (g == null) return true; synchronized (g.mourn) { return g.mourn.remove(r); } }
    /** For the runtime: it ends its process, or somebody else does */
    static void ends(int uid) { Guest g = of(uid); if (g != null) { if (!g.gone) Log.i("tinydroid", g.pkg + " ends"); g.end(false); } }
    /** From the runtime: it had something to do in the background and has not come to an end, or its native code has ended the process. A phone would end it. */
    static void late(String uid) { Guest g = of(Integer.parseInt(uid)); if (g == null || g.gone) return; g.end(true); }
    /** It is no longer there for anybody, until the app is opened again: what is left of its threads cannot be told from others that begin anew. */
    private void end(boolean fault) {
        synchronized (mourn) { if (gone) return; gone = true; }
        synchronized (this) { notifyAll(); }
        ArrayList<IBinder.DeathRecipient> l;
        synchronized (mourn) { l = new ArrayList<>(mourn); mourn.clear(); }
        Later.ended(this, fault);
        Am.get().gone(pkg);
        Atm.get().gone(pkg);
        Place.get().gone(pkg);
        Sys.still(uid);
        Sys.end(uid);
        if (Services.live.containsKey("bluetooth_manager")) Blue.left(pkg);
        for (IBinder.DeathRecipient r : l) try { r.binderDied(); } catch (RuntimeException e) { Log.w("Binder", "binderDied", e); }
    }
    /** Something has gone wrong that nobody caught. True: it was a guest, who falls alone; the app goes on. */
    static boolean fell(Throwable e) {
        if (all().isEmpty()) return false;
        int u = 0;
        Throwable c = e;
        for (int i = 0; c != null && i < 50; i++, c = c.getCause()) { int w = Sys.whose(c); if (w != 0) u = w; }
        Guest g = u == 0 ? null : of(u);
        if (g == null) return false;
        // (what is left of it stops that way, and there is nothing new in that)
        if (g.gone) return true;
        Log.e("AndroidRuntime", "FATAL EXCEPTION: " + Thread.currentThread().getName() + "\nProcess: " + g.pkg + ", PID: " + (4321 + g.uid - Pm.UID) + "\n" + Log.getStackTraceString(e));
        g.end(true);
        return true;
    }
    /** For the runtime, in place of Thread.dispatchUncaughtException */
    static void falls(Thread t, Throwable e) { if (!fell(e)) t.getUncaughtExceptionHandler().uncaughtException(t, e); }
    /** For the runtime: a guest that wants to hear of all that nobody catches. It would hear of what goes wrong in the app. */
    static void last() { }
}
