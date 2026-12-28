// The order of events and what is said when something fails follow Android (Apache-2.0), see NOTICE
package tinydroid;

import android.app.PendingIntent;
import android.bluetooth.*;
import android.bluetooth.le.*;
import android.companion.*;
import android.content.*;
import android.net.Uri;
import android.os.*;
import android.util.Log;
import java.io.*;
import java.util.*;
import java.util.function.Consumer;

/**
 * Bluetooth Low Energy through the browser that shows the device (host/src/serve.html, Web Bluetooth). The browser has a list of its own in which somebody chooses one device after a click, and says
 * nothing about any other: so a scan finds what is chosen there. It gives a device a name that means nothing, from which its address is made here, and it releases only services that were named before
 * the choice. Everything else (advertising, a server, classic Bluetooth, how strong the signal is) it does not have, and apps hear what they hear on a phone without it.
 *   bt scan <package> <app> <services> <sure> <filters>    somebody looks for devices; `sure` is what a device that fits advertises in any case. "bt off": nobody does any more
 *   bt none <app>                                          an app wants Bluetooth and there is none
 *   gatt <number> open|close|list|read|write|miss ...      the answer has the same number: "gatt <number> ok ..." or "gatt <number> no <error> <why>"
 * and from there
 *   bluetooth yes <page>, bluetooth no <why>
 *   bt found <id> <name> <sure> <chosen just now, or for the same filters>, bt stop
 *   gatt at <id> <handle> <bytes>, gatt gone <id>, gatt mtu <id> <size>
 * Bytes are in hex, "-" is nothing, and names are written as in an URL.
 */
final class Blue {
    private Blue() { }
    private static final String TAG = "Bluetooth";
    /** Whoever has the small kind has an adapter that is on. Apps that ask for "bluetooth" want to know that; that nobody is near who speaks the classic kind happens on a phone, too. */
    static final String[] FEATURES = { "android.hardware.bluetooth", "android.hardware.bluetooth_le", "android.software.companion_device_setup" };
    static boolean has() { String s = Senses.there() ? Senses.last("bluetooth") : null; return s != null && s.startsWith("yes"); }
    static boolean feature(String f) { return Arrays.asList(FEATURES).contains(f) && has(); }

    /** All UUIDs that stand in the code of the app as a text, with commas between them: among them are the services that it will ask for. */
    private static native String named();
    private static final String BASE = "-0000-1000-8000-00805f9b34fb";
    private static final UUID CCCD = UUID.fromString("00002902" + BASE);
    /** Services that no page may use (https://github.com/WebBluetoothCG/registries, gatt_blocklist.txt): input devices, updates without a signature, keys for signing in */
    private static final List<String> BLOCKED = Arrays.asList("00001812" + BASE, "00001530-1212-efde-1523-785feabcd123", "f000ffc0-0451-4000-b000-000000000000", "00060000" + BASE, "0000fffd" + BASE, "0000fff9" + BASE, "0000fde2" + BASE);
    /** What an answer to a wish that failed says, apart from those that Android has names for: the connection did not come about, and it broke off */
    private static final int ERROR = 133, TIMEOUT = 8;
    /** The range of ScanResult.getRssi ends one below: the number with which a controller says that it does not know. */
    private static final int UNKNOWN = 127;

