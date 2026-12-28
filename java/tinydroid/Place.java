// The rules follow Android (Apache-2.0), see NOTICE
package tinydroid;

import android.app.AppOpsManager;
import android.app.PendingIntent;
import android.content.Intent;
import android.content.pm.ApplicationInfo;
import android.location.*;
import android.os.*;
import android.util.ArrayMap;
import com.android.internal.location.ProviderProperties;
import java.util.*;

/**
 * Where the device is: LocationManager without satellites. It is where the computer is (Senses, "place"), or where somebody has put it in the settings, or where an app that is being developed says
 * (test providers). The last two are marked as made up, as on a phone.
 * Whoever holds the lock (`all`) calls nobody.
 */
public abstract class Place extends ILocationManager.Stub {
    static Place get() { return (Place) Services.get("location"); }
    private static final String GPS = LocationManager.GPS_PROVIDER, NET = LocationManager.NETWORK_PROVIDER, FUSED = LocationManager.FUSED_PROVIDER, PASSIVE = LocationManager.PASSIVE_PROVIDER;
    /** An app that may not know it exactly hears of it as rarely as this. */
    private static final long SELDOM = 600_000;

    /** Is there anything that knows a place? If not nobody is asked whether an app may know it (Ask), and there are no providers. */
    static boolean able() { return Senses.there() || fixed() != null || Pm.get().app != null && Ops.get().mode(AppOpsManager.OP_MOCK_LOCATION, Pm.get().app.packageName) == AppOpsManager.MODE_ALLOWED; }
    /** For Ops: a phone has a list for this among the options for developers. Here an app that is being developed and says in its manifest that it wants to is one of those. */
    static boolean tries(ApplicationInfo i, List<String> perms) { return (i.flags & ApplicationInfo.FLAG_DEBUGGABLE) != 0 && perms.contains("android.permission.ACCESS_MOCK_LOCATION"); }
    /** What somebody has written in the settings, null: nothing, or no place */
    private static Location fixed() { double[] v = Setelan.point(Setelan.where()); if (v == null) return null; Location l = new Location(GPS); l.setLatitude(v[0]); l.setLongitude(v[1]); l.setAccuracy(5); l.setIsFromMockProvider(true); return l; }

    // ---- who says where it is ----
    private final class Provider {
        final String name; final ProviderProperties real; /* of a test provider */ ProviderProperties mock; boolean on; Location last, coarse;
        Provider(String n, ProviderProperties r) { name = n; real = r; }
        ProviderProperties is() { return mock != null ? mock : real; }
        boolean enabled() { return mock != null ? on : able; }
    }
    private final boolean able = able();
    private final ArrayList<Provider> all = new ArrayList<>();
    {
        if (able) {
            all.add(new Provider(PASSIVE, new ProviderProperties(false, false, false, false, false, false, false, Criteria.POWER_LOW, Criteria.ACCURACY_COARSE)));
            all.add(new Provider(NET, new ProviderProperties(true, false, true, false, false, false, false, Criteria.POWER_LOW, Criteria.ACCURACY_COARSE)));
            all.add(new Provider(FUSED, new ProviderProperties(true, false, false, false, true, true, true, Criteria.POWER_LOW, Criteria.ACCURACY_FINE)));
            all.add(new Provider(GPS, new ProviderProperties(false, true, false, false, true, true, true, Criteria.POWER_HIGH, Criteria.ACCURACY_FINE)));
        }
    }
    private Provider of(String n) { for (Provider p : all) if (p.name.equals(n)) return p; return null; }
    private Provider need(String n) { Provider p = of(n); if (p == null) throw new IllegalArgumentException("provider doesn't exist: " + n); return p; }

