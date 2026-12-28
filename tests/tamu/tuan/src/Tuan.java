package id.tinydroid.tuan;

import android.app.*;
import android.content.*;
import android.content.pm.*;
import android.database.Cursor;
import android.net.Uri;
import android.os.*;
import android.util.Log;
import id.tinydroid.umum.Barang;
import java.io.*;
import java.util.*;
import java.util.concurrent.*;

/** The app that is open and talks to another one: tests/tamu.sh. It cannot know what a phone would show, but every answer here is what one would give. */
public class Tuan extends Activity {
    static final String T = "id.tinydroid.tamu";
    interface Test { void run() throws Exception; }
    static void test(String n, Test t) { try { t.run(); Log.i("Suite", n + ": ok"); } catch (Throwable e) { Log.e("Suite", n + ": FAILED " + e, e); } }
    static void eq(Object a, Object b) { if (!Objects.equals(a, b)) throw new AssertionError(a + " and not " + b); }
    static void yes(boolean b, String s) { if (!b) throw new AssertionError(s); }

    public static class Punya extends ContentProvider {
        @Override public boolean onCreate() { return true; }
        @Override public Cursor query(Uri u, String[] p, String s, String[] a, String o) { return new android.database.MatrixCursor(new String[] { "x" }); }
        @Override public String getType(Uri u) { return null; } @Override public Uri insert(Uri u, ContentValues v) { return null; } @Override public int delete(Uri u, String s, String[] a) { return 0; } @Override public int update(Uri u, ContentValues v, String s, String[] a) { return 0; }
    }
    /** What the other one calls while this one waits, and later */
    static class Back extends Binder {
        final BlockingQueue<String> heard = new LinkedBlockingQueue<>(); volatile Thread on;
        { attachInterface(null, "tuan"); }
        @Override protected boolean onTransact(int code, Parcel d, Parcel r, int f) throws RemoteException {
            if (code > 100) return super.onTransact(code, d, r, f);
            d.enforceInterface("tuan"); on = Thread.currentThread();
            if (code == 1) { String s = d.readString(); r.writeNoException(); r.writeString(s + " " + getCallingUid() + " " + android.os.Process.myUid()); } else heard.add(d.readInt() + " " + getCallingUid() + " " + d.readString());
            return true;
        }
    }
    class Conn implements ServiceConnection {
        final BlockingQueue<IBinder> got = new LinkedBlockingQueue<>(); final CountDownLatch lost = new CountDownLatch(1);
        public void onServiceConnected(ComponentName n, IBinder b) { got.add(b); }
        public void onServiceDisconnected(ComponentName n) { lost.countDown(); }
        IBinder get() throws Exception { IBinder b = got.poll(20, TimeUnit.SECONDS); yes(b != null, "nobody has answered"); return b; }
    }
    public static class Rekam extends Service {
        static final CountDownLatch there = new CountDownLatch(1);
        @Override public IBinder onBind(Intent i) { return null; }
        @Override public int onStartCommand(Intent i, int f, int id) { startForeground(3, new Notification.Builder(this, "r").setSmallIcon(android.R.drawable.ic_dialog_info).build()); there.countDown(); return START_NOT_STICKY; }
    }
    /** Presses the button with this text in the window in front. */
    @SuppressWarnings("unchecked") void press(String t) throws Exception {
        Class<?> c = Class.forName("android.view.WindowManagerGlobal"); java.lang.reflect.Field f = c.getDeclaredField("mViews"); f.setAccessible(true);
        for (int n = 0; n < 500; n++, Thread.sleep(20)) { FutureTask<Boolean> g = new FutureTask<>(() -> { for (android.view.View v : (List<android.view.View>) f.get(c.getMethod("getInstance").invoke(null))) { ArrayList<android.view.View> l = new ArrayList<>(); v.findViewsWithText(l, t, android.view.View.FIND_VIEWS_WITH_TEXT); for (android.view.View x : l) if (v.hasWindowFocus() && x.isLaidOut()) return x.performClick(); } return false; }); runOnUiThread(g); if (g.get()) return; }
        throw new AssertionError("no button: " + t);
    }
    interface Say { void to(Parcel p); }
    static Parcel ask(IBinder b, int code, Say s) throws RemoteException { Parcel p = Parcel.obtain(), r = Parcel.obtain(); p.writeInterfaceToken("meja"); if (s != null) s.to(p); try { b.transact(code, p, r, 0); } finally { p.recycle(); } r.readException(); return r; }
    Intent at(String cls) { return new Intent().setComponent(new ComponentName(T, T + ".Rumah$" + cls)); }

