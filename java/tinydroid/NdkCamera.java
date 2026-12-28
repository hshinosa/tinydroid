// Follows Android's libcamera2ndk (Apache-2.0), see NOTICE
package tinydroid;

import android.hardware.*;
import android.hardware.camera2.*;
import android.hardware.camera2.impl.*;
import android.hardware.camera2.params.*;
import android.hardware.camera2.utils.SubmitInfo;
import android.os.*;
import android.util.*;
import android.view.Surface;
import java.nio.charset.StandardCharsets;
import java.util.*;

/**
 * What native code calls ACameraManager, ACameraDevice and ACameraCaptureSession: core/src/a64/camera.rs has the rest. It asks the same service as android.hardware.camera2 (Lens). The functions of the app
 * run on the thread on which that service says what happens, one after the other, and never while somebody here holds a lock: they may call everything themselves.
 */
final class NdkCamera {
    private static final sun.misc.Unsafe mem = sun.misc.Unsafe.getUnsafe();
    private static final int OK = 0, UNKNOWN = -10000, WRONG = -10001, GONE = -10002, DEVICE = -10005, SERVICE = -10006, CLOSED = -10007, NOT_NOW = -10008, STREAMS = -10009, IN_USE = -10010, TOO_MANY = -10011, DISABLED = -10012, FORBIDDEN = -10013;
    private static final HashMap<Long, Object> all = new HashMap<>();
    private static long last = 0x5d0000;
    private static long add(Object o) { synchronized (all) { last += 16; all.put(last, o); return last; } }
    private static Object get(long h) { synchronized (all) { return all.get(h); } }
    private static void forget(long h) { synchronized (all) { all.remove(h); } }

    /** An ACameraMetadata with what is in there; `frame` is -1 for what a camera can do */
    private static native long info(CameraMetadataNative m, long frame);
    /** An ACaptureRequest that asks for this */
    private static native long request(CameraMetadataNative m);
    private static native void settings(long request, CameraMetadataNative to);
    private static native long copy(long request);
    private static native void drop(long h, boolean request);
    /** A number for each surface that a request is for */
    private static native long[] targets(long request);
    /** For each output of a container, or for a single one: 1 shared | 2 for a camera that is part of this one, how many surfaces, and for each its number and what a Surface holds */
    private static native long[] outputs(long h, boolean one);
    private static native void run(long function, long[] arguments);

    private static ICameraService service() { return ICameraService.Stub.asInterface(ServiceManager.getService("media.camera")); }
    private static int error(Exception e) {
        if (!(e instanceof ServiceSpecificException)) return e instanceof IllegalArgumentException ? WRONG : UNKNOWN;
        switch (((ServiceSpecificException) e).errorCode) {
            case ICameraService.ERROR_DISCONNECTED: return GONE;
            case ICameraService.ERROR_CAMERA_IN_USE: return IN_USE;
            case ICameraService.ERROR_MAX_CAMERAS_IN_USE: return TOO_MANY;
            case ICameraService.ERROR_ILLEGAL_ARGUMENT: case ICameraService.ERROR_ALREADY_EXISTS: case ICameraService.ERROR_DEPRECATED_HAL: return WRONG;
            case ICameraService.ERROR_DISABLED: return DISABLED;
            case ICameraService.ERROR_PERMISSION_DENIED: return FORBIDDEN;
            case ICameraService.ERROR_INVALID_OPERATION: return NOT_NOW;
        }
        return UNKNOWN;
    }
    private static String text(long p) { StringBuilder b = new StringBuilder(); for (byte c; (c = mem.getByte(p)) != 0; p++) b.append((char) (c & 255)); return b.toString(); }
    /** The name of a camera where native code finds it; there are as many as there are cameras */
    private static final HashMap<String, Long> names = new HashMap<>();
    private static long name(String s) { synchronized (names) { Long p = names.get(s); if (p == null) { byte[] b = s.getBytes(StandardCharsets.UTF_8); p = mem.allocateMemory(b.length + 1); for (int i = 0; i < b.length; i++) mem.putByte(p + i, b[i]); mem.putByte(p + b.length, (byte) 0); names.put(s, p); } return p; } }

