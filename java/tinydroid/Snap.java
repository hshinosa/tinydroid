package tinydroid;

import android.app.Activity;
import android.content.*;
import android.content.res.Configuration;
import android.graphics.*;
import android.graphics.drawable.*;
import android.hardware.Camera;
import android.media.*;
import android.net.Uri;
import android.os.*;
import android.provider.MediaStore;
import android.text.format.DateUtils;
import android.view.*;
import android.widget.*;
import java.io.*;
import java.text.SimpleDateFormat;
import java.util.*;

import static tinydroid.Sys.tr;

/** The camera app for those that ask for a photo or a video (MediaStore.ACTION_IMAGE_CAPTURE, ACTION_VIDEO_CAPTURE), and for those that only want to open one: that one keeps what it has taken. */
@SuppressWarnings("deprecation")
public final class Snap extends Activity implements TextureView.SurfaceTextureListener {
    private static final int W = 1280, H = 720;
    private Camera cam; private int id;
    private TextureView view; private ImageView still;
    private LinearLayout foot; private boolean keeps, waits;
    private byte[] photo; private int turn;
    /** A video while it is taken, and when it is there (`taken`) */
    private static final File FILM = new File("/data/system/film.mp4");
    private boolean films, taken; private MediaRecorder rec; private long since; private TextView time;
    private final Handler h = new Handler(Looper.getMainLooper());

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        setResult(RESULT_CANCELED);
        String a = String.valueOf(getIntent().getAction());
        films = a.equals(MediaStore.ACTION_VIDEO_CAPTURE) || a.equals(MediaStore.INTENT_ACTION_VIDEO_CAMERA);
        keeps = !a.equals(MediaStore.ACTION_VIDEO_CAPTURE) && !a.equals(MediaStore.ACTION_IMAGE_CAPTURE) && !a.equals(MediaStore.ACTION_IMAGE_CAPTURE_SECURE);
        id = b != null ? b.getInt("id") : getIntent().getIntExtra("android.intent.extras.CAMERA_FACING", 0) == 1 ? Eye.FRONT : Eye.BACK;
        getWindow().setStatusBarColor(0xff000000); getWindow().setNavigationBarColor(0xff000000);
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL); root.setBackgroundColor(0xff000000); root.setFitsSystemWindows(true);
        // as large as fits, with the proportions of the picture the way the device is held
        FrameLayout f = new FrameLayout(this) {
            @Override protected void onLayout(boolean c, int l, int t, int r, int b) {
                int w = r - l, h = b - t, x = held() % 180 == 0 ? H : W, y = W + H - x;
                int vw = Math.min(w, h * x / y), vh = Math.min(h, w * y / x);
                for (int i = 0; i < getChildCount(); i++) { View v = getChildAt(i); v.measure(MeasureSpec.makeMeasureSpec(vw, MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(vh, MeasureSpec.EXACTLY)); v.layout((w - vw) / 2, (h - vh) / 2, (w + vw) / 2, (h + vh) / 2); }
            }
        };
        view = new TextureView(this); view.setSurfaceTextureListener(this); f.addView(view);
        still = new ImageView(this); still.setVisibility(View.GONE); f.addView(still);
        root.addView(f, new LinearLayout.LayoutParams(-1, 0, 1));
        foot = new LinearLayout(this); foot.setGravity(Gravity.CENTER_VERTICAL);
        root.addView(foot, new LinearLayout.LayoutParams(-1, dp(96)));
        setContentView(root);
        buttons();
    }
    private int dp(float v) { return Math.round(v * getResources().getDisplayMetrics().density); }
    private int held() { return getWindowManager().getDefaultDisplay().getRotation() * 90; }
    private void text(String t, Runnable r) {
        Button x = new Button(this, null, android.R.attr.borderlessButtonStyle);
        x.setText(t); x.setTextColor(-1); x.setAllCaps(false); x.setOnClickListener(v -> r.run());
        foot.addView(x, new LinearLayout.LayoutParams(0, -2, 1));
    }
    private void buttons() {
        foot.removeAllViews();
        if (photo != null || taken) { text(tr("Try again"), () -> { photo = null; taken = false; FILM.delete(); still.setVisibility(View.GONE); still.setImageDrawable(null); buttons(); start(); }); text(films ? tr("Use this video") : tr("Use this photo"), this::done); return; }
        if (rec == null) text(tr("Cancel"), this::finish);
        else { time = new TextView(this); time.setTextColor(-1); time.setTextSize(18); time.setGravity(Gravity.CENTER); foot.addView(time, new LinearLayout.LayoutParams(0, -2, 1)); }
        View s = new View(this);
        GradientDrawable ring = new GradientDrawable(), dot = new GradientDrawable();
        ring.setShape(GradientDrawable.OVAL); ring.setStroke(dp(4), -1); if (rec == null) dot.setShape(GradientDrawable.OVAL); else dot.setCornerRadius(dp(4)); dot.setColor(films ? 0xffd93025 : -1);
        s.setBackground(new LayerDrawable(new Drawable[] { ring, new InsetDrawable(dot, dp(rec == null ? 8 : 22)) }));
        s.setContentDescription(!films ? tr("Take a photo") : rec == null ? tr("Record a video") : tr("Stop")); s.setOnClickListener(v -> { if (!films) press(); else if (rec == null) film(); else end(); });
        foot.addView(s, new LinearLayout.LayoutParams(dp(68), dp(68)));
        if (rec != null) foot.addView(new View(this), new LinearLayout.LayoutParams(0, 1, 1));
        else text(tr("Switch camera"), () -> { if (waits) return; id = 1 - id; stop(); start(); });
    }

    // ---- the camera ----
    @Override protected void onResume() { super.onResume(); start(); }
    @Override protected void onPause() { super.onPause(); end(); stop(); }
    @Override protected void onDestroy() { super.onDestroy(); if (films) FILM.delete(); }
    @Override protected void onSaveInstanceState(Bundle b) { super.onSaveInstanceState(b); b.putInt("id", id); }
    @Override public void onConfigurationChanged(Configuration c) { super.onConfigurationChanged(c); if (cam != null) cam.setDisplayOrientation(shown()); view.requestLayout(); }
    /** By how much the picture on the screen is turned: the one in front is a mirror, and turns the other way */
    private int shown() { return id == Eye.FRONT ? (360 - Eye.up(id)) % 360 : Eye.up(id); }
    private void stop() { if (cam != null) { cam.release(); cam = null; } waits = false; }
    private void start() {
        if (cam != null || photo != null || taken || isFinishing() || !isResumed() || !view.isAvailable()) return;
        // it is this page that opens it, not the app: that one needs no permission for a photo that somebody else takes
        Eye.page = Thread.currentThread();
        try { cam = Camera.open(id); } catch (RuntimeException e) { android.util.Log.w("tinydroid", "camera", e); Store.toast(tr("The camera can't be opened")); finish(); return; } finally { Eye.page = null; }
        // (what the browser has against it, Eye says)
        cam.setErrorCallback((e, c) -> { if (c == cam) { end(); stop(); } });
        try {
            Camera.Parameters p = cam.getParameters();
            p.setPreviewSize(W, H); p.setPictureSize(Eye.WIDE, Eye.HIGH); cam.setParameters(p);
            cam.setDisplayOrientation(shown()); cam.setPreviewTexture(view.getSurfaceTexture()); cam.startPreview();
        } catch (IOException | RuntimeException e) { android.util.Log.w("tinydroid", "camera", e); stop(); }
    }
    @Override public void onSurfaceTextureAvailable(SurfaceTexture s, int w, int h) { start(); }
    @Override public void onSurfaceTextureSizeChanged(SurfaceTexture s, int w, int h) { }
    @Override public boolean onSurfaceTextureDestroyed(SurfaceTexture s) { stop(); return true; }
    @Override public void onSurfaceTextureUpdated(SurfaceTexture s) { }

    private void press() {
        if (cam == null || waits) { start(); return; }
        waits = true;
        int up = Eye.up(id);
        Camera.Parameters p = cam.getParameters(); p.setRotation(up); cam.setParameters(p);
        cam.takePicture(null, null, (d, c) -> {
            if (c != cam) return;
            photo = d; turn = up;
            stop();
            if (keeps) { keep(); photo = null; start(); return; }
            still.setImageBitmap(small(1280 * 720)); still.setVisibility(View.VISIBLE);
            buttons();
        });
    }
    /** The photo with at most so many points, upright */
    private Bitmap small(int most) {
        BitmapFactory.Options o = new BitmapFactory.Options(); o.inSampleSize = 1;
        while (Eye.WIDE * Eye.HIGH / (o.inSampleSize * o.inSampleSize) > most) o.inSampleSize *= 2;
        Bitmap b = BitmapFactory.decodeByteArray(photo, 0, photo.length, o);
        Matrix m = new Matrix(); m.postRotate(turn);
        return Bitmap.createBitmap(b, 0, 0, b.getWidth(), b.getHeight(), m, true);
    }

    // ---- videos ----
    private void film() {
        if (cam == null) { start(); return; }
        if (!film(true)) { Store.toast(tr("The microphone can't be used")); if (!film(false)) { Store.toast(tr("The video can't be saved")); return; } }
        since = SystemClock.elapsedRealtime(); getWindow().getDecorView().setKeepScreenOn(true); buttons(); beat();
    }
    /** @param loud with sound */
    private boolean film(boolean loud) {
        MediaRecorder m = new MediaRecorder();
        // somebody has opened this page to film, and the browser asks as well
        Mic.ours.set(true); Eye.page = Thread.currentThread();
        try {
            boolean small = getIntent().getIntExtra(MediaStore.EXTRA_VIDEO_QUALITY, 1) == 0; long most = getIntent().getLongExtra(MediaStore.EXTRA_SIZE_LIMIT, 0); int s = getIntent().getIntExtra(MediaStore.EXTRA_DURATION_LIMIT, 0);
            cam.unlock(); m.setCamera(cam);
            if (loud) m.setAudioSource(MediaRecorder.AudioSource.CAMCORDER);
            m.setVideoSource(MediaRecorder.VideoSource.CAMERA); m.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4);
            m.setVideoSize(small ? 640 : W, small ? 480 : H); m.setVideoFrameRate(30); m.setVideoEncodingBitRate(small ? 1000000 : 6000000); m.setVideoEncoder(MediaRecorder.VideoEncoder.H264);
            if (loud) { m.setAudioSamplingRate(48000); m.setAudioEncodingBitRate(small ? 48000 : 96000); m.setAudioEncoder(MediaRecorder.AudioEncoder.AAC); }
            m.setOrientationHint(Eye.up(id)); m.setOutputFile(FILM.getPath());
            if (s > 0) m.setMaxDuration(s * 1000);
            if (most > 1024) m.setMaxFileSize(most);
            m.setOnInfoListener((x, what, extra) -> { if (x == rec && (what == MediaRecorder.MEDIA_RECORDER_INFO_MAX_DURATION_REACHED || what == MediaRecorder.MEDIA_RECORDER_INFO_MAX_FILESIZE_REACHED)) end(); });
            m.setOnErrorListener((x, what, extra) -> { if (x == rec) end(); });
            m.prepare(); m.start();
        } catch (IOException | RuntimeException e) { android.util.Log.w("tinydroid", "video", e); m.release(); return false; } finally { Mic.ours.remove(); Eye.page = null; }
        rec = m;
        return true;
    }
    private void beat() { if (rec == null) return; time.setText(DateUtils.formatElapsedTime((SystemClock.elapsedRealtime() - since) / 1000)); h.postDelayed(this::beat, 200); }
    private void end() {
        if (rec == null) return;
        MediaRecorder m = rec; rec = null;
        getWindow().getDecorView().setKeepScreenOn(false);
        // (whoever presses twice at once has recorded nothing, and that is no file)
        try { m.stop(); taken = true; } catch (RuntimeException e) { android.util.Log.w("tinydroid", "video", e); FILM.delete(); }
        m.release();
        if (taken && keeps) { Uri u = film(null); if (u != null) Store.toast(tr("Saved: {0}", name)); taken = false; FILM.delete(); }
        if (taken) {
            stop();
            try (MediaMetadataRetriever r = new MediaMetadataRetriever()) { r.setDataSource(FILM.getPath()); still.setImageBitmap(r.getFrameAtTime(0)); } catch (RuntimeException e) { android.util.Log.w("tinydroid", "video", e); }
            still.setVisibility(View.VISIBLE);
        }
        buttons();
    }
    private String name;
    /** The video goes there, or where videos of a camera are if nobody has said where. Null: it does not. */
    private Uri film(Uri to) {
        ContentResolver r = getContentResolver(); ContentValues v = new ContentValues(); Uri u = to;
        try {
            if (u == null) {
                name = new SimpleDateFormat("'VID'_yyyyMMdd_HHmmss", Locale.US).format(new Date()) + ".mp4";
                v.put("_display_name", name); v.put("mime_type", "video/mp4"); v.put("relative_path", "DCIM/Camera"); v.put("is_pending", 1);
                u = r.insert(MediaStore.Video.Media.EXTERNAL_CONTENT_URI, v);
            }
            try (InputStream i = new FileInputStream(FILM); OutputStream o = r.openOutputStream(u, "wt")) { Store.copy(i, o); }
            if (to == null) { v.clear(); v.put("is_pending", 0); r.update(u, v, null, null); }
            return u;
        } catch (IOException | RuntimeException e) { android.util.Log.w("tinydroid", "video", e); Store.toast(tr("The video can't be saved")); if (to == null && u != null) r.delete(u, null, null); return null; }
    }
    private void done() {
        Uri to = getIntent().getParcelableExtra(MediaStore.EXTRA_OUTPUT);
        if (films) {
            Uri u = film(to); if (u == null) return;
            setResult(RESULT_OK, new Intent().setDataAndType(u, "video/mp4").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)); finish(); return;
        }
        if (to == null) setResult(RESULT_OK, new Intent("inline-data").putExtra("data", small(50 << 10)));
        else {
            try (OutputStream s = getContentResolver().openOutputStream(to, "wt")) { s.write(photo); } catch (IOException | RuntimeException e) { android.util.Log.w("tinydroid", "photo", e); Store.toast(tr("The picture can't be saved")); return; }
            setResult(RESULT_OK);
        }
        finish();
    }
    private void keep() {
        ContentValues v = new ContentValues();
        String n = new SimpleDateFormat("'IMG'_yyyyMMdd_HHmmss", Locale.US).format(new Date()) + ".jpg";
        v.put("_display_name", n); v.put("mime_type", "image/jpeg"); v.put("relative_path", "DCIM/Camera");
        try {
            Uri u = getContentResolver().insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, v);
            try (OutputStream s = getContentResolver().openOutputStream(u)) { s.write(photo); }
            Store.toast(tr("Saved: {0}", n));
        } catch (IOException | RuntimeException e) { android.util.Log.w("tinydroid", "photo", e); Store.toast(tr("The picture can't be saved")); }
    }
}
