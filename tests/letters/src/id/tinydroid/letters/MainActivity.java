package id.tinydroid.letters;

import android.app.Activity;
import android.graphics.Paint;
import android.os.Bundle;
import android.util.Log;
import android.widget.LinearLayout;
import android.widget.TextView;

/** One page with what the fonts of the computer have to draw: emoji of all kinds, and a word in each script. The log says how wide each is and what is missing. */
public class MainActivity extends Activity {
    static final String[][] EMOJI = {
        {"plain", "😀", "🐘", "🍜", "🚗", "❤️", "☀️", "⌚", "©️", "♂️"},
        {"skin", "👍", "👍🏻", "👍🏽", "👍🏿", "🧑🏾‍💻", "🏃🏽‍♀️", "☝🏼", "✌🏿"},
        {"people", "👨‍👩‍👧‍👦", "👩‍❤️‍👨", "👩🏻‍🤝‍👨🏿", "🧑🏿‍❤️‍💋‍🧑🏻", "🤝🏽", "🚶‍➡️", "🏴‍☠️", "🏳️‍🌈"},
        {"flags", "🇮🇩", "🇲🇾", "🇯🇵", "🇧🇷", "🇿🇦", "🏴󠁧󠁢󠁥󠁮󠁧󠁿", "🏴󠁧󠁢󠁳󠁣󠁴󠁿"},
        {"keys", "1️⃣", "0️⃣", "#️⃣", "*️⃣", "🔟"},
    };
    static final String[][] SCRIPTS = {
        {"Arabic", "العربية"}, {"Hebrew", "עִבְרִית"}, {"Thai", "ภาษาไทย ที่นี่"}, {"Lao", "ພາສາລາວ"}, {"Khmer", "ភាសាខ្មែរ"}, {"Burmese", "မြန်မာဘာသာ"}, {"Ethiopic", "አማርኛ"},
        {"Devanagari", "हिन्दी क्षि"}, {"Bengali", "বাংলা ক্ষি"}, {"Gurmukhi", "ਪੰਜਾਬੀ"}, {"Gujarati", "ગુજરાતી"}, {"Oriya", "ଓଡ଼ିଆ"}, {"Tamil", "தமிழ் கொ"}, {"Telugu", "తెలుగు"}, {"Kannada", "ಕನ್ನಡ"}, {"Malayalam", "മലയാളം ക്ഷ കൊ"}, {"Sinhala", "සිංහල ශ්‍රී"},
        {"Armenian", "Հայերեն"}, {"Georgian", "ქართული"}, {"Tibetan", "བོད་སྐད།"}, {"Mongolian", "ᠮᠣᠩᠭᠣᠯ"}, {"Cherokee", "ᏣᎳᎩ"}, {"Inuktitut", "ᐃᓄᒃᑎᑐᑦ"}, {"Syriac", "ܣܘܪܝܝܐ"}, {"Javanese", "ꦗꦮ"}, {"Yi", "ꆈꌠꉙ"}, {"N'Ko", "ߒߞߏ"},
        {"Chinese", "中文字體"}, {"Japanese", "日本語 かな"}, {"Korean", "한국어"}, {"signs", "☎︎ ♥︎ ✈︎ → ∑ ⌘ ☃︎"},
    };
    private final Paint p = new Paint();
    private final StringBuilder missing = new StringBuilder();
    private int all;

    private boolean has(String s) { return p.hasGlyph(s); }
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        p.setTextSize(100);
        LinearLayout l = new LinearLayout(this);
        l.setOrientation(LinearLayout.VERTICAL);
        l.setPadding(16, 40, 16, 0);
        for (String[] r : EMOJI) {
            StringBuilder s = new StringBuilder(), n = new StringBuilder();
            for (int i = 1; i < r.length; i++) { s.append(r[i]).append(' '); n.append(' ').append(Math.round(p.measureText(r[i]))); all++; if (!has(r[i])) missing.append(' ').append(r[0]).append(i); }
            Log.i("Letters", r[0] + ":" + n);
            add(l, s.toString(), 26);
        }
        // the same without a colour, between letters, from right to left, large and small
        add(l, "text ❤︎ ☀︎ ✈︎ 1 # ©, picture ❤️ ☀️ ✈️", 16);
        add(l, "g😀g Ág👍🏽 אב👨‍👩‍👧ג", 40);
        add(l, "small 😀👍🏽👨‍👩‍👧🇮🇩1️⃣ 🐘‍🍜 🇽🇽 🇮", 11);
        StringBuilder s = new StringBuilder();
        for (String[] r : SCRIPTS) {
            // each letter by itself, but for those that nobody sees or that sit on others
            for (int i = 0, c; i < r[1].length(); i += Character.charCount(c)) { c = r[1].codePointAt(i); if (Character.isLetter(c) && !has(new String(Character.toChars(c)))) { missing.append(' ').append(r[0]); break; } }
            all++;
            Log.i("Letters", r[0] + ": " + Math.round(p.measureText(r[1])));
            s.append(r[0]).append(' ').append(r[1]).append("   ");
        }
        add(l, s.toString(), 15);
        setContentView(l);
        Log.i("Letters", all + " looked at, missing:" + (missing.length() == 0 ? " none" : missing.toString()));
    }
    private void add(LinearLayout l, String s, int size) { TextView t = new TextView(this); t.setText(s); t.setTextSize(size); t.setTextColor(0xff202020); t.setBackgroundColor(l.getChildCount() % 2 == 0 ? 0xfff4f4f4 : 0xffe8eef8); l.addView(t); }
}
