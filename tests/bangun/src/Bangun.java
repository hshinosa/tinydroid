package id.tinydroid.bangun;

import android.app.*;
import android.app.job.*;
import android.content.*;
import android.net.ConnectivityManager;
import android.os.*;
import android.util.Log;
import java.util.*;

/** An app with alarms and jobs that go off when it is not open: tests/bangun.sh. The one who opens it says what it is to ask for; what happens then stands in the log. */
public class Bangun extends Application {
    static void say(String s) { Log.i("Bangun", s); }
    /** Is a page of it open? Then it is not in the background. */
    static int pages;
    static String where() { return pages > 0 ? "open" : "in the background"; }
    @Override public void onCreate() { super.onCreate(); say("begins"); }

    static PendingIntent to(Context c, String name, int more) {
        Bundle b = new Bundle(); b.putIntArray("numbers", new int[] { 1, 2, 3 });
        Intent i = new Intent(c, Telinga.class).setAction("ring." + name).putExtra("name", name).putExtra("bundle", b);
        // another one inside of it, as widgets and libraries for alarms have it
        i.putExtra("next", PendingIntent.getBroadcast(c, 7, new Intent(c, Telinga.class).setAction("inner." + name).putExtra("name", "inner " + name), 0));
        return PendingIntent.getBroadcast(c, 0, i, more);
    }
    static AlarmManager am(Context c) { return c.getSystemService(AlarmManager.class); }
    static JobScheduler js(Context c) { return c.getSystemService(JobScheduler.class); }

