// Some texts follow Android (Apache-2.0), see NOTICE
package tinydroid;

import android.app.*;
import android.content.pm.PackageParser;
import android.content.pm.ParceledListSlice;
import android.graphics.Bitmap;
import android.os.*;
import android.service.notification.StatusBarNotification;
import android.util.ArrayMap;
import java.io.File;
import java.nio.file.Files;
import java.util.*;

import static tinydroid.Sys.tr;

/**
 * Channels for notifications stay with an app, as Android keeps them. So do the notifications, until somebody takes them away: a dot in the status bar and a list below it (Shade), whichever app is open, and on
 * the desktop of the computer if there is one. Each of them is in a file of its own, as the next app or the home screen is another process.
 */
public abstract class Notes extends INotificationManager.Stub {
    private ArrayMap<String, NotificationChannel> chans; private ArrayMap<String, NotificationChannelGroup> groups;

    /** Whose they are: those of the one who asked last */
    private String of;
    private File file() { return new File("/data/user_de/0/" + of, "channels"); }
    private void load() { load(Pm.me()); }
    private void load(String me) {
        if (chans != null && me.equals(of)) return;
        of = me;
        chans = new ArrayMap<>(); groups = new ArrayMap<>();
        File f = file();
        if (!f.exists()) return;
        Parcel p = Parcel.obtain();
        try {
            byte[] b = Files.readAllBytes(f.toPath());
            p.unmarshall(b, 0, b.length); p.setDataPosition(0);
            for (NotificationChannelGroup g : p.createTypedArrayList(NotificationChannelGroup.CREATOR)) groups.put(g.getId(), g);
            for (NotificationChannel c : p.createTypedArrayList(NotificationChannel.CREATOR)) chans.put(c.getId(), c);
        } catch (java.io.IOException | RuntimeException e) { chans.clear(); groups.clear(); } finally { p.recycle(); }
    }
    private void save() {
        Parcel p = Parcel.obtain();
        p.writeTypedList(new ArrayList<>(groups.values())); p.writeTypedList(new ArrayList<>(chans.values()));
        Apps.write(file(), p.marshall());
        p.recycle();
    }
    private NotificationChannel find(String id) { return find(id, Pm.me()); }
    private NotificationChannel find(String id, String pkg) { load(pkg); NotificationChannel c = chans.get(id); return c == null || c.isDeleted() ? null : c; }
    private ArrayList<NotificationChannel> list() { load(); ArrayList<NotificationChannel> l = new ArrayList<>(); for (NotificationChannel c : chans.values()) if (!c.isDeleted()) l.add(c); return l; }
    private NotificationChannelGroup full(NotificationChannelGroup g) { NotificationChannelGroup r = g.clone(); ArrayList<NotificationChannel> l = new ArrayList<>(); for (NotificationChannel c : list()) if (g.getId().equals(c.getGroup())) l.add(c); r.setChannels(l); return r; }