    // ---- who wants to know ----
    private static final class Want { final LocationRequest r; final long until; Location last; Want(LocationRequest q) { r = q; until = q.getExpirationRealtimeMs(SystemClock.elapsedRealtime()); } }
    private static final class Ear {
        final String pkg = Pm.me(); final ILocationListener l; final PendingIntent p; final boolean fine; /* by provider */ final ArrayMap<String, Want> wants = new ArrayMap<>();
        Ear(ILocationListener a, PendingIntent b, boolean f) { l = a; p = b; fine = f; }
        void at(Location x) { x = new Location(x); if (l != null) try { l.onLocationChanged(x); } catch (RemoteException e) { } else send(p, new Intent().putExtra(LocationManager.KEY_LOCATION_CHANGED, x)); }
        void enabled(String n, boolean on) { if (l != null) try { if (on) l.onProviderEnabled(n); else l.onProviderDisabled(n); } catch (RemoteException e) { } else send(p, new Intent().putExtra(LocationManager.KEY_PROVIDER_ENABLED, on)); }
    }
    private static void send(PendingIntent p, Intent i) { try { p.send(android.app.ActivityThread.currentApplication(), 0, i); } catch (PendingIntent.CanceledException e) { try { get().removeUpdates(null, p); } catch (RemoteException x) { } } }
    /** By the binder of a listener, or by the PendingIntent */
    private final ArrayMap<Object, Ear> ears = new ArrayMap<>();
    /** A circle that somebody goes into or leaves */
    private static final class Fence { final String pkg = Pm.me(); final Geofence g; final PendingIntent p; final long until; boolean in; Fence(Geofence a, PendingIntent b, long u) { g = a; p = b; until = u; } }
    private final ArrayList<Fence> fences = new ArrayList<>();
    private final ArrayList<IGnssStatusListener> sats = new ArrayList<>(); private final ArrayList<String> whose = new ArrayList<>();
    /** A guest is no longer there (Guest.end). */
    void gone(String pkg) { synchronized (all) { for (int i = ears.size() - 1; i >= 0; i--) if (ears.valueAt(i).pkg.equals(pkg)) ears.removeAt(i); fences.removeIf(f -> f.pkg.equals(pkg)); for (int i = sats.size() - 1; i >= 0; i--) if (whose.get(i).equals(pkg)) { sats.remove(i); whose.remove(i); } } apply(); }

    private static boolean may(String p) { return Pm.get().perm("android.permission." + p, Pm.me()) == 0; }
    /** Exactly, or about? Neither is a mistake. */
    private static boolean fine() { if (may("ACCESS_FINE_LOCATION")) return true; if (may("ACCESS_COARSE_LOCATION")) return false; throw new SecurityException("uid " + Binder.getCallingUid() + " does not have android.permission.ACCESS_COARSE_LOCATION or android.permission.ACCESS_FINE_LOCATION."); }