    final BlockingQueue<Object[]> results = new LinkedBlockingQueue<>();
    android.webkit.WebView web; String saw;
    @Override protected void onActivityResult(int q, int c, Intent d) {
        if (q == 4) { saw = d == null ? null : d.getStringExtra("saw"); web.loadDataWithBaseURL("http://tuan.test/", "<script>document.title='again '+document.cookie+'|'+localStorage.x</script>", "text/html", "utf-8", null); return; }
        results.add(new Object[] { q, c, d }); }
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        setContentView(new android.view.View(this));
        String what = getIntent().getStringExtra("what");
        if (b != null) return;
        if ("page".equals(what)) { startActivityForResult(at("Halaman").putExtra("stay", true), 3); return; }
        if ("web".equals(what)) {
            android.webkit.WebView w = new android.webkit.WebView(this); w.getSettings().setJavaScriptEnabled(true); w.getSettings().setDomStorageEnabled(true); setContentView(w);
            w.setWebChromeClient(new android.webkit.WebChromeClient() { @Override public void onReceivedTitle(android.webkit.WebView v, String t) {
                if (t.equals("first")) startActivityForResult(at("Halaman").putExtra("web", true), 4);
                else if (t.startsWith("again")) { test("web pages of two apps", () -> { eq(saw, "saw g=1|undefined"); eq(t, "again t=1|app"); eq(android.webkit.CookieManager.getInstance().getCookie("http://tuan.test/"), "t=1"); }); Log.i("Suite", "done"); }
            } });
            w.loadDataWithBaseURL("http://tuan.test/", "<script>document.cookie='t=1;max-age=9999';localStorage.x='app';document.title='first'</script>", "text/html", "utf-8", null);
            web = w; return;
        }
        if ("gms".equals(what)) { new Thread(this::gms).start(); return; }
        // from the main thread, before anything else: the other one has to come while this thread waits
        test("a provider that somebody asks for on the main thread", () -> { try (Cursor c = getContentResolver().query(Uri.parse("content://" + T + ".isi/x"), null, null, null, null)) { eq(c.getCount(), 300); } });
        new Thread(this::all, "uji").start();
    }
    /** What does this app hear about com.google.android.gms? */
    void gms() {
        try {
            PackageManager m = getPackageManager(); String n = "com.google.android.gms";
            PackageInfo p = m.getPackageInfo(n, PackageManager.GET_SIGNATURES | PackageManager.GET_SIGNING_CERTIFICATES), q = null;
            for (PackageInfo i : m.getInstalledPackages(PackageManager.GET_SIGNATURES)) if (i.packageName.equals(n)) q = i;
            byte[] a = p.signatures[0].toByteArray();
            yes(p.signatures.length == 1 && Arrays.equals(a, p.signingInfo.getApkContentsSigners()[0].toByteArray()) && q != null && Arrays.equals(a, q.signatures[0].toByteArray()), "two answers");
            StringBuilder s = new StringBuilder(); for (byte x : java.security.MessageDigest.getInstance("SHA-256").digest(a)) s.append(String.format("%02x", x));
            Log.i("Suite", "gms " + a.length + " " + s + " " + m.getInstallerPackageName(n));
        } catch (Throwable e) { Log.e("Suite", "gms: FAILED " + e, e); }
        Log.i("Suite", "done");
    }
    void all() {
        PackageManager pm = getPackageManager();
        int uid = android.os.Process.myUid(), pid = android.os.Process.myPid();
        test("who is there", () -> {
            eq(pm.getPackageInfo(T, 0).packageName, T);
            int u = pm.getPackageUid(T, 0); yes(u > uid, "uid " + u); eq(pm.getPackagesForUid(u)[0], T); eq(pm.getNameForUid(uid), getPackageName());
            // one that is installed, but not among <queries>
            try { pm.getPackageInfo("id.tinydroid.bagian", 0); yes(false, "seen"); } catch (PackageManager.NameNotFoundException e) { }
            boolean t = false, o = false; for (ApplicationInfo i : pm.getInstalledApplications(0)) { t |= i.packageName.equals(T); o |= i.packageName.equals("id.tinydroid.bagian"); }
            yes(t && !o, "in the list: " + t + " " + o);
            eq(pm.checkSignatures(getPackageName(), T), PackageManager.SIGNATURE_NO_MATCH);
        });
        Conn c = new Conn();
        IBinder[] k = new IBinder[1];
        test("a service of another app", () -> {
            yes(bindService(new Intent("id.tinydroid.tamu.KERJA").setPackage(T), c, BIND_AUTO_CREATE), "not bound");
            k[0] = c.get();
            eq(k[0].queryLocalInterface("meja"), null);
            eq(k[0].getInterfaceDescriptor(), "meja");
            Bundle b = ask(k[0], 1, null).readBundle();
            int its = pm.getPackageUid(T, 0);
            String[] w = b.getString("who").split(" ");
            eq(w[0], "" + uid); eq(w[1], "" + pid); eq(w[2], "" + its); yes(!w[3].equals("" + pid), "the same process"); eq(w[4], getPackageName());
            eq(b.getString("me"), T + " " + its + " /data/user/0/" + T); eq(b.getString("made"), "attach provider first 300 create"); eq(b.getString("process"), T); eq(b.getString("class"), "own"); eq(b.getString("label"), "Tamu");
            eq(b.getString("cleared"), "" + its); eq(b.getString("restored"), "" + uid); eq(b.getInt("starts"), 1);
            eq(b.getInt("biasa"), 0); eq(b.getInt("kontak"), -1);
            eq(android.os.Process.myUid(), uid); eq(Binder.getCallingUid(), uid); eq(getApplication().getPackageName(), getPackageName());
        });
        test("from the main thread it is another thread over there", () -> {
            FutureTask<Bundle> f = new FutureTask<>(() -> ask(k[0], 1, null).readBundle());
            runOnUiThread(f); Bundle b = f.get(10, TimeUnit.SECONDS);
            eq(b.getBoolean("main"), false); eq(b.getInt("count"), 2); eq(b.getString("class"), "own");
        });
        test("a call back while somebody waits", () -> {
            Back back = new Back();
            String want = "ya " + pm.getPackageUid(T, 0) + " " + uid + "|" + uid + " " + pid;
            String s = ask(k[0], 2, p -> p.writeStrongBinder(back)).readString(); yes(s.startsWith(want), s); eq(back.on, Thread.currentThread());
            FutureTask<String> f = new FutureTask<>(() -> ask(k[0], 2, p -> p.writeStrongBinder(back)).readString());
            runOnUiThread(f); s = f.get(10, TimeUnit.SECONDS); yes(s.startsWith(want), s); eq(back.on, Looper.getMainLooper().getThread());
        });
        test("what goes wrong over there", () -> {
            try { ask(k[0], 3, null); yes(false, "nothing"); } catch (IllegalStateException e) { eq(e.getMessage(), "not now"); }
            try { ask(k[0], 4, null); yes(false, "nothing"); } catch (SecurityException e) { eq(e.getMessage(), "not you"); }
        });
        test("messages without an answer, in their order", () -> {
            Back back = new Back();
            Parcel p = Parcel.obtain();
            for (int i = 0; i < 20; i++) { p.setDataSize(0); p.writeInterfaceToken("meja"); p.writeStrongBinder(back); p.writeInt(i); yes(k[0].transact(5, p, null, IBinder.FLAG_ONEWAY), "not sent"); }
            p.recycle();
            for (int i = 0; i < 20; i++) { String s = back.heard.poll(10, TimeUnit.SECONDS); yes(s != null && s.startsWith(i + " " + pm.getPackageUid(T, 0) + " " + uid + " "), i + ": " + s); }
        });
        test("things of the same name", () -> {
            Bundle b = new Bundle(); b.putParcelable("x", new Barang("a"));
            Bundle r = ask(k[0], 6, p -> p.writeBundle(b)).readBundle(getClassLoader());
            eq(r.<Barang>getParcelable("x").s, "tamu:tuan:a+");
            eq(ask(r.getBinder("b"), 1, null).readBundle().getString("who").split(" ")[0], "" + uid);
        });
        test("a file", () -> {
            File f = new File(getFilesDir(), "x"); try (FileOutputStream o = new FileOutputStream(f)) { o.write("of the app".getBytes()); }
            try (ParcelFileDescriptor d = ParcelFileDescriptor.open(f, ParcelFileDescriptor.MODE_READ_ONLY)) { eq(ask(k[0], 8, p -> p.writeFileDescriptor(d.getFileDescriptor())).readString(), "of the app"); }
        });
        test("a messenger", () -> {
            Conn m = new Conn(); yes(bindService(at("Surat"), m, BIND_AUTO_CREATE), "not bound");
            BlockingQueue<Message> q = new LinkedBlockingQueue<>();
            Message a = Message.obtain(null, 7); a.replyTo = new Messenger(new Handler(Looper.getMainLooper()) { @Override public void handleMessage(Message x) { q.add(Message.obtain(x)); } });
            new Messenger(m.get()).send(a);
            Message r = q.poll(10, TimeUnit.SECONDS); yes(r != null, "no answer"); eq(r.what, 8); eq(r.getData().getInt("uid"), uid); eq(r.sendingUid, pm.getPackageUid(T, 0));
            unbindService(m);
        });
        test("services that are not for this app", () -> {
            Conn n = new Conn();
            for (String s : new String[] { "Tutup", "Serumah" }) { try { bindService(at(s), n, BIND_AUTO_CREATE); yes(false, "bound to " + s); } catch (SecurityException e) { } try { startService(at(s)); yes(false, "started " + s); } catch (SecurityException e) { } }
            yes(bindService(at("Biasa"), n, BIND_AUTO_CREATE), "not bound"); n.get(); unbindService(n);
            yes(!bindService(new Intent().setComponent(new ComponentName("id.tinydroid.bagian", "x.Y")), n, BIND_AUTO_CREATE), "bound to one that it does not see");
            eq(pm.checkPermission("id.tinydroid.tamu.SERUMAH", getPackageName()), -1);
        });
        test("a provider of another app", () -> {
            Uri u = Uri.parse("content://" + T + ".isi/x");
            try (Cursor q = getContentResolver().query(u, null, null, null, null)) { eq(q.getCount(), 300); q.moveToPosition(250); eq(q.getInt(0), 250); yes(q.getString(1).startsWith(uid + " " + pid + " "), q.getString(1)); eq(q.getString(2), getPackageName()); }
            Bundle b = new Bundle(); b.putString("k", "c"); eq(getContentResolver().call(u, "a", "b", b).getString("r"), "abc");
            try (InputStream i = getContentResolver().openInputStream(u)) { byte[] x = new byte[50]; eq(new String(x, 0, i.read(x)), "from the guest"); }
            eq(getContentResolver().getType(u), "text/plain");
            try { getContentResolver().insert(u, new ContentValues()); yes(false, "inserted"); } catch (UnsupportedOperationException e) { eq(e.getMessage(), "only to look at"); }
            try { getContentResolver().query(Uri.parse("content://" + T + ".rahasia/x"), null, null, null, null); yes(false, "opened what is not exported"); } catch (SecurityException e) { }
            eq(getContentResolver().query(Uri.parse("content://id.tinydroid.nobody/x"), null, null, null, null), null);
        });
        test("what each app has for itself", () -> {
            android.security.keystore.KeyGenParameterSpec s = new android.security.keystore.KeyGenParameterSpec.Builder("k", 3).setBlockModes("GCM").setEncryptionPaddings("NoPadding").build();
            javax.crypto.KeyGenerator g = javax.crypto.KeyGenerator.getInstance("AES", "AndroidKeyStore"); g.init(s); g.generateKey();
            android.webkit.CookieManager.getInstance().setCookie("http://tuan.test/", "a=1");
            Bundle b = ask(k[0], 13, null).readBundle();
            String id = android.provider.Settings.Secure.getString(getContentResolver(), "android_id"); yes(id.length() == 16 && !id.equals(b.getString("id")), id);
            eq(b.getInt("channels"), 1); eq(getSystemService(NotificationManager.class).getNotificationChannels().size(), 0);
            eq(b.getString("cookies"), "g=1"); eq(android.webkit.CookieManager.getInstance().getCookie("http://tuan.test/"), "a=1");
            eq(b.getBoolean("key"), false); java.security.KeyStore y = java.security.KeyStore.getInstance("AndroidKeyStore"); y.load(null); eq(y.containsAlias("k"), true);
            android.webkit.CookieManager.getInstance().removeAllCookies(null);
        });
        test("and what is not for the other one", () -> eq(ask(k[0], 9, null).readString(), "refused"));
        test("Bluetooth, too", () -> {
            android.bluetooth.BluetoothAdapter a = getSystemService(android.bluetooth.BluetoothManager.class).getAdapter(); eq(a.getBondedDevices().size(), 0);
            eq(ask(k[0], 16, null).readString(), "true refused 0");
        });
        test("the microphone is for the one who has been allowed", () -> {
            android.media.AudioRecord a = new android.media.AudioRecord(1, 16000, 16, 2, 4096); eq(a.getState(), 1); a.release();
            eq(ask(k[0], 14, null).readString(), "refused");
        });
        test("where the device is, too", () -> { getSystemService(android.location.LocationManager.class).getLastKnownLocation("gps"); eq(ask(k[0], 18, null).readString(), "refused"); });
        test("and so is the camera", () -> {
            android.hardware.Camera.open(0).release();
            eq(ask(k[0], 15, null).readString(), "refused");
        });
        test("and the screen", () -> {
            android.media.projection.MediaProjectionManager m = getSystemService(android.media.projection.MediaProjectionManager.class); startActivityForResult(m.createScreenCaptureIntent(), 5); press("Start now"); Object[] o = results.poll(20, TimeUnit.SECONDS); yes(o != null, "no answer"); eq(o[1], RESULT_OK); Intent yes = (Intent) o[2];
            getSystemService(NotificationManager.class).createNotificationChannel(new NotificationChannel("r", "r", 2)); startForegroundService(new Intent(this, Rekam.class)); yes(Rekam.there.await(10, TimeUnit.SECONDS), "no service");
            eq(ask(k[0], 17, p -> yes.writeToParcel(p, 0)).readString(), "The screen was not given to " + T + ", setVideoSource failed.");
            android.media.projection.MediaProjection p = m.getMediaProjection(RESULT_OK, yes); android.media.ImageReader i = android.media.ImageReader.newInstance(90, 160, 1, 2); android.hardware.display.VirtualDisplay d = p.createVirtualDisplay("tuan", 90, 160, 160, 0, i.getSurface(), null, null); eq(d.getDisplay().getName(), "tuan");
            android.media.Image x = null; for (int n = 0; n < 500 && (x = i.acquireLatestImage()) == null; n++) Thread.sleep(10); yes(x != null, "no picture"); x.close(); p.stop(); i.close(); stopService(new Intent(this, Rekam.class));
        });
        BlockingQueue<String> news = new LinkedBlockingQueue<>();
        BroadcastReceiver r = new BroadcastReceiver() { @Override public void onReceive(Context x, Intent i) { news.add(i.getStringExtra("x")); } };
        registerReceiver(r, new IntentFilter("id.tinydroid.tuan.DATANG"));
        test("a service that is started, and what it sends", () -> { eq(startService(at("Kerja").putExtra("x", new Barang("b"))), at("Kerja").getComponent()); eq(news.poll(10, TimeUnit.SECONDS), "tuan:b"); });
        test("a receiver of another app", () -> { sendBroadcast(new Intent("id.tinydroid.tamu.KABAR").setPackage(T).putExtra("from", "tuan")); eq(news.poll(10, TimeUnit.SECONDS), "receiver tuan " + T); });
        test("a pending intent of another app", () -> { PendingIntent p = PendingIntent.CREATOR.createFromParcel(ask(k[0], 11, null)); eq(p.getCreatorPackage(), T); eq(p.getCreatorUid(), pm.getPackageUid(T, 0)); p.send(); eq(news.poll(10, TimeUnit.SECONDS), "receiver pending " + T); });
        test("work of another app for later", () -> eq(ask(k[0], 10, null).readString(), "true " + T + " " + pm.getPackageUid(T, 0)));
        test("a page of another app that gives an answer", () -> {
            startActivityForResult(new Intent("id.tinydroid.tamu.HALAMAN").setPackage(T).putExtra("x", new Barang("c")), 3);
            Object[] o = results.poll(20, TimeUnit.SECONDS); yes(o != null, "no answer"); eq(o[0], 3); eq(o[1], RESULT_OK);
            Intent d = (Intent) o[2]; d.setExtrasClassLoader(getClassLoader()); eq(d.getStringExtra("who"), getPackageName() + " " + pm.getPackageUid(T, 0) + " " + T); eq(d.getStringExtra("in"), "inside " + T); eq(d.<Barang>getParcelableExtra("x").s, "tamu:tuan:c");
            // with the answer comes the right to look at one thing of a provider that is closed otherwise
            try (Cursor q = getContentResolver().query(d.getData(), null, null, null, null)) { eq(q.getCount(), 300); }
            try { getContentResolver().query(Uri.parse("content://" + T + ".rahasia/dua"), null, null, null, null); yes(false, "opened another one"); } catch (SecurityException e) { }
        });
        test("its code, in the name of this app", () -> {
            Context x = createPackageContext(T, CONTEXT_INCLUDE_CODE | CONTEXT_IGNORE_SECURITY);
            Class<?> y = x.getClassLoader().loadClass(T + ".Rumah");
            java.lang.reflect.Field f = y.getDeclaredField("count"); f.setAccessible(true); eq(f.getInt(null), 0);
            java.lang.reflect.Method m = y.getDeclaredMethod("who", Context.class); m.setAccessible(true); eq(m.invoke(null, this), uid + " " + pid + " " + uid + " " + pid + " " + getPackageName());
        });
        test("the other one falls, and this app stays", () -> {
            CountDownLatch dead = new CountDownLatch(1); k[0].linkToDeath(dead::countDown, 0);
            ask(k[0], 19, null); for (int i = 0; i < 100 && Integer.getInteger("tamu.felt", 0) < 5; i++) Thread.sleep(50); yes(Integer.getInteger("tamu.felt", 0) >= 5, "its sensor is silent");
            ask(k[0], 7, null);
            yes(dead.await(10, TimeUnit.SECONDS), "no word of its death"); yes(c.lost.await(10, TimeUnit.SECONDS), "still connected");
            try { ask(k[0], 1, null); yes(false, "it answers"); } catch (DeadObjectException e) { }
            FutureTask<Integer> f = new FutureTask<>(() -> 5); runOnUiThread(f); eq(f.get(10, TimeUnit.SECONDS), 5);
            yes(!bindService(at("Kerja"), new Conn(), BIND_AUTO_CREATE), "bound again");
            // nor does anything go on speaking to it
            Thread.sleep(100); int felt = Integer.getInteger("tamu.felt", 0); Thread.sleep(300); eq(Integer.getInteger("tamu.felt", 0), felt);
        });
        Log.i("Suite", "done");
    }
}