    public synchronized void createNotificationChannels(String p, ParceledListSlice l) {
        load();
        for (Object o : l.getList()) {
            NotificationChannel c = (NotificationChannel) o, old = chans.get(c.getId());
            if (c.getName() == null || c.getName().length() == 0) throw new IllegalArgumentException();
            if (c.getGroup() != null && !groups.containsKey(c.getGroup())) throw new IllegalArgumentException("NotificationChannelGroup doesn't exist");
            if (c.getImportance() < NotificationManager.IMPORTANCE_NONE || c.getImportance() > NotificationManager.IMPORTANCE_MAX) throw new IllegalArgumentException("Invalid importance level");
            if (old != null) {
                // what the user could have changed stays, even if it had been deleted; the app may only make it quieter
                old.setDeleted(false); old.setName(c.getName().toString()); old.setDescription(c.getDescription());
                if (old.getGroup() == null) old.setGroup(c.getGroup());
                if (old.getUserLockedFields() == 0 && c.getImportance() < old.getImportance()) old.setImportance(c.getImportance());
                continue;
            }
            // a copy: the app may go on changing its own
            Parcel q = Parcel.obtain();
            c.writeToParcel(q, 0); q.setDataPosition(0); c = NotificationChannel.CREATOR.createFromParcel(q); q.recycle();
            c.setBlockable(false); c.unlockFields(c.getUserLockedFields()); c.setOriginalImportance(c.getImportance());
            if (c.getLockscreenVisibility() == Notification.VISIBILITY_PUBLIC) c.setLockscreenVisibility(android.service.notification.NotificationListenerService.Ranking.VISIBILITY_NO_OVERRIDE);
            chans.put(c.getId(), c);
        }
        save();
    }
    public synchronized void createNotificationChannelGroups(String p, ParceledListSlice l) { load(); for (Object o : l.getList()) { NotificationChannelGroup g = (NotificationChannelGroup) o; groups.put(g.getId(), g.clone()); } save(); }
    public synchronized NotificationChannel getNotificationChannel(String p, int user, String q, String id) { return find(id); }
    public synchronized ParceledListSlice getNotificationChannels(String p, String q, int user) { return new ParceledListSlice<>(list()); }
    public synchronized NotificationChannel getConversationNotificationChannel(String p, int user, String q, String id, boolean parent, String talk) { for (NotificationChannel c : list()) if (id.equals(c.getParentChannelId()) && talk != null && talk.equals(c.getConversationId())) return c; return parent ? find(id) : null; }
    public synchronized void deleteNotificationChannel(String p, String id) { NotificationChannel c = find(id); if (c != null) { c.setDeleted(true); save(); } }
    public synchronized NotificationChannelGroup getNotificationChannelGroup(String p, String id) { load(); NotificationChannelGroup g = groups.get(id); return g == null ? null : full(g); }
    public synchronized ParceledListSlice getNotificationChannelGroups(String p) { load(); ArrayList<NotificationChannelGroup> l = new ArrayList<>(); for (NotificationChannelGroup g : groups.values()) l.add(full(g)); return new ParceledListSlice<>(l); }
    public synchronized void deleteNotificationChannelGroup(String p, String id) { load(); if (groups.remove(id) == null) return; for (NotificationChannel c : chans.values()) if (id.equals(c.getGroup())) c.setDeleted(true); save(); }

    /** Has the user left them on for this app? (its menu on the home screen, `appops set`) */
    static boolean may(String p) { return Ops.get().mode(AppOpsManager.OP_POST_NOTIFICATION, p) == AppOpsManager.MODE_ALLOWED; }
    static void may(String p, boolean on) { Ops.get().mode(AppOpsManager.OP_POST_NOTIFICATION, p, on ? -1 : AppOpsManager.MODE_IGNORED); }
    public boolean areNotificationsEnabled(String p) { return may(p); }
    public boolean areNotificationsEnabledForPackage(String p, int uid) { return may(p); }
    /** 0 means that the user has switched them off. */
    public int getPackageImportance(String p) { return may(p) ? NotificationManager.IMPORTANCE_UNSPECIFIED : NotificationManager.IMPORTANCE_NONE; }
    public NotificationManager.Policy getNotificationPolicy(String p) { return new NotificationManager.Policy(0, 0, 0); }
    public NotificationManager.Policy getConsolidatedNotificationPolicy() { return new NotificationManager.Policy(0, 0, 0); }