    /** Everything below is guarded by it. Nobody calls an app who holds it. */
    private static final Object LOCK = new Object();
    static final File FILES = new File("/data/system/bluetooth");
    private static final class Dev { final App of; final String address; String id, name; boolean up, opening; /* which attempt to connect counts */ int turn, mtu; Dev(App o, String a) { of = o; address = a; } }
    /** One package: another one that lives beside the open app has devices and permissions of its own. */
    private static final class App {
        final String pkg; final HashMap<String, Dev> devs = new HashMap<>(); final TreeSet<String> uuids = new TreeSet<>(), /* those that do not stand in its code, or may not */ learned = new TreeSet<>(), pals = new TreeSet<>();
        private String kept = "";
        App(String p) {
            pkg = p;
            for (String s : named().split(",")) if (!s.isEmpty()) uuids.add(s);
            if (file().exists()) try {
                kept = Apps.read(file());
                for (String l : kept.split("\n")) {
                    String[] w = l.split(" ");
                    if (w[0].equals("uuid") && w.length == 2) { uuids.add(w[1]); learned.add(w[1]); }
                    else if (w[0].equals("pal") && w.length == 2) pals.add(w[1]);
                    else if (w[0].equals("dev") && w.length == 4) { Dev d = dev(w[1]); d.id = w[2]; d.name = Uri.decode(w[3]); }
                }
            } catch (IOException e) { }
        }
        private File file() { return new File(FILES, pkg); }
        void save() {
            StringBuilder s = new StringBuilder();
            synchronized (LOCK) {
                for (String u : learned) s.append("uuid ").append(u).append('\n');
                for (String u : pals) s.append("pal ").append(u).append('\n');
                for (Dev d : devs.values()) if (d.id != null) s.append("dev ").append(d.address).append(' ').append(d.id).append(' ').append(Uri.encode(d.name == null ? "" : d.name)).append('\n');
                if (s.toString().equals(kept)) return;
                kept = s.toString(); file().getParentFile().mkdirs(); Apps.write(file(), kept.getBytes());
            }
        }
        void learn(UUID u) { synchronized (LOCK) { uuids.add(u.toString()); learned.add(u.toString()); } save(); }
        String list() { synchronized (LOCK) { ArrayList<String> l = new ArrayList<>(uuids); l.removeAll(BLOCKED); return l.isEmpty() ? "-" : String.join(",", l); } }
        Dev dev(String address) { synchronized (LOCK) { Dev d = devs.get(address); if (d == null) devs.put(address, d = new Dev(this, address)); return d; } }
        /** The device that the browser calls so. Its address is made from that name, and says as random ones do that nobody has given it out (its two highest bits are set). */
        Dev of(String id) {
            synchronized (LOCK) { for (Dev d : devs.values()) if (id.equals(d.id)) return d; }
            byte[] h;
            try { h = java.security.MessageDigest.getInstance("SHA-256").digest(id.getBytes()); } catch (java.security.NoSuchAlgorithmException e) { throw new RuntimeException(e); }
            StringBuilder s = new StringBuilder();
            for (int i = 0; i < 6; i++) s.append(i == 0 ? "" : ":").append(String.format(Locale.ROOT, "%02X", i == 0 ? h[0] & 255 | 0xc0 : h[i] & 255));
            Dev d = dev(s.toString()); d.id = id; return d;
        }
        /** The browser calls it so from now on: an app that knows a device from another day keeps its address. */
        void rename(Dev d, String id) { synchronized (LOCK) { for (Dev x : devs.values()) if (id.equals(x.id)) x.id = null; d.id = id; } }
        boolean may(String perm) { return Pm.get().perm("android.permission." + perm, pkg) == 0; }
        void need(String perm) { if (!may(perm)) throw new SecurityException("Need " + perm + " permission: Neither user " + Binder.getCallingUid() + " nor current process has android.permission." + perm + "."); }
        /** Who is near says where one is. */
        boolean sees() { return may("ACCESS_FINE_LOCATION") || about().targetSdkVersion < 29 && may("ACCESS_COARSE_LOCATION"); }
        android.content.pm.ApplicationInfo about() { return Pm.get().pkg(pkg).applicationInfo; }
        String label() { return Uri.encode(String.valueOf(about().loadLabel(android.app.ActivityThread.currentApplication().getPackageManager()))); }
    }
    private static final HashMap<String, App> apps = new HashMap<>();
    /** Whose code it is that asks. (What the framework does on our thread is about a scan or a connection, and these know it.) */
    private static App me() { String p = Pm.me(); synchronized (LOCK) { App a = apps.get(p); if (a == null) apps.put(p, a = new App(p)); return a; } }
    private static App me(String perm) { App a = me(); a.need(perm); return a; }
    /** Every package that has a device with this name in the browser: there is one connection for all */
    private static ArrayList<Dev> all(String id) { ArrayList<Dev> l = new ArrayList<>(); synchronized (LOCK) { for (App a : apps.values()) for (Dev d : a.devs.values()) if (id == null || id.equals(d.id)) l.add(d); } return l; }
    private static final class Scan { final App of; int id; IScannerCallback to; PendingIntent intent; ScanSettings how; List<ScanFilter> filters; boolean on; final HashSet<String> seen = new HashSet<>(); ArrayList<ScanResult> batch; /* for an association */ Consumer<ScanResult> found; Runnable none; Scan(App o) { of = o; } }
    private static final class Link { final App of; int id; IBluetoothGattCallback to; Dev dev; boolean direct, wants, up, sure; final HashSet<Integer> ears = new HashSet<>(); Link(App o) { of = o; } }
    /** Whose scans the page knows about */
    private static App looks;
    private static final ArrayList<Scan> scans = new ArrayList<>();
    private static final ArrayList<Link> links = new ArrayList<>();
    private static final HashMap<Integer, Consumer<String[]>> asked = new HashMap<>();
    private static final ArrayList<IBluetoothManagerCallback> ears = new ArrayList<>();
    private static final ArrayList<IBluetoothStateChangeCallback> watchers = new ArrayList<>();
    private static int last;
    private static boolean on, off, seeking;
    private static String page = "";
    private static final Handler main = new Handler(Looper.getMainLooper());
    private static Handler mouth;
    static {
        Senses.on("bluetooth", s -> state()); Senses.on("bt", Blue::scanned); Senses.on("gatt", Blue::answered);
        synchronized (LOCK) { on = has(); page = page(); }
    }
    private static String page() { String s = Senses.last("bluetooth"); return s != null && s.startsWith("yes ") ? s.substring(4) : ""; }

    // ---- those who are told ----
    private interface Say { void now() throws RemoteException; }
    /** Apps hear about Bluetooth on a thread of the system, which may wait while the main thread goes on; and whoever begins to scan holds a lock and waits until another thread answers. */
    private static void tell(Say s) {
        synchronized (LOCK) {
            if (mouth == null) { HandlerThread t = new HandlerThread("Binder:bluetooth"); t.start(); mouth = new Handler(t.getLooper()); }
            mouth.post(() -> { try { s.now(); } catch (RemoteException | RuntimeException e) { Log.e(TAG, "Uncaught remote exception!", e); } });
        }
    }
    private static void rest() { synchronized (LOCK) { if (mouth != null && scans.isEmpty() && links.isEmpty()) { mouth.getLooper().quitSafely(); mouth = null; } } }
    private static void cast(String action, Object... extras) {
        Intent i = new Intent(action);
        for (int k = 0; k < extras.length; k += 2) if (extras[k + 1] instanceof Integer) i.putExtra((String) extras[k], (Integer) extras[k + 1]); else i.putExtra((String) extras[k], (Parcelable) extras[k + 1]);
        Am.get().tell(i);
    }

