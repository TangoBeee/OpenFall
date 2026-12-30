package org.openfall;

import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityWindowInfo;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import org.json.JSONArray;
import org.json.JSONObject;

// Watches the app on screen for a condition from later.json using accessibility events.
// Looks are free and at most every few seconds. The chosen AI is asked only when new text stands still,
// at most 20 times an hour; without one, plain words are compared here.
final class WindowWatch {
    static final long MIN_CHECK_MS = 3_000L;
    static final long MAX_AGE_S = 8 * 3600;
    static final int MAX_ASKS = 20;
    private static final int MAX_TEXT_NODES = 200;
    private static final Pattern CLOCK_ONLY = Pattern.compile("^\\d{1,2}:\\d{2}(:\\d{2})?(\\s?[ap]m)?$", Pattern.CASE_INSENSITIVE);
    private static final Pattern NEAR = Pattern.compile("\\b(?:near|close|arriv\\w*|here|outside|approach\\w*)\\b");
    private static final Pattern DONE = Pattern.compile("\\b(?:done|finish\\w*|complet\\w*|ready)\\b|100%");
    private static final Pattern ETA_MINUTES = Pattern.compile("\\b([0-9]{1,2})\\s*(min|mins|minute|minutes)\\b", Pattern.CASE_INSENSITIVE);

    static final class Watch {
        final long id;
        final String pkg;
        final String condition;
        final boolean repeat;
        final long at;

        Watch(long id, String pkg, String condition, boolean repeat, long at) {
            this.at = at;
            this.id = id;
            this.pkg = pkg;
            this.condition = condition;
            this.repeat = repeat;
        }
    }

    private final Hands service;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private volatile List<Watch> watches = new ArrayList<>();
    // What is known of one watch. Only touched on the main thread.
    private static final class State {
        Set<String> first, seen, asked;
        long since;
        boolean asking, held = true;
        String previous = "";
        final java.util.ArrayDeque<Long> asks = new java.util.ArrayDeque<>();
    }

    private final Map<Long, State> states = new HashMap<>();
    private long lastCheckMs;
    private boolean pendingScheduled, reading;

    private final Runnable deferredCheck = () -> {
        pendingScheduled = false;
        checkNow();
    };

    WindowWatch(Hands service) {
        this.service = service;
    }

    boolean active() {
        return !watches.isEmpty();
    }

    void reload() {
        List<Watch> next = readWatches(new File(service.getFilesDir(), "later.json"));
        watches = next;
        Set<Long> keep = new HashSet<>();
        for (Watch w : next) keep.add(w.id);
        states.keySet().retainAll(keep);
        if (next.isEmpty()) {
            handler.removeCallbacks(deferredCheck);
            pendingScheduled = false;
        } else {
            onScreenEvent(null);
        }
    }

    void stop() {
        handler.removeCallbacks(deferredCheck);
        pendingScheduled = false;
        watches = new ArrayList<>();
        states.clear();
    }

    void onScreenEvent(String eventPkg) {
        List<Watch> list = watches;
        if (list.isEmpty()) return;
        if (eventPkg != null && !eventPkg.isEmpty()) {
            boolean relevant = false;
            for (Watch w : list) {
                if (w.pkg.isEmpty() || w.pkg.equals(eventPkg)) { relevant = true; break; }
            }
            if (!relevant) return;
        }
        long now = SystemClock.uptimeMillis();
        long wait = MIN_CHECK_MS - (now - lastCheckMs);
        if (wait <= 0) {
            handler.removeCallbacks(deferredCheck);
            pendingScheduled = false;
            checkNow();
        } else if (!pendingScheduled) {
            pendingScheduled = true;
            handler.postDelayed(deferredCheck, wait);
        }
    }

    private void again() {
        if (pendingScheduled || watches.isEmpty()) return;
        pendingScheduled = true;
        handler.postDelayed(deferredCheck, MIN_CHECK_MS);
    }

    private void checkNow() {
        List<Watch> list = watches;
        if (list.isEmpty()) return;
        lastCheckMs = SystemClock.uptimeMillis();
        Session session = Session.get(service);
        if (session.locked()) return;
        if (reading) { again(); return; }
        reading = true;
        long change = service.windowChanges;
        new Thread(() -> {
            try { readWindow(session,list,change); }
            catch (RuntimeException gone) { }
            finally { handler.post(() -> reading = false); }
        }).start();
    }