    // ---- what is shown ----
    private static final int MOST = 25;
    private static final File DIR = new File("/data/system/notes");
    /** One of them. `since`: when it came first, which is its place in the list; `until`: when it goes by itself, 0 never; `told`: what the desktop knows of it, and since when */
    static final class Note {
        final StatusBarNotification s; final String key; long since, until, at; String told;
        Note(StatusBarNotification s, String key) { this.s = s; this.key = key; }
        Notification n() { return s.getNotification(); }
        String pkg() { return s.getPackageName(); }
        /** Whoever wants it to stay is gone when its app is: then anybody may take it away */
        boolean clears() { return s.isClearable() || !here(pkg()); }
    }
    /** By their names, which are those of their files. Null: nobody has read the file yet. All that changes them has their lock. */
    private static final LinkedHashMap<String, Note> all = new LinkedHashMap<>();
    /** Those whose files are not as they are */
    private static final LinkedHashSet<String> stale = new LinkedHashSet<>();
    private static Handler h;
    /** The app that is open, or one beside it */
    private static boolean here(String pkg) { return pkg.equals(Pm.get().app.packageName) || Guest.of(pkg) != null; }
    private static String key(String pkg, int id, String tag) { return pkg + "-" + Integer.toHexString(id) + (tag == null ? "" : "-" + UUID.nameUUIDFromBytes(tag.getBytes())); }
    /** The name of a file: when it goes stands behind the "+", so that nobody has to read it for that */
    private static File file(Note x) { return new File(DIR, x.until == 0 ? x.key : x.key + "+" + x.until); }
    /** Once, when a process begins: how many there are. What is in them is read when somebody wants to see it. */
    static void begin() {
        h = new Handler(Looper.getMainLooper());
        String[] l = DIR.list();
        if (l != null) synchronized (all) {
            for (String f : l) {
                int i = f.indexOf('+');
                String k = i < 0 ? f : f.substring(0, i);
                if (f.endsWith("~")) { new File(DIR, f).delete(); continue; }
                if (i > 0) { long t = Long.parseLong(f.substring(i + 1)) - System.currentTimeMillis(); if (t <= 0) { new File(DIR, f).delete(); continue; } h.postDelayed(() -> gone(k, null), t); }
                all.put(k, null);
            }
        }
        if (!all.isEmpty()) Sys.host("notes " + all.size());
        if (!desk()) return;
        Senses.on("desk", v -> { if (v.equals("yes")) { sync(); return; } state = v; if (said != null) said.run(); });
        // what somebody has done on the desktop may be what this process was started for: it was said before anybody listened
        String was = Senses.last("note");
        if (was != null) h.post(() -> told(was));
        boolean[] twice = { was != null };
        Senses.on("note", v -> { if (twice[0] && v.equals(was)) twice[0] = false; else told(v); });
    }
    /** Those of one app, or of all of them (null), the oldest first */
    private static List<Note> read(String pkg) {
        ArrayList<Note> r = new ArrayList<>();
        boolean less = false;
        synchronized (all) {
            for (String k : new ArrayList<>(all.keySet())) {
                String p = k.substring(0, k.indexOf('-'));
                if (pkg != null && !pkg.equals(p)) continue;
                Note x = all.get(k);
                if (x == null) { x = load(k, p); if (x == null) { drop(k); less = true; continue; } all.put(k, x); }
                r.add(x);
            }
        }
        if (less) changed(null);
        r.sort((a, b) -> Long.compare(a.since, b.since));
        return r;
    }
    static List<Note> shown() { return read(null); }
    private static Note get(String key) { synchronized (all) { if (!all.containsKey(key)) return null; } for (Note x : read(key.substring(0, key.indexOf('-')))) if (x.key.equals(key)) return x; return null; }
    /** One that was opened before the home screen has looked into it is there as well. */
    private static Apps.App app(String pkg) { Apps.App a = Apps.find(pkg); if (a == null) for (String f : Apps.fresh()) if (!Bundles.named(f)) Apps.add(f); return a != null ? a : Apps.find(pkg); }
    private static final int FORMAT = 1;
    private static Note load(String key, String pkg) {
        File f = null;
        for (String n : DIR.list()) if (n.equals(key) || n.startsWith(key + "+")) f = new File(DIR, n);
        // (its app may have been taken away by somebody who does not know us)
        PackageParser.Package a = f == null || !here(pkg) && app(pkg) == null ? null : Pm.get().load(pkg);
        if (a == null) return null;
        Parcel p = Parcel.obtain();
        try {
            byte[] b = Files.readAllBytes(f.toPath());
            p.unmarshall(b, 0, b.length); p.setDataPosition(0);
            if (p.readInt() != FORMAT) return null;
            long since = p.readLong(), until = p.readLong(), at = p.readLong(); int id = p.readInt(); String tag = p.readString(), op = p.readString(), told = p.readString();
            Parcel q = Atm.kept(p);
            Notification n = Notification.CREATOR.createFromParcel(q);
            q.recycle();
            // its pictures are where the app is now
            n.extras.putParcelable(Notification.EXTRA_BUILDER_APPLICATION_INFO, a.applicationInfo);
            Note x = new Note(new StatusBarNotification(pkg, op, id, tag, Pm.uid(pkg), android.os.Process.myPid(), n, new UserHandle(0), null, at), key);
            x.since = since; x.until = until; x.told = told;
            return x;
        } catch (java.io.IOException | RuntimeException e) { android.util.Log.w("tinydroid", "notification " + key + ": " + e); return null; } finally { p.recycle(); }
    }
    /** What says how something in the process is getting on, or belongs to a service that somebody is to see: without the process nobody can do anything with it, and what it says is no longer true. */
    private static boolean lives(Notification n) {
        String c = String.valueOf(n.category);
        return (n.flags & Notification.FLAG_FOREGROUND_SERVICE) != 0 || n.extras.containsKey(Notification.EXTRA_MEDIA_SESSION) || c.equals(Notification.CATEGORY_TRANSPORT) || c.equals(Notification.CATEGORY_SERVICE)
            || (n.flags & (Notification.FLAG_ONGOING_EVENT | Notification.FLAG_NO_CLEAR)) != 0 && (c.equals(Notification.CATEGORY_CALL) || c.equals(Notification.CATEGORY_PROGRESS) || n.extras.getInt(Notification.EXTRA_PROGRESS_MAX) > 0 || n.extras.getBoolean(Notification.EXTRA_PROGRESS_INDETERMINATE));
    }
    /** Whoever reads it has no classes but those of the platform. */
    private static boolean ours(Object o) {
        if (o instanceof Object[]) { for (Object x : (Object[]) o) if (!ours(x)) return false; } else if (o instanceof Iterable) for (Object x : (Iterable<?>) o) if (!ours(x)) return false;
        return o == null || o.getClass().getClassLoader() == null || o.getClass().getClassLoader() == Notes.class.getClassLoader();
    }
    private static void write(Note x) {
        Notification n = x.n().clone();
        Parcel p = Parcel.obtain(), q = Parcel.obtain();
        try {
            for (String k : new ArrayList<>(n.extras.keySet())) if (!ours(n.extras.get(k))) n.extras.remove(k);
            // (it is read anew from where the app is)
            n.extras.remove(Notification.EXTRA_BUILDER_APPLICATION_INFO);
            p.writeInt(FORMAT); p.writeLong(x.since); p.writeLong(x.until); p.writeLong(x.s.getPostTime()); p.writeInt(x.s.getId()); p.writeString(x.s.getTag()); p.writeString(x.s.getOpPkg()); p.writeString(x.told);
            n.writeToParcel(q, 0);
            if (Atm.keep(p, q, true)) { Apps.write(file(x), p.marshall()); return; }
            android.util.Log.i("tinydroid", "notification " + x.key + " ends with its app: something in it does");
        } catch (RuntimeException e) { android.util.Log.w("tinydroid", "notification " + x.key + " not kept: " + e); } finally { p.recycle(); q.recycle(); }
        file(x).delete();
    }
    /** All that is new goes to the disk: a moment after it has come, for some change many times a second, and when the process ends. */
    static void keep() {
        ArrayList<Note> l = new ArrayList<>();
        synchronized (all) { for (String k : stale) { Note x = all.get(k); if (x != null) l.add(x); } stale.clear(); }
        for (Note x : l) if (lives(x.n())) file(x).delete(); else write(x);
    }
    private static final Runnable SAVE = Notes::keep;
    private static void changed(Note x) {
        int n;
        synchronized (all) { n = all.size(); if (x != null) { stale.add(x.key); h.removeCallbacks(SAVE); h.postDelayed(SAVE, 300); } }
        Sys.host("notes " + n); h.post(Shade::changed);
    }
    /** (with the lock) */
    private static void drop(String key) { all.remove(key); stale.remove(key); String[] l = DIR.list(); if (l != null) for (String f : l) if (f.equals(key) || f.startsWith(key + "+")) new File(DIR, f).delete(); }
    /** `only`: this very one, and not what has taken its place since */
    private static boolean gone(String key, Note only) {
        synchronized (all) { if (!all.containsKey(key) || only != null && all.get(key) != only) return false; drop(key); }
        changed(null); if (desk()) Senses.ask("note gone " + key);
        return true;
    }
    static void gone(Note x) { gone(x.key, x); }
    /** Nothing of this app stays: it is not there any more, or not as it was, or nobody wants to hear from it */
    static void forget(String pkg) { ArrayList<String> l; synchronized (all) { l = new ArrayList<>(all.keySet()); } for (String k : l) if (k.startsWith(pkg + "-")) gone(k, null); }
    /** An app beside the one that is open has ended. */
    static void left(String pkg) { keep(); ArrayList<Note> l = new ArrayList<>(); synchronized (all) { for (Note x : all.values()) if (x != null && x.pkg().equals(pkg)) l.add(x); } for (Note x : l) if (lives(x.n())) gone(x); }
    /** From the runtime: somebody has pulled at the status bar */
    static void open(String s) { Shade.open(); }
    /** `flags`: what the notification is besides, one of a service in the foreground */
    static void put(String pkg, String op, String tag, int id, Notification n, int flags) {
        NotificationChannel c = ((Notes) Services.get("notification")).channel(pkg, n.getChannelId());
        int target = Pm.get().load(pkg).applicationInfo.targetSdkVersion;
        if (c == null && target >= 26 && (flags & Notification.FLAG_FOREGROUND_SERVICE) == 0) { android.util.Log.e("NotificationService", "No Channel found for pkg=" + pkg + ", channelId=" + n.getChannelId() + ", id=" + id + ", tag=" + tag + ", opPkg=" + op); return; }
        if (c != null && c.getImportance() == NotificationManager.IMPORTANCE_NONE || !may(pkg)) return;
        n.flags = n.flags & ~Notification.FLAG_FOREGROUND_SERVICE | flags;
        long now = System.currentTimeMillis(), wait = n.getTimeoutAfter();
        Note x = new Note(new StatusBarNotification(pkg, op, id, tag, Pm.uid(pkg), android.os.Process.myPid(), n.clone(), new UserHandle(0), null, now), key(pkg, id, tag)), old;
        x.since = now; x.until = wait > 0 ? now + wait : 0;
        read(pkg);
        synchronized (all) {
            old = all.get(x.key);
            // an update of the one for a service still belongs to it
            if (old != null) { x.n().flags |= old.n().flags & Notification.FLAG_FOREGROUND_SERVICE; x.since = old.since; x.told = old.told; x.at = old.at; if (old.until != x.until) file(old).delete(); }
            else { int k = 0; for (String s : all.keySet()) if (s.startsWith(pkg + "-")) k++; if (k >= MOST) { android.util.Log.e("NotificationService", "Package has already posted " + MOST + " notifications.  Not showing more.  package=" + pkg); return; } }
            all.put(x.key, x);
        }
        try { tell(x, c, old != null); } catch (RuntimeException e) { android.util.Log.w("tinydroid", "notification for the desktop", e); }
        changed(x);
        Later.show(pkg, n);
        if (wait > 0) h.postDelayed(() -> gone(x), wait);
    }
    /** `every`: also one that belongs to a service in the foreground, which the app itself cannot take away */
    static void remove(String pkg, String tag, int id, boolean every) { String k = key(pkg, id, tag); synchronized (all) { Note x = all.get(k); if (!every && x != null && (x.n().flags & Notification.FLAG_FOREGROUND_SERVICE) != 0) return; } gone(k, null); }
    /** The service is no longer in the foreground, and its notification stays */
    static void release(String pkg, int id) { Note x; synchronized (all) { x = all.get(key(pkg, id, null)); if (x == null) return; x.n().flags &= ~Notification.FLAG_FOREGROUND_SERVICE; } changed(x); }
    private synchronized NotificationChannel channel(String pkg, String id) { return id == null ? null : find(id, pkg); }
    public void enqueueNotificationWithTag(String pkg, String op, String tag, int id, Notification n, int user) { put(pkg, op, tag, id, n, 0); }
    public void cancelNotificationWithTag(String pkg, String op, String tag, int id, int user) { remove(pkg, tag, id, false); }
    public void cancelAllNotifications(String pkg, int user) { for (Note x : read(pkg)) if ((x.n().flags & Notification.FLAG_FOREGROUND_SERVICE) == 0) gone(x); }
    public ParceledListSlice getAppActiveNotifications(String pkg, int user) { ArrayList<StatusBarNotification> l = new ArrayList<>(); for (Note x : read(pkg)) l.add(x.s.clone()); return new ParceledListSlice<>(l); }