    private static void state() {
        ArrayList<IBluetoothManagerCallback> l; ArrayList<IBluetoothStateChangeCallback> w; boolean now = has() && !off, was; String p = page();
        synchronized (LOCK) {
            // another page, or the same after a break: nothing of what was connected is any more ("0" is the one from before the app was opened: serve.rs)
            boolean other = !p.equals(page) && !page.isEmpty() && !page.equals("0");
            page = p; was = on; on = now;
            if (other || was && !now) drop();
            if (was == now) return;
            l = new ArrayList<>(ears); w = new ArrayList<>(watchers);
            if (!now) { seeking = false; scans.clear(); }
        }
        String e = BluetoothAdapter.EXTRA_STATE, b = BluetoothAdapter.EXTRA_PREVIOUS_STATE;
        int from = now ? BluetoothAdapter.STATE_OFF : BluetoothAdapter.STATE_ON, via = now ? BluetoothAdapter.STATE_TURNING_ON : BluetoothAdapter.STATE_TURNING_OFF, to = now ? BluetoothAdapter.STATE_ON : BluetoothAdapter.STATE_OFF;
        for (IBluetoothManagerCallback c : l) tell(() -> { if (now) c.onBluetoothServiceUp(adapter()); else c.onBluetoothServiceDown(); });
        for (IBluetoothStateChangeCallback c : w) tell(() -> c.onBluetoothStateChange(now));
        // whoever hears it finds the adapter as it is said to be
        tell(() -> { cast(BluetoothAdapter.ACTION_STATE_CHANGED, e, via, b, from); cast(BluetoothAdapter.ACTION_STATE_CHANGED, e, to, b, via); });
        rest();
    }
    /** All connections are gone, and nobody answers any more. */
    private static void drop() {
        ArrayList<Consumer<String[]>> l;
        synchronized (LOCK) { l = new ArrayList<>(asked.values()); asked.clear(); }
        for (Dev d : all(null)) gone(d);
        for (Consumer<String[]> c : l) c.accept(new String[] { "no", "NetworkError", "page" });
    }
    /** An app wants what is not there: the page says why. */
    static void none() { Log.w(TAG, "the browser that shows this device lends no Bluetooth: Chrome and Edge do, on a computer that has it"); Senses.ask("bt none " + me().label()); }
    /** Switched on, if the browser has it */
    static boolean on() { if (!has()) { none(); return false; } off = false; state(); return true; }
    /** This package is no longer there: nobody looks for its devices, and what only it was connected to is free. */
    static void left(String pkg) {
        ArrayList<Scan> s = new ArrayList<>(); ArrayList<Link> l = new ArrayList<>();
        synchronized (LOCK) { for (Scan x : scans) if (x.of.pkg.equals(pkg)) s.add(x); for (Link x : links) if (x.of.pkg.equals(pkg)) l.add(x); scans.removeAll(s); links.removeAll(l); for (Link x : l) x.wants = x.up = false; }
        for (Scan x : s) end(x);
        for (Link x : l) if (x.dev != null) leave(x.dev);
        rest();
    }
    private static BluetoothDevice device(Dev d) { return BluetoothAdapter.getDefaultAdapter().getRemoteDevice(d.address); }

    // ---- lines ----
    private static String hex(byte[] b) { if (b == null || b.length == 0) return "-"; StringBuilder s = new StringBuilder(b.length * 2); for (byte x : b) s.append(Character.forDigit(x >> 4 & 15, 16)).append(Character.forDigit(x & 15, 16)); return s.toString(); }
    private static byte[] bytes(String s) { if (s.equals("-")) return new byte[0]; byte[] b = new byte[s.length() / 2]; for (int i = 0; i < b.length; i++) b[i] = (byte) (Character.digit(s.charAt(2 * i), 16) << 4 | Character.digit(s.charAt(2 * i + 1), 16)); return b; }
    /** @param to hears "ok" or "no" and what comes behind it, on the main thread */
    private static void ask(String cmd, Consumer<String[]> to) { int n; synchronized (LOCK) { n = ++last; asked.put(n, to); } Senses.ask("gatt " + n + " " + cmd); }
    private static void answered(String line) {
        String[] w = line.split(" ");
        if (w[0].equals("gone") && w.length > 1) { for (Dev d : all(w[1])) gone(d); return; }
        if (w[0].equals("mtu") && w.length > 2) { for (Dev d : all(w[1])) d.mtu = Integer.parseInt(w[2]); return; }
        if (w[0].equals("at") && w.length > 3) {
            int h = Integer.parseInt(w[2]); byte[] b = bytes(w[3]);
            synchronized (LOCK) { for (Link l : links) if (l.up && l.ears.contains(h) && w[1].equals(l.dev.id)) { String a = l.dev.address; tell(() -> l.to.onNotify(a, h, b.clone())); } }
            return;
        }
        Consumer<String[]> c;
        synchronized (LOCK) { try { c = asked.remove(Integer.parseInt(w[0])); } catch (NumberFormatException e) { return; } }
        if (c != null && w.length > 1) c.accept(Arrays.copyOfRange(w, 1, w.length));
    }
    private static boolean ok(String[] a) { return a[0].equals("ok"); }
    /** What a phone says about it */
    private static int status(String[] a, boolean write) {
        if (ok(a)) return BluetoothGatt.GATT_SUCCESS;
        String n = a.length > 1 ? a[1] : "", why = a.length > 2 ? Uri.decode(a[2]) : "";
        Log.w(TAG, "the browser says " + n + ": " + why);
        if (n.equals("InvalidModificationError")) return BluetoothGatt.GATT_INVALID_ATTRIBUTE_LENGTH;
        if (n.equals("SecurityError") || why.contains("not permitted")) return write ? BluetoothGatt.GATT_WRITE_NOT_PERMITTED : BluetoothGatt.GATT_READ_NOT_PERMITTED;
        if (why.contains("Not paired")) return BluetoothGatt.GATT_INSUFFICIENT_AUTHENTICATION;
        return why.contains("Not supported") ? BluetoothGatt.GATT_REQUEST_NOT_SUPPORTED : ERROR;
    }

