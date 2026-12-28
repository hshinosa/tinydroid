// Some texts follow Android (Apache-2.0), see NOTICE
package tinydroid;

import android.content.pm.ServiceInfo;
import android.hardware.display.*;
import android.media.projection.*;
import android.os.*;
import android.view.*;
import java.util.ArrayList;
import java.util.List;

/**
 * MediaProjection: an app may see the screen when somebody has said yes to it (Ask), and gets it through a virtual display in a surface of its own. What is in the pictures and when they come:
 * core/src/fw/mirror.rs.
 */
final class Mirror {
    /** A picture of the screen goes there whenever something changes; w and h are for a surface without a size. */
    private static native int open(Surface to, int w, int h);
    private static native void point(int id, Surface to);
    private static native void measure(int id, int w, int h);
    private static native void shut(int id);

    /** The yes. It is worth something from `start` to `stop`, and there is only one at a time. */
    static final class Leave extends IMediaProjection.Stub {
        private static Leave now;
        /** Whom somebody has said yes to: nobody else can do anything with it. */
        private final String pkg;
        Leave(String pkg) { this.pkg = pkg; }
        private final List<IMediaProjectionCallback> ears = new ArrayList<>();
        /** What MediaProjection itself has given to `start` */
        private IMediaProjectionCallback own;
        static synchronized boolean valid(IMediaProjection p) { return p != null && now == p; }
        static boolean mine(IMediaProjection p) { return valid(p) && ((Leave) p).pkg.equals(Pm.me()); }
        public boolean canProjectAudio() { return true; }
        public boolean canProjectVideo() { return true; }
        public boolean canProjectSecureVideo() { return false; }
        public int applyVirtualDisplayFlags(int f) { return f & ~DisplayManager.VIRTUAL_DISPLAY_FLAG_OWN_CONTENT_ONLY | DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR | DisplayManager.VIRTUAL_DISPLAY_FLAG_PRESENTATION; }
        public void registerCallback(IMediaProjectionCallback c) { if (c == null) throw new IllegalArgumentException("callback must not be null"); synchronized (ears) { ears.add(c); } }
        public void unregisterCallback(IMediaProjectionCallback c) { if (c == null) throw new IllegalArgumentException("callback must not be null"); synchronized (ears) { ears.remove(c); } }
        public void start(IMediaProjectionCallback c) {
            if (c == null) throw new IllegalArgumentException("callback must not be null");
            if (!pkg.equals(Pm.me())) throw new SecurityException("The screen was not given to " + Pm.me());
            if (valid(this)) { android.util.Log.w("MediaProjectionManagerService", pkg + " attempted to start already started MediaProjection"); return; }
            if (Pm.get().pkg(pkg).applicationInfo.targetSdkVersion >= 29 && !Am.get().front(pkg, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION)) throw new SecurityException("Media projections require a foreground service of type ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION");
            Leave old; synchronized (Leave.class) { old = now; }
            if (old != null) old.stop();
            synchronized (ears) { ears.add(own = c); }
            synchronized (Leave.class) { now = this; }
        }
        public void stop() {
            synchronized (Leave.class) { if (now != this) { android.util.Log.w("MediaProjectionManagerService", "Attempted to stop inactive MediaProjection"); return; } now = null; }
            List<IMediaProjectionCallback> l; synchronized (ears) { l = new ArrayList<>(ears); ears.remove(own); }
            Pane.over(this);
            for (IMediaProjectionCallback c : l) try { c.onStop(); } catch (RemoteException e) { }
        }
    }
    abstract static class Manager extends IMediaProjectionManager.Stub {
        public boolean isValidMediaProjection(IMediaProjection p) { return Leave.mine(p); }
        public boolean hasProjectionPermission(int uid, String pkg) { return false; }
    }

