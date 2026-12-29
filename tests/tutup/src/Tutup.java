package id.tinydroid.tutup;

import android.app.Activity;
import android.graphics.*;
import android.media.*;
import android.opengl.*;
import android.os.*;
import android.util.Log;
import android.view.*;
import android.widget.LinearLayout;

/** For tests/tutup.sh: an app that draws all the time in three ways (the views, a canvas of its own thread, OpenGL), counts its beats and timers and plays silence.
 *  A key says how far all of that is, and what happens to the activity is said too. */
public final class Tutup extends Activity {
    private volatile int beats, draws, paints, swaps, ticks, written;
    private volatile boolean over;
    private AudioTrack track;
    private GLSurfaceView gl;

    private static void say(String s) { Log.i("Tutup", s); }
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        say("create " + (b == null ? "new" : "kept"));
        final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        final View dots = new View(this) {
            @Override protected void onDraw(Canvas c) {
                draws++;
                long t = SystemClock.uptimeMillis();
                for (int i = 0; i < 300; i++) { p.setColor(0xff000000 | i * 54321); c.drawCircle((i * 37 + t / 5) % getWidth(), (i * 91) % getHeight(), 20, p); }
            }
        };
        Choreographer.getInstance().postFrameCallback(new Choreographer.FrameCallback() {
            @Override public void doFrame(long n) { beats++; dots.invalidate(); Choreographer.getInstance().postFrameCallback(this); }
        });
        final Handler h = new Handler();
        h.postDelayed(new Runnable() { @Override public void run() { ticks++; h.postDelayed(this, 100); } }, 100);
        SurfaceView own = new SurfaceView(this);
        own.getHolder().addCallback(new SurfaceHolder.Callback() {
            @Override public void surfaceCreated(SurfaceHolder s) {
                new Thread(() -> {
                    while (!over) {
                        Canvas c = s.getSurface().isValid() ? s.lockCanvas() : null;
                        if (c == null) { SystemClock.sleep(50); continue; }
                        c.drawColor(0xff000000 | paints * 7);
                        s.unlockCanvasAndPost(c);
                        paints++;
                    }
                }, "paint").start();
            }
            @Override public void surfaceChanged(SurfaceHolder s, int f, int w, int hh) { }
            @Override public void surfaceDestroyed(SurfaceHolder s) { }
        });
        gl = new GLSurfaceView(this);
        gl.setEGLContextClientVersion(2);
        gl.setRenderer(new GLSurfaceView.Renderer() {
            @Override public void onSurfaceCreated(javax.microedition.khronos.opengles.GL10 g, javax.microedition.khronos.egl.EGLConfig c) { }
            @Override public void onSurfaceChanged(javax.microedition.khronos.opengles.GL10 g, int w, int hh) { }
            @Override public void onDrawFrame(javax.microedition.khronos.opengles.GL10 g) { GLES20.glClearColor((swaps & 63) / 63f, 0.3f, 0.6f, 1); GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT); swaps++; }
        });
        LinearLayout l = new LinearLayout(this);
        l.setOrientation(LinearLayout.VERTICAL);
        for (View v : new View[] { dots, own, gl }) l.addView(v, new LinearLayout.LayoutParams(-1, 0, 1));
        setContentView(l);
        int rate = 48000, min = AudioTrack.getMinBufferSize(rate, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT);
        track = new AudioTrack(AudioManager.STREAM_MUSIC, rate, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT, Math.max(min, 9600), AudioTrack.MODE_STREAM);
        if (!getIntent().getBooleanExtra("quiet", false)) {
            track.play();
            new Thread(() -> { short[] s = new short[960]; while (!over) { int n = track.write(s, 0, s.length); if (n > 0) written += n / 48; else SystemClock.sleep(20); } }, "sound").start();
        }
    }
    @Override public boolean onKeyDown(int k, KeyEvent e) {
        if (k == KeyEvent.KEYCODE_F2) {
            android.media.session.MediaSession m = new android.media.session.MediaSession(this, "tutup");
            m.setActive(true);
            m.setPlaybackState(new android.media.session.PlaybackState.Builder().setState(android.media.session.PlaybackState.STATE_PLAYING, 0, 1).build());
            say("playing");
            return true;
        }
        if (k != KeyEvent.KEYCODE_F1) return super.onKeyDown(k, e);
        say("at " + SystemClock.uptimeMillis() + " beats " + beats + " draws " + draws + " paints " + paints + " swaps " + swaps + " ticks " + ticks + " sound " + written);
        return true;
    }
    @Override protected void onStart() { super.onStart(); say("start"); }
    @Override protected void onResume() { super.onResume(); gl.onResume(); say("resume"); }
    @Override protected void onPause() { super.onPause(); gl.onPause(); say("pause"); }
    @Override protected void onStop() { super.onStop(); say("stop"); }
    @Override protected void onDestroy() { super.onDestroy(); over = true; say("destroy"); }
}