    static long call(int op, long a, long b, long c, long d, long e, long f) {
        try { return op < 8 ? manager(op, a, b, c, d) : op < 15 ? device(op, a, b, c, d, e) : session(op, a, b, c, d, e); }
        catch (RemoteException | RuntimeException x) { Log.w("NdkCamera", "function " + op, x); return op == 9 ? 0 : error(x); }
    }

    // ---- ACameraManager ----
    private static long manager(int op, long m, long a, long b, long c) throws RemoteException {
        if (op == 7) { if (m != 0) mem.freeMemory(m); return OK; }
        if (a == 0 || op < 3 && m == 0) return WRONG;
        ICameraService s = service();
        switch (op) {
            case 0: {
                // {how many, their names}
                int n = s == null ? 0 : s.getNumberOfCameras(ICameraService.CAMERA_TYPE_ALL);
                long p = mem.allocateMemory(16 + 8 * n);
                mem.putInt(p, n); mem.putLong(p + 8, p + 16);
                for (int i = 0; i < n; i++) mem.putLong(p + 16 + 8 * i, name("" + i));
                mem.putLong(a, p); return OK;
            }
            case 1: if (b == 0) return WRONG; if (s == null) return GONE; mem.putLong(b, info(s.getCameraCharacteristics(text(a)), -1)); return OK;
            case 2: {
                if (b == 0 || c == 0) return WRONG;
                String id = text(a);
                if (s == null || !id.matches("[0-9]+") || Integer.parseInt(id) >= s.getNumberOfCameras(ICameraService.CAMERA_TYPE_ALL)) return WRONG;
                Device d = new Device(id, b);
                d.to = (Lens.Device) s.connectDevice(d, id, Pm.me(), null, ICameraService.USE_CALLING_UID);
                mem.putLong(c, d.me = add(d)); return OK;
            }
            default: {
                boolean more = op > 4;
                Ear e = new Ear(mem.getLong(a), mem.getLong(a + 8), mem.getLong(a + 16), more ? mem.getLong(a + 24) : 0);
                if (e.free == 0 || e.taken == 0 || more && e.rights == 0) return WRONG;
                // (behind two functions for cameras that are part of another one)
                if (more) for (int i = 0; i < 4; i++) if (mem.getLong(a + 48 + 8 * i) != 0) return WRONG;
                if ((op & 1) != 0) Watch.on(s, e); else Watch.off(s, e);
                return OK;
            }
        }
    }
    /** Who wants to hear which cameras are free */
    private static final class Ear {
        final long context, free, taken, rights;
        Ear(long c, long f, long t, long r) { context = c; free = f; taken = t; rights = r; }
        boolean same(Ear e) { return e.context == context && e.free == free && e.taken == taken && e.rights == rights; }
        void say(String id, boolean on) { run(on ? free : taken, new long[] { context, name(id) }); }
    }
    /** What the service says about them goes to all ears, on a thread that is there as long as there are any. */
    private static final class Watch extends ICameraServiceListener.Stub {
        private static final ArrayList<Ear> ears = new ArrayList<>();
        private static final TreeMap<String, Boolean> now = new TreeMap<>();
        private static Watch own; private static Handler mail;
        /** (an ear that is gone hears nothing any more, also of what was on its way) */
        private static void post(Ear e, String id, boolean on) { mail.post(() -> { synchronized (ears) { if (!ears.contains(e)) return; } e.say(id, on); }); }
        static void on(ICameraService s, Ear e) throws RemoteException {
            synchronized (ears) {
                for (Ear x : ears) if (x.same(e)) return;
                ears.add(e);
                if (own == null) { HandlerThread t = new HandlerThread("NdkCameraManager"); t.start(); mail = new Handler(t.getLooper()); own = new Watch(); now.clear(); if (s != null) for (CameraStatus c : s.addListener(own)) now.put(c.cameraId, c.status == STATUS_PRESENT); }
                for (Map.Entry<String, Boolean> x : now.entrySet()) post(e, x.getKey(), x.getValue());
            }
        }
        /** When this is over, none of its functions runs any more. */
        static void off(ICameraService s, Ear e) throws RemoteException {
            Handler h; Watch w = null;
            synchronized (ears) { if (!ears.removeIf(x -> x.same(e))) return; h = mail; if (ears.isEmpty()) { w = own; own = null; mail = null; } }
            if (w != null && s != null) s.removeListener(w);
            if (h.getLooper().getThread() != Thread.currentThread()) h.runWithScissors(() -> { }, 2000);
            if (w != null) h.getLooper().quitSafely();
        }
        public void onStatusChanged(int s, String id) { synchronized (ears) { if (own != this) return; boolean on = s == STATUS_PRESENT; Boolean was = now.put(id, on); if (was == null || was != on) for (Ear e : ears) post(e, id, on); } }
        public void onCameraAccessPrioritiesChanged() { synchronized (ears) { if (own == this) for (Ear e : ears) if (e.rights != 0) mail.post(() -> run(e.rights, new long[] { e.context })); } }
        public void onPhysicalCameraStatusChanged(int s, String id, String part) { }
        public void onTorchStatusChanged(int s, String id) { }
        public void onCameraOpened(String id, String pkg) { }
        public void onCameraClosed(String id) { }
    }