    /** A virtual display: which surface shows the screen */
    private static final class Pane {
        private static final List<Pane> all = new ArrayList<>();
        private static int last = 1;
        final int id = ++last; int glass; final IVirtualDisplayCallback c; final Leave by; final String name; int w, h, dpi; boolean lit;
        Pane(IVirtualDisplayCallback c, Leave by, VirtualDisplayConfig f) { this.c = c; this.by = by; name = f.getName(); w = f.getWidth(); h = f.getHeight(); dpi = f.getDensityDpi(); lit = f.getSurface() != null; glass = open(f.getSurface(), w, h); }
        static Pane of(IVirtualDisplayCallback c) { for (Pane p : all) if (p.c.asBinder() == c.asBinder()) return p; return null; }
        static Pane of(int id) { for (Pane p : all) if (p.id == id) return p; return null; }
        /** All that belong to a projection that is over */
        static void over(Leave by) { List<Pane> l = new ArrayList<>(); synchronized (all) { for (Pane p : all) if (p.by == by) l.add(p); } for (Pane p : l) p.end(); }
        void end() {
            synchronized (all) { if (!all.remove(this)) return; shut(glass); }
            Misc.Display.event(id, DisplayManagerGlobal.EVENT_DISPLAY_REMOVED);
            try { c.onStopped(); } catch (RemoteException e) { }
        }
        void lit() { try { if (lit) c.onResumed(); else c.onPaused(); } catch (RemoteException e) { } }
    }
    /** What DisplayManager.createVirtualDisplay does. 0: an ordinary one, which has no pictures of its own here */
    static int display(VirtualDisplayConfig f, IVirtualDisplayCallback c, IMediaProjection by, String pkg) {
        if (c == null) throw new IllegalArgumentException("callback must not be null");
        if (f == null) throw new IllegalArgumentException("virtualDisplayConfig must not be null");
        int may = f.getFlags();
        if ((may & DisplayManager.VIRTUAL_DISPLAY_FLAG_PUBLIC) != 0) may |= DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR;
        if ((may & DisplayManager.VIRTUAL_DISPLAY_FLAG_OWN_CONTENT_ONLY) != 0) may &= ~DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR;
        if (by != null) { if (!Leave.mine(by)) throw new SecurityException("Invalid media projection"); }
        else if ((may & DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR) != 0) throw new SecurityException("Requires CAPTURE_VIDEO_OUTPUT or CAPTURE_SECURE_VIDEO_OUTPUT permission, or an appropriate MediaProjection token in order to create a screen sharing virtual display.");
        else return 0;
        if (f.getSurface() != null && !f.getSurface().isValid()) throw new IllegalArgumentException("the surface is released");
        Pane p; synchronized (Pane.all) { Pane.all.add(p = new Pane(c, (Leave) by, f)); }
        Misc.Display.event(p.id, DisplayManagerGlobal.EVENT_DISPLAY_ADDED);
        if (p.lit) p.lit();
        return p.id;
    }
    static void aim(IVirtualDisplayCallback c, Surface s) { Pane p; boolean turned; synchronized (Pane.all) { p = Pane.of(c); if (p == null) return; point(p.glass, s); turned = p.lit != (s != null); p.lit = s != null; } if (turned) { Misc.Display.event(p.id, DisplayManagerGlobal.EVENT_DISPLAY_CHANGED); p.lit(); } }
    static void size(IVirtualDisplayCallback c, int w, int h, int dpi) { Pane p; synchronized (Pane.all) { p = Pane.of(c); if (p == null) return; p.w = w; p.h = h; p.dpi = dpi; measure(p.glass, w, h); } Misc.Display.event(p.id, DisplayManagerGlobal.EVENT_DISPLAY_CHANGED); }
    static void release(IVirtualDisplayCallback c) { Pane p; synchronized (Pane.all) { p = Pane.of(c); } if (p != null) p.end(); }
    /** (nobody sees those of somebody else) */
    static int[] ids() { String me = Pm.me(); synchronized (Pane.all) { return java.util.stream.IntStream.concat(java.util.stream.IntStream.of(0), Pane.all.stream().filter(p -> p.by.pkg.equals(me)).mapToInt(p -> p.id)).toArray(); } }
    static DisplayInfo info(int id) {
        Pane p; synchronized (Pane.all) { p = Pane.of(id); }
        if (p == null || !p.by.pkg.equals(Pm.me())) return null;
        DisplayInfo i = new DisplayInfo();
        // (it is not one for a Presentation: windows are only on the screen itself)
        i.displayId = i.layerStack = id; i.type = Display.TYPE_VIRTUAL; i.name = p.name; i.ownerPackageName = p.by.pkg; i.ownerUid = Ops.uid(p.by.pkg); i.uniqueId = "virtual:" + p.by.pkg + "," + i.ownerUid + "," + p.name + "," + id; i.flags = Display.FLAG_PRIVATE;
        i.logicalWidth = i.appWidth = p.w; i.logicalHeight = i.appHeight = p.h; i.smallestNominalAppWidth = i.smallestNominalAppHeight = Math.min(p.w, p.h); i.largestNominalAppWidth = i.largestNominalAppHeight = Math.max(p.w, p.h);
        i.logicalDensityDpi = p.dpi; i.physicalXDpi = i.physicalYDpi = p.dpi; i.state = p.lit ? Display.STATE_ON : Display.STATE_OFF;
        i.modeId = i.defaultModeId = 1; i.supportedModes = new Display.Mode[] { new Display.Mode(1, p.w, p.h, 30) }; i.supportedColorModes = new int[] { 0 };
        return i;
    }
}