    // ---- scans ----
    /** A filter as the browser has it: what it cannot check itself is left out, and then more devices are in its list. */
    private static String filter(App of, ScanFilter f) {
        ArrayList<String> l = new ArrayList<>();
        if (f.getDeviceName() != null) l.add("n=" + Uri.encode(f.getDeviceName()));
        ParcelUuid u = f.getServiceUuid(), m = f.getServiceUuidMask();
        if (u != null && (m == null || m.getUuid().equals(new UUID(-1, -1))) && !BLOCKED.contains(u.toString())) l.add("s=" + u);
        if (f.getManufacturerData() != null) l.add("m=" + f.getManufacturerId() + ":" + hex(f.getManufacturerData()) + ":" + hex(f.getManufacturerDataMask()));
        if (l.isEmpty() && f.getDeviceAddress() != null) { Dev d; synchronized (LOCK) { d = of.devs.get(f.getDeviceAddress()); } if (d != null && d.name != null && !d.name.isEmpty()) l.add("n=" + Uri.encode(d.name)); }
        return l.isEmpty() ? "*" : String.join(";", l);
    }
    private static void look(Scan s) {
        App of = s.of;
        for (ScanFilter f : s.filters) if (f.getServiceUuid() != null) of.learn(f.getServiceUuid().getUuid());
        // as on a phone: it goes on, and finds nothing
        if (s.found == null && !of.sees() && of.pals.isEmpty()) { Log.e(TAG, "Permission denial: Need ACCESS_FINE_LOCATION permission to get scan results"); return; }
        TreeSet<String> l = new TreeSet<>(), sure = null;
        synchronized (LOCK) {
            s.on = true; looks = of;
            for (Scan x : scans) if (x.on && x.of == of) {
                if (x.filters.isEmpty()) l.add("*");
                for (ScanFilter f : x.filters) l.add(filter(of, f));
            }
            // with several filters nobody knows which of them it was
            for (String f : l) { TreeSet<String> u = new TreeSet<>(); for (String p : f.split(";")) if (p.startsWith("s=")) u.add(p.substring(2)); if (sure == null) sure = u; else sure.retainAll(u); }
        }
        Senses.ask("bt scan " + of.pkg + " " + of.label() + " " + of.list() + " " + (sure == null || sure.isEmpty() ? "-" : String.join(",", sure)) + " " + (l.contains("*") ? "*" : String.join(" ", l)));
    }
    private static void end(Scan s) {
        Scan next = null; boolean same = false;
        synchronized (LOCK) { if (!s.on) return; s.on = false; for (Scan x : scans) if (x.on) { if (x.of == looks) same = true; else next = x; } }
        if (same) return;
        if (next != null) look(next); else Senses.ask("bt off");
    }
    /** @param chosen somebody has chosen it for these filters: then it has passed those that only the browser can check */
    private static boolean fits(List<ScanFilter> l, Dev d, Collection<String> adv, boolean chosen) {
        if (l.isEmpty()) return true;
        for (ScanFilter f : l) {
            if (f.getDeviceName() != null && !f.getDeviceName().equals(d.name) || f.getDeviceAddress() != null && !f.getDeviceAddress().equals(d.address)) continue;
            if (chosen || f.getManufacturerData() == null && f.getServiceData() == null && f.getServiceSolicitationUuid() == null && (f.getServiceUuid() == null || f.getServiceUuidMask() == null && adv.contains(f.getServiceUuid().toString()))) return true;
        }
        return false;
    }
    private static void scanned(String line) {
        String[] w = line.split(" ");
        ArrayList<Scan> l = new ArrayList<>();
        synchronized (LOCK) { for (Scan s : scans) if (s.on && s.of == looks) l.add(s); }
        if (l.isEmpty()) return;
        App of = l.get(0).of;
        if (w[0].equals("stop")) { for (Scan s : l) if (s.none != null) s.none.run(); return; }
        if (!w[0].equals("found") || w.length < 5) return;
        String name = Uri.decode(w[2]); boolean chosen = w[4].equals("1"); Dev d = null;
        // an app that knows a device from another day looks for its address, and nothing else: that is what somebody has chosen it for
        TreeSet<String> want = new TreeSet<>();
        for (Scan s : l) { if (s.filters.isEmpty()) want.add(""); for (ScanFilter f : s.filters) want.add(f.getDeviceAddress() == null ? "" : f.getDeviceAddress()); }
        if (chosen && want.size() == 1 && !want.first().isEmpty()) { d = of.dev(want.first()); of.rename(d, w[1]); }
        if (d == null) d = of.of(w[1]);
        if (!name.isEmpty()) d.name = name;
        of.save();
        List<String> adv = w[3].equals("-") ? Collections.emptyList() : Arrays.asList(w[3].split(","));
        ScanResult r = new ScanResult(device(d), ScanRecord.parseFromBytes(record(d.name, adv)), UNKNOWN, SystemClock.elapsedRealtimeNanos());
        for (Scan s : l) if (fits(s.filters, d, adv, chosen)) found(s, r, d.address);
    }
    /** What is known of what it sends: its name and services. Apps are used to 62 bytes. */
    private static byte[] record(String name, List<String> adv) {
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        for (String u : adv) { byte[] b = BluetoothUuid.uuidToBytes(ParcelUuid.fromString(u)); o.write(b.length + 1); o.write(b.length == 2 ? 3 : b.length == 4 ? 5 : 7); o.write(b, 0, b.length); }
        if (name != null && !name.isEmpty()) { byte[] b = name.getBytes(java.nio.charset.StandardCharsets.UTF_8); int n = Math.min(b.length, 248); o.write(n + 1); o.write(9); o.write(b, 0, n); }
        return Arrays.copyOf(o.toByteArray(), Math.max(62, o.size()));
    }
    private static void found(Scan s, ScanResult r, String address) {
        if (s.found != null) { s.found.accept(r); return; }
        if (!s.of.sees() && !s.of.pals.contains(address)) return;
        int kind = s.how.getCallbackType(); boolean first = (kind & ScanSettings.CALLBACK_TYPE_FIRST_MATCH) != 0;
        if (kind == ScanSettings.CALLBACK_TYPE_MATCH_LOST || first && !s.seen.add(address)) return;
        if (s.how.getReportDelayMillis() > 0) { synchronized (LOCK) { if (s.batch == null) { s.batch = new ArrayList<>(); main.postDelayed(() -> flush(s), s.how.getReportDelayMillis()); } s.batch.add(r); } return; }
        if (s.intent != null) send(s, new ArrayList<>(Collections.singletonList(r)), first ? ScanSettings.CALLBACK_TYPE_FIRST_MATCH : ScanSettings.CALLBACK_TYPE_ALL_MATCHES);
        else tell(() -> { if (first) s.to.onFoundOrLost(true, r); else s.to.onScanResult(r); });
    }
    private static void send(Scan s, ArrayList<ScanResult> l, int kind) {
        try { s.intent.send(android.app.ActivityThread.currentApplication(), 0, new Intent().putParcelableArrayListExtra(BluetoothLeScanner.EXTRA_LIST_SCAN_RESULT, l).putExtra(BluetoothLeScanner.EXTRA_CALLBACK_TYPE, kind)); }
        catch (PendingIntent.CanceledException e) { synchronized (LOCK) { scans.remove(s); } end(s); rest(); }
    }
    private static void flush(Scan s) {
        ArrayList<ScanResult> l;
        synchronized (LOCK) { l = s.batch; s.batch = null; if (l == null || !scans.contains(s)) return; }
        if (s.intent != null) send(s, l, ScanSettings.CALLBACK_TYPE_ALL_MATCHES); else tell(() -> s.to.onBatchScanResults(l));
    }
    private static Scan scan(int id) { synchronized (LOCK) { for (Scan s : scans) if (s.id == id) return s; return null; } }
    private static Scan add(Scan s) { synchronized (LOCK) { s.id = ++last; scans.add(s); return s; } }