    // ---- ACameraDevice ----
    /** ACameraCaptureSession. `over`: it can do nothing any more; `ends`: the app has closed it, and hears of it when nothing is left to do for it */
    private static final class Session {
        final Device d; final long context, closed, ready, active; long me; boolean over, ends;
        Session(Device d, long p) { this.d = d; context = mem.getLong(p); closed = mem.getLong(p + 8); ready = mem.getLong(p + 16); active = mem.getLong(p + 24); }
        void bury() { if (closed != 0) run(closed, new long[] { context, me }); forget(me); }
    }
    /** What one call has asked for. `requests`: copies, as the app may change or free its own; `end`: the number of the last picture, -1 as long as it goes on */
    private static final class Run {
        final Session s; final boolean parts; final long[] f = new long[8]; final long[] requests; long end = -1;
        /** @param parts the functions are those for a camera that consists of several */
        Run(Session s, long p, boolean parts, long[] r) { this.s = s; this.parts = parts; requests = r; if (p != 0) for (int i = 0; i < 8; i++) f[i] = mem.getLong(p + 8 * i); }
        void end() { for (long r : requests) drop(r, true); }
    }
    private static final int STARTED = 1, COMPLETED = 3, FAILED = 4, ALL = 5, NONE = 6, LOST = 7;
    private static final class Device extends ICameraDeviceCallbacks.Stub {
        final String id; final long context, gone, error; long me;
        /** Null: it is closed. */
        Lens.Device to;
        /** What every call answers since something has gone wrong for good */
        private int wrong;
        private Session now, busy; private boolean idle = true, flush, inside;
        private final List<Session> dying = new ArrayList<>();
        private final TreeMap<Integer, Run> runs = new TreeMap<>(); private int again = -1;
        /** Up to which picture everything is through, and later ones that came to nothing */
        private long done = -1; private final TreeSet<Long> failed = new TreeSet<>();
        /** The surfaces by their numbers, and the outputs that the camera has for them */
        private final HashMap<Long, Surface> faces = new HashMap<>(); private final HashMap<Long, Integer> streams = new HashMap<>();
        /** What the app has to hear, in this order */
        private final ArrayDeque<Runnable> due = new ArrayDeque<>();
        Device(String id, long p) { this.id = id; context = mem.getLong(p); gone = mem.getLong(p + 8); error = mem.getLong(p + 16); }
        int may() { return to == null ? GONE : wrong; }

