package org.openfall;

import android.content.SharedPreferences;
import java.util.Arrays;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Locale;
import java.util.Map;
import java.util.Set;

// Cursor and drawing look settings stored in SharedPreferences("setup").
// Damaged or unknown values fall back to usual / usual / usual.
final class Look {
    static final String[] COLORS = {"usual", "orange", "blue", "green", "red", "purple", "teal", "yellow"};
    static final String[] COLOR_LABELS = {"Usual", "Orange", "Blue", "Green", "Red", "Purple", "Teal", "Yellow"};
    static final int[] COLOR_ARGB = {0xFFFF7A45, 0xFFFF7A45, 0xFF1D64E8, 0xFF2ECC59, 0xFFD92D2D, 0xFF8A3FD6, 0xFF20C4B8, 0xFFF5C41E};
    static final int[] INK_ARGB = {0xFF000000, 0xFF111111, 0xFFFFFFFF, 0xFF111111, 0xFFFFFFFF, 0xFFFFFFFF, 0xFF111111, 0xFF111111};

    static final String[] SIZES = {"small", "usual", "large"};
    static final String[] SIZE_LABELS = {"Small", "Usual", "Large"};
    static final float[] SIZE_SP = {13f, 16f, 20f};

    static final String[] SPEEDS = {"calm", "usual", "fast"};
    static final String[] SPEED_LABELS = {"Calm", "Usual", "Fast"};
    static final double[] SPEED_FACTOR = {1.8, 1.0, 0.45};

    final String color;
    final String size;
    final String speed;

    Look(String color, String size, String speed) {
        this.color = indexOf(COLORS, color) >= 0 ? color : "usual";
        this.size = indexOf(SIZES, size) >= 0 ? size : "usual";
        this.speed = indexOf(SPEEDS, speed) >= 0 ? speed : "usual";
    }

    static Look load(SharedPreferences prefs) {
        if (prefs == null) return new Look("usual", "usual", "usual");
        return new Look(
            prefs.getString("look_color", "usual"),
            prefs.getString("look_size", "usual"),
            prefs.getString("look_speed", "usual")
        );
    }

    void save(SharedPreferences prefs) {
        if (prefs == null) return;
        prefs.edit()
            .putString("look_color", color)
            .putString("look_size", size)
            .putString("look_speed", speed)
            .apply();
    }

    int colorArgb() { return COLOR_ARGB[Math.max(0, indexOf(COLORS, color))]; }
    int inkArgb() { return INK_ARGB[Math.max(0, indexOf(COLORS, color))]; }
    float wordSp() { return SIZE_SP[Math.max(0, indexOf(SIZES, size))]; }
    double speedFactor() { return SPEED_FACTOR[Math.max(0, indexOf(SPEEDS, speed))]; }

    long flightMs(long baseMs, boolean hasLand) {
        long clamped = Math.max(30L, Math.min(2000L, baseMs));
        double factor = hasLand ? Math.min(1.0, speedFactor()) : speedFactor();
        long cap = hasLand ? clamped : 2000L;
        return Math.max(30L, Math.min(cap, Math.round(clamped * factor)));
    }

    static int parseColor(String name, int fallback) {
        if (name == null) return fallback;
        String s = name.trim().toLowerCase(Locale.ROOT);
        if (s.isEmpty()) return fallback;
        switch (s) {
            case "red": return 0xFFFF3B30;
            case "blue": return 0xFF297AFF;
            case "green": return 0xFF2ECC59;
            case "yellow": return 0xFFFFD60A;
            case "orange": return 0xFFFF9400;
            case "purple": return 0xFFB052DE;
            case "teal": return 0xFF20C4B8;
            case "pink": return 0xFFFF69B4;
            case "gray": case "grey": return 0xFF8F8F94;
            case "white": return 0xFFFFFFFF;
            case "black": return 0xFF0D0D0F;
            default:
                if (s.startsWith("#") && s.length() == 7) {
                    try { return 0xFF000000 | Integer.parseInt(s.substring(1), 16); }
                    catch (NumberFormatException ignored) {}
                }
                return fallback;
        }
    }

    private static int indexOf(String[] arr, String value) {
        if (value == null) return -1;
        String v = value.trim().toLowerCase(Locale.ROOT);
        for (int i = 0; i < arr.length; i++) if (arr[i].equals(v)) return i;
        return -1;
    }

    static final class Wish {
        final String kind; // "color" | "size" | "speed"
        final String value;
        Wish(String kind, String value) { this.kind = kind; this.value = value; }
        String reply() {
            if ("color".equals(kind)) return "Cursor and drawings are " + value + " now.";
            if ("size".equals(kind)) return "Screen words are " + value + " now.";
            return "Cursor speed is " + value + " now.";
        }
        Look applyTo(Look cur) {
            if ("color".equals(kind)) return new Look(value, cur.size, cur.speed);
            if ("size".equals(kind)) return new Look(cur.color, value, cur.speed);
            return new Look(cur.color, cur.size, value);
        }
    }

