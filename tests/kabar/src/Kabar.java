package id.tinydroid.kabar;

import android.app.*;
import android.content.*;
import android.graphics.*;
import android.graphics.drawable.Icon;
import android.os.*;
import android.util.Log;

/** An app that has something to say (tests/kabar.sh). The extra `what` has a word for each notification that it posts, or for something else that it does. */
public class Kabar extends Activity {
    static void say(String s) { Log.i("Kabar", s); }
    /** Something that only this app knows how to read */
    public static final class Isi implements Parcelable {
        final String s; Isi(String s) { this.s = s; }
        public int describeContents() { return 0; }
        public void writeToParcel(Parcel p, int f) { p.writeString(s); }
        public static final Creator<Isi> CREATOR = new Creator<Isi>() { public Isi createFromParcel(Parcel p) { return new Isi(p.readString()); } public Isi[] newArray(int n) { return new Isi[n]; } };
    }
    static NotificationManager nm(Context c) { return c.getSystemService(NotificationManager.class); }
    static PendingIntent page(Context c, String s) { return PendingIntent.getActivity(c, s.hashCode(), new Intent(c, Baca.class).putExtra("s", s).putExtra("isi", new Isi("isi " + s)), PendingIntent.FLAG_UPDATE_CURRENT); }
    static PendingIntent button(Context c, String s) { return PendingIntent.getBroadcast(c, s.hashCode(), new Intent(c, Tombol.class).setAction(s).putExtra("isi", new Isi("isi " + s)), PendingIntent.FLAG_UPDATE_CURRENT); }
    static Notification.Builder of(Context c, String ch, String title) { return new Notification.Builder(c, ch).setSmallIcon(android.R.drawable.ic_dialog_email).setContentTitle(title).setContentText("Isi dari " + title); }
    static Bitmap red(int w, int h, boolean solid) { Bitmap b = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888); b.eraseColor(solid ? 0xffcc2200 : 0x80cc2200); if (solid) b.setHasAlpha(false); return b; }
    static void post(Context c, String w) {
        RemoteInput in = new RemoteInput.Builder("jawab").setLabel("Tulis").build();
        Notification.Action reply = new Notification.Action.Builder(Icon.createWithResource(c, android.R.drawable.ic_menu_send), "Balas", button(c, "balas")).addRemoteInput(in).build(), read = new Notification.Action.Builder(null, "Dibaca", button(c, "dibaca")).build();
        Bundle own = new Bundle(); own.putParcelable("milik", new Isi("x")); own.putString("teks", "y");
        switch (w) {
            case "surat": nm(c).notify("a b", 1, of(c, "biasa", "Surat").setContentIntent(page(c, "surat")).setDeleteIntent(button(c, "buang")).setAutoCancel(true).setExtras(own).setLargeIcon(red(64, 64, false)).setStyle(new Notification.BigPictureStyle().bigPicture(red(400, 300, true))).build()); break;
            case "obrolan": nm(c).notify(2, of(c, "penting", "Obrolan").setContentIntent(button(c, "loncat")).addAction(read).addAction(reply).build()); break;
            case "balik": nm(c).notify(3, of(c, "biasa", "Balik").setContentIntent(PendingIntent.getActivity(c, 0, new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER).setClass(c, Kabar.class), 0)).build()); break;
            case "sebentar": nm(c).notify(4, of(c, "biasa", "Sebentar").setTimeoutAfter(6000).build()); break;
            case "unduh": nm(c).notify(5, of(c, "sunyi", "Unduh").setOngoing(true).setProgress(100, 40, false).build()); break;
            case "sematan": nm(c).notify(6, of(c, "sunyi", "Sematan").setOngoing(true).build()); break;
            case "depan": c.startForegroundService(new Intent(c, Depan.class)); break;
            case "rahasia": nm(c).notify(8, of(c, "biasa", "Rahasia").setVisibility(Notification.VISIBILITY_SECRET).build()); break;
            case "ubah": nm(c).notify("a b", 1, of(c, "biasa", "Surat").setContentText("Berubah").setContentIntent(page(c, "ubah")).build()); break;
            case "diam": nm(c).notify("a b", 1, of(c, "biasa", "Surat").setContentText("Diam-diam").setOnlyAlertOnce(true).setContentIntent(page(c, "diam")).build()); break;
            case "lunak": nm(c).notify(9, of(c, "sunyi", "Lunak").setVisibility(Notification.VISIBILITY_PUBLIC).build()); break;
            case "tutup": nm(c).cancel("a b", 1); break;
            case "daftar": StringBuilder s = new StringBuilder("daftar"); for (android.service.notification.StatusBarNotification n : nm(c).getActiveNotifications()) { Bundle x = n.getNotification().extras; Bitmap b = x.getParcelable(Notification.EXTRA_PICTURE); s.append(' ').append(n.getTag()).append(':').append(n.getId()).append(':').append(x.getString("teks")).append(b == null ? "" : ":" + b.getWidth() + "x" + b.getHeight() + ":" + Integer.toHexString(b.getPixel(9, 9) & 0xf0f0f0)); } say(s + "; on " + nm(c).areNotificationsEnabled()); break;
        }
    }
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        for (Object[] x : new Object[][] { { "biasa", 3 }, { "penting", 4 }, { "sunyi", 2 } }) nm(this).createNotificationChannel(new NotificationChannel((String) x[0], (String) x[0], (Integer) x[1]));
        String w = getIntent().getStringExtra("what");
        say("utama " + (b == null ? "baru" : "kembali") + " " + w);
        setContentView(new android.widget.TextView(this));
        if (b == null && w != null) go(w.split(" "), 0);
        // whoever plays the desktop says by a file what comes next (tests/jendela.js)
        new Handler().postDelayed(new Runnable() { public void run() { java.io.File f = new java.io.File(getFilesDir(), "lagi"); if (f.exists()) try { String s = new String(java.nio.file.Files.readAllBytes(f.toPath())).trim(); f.delete(); go(s.split(" "), 0); } catch (java.io.IOException e) { } if (!isDestroyed()) new Handler().postDelayed(this, 100); } }, 100);
    }
    private void go(String[] w, int i) { if (i < w.length) { post(this, w[i]); new Handler().postDelayed(() -> go(w, i + 1), 60); } }
    @Override protected void onNewIntent(Intent i) { say("lagi " + i.getStringExtra("what")); }
    /** Where a notification leads to */
    public static class Baca extends Activity {
        @Override protected void onCreate(Bundle b) { super.onCreate(b); setContentView(new android.widget.TextView(this)); Isi i = getIntent().getParcelableExtra("isi"); say("baca " + getIntent().getStringExtra("s") + ", " + (i == null ? null : i.s)); }
    }
    public static class Tombol extends BroadcastReceiver {
        @Override public void onReceive(Context c, Intent i) {
            Isi x = i.getParcelableExtra("isi"); Bundle r = RemoteInput.getResultsFromIntent(i);
            say("tombol " + i.getAction() + ", " + (x == null ? null : x.s) + ", " + (r == null ? null : r.getCharSequence("jawab")));
            // (what was written is there now, and the old way to open a page)
            if ("balas".equals(i.getAction())) nm(c).notify(2, of(c, "penting", "Obrolan").setContentText("Kamu: " + (r == null ? null : r.getCharSequence("jawab"))).build());
            if ("loncat".equals(i.getAction())) c.startActivity(new Intent(c, Baca.class).putExtra("s", "loncat").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        }
    }
    public static class Depan extends Service {
        @Override public int onStartCommand(Intent i, int f, int id) { startForeground(7, of(this, "sunyi", "Depan").build()); say("depan"); return START_NOT_STICKY; }
        @Override public IBinder onBind(Intent i) { return null; }
    }
}
