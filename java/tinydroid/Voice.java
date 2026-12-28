package tinydroid;

import android.app.Activity;
import android.content.*;
import android.graphics.*;
import android.graphics.drawable.GradientDrawable;
import android.media.MediaRecorder;
import android.net.Uri;
import android.os.*;
import android.provider.MediaStore;
import android.text.format.DateUtils;
import android.view.*;
import android.widget.*;
import java.io.*;

import static tinydroid.Sys.tr;

/** Records what somebody says, for apps that ask with MediaStore.Audio.Media.RECORD_SOUND_ACTION: they need no permission of their own for it. The sound is in the folder for music afterwards. */
public final class Voice extends Activity {
    private static final File FILE = new File("/data/system/voice.m4a");
    private MediaRecorder rec; private boolean there; private long since;
    private TextView time; private View loud; private Button go, done; private float level;
    private final Handler h = new Handler(Looper.getMainLooper());
    private int dp(float v) { return Math.round(v * getResources().getDisplayMetrics().density); }
    private Button button(String s, Runnable r) { Button b = new Button(this, null, android.R.attr.borderlessButtonStyle); b.setText(s); b.setTextColor(0xff1a73e8); b.setOnClickListener(v -> r.run()); return b; }

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        setResult(RESULT_CANCELED); setFinishOnTouchOutside(false);
        FrameLayout root = new FrameLayout(this); root.setBackgroundColor(0x99000000);
        LinearLayout card = new LinearLayout(this), foot = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL); card.setPadding(dp(24), dp(20), dp(12), dp(8)); card.setClickable(true);
        GradientDrawable g = new GradientDrawable(); g.setColor(-1); g.setCornerRadius(dp(8)); card.setBackground(g);
        TextView title = new TextView(this); title.setText(tr("Voice recorder")); title.setTextSize(20); title.setTextColor(0xde000000); card.addView(title);
        time = new TextView(this); time.setTextSize(40); time.setTextColor(0xde000000); time.setText(DateUtils.formatElapsedTime(0)); time.setPadding(0, dp(20), 0, dp(12)); card.addView(time);
        loud = new View(this) { private final Paint p = new Paint(); @Override protected void onDraw(Canvas c) { p.setColor(0x1f000000); c.drawRect(0, 0, getWidth(), getHeight(), p); p.setColor(0xffd93025); float w = getWidth() * level; if (getLayoutDirection() == LAYOUT_DIRECTION_RTL) c.drawRect(getWidth() - w, 0, getWidth(), getHeight(), p); else c.drawRect(0, 0, w, getHeight(), p); } };
        LinearLayout.LayoutParams l = new LinearLayout.LayoutParams(-1, dp(4)); l.setMarginEnd(dp(12)); card.addView(loud, l);
        foot.setGravity(Gravity.END); foot.setPadding(0, dp(16), 0, 0);
        foot.addView(button(tr("Cancel"), this::finish)); foot.addView(go = button(tr("Record"), () -> { if (rec == null) begin(); else end(); })); foot.addView(done = button(tr("Done"), this::give)); done.setEnabled(false); done.setAlpha(0.4f);
        card.addView(foot);
        FrameLayout.LayoutParams at = new FrameLayout.LayoutParams(-1, -2, Gravity.CENTER); at.setMargins(dp(24), 0, dp(24), 0); root.addView(card, at);
        setContentView(root);
    }
    private void begin() {
        MediaRecorder m = new MediaRecorder();
        // somebody has opened this page to record, and the browser asks as well
        Mic.ours.set(true);
        try {
            m.setAudioSource(MediaRecorder.AudioSource.MIC); m.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4); m.setAudioEncoder(MediaRecorder.AudioEncoder.AAC);
            m.setAudioSamplingRate(44100); m.setAudioEncodingBitRate(96000); m.setOutputFile(FILE.getPath());
            long most = getIntent().getLongExtra(MediaStore.Audio.Media.EXTRA_MAX_BYTES, 0); if (most > 1024) m.setMaxFileSize(most);
            m.setOnInfoListener((x, what, extra) -> { if (x == rec && what == MediaRecorder.MEDIA_RECORDER_INFO_MAX_FILESIZE_REACHED) end(); });
            m.prepare(); m.start();
        } catch (IOException | RuntimeException e) { android.util.Log.w("tinydroid", "record", e); m.release(); Store.toast(tr("The microphone can't be used")); return; } finally { Mic.ours.remove(); }
        rec = m; there = false; since = SystemClock.elapsedRealtime(); state(); beat();
    }
    private void state() { go.setText(rec != null ? tr("Stop") : tr("Record")); done.setEnabled(there); done.setAlpha(there ? 1 : 0.4f); getWindow().getDecorView().setKeepScreenOn(rec != null); }
    private void beat() {
        if (rec == null) { level = 0; loud.invalidate(); return; }
        time.setText(DateUtils.formatElapsedTime((SystemClock.elapsedRealtime() - since) / 1000));
        // half the way is a tenth of what is possible
        level = (float) Math.sqrt(Math.sqrt(rec.getMaxAmplitude() / 32767f)); loud.invalidate(); h.postDelayed(this::beat, 100);
    }
    private void end() { if (rec == null) return; try { rec.stop(); there = true; } catch (RuntimeException e) { there = false; } rec.release(); rec = null; state(); }
    private void give() {
        ContentResolver r = getContentResolver(); ContentValues v = new ContentValues();
        v.put(MediaStore.MediaColumns.DISPLAY_NAME, tr("Recording") + " " + new java.text.SimpleDateFormat("yyyy-MM-dd HH-mm-ss", java.util.Locale.ROOT).format(new java.util.Date()) + ".m4a");
        v.put(MediaStore.MediaColumns.MIME_TYPE, "audio/mp4"); v.put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_MUSIC + "/Recordings"); v.put(MediaStore.MediaColumns.IS_PENDING, 1);
        try {
            Uri u = r.insert(MediaStore.Audio.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY), v);
            try (InputStream i = new FileInputStream(FILE); OutputStream o = r.openOutputStream(u)) { Store.copy(i, o); }
            v.clear(); v.put(MediaStore.MediaColumns.IS_PENDING, 0); r.update(u, v, null, null);
            setResult(RESULT_OK, new Intent().setDataAndType(u, "audio/mp4").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)); finish();
        } catch (IOException | RuntimeException e) { android.util.Log.w("tinydroid", "record", e); Store.toast(tr("The recording can't be saved")); }
    }
    @Override protected void onPause() { super.onPause(); end(); }
    @Override protected void onDestroy() { super.onDestroy(); end(); FILE.delete(); }
}