    // ---- the computer ----
    private Handler h;
    /** The last word about the place, null: none yet; when somebody began to ask, 0: nobody does; as exactly as it can? Is GPS among it? */
    private Location known; private long since; private boolean high, gps, met;
    private long every;
    private final Runnable beat = () -> emit(false);
    private void said(String s) {
        String[] w = s.split(" ");
        if (!w[0].equals("at") || w.length < 8) { android.util.Log.i("tinydroid", "the computer does not say where it is: " + s); return; }
        Location l = new Location(GPS);
        try {
            l.setLatitude(Double.parseDouble(w[1])); l.setLongitude(Double.parseDouble(w[2])); l.setAccuracy(Float.parseFloat(w[3]));
            if (!w[4].equals("-")) l.setAltitude(Double.parseDouble(w[4]));
            if (!w[5].equals("-")) l.setSpeed(Float.parseFloat(w[5]));
            if (!w[6].equals("-")) l.setBearing(Float.parseFloat(w[6]));
            l.setTime(Long.parseLong(w[7]));
        } catch (NumberFormatException e) { return; }
        synchronized (all) { if (since == 0) return; known = l; }
        emit(true);
    }
    /** After every change of who wants what: the computer is asked as long as anybody does. */
    private void apply() {
        boolean on = false, exact = false, sat = false; long n = Long.MAX_VALUE; ArrayList<Runnable> say = new ArrayList<>();
        synchronized (all) {
            for (Ear e : ears.values()) for (Map.Entry<String, Want> w : e.wants.entrySet()) {
                Provider p = of(w.getKey());
                if (p == null || p.name.equals(PASSIVE) || p.mock != null || !p.enabled()) continue;
                int q = w.getValue().r.getQuality();
                on = true; sat |= p.name.equals(GPS); exact |= p.name.equals(GPS) || q == LocationRequest.ACCURACY_FINE || q == LocationRequest.POWER_HIGH;
                n = Math.min(n, w.getValue().r.getInterval());
            }
            if (!fences.isEmpty() && able) { on = exact = true; n = Math.min(n, 10_000); }
            if (h == null) { if (!on) return; h = new Handler(Looper.getMainLooper()); Senses.on("place", this::said); }
            every = Math.max(1000, n);
            boolean asks = on && (since == 0 || exact != high), ends = !on && since != 0;
            if (on && since == 0) { since = SystemClock.elapsedRealtime(); known = fixed(); }
            if (ends) { since = 0; known = null; }
            high = exact;
            if (fixed() == null) { if (asks) Senses.ask("place on " + (exact ? 1 : 0)); if (ends) Senses.ask("place off"); }
            if (sat != gps) { gps = sat; met = false; for (IGnssStatusListener l : sats) say.add(() -> { try { if (gps) l.onGnssStarted(); else l.onGnssStopped(); } catch (RemoteException e) { } }); }
            h.removeCallbacks(beat);
            if (known != null) h.post(beat);
        }
        for (Runnable r : say) r.run();
    }
    /** The computer speaks when something has changed, a phone says again and again that it is still there. */
    private void emit(boolean fresh) {
        ArrayList<Location> out = new ArrayList<>(); ArrayList<IGnssStatusListener> to; boolean first;
        synchronized (all) {
            if (known == null || h == null) return;
            long now = System.currentTimeMillis(), old = fresh ? Math.max(0, Math.min(now - known.getTime(), 60_000)) : 0;
            for (Provider p : all) {
                if (p.name.equals(PASSIVE) || p.mock != null) continue;
                boolean any = p.name.equals(FUSED) && !fences.isEmpty();
                for (Ear e : ears.values()) any |= e.wants.containsKey(p.name);
                if (!any) continue;
                Location l = new Location(known); l.setProvider(p.name); l.setTime(now - old); l.setElapsedRealtimeNanos(SystemClock.elapsedRealtimeNanos() - old * 1_000_000);
                out.add(l);
            }
            to = gps ? new ArrayList<>(sats) : new ArrayList<>(); first = !met; met |= gps;
            h.removeCallbacks(beat); h.postDelayed(beat, every);
        }
        // nobody here sees a satellite
        for (IGnssStatusListener l : to) try { if (first) l.onFirstFix((int) (SystemClock.elapsedRealtime() - since)); l.onSvStatusChanged(0, new int[0], new float[0], new float[0], new float[0], new float[0], new float[0]); } catch (RemoteException e) { }
        for (Location l : out) report(l.getProvider(), l);
    }

