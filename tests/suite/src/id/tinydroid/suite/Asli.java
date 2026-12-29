package id.tinydroid.suite;

/** Native code, if this suite was built with some. */
class Asli {
    static native int sinyal(); static native int huruf(); static native int tulis(); static native int jaringan();
    static native void ini();
    static native int dunia();
    static native void hitung(int n);
    static native int henti(int us);
    static native int alamat(int fd); static native int baca(int fd); static native int peta(int fd, int off, int n); static native int titipkan(int fd);
    static native long pembebas(int what);
    static native int soket(int port);
    static native int ramai();
    static native int antre();
    static native int bicara(boolean on);
    static native int jebakan();
    static native int tengah();
    static native int buka();
    static native int warisan();
    static native int pintu();
    static native int rumah(String dir);
    static native int pautan(String dir);
    static native int surat(int what);
    static native int susulan(int[] a, int[] b, int n);
    static native int susulanAkhir(int[] a);
    static native int titip();
    /** A part of an open file, or a whole one by its name, played by OpenSL ES: 0, or which step went wrong */
    static native int lagu(int fd, long off, long len, String path, int ms);
    static void all(Suite s) {
        if (Asli.class.getClassLoader().getResource("lib/arm64-v8a/libasli.so") == null) return;
        System.loadLibrary("asli");
        for (int k = 0; k < 3; k++) s.test("signals " + k, () -> {
            java.util.concurrent.SynchronousQueue<String> q = new java.util.concurrent.SynchronousQueue<>();
            String[] got = new String[1];
            Thread t = new Thread(() -> { ini(); try { got[0] = q.take(); } catch (InterruptedException e) { } });
            t.start(); Thread.sleep(20);
            Suite.eq(sinyal(), 15);
            q.put("surat"); t.join(); Suite.eq(got[0], "surat");
        });
        s.test("signals in the middle", () -> Suite.eq(tengah(), 8));
        s.test("the world stops, and goes on", () -> { for (int k = 0; k < 2; k++) Suite.eq(dunia(), 0); });
        s.test("a signal on the way back to Java", () -> {
            java.util.concurrent.SynchronousQueue<String> q = new java.util.concurrent.SynchronousQueue<>(); int bad = 0;
            Thread t = new Thread(() -> { try { do hitung(150000); while (!q.take().equals("end")); } catch (InterruptedException e) { } }); henti(-1); t.start();
            for (int i = 0; i < 150 && bad == 0; i++) { bad = henti(i % 30 * 40); q.put(i == 149 || bad != 0 ? "end" : "again"); }
            t.join(); Suite.eq(bad, 0);
        });
        s.test("files that are opened while signals come", () -> { s.getFilesDir(); Suite.eq(buka(), 4); });
        s.test("threads that pass a turn around by futex while they compute", () -> { int[] got = { 0 }; for (int k = 0; k < 3; k++) { Thread t = new Thread(() -> got[0] = antre()); t.start(); t.join(); Suite.eq(got[0], 1600); } });
        s.test("locks with priority inheritance", () -> { for (int k = 0; k < 2; k++) Suite.eq(warisan(), 7); });
        s.test("a futex with a second word", () -> { for (int k = 0; k < 3; k++) Suite.eq(pintu(), 4); });
        s.test("local sockets with a path in native code", () -> Suite.eq(rumah(s.getFilesDir().getPath()), 10));
        s.test("symbolic links in native code", () -> { new java.io.File(s.getFilesDir(), "tali").mkdirs(); for (int k = 0; k < 2; k++) Suite.eq(pautan(s.getFilesDir() + "/tali"), 9); });
        s.test("a pipe wakes somebody on another processor", () -> {
            surat(0); String late = ""; long t = System.nanoTime();
            // this thread is never at rest, so nobody looks around for others who might have something to do
            while (surat(2) < 0 && System.nanoTime() - t < 40000000000L);
            // (that takes seconds without the translator)
            Suite.eq(surat(2), 0);
            for (int k = 1; k <= 40 && late.isEmpty(); k++) {
                t = System.nanoTime(); while (System.nanoTime() - t < 1500000);
                t = System.nanoTime(); surat(1); while (surat(2) < k && System.nanoTime() - t < 1000000000);
                if (surat(2) < k) late = k + " not there after a second";
            }
            Suite.eq(surat(3), 0); Suite.eq(late, "");
        });
        s.test("threads from both sides", () -> {
            int[] bad = { 0 }; Thread w = new Thread(() -> bad[0] = ramai()); long t = System.nanoTime(); w.start();
            for (int i = 0; i < 60; i++) { Thread x = new Thread(Asli::ini); x.start(); x.join(); }
            w.join(); Suite.eq(bad[0], 0); t = (System.nanoTime() - t) / 1000000; Suite.eq(t < 2500 ? "" : t + " ms", "");
        });
        s.test("the list of fonts for native code", () -> Suite.eq(huruf(), 0));
        s.test("names asked for one network", () -> Suite.eq(jaringan(), 0));
        s.test("code that is written while it runs", () -> Suite.eq(tulis(), 0));
        s.test("native threads that call Java", () -> {
            int[] bad = { -1 }; Thread w = new Thread(() -> bad[0] = bicara(true)); w.start(); Thread.sleep(5);
            // each of these is the first one in its place: they all stay until the end
            Object[] some = new Object[64]; Thread[] all = new Thread[80]; java.util.concurrent.CountDownLatch end = new java.util.concurrent.CountDownLatch(1);
            for (int i = 0; i < all.length; i++) {
                all[i] = new Thread(() -> { ini(); try { end.await(); } catch (InterruptedException e) { } }); all[i].start();
                for (int k = 0; k < 2000; k++) some[k & 63] = new byte[900];
                Thread.yield();
            }
            bicara(false); w.join(); end.countDown(); for (Thread x : all) x.join(); Suite.eq(bad[0], 0);
        });
        s.test("an array that is written after it was given back", () -> {
            int[] a = new int[4], b = { 1, 2, 3, 4 }; Suite.eq(susulan(a, b, 4), 7);
            Suite.eq(java.util.Arrays.toString(a) + java.util.Arrays.toString(b), "[7, 102, 102, 103][1, 2, 3, 9]");
            int[] c = new int[2]; Suite.eq(susulanAkhir(c), 0); Suite.eq(java.util.Arrays.toString(c), "[1, 2]");
        });
        s.test("a library that needs only libandroid", () -> { System.loadLibrary("titip"); Suite.eq(titip(), 7); });
        s.test("programs of an app", () -> {
            String prog = s.getApplicationInfo().nativeLibraryDir + "/libprogram.so"; java.io.File here = s.getFilesDir();
            ProcessBuilder b = new ProcessBuilder(prog, "satu dua", "", "\u00e9").directory(here); b.environment().put("NAMA", "uji=1"); Process p = b.start();
            Suite.eq(new java.io.BufferedReader(new java.io.InputStreamReader(p.getInputStream())).readLine(), "4[satu dua][][\u00e9] " + here.getCanonicalPath() + " uji=1 0"); Suite.eq(p.waitFor(), 42);
            Process q = new ProcessBuilder(prog, "salin").start(); byte[] d = new byte[300000]; new java.util.Random(5).nextBytes(d);
            Thread w = new Thread(() -> { try (java.io.OutputStream o = q.getOutputStream()) { o.write(d); } catch (java.io.IOException e) { } }); w.start();
            java.io.DataInputStream i = new java.io.DataInputStream(q.getInputStream()); byte[] g = new byte[d.length]; i.readFully(g); Suite.eq(i.read(), -1); int bad = 0; for (int k = 0; k < g.length; k++) if (g[k] != (d[k] ^ 1)) bad++; Suite.eq(bad, 0);
            Suite.eq(new java.io.BufferedReader(new java.io.InputStreamReader(q.getErrorStream())).readLine(), "300000"); Suite.eq(q.waitFor(), 0);
            Suite.eq(new ProcessBuilder(prog, "jatuh").start().waitFor(), 134);
            // nothing is lost, also not after a while, when the memory of the device begins to be packed
            int lost = 0; for (int k = 0; k < 120; k++) { Process e = new ProcessBuilder(prog, "a").start(); if (new java.io.BufferedReader(new java.io.InputStreamReader(e.getInputStream())).readLine() == null) lost++; e.waitFor(); } Suite.eq(lost, 0);
            Process t = new ProcessBuilder(prog, "tidur").start(); Suite.eq(t.getInputStream().read(), (int) 'x'); t.destroy(); Suite.eq(t.waitFor() > 128, true);
            Process h = Runtime.getRuntime().exec(new String[] { "sh", "-c", "echo halo | " + prog + " salin; " + prog + " a | wc -c" }); Suite.eq(new java.io.BufferedReader(new java.io.InputStreamReader(h.getInputStream())).readLine(), "i`mn\u000b16"); h.waitFor();
            // one that goes on and on, and nobody reads any more: it ends, too
            long now = android.os.SystemClock.uptimeMillis(); Process z = Runtime.getRuntime().exec(new String[] { "sh", "-c", "cat /dev/zero | " + prog + " salin | head -c 3 | wc -c" }); Suite.eq(new java.io.BufferedReader(new java.io.InputStreamReader(z.getInputStream())).readLine().trim(), "3"); Suite.eq(z.waitFor(), 0); Suite.eq(android.os.SystemClock.uptimeMillis() - now < 5000, true);
        });
        s.test("programs that start others", () -> {
            String d = s.getApplicationInfo().nativeLibraryDir; Process p = new ProcessBuilder(d + "/libprogram.so", "induk", d + "/libasli.so").directory(s.getFilesDir()).start();
            String l = new java.io.BufferedReader(new java.io.InputStreamReader(p.getInputStream())).readLine(); Suite.eq(p.waitFor(), 0); Suite.eq(l, "dari cangkang");
            // a script that is not for the shell
            java.io.File f = new java.io.File(s.getFilesDir(), "naskah"); try (java.io.FileOutputStream o = new java.io.FileOutputStream(f)) { o.write(("#!" + d + "/libprogram.so satu\nexit 3\n").getBytes()); }
            Process q = new ProcessBuilder(f.getPath(), "dua").start(); Suite.eq(new java.io.BufferedReader(new java.io.InputStreamReader(q.getInputStream())).readLine().startsWith("4[satu][" + f.getPath() + "][dua]"), true); Suite.eq(q.waitFor(), 42); f.delete();
        });
        s.test("programs of an app, and nobody listens", () -> {
            String prog = s.getApplicationInfo().nativeLibraryDir + "/libprogram.so";
            // the app does not want to know what goes wrong
            Process p = new ProcessBuilder(prog, "ribut").start(); p.getErrorStream().close(); Suite.eq(new java.io.BufferedReader(new java.io.InputStreamReader(p.getInputStream())).readLine(), "sudah"); Suite.eq(p.waitFor(java.util.concurrent.TimeUnit.SECONDS.toMillis(5), java.util.concurrent.TimeUnit.MILLISECONDS), true); Suite.eq(p.exitValue(), 7);
            // a program that does not read: whoever writes to it has to wait, and what he has does not pile up
            Process q = new ProcessBuilder(prog, "tidur").start(); long[] n = { 0 }; Thread w = new Thread(() -> { byte[] b = new byte[16384]; try { java.io.OutputStream o = q.getOutputStream(); while (n[0] < 64 << 20) { o.write(b); o.flush(); n[0] += b.length; } } catch (java.io.IOException e) { } }); w.start();
            Suite.eq(q.getInputStream().read(), (int) 'x'); long was = -1; for (int i = 0; i < 100 && was != n[0]; i++) { was = n[0]; Thread.sleep(200); } q.destroy(); w.join(5000); Suite.eq(w.isAlive(), false); Suite.eq(was < 4 << 20 ? "" : was + " bytes", "");
        });
        s.test("native hooks", () -> { for (int k = 0; k < 2; k++) Suite.eq(jebakan(), 12); });
        s.test("addresses where nothing is", () -> {
            for (int k = 0; k < 2; k++) try (android.os.ParcelFileDescriptor d = android.os.ParcelFileDescriptor.open(new java.io.File(s.getPackageCodePath()), android.os.ParcelFileDescriptor.MODE_READ_ONLY)) { Suite.eq(alamat(d.getFd()), 15); }
        });
        if (!Suite.prop("debug.port").isEmpty()) s.test("native sockets", () -> Suite.eq(soket(Integer.parseInt(Suite.prop("debug.port"))), 25));
        s.test("tahan: memory that the app's own code frees", () -> {
            java.lang.reflect.Method m = Class.forName("libcore.util.NativeAllocationRegistry").getDeclaredMethod("applyFreeFunction", long.class, long.class); m.setAccessible(true);
            m.invoke(null, pembebas(0), pembebas(1)); m.invoke(null, pembebas(0), pembebas(1)); Suite.eq(pembebas(2), 14L);
        });
        System.loadLibrary("lagu");
        s.test("OpenSL files", () -> {
            try (android.content.res.AssetFileDescriptor a = s.getResources().openRawResourceFd(R.raw.mp3_dua)) { Suite.eq(lagu(a.getParcelFileDescriptor().getFd(), a.getStartOffset(), a.getLength(), null, 500), 0); }
            java.io.File f = new java.io.File(s.getCacheDir(), "lagu");
            try (java.io.InputStream i = s.getResources().openRawResource(R.raw.ogg_dua); java.io.FileOutputStream o = new java.io.FileOutputStream(f)) { o.write(Suite.all(i)); }
            Suite.eq(lagu(-1, 0, 0, f.getPath(), 500), 0); f.delete();
        });
    }
}