    // ---- connections ----
    private static Link link(int id) { synchronized (LOCK) { for (Link l : links) if (l.id == id) return l; return null; } }
    private static void state(Link l, int status, boolean up) { String a = l.dev.address; tell(() -> l.to.onClientConnectionState(status, l.id, up, a)); }
    private static String id(Dev d) { return d.id == null ? d.address : d.id; }
    private static void open(Dev d, boolean direct) {
        int turn;
        synchronized (LOCK) { if (d.opening || d.up) return; d.opening = true; turn = ++d.turn; }
        if (!on) { opened(d, new String[] { "no", "NetworkError", "off" }); return; }
        String n = d.name == null || d.name.isEmpty() ? "-" : Uri.encode(d.name);
        ask("open " + id(d) + " " + (direct ? 1 : 0) + " " + n + " " + d.of.pkg + " " + d.of.label() + " " + d.of.list(), a -> { if (d.turn == turn) opened(d, a); });
    }
    private static void opened(Dev d, String[] a) {
        boolean up = ok(a) && a.length > 2, again = false;
        synchronized (LOCK) {
            d.opening = false; d.up = up;
            // it may be known by another name since yesterday
            if (up) { if (!a[1].equals(d.id)) d.of.rename(d, a[1]); d.mtu = Integer.parseInt(a[2]); }
            for (Link l : links) if (l.wants && !l.up && l.dev == d) {
                if (up) { l.up = true; state(l, BluetoothGatt.GATT_SUCCESS, true); } else if (l.direct) { l.wants = false; state(l, ERROR, false); } else again = true;
            }
        }
        if (up) { d.of.save(); cast(BluetoothDevice.ACTION_ACL_CONNECTED, BluetoothDevice.EXTRA_DEVICE, device(d)); leave(d); }
        else { status(a, false); if (again) later(d); }
    }
    /** Whoever connects "by itself" waits until the device is there. */
    private static void later(Dev d) { main.postDelayed(() -> { boolean any = false; synchronized (LOCK) { for (Link l : links) any |= l.wants && !l.up && l.dev == d; } if (any && on) open(d, false); }, 5000); }
    private static void gone(Dev d) {
        boolean again = false;
        synchronized (LOCK) {
            if (!d.up) return;
            d.up = false;
            for (Link l : links) if (l.up && l.dev == d) { l.up = l.sure = false; l.ears.clear(); if (l.direct) l.wants = false; else again = true; state(l, TIMEOUT, false); }
        }
        cast(BluetoothDevice.ACTION_ACL_DISCONNECTED, BluetoothDevice.EXTRA_DEVICE, device(d));
        if (again) later(d);
    }
    /** Nobody needs it any more: then the connection ends. */
    private static void leave(Dev d) {
        boolean was, others = false;
        synchronized (LOCK) {
            for (Link l : links) if (l.wants && l.dev == d) return;
            was = d.up; if (!was && !d.opening) return;
            d.up = d.opening = false; d.turn++;
            for (Dev x : all(id(d))) others |= x.up || x.opening;
        }
        if (others) return;
        ask("close " + id(d), a -> { });
        if (was) cast(BluetoothDevice.ACTION_ACL_DISCONNECTED, BluetoothDevice.EXTRA_DEVICE, device(d));
    }
    private static List<BluetoothGattService> table(String[] a) {
        ArrayList<BluetoothGattService> l = new ArrayList<>(); BluetoothGattService s = null; BluetoothGattCharacteristic c = null;
        for (int i = 1; i < a.length; i++) {
            String[] w = a[i].substring(1).split(":"); int h = Integer.parseInt(w[0]); UUID u = UUID.fromString(w[1]);
            switch (a[i].charAt(0)) {
                case 's': l.add(s = new BluetoothGattService(u, h, BluetoothGattService.SERVICE_TYPE_PRIMARY)); break;
                case 'c': s.addCharacteristic(c = new BluetoothGattCharacteristic(u, h, Integer.parseInt(w[2]), 0)); break;
                default: c.addDescriptor(new BluetoothGattDescriptor(u, h, 0));
            }
        }
        return l;
    }
    /** BluetoothGatt.getService, called by the runtime in its place: only here one hears what an app misses. */
    static BluetoothGattService getService(BluetoothGatt g, UUID u) {
        for (BluetoothGattService s : g.getServices()) if (s.getUuid().equals(u)) return s;
        App of = me(); Dev d = of.dev(g.getDevice().getAddress()); boolean up = false;
        synchronized (LOCK) { for (Link l : links) up |= l.up && l.sure && l.dev == d; }
        if (!up || u == null) return null;
        if (BLOCKED.contains(u.toString())) { Log.w(TAG, "the browser lets no page use the service " + u + " (https://goo.gl/4NeimX)"); return null; }
        of.learn(u);
        ask("miss " + d.id + " " + u + " " + Uri.encode(d.name == null ? "" : d.name) + " " + of.label() + " " + of.list(), a -> { if (a.length > 1 && a[1].equals("1")) Log.w(TAG, "the browser has not released the service " + u + " of " + d.name + ", because nobody had named it when the device was chosen: choose it again on the page"); });
        return null;
    }

    private static Adapter adapter;
    static Adapter adapter() { synchronized (LOCK) { if (adapter == null) adapter = Sys.implement(Adapter.class); return adapter; } }
    private static Gatt gatt;
    static Gatt gatt() { synchronized (LOCK) { if (gatt == null) gatt = Sys.implement(Gatt.class); return gatt; } }