    /** Each word says what is wanted, and in how many ms: exact:500 */
    static void want(Context c, String all) {
        for (String w : all.split(",")) {
            String[] p = w.split(":"); String k = p[0]; long ms = p.length > 1 ? Long.parseLong(p[1]) : 0, at = System.currentTimeMillis() + ms;
            switch (k) {
                case "idle": am(c).setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, to(c, k, 0)); break;
                case "elapsed": am(c).setExact(AlarmManager.ELAPSED_REALTIME_WAKEUP, SystemClock.elapsedRealtime() + ms, to(c, k, 0)); break;
                case "some": am(c).set(AlarmManager.RTC, at, to(c, k, 0)); break;
                case "repeat": am(c).setRepeating(AlarmManager.RTC_WAKEUP, at, ms, to(c, k, 0)); break;
                case "clock": am(c).setAlarmClock(new AlarmManager.AlarmClockInfo(at, PendingIntent.getActivity(c, 1, new Intent(c, Layar.class), 0)), to(c, k, 0)); break;
                case "page": am(c).setExact(AlarmManager.RTC_WAKEUP, at, PendingIntent.getActivity(c, 2, new Intent(c, Dering.class), 0)); break;
                case "listener": am(c).setExact(AlarmManager.RTC_WAKEUP, at, "x", () -> say("listener"), null); break;
                case "gone": am(c).setExact(AlarmManager.RTC_WAKEUP, at, to(c, k, 0)); am(c).cancel(to(c, k, 0)); break;
                case "net": js(c).schedule(new JobInfo.Builder(1, new ComponentName(c, Kerja.class)).setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY).setMinimumLatency(ms).setExtras(name(k)).build()); break;
                case "plain": js(c).schedule(new JobInfo.Builder(2, new ComponentName(c, Kerja.class)).setMinimumLatency(ms).setExtras(name(k)).build()); break;
                case "endless": js(c).schedule(new JobInfo.Builder(3, new ComponentName(c, Kerja.class)).setMinimumLatency(ms).setExtras(name(k)).build()); break;
                // as WorkManager does it: a job for each piece of work, one that repeats, and an alarm in ten years that says whether somebody has stopped the app by force
                case "work":
                    js(c).schedule(new JobInfo.Builder(4, new ComponentName(c, Kerja.class)).setMinimumLatency(ms).setBackoffCriteria(30_000, JobInfo.BACKOFF_POLICY_EXPONENTIAL).setExtras(name("work once")).build());
                    js(c).schedule(new JobInfo.Builder(5, new ComponentName(c, Kerja.class)).setPeriodic(900_000, 300_000).setExtras(name("work often")).build());
                    am(c).setExact(AlarmManager.RTC_WAKEUP, at + 3650L * 86_400_000, to(c, "force", PendingIntent.FLAG_UPDATE_CURRENT)); break;
                case "pieces": js(c).enqueue(new JobInfo.Builder(6, new ComponentName(c, Kerja.class)).setMinimumLatency(ms).build(), new JobWorkItem(new Intent("one").putExtra("n", 1))); js(c).enqueue(new JobInfo.Builder(6, new ComponentName(c, Kerja.class)).setMinimumLatency(ms).build(), new JobWorkItem(new Intent("two"))); break;
                case "forced": say("stopped by force: " + (PendingIntent.getBroadcast(c, 0, new Intent(c, Telinga.class).setAction("ring.force"), PendingIntent.FLAG_NO_CREATE) == null)); break;
                case "jobs": { ArrayList<Integer> l = new ArrayList<>(); for (JobInfo i : js(c).getAllPendingJobs()) l.add(i.getId()); Collections.sort(l); say("jobs: " + l); break; }
                // what goes wrong
                case "falls": am(c).setRepeating(AlarmManager.RTC_WAKEUP, at, ms, to(c, k, 0)); break;
                default: am(c).setExact(AlarmManager.RTC_WAKEUP, at, to(c, k, 0));
            }
        }
        say("wants " + all);
    }
    static PersistableBundle name(String n) { PersistableBundle b = new PersistableBundle(); b.putString("name", n); return b; }

    public static class Telinga extends BroadcastReceiver {
        @Override public void onReceive(Context c, Intent i) {
            String n = i.getStringExtra("name");
            Bundle b = i.getBundleExtra("bundle");
            say("rings " + n + " " + where() + (b == null ? "" : " " + Arrays.toString(b.getIntArray("numbers"))) + (i.hasExtra(Intent.EXTRA_ALARM_COUNT) ? " x" + i.getIntExtra(Intent.EXTRA_ALARM_COUNT, 0) : "") + (Looper.getMainLooper().isCurrentThread() ? "" : " on another thread"));
            switch (n) {
                case "idle": try { ((PendingIntent) i.getParcelableExtra("next")).send(); } catch (PendingIntent.CanceledException e) { say("cancelled"); } break;
                case "some": c.startActivity(new Intent(c, Dering.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)); break;
                case "crash": case "falls": throw new IllegalStateException("this one falls");
                // it holds up everybody, and does not let itself be disturbed
                case "sleeps": for (;;) try { Thread.sleep(60_000); } catch (Throwable e) { say("woken: " + e); }
                case "spins": { long k = 0; for (;;) try { k++; if (k == -1) say("never"); } catch (Throwable e) { say("spins on"); } }
                case "async": { goAsync(); new Thread(() -> { for (long k = 0; ; k++) if (k % 2_000_000 == 0) say("still busy"); }).start(); break; }
                case "daily": want(c, "daily:2000"); break;
                case "job": want(c, "pieces"); break;
                case "clock": c.startForegroundService(new Intent(c, Bunyi.class)); break;
                case "service": c.startService(new Intent(c, Diam.class)); break;
                case "exits": System.exit(3);
            }
        }
    }
    /** As androidx.work.impl.background.systemjob.SystemJobService: the work is done by another thread, which says when it is over */
    public static class Kerja extends JobService {
        volatile boolean stop;
        @Override public boolean onStartJob(JobParameters p) {
            String n = p.getExtras().getString("name");
            say("job " + p.getJobId() + " " + n + " " + where());
            new Thread(() -> {
                if (p.getJobId() == 6) { for (JobWorkItem w; (w = p.dequeueWork()) != null; p.completeWork(w)) say("piece " + w.getIntent().getAction()); return; }
                if ("net".equals(n)) say("network: " + getSystemService(ConnectivityManager.class).getActiveNetworkInfo().isConnected());
                for (int i = 0; "endless".equals(n) ? !stop : i < 3; i++) SystemClock.sleep(100);
                if (stop) return;
                say("job " + p.getJobId() + " done"); jobFinished(p, false);
            }).start();
            return true;
        }
        @Override public boolean onStopJob(JobParameters p) { say("job " + p.getJobId() + " is to stop"); stop = true; return true; }
    }
    /** An alarm clock: a service in the foreground makes noise, and its notification brings a page if nobody is there */
    public static class Bunyi extends Service {
        static android.media.AudioTrack t;
        @Override public IBinder onBind(Intent i) { return null; }
        @Override public int onStartCommand(Intent i, int f, int id) {
            NotificationManager m = getSystemService(NotificationManager.class);
            m.createNotificationChannel(new NotificationChannel("a", "Alarms", NotificationManager.IMPORTANCE_HIGH));
            PendingIntent p = PendingIntent.getActivity(this, 3, new Intent(this, Dering.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), 0);
            startForeground(1, new Notification.Builder(this, "a").setSmallIcon(android.R.drawable.ic_dialog_info).setContentTitle("Good morning").setContentIntent(p).setFullScreenIntent(p, true).build());
            short[] s = new short[48000]; for (int k = 0; k < s.length; k++) s[k] = (short) (Math.sin(k * .06) * 8000);
            t = new android.media.AudioTrack(android.media.AudioManager.STREAM_ALARM, 48000, 4, 2, s.length * 2, android.media.AudioTrack.MODE_STATIC); t.write(s, 0, s.length); t.setLoopPoints(0, s.length, -1); t.play();
            say("noise " + where());
            return START_STICKY;
        }
        @Override public void onDestroy() { t.stop(); say("silence"); }
    }
    public static class Diam extends Service {
        @Override public IBinder onBind(Intent i) { return null; }
        @Override public int onStartCommand(Intent i, int f, int id) { say("service begins"); return START_NOT_STICKY; }
        @Override public void onDestroy() { say("service ends"); }
    }
    public static class Layar extends Activity {
        @Override protected void onCreate(Bundle b) {
            super.onCreate(b); pages++;
            android.widget.TextView t = new android.widget.TextView(this); t.setText("Bangun"); setContentView(t);
            String w = getIntent().getStringExtra("what");
            if (w != null && b == null) want(this, w); else say("opens");
        }
        @Override protected void onDestroy() { super.onDestroy(); pages--; }
    }
    public static class Dering extends Activity {
        @Override protected void onCreate(Bundle b) {
            super.onCreate(b);
            say("the page of the alarm" + (Bunyi.t != null && Bunyi.t.getPlayState() == 3 ? ", and there is noise" : ""));
            android.widget.Button t = new android.widget.Button(this); t.setText("Stop"); setContentView(t);
            t.setOnClickListener(v -> { stopService(new Intent(this, Bunyi.class)); finish(); });
        }
    }
}
