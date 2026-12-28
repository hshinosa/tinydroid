package id.tinydroid.debug;

import android.app.Activity;
import android.os.Bundle;
import android.os.Debug;
import android.util.Log;
import android.widget.TextView;
import java.util.ArrayList;
import java.util.List;

/** Threads for a debugger to look at (tests/debug.py). The numbers of lines are found by the marks at their ends. */
public class Main extends Activity {
    static int extra = 100, rounds, last;
    static final Object LOCK = new Object();
    static boolean late;
    int field = 5;
    String word = "nol";
    volatile long seen;

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        TextView t = new TextView(this);
        t.setText("Debug");
        t.setOnClickListener(v -> tapped(v.getId()));
        setContentView(t);
        new Thread(this::turns, "worker").start();
        new Thread(() -> { synchronized (LOCK) { while (true) try { LOCK.wait(); } catch (InterruptedException e) { Log.i("Debug", "interrupted"); } } }, "waiter").start();
    }
    void tapped(int id) { Log.i("Debug", "tapped " + id); }
    /** Goes round and round: what it calls is translated soon. */
    void turns() {
        for (int i = 0; ; i++) {
            int r = work(i);
            seen = r;
            rounds++;
            if (i % 50 == 0) Log.i("Debug", "round " + i + " extra " + extra + " " + Debug.isDebuggerConnected());
            try { odd(i); } catch (IllegalStateException e) { last = -1; } // caught
            if (late) { late = false; new Late().hello(i); }
            try { Thread.sleep(4); } catch (InterruptedException e) { }
        }
    }
    /** Much to do, over and over */
    static int mix(int a, int b) {
        int x = a * 31 + b;
        return x ^ x >>> 3;
    }
    int work(int n) {
        int sum = 0; // first
        long big = n * 10_000_000_000L;
        double half = n / 2.0;
        String text = "n" + n; // text
        List<String> all = new ArrayList<>(); // list
        all.add(text);
        for (int i = 0; i < 300; i++) sum += mix(i, n); // loop
        int part = inner(n, field); // call
        int[] row = { n, part, 3 }; // row
        last = part + extra + row[2]; // last
        return sum + (int) (big % 7) + (int) half + all.size(); // end
    }
    static int inner(int a, int b) {
        int c = a * b; // in
        c += one(); // one
        return c + 1; // out
    }
    static int one() { return 1; } // getter
    int getField() { return field; } // field
    String say(String who, int n, long l) { return who + "/" + n + "/" + l + "/" + word; }
    static int fails(int n) { throw new IllegalArgumentException("no " + n); }
    static int slow() { int n = 0; for (int i = 0; i < 1000; i++) n += mix(i, 1); return n; }
    static void odd(int i) { if (i % 100 == 99) throw new IllegalStateException("odd " + i); } // throws

    public static class Point {
        public int x, y;
        public Point(int x, int y) { this.x = x; this.y = y; }
        @Override public String toString() { return x + "," + y; }
    }
    /** Nobody needs this before the debugger wants it to be there. */
    public static class Late {
        static final long BORN = System.nanoTime();
        void hello(int n) { last = n; } // late
    }
}