    private void readWindow(Session session, List<Watch> list, long change) {
        AccessibilityWindowInfo win = service.activeWindow();
        if (win == null) return;
        int id = win.getId();
        if (id == service.secureWindow()) return;
        String pkg = Hands.windowPackage(win);
        if (pkg == null || pkg.isEmpty() || !service.allowed(pkg, service.activityOf(id), win)) return;
        List<Watch> here = new ArrayList<>();
        for (Watch w : list) if (w.pkg.isEmpty() || w.pkg.equals(pkg)) here.add(w);
        if (here.isEmpty()) return;
        AccessibilityNodeInfo root = win.getRoot();
        List<String> lines = new ArrayList<>();
        // A window with a password field is never watched.
        if (root == null || !collectText(root, lines, id, pkg) || lines.isEmpty()) return;
        Set<String> now = new HashSet<>();
        for (String line : lines) now.add(norm(line));
        handler.post(() -> {
            if (list != watches || change != service.windowChanges || session.locked() || id == service.secureWindow()) return;
            for (Watch w : here) look(session, w, lines, now);
        });
    }

    private void look(Session session, Watch w, List<String> lines, Set<String> now) {
        State s = states.computeIfAbsent(w.id, k -> new State());
        if (s.asking) { again(); return; }
        if (w.at > 0 && System.currentTimeMillis() / 1000 - w.at > MAX_AGE_S) { end(w, s); return; }
        boolean begun = s.first == null;
        if (begun) s.first = now;
        if (isChangeOnly(w.condition)) {
            String hit = begun ? null : matches(w.condition, s.first, lines);
            if (hit == null) return;
            if (w.repeat) s.first = now;
            fire(w, s, hit);
            return;
        }
        if (now.equals(s.asked)) return;
        long at = SystemClock.uptimeMillis();
        if (!now.equals(s.seen)) {
            if (s.seen == null || s.since == 0) s.since = at;
            s.seen = now;
            // Something that moves all the time is looked at now and then all the same.
            if (at - s.since < 15000) { again(); return; }
        }
        while (!s.asks.isEmpty() && at - s.asks.peek() > 3600000L) s.asks.poll();
        if (s.asks.size() >= MAX_ASKS) return;
        s.asks.add(at);
        s.asked = now;
        s.since = 0;
        s.asking = true;
        new Thread(() -> {
            boolean yes = false, failed = false;
            String note = "";
            try {
                JSONObject told = session.judge(new JSONObject().put("condition", w.condition)
                    .put("rows", new JSONArray(lines)).put("previous", s.previous));
                if (told == null) {
                    note = matches(w.condition, begun ? null : s.first, lines);
                    yes = note != null;
                } else {
                    yes = told.optBoolean("yes");
                    note = told.optString("note");
                }
            } catch (Exception unavailable) { failed = true; }
            boolean met = yes, lost = failed;
            String what = note == null ? "" : note;
            handler.post(() -> {
                s.asking = false;
                if (!watches.contains(w) && watches.stream().noneMatch(o -> o.id == w.id)) return;
                if (lost) { s.asked = null; return; }
                if (!met) { s.previous = clip(what, 160); s.held = false; }
                // What is watched again and again is told when it becomes true, not for as long as it stays true.
                else if (!w.repeat || !s.held) { s.held = true; fire(w, s, clip(what, 120)); }
            });
        }).start();
    }

    private void end(Watch w, State s) {
        s.asking = true;
        new Thread(() -> {
            try {
                Session session = Session.get(service);
                session.setting("later", "cancel", Long.toString(w.id));
                ReminderAlarm.post(service, "Stopped watching after 8 hours: " + w.condition);
                Hands.reloadTriggers();
            } catch (Exception unavailable) { }
        }).start();
    }

    private void fire(Watch watch, State state, String detail) {
        state.asking = true;
        new Thread(() -> {
            try {
                Session s = Session.get(service);
                String raw = s.setting("later", "event", Long.toString(watch.id));
                if (raw.isEmpty()) return;
                String msg = detail.isEmpty() ? watch.condition : watch.condition + ": " + detail;
                ReminderAlarm.post(service, msg);
                s.ui.post(() -> {
                    s.showNotice(msg);
                    Hands.reloadTriggers();
                });
            } catch (Exception ignored) {
            } finally { handler.post(() -> state.asking = false); }
        }).start();
    }

    private static boolean collectText(AccessibilityNodeInfo root, List<String> out, int id, String pkg) {
        // Check the rest of the tree for sensitive fields even after the text limit.
        java.util.ArrayDeque<AccessibilityNodeInfo> todo = new java.util.ArrayDeque<>();
        todo.push(root);
        int remaining = 2048;
        while (!todo.isEmpty()) {
            AccessibilityNodeInfo node = todo.pop();
            if (node.getWindowId() != id || !pkg.contentEquals(String.valueOf(node.getPackageName())) || Screen.hidden(node)) return false;
            if (node.isVisibleToUser() && out.size() < MAX_TEXT_NODES) {
                CharSequence text = node.getText();
                if (text == null) text = node.getContentDescription();
                if (text != null) {
                    String line = text.toString().trim().replaceAll("\\s+", " ");
                    if (!line.isEmpty() && !CLOCK_ONLY.matcher(line).matches()) out.add(line);
                }
            }
            int children = node.getChildCount();
            if (children > remaining) return false;
            remaining -= children;
            for (int i = children - 1; i >= 0; i--) {
                AccessibilityNodeInfo child = node.getChild(i);
                if (child == null) return false;
                todo.push(child);
            }
        }
        return true;
    }