        // what the app hears
        private void tell(long f, long... a) {
            synchronized (this) { if (to == null || f == 0) return; inside = true; }
            try { run(f, a); } finally { synchronized (this) { inside = false; notifyAll(); } }
        }
        private void later(Runnable r) { due.add(r); to.mail.post(this::drain); }
        private void drain() {
            while (true) {
                Runnable r; List<Session> l = null;
                synchronized (this) {
                    r = due.poll();
                    if (r == null) { for (Iterator<Session> i = dying.iterator(); i.hasNext(); ) { Session s = i.next(); if (free(s)) { i.remove(); if (l == null) l = new ArrayList<>(); l.add(s); } } if (l != null && now == null && idle && to != null) clear(); }
                }
                if (r != null) r.run(); else if (l != null) for (Session s : l) s.bury(); else return;
            }
        }
        /** Is there nothing left that belongs to it? */
        private boolean free(Session s) { if (busy == s) return false; for (Run r : runs.values()) if (r.s == s) return false; return true; }

        // what the camera says
        private void started(CaptureResultExtras x, long ns) { Run r = runs.get(x.getRequestId()); if (r != null) due.add(() -> tell(r.f[STARTED], r.f[0], r.s.me, r.requests[x.getSubsequenceId()], ns)); }
        @Override public void onCaptureStarted(CaptureResultExtras x, long ns) { synchronized (this) { if (to != null) started(x, ns); } drain(); }
        @Override public void onResultReceived(CameraMetadataNative m, CaptureResultExtras x, PhysicalCaptureResultInfo[] p) {
            synchronized (this) {
                Run r = runs.get(x.getRequestId());
                if (to == null) return;
                if (r != null) { long i = info(m, x.getFrameNumber()), q = r.requests[x.getSubsequenceId()]; due.add(() -> { if (r.parts) tell(r.f[COMPLETED], r.f[0], r.s.me, q, i, 0, 0, 0); else tell(r.f[COMPLETED], r.f[0], r.s.me, q, i); drop(i, false); }); }
                through(x.getFrameNumber(), false);
            }
            drain();
        }
        @Override public void onDeviceError(int why, CaptureResultExtras x) {
            synchronized (this) {
                if (to == null) return;
                switch (why) {
                    case ERROR_CAMERA_REQUEST: case ERROR_CAMERA_RESULT: case ERROR_CAMERA_BUFFER: {
                        Run r = runs.get(x.getRequestId());
                        if (r != null) {
                            // ACameraCaptureFailure, and behind it the name of the camera that has failed if this one consists of several
                            boolean thrown = flush;
                            due.add(() -> {
                                long f = mem.allocateMemory(32);
                                mem.putLong(f, x.getFrameNumber()); mem.putInt(f + 8, thrown ? 0 : 1); mem.putInt(f + 12, x.getRequestId()); mem.putLong(f + 16, why == ERROR_CAMERA_RESULT ? 1 : 0); mem.putLong(f + 24, 0);
                                tell(r.f[FAILED], r.f[0], r.s.me, r.requests[x.getSubsequenceId()], f); mem.freeMemory(f);
                            });
                        }
                        through(x.getFrameNumber(), true); break;
                    }
                    case ERROR_CAMERA_DISCONNECTED:
                        // nothing more comes from it, and all that is left to do is to close it
                        wrong = GONE; if (now != null) now.over = true; now = busy = null; again = -1;
                        for (Run r : runs.values()) due.add(r::end); runs.clear();
                        due.add(() -> tell(gone, context, me)); break;
                    default: {
                        int e = why == ERROR_CAMERA_SERVICE ? 5 : why == ERROR_CAMERA_DISABLED ? 3 : 4;
                        wrong = e == 5 ? SERVICE : e == 3 ? DISABLED : DEVICE;
                        due.add(() -> tell(error, context, me, e));
                    }
                }
            }
            drain();
        }
        @Override public void onDeviceIdle() { synchronized (this) { if (to == null || idle) return; rest(); } drain(); }
        @Override public void onPrepared(int s) { }
        @Override public void onRequestQueueEmpty() { }
        @Override public void onRepeatingRequestError(long frame, int n) { synchronized (this) { if (to == null) return; if (again == n) again = -1; over(n, frame); } drain(); }

