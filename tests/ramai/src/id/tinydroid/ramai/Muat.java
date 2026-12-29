package id.tinydroid.ramai;
import android.app.Activity;
import android.os.*;
import android.util.Log;
import java.util.Locale;
/**
 * A game that loads while Java has much to do, as with the libraries of advertisements: "native" threads of native code unpack (3), the main thread and two
 * threads of Java always have work. How many pieces the native threads get done a second, and how far Java gets meanwhile. Extras: "native", "detik" how long.
 * tests/ramai.sh prints what is said here.
 */
public class Muat extends Activity implements Runnable {
    static native void mulai(int n); static native long sudah(); static native void selesai();
    static volatile boolean over; static volatile int sink; final long[] java = new long[3]; final Handler h = new Handler();
    int extra(String k, int d) { String s = getIntent().getStringExtra(k); return s == null ? d : Integer.parseInt(s); }
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b); System.loadLibrary("muat"); final int secs = extra("detik", 8), n = extra("native", 3);
        over = false;
        new Thread(() -> {
            nap(500); mulai(n); runOnUiThread(this);
            for (int i = 1; i < 3; i++) { final int k = i; new Thread(() -> { while (!over) { sink += Ramai.spin(3000); java[k]++; } }, "java" + k).start(); }
            nap(2000);
            long a = sudah(), j = java[0] + java[1] + java[2], began = System.nanoTime(); Log.i("ramai", "mulai");
            nap(secs * 1000L);
            long z = sudah(); double s = (System.nanoTime() - began) / 1e9; long jz = java[0] + java[1] + java[2]; Log.i("ramai", "cukup");
            over = true; selesai();
            Log.i("ramai", String.format(Locale.ROOT, "native %.0f pieces a second; Java %.0f rounds a second", (z - a) / s, (jz - j) / s));
            Log.i("ramai", "selesai"); Log.i("Uji", "done, ramai");
        }, "sutradara").start();
    }
    static void nap(long ms) { try { Thread.sleep(ms); } catch (InterruptedException e) { } }
    /** The main thread: one piece of work after the other, with the others in between */
    @Override public void run() { if (over) return; sink += Ramai.spin(3000); java[0]++; h.post(this); }
}