    public abstract static class Manager extends IBluetoothManager.Stub {
        public IBluetooth registerAdapter(IBluetoothManagerCallback c) { synchronized (LOCK) { ears.add(c); } return on ? adapter() : null; }
        public void unregisterAdapter(IBluetoothManagerCallback c) { synchronized (LOCK) { ears.remove(c); } }
        public void registerStateChangeCallback(IBluetoothStateChangeCallback c) { synchronized (LOCK) { if (c != null) watchers.add(c); } }
        public void unregisterStateChangeCallback(IBluetoothStateChangeCallback c) { synchronized (LOCK) { watchers.remove(c); } }
        public boolean isEnabled() { return on; }
        public int getState() { return on ? BluetoothAdapter.STATE_ON : BluetoothAdapter.STATE_OFF; }
        public boolean enable(String pkg) { me("BLUETOOTH_ADMIN"); return Blue.on(); }
        public boolean enableNoAutoConnect(String pkg) { return enable(pkg); }
        public boolean disable(String pkg, boolean stay) { me("BLUETOOTH_ADMIN"); off = true; state(); return true; }
        public IBluetoothGatt getBluetoothGatt() { return on ? gatt() : null; }
        public String getAddress() { return BluetoothAdapter.DEFAULT_MAC_ADDRESS; }
        public String getName() { me("BLUETOOTH"); return "Tinydroid"; }
        public List<String> getSystemConfigEnabledProfilesForPackage(String pkg) { return new ArrayList<>(); }
    }

    public abstract static class Adapter extends IBluetooth.Stub {
        public int getState() { return on ? BluetoothAdapter.STATE_ON : BluetoothAdapter.STATE_OFF; }
        public String getAddress() { return BluetoothAdapter.DEFAULT_MAC_ADDRESS; }
        public String getName() { return "Tinydroid"; }
        public ParcelUuid[] getUuids() { return new ParcelUuid[0]; }
        // others do not find it: there is no advertising
        public int getScanMode() { return BluetoothAdapter.SCAN_MODE_NONE; }
        public BluetoothDevice[] getBondedDevices() { me("BLUETOOTH"); return new BluetoothDevice[0]; }
        // the browser pairs when a device wants that, and tells nobody
        public int getBondState(BluetoothDevice d) { return BluetoothDevice.BOND_NONE; }
        public boolean createBond(BluetoothDevice d, int transport, OobData oob) { me("BLUETOOTH_ADMIN"); return false; }
        public String getRemoteName(BluetoothDevice d) { App of = me("BLUETOOTH"); synchronized (LOCK) { Dev x = of.devs.get(d.getAddress()); return x == null || x.name == null || x.name.isEmpty() ? null : x.name; } }
        public int getRemoteType(BluetoothDevice d) { App of = me(); synchronized (LOCK) { Dev x = of.devs.get(d.getAddress()); return x == null || x.id == null ? BluetoothDevice.DEVICE_TYPE_UNKNOWN : BluetoothDevice.DEVICE_TYPE_LE; } }
        public int getRemoteClass(BluetoothDevice d) { return BluetoothClass.Device.Major.UNCATEGORIZED; }
        public int getConnectionState(BluetoothDevice d) { App of = me(); synchronized (LOCK) { Dev x = of.devs.get(d.getAddress()); return x != null && x.up ? 1 : 0; } }
        public int getBatteryLevel(BluetoothDevice d) { return BluetoothDevice.BATTERY_LEVEL_UNKNOWN; }
        // the filters and the collecting of results are done here
        public boolean isOffloadedFilteringSupported() { return true; }
        public boolean isOffloadedScanBatchingSupported() { return true; }
        public int getLeMaximumAdvertisingDataLength() { return 31; }
        public long getSupportedProfiles() { return 0; }
        /** No socket: connecting one, and waiting for somebody, fails with an IOException. */
        public IBluetoothSocketManager getSocketManager() { return Sys.implement(IBluetoothSocketManager.Stub.class); }
        // looking for devices of the classic kind takes as long as on a phone, and nobody is there
        public boolean startDiscovery(String pkg, String feature) {
            if (!me("BLUETOOTH_ADMIN").sees()) return false;
            synchronized (LOCK) { if (seeking) return true; seeking = true; }
            main.removeCallbacks(sought); main.postDelayed(sought, 12000);
            cast(BluetoothAdapter.ACTION_DISCOVERY_STARTED);
            return true;
        }
        private static final Runnable sought = () -> { synchronized (LOCK) { if (!seeking) return; seeking = false; } cast(BluetoothAdapter.ACTION_DISCOVERY_FINISHED); };
        public boolean cancelDiscovery() { me("BLUETOOTH_ADMIN"); main.removeCallbacks(sought); sought.run(); return true; }
        public boolean isDiscovering() { me("BLUETOOTH"); return seeking; }
    }

    public abstract static class Gatt extends IBluetoothGatt.Stub {
        public List<BluetoothDevice> getDevicesMatchingConnectionStates(int[] states) {
            App of = me("BLUETOOTH"); ArrayList<BluetoothDevice> l = new ArrayList<>(); ArrayList<Dev> all; synchronized (LOCK) { all = new ArrayList<>(of.devs.values()); }
            for (Dev d : all) for (int s : states) if (s == (d.up ? BluetoothProfile.STATE_CONNECTED : BluetoothProfile.STATE_DISCONNECTED) && (d.up || d.id != null)) l.add(device(d));
            return l;
        }
        // ---- scans ----
        public void registerScanner(IScannerCallback c, WorkSource w) { Scan s = new Scan(me("BLUETOOTH_ADMIN")); s.to = c; add(s); tell(() -> c.onScannerRegistered(BluetoothGatt.GATT_SUCCESS, s.id)); }
        public void startScan(int id, ScanSettings how, List<ScanFilter> filters, List storages, String pkg, String feature) {
            Scan s = scan(id); if (s == null) return;
            s.how = how; s.filters = filters == null ? new ArrayList<>() : new ArrayList<>(filters); look(s);
        }
        public void stopScan(int id) { Scan s = scan(id); if (s != null) end(s); }
        public void unregisterScanner(int id) { Scan s = scan(id); if (s == null) return; end(s); synchronized (LOCK) { scans.remove(s); } rest(); }
        public void flushPendingBatchResults(int id) { Scan s = scan(id); if (s != null) flush(s); }
        public void startScanForIntent(PendingIntent i, ScanSettings how, List<ScanFilter> filters, String pkg, String feature) {
            Scan s = new Scan(me("BLUETOOTH_ADMIN")); stopScanForIntent(i, pkg);
            s.intent = i; s.how = how; s.filters = filters == null ? new ArrayList<>() : new ArrayList<>(filters); look(add(s));
        }
        public void stopScanForIntent(PendingIntent i, String pkg) { me("BLUETOOTH_ADMIN"); ArrayList<Scan> l = new ArrayList<>(); synchronized (LOCK) { for (Scan s : scans) if (i.equals(s.intent)) l.add(s); scans.removeAll(l); } for (Scan s : l) end(s); rest(); }
        /** As many as a phone may have */
        public int numHwTrackFiltersAvailable() { return 16; }