        /** Nothing is left to do. */
        private void rest() { Session s = busy; idle = true; flush = false; busy = null; if (s != null) due.add(() -> tell(s.ready, s.context, s.me)); }
        private void through(long frame, boolean bad) { if (bad) failed.add(frame); else done = Math.max(done, frame); while (failed.remove(done + 1)) done++; look(); }
        /** Which calls have all their pictures? */
        private void look() { for (Iterator<Map.Entry<Integer, Run>> i = runs.entrySet().iterator(); i.hasNext(); ) { Map.Entry<Integer, Run> e = i.next(); int n = e.getKey(); Run r = e.getValue(); if (r.end < 0 || r.end > done) continue; i.remove(); due.add(() -> { tell(r.f[ALL], r.f[0], r.s.me, n, r.end); r.end(); }); } }
        /** Such a call goes on no longer; its last picture was this one, or there was none. */
        private void over(int n, long frame) { Run r = runs.get(n); if (r == null) return; if (frame >= 0) { r.end = frame; look(); } else { runs.remove(n); due.add(() -> { tell(r.f[NONE], r.f[0], r.s.me, n); r.end(); }); } }

        // what the app asks for; all of this with the lock
        void stop() {
            int n = again;
            if (n < 0) return;
            again = -1;
            try { over(n, to.cancelRequest(n)); } catch (ServiceSpecificException e) { if (e.errorCode != ICameraService.ERROR_ILLEGAL_ARGUMENT) throw e; }
            to.mail.post(this::drain);
        }
        private void clear() { for (int s : streams.values()) try { to.deleteStream(s); } catch (ServiceSpecificException e) { } streams.clear(); for (Surface s : faces.values()) s.release(); faces.clear(); }
        /** Outputs as Java has them. The number of the first surface of each goes into `first`; `one`: a single one that is to change */
        private static List<OutputConfiguration> read(long h, boolean one, List<Long> first, HashMap<Long, Surface> faces) throws ReflectiveOperationException {
            List<OutputConfiguration> l = new ArrayList<>(); long[] v = outputs(h, one); boolean part = false; List<Surface[]> made = new ArrayList<>(); List<Boolean> shared = new ArrayList<>();
            // (first of all everything that has to be let go of again gets its owner)
            for (int i = 0; i < v.length; ) { boolean many = (v[i] & 1) != 0; part |= (v[i] & 2) != 0; Surface[] s = new Surface[(int) v[i + 1]]; i += 2; first.add(v[i]); for (int k = 0; k < s.length; k++, i += 2) { Surface x = Ndk.surfaceOf(v[i + 1]), old = faces.putIfAbsent(v[i], x); if (old != null) x.release(); s[k] = old != null ? old : x; } made.add(s); shared.add(many); }
            if (part) throw new IllegalArgumentException("none of the cameras consists of others");
            if (one && !shared.get(0)) throw new IllegalStateException("it has one window for ever");
            for (int i = 0; i < made.size(); i++) { OutputConfiguration c = null; for (Surface s : made.get(i)) if (c == null) { c = new OutputConfiguration(s); if (shared.get(i)) c.enableSurfaceSharing(); } else c.addSurface(s); l.add(c); }
            return l;
        }
        int configure(long container, long params) throws RemoteException {
            stop(); to.waitUntilIdle();
            if (!idle) rest();
            to.mail.post(this::drain);
            to.beginConfigure(); clear();
            CameraMetadataNative m = new CameraMetadataNative(); if (params != 0) settings(params, m);
            try { List<Long> first = new ArrayList<>(); int i = 0; for (OutputConfiguration c : read(container, false, first, faces)) streams.put(first.get(i++), to.createStream(c)); to.endConfigure(ICameraDeviceUser.NORMAL_MODE, m); return OK; }
            catch (IllegalArgumentException | ReflectiveOperationException | ServiceSpecificException e) { clear(); Log.w("NdkCamera", "camera " + id + " cannot have these outputs", e); return e instanceof ServiceSpecificException && ((ServiceSpecificException) e).errorCode != ICameraService.ERROR_ILLEGAL_ARGUMENT ? error(e) : STREAMS; }
        }
        int update(long output) throws RemoteException {
            try {
                List<Long> first = new ArrayList<>(); OutputConfiguration c = read(output, true, first, faces).get(0);
                Integer s = streams.get(first.get(0));
                if (s == null) return WRONG;
                to.updateOutputConfiguration(s, c); return OK;
            } catch (IllegalStateException e) { return NOT_NOW; } catch (ReflectiveOperationException e) { return UNKNOWN; }
        }
        int submit(Session s, long functions, boolean parts, int n, long list, long number, boolean repeat) {
            CaptureRequest[] l = new CaptureRequest[n];
            for (int i = 0; i < n; i++) {
                long r = mem.getLong(list + 8 * i);
                if (r == 0) return WRONG;
                CameraMetadataNative m = new CameraMetadataNative(); settings(r, m);
                CaptureRequest.Builder b = new CaptureRequest.Builder(m, false, CameraCaptureSession.SESSION_ID_NONE, id, null);
                long[] t = targets(r);
                for (long x : t) { Surface f = faces.get(x); if (f == null) { Log.e("NdkCamera", "a request is for a window that the session does not have"); return WRONG; } b.addTarget(f); }
                if (t.length == 0) { Log.e("NdkCamera", "a request without a target"); return WRONG; }
                l[i] = b.build();
            }
            if (repeat) stop();
            SubmitInfo i = to.submitRequestList(l, repeat);
            long[] q = new long[n]; for (int k = 0; k < n; k++) q[k] = copy(mem.getLong(list + 8 * k));
            Run r = new Run(s, functions, parts, q); runs.put(i.getRequestId(), r);
            if (repeat) again = i.getRequestId(); else r.end = i.getLastFrameNumber();
            // (what the camera says about these waits for the lock, so this comes first)
            if (idle) later(() -> tell(s.active, s.context, s.me));
            idle = false; busy = s;
            if (number != 0) mem.putInt(number, i.getRequestId());
            return OK;
        }
        int abort(Session s) {
            if (flush) return OK;
            // one always hears that it begins to work before one hears that it is at rest
            later(() -> tell(s.active, s.context, s.me));
            if (idle) { later(() -> tell(s.ready, s.context, s.me)); return OK; }
            flush = true;
            long l = to.flush(); int n = again; again = -1;
            if (n >= 0) over(n, l);
            to.mail.post(this::drain);
            return OK;
        }
        /** After this none of its functions is called any more; one that runs in another thread comes to its end first. */
        void close() {
            Lens.Device l; boolean own;
            synchronized (this) { l = to; if (l == null) return; own = l.mail.getLooper().getThread() == Thread.currentThread(); to = null; if (now != null) now.over = true; now = busy = null; for (Run r : runs.values()) due.add(r::end); runs.clear(); }
            forget(me); l.disconnect();
            synchronized (this) { long end = SystemClock.uptimeMillis() + 2000, left; while (inside && !own && (left = end - SystemClock.uptimeMillis()) > 0) try { wait(left); } catch (InterruptedException e) { Thread.currentThread().interrupt(); break; } for (Surface s : faces.values()) s.release(); faces.clear(); }
            // (what is left says nothing, and gives back its memory; who is inside of one of them does that behind it)
            if (!own) drain();
        }
    }
    private static long device(int op, long a, long b, long c, long d, long e) throws RemoteException {
        if (a == 0) return op == 9 ? 0 : WRONG;
        Device v = (Device) get(a);
        if (v == null) return op == 9 ? 0 : GONE;
        switch (op) {
            case 8: v.close(); return OK;
            case 9: return name(v.id);
            case 10: case 11: {
                long to = op == 10 ? c : d; int t = (int) b;
                if (to == 0 || t < 1 || t > 6) return WRONG;
                // (a list of cameras that make up this one can only be empty)
                if (op == 11 && (c == 0 || mem.getInt(c) > 0)) return WRONG;
                synchronized (v) { if (v.may() != OK) return v.may(); mem.putLong(to, request(v.to.createDefaultRequest(t))); return OK; }
            }
            case 12: case 13: {
                long params = op == 12 ? 0 : c, back = op == 12 ? c : d, to = op == 12 ? d : e;
                if (b == 0 || back == 0 || to == 0) return WRONG;
                synchronized (v) {
                    if (v.may() != OK) return v.may();
                    // the one before is of no use any more, whatever comes of this
                    if (v.now != null) v.now.over = true;
                    v.now = null;
                    int r = v.configure(b, params);
                    if (r != OK) return r;
                    Session s = new Session(v, back); mem.putLong(to, s.me = add(s)); v.now = s; return OK;
                }
            }
            case 14: {
                if (b == 0) return WRONG;
                HashMap<Long, Surface> f = new HashMap<>();
                synchronized (v) {
                    if (v.may() != OK) return v.may();
                    try {
                        CameraCaptureSession.StateCallback none = new CameraCaptureSession.StateCallback() { public void onConfigured(CameraCaptureSession s) { } public void onConfigureFailed(CameraCaptureSession s) { } };
                        return v.to.isSessionConfigurationSupported(new SessionConfiguration(SessionConfiguration.SESSION_REGULAR, Device.read(b, false, new ArrayList<>(), f), Runnable::run, none)) ? OK : STREAMS;
                    } catch (IllegalArgumentException | ReflectiveOperationException x) { return STREAMS; } finally { for (Surface s : f.values()) s.release(); }
                }
            }
        }
        return UNKNOWN;
    }

