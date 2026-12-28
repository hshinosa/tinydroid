package id.tinydroid.tamu;

import android.app.*;
import android.app.job.*;
import android.content.*;
import android.database.*;
import android.net.Uri;
import android.os.*;
import id.tinydroid.umum.Barang;
import java.io.*;
import java.util.concurrent.*;

/** The app that another one talks to: tests/tamu.sh. What it hears and does it writes into the answer, and the other one looks at it. */
public class Rumah extends Application {
    /** It listens to how the device is held, and never stops. How often it has heard something everybody in this process can read. */
    static void feel(Context c) {
        android.hardware.SensorManager m = c.getSystemService(android.hardware.SensorManager.class);
        m.registerListener(new android.hardware.SensorEventListener() { int n; public void onSensorChanged(android.hardware.SensorEvent e) { System.setProperty("tamu.felt", "" + ++n); } public void onAccuracyChanged(android.hardware.Sensor s, int a) { } }, m.getDefaultSensor(1), 10000, new Handler(Looper.getMainLooper()));
    }
    /** May this package know where the device is? */
    static String place(android.content.Context c) { try { c.getSystemService(android.location.LocationManager.class).getLastKnownLocation("gps"); return "knows"; } catch (SecurityException e) { return "refused"; } }
    /** May this package use the microphone? */
    static String ear() { android.media.AudioRecord a = new android.media.AudioRecord(1, 16000, 16, 2, 4096); try { return a.getState() == 1 ? "hears" : "refused"; } finally { a.release(); } }
    /** What this package hears about Bluetooth: whether it may ask, and what it knows */
    static String blue(Context c) { android.bluetooth.BluetoothAdapter a = c.getSystemService(android.bluetooth.BluetoothManager.class).getAdapter(); try { a.getBondedDevices(); } catch (SecurityException e) { return a.isEnabled() + " refused " + a.getRemoteDevice("C0:11:22:AA:BB:CC").getType(); } return a.isEnabled() + " may"; }
    /** And the camera? Both ways to it ask the same thing. */
    static String eye(Context c) {
        try { android.hardware.Camera.open(0).release(); return "sees"; } catch (RuntimeException e) { }
        android.hardware.camera2.CameraDevice.StateCallback b = new android.hardware.camera2.CameraDevice.StateCallback() { public void onOpened(android.hardware.camera2.CameraDevice d) { d.close(); } public void onDisconnected(android.hardware.camera2.CameraDevice d) { } public void onError(android.hardware.camera2.CameraDevice d, int e) { } };
        try { c.getSystemService(android.hardware.camera2.CameraManager.class).openCamera("0", b, new Handler(Looper.getMainLooper())); return "sees"; } catch (SecurityException e) { return "refused"; } catch (android.hardware.camera2.CameraAccessException e) { return e.toString(); }
    }
    /** The screen, with a yes that somebody has given to the other app; and a film of the camera */
    static String screen(Context c, Intent yes) {
        String s; try { c.getSystemService(android.media.projection.MediaProjectionManager.class).getMediaProjection(-1, yes); s = "sees"; } catch (SecurityException e) { s = e.getMessage(); }
        android.media.MediaRecorder m = new android.media.MediaRecorder(); try { m.setVideoSource(android.media.MediaRecorder.VideoSource.CAMERA); return s + ", films"; } catch (RuntimeException e) { return s + ", " + e.getMessage(); } finally { m.release(); }
    }
    static int count; static String made = "";
    static Rumah me;
    @Override protected void attachBaseContext(Context c) { super.attachBaseContext(c); made += "attach "; me = this; }
    @Override public void onCreate() { super.onCreate(); made += "create"; getSharedPreferences("p", 0).edit().putInt("n", getSharedPreferences("p", 0).getInt("n", 0) + 1).commit(); }