        // ---- connections ----
        public void registerClient(ParcelUuid app, IBluetoothGattCallback c) { Link l = new Link(me("BLUETOOTH")); l.to = c; synchronized (LOCK) { l.id = ++last; links.add(l); } tell(() -> c.onClientRegistered(BluetoothGatt.GATT_SUCCESS, l.id)); }
        public void unregisterClient(int id) { Link l = link(id); if (l == null) return; synchronized (LOCK) { links.remove(l); l.wants = l.up = false; } if (l.dev != null) leave(l.dev); rest(); }
        public void clientConnect(int id, String address, boolean direct, int transport, boolean opportunistic, int phy) {
            Link l = link(id); if (l == null) return;
            Dev d = l.of.dev(address); boolean up;
            synchronized (LOCK) { l.dev = d; l.direct = direct; l.wants = true; up = d.up; if (up && !l.up) { l.up = true; state(l, BluetoothGatt.GATT_SUCCESS, true); } }
            if (!up) open(d, direct);
        }
        public void clientDisconnect(int id, String address) {
            Link l = link(id); if (l == null || l.dev == null) return;
            synchronized (LOCK) { l.wants = false; if (l.up) { l.up = l.sure = false; l.ears.clear(); state(l, BluetoothGatt.GATT_SUCCESS, false); } }
            leave(l.dev);
        }
        /** The one who asks, if he is connected; otherwise he hears that it failed. */
        private static Link to(int id, Consumer<Link> no) { Link l = link(id); if (l == null) return null; if (l.up) return l; no.accept(l); return null; }
        private static String id(Link l) { return l.dev.id; }
        public void discoverServices(int id, String address) {
            Link l = to(id, x -> tell(() -> x.to.onSearchComplete(address, new ArrayList<>(), ERROR))); if (l == null) return;
            ask("list " + id(l), a -> {
                int s = status(a, false); List<BluetoothGattService> t = s == 0 ? table(a) : new ArrayList<>(); l.sure = s == 0;
                if (s == 0 && t.isEmpty()) Log.w(TAG, "the browser has released no service of " + address + ": it does so only for those that were named when the device was chosen");
                tell(() -> l.to.onSearchComplete(address, t, s));
            });
        }
        public void discoverServiceByUuid(int id, String address, ParcelUuid u) { Link l = link(id); if (l != null) l.of.learn(u.getUuid()); discoverServices(id, address); }
        public void refreshDevice(int id, String address) { }
        public void readCharacteristic(int id, String address, int h, int auth) {
            Link l = to(id, x -> tell(() -> x.to.onCharacteristicRead(address, ERROR, h, null))); if (l == null) return;
            ask("read " + id(l) + " " + h, a -> { int s = status(a, false); byte[] b = s == 0 ? bytes(a[1]) : null; tell(() -> l.to.onCharacteristicRead(address, s, h, b)); });
        }
        public void readUsingCharacteristicUuid(int id, String address, ParcelUuid u, int from, int until, int auth) { Link l = link(id); if (l != null) tell(() -> l.to.onCharacteristicRead(address, BluetoothGatt.GATT_REQUEST_NOT_SUPPORTED, 0, null)); }
        /** What belongs together (beginReliableWrite) and what is signed cannot be written this way. */
        private final HashSet<Integer> together = new HashSet<>();
        public void writeCharacteristic(int id, String address, int h, int kind, int auth, byte[] v) {
            Link l = to(id, x -> tell(() -> x.to.onCharacteristicWrite(address, ERROR, h))); if (l == null) return;
            if (kind == BluetoothGattCharacteristic.WRITE_TYPE_SIGNED || together.contains(id)) { tell(() -> l.to.onCharacteristicWrite(address, BluetoothGatt.GATT_REQUEST_NOT_SUPPORTED, h)); return; }
            ask("write " + id(l) + " " + h + " " + hex(v) + " " + (kind == BluetoothGattCharacteristic.WRITE_TYPE_NO_RESPONSE ? 0 : 1), a -> { int s = status(a, true); tell(() -> l.to.onCharacteristicWrite(address, s, h)); });
        }
        public void beginReliableWrite(int id, String address) { together.add(id); }
        public void endReliableWrite(int id, String address, boolean go) { together.remove(id); Link l = link(id); if (l != null) tell(() -> l.to.onExecuteWrite(address, go ? BluetoothGatt.GATT_REQUEST_NOT_SUPPORTED : BluetoothGatt.GATT_SUCCESS)); }
        public void readDescriptor(int id, String address, int h, int auth) {
            Link l = to(id, x -> tell(() -> x.to.onDescriptorRead(address, ERROR, h, null))); if (l == null) return;
            ask("read " + id(l) + " " + h, a -> { int s = status(a, false); byte[] b = s == 0 ? bytes(a[1]) : null; tell(() -> l.to.onDescriptorRead(address, s, h, b)); });
        }
        /** The one for notifications (2902) no page may write, but a page may begin and end them: it makes the one out of the other. */
        public void writeDescriptor(int id, String address, int h, int auth, byte[] v) {
            Link l = to(id, x -> tell(() -> x.to.onDescriptorWrite(address, ERROR, h))); if (l == null) return;
            ask("write " + id(l) + " " + h + " " + hex(v) + " 1", a -> { int s = status(a, true); tell(() -> l.to.onDescriptorWrite(address, s, h)); });
        }
        public void registerForNotification(int id, String address, int h, boolean yes) { Link l = link(id); if (l != null) synchronized (LOCK) { if (yes) l.ears.add(h); else l.ears.remove(h); } }
        public void readRemoteRssi(int id, String address) { Link l = link(id); if (l != null) tell(() -> l.to.onReadRemoteRssi(address, 0, BluetoothGatt.GATT_FAILURE)); }
        /** The browser has settled it with the device before. Newer ones say how much fits; otherwise it is what every device takes, because what is too long for a write without an answer gets lost and nobody hears about it. */
        public void configureMTU(int id, String address, int mtu) { Link l = to(id, x -> tell(() -> x.to.onConfigureMTU(address, 23, ERROR))); if (l == null) return; int m = Math.max(23, Math.min(mtu, l.dev.mtu)); tell(() -> l.to.onConfigureMTU(address, m, BluetoothGatt.GATT_SUCCESS)); }
        public void clientReadPhy(int id, String address) { Link l = link(id); if (l != null) tell(() -> l.to.onPhyRead(address, BluetoothDevice.PHY_LE_1M, BluetoothDevice.PHY_LE_1M, BluetoothGatt.GATT_REQUEST_NOT_SUPPORTED)); }
        public void clientSetPreferredPhy(int id, String address, int tx, int rx, int how) { Link l = link(id); if (l != null) tell(() -> l.to.onPhyUpdate(address, BluetoothDevice.PHY_LE_1M, BluetoothDevice.PHY_LE_1M, BluetoothGatt.GATT_REQUEST_NOT_SUPPORTED)); }