    // ---- what they hear ----
    /** Somewhere within two kilometres, and the same place for the same neighbourhood: whoever hears it often knows no more than whoever hears it once. */
    private static final double ABOUT = 2000, DEGREE = 111_000;
    private final double east = new Random().nextGaussian() * ABOUT / 4, north = new Random().nextGaussian() * ABOUT / 4;
    private Location about(Location f) {
        Location l = new Location(f);
        l.removeBearing(); l.removeSpeed(); l.removeAltitude(); l.setExtras(null);
        double y = Math.max(-89.99, Math.min(89.99, l.getLatitude() + north / DEGREE)), g = ABOUT / DEGREE;
        y = Math.max(-89.99, Math.min(89.99, Math.round(y / g) * g));
        double k = g / Math.cos(Math.toRadians(y)), x = Math.round((l.getLongitude() + east / DEGREE / Math.cos(Math.toRadians(y))) / k) * k;
        l.setLatitude(y); l.setLongitude(x >= 180 ? x - 360 : x < -180 ? x + 360 : x); l.setAccuracy(Math.max((float) ABOUT, l.getAccuracy()));
        return l;
    }
    private void report(String name, Location fine) {
        ArrayList<Runnable> say = new ArrayList<>(); boolean gone = false;
        long now = SystemClock.elapsedRealtime();
        synchronized (all) {
            Location about = about(fine);
            for (String n : name.equals(PASSIVE) ? new String[] { name } : new String[] { PASSIVE, name }) {
                Provider p = of(n);
                if (p == null || !p.enabled()) continue;
                p.last = fine;
                if (p.coarse == null || fine.getElapsedRealtimeNanos() - p.coarse.getElapsedRealtimeNanos() > SELDOM * 1_000_000) p.coarse = about;
                for (int i = ears.size() - 1; i >= 0; i--) {
                    Ear e = ears.valueAt(i); Want w = e.wants.get(n);
                    if (w == null) continue;
                    Location l = e.fine ? fine : about;
                    if (w.until >= now && w.r.getNumUpdates() > 0 && (w.last == null || (l.getElapsedRealtimeNanos() - w.last.getElapsedRealtimeNanos()) / 1_000_000 >= w.r.getFastestInterval() - 100 && (w.r.getSmallestDisplacement() <= 0 || l.distanceTo(w.last) > w.r.getSmallestDisplacement()))) {
                        w.last = l; w.r.decrementNumUpdates();
                        say.add(() -> { if (Ops.get().noteOperation(e.fine ? AppOpsManager.OP_FINE_LOCATION : AppOpsManager.OP_COARSE_LOCATION, Pm.uid(e.pkg), e.pkg, null, false, null, false) == 0) e.at(l); });
                    }
                    if (w.until >= now && w.r.getNumUpdates() > 0) continue;
                    e.wants.remove(n); gone = true;
                    if (e.wants.isEmpty()) ears.removeAt(i);
                    if (e.l != null) say.add(() -> { try { e.l.onRemoved(); } catch (RemoteException x) { } });
                }
            }
            if (!name.equals(PASSIVE)) for (int i = fences.size() - 1; i >= 0; i--) {
                Fence f = fences.get(i);
                if (f.until < now) { fences.remove(i); gone = true; continue; }
                Location c = new Location(name); c.setLatitude(f.g.getLatitude()); c.setLongitude(f.g.getLongitude());
                boolean in = c.distanceTo(fine) <= Math.max(f.g.getRadius(), fine.getAccuracy());
                if (in != f.in) { f.in = in; say.add(() -> send(f.p, new Intent().putExtra(LocationManager.KEY_PROXIMITY_ENTERING, in))); }
            }
        }
        for (Runnable r : say) r.run();
        if (gone) apply();
    }