    // ---- what somebody does with one of them ----
    static void tap(Note x) {
        PendingIntent p = x.n().contentIntent;
        if (p == null) return;
        Shade.shut();
        // (the process that comes does the rest)
        if (away(x, p, "tap")) return;
        send(p, null);
        after(x);
    }
    private static void after(Note x) { if ((x.n().flags & Notification.FLAG_AUTO_CANCEL) != 0) gone(x); }
    static void send(PendingIntent p, android.content.Intent more) { if (p != null) try { p.send(Boot.thread.getApplication(), 0, more); } catch (PendingIntent.CanceledException e) { android.util.Log.w("tinydroid", "notification: " + e); } }
    /** Swept away */
    static void sweep(Note x) { gone(x); send(x.n().deleteIntent, null); }
    /** A button: `text` is what somebody has written, if it wants that */
    static void press(Note x, int i, String text) {
        Notification.Action a = x.n().actions == null || i < 0 || i >= x.n().actions.length ? null : x.n().actions[i];
        if (a == null) return;
        if (a.actionIntent != null && a.actionIntent.isActivity()) { Shade.shut(); if (away(x, a.actionIntent, "do." + i)) return; }
        send(a.actionIntent, answer(a.getRemoteInputs(), text));
    }
    static android.content.Intent answer(RemoteInput[] want, CharSequence text) {
        RemoteInput in = free(want);
        if (in == null || text == null) return null;
        Bundle b = new Bundle(); b.putCharSequence(in.getResultKey(), text);
        android.content.Intent i = new android.content.Intent();
        RemoteInput.addResultsToIntent(want, i, b); RemoteInput.setResultsSource(i, RemoteInput.SOURCE_FREE_FORM_INPUT);
        return i;
    }
    static RemoteInput free(RemoteInput[] want) { RemoteInput r = null; if (want != null) for (RemoteInput i : want) if (i.getAllowFreeFormInput()) r = i; return r; }
    private static final String OPEN = "note:";
    /**
     * Pages of an app that is not open: it opens, and its own process sends the intent, with all that is in it. An address, which is how others are opened, would lose what is no number and no text. (Whatever
     * works without being seen, a service or a receiver, starts right here, beside what is open: Guest.)
     */
    private static boolean away(Note x, PendingIntent p, String what) {
        String pkg = p.getCreatorPackage();
        if (!p.isActivity() || pkg == null || pkg.equals(Pm.get().app.packageName)) return false;
        Apps.App a = app(pkg);
        if (a == null) { gone(x); return true; }
        keep();
        String c = "open " + a.file + " " + OPEN + what + ":" + x.key;
        if (Atm.get().going()) Atm.get().rather(c); else Atm.get().leave(c);
        return true;
    }
    /** The intent that this process was started for; null: it is about something else */
    static Am.Pending opened(String s) {
        if (!s.startsWith(OPEN)) return null;
        int i = s.indexOf(':', OPEN.length());
        String what = s.substring(OPEN.length(), i);
        Note x = get(s.substring(i + 1));
        if (x == null) return null;
        boolean tap = what.equals("tap");
        PendingIntent p = tap ? x.n().contentIntent : x.n().actions[Integer.parseInt(what.substring(3))].actionIntent;
        if (tap) after(x);
        return p == null ? null : ((Am.Pending) p.getTarget()).take();
    }