    private static final Set<String> POLITE = new HashSet<>(Arrays.asList(
        "please","now","the","a","an","hey","hi","ok","okay","can","could","would","will","you",
        "just","to","in","into","your","openfall","openfall's","openfalls","make","change","set","switch",
        "use","turn","be","bit","little","for","me","color","colour","size","speed","text","words",
        "of","on","screen","back","reset","down","up"
    ));
    private static final Set<String> FORBIDDEN = new HashSet<>(Arrays.asList(
        "draw","drawing","circle","arrow","box","line","underline","highlight","sketch","open",
        "close","delete","remove","click","move","point","search","find","take","write","edit",
        "save","what","why","how","explain","is","are","and","then","button","app","word","pages",
        "docs","chrome","safari","firefox","window"
    ));
    private static final Map<String, String> COLOR_MAP = new HashMap<>();
    private static final Map<String, String> SIZE_MAP = new HashMap<>();
    private static final Map<String, String> SPEED_MAP = new HashMap<>();
    static {
        COLOR_MAP.put("orange", "orange"); COLOR_MAP.put("blue", "blue"); COLOR_MAP.put("green", "green");
        COLOR_MAP.put("red", "red"); COLOR_MAP.put("purple", "purple"); COLOR_MAP.put("violet", "purple");
        COLOR_MAP.put("teal", "teal"); COLOR_MAP.put("cyan", "teal"); COLOR_MAP.put("turquoise", "teal");
        COLOR_MAP.put("yellow", "yellow"); COLOR_MAP.put("gold", "yellow");
        SIZE_MAP.put("small", "small"); SIZE_MAP.put("smaller", "small"); SIZE_MAP.put("tiny", "small");
        SIZE_MAP.put("medium", "usual");
        SIZE_MAP.put("large", "large"); SIZE_MAP.put("larger", "large"); SIZE_MAP.put("big", "large"); SIZE_MAP.put("bigger", "large");
        SPEED_MAP.put("calm", "calm"); SPEED_MAP.put("slow", "calm"); SPEED_MAP.put("slower", "calm"); SPEED_MAP.put("gentle", "calm");
        SPEED_MAP.put("fast", "fast"); SPEED_MAP.put("faster", "fast"); SPEED_MAP.put("quick", "fast"); SPEED_MAP.put("quicker", "fast");
    }

    static Wish wish(String text) {
        if (text == null) return null;
        String clean = text.toLowerCase(Locale.ROOT).replace('\u2019', '\'').replace('-', ' ');
        String[] raw = clean.split("[^\\p{L}\\p{N}']+");
        java.util.List<String> words = new java.util.ArrayList<>();
        for (String w : raw) if (!w.isEmpty()) words.add(w);
        if (words.isEmpty() || words.size() > 10) return null;
        if (words.size() == 2 && "notes".equals(words.get(1))) {
            String first = words.get(0);
            if ("bigger".equals(first) || "larger".equals(first)) return new Wish("size", "large");
            if ("smaller".equals(first)) return new Wish("size", "small");
            if ("normal".equals(first)) return new Wish("size", "usual");
            return null;
        }
        for (String w : words) if (FORBIDDEN.contains(w)) return null;
        boolean hasCursor = words.contains("cursor") || words.contains("pointer");
        boolean hasOwner = words.contains("your") || words.contains("openfall's") || words.contains("openfalls");
        boolean hasNotes = hasOwner && (words.contains("notes") || words.contains("labels") || words.contains("captions") || words.contains("drawings"));
        boolean hasNoteSize = hasOwner && words.contains("note") && words.contains("size") && !words.contains("in");
        boolean hasWords = hasOwner && (hasNoteSize || words.contains("words") || words.contains("text") || words.contains("labels") || words.contains("captions") || words.contains("notes"));
        if (!hasCursor && !hasNotes && !hasWords) return null;
        boolean hasSpeedWord = words.contains("speed");
        boolean hasSizeWord = words.contains("size");
        for (String w : words) {
            if (SPEED_MAP.containsKey(w)) hasSpeedWord = true;
            if (SIZE_MAP.containsKey(w)) hasSizeWord = true;
        }
        String foundColor = null, foundSize = null, foundSpeed = null;
        for (String w : words) {
            if (w.equals("cursor") || w.equals("pointer") || w.equals("notes") || w.equals("labels")
                || w.equals("captions") || w.equals("drawings") || (hasNoteSize && w.equals("note")) || POLITE.contains(w)) continue;
            if (w.equals("default") || w.equals("usual") || w.equals("normal")) {
                if (hasCursor && hasSpeedWord) foundSpeed = "usual";
                else if (hasWords && (hasSizeWord || !hasCursor)) foundSize = "usual";
                else if (hasCursor || hasNotes) foundColor = "usual";
                else return null;
                continue;
            }
            if ((hasCursor || hasNotes) && foundColor == null && COLOR_MAP.containsKey(w)) { foundColor = COLOR_MAP.get(w); continue; }
            if (hasWords && foundSize == null && SIZE_MAP.containsKey(w)) { foundSize = SIZE_MAP.get(w); continue; }
            if (hasCursor && foundSpeed == null && SPEED_MAP.containsKey(w)) { foundSpeed = SPEED_MAP.get(w); continue; }
            return null;
        }
        int n = (foundColor != null ? 1 : 0) + (foundSize != null ? 1 : 0) + (foundSpeed != null ? 1 : 0);
        if (n != 1) return null;
        if (foundColor != null) return new Wish("color", foundColor);
        if (foundSize != null) return new Wish("size", foundSize);
        return new Wish("speed", foundSpeed);
    }
}
