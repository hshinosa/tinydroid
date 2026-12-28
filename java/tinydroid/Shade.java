package tinydroid;

import android.app.*;
import android.content.*;
import android.content.res.ColorStateList;
import android.graphics.*;
import android.graphics.drawable.*;
import android.os.*;
import android.util.Log;
import android.view.*;
import android.widget.*;
import java.util.List;

import static tinydroid.Sys.tr;

/** The notifications of all apps, pulled down from the status bar (core/src/machine.rs). A window and not an activity: what lies below goes on, as on a phone. */
final class Shade {
    private static Shade now;
    private final Context c = new ContextThemeWrapper(Boot.thread.getApplication(), android.R.style.Theme_DeviceDefault_Light);
    private final WindowManager w = c.getSystemService(WindowManager.class);
    private final LinearLayout l = new LinearLayout(c);
    private final FrameLayout all = new FrameLayout(c) {
        @Override public boolean dispatchKeyEvent(KeyEvent e) { if (e.getKeyCode() == KeyEvent.KEYCODE_BACK) { if (e.getAction() == KeyEvent.ACTION_UP) shut(); return true; } return super.dispatchKeyEvent(e); }
    };
    private int dp(float v) { return Math.round(v * c.getResources().getDisplayMetrics().density); }

    static void open() { if (now != null) { shut(); return; } if (Notes.shown().isEmpty()) return; now = new Shade(); }
    static void shut() { Shade s = now; now = null; if (s != null) s.w.removeView(s.all); }
    /** Some have come or gone */
    static void changed() { if (now == null) return; if (Notes.shown().isEmpty()) shut(); else now.fill(); }

    private Shade() {
        all.setBackgroundColor(0x99000000);
        all.setOnClickListener(v -> shut());
        l.setOrientation(LinearLayout.VERTICAL); l.setPadding(dp(8), dp(28), dp(8), dp(16));
        ScrollView s = new ScrollView(c);
        s.addView(l);
        all.addView(s, new FrameLayout.LayoutParams(-1, -2));
        fill();
        WindowManager.LayoutParams p = new WindowManager.LayoutParams(-1, -1, WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY, WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN | WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS, PixelFormat.TRANSLUCENT);
        p.setTitle("Shade");
        w.addView(all, p);
    }
    private void fill() {
        l.removeAllViews();
        List<Notes.Note> n = Notes.shown();
        boolean clear = false;
        // the newest one comes first
        for (int i = n.size() - 1; i >= 0; i--) {
            Notes.Note s = n.get(i);
            clear |= s.clears();
            FrameLayout f = new FrameLayout(c);
            GradientDrawable g = new GradientDrawable(); g.setColor(Color.WHITE); g.setCornerRadius(dp(14));
            f.setBackground(g); f.setClipToOutline(true);
            f.setForeground(new RippleDrawable(ColorStateList.valueOf(0x22000000), null, new ColorDrawable(-1)));
            try { f.addView(look(s).apply(c, f, (v, p, r) -> act(s, v, p, r))); } catch (RuntimeException e) { Log.w("tinydroid", "notification: " + e); TextView t = new TextView(c); t.setText(String.valueOf(s.n().extras.getCharSequence(Notification.EXTRA_TITLE))); t.setPadding(dp(16), dp(16), dp(16), dp(16)); f.addView(t); }
            f.setOnClickListener(v -> Notes.tap(s));
            LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(-1, -2); p.bottomMargin = dp(8);
            l.addView(f, p);
        }
        if (!clear) return;
        TextView t = new TextView(c);
        t.setText(tr("Clear all")); t.setTextColor(Color.WHITE); t.setTextSize(14); t.setPadding(dp(16), dp(10), dp(16), dp(10)); t.setTypeface(Typeface.create("sans-serif-medium", 0));
        t.setOnClickListener(v -> { List<Notes.Note> l = Notes.shown(); /* (an app that hears of it is there again) */ l.removeIf(s -> !s.clears()); for (Notes.Note s : l) Notes.sweep(s); shut(); });
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(-2, -2); p.gravity = Gravity.END;
        l.addView(t, p);
    }
    /** What the app has made itself, or what the platform makes out of title, text, style and buttons */
    private RemoteViews look(Notes.Note s) {
        Notification n = s.n();
        Icon i = n.getSmallIcon();
        // the app that is open may not know of the other one, and the icon is looked for in its name
        if (i != null && i.getType() == Icon.TYPE_RESOURCE && !s.pkg().equals(Pm.get().app.packageName)) try {
            Drawable d = c.createApplicationContext(Pm.get().load(s.pkg()).applicationInfo, Context.CONTEXT_RESTRICTED).getDrawable(i.getResId());
            Bitmap b = Bitmap.createBitmap(dp(24), dp(24), Bitmap.Config.ARGB_8888);
            d.setBounds(0, 0, dp(24), dp(24)); d.draw(new Canvas(b));
            n = n.clone(); n.setSmallIcon(Icon.createWithBitmap(b));
        } catch (android.content.pm.PackageManager.NameNotFoundException | RuntimeException e) { Log.w("tinydroid", "icon of a notification: " + e); }
        Notification.Builder b = Notification.Builder.recoverBuilder(c, n);
        RemoteViews r = n.bigContentView != null ? n.bigContentView : b.createBigContentView();
        return r != null ? r : n.contentView != null ? n.contentView : b.createContentView();
    }
    /** A button. One that wants an answer gets a line to write it. */
    private boolean act(Notes.Note s, View v, PendingIntent p, RemoteViews.RemoteResponse r) {
        Object o = v.getTag(com.android.internal.R.id.remote_input_tag);
        RemoteInput[] want = o instanceof RemoteInput[] ? (RemoteInput[]) o : null;
        RemoteInput in = Notes.free(want);
        if (in == null) {
            // (what the app has drawn itself may have others than those)
            Notification.Action[] l = s.n().actions;
            for (int i = 0; l != null && i < l.length; i++) if (p.equals(l[i].actionIntent)) { Notes.press(s, i, null); return true; }
            if (p.isActivity()) shut();
            return RemoteViews.startPendingIntent(v, p, r.getLaunchOptions(v));
        }
        LinearLayout line = new LinearLayout(c);
        EditText e = new EditText(c);
        e.setSingleLine(); e.setHint(in.getLabel()); line.addView(e, new LinearLayout.LayoutParams(0, -2, 1));
        Button b = new Button(c, null, android.R.attr.borderlessButtonStyle);
        b.setText(tr("Send")); line.addView(b);
        b.setOnClickListener(x -> { Notes.send(p, Notes.answer(want, e.getText().toString())); fill(); });
        ViewGroup f = null;
        for (ViewParent q = v.getParent(); q != l && q instanceof ViewGroup; q = q.getParent()) f = (ViewGroup) q;
        line.setBackgroundColor(Color.WHITE); line.setPadding(dp(12), 0, dp(4), 0); line.setClickable(true);
        f.addView(line, new FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM));
        e.requestFocus();
        return true;
    }
}