    // ---- on the desktop of the computer ----
    /** Is there one that takes them? (host/src/main.rs) */
    static boolean desk() { return SystemProperties.getBoolean("tinydroid.desk", false); }
    /**
     * Tinydroid.app has it (host/src/unix/mac/note.rs), and core/src/fw/senses.rs the lines. macOS shows what a phone would show, but for what says all the time how something is getting on: that is no news on
     * a desktop, and nobody could take it away there. `again`: it is there already.
     */
    private static void tell(Note x, NotificationChannel c, boolean again) {
        if (!desk() || !Setelan.desktop()) return;
        Notification n = x.n();
        int hot = c != null ? c.getImportance() : n.priority <= Notification.PRIORITY_MIN ? 1 : n.priority < 0 ? 2 : n.priority == 0 ? 3 : 4, see = n.visibility;
        // what the user or the app has said about the channel holds if it hides more
        if (c != null && c.getLockscreenVisibility() != android.service.notification.NotificationListenerService.Ranking.VISIBILITY_NO_OVERRIDE) see = Math.min(see, c.getLockscreenVisibility());
        // others of its group say the same in more detail
        boolean sum = n.isGroupSummary(), others = false, heads = false;
        if (n.getGroup() != null) for (Note o : read(x.pkg())) if (o != x && !o.key.equals(x.key) && n.getGroup().equals(o.n().getGroup())) { others = true; heads |= o.n().isGroupSummary(); if (!sum && o.n().isGroupSummary() && o.told != null) { o.told = null; Senses.ask("note gone " + o.key); } }
        boolean goes = (n.flags & (Notification.FLAG_ONGOING_EVENT | Notification.FLAG_NO_CLEAR | Notification.FLAG_FOREGROUND_SERVICE)) != 0 && hot < 4 || n.extras.containsKey(Notification.EXTRA_MEDIA_SESSION);
        if (see <= Notification.VISIBILITY_SECRET || goes || sum && others) { if (x.told != null) { x.told = null; Senses.ask("note gone " + x.key); } return; }
        try {
            Apps.App a = Apps.find(x.pkg());
            org.json.JSONObject o = new org.json.JSONObject().put("k", x.key).put("thread", x.pkg()).put("app", a != null ? a.label : info(x).loadLabel(Boot.thread.getApplication().getPackageManager()).toString());
            words(o, n);
            org.json.JSONArray l = new org.json.JSONArray();
            for (int i = 0; n.actions != null && i < n.actions.length && l.length() < 3; i++) {
                Notification.Action b = n.actions[i]; RemoteInput in = free(b.getRemoteInputs());
                // (one that wants a choice out of a list has nothing to show it with)
                if (b.actionIntent == null || b.title == null || in == null && b.getRemoteInputs() != null && b.getRemoteInputs().length > 0) continue;
                l.put(new org.json.JSONObject().put("n", i).put("t", b.title.toString()).put("open", b.actionIntent.isActivity()).put("r", in == null ? null : in.getLabel() == null ? "" : in.getLabel().toString()));
            }
            o.put("acts", l);
            if (see == Notification.VISIBILITY_PRIVATE) { org.json.JSONObject p = new org.json.JSONObject(); if (n.publicVersion != null) words(p, n.publicVersion); if (!p.has("text")) p.put("text", tr("New notification")); o.put("hide", p); }
            String now = o.toString();
            long t = SystemClock.elapsedRealtime();
            // one that changes says so once, or each time, but not many times a second; and what has the same to say is no news
            boolean quiet = again && x.told != null && ((n.flags & Notification.FLAG_ONLY_ALERT_ONCE) != 0 || now.equals(x.told) || t < x.at + 1000);
            if (quiet && now.equals(x.told)) return;
            x.told = now;
            if (!quiet) x.at = t;
            boolean mute = c != null ? hot < 3 || c.getSound() == null : hot < 3 || n.sound == null && (n.defaults & Notification.DEFAULT_SOUND) == 0;
            if (n.getGroup() != null && (n.getGroupAlertBehavior() == Notification.GROUP_ALERT_SUMMARY && !sum && !heads || n.getGroupAlertBehavior() == Notification.GROUP_ALERT_CHILDREN && sum)) mute = true;
            o.put("again", quiet).put("level", hot <= 1 ? 0 : mute ? 1 : 2).put("heads", hot >= 4).put("front", x.pkg().equals(Pm.get().app.packageName));
            Senses.ask("note post " + o.put("pic", picture(x, a)));
        } catch (org.json.JSONException e) { throw new RuntimeException(e); }
    }
    private static String text(Notification n, String... keys) { for (String k : keys) { CharSequence t = n.extras.getCharSequence(k); if (t != null && t.toString().trim().length() > 0) return t.length() > 1000 ? t.subSequence(0, 1000).toString() : t.toString(); } return null; }
    private static void words(org.json.JSONObject o, Notification n) throws org.json.JSONException { String a = text(n, Notification.EXTRA_TITLE_BIG, Notification.EXTRA_TITLE), b = text(n, Notification.EXTRA_BIG_TEXT, Notification.EXTRA_TEXT); if (a != null) o.put("title", a); if (b != null) o.put("text", b); else if (a == null) o.put("text", tr("New notification")); }
    private static android.content.pm.ApplicationInfo info(Note x) { return Pm.get().load(x.pkg()).applicationInfo; }
    /** The picture in it, the one of whom it is about, or that of the app: as an address with all of it inside */
    private static String picture(Note x, Apps.App a) {
        Bitmap b = null; int most = 512;
        try {
            Object p = x.n().extras.get(Notification.EXTRA_PICTURE);
            if (p instanceof Bitmap) b = (Bitmap) p;
            else {
                most = 192;
                android.graphics.drawable.Icon i = x.n().getLargeIcon();
                android.graphics.drawable.Drawable d = i == null ? null : i.loadDrawable(Boot.thread.getApplication());
                // (the home screen has not looked into this app yet)
                if (d == null && a == null) d = info(x).loadIcon(Boot.thread.getApplication().getPackageManager());
                if (d instanceof android.graphics.drawable.BitmapDrawable) b = ((android.graphics.drawable.BitmapDrawable) d).getBitmap();
                else if (d != null) { b = Bitmap.createBitmap(most, most, Bitmap.Config.ARGB_8888); d.setBounds(0, 0, most, most); d.draw(new android.graphics.Canvas(b)); }
            }
            if (b == null && a != null) b = a.icon();
            if (b == null) return null;
            float k = Math.min(1, most / (float) Math.max(b.getWidth(), b.getHeight()));
            if (k < 1) b = Bitmap.createScaledBitmap(b, Math.max(1, Math.round(b.getWidth() * k)), Math.max(1, Math.round(b.getHeight() * k)), true);
            boolean photo = most == 512 && !b.hasAlpha();
            java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
            return b.compress(photo ? Bitmap.CompressFormat.JPEG : Bitmap.CompressFormat.PNG, 85, out) ? "data:image/" + (photo ? "jpeg" : "png") + ";base64," + android.util.Base64.encodeToString(out.toByteArray(), android.util.Base64.NO_WRAP) : null;
        } catch (RuntimeException e) { android.util.Log.w("tinydroid", "picture of a notification: " + e); return null; }
    }
    /** Somebody shows the device from now on, or another process has it: what the desktop has and we have not goes there. */
    private static void sync() { StringBuilder s = new StringBuilder("note all"); if (Setelan.desktop()) synchronized (all) { for (String k : all.keySet()) s.append(' ').append(k); } Senses.ask(s.toString()); }
    /** How the desktop takes them: "ok", "ask" (nobody was asked yet), "no", "sign", "never" (note.rs); and who wants to know when that changes */
    static String state = "ask";
    static Runnable said;
    /** The switch in the settings has another place now. */
    static void desktop() { if (desk()) sync(); }
    /** What somebody has done there: "tap <name>", "drop <name>", "do <name> <button> <text>" */
    private static void told(String s) {
        String[] w = s.split(" ", 4);
        Note x = w.length < 2 ? null : get(w[1]);
        if (x == null) return;
        if (w[0].equals("tap")) tap(x); else if (w[0].equals("drop")) { if (x.clears()) sweep(x); }
        else if (w[0].equals("do") && w.length > 2) { /* the app says the same again with the answer below it */ x.at = SystemClock.elapsedRealtime() + 10_000; press(x, Integer.parseInt(w[2]), w.length > 3 ? w[3] : ""); }
    }

