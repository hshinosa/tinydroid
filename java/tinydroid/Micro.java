package tinydroid;

import android.content.pm.*;
import android.os.Bundle;
import android.util.ArrayMap;
import android.util.Log;
import java.io.File;
import java.security.MessageDigest;
import java.util.Map;

/**
 * microG (https://microg.org) is an open replacement for Google's Play services. Somebody may install it like any other app; nothing of it is part of Tinydroid, and nothing of Google's either.
 * Apps look for the package com.google.android.gms and at its signature, and microG says in its manifest which one it would like to show ("fake-signature"). Its documentation asks the makers of a system
 * to show that one for microG and for nobody else. That is all there is here: a package has to have one of two names, all of its files have to be signed with microG's own key, and somebody has to have
 * said yes in the settings. Who has signed an app stays the truth for all that Tinydroid itself decides (updates, permissions among apps of one signer, PackageManager.checkSignatures).
 */
public final class Micro {
    private static final String GMS = "com.google.android.gms", STORE = "com.android.vending";
    /** SHA-256 of the certificate of microG's releases (O=NOGAPPS Project): as in the files of github.com/microg/GmsCore/releases, and the same that microG names as the fingerprint of its F-Droid repository */
    private static final String KEY = "9bd06727e62796c0130eb6dab39b73157451582cbd138e86c468acc395d14165";
    /** Whom it was found out about, and by which file. To look through all of it takes a second, so it is written down. */
    private static final File FILE = new File("/data/system/microg");
    private static final ArrayMap<String, Boolean> known = new ArrayMap<>();
    private Micro() { }

    private static boolean named(String pkg) { return GMS.equals(pkg) || STORE.equals(pkg); }
    /** Is microG installed? Only then the settings speak of it. */
    public static boolean there() { Apps.App a = Apps.find(GMS); return a != null && key(a.file); }
    /** The certificate that a file names, and it alone */
    private static boolean key(String file) {
        byte[][] c = Sys.certs(Bundles.base(file));
        return c != null && c.length == 2 && ours(c[1]);
    }
    private static boolean ours(byte[] cert) {
        try {
            StringBuilder s = new StringBuilder();
            for (byte b : MessageDigest.getInstance("SHA-256").digest(cert)) s.append(Character.forDigit(b >> 4 & 15, 16)).append(Character.forDigit(b & 15, 16));
            return KEY.contentEquals(s);
        } catch (java.security.NoSuchAlgorithmException e) { return false; }
    }
    /** Is this package what it says, and has somebody allowed it? */
    static boolean may(String pkg) {
        if (!named(pkg) || !Setelan.microg()) return false;
        Apps.App a = Apps.find(pkg);
        if (a == null || a.system) return false;
        StringBuilder s = new StringBuilder(pkg);
        for (String p : Bundles.parts(a.file)) { File f = new File(p); s.append(' ').append(f.getName()).append(' ').append(f.length()).append(' ').append(f.lastModified()); }
        String now = s.toString();
        synchronized (known) {
            Boolean b = known.get(now);
            if (b == null) known.put(now, b = key(a.file) && (noted(now) || whole(a.file, now)));
            return b;
        }
    }
    private static boolean noted(String now) { try { for (String l : Apps.read(FILE).split("\n")) if (l.equals(now)) return true; } catch (java.io.IOException e) { } return false; }
    /** Elsewhere it is enough to know which certificate a file names. Here somebody could take that of microG and put it into a file of his own: so every byte is compared with what was signed. */
    private static boolean whole(String file, String now) {
        try {
            for (String p : Bundles.parts(file)) {
                Signature[] s = android.util.apk.ApkSignatureVerifier.verify(p, PackageParser.SigningDetails.SignatureSchemeVersion.SIGNING_BLOCK_V2).signatures;
                if (s == null || s.length != 1 || !ours(s[0].toByteArray())) return false;
            }
        } catch (PackageParser.PackageParserException | RuntimeException e) { Log.w("tinydroid", "not what microG has signed: " + file + ": " + e.getMessage()); return false; }
        String pkg = now.substring(0, now.indexOf(' ') + 1);
        StringBuilder all = new StringBuilder(now);
        try { for (String l : Apps.read(FILE).split("\n")) if (!l.isEmpty() && !l.startsWith(pkg)) all.append('\n').append(l); } catch (java.io.IOException e) { }
        Apps.write(FILE, all.toString().getBytes());
        return true;
    }
    /** What an app hears about a package, once everything else is in it */
    static PackageInfo show(PackageInfo p) {
        if (p == null || p.signatures == null && p.signingInfo == null || !may(p.packageName)) return p;
        ApplicationInfo a = Pm.get().getApplicationInfo(p.packageName, PackageManager.GET_META_DATA, 0);
        Bundle m = a == null ? null : a.metaData;
        String x = m == null ? null : m.getString("fake-signature");
        if (x == null) return p;
        try {
            Signature[] s = { new Signature(x) };
            if (p.signatures != null) p.signatures = s;
            if (p.signingInfo != null) p.signingInfo = new SigningInfo(new PackageParser.SigningDetails(s, PackageParser.SigningDetails.SignatureSchemeVersion.SIGNING_BLOCK_V3, null, null));
        } catch (IllegalArgumentException e) { Log.w("tinydroid", "no signature: " + x); }
        return p;
    }
}
