package tinydroid;

import android.app.Activity;
import android.content.*;
import android.content.res.Configuration;
import android.graphics.*;
import android.graphics.drawable.*;
import android.hardware.Camera;
import android.net.Uri;
import android.os.Bundle;
import android.provider.MediaStore;
import android.view.*;
import android.widget.*;
import java.io.*;
import java.text.SimpleDateFormat;
import java.util.*;

import static tinydroid.Sys.tr;

/** The camera app for those that ask for a photo (MediaStore.ACTION_IMAGE_CAPTURE), and for those that only want to open one: that one keeps its photos. */
@SuppressWarnings("deprecation")
public final class Snap extends Activity implements TextureView.SurfaceTextureListener {
    private static final int W = 1280, H = 720;
    private Camera cam; private int id;
    private TextureView view; private ImageView still;
    private LinearLayout foot; private boolean keeps, waits;
    private byte[] photo; private int turn;

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        setResult(RESULT_CANCELED);
        String a = String.valueOf(getIntent().getAction());
        keeps = !a.equals(MediaStore.ACTION_IMAGE_CAPTURE) && !a.equals(MediaStore.ACTION_IMAGE_CAPTURE_SECURE);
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
        if (photo != null) { text(tr("Try again"), () -> { photo = null; still.setVisibility(View.GONE); still.setImageDrawable(null); buttons(); start(); }); text(tr("Use this photo"), this::done); return; }
        text(tr("Cancel"), this::finish);
        View s = new View(this);
        GradientDrawable ring = new GradientDrawable(), dot = new GradientDrawable();
        ring.setShape(GradientDrawable.OVAL); ring.setStroke(dp(4), -1); dot.setShape(GradientDrawable.OVAL); dot.setColor(-1);
        s.setBackground(new LayerDrawable(new Drawable[] { ring, new InsetDrawable(dot, dp(8)) }));
        s.setContentDescription(tr("Take a photo")); s.setOnClickListener(v -> press());
        foot.addView(s, new LinearLayout.LayoutParams(dp(68), dp(68)));
        text(tr("Switch camera"), () -> { if (waits) return; id = 1 - id; stop(); start(); });
    }

    // ---- the camera ----
    @Override protected void onResume() { super.onResume(); start(); }
    @Override protected void onPause() { super.onPause(); stop(); }
    @Override protected void onSaveInstanceState(Bundle b) { super.onSaveInstanceState(b); b.putInt("id", id); }
    @Override public void onConfigurationChanged(Configuration c) { super.onConfigurationChanged(c); if (cam != null) cam.setDisplayOrientation(shown()); view.requestLayout(); }
    /** By how much the picture on the screen is turned: the one in front is a mirror, and turns the other way */
    private int shown() { return id == Eye.FRONT ? (360 - Eye.up(id)) % 360 : Eye.up(id); }
    private void stop() { if (cam != null) { cam.release(); cam = null; } waits = false; }
    private void start() {
        if (cam != null || photo != null || isFinishing() || !isResumed() || !view.isAvailable()) return;
        // it is this page that opens it, not the app: that one needs no permission for a photo that somebody else takes
        Eye.page = Thread.currentThread();
        try { cam = Camera.open(id); } catch (RuntimeException e) { android.util.Log.w("tinydroid", "camera", e); Store.toast(tr("The camera can't be opened")); finish(); return; } finally { Eye.page = null; }
        // (what the browser has against it, Eye says)
        cam.setErrorCallback((e, c) -> { if (c == cam) stop(); });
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
    private void done() {
        Uri to = getIntent().getParcelableExtra(MediaStore.EXTRA_OUTPUT);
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