        // ---- what a page cannot do ----
        public void registerServer(ParcelUuid app, IBluetoothGattServerCallback c) { me("BLUETOOTH"); tell(() -> c.onServerRegistered(BluetoothGatt.GATT_FAILURE, 0)); }
        public void startAdvertisingSet(AdvertisingSetParameters p, AdvertiseData d, AdvertiseData r, PeriodicAdvertisingParameters q, AdvertiseData e, int duration, int max, IAdvertisingSetCallback c) { me("BLUETOOTH_ADMIN"); tell(() -> c.onAdvertisingSetStarted(-1, 0, AdvertiseCallback.ADVERTISE_FAILED_FEATURE_UNSUPPORTED)); }
        public void registerSync(ScanResult r, int skip, int timeout, IPeriodicAdvertisingCallback c) { tell(() -> c.onSyncEstablished(0, r.getDevice(), 0, skip, timeout, BluetoothGatt.GATT_REQUEST_NOT_SUPPORTED)); }
    }

    /** CompanionDeviceManager: an app gets one device that somebody has chosen for it. The list of the browser is that dialog; what the app opens then only hands over what was chosen. */
    public abstract static class Pals extends ICompanionDeviceManager.Stub {
        static final String CHOSEN = "tinydroid.bluetooth.CHOSEN";
        private static final HashMap<IBinder, Scan> open = new HashMap<>();
        private static void done(IFindDeviceCallback c) { Scan s; synchronized (LOCK) { s = open.remove(c.asBinder()); if (s != null) scans.remove(s); } if (s != null) end(s); }
        public void associate(AssociationRequest r, IFindDeviceCallback c, String pkg) {
            Scan s = new Scan(me()); s.filters = new ArrayList<>(); s.how = new ScanSettings.Builder().build();
            List<DeviceFilter<?>> all = r.getDeviceFilters() == null ? new ArrayList<>() : r.getDeviceFilters();
            for (DeviceFilter<?> f : all) {
                if (f instanceof BluetoothLeDeviceFilter) s.filters.add(((BluetoothLeDeviceFilter) f).getScanFilter());
                else if (f instanceof BluetoothDeviceFilter) { BluetoothDeviceFilter b = (BluetoothDeviceFilter) f; ScanFilter.Builder x = new ScanFilter.Builder().setDeviceAddress(b.getAddress()); if (b.getServiceUuids() != null && b.getServiceUuids().size() == 1) x.setServiceUuid(b.getServiceUuids().get(0)); s.filters.add(x.build()); }
            }
            Runnable none = () -> { done(c); tell(() -> c.onFailure("No device was chosen")); };
            if (!on || s.filters.isEmpty() && !all.isEmpty()) { if (!has()) none(); none.run(); return; }
            s.none = none;
            s.found = x -> {
                Parcelable give = all.isEmpty() ? x.getDevice() : null;
                for (DeviceFilter<?> f : all) {
                    java.util.regex.Pattern p = f instanceof BluetoothLeDeviceFilter ? ((BluetoothLeDeviceFilter) f).getNamePattern() : f instanceof BluetoothDeviceFilter ? ((BluetoothDeviceFilter) f).getNamePattern() : null; String n = x.getDevice().getName();
                    if (give == null && (f instanceof BluetoothLeDeviceFilter || f instanceof BluetoothDeviceFilter) && (p == null || n != null && p.matcher(n).matches())) give = f instanceof BluetoothLeDeviceFilter ? x : x.getDevice();
                }
                if (give == null) { Log.w(TAG, x.getDevice().getName() + " is not what the app looks for"); return; }
                done(c); synchronized (LOCK) { s.of.pals.add(x.getDevice().getAddress()); } s.of.save();
                Intent i = new Intent(CHOSEN).setComponent(new ComponentName("android", "tinydroid.Ask")).putExtra(CompanionDeviceManager.EXTRA_DEVICE, give);
                PendingIntent to = PendingIntent.getActivity(android.app.ActivityThread.currentApplication(), ++last, i, PendingIntent.FLAG_ONE_SHOT);
                tell(() -> c.onSuccess(to));
            };
            synchronized (LOCK) { open.put(c.asBinder(), s); }
            look(add(s));
        }
        public void stopScan(AssociationRequest r, IFindDeviceCallback c, String pkg) { done(c); rest(); }
        public List<String> getAssociations(String pkg, int user) { App of = me(); synchronized (LOCK) { return new ArrayList<>(of.pals); } }
        public void disassociate(String address, String pkg) { App of = me(); synchronized (LOCK) { if (!of.pals.remove(address)) return; } of.save(); }
        // there is no page for that: the app hears that it may not
        public PendingIntent requestNotificationAccess(ComponentName c) { return PendingIntent.getActivity(android.app.ActivityThread.currentApplication(), 0, new Intent().setComponent(new ComponentName("android", "tinydroid.Ask")), 0); }
    }
}