    static String who(Context c) {
        String[] p = c.getPackageManager().getPackagesForUid(Binder.getCallingUid());
        return Binder.getCallingUid() + " " + Binder.getCallingPid() + " " + android.os.Process.myUid() + " " + android.os.Process.myPid() + " " + (p == null ? null : p[0]);
    }
    interface Does { void on(IBinder back) throws Exception; }
    static class Meja extends Binder {
        final Context c;
        Meja(Context c) { this.c = c; attachInterface(null, "meja"); }
        @Override protected boolean onTransact(int code, Parcel d, Parcel r, int flags) throws RemoteException {
            if (code > 100) return super.onTransact(code, d, r, flags);
            d.enforceInterface("meja");
            switch (code) {
                case 1: {
                    Bundle b = new Bundle();
                    b.putString("who", who(c)); b.putString("me", c.getPackageName() + " " + c.getApplicationInfo().uid + " " + c.getApplicationInfo().dataDir); b.putString("made", made); b.putInt("count", ++count);
                    b.putBoolean("main", Looper.getMainLooper().isCurrentThread()); b.putString("process", Application.getProcessName()); b.putString("class", getClass().getClassLoader() == c.getClassLoader() && Thread.currentThread().getContextClassLoader() == c.getClassLoader() ? "own" : "other");
                    b.putInt("starts", c.getSharedPreferences("p", 0).getInt("n", 0));
                    long id = clearCallingIdentity(); b.putString("cleared", getCallingUid() + ""); restoreCallingIdentity(id); b.putString("restored", getCallingUid() + "");
                    b.putString("label", c.getApplicationInfo().loadLabel(c.getPackageManager()).toString());
                    b.putInt("biasa", c.checkCallingPermission("id.tinydroid.tamu.BIASA")); b.putInt("kontak", c.checkCallingPermission("android.permission.READ_CONTACTS"));
                    r.writeNoException(); r.writeBundle(b); return true;
                }
                case 2: { // back while the other one waits
                    IBinder back = d.readStrongBinder();
                    Parcel p = Parcel.obtain(), q = Parcel.obtain();
                    p.writeInterfaceToken("tuan"); p.writeString("ya");
                    back.transact(1, p, q, 0); q.readException();
                    String s = q.readString(); p.recycle(); q.recycle();
                    r.writeNoException(); r.writeString(s + "|" + who(c)); return true;
                }
                case 3: throw new IllegalStateException("not now");
                case 4: throw new SecurityException("not you");
                case 5: { // later, without an answer
                    IBinder back = d.readStrongBinder(); int n = d.readInt();
                    Parcel p = Parcel.obtain(); p.writeInterfaceToken("tuan"); p.writeInt(n); p.writeString(who(c));
                    back.transact(2, p, null, FLAG_ONEWAY); p.recycle(); return true;
                }
                case 6: { Bundle b = d.readBundle(c.getClassLoader()); Barang x = b.getParcelable("x"); Bundle o = new Bundle(); o.putParcelable("x", new Barang(x.s + "+")); o.putBinder("b", new Meja(c)); r.writeNoException(); r.writeBundle(o); return true; }
                case 7: new Handler(Looper.getMainLooper()).post(() -> { throw new IllegalStateException("the guest falls"); }); r.writeNoException(); return true;
                case 8: { // a file that the other one has opened
                    try (FileInputStream i = new ParcelFileDescriptor.AutoCloseInputStream(d.readFileDescriptor())) { byte[] b = new byte[100]; int n = i.read(b); r.writeNoException(); r.writeString(new String(b, 0, n)); } catch (IOException e) { throw new RuntimeException(e); }
                    return true;
                }
                case 9: { // the provider of the other one, which is his own business
                    String s;
                    try (Cursor k = c.getContentResolver().query(Uri.parse("content://id.tinydroid.tuan.isi/x"), null, null, null, null)) { s = k == null ? "none" : "open"; } catch (SecurityException e) { s = "refused"; }
                    r.writeNoException(); r.writeString(s); return true;
                }
                case 10: { // work for later
                    JobScheduler j = c.getSystemService(JobScheduler.class);
                    Tugas.done = new CountDownLatch(1);
                    j.schedule(new JobInfo.Builder(1, new ComponentName(c, Tugas.class)).build());
                    boolean ok; try { ok = Tugas.done.await(10, TimeUnit.SECONDS); } catch (InterruptedException e) { ok = false; }
                    r.writeNoException(); r.writeString(ok + " " + Tugas.who); return true;
                }
                case 11: { PendingIntent p = PendingIntent.getBroadcast(c, 1, new Intent("id.tinydroid.tamu.KABAR").setPackage(c.getPackageName()).putExtra("from", "pending"), 0); r.writeNoException(); p.writeToParcel(r, 0); return true; }
                case 16: r.writeNoException(); r.writeString(blue(c)); return true;
                case 13: { // what belongs to each app alone
                    Bundle b = new Bundle(); b.putString("id", android.provider.Settings.Secure.getString(c.getContentResolver(), "android_id"));
                    NotificationManager m = c.getSystemService(NotificationManager.class); m.createNotificationChannel(new NotificationChannel("t", "T", 3)); b.putInt("channels", m.getNotificationChannels().size());
                    android.webkit.CookieManager k = android.webkit.CookieManager.getInstance(); k.setCookie("http://tuan.test/", "g=1"); b.putString("cookies", k.getCookie("http://tuan.test/"));
                    try { java.security.KeyStore s = java.security.KeyStore.getInstance("AndroidKeyStore"); s.load(null); b.putBoolean("key", s.containsAlias("k")); } catch (Exception e) { throw new RuntimeException(e); }
                    r.writeNoException(); r.writeBundle(b); return true;
                }
                case 14: r.writeNoException(); r.writeString(Rumah.ear()); return true;
                case 19: Rumah.feel(c); r.writeNoException(); return true;
                case 18: r.writeNoException(); r.writeString(Rumah.place(c)); return true;
                case 17: { android.content.Intent i = Intent.CREATOR.createFromParcel(d); r.writeNoException(); r.writeString(Rumah.screen(Rumah.me, i)); return true; }
                case 15: r.writeNoException(); r.writeString(Rumah.eye(Rumah.me)); return true;
                case 12: new Thread(() -> { throw new Error("in a thread"); }, "jatuh").start(); r.writeNoException(); return true;
            }
            return false;
        }
    }
    public static class Kerja extends Service {
        static boolean unbound;
        @Override public IBinder onBind(Intent i) { return new Meja(this); }
        @Override public int onStartCommand(Intent i, int f, int id) { sendBroadcast(new Intent("id.tinydroid.tuan.DATANG").setPackage("id.tinydroid.tuan").putExtra("x", i.<Barang>getParcelableExtra("x").s)); stopSelf(); return START_NOT_STICKY; }
    }
    public static class Surat extends Service {
        final Messenger m = new Messenger(new Handler(Looper.getMainLooper()) { @Override public void handleMessage(Message a) { try { Message b = Message.obtain(null, a.what + 1); b.getData().putInt("uid", a.sendingUid); a.replyTo.send(b); } catch (RemoteException e) { } } });
        @Override public IBinder onBind(Intent i) { return m.getBinder(); }
    }
    public static class Tutup extends Service { @Override public IBinder onBind(Intent i) { return new Binder(); } }
    public static class Serumah extends Tutup { }
    public static class Biasa extends Tutup { }
    public static class Tugas extends JobService { static CountDownLatch done; static String who; @Override public boolean onStartJob(JobParameters p) { who = getPackageName() + " " + android.os.Process.myUid(); done.countDown(); return false; } @Override public boolean onStopJob(JobParameters p) { return false; } }
    public static class Kabar extends BroadcastReceiver { @Override public void onReceive(Context c, Intent i) { c.sendBroadcast(new Intent("id.tinydroid.tuan.DATANG").setPackage("id.tinydroid.tuan").putExtra("x", "receiver " + i.getStringExtra("from") + " " + c.getPackageName())); } }
    /** Asks the next one while it is made itself */
    public static class Awal extends ContentProvider {
        @Override public boolean onCreate() { try (Cursor c = getContext().getContentResolver().query(Uri.parse("content://id.tinydroid.tamu.isi/x"), null, null, null, null)) { made += "first " + (c == null ? 0 : c.getCount()) + " "; } return true; }
        @Override public Cursor query(Uri u, String[] p, String s, String[] a, String o) { return null; } @Override public String getType(Uri u) { return null; } @Override public Uri insert(Uri u, ContentValues v) { return null; } @Override public int delete(Uri u, String s, String[] a) { return 0; } @Override public int update(Uri u, ContentValues v, String s, String[] a) { return 0; }
    }
    public static class Isi extends ContentProvider {
        @Override public boolean onCreate() { made += "provider "; return true; }
        @Override public Cursor query(Uri u, String[] p, String s, String[] a, String o) { MatrixCursor c = new MatrixCursor(new String[] { "_id", "who", "pkg" }); for (int i = 0; i < 300; i++) c.addRow(new Object[] { i, who(getContext()), getCallingPackage() }); return c; }
        @Override public Bundle call(String m, String a, Bundle b) { Bundle o = new Bundle(); o.putString("r", m + a + b.getString("k")); return o; }
        @Override public ParcelFileDescriptor openFile(Uri u, String m) throws FileNotFoundException { File f = new File(getContext().getFilesDir(), "f"); try (FileOutputStream o = new FileOutputStream(f)) { o.write("from the guest".getBytes()); } catch (IOException e) { throw new RuntimeException(e); } return ParcelFileDescriptor.open(f, ParcelFileDescriptor.MODE_READ_ONLY); }
        @Override public String getType(Uri u) { return "text/plain"; }
        @Override public Uri insert(Uri u, ContentValues v) { throw new UnsupportedOperationException("only to look at"); }
        @Override public int delete(Uri u, String s, String[] a) { return 0; }
        @Override public int update(Uri u, ContentValues v, String s, String[] a) { return 0; }
    }
    public static class Rahasia extends Isi { @Override public boolean onCreate() { return true; } }
    public static class Halaman extends Activity {
        @Override protected void onCreate(Bundle b) { super.onCreate(b);
            if (getIntent().getBooleanExtra("web", false)) {
                android.webkit.WebView w = new android.webkit.WebView(this); w.getSettings().setJavaScriptEnabled(true); w.getSettings().setDomStorageEnabled(true); setContentView(w);
                w.setWebChromeClient(new android.webkit.WebChromeClient() { @Override public void onReceivedTitle(android.webkit.WebView v, String t) { if (t.startsWith("saw")) { setResult(RESULT_OK, new Intent().putExtra("saw", t)); finish(); } } });
                w.loadDataWithBaseURL("http://tuan.test/", "<script>const s='saw '+document.cookie+'|'+localStorage.x;document.cookie='h=1;max-age=9999';localStorage.x='guest';document.title=s</script>", "text/html", "utf-8", null);
                return;
            }
            if (b == null && !getIntent().getBooleanExtra("stay", false)) startActivityForResult(new Intent(this, Dalam.class), 5); }
        @Override protected void onActivityResult(int q, int c, Intent d) { setResult(RESULT_OK, new Intent().putExtra("who", getCallingPackage() + " " + android.os.Process.myUid() + " " + getPackageName()).putExtra("in", d.getStringExtra("in")).setData(Uri.parse("content://" + getPackageName() + ".rahasia/satu")).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION).putExtra("x", new Barang(getIntent().<Barang>getParcelableExtra("x").s))); finish(); }
    }
    public static class Dalam extends Activity { @Override protected void onResume() { super.onResume(); setResult(RESULT_OK, new Intent().putExtra("in", "inside " + getCallingPackage())); finish(); } }
}
