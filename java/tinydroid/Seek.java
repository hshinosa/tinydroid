// Follows AppsFilter of Android (Apache-2.0), see NOTICE
package tinydroid;

import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.PackageParser;
import android.content.res.AssetManager;
import android.content.res.XmlResourceParser;
import android.net.Uri;
import android.util.ArraySet;
import java.util.ArrayList;
import java.util.WeakHashMap;
import org.xmlpull.v1.XmlPullParser;

/** Whom an app for Android 11 is looking for: what stands in `<queries>` of its manifest. It is read once somebody asks. */
final class Seek {
    private final ArraySet<String> names = new ArraySet<>(), auths = new ArraySet<>(), found = new ArraySet<>(), not = new ArraySet<>();
    private final ArrayList<Intent> does = new ArrayList<>();
    private static final WeakHashMap<PackageParser.Package, Seek> all = new WeakHashMap<>();
    static Seek of(PackageParser.Package p) {
        synchronized (all) { Seek s = all.get(p); if (s != null) return s; }
        Seek s = new Seek();
        try { s.read(p.baseCodePath); } catch (Exception e) { android.util.Log.w("tinydroid", "queries of " + p.packageName, e); }
        synchronized (all) { all.put(p, s); }
        return s;
    }
    private static final String NS = "http://schemas.android.com/apk/res/android";
    private void read(String apk) throws Exception {
        try (AssetManager am = new AssetManager()) {
            int k = am.addAssetPath(apk);
            if (k == 0) return;
            try (XmlResourceParser x = am.openXmlResourceParser(k, "AndroidManifest.xml")) {
                Intent i = null; String scheme = null, host = null, mime = null;
                for (int e; (e = x.next()) != XmlPullParser.END_DOCUMENT; ) {
                    if (e == XmlPullParser.START_TAG && x.getDepth() == 2 && !x.getName().equals("queries")) { int d = 2; while (d > 1 && (e = x.next()) != XmlPullParser.END_DOCUMENT) if (e == XmlPullParser.END_TAG && x.getDepth() == 2) d = 1; continue; }
                    if (x.getDepth() < 3) continue;
                    String t = x.getName(), n = e == XmlPullParser.START_TAG ? x.getAttributeValue(NS, "name") : null;
                    if (e == XmlPullParser.START_TAG) switch (t) {
                        case "package": if (n != null) names.add(n); break;
                        case "provider": String a = x.getAttributeValue(NS, "authorities"); if (a != null) for (String s : a.split(";")) auths.add(s); break;
                        case "intent": i = new Intent(); scheme = host = mime = null; break;
                        case "action": if (i != null) i.setAction(n); break;
                        case "category": if (i != null && n != null) i.addCategory(n); break;
                        case "data": scheme = or(x, "scheme", scheme); host = or(x, "host", host); mime = or(x, "mimeType", mime); break;
                    } else if (e == XmlPullParser.END_TAG && t.equals("intent") && i != null) {
                        // (what is left open there stands for anything)
                        Uri u = scheme == null ? null : Uri.parse(scheme + "://" + (host == null || host.equals("*") ? "example" : host));
                        if (u != null && mime != null) i.setDataAndType(u, mime); else if (u != null) i.setData(u); else if (mime != null) i.setType(mime);
                        does.add(i); i = null;
                    }
                }
            }
        }
    }
    private static String or(XmlResourceParser x, String n, String was) { String v = x.getAttributeValue(NS, n); return v == null ? was : v; }
    boolean none() { return names.isEmpty() && auths.isEmpty() && does.isEmpty(); }
    boolean finds(String pkg) {
        if (names.contains(pkg)) return true;
        if (auths.isEmpty() && does.isEmpty()) return false;
        synchronized (found) { if (found.contains(pkg)) return true; if (not.contains(pkg)) return false; }
        boolean y = looks(Pm.get().load(pkg));
        synchronized (found) { (y ? found : not).add(pkg); }
        return y;
    }
    private boolean looks(PackageParser.Package p) {
        if (p == null) return false;
        for (PackageParser.Provider x : p.providers) if (x.info.exported && x.info.authority != null) for (String s : x.info.authority.split(";")) if (auths.contains(s)) return true;
        for (Intent i : does) for (ArrayList<? extends PackageParser.Component<? extends IntentFilter>> l : java.util.Arrays.asList(p.activities, p.services, p.receivers)) for (PackageParser.Component<? extends IntentFilter> c : l) for (IntentFilter f : c.intents) if (Pm.match(f, i, i.getType()) >= 0) return true;
        return false;
    }
}