    static List<Watch> readWatches(File file) {
        List<Watch> out = new ArrayList<>();
        if (!file.isFile()) return out;
        try {
            ByteArrayOutputStream buf = new ByteArrayOutputStream();
            try (FileInputStream in = new FileInputStream(file)) {
                byte[] tmp = new byte[4096];
                for (int n; (n = in.read(tmp)) != -1;) {
                    if (buf.size() + n > 512 * 1024) return out;
                    buf.write(tmp, 0, n);
                }
            }
            JSONArray arr = new JSONArray(new String(buf.toByteArray(), StandardCharsets.UTF_8));
            for (int i = 0; i < arr.length(); i++) {
                JSONObject item = arr.optJSONObject(i);
                if (item == null || item.optBoolean("paused", false)) continue;
                JSONObject ev = item.optJSONObject("event");
                if (ev == null || !"window".equals(ev.optString("kind", ""))) continue;
                out.add(new Watch(
                    item.optLong("id", 0),
                    ev.optString("name", ""),
                    ev.optString("words", item.optString("text", "")),
                    "repeat".equals(ev.optString("suffix", "")),
                    item.optLong("at", 0)
                ));
            }
        } catch (Exception ignored) {}
        return out;
    }

    static boolean isChangeOnly(String condition) {
        String low = condition == null ? "" : condition.toLowerCase(Locale.ROOT);
        return low.contains("something changes") || low.contains("window changes")
            || low.contains("page changes") || low.contains("screen changes");
    }

    // Pure code comparison: returns the matching screen line when the condition is met, else null.
    static String matches(String condition, Set<String> baseline, List<String> current) {
        if (condition == null || current == null || current.isEmpty()) return null;
        String low = condition.toLowerCase(Locale.ROOT);
        if (isChangeOnly(low)) {
            if (baseline == null) return null;
            for (String line : current) {
                String n = norm(line);
                if (n.length() >= 3 && !baseline.contains(n)) return clip(line, 80);
            }
            return null;
        }
        boolean wantNear = NEAR.matcher(low).find(), wantDone = DONE.matcher(low).find();

        for (String line : current) {
            String n = norm(line);
            if (n.isEmpty()) continue;
            boolean isNew = baseline == null || !baseline.contains(n);
            if (wantNear && isNew && isNearText(n)) return clip(line, 80);
            if (wantDone && isNew && isDoneText(n)) return clip(line, 80);
        }
        if (baseline != null) {
            List<String> keys = keywords(low);
            if (!keys.isEmpty()) {
                for (String line : current) {
                    String n = norm(line);
                    if (n.isEmpty() || baseline.contains(n)) continue;
                    int hits = 0;
                    for (String k : keys) if (n.contains(k)) hits++;
                    if (hits >= Math.min(2, keys.size())) return clip(line, 80);
                }
            }
        }
        return null;
    }

    private static boolean isNearText(String n) {
        if (n.contains("arriving") || n.contains("arrived") || n.contains("is here")
                || n.contains("outside") || n.contains("nearby") || n.contains("is near")
                || n.contains("at pickup") || n.contains("approaching") || n.contains("around the corner")
                || n.contains("less than a minute") || n.contains("< 1 min")) {
            return true;
        }
        Matcher m = ETA_MINUTES.matcher(n);
        if (m.find()) {
            try {
                int mins = Integer.parseInt(m.group(1));
                if (mins <= 2) return true;
            } catch (NumberFormatException ignored) {}
        }
        return false;
    }

    private static boolean isDoneText(String n) {
        return n.contains("done") || n.contains("finished") || n.contains("complete")
            || n.contains("ready") || n.contains("100%") || n.contains("succeeded") || n.contains("failed");
    }

    private static List<String> keywords(String low) {
        List<String> out = new ArrayList<>();
        for (String w : low.split("[^a-z0-9]+")) {
            if (w.length() < 3) continue;
            if (w.equals("the") || w.equals("this") || w.equals("that") || w.equals("when")
                    || w.equals("tell") || w.equals("window") || w.equals("page") || w.equals("screen")
                    || w.equals("are") || w.equals("for") || w.equals("and")) continue;
            out.add(w);
        }
        return out;
    }

    private static String norm(String s) {
        return s == null ? "" : s.trim().toLowerCase(Locale.ROOT).replaceAll("\\s+", " ");
    }

    private static String clip(String s, int max) {
        return s.length() <= max ? s : s.substring(0, max - 1) + "…";
    }
}