    // ---- toasts: one after the other, as on a phone ----
    private static class Bread { IBinder t; int dur; Runnable show, hide; }
    private final ArrayList<Bread> toasts = new ArrayList<>();
    private void toast(IBinder t, int dur, Runnable show, Runnable hide) {
        Bread b = new Bread();
        synchronized (toasts) {
            for (Bread x : toasts) if (x.t == t) { x.dur = dur; x.show = show; x.hide = hide; return; }
            if (toasts.size() >= 50) return;
            b.t = t; b.dur = dur; b.show = show; b.hide = hide;
            toasts.add(b);
            if (toasts.size() > 1) return;
        }
        rise(b);
    }
    private void rise(Bread b) { b.show.run(); new Handler(Looper.getMainLooper()).postDelayed(() -> over(b), b.dur == 1 ? 3500 : 2000); }
    private void over(Bread b) {
        Bread next = null;
        synchronized (toasts) {
            int i = toasts.indexOf(b);
            if (i < 0) return;
            toasts.remove(i);
            if (i > 0) return;
            if (!toasts.isEmpty()) next = toasts.get(0);
        }
        b.hide.run();
        if (next != null) rise(next);
    }
    public void cancelToast(String pkg, IBinder t) { Bread b = null; synchronized (toasts) { for (Bread x : toasts) if (x.t == t) b = x; } if (b != null) over(b); }
    public void enqueueToast(String pkg, IBinder t, ITransientNotification cb, int dur, int disp) {
        toast(t, dur, () -> { try { cb.show(new Binder()); } catch (RemoteException e) { } }, () -> { try { cb.hide(); } catch (RemoteException e) { } });
    }
    public void enqueueTextToast(String pkg, IBinder t, CharSequence text, int dur, int disp, ITransientNotificationCallback cb) {
        toast(t, dur, () -> { Sys.host("toast " + (dur == 1 ? 3500 : 2000) + " " + text); if (cb != null) try { cb.onToastShown(); } catch (RemoteException e) { } }, () -> { Sys.host("toast 0 "); if (cb != null) try { cb.onToastHidden(); } catch (RemoteException e) { } });
    }
}
