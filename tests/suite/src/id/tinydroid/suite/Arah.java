package id.tinydroid.suite;

import android.Manifest.permission;
import android.app.PendingIntent;
import android.content.*;
import android.content.pm.PackageManager;
import android.hardware.*;
import android.location.*;
import android.os.*;
import java.util.*;
import java.util.concurrent.*;

/** How the device is held and moved, and where it is. The tests have somebody who holds it upright, turns to the left with it (90 degrees each second), and shakes it after a second; and a place that moves to the east by 11 metres twice a second (host/src/senses.rs). */
class Arah {
    static void eq(Object a, Object b) { Suite.eq(a, b); }
    static void near(double a, double b, double by) { if (!(Math.abs(a - b) <= by)) throw new AssertionError(a + " is not about " + b); }
    static native int sensors();
    /** What a sensor says, on a thread of its own */
    static class Ear implements SensorEventListener2 {
        final LinkedBlockingQueue<float[]> v = new LinkedBlockingQueue<>(); final List<Long> at = Collections.synchronizedList(new ArrayList<>()); final CountDownLatch flushed = new CountDownLatch(1); volatile int sure = -1;
        public void onSensorChanged(SensorEvent e) { at.add(e.timestamp); v.add(e.values.clone()); }
        public void onAccuracyChanged(Sensor s, int a) { sure = a; }
        public void onFlushCompleted(Sensor s) { flushed.countDown(); }
        float[] next() throws Exception { float[] f = v.poll(5, TimeUnit.SECONDS); if (f == null) throw new AssertionError("no event"); return f; }
    }
    static class Where implements LocationListener {
        final LinkedBlockingQueue<Location> l = new LinkedBlockingQueue<>(); final LinkedBlockingQueue<String> on = new LinkedBlockingQueue<>();
        public void onLocationChanged(Location x) { l.add(x); }
        public void onProviderEnabled(String p) { on.add(p + " on"); }
        public void onProviderDisabled(String p) { on.add(p + " off"); }
        public void onStatusChanged(String p, int s, Bundle b) { }
        Location next() throws Exception { Location x = l.poll(5, TimeUnit.SECONDS); if (x == null) throw new AssertionError("no location"); return x; }
    }
    static void all(Suite s) {
        SensorManager m = s.getSystemService(SensorManager.class);
        LocationManager w = s.getSystemService(LocationManager.class);
        HandlerThread t = new HandlerThread("arah"); t.start(); Handler h = new Handler(t.getLooper());
        PackageManager pm = s.getPackageManager();
        s.sense("which sensors there are", () -> {
            for (int k : new int[] { 1, 2, 3, 4, 9, 10, 11, 14, 15, 16, 20, 35 }) { Sensor a = m.getDefaultSensor(k); eq(a.getType(), k); eq(a.getReportingMode(), Sensor.REPORTING_MODE_CONTINUOUS); eq(a.getMinDelay(), 5000); eq(a.isWakeUpSensor(), false); eq(a.getStringType().startsWith("android.sensor."), true); eq(a.getMaximumRange() > 0 && a.getResolution() > 0, true); }
            Sensor g = m.getDefaultSensor(Sensor.TYPE_SIGNIFICANT_MOTION); eq(g.getReportingMode(), Sensor.REPORTING_MODE_ONE_SHOT); eq(g.isWakeUpSensor(), true);
            // there is no light to measure, and nothing that comes near
            for (int k : new int[] { Sensor.TYPE_LIGHT, Sensor.TYPE_PROXIMITY, Sensor.TYPE_PRESSURE, Sensor.TYPE_STEP_COUNTER }) eq(m.getDefaultSensor(k), null);
            eq(m.getSensorList(Sensor.TYPE_ALL).size(), 13); eq(m.getDefaultSensor(1).getStringType(), Sensor.STRING_TYPE_ACCELEROMETER);
            eq(pm.hasSystemFeature(PackageManager.FEATURE_SENSOR_ACCELEROMETER) && pm.hasSystemFeature(PackageManager.FEATURE_SENSOR_GYROSCOPE) && pm.hasSystemFeature(PackageManager.FEATURE_SENSOR_COMPASS), true); eq(pm.hasSystemFeature(PackageManager.FEATURE_SENSOR_LIGHT), false);
        });
        s.sense("how the device is held", () -> {
            Ear a = new Ear(), g = new Ear(), r = new Ear(), n = new Ear();
            try {
                eq(m.registerListener(a, m.getDefaultSensor(Sensor.TYPE_ACCELEROMETER), 20000, h), true); eq(m.registerListener(g, m.getDefaultSensor(Sensor.TYPE_GYROSCOPE), 10000, h), true); eq(m.registerListener(r, m.getDefaultSensor(Sensor.TYPE_ROTATION_VECTOR), SensorManager.SENSOR_DELAY_GAME, h), true); m.registerListener(n, m.getDefaultSensor(Sensor.TYPE_MAGNETIC_FIELD), 50000, h);
                float[] v = null; for (int i = 0; i < 12; i++) { v = a.next(); near(v[0], 0, .05); near(v[1], 9.80665, .05); near(v[2], 0, .05); }
                eq(a.sure, SensorManager.SENSOR_STATUS_ACCURACY_HIGH);
                for (int i = 1; i < 12; i++) { long d = a.at.get(i) - a.at.get(i - 1); eq(d % 20_000_000, 0L); eq(d > 0, true); } near(a.at.get(11), SystemClock.elapsedRealtimeNanos(), 1e9);
                // it stands and turns: the axis that points up is the one it turns about
                float[] q = g.next(); for (int i = 0; i < 20; i++) q = g.next(); near(q[0], 0, .05); eq(q[1] >= 0 && q[1] < 20, true); near(q[2], 0, .05);
                float[] e = n.next(); near(Math.sqrt(e[0] * e[0] + e[1] * e[1] + e[2] * e[2]), 48.4, .5); near(e[1], -42, .5);
                // both together know where up is
                float[] R = new float[9]; eq(SensorManager.getRotationMatrix(R, null, v, e), true); near(R[7], 1, .02);
                r.next(); List<Double> turn = new ArrayList<>(); for (int i = 0; i < 50; i++) { float[] x = r.next(); eq(x.length, 5); SensorManager.getRotationMatrixFromVector(R, x); near(R[7], 1, .01); turn.add(Math.atan2(R[3], R[0])); }
                // a quarter of a circle in a second. (A busy computer hears late of it and catches up, so only the whole way says something.)
                double way = 0; for (int i = 1; i < 50; i++) { double d = turn.get(i) - turn.get(i - 1); if (d < -Math.PI) d += 2 * Math.PI; eq(d > -.001 && d < .5, true); way += d; } near(way / (r.at.get(50) - r.at.get(1)) * 1e9, Math.PI / 2, .5);
                eq(m.flush(a), true); eq(a.flushed.await(2, TimeUnit.SECONDS), true);
            } finally { for (Ear x : new Ear[] { a, g, r, n }) m.unregisterListener(x); }
            Thread.sleep(40); int k = a.at.size(); Thread.sleep(100); eq(a.at.size(), k); eq(m.flush(a), false);
        });
        s.sense("which way is up", () -> {
            LinkedBlockingQueue<Integer> got = new LinkedBlockingQueue<>(); android.view.OrientationEventListener[] o = { null };
            Jari.ui(s, () -> { o[0] = new android.view.OrientationEventListener(s, SensorManager.SENSOR_DELAY_UI) { @Override public void onOrientationChanged(int d) { got.add(d); } }; eq(o[0].canDetectOrientation(), true); o[0].enable(); });
            try { eq(got.poll(5, TimeUnit.SECONDS), 0); } finally { Jari.ui(s, () -> o[0].disable()); }
        });
        s.sense("somebody shakes the device", () -> {
            Ear a = new Ear(); LinkedBlockingQueue<Float> once = new LinkedBlockingQueue<>(); Sensor g = m.getDefaultSensor(Sensor.TYPE_SIGNIFICANT_MOTION);
            TriggerEventListener l = new TriggerEventListener() { @Override public void onTrigger(TriggerEvent e) { once.add(e.values[0]); } };
            eq(m.requestTriggerSensor(l, g), true); eq(m.registerListener(a, g, 20000, h), false);
            try {
                m.registerListener(a, m.getDefaultSensor(Sensor.TYPE_LINEAR_ACCELERATION), 20000, h);
                long end = SystemClock.uptimeMillis() + 5000; int hard = 0; while (hard < 20 && SystemClock.uptimeMillis() < end) { float[] v = a.next(); if (Math.abs(v[0]) > 12) hard++; } eq(hard, 20);
                m.unregisterListener(a);
                // three seconds of that are more than somebody who puts it down does
                eq(once.poll(8, TimeUnit.SECONDS), 1f); eq(m.cancelTriggerSensor(l, g), false);
            } finally { m.unregisterListener(a); }
        });
        if (Arah.class.getClassLoader().getResource("lib/arm64-v8a/libarah.so") != null) {
            System.loadLibrary("arah");
            s.sense("sensors for native code", () -> { int[] r = { 1 }; for (int k = 0; k < 2; k++) { Thread x = new Thread(() -> r[0] = sensors()); x.start(); x.join(); eq(r[0], 0); } });
        }
        s.sense("a device that vibrates", () -> {
            Vibrator v = s.getSystemService(Vibrator.class); eq(v.hasVibrator(), true); v.vibrate(VibrationEffect.createWaveform(new long[] { 0, 20, 10, 20 }, new int[] { 0, 255, 0, 80 }, -1)); v.vibrate(VibrationEffect.createPredefined(VibrationEffect.EFFECT_CLICK)); v.cancel();
        });

        Where a = new Where();
        s.test("a place that nobody has allowed", () -> {
            eq(w.getAllProviders(), Arrays.asList("passive", "network", "gps")); eq(w.isLocationEnabled(), true); eq(w.isProviderEnabled("gps") && w.isProviderEnabled("network"), true); eq(w.getProviders(true).size(), 0); eq(w.getBestProvider(new Criteria(), true), null); eq(Geocoder.isPresent(), false);
            eq(android.provider.Settings.Secure.getInt(s.getContentResolver(), "location_mode"), 3); eq(pm.hasSystemFeature(PackageManager.FEATURE_LOCATION_GPS), true);
            Kebal.fails(SecurityException.class, () -> w.getLastKnownLocation("gps")); Kebal.fails(SecurityException.class, () -> w.requestLocationUpdates("gps", 0, 0, a, s.getMainLooper())); // (the manager keeps a listener even so, and would not ask for the next one)
            GnssStatus.Callback c = new GnssStatus.Callback() { }; Kebal.fails(SecurityException.class, () -> w.registerGnssStatusCallback(c, h)); w.unregisterGnssStatusCallback(c);
            eq(Buku.ask(s, Buku.want(s, permission.ACCESS_FINE_LOCATION, permission.ACCESS_COARSE_LOCATION), "Allow"), "7[0, 0]"); eq(w.getProviders(true).size(), 3); eq(w.getBestProvider(new Criteria(), true), "gps");
        });
        s.sense("where the device is", () -> {
            Where far = new Where(), others = new Where(), one = new Where(); LinkedBlockingQueue<String> sky = new LinkedBlockingQueue<>();
            GnssStatus.Callback c = new GnssStatus.Callback() { @Override public void onStarted() { sky.add("on"); } @Override public void onStopped() { sky.add("off"); } @Override public void onFirstFix(int ms) { sky.add("fix"); } @Override public void onSatelliteStatusChanged(GnssStatus g) { sky.add("" + g.getSatelliteCount()); } };
            eq(w.registerGnssStatusCallback(c, h), true); eq(w.getLastKnownLocation("network"), null);
            LinkedBlockingQueue<Intent> sent = new LinkedBlockingQueue<>(); BroadcastReceiver r = new BroadcastReceiver() { @Override public void onReceive(Context x, Intent i) { sent.add(i); } }; s.registerReceiver(r, new IntentFilter("arah.uji"));
            PendingIntent p = PendingIntent.getBroadcast(s, 5, new Intent("arah.uji").setPackage(s.getPackageName()), 0), near = PendingIntent.getBroadcast(s, 6, new Intent("arah.uji").setPackage(s.getPackageName()).putExtra("dekat", 1), 0);
            try {
                w.requestLocationUpdates("passive", 0, 0, others, t.getLooper()); w.requestLocationUpdates("gps", 0, 0, a, t.getLooper()); w.requestLocationUpdates("gps", 0, 30, far, t.getLooper()); w.requestSingleUpdate("network", one, t.getLooper()); w.requestLocationUpdates("network", 0, 0, p);
                w.addProximityAlert(-6.2, 106.8, 25, -1, near);
                Location l = a.next(); eq(l.getProvider(), "gps"); near(l.getLatitude(), -6.2, 1e-6); near(l.getLongitude(), 106.8, .002); eq(l.getAccuracy(), 5f); eq(l.getAltitude(), 10.0); eq(l.getSpeed(), 22f); eq(l.getBearing(), 90f); eq(l.isFromMockProvider(), false); near(l.getTime(), System.currentTimeMillis(), 3000); near(l.getElapsedRealtimeNanos(), SystemClock.elapsedRealtimeNanos(), 3e9);
                Location n = a.next(); eq(n.getLongitude() >= l.getLongitude() && n.getTime() > l.getTime(), true); eq(others.next() != null, true); eq(one.next().getProvider(), "network");
                Location x = far.next(), y = far.next(); eq(x.distanceTo(y) > 30, true); eq(one.l.size(), 0);
                eq(w.getLastKnownLocation("gps").getLongitude() >= l.getLongitude(), true);
                LinkedBlockingQueue<Location> now = new LinkedBlockingQueue<>(); w.getCurrentLocation("network", null, s.getMainExecutor(), now::add); near(now.poll(5, TimeUnit.SECONDS).getLatitude(), -6.2, 1e-6);
                eq(sky.poll(1, TimeUnit.SECONDS), "on"); eq(sky.poll(1, TimeUnit.SECONDS), "fix"); eq(sky.poll(1, TimeUnit.SECONDS), "0");
                // into the circle and out of it, and the places for the other one in between
                String way = ""; boolean place = false; long end = SystemClock.uptimeMillis() + 8000;
                while ((way.length() < 2 || !place) && SystemClock.uptimeMillis() < end) { Intent i = sent.poll(1, TimeUnit.SECONDS); if (i == null) continue; if (i.hasExtra("dekat")) way += i.getBooleanExtra(LocationManager.KEY_PROXIMITY_ENTERING, false) ? "i" : "o"; else place |= ((Location) i.getParcelableExtra(LocationManager.KEY_LOCATION_CHANGED)).getProvider().equals("network"); }
                eq(way + place, "iotrue");
            } finally { for (Where x : new Where[] { a, far, others, one }) w.removeUpdates(x); w.removeUpdates(p); w.removeProximityAlert(near); s.unregisterReceiver(r); }
            Thread.sleep(100); a.l.clear(); Thread.sleep(700); eq(a.l.size(), 0); while (!sky.isEmpty()) if (sky.poll().equals("off")) { w.unregisterGnssStatusCallback(c); return; } throw new AssertionError("still on");
        });
        s.sense("a place that is only about right", () -> {
            java.lang.reflect.Field f = Class.forName("tinydroid.Pm").getDeclaredField("granted"); f.setAccessible(true); Set<String> g = (Set<String>) f.get(null); g.remove(permission.ACCESS_FINE_LOCATION);
            Where x = new Where();
            try {
                w.requestLocationUpdates("network", 0, 0, x, t.getLooper()); Location l = x.next(), exact = new Location("x"); exact.setLatitude(-6.2); exact.setLongitude(106.8);
                eq(l.getAccuracy(), 2000f); eq(l.hasSpeed() || l.hasAltitude() || l.hasBearing(), false); eq(l.distanceTo(exact) < 6000, true); eq(l.getLatitude() == -6.2, false); eq(w.getLastKnownLocation("network").getAccuracy(), 2000f);
                Thread.sleep(1200); eq(x.l.size(), 0);
            } finally { w.removeUpdates(x); g.add(permission.ACCESS_FINE_LOCATION); }
        });
        s.test("places that an app makes up for its tests", () -> {
            Where x = new Where(); LinkedBlockingQueue<String> news = new LinkedBlockingQueue<>(); BroadcastReceiver r = new BroadcastReceiver() { @Override public void onReceive(Context c, Intent i) { news.add(i.getStringExtra(LocationManager.EXTRA_PROVIDER_NAME) + i.getBooleanExtra(LocationManager.EXTRA_PROVIDER_ENABLED, false)); } }; s.registerReceiver(r, new IntentFilter(LocationManager.PROVIDERS_CHANGED_ACTION));
            Location l = new Location("gps"); l.setLatitude(52.5); l.setLongitude(13.4); l.setAccuracy(3); l.setTime(1234567); l.setElapsedRealtimeNanos(SystemClock.elapsedRealtimeNanos());
            Kebal.fails(IllegalArgumentException.class, () -> w.setTestProviderLocation("gps", l)); Kebal.fails(IllegalArgumentException.class, () -> w.requestLocationUpdates("tidak ada", 0, 0, x, t.getLooper()));
            try {
                w.addTestProvider("gps", false, false, false, false, true, true, true, Criteria.POWER_LOW, Criteria.ACCURACY_FINE); eq(w.isProviderEnabled("gps"), false); eq(news.poll(3, TimeUnit.SECONDS), "gpsfalse");
                w.requestLocationUpdates("gps", 0, 0, x, t.getLooper()); eq(x.on.poll(3, TimeUnit.SECONDS), "gps off"); w.setTestProviderEnabled("gps", true); eq(x.on.poll(3, TimeUnit.SECONDS), "gps on");
                w.setTestProviderLocation("gps", l); Location y = x.next(); near(y.getLatitude(), 52.5, 0); eq(y.isFromMockProvider(), true); eq(y.getTime(), 1234567L); near(w.getLastKnownLocation("gps").getLongitude(), 13.4, 0);
                Kebal.fails(IllegalArgumentException.class, () -> w.setTestProviderLocation("gps", new Location("gps")));
                w.addTestProvider("khayalan", false, false, false, false, false, false, false, Criteria.POWER_LOW, Criteria.ACCURACY_COARSE); eq(w.getAllProviders().contains("khayalan"), true); w.removeTestProvider("khayalan"); eq(w.getAllProviders().size(), 3);
            } finally { w.removeUpdates(x); w.removeTestProvider("gps"); s.unregisterReceiver(r); }
            eq(w.isProviderEnabled("gps"), true); eq(w.getLastKnownLocation("gps"), null);
            // (the next ones want to be asked as well)
            java.lang.reflect.Field f = Class.forName("tinydroid.Pm").getDeclaredField("granted"); f.setAccessible(true); ((Set<String>) f.get(null)).removeAll(Arrays.asList(permission.ACCESS_FINE_LOCATION, permission.ACCESS_COARSE_LOCATION));
        });
        t.quit();
    }
}