    // ---- what apps call ----
    public List<String> getAllProviders() { ArrayList<String> l = new ArrayList<>(); synchronized (all) { for (Provider p : all) if (!p.name.equals(FUSED)) l.add(p.name); } return l; }
    public List<String> getProviders(Criteria c, boolean enabled) {
        ArrayList<String> l = new ArrayList<>();
        if (!may("ACCESS_FINE_LOCATION") && !may("ACCESS_COARSE_LOCATION")) return l;
        synchronized (all) { for (Provider p : all) if (!p.name.equals(FUSED) && (!enabled || p.enabled()) && (c == null || LocationProvider.propertiesMeetCriteria(p.name, p.is(), c))) l.add(p.name); }
        return l;
    }
    public String getBestProvider(Criteria c, boolean enabled) { List<String> l = getProviders(c, enabled); if (l.isEmpty()) l = getProviders(null, enabled); return l.contains(GPS) ? GPS : l.contains(NET) ? NET : l.isEmpty() ? null : l.get(0); }
    public ProviderProperties getProviderProperties(String n) { synchronized (all) { Provider p = of(n); return p == null ? null : p.is(); } }
    public boolean isLocationEnabledForUser(int user) { return able; }
    // Android 11 says no about the last one, whatever is true
    public boolean isProviderEnabledForUser(String n, int user) { synchronized (all) { Provider p = of(n); return p != null && !n.equals(FUSED) && p.enabled(); } }
    public Location getLastLocation(LocationRequest r, String pkg, String feat) {
        boolean fine = fine();
        synchronized (all) { Provider p = of(r == null ? FUSED : r.getProvider()); if (p == null || !p.enabled()) return null; Location l = fine ? p.last : p.coarse; return l == null ? null : new Location(l); }
    }
    public boolean getCurrentLocation(LocationRequest r, ICancellationSignal c, ILocationListener l, String pkg, String feat, String id) throws RemoteException {
        Location last = getLastLocation(r, pkg, feat);
        if (last != null && SystemClock.elapsedRealtimeNanos() - last.getElapsedRealtimeNanos() < 10_000_000_000L) { l.onLocationChanged(last); return true; }
        requestLocationUpdates(r, l, null, pkg, feat, id);
        CancellationSignal x = CancellationSignal.fromTransport(c);
        if (x != null) x.setOnCancelListener(() -> { try { removeUpdates(l, null); } catch (RemoteException e) { } });
        return true;
    }
    private static void one(Object a, Object b) { if (a == null && b == null) throw new IllegalArgumentException("need either listener or intent"); if (a != null && b != null) throw new IllegalArgumentException("cannot register both listener and intent"); }
    public void requestLocationUpdates(LocationRequest q, ILocationListener l, PendingIntent i, String pkg, String feat, String id) throws RemoteException {
        boolean fine = fine();
        one(i, l);
        LocationRequest r = q == null ? new LocationRequest() : new LocationRequest(q);
        if (!fine) { r.setInterval(Math.max(SELDOM, r.getInterval())); r.setFastestInterval(Math.max(SELDOM, r.getFastestInterval())); }
        if (r.getFastestInterval() > r.getInterval()) r.setFastestInterval(r.getInterval());
        if (r.getProvider() == null) throw new IllegalArgumentException("provider name must not be null");
        Ear e; boolean off;
        synchronized (all) {
            // a device that knows no place at all says so by silence, until adb brings a provider
            off = !all.isEmpty() && !need(r.getProvider()).enabled();
            Object k = l != null ? l.asBinder() : i;
            e = ears.get(k);
            if (e == null) ears.put(k, e = new Ear(l, i, fine));
            e.wants.put(r.getProvider(), new Want(r));
        }
        if (off) e.enabled(r.getProvider(), false);
        apply();
    }
    public void removeUpdates(ILocationListener l, PendingIntent i) throws RemoteException { one(l, i); synchronized (all) { if (ears.remove(l != null ? l.asBinder() : i) == null) return; } apply(); }
    public void requestGeofence(LocationRequest r, Geofence g, PendingIntent p, String pkg, String feat) {
        fine();
        Objects.requireNonNull(p);
        synchronized (all) { fences.removeIf(f -> f.g.equals(g) && f.p.equals(p)); fences.add(new Fence(g, p, r == null ? Long.MAX_VALUE : r.getExpirationRealtimeMs(SystemClock.elapsedRealtime()))); }
        apply();
    }
    public void removeGeofence(Geofence g, PendingIntent p, String pkg) { if (p == null) throw new IllegalArgumentException("invalid pending intent: null"); synchronized (all) { if (!fences.removeIf(f -> f.p.equals(p) && (g == null || f.g.equals(g)))) return; } apply(); }
    public boolean geocoderIsPresent() { return false; }
    public boolean sendExtraCommand(String n, String c, Bundle x) { fine(); return true; }
    public boolean registerGnssStatusCallback(IGnssStatusListener l, String pkg, String feat) throws RemoteException {
        if (!may("ACCESS_FINE_LOCATION")) throw new SecurityException("uid " + Binder.getCallingUid() + " does not have android.permission.ACCESS_FINE_LOCATION.");
        boolean on; synchronized (all) { if (all.isEmpty()) return false; sats.add(l); whose.add(Pm.me()); on = gps; }
        if (on) l.onGnssStarted();
        return true;
    }
    public void unregisterGnssStatusCallback(IGnssStatusListener l) { synchronized (all) { for (int i = sats.size() - 1; i >= 0; i--) if (sats.get(i).asBinder() == l.asBinder()) { sats.remove(i); whose.remove(i); } } }
    public String getGnssHardwareModelName() { return ""; }