    // ---- ACameraCaptureSession ----
    private static long session(int op, long a, long b, long c, long d, long e) throws RemoteException {
        Session s = (Session) get(a);
        if (s == null) return WRONG;
        Device v = s.d;
        synchronized (v) {
            if (op == 15) {
                if (s.ends) return OK;
                s.ends = true;
                if (!s.over && v.may() == OK) v.stop();
                s.over = true; if (v.now == s) v.now = null;
                if (v.to != null) { v.dying.add(s); if (v.idle && v.due.isEmpty() && v.free(s)) { v.dying.remove(s); if (v.now == null) v.clear(); } else { v.to.mail.post(v::drain); return OK; } }
            }
            else if (op == 16) { if (b == 0) return WRONG; mem.putLong(b, s.over ? 0 : v.me); return s.over ? CLOSED : OK; }
            else {
                boolean ask = op < 21;
                if (ask && ((int) c < 1 || d == 0)) return WRONG;
                if (s.over) { if (ask && e != 0) mem.putInt(e, -1); return CLOSED; }
                if (v.may() != OK) return v.may();
                if (ask) return v.submit(s, b, (op - 17 & 1) != 0, (int) c, d, e, op > 18);
                if (op == 21) { v.stop(); return OK; }
                if (op == 22) return v.abort(s);
                return b == 0 ? WRONG : v.update(b);
            }
        }
        // nothing is under way: it hears of its end at once
        s.bury();
        return OK;
    }
}
