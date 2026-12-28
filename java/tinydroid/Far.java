package tinydroid;

import android.os.*;
import android.util.Log;
import java.util.ArrayDeque;
import java.util.IdentityHashMap;
import java.util.concurrent.RejectedExecutionException;
import java.util.concurrent.SynchronousQueue;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;

/**
 * A call from one package to an object of another (Guest.java). The runtime sends it here in place of Binder.transact, and it arrives as it does between two processes: whoever gets it hears who
 * has called, what goes wrong there is told in the answer and does not fall on the caller, and what needs no answer is done later, in order.
 */
final class Far {
    private Far() { }
    /** For the runtime: an object of another process has no interface that one could call. */
    static IInterface none(Binder b) { return null; }

    private static final ThreadLocal<Call> serves = new ThreadLocal<>();
    /** One message that somebody waits for: those that come back to him meanwhile are his to deal with, as the thread that waits gets them on a phone, too. */
    private static final class Call {
        final int by; final Call up = serves.get(); final boolean main = Looper.getMainLooper().isCurrentThread(); boolean done; final ArrayDeque<Runnable> back = new ArrayDeque<>();
        Call(int by) { this.by = by; }
        synchronized void add(Runnable r) { back.add(r); notifyAll(); }
        synchronized void end() { done = true; notifyAll(); }
        void await() {
            boolean stop = false;
            for (;;) {
                Runnable r;
                synchronized (this) { while (!done && back.isEmpty()) try { wait(); } catch (InterruptedException e) { stop = true; } r = back.poll(); }
                if (r == null) break;
                r.run();
            }
            if (stop) Thread.currentThread().interrupt();
        }
    }
    private static int count;
    /** The threads that a process has for messages: they come when there are any, and go again. */
    private static ThreadPoolExecutor threads;
    private static synchronized void on(Runnable r) {
        if (threads == null) threads = new ThreadPoolExecutor(0, 16, 5, TimeUnit.SECONDS, new SynchronousQueue<>(), x -> new Thread(x, "Binder:" + android.os.Process.myPid() + "_" + Integer.toHexString(++count)));
        try { threads.execute(r); } catch (RejectedExecutionException e) { new Thread(r, "Binder:late").start(); }
    }

    /** Called by the runtime. from, to: the numbers of both packages */
    static boolean transact(Binder o, int code, Parcel data, Parcel reply, int flags, int from, int to) throws RemoteException {
        if (Guest.gone(to)) throw new DeadObjectException();
        if ((flags & IBinder.FLAG_ONEWAY) != 0) {
            // (whoever sends it lets go of the parcel at once)
            Parcel d = Parcel.obtain();
            d.appendFrom(data, 0, data.dataSize());
            later(o, () -> { try { deal(o, code, d, null, flags, from, to); } finally { d.recycle(); } });
            return true;
        }
        Parcel r = reply == null ? Parcel.obtain() : reply;
        try {
            boolean[] ok = new boolean[1];
            Call c = serves.get();
            if (c != null && c.by == to && !c.done) {
                // back to the one who waits for this thread
                Call mine = new Call(from);
                c.add(() -> { try { ok[0] = deal(o, code, data, r, flags, from, to); } finally { mine.end(); } });
                mine.await();
            } else if (Looper.getMainLooper().isCurrentThread()) {
                // The main thread is that of all packages here. Whoever gets a message is not on his main thread on a phone, and relies on that: he may use the network, and wait.
                Call mine = new Call(from);
                on(() -> { serves.set(mine); try { ok[0] = deal(o, code, data, r, flags, from, to); } finally { serves.remove(); mine.end(); } });
                mine.await();
            } else ok[0] = deal(o, code, data, r, flags, from, to);
            if (Guest.gone(to)) throw new DeadObjectException();
            return ok[0];
        } finally { if (reply == null) r.recycle(); }
    }
    /** Something for the main thread, while that one waits for an answer that only comes after this is done. False: it does not. */
    static boolean main(Runnable r) {
        for (Call c = serves.get(); c != null; c = c.up) if (c.main && !c.done) { Call mine = new Call(0); c.add(() -> { try { r.run(); } finally { mine.end(); } }); mine.await(); return true; }
        return false;
    }
    /** Something that is done in the name of a package although nobody of it calls */
    static void as(int uid, Runnable r) { Sys.far(uid, uid); try { r.run(); } finally { Sys.near(); } }
    /** As Binder.execTransact */
    private static boolean deal(Binder o, int code, Parcel data, Parcel reply, int flags, int from, int to) {
        Thread t = Thread.currentThread();
        ClassLoader was = t.getContextClassLoader(), l = Guest.loader(to);
        if (l != null) t.setContextClassLoader(l);
        Sys.far(from, to);
        try { return o.transact(code, data, reply, flags); }
        catch (RemoteException | RuntimeException e) {
            Log.w("Binder", "Caught a RuntimeException from the binder stub implementation.", e);
            if (reply == null) return true;
            reply.setDataSize(0); reply.setDataPosition(0);
            try { reply.writeException(e); reply.setDataPosition(0); return true; } catch (RuntimeException x) { reply.setDataSize(0); reply.setDataPosition(0); return false; }
        } catch (Error e) { Log.e("Binder", "in a message to " + Pm.name(to), e); if (reply != null) { reply.setDataSize(0); reply.setDataPosition(0); } return false; }
        finally { Sys.near(); if (l != null) t.setContextClassLoader(was); }
    }

    private static final IdentityHashMap<Binder, ArrayDeque<Runnable>> queues = new IdentityHashMap<>();
    /** Messages to one object that nobody waits for are dealt with one after the other, in their order. */
    private static void later(Binder o, Runnable r) {
        synchronized (queues) {
            ArrayDeque<Runnable> q = queues.get(o);
            if (q != null) { q.add(r); return; }
            queues.put(o, q = new ArrayDeque<>()); q.add(r);
        }
        on(() -> { for (;;) { Runnable x; synchronized (queues) { x = queues.get(o).poll(); if (x == null) { queues.remove(o); return; } } x.run(); } });
    }

    /** What goes from one package to another in an intent or a bundle, without the objects themselves: the classes of one are strangers to the other, even if they have the same names. */
    static <T extends Parcelable> T copy(T x, Parcelable.Creator<T> c) {
        if (x == null) return null;
        Parcel p = Parcel.obtain();
        try { x.writeToParcel(p, 0); p.setDataPosition(0); return c.createFromParcel(p); } finally { p.recycle(); }
    }
    static android.content.Intent copy(android.content.Intent i) { return copy(i, android.content.Intent.CREATOR); }
}