    // ---- test providers ----
    private static void tries() { String pkg = Pm.me(); if (Ops.get().mode(AppOpsManager.OP_MOCK_LOCATION, pkg) != AppOpsManager.MODE_ALLOWED && !Probe.may("android.permission.ACCESS_MOCK_LOCATION")) throw new SecurityException(pkg + " from uid " + Binder.getCallingUid() + " not allowed to perform MOCK_LOCATION"); }
    /** Tells everybody who listens to it when a provider goes on or off. */
    private void change(String n, java.util.function.Consumer<Provider> c) {
        boolean was, is; ArrayList<Ear> l = new ArrayList<>();
        synchronized (all) {
            Provider p = need(n); was = p.enabled(); c.accept(p); is = p.enabled();
            if (p.is() == null) all.remove(p);
            if (was != is) { if (!is) p.last = p.coarse = null; for (Ear e : ears.values()) if (e.wants.containsKey(n)) l.add(e); }
        }
        if (was != is) { for (Ear e : l) e.enabled(n, is); if (!n.equals(FUSED)) Am.get().tell(new Intent(LocationManager.PROVIDERS_CHANGED_ACTION).putExtra(LocationManager.EXTRA_PROVIDER_NAME, n).putExtra(LocationManager.EXTRA_PROVIDER_ENABLED, is).addFlags(Intent.FLAG_RECEIVER_REGISTERED_ONLY)); }
        apply();
    }
    void add(String n, ProviderProperties x) {
        if (n.equals(PASSIVE)) throw new IllegalArgumentException("Cannot mock the passive provider");
        synchronized (all) { if (of(PASSIVE) == null) all.add(new Provider(PASSIVE, new ProviderProperties(false, false, false, false, false, false, false, Criteria.POWER_LOW, Criteria.ACCURACY_COARSE))); if (of(n) == null) all.add(new Provider(n, null)); }
        change(n, p -> { p.mock = x; p.on = false; });
    }
    void remove(String n) { synchronized (all) { if (of(n) == null) return; } change(n, p -> { p.mock = null; p.on = false; if (p.last != null && p.last.isFromMockProvider()) p.last = p.coarse = null; }); }
    private static void mock(Provider p) { if (p.mock == null) throw new IllegalArgumentException(p.name + " provider is not a test provider"); }
    void enable(String n, boolean on) { change(n, p -> { mock(p); p.on = on; }); }
    void at(String n, Location l) { synchronized (all) { mock(need(n)); } Location m = new Location(l); m.setProvider(n); m.setIsFromMockProvider(true); report(n, m); }
    public void addTestProvider(String n, ProviderProperties x, String pkg, String feat) { tries(); add(n, x); }
    public void removeTestProvider(String n, String pkg, String feat) { tries(); remove(n); }
    public void setTestProviderEnabled(String n, boolean on, String pkg, String feat) { tries(); enable(n, on); }
    public void setTestProviderLocation(String n, Location l, String pkg, String feat) { tries(); if (!l.isComplete()) throw new IllegalArgumentException("incomplete location object, missing timestamp or accuracy?"); at(n, l); }
    public List<LocationRequest> getTestProviderCurrentRequests(String n) { ArrayList<LocationRequest> l = new ArrayList<>(); synchronized (all) { mock(need(n)); for (Ear e : ears.values()) if (e.wants.containsKey(n)) l.add(new LocationRequest(e.wants.get(n).r)); } return l; }
}
