package org.openfall;

import android.graphics.Rect;
import android.os.SystemClock;
import android.util.DisplayMetrics;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityWindowInfo;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.Map;
import java.util.List;
import java.util.Locale;
import org.json.JSONArray;
import org.json.JSONObject;

// Records user taps, non-sensitive field texts, and app switches from accessibility events
// into the same RawEvent JSON array consumed by `openfall watch finish <name> --save`.
final class LearnWatch {
    static final long MAX_RECORD_MS = 15L * 60L * 1000L;
    static final int MAX_EVENTS = 200;

    private static final java.util.regex.Pattern SENSITIVE = java.util.regex.Pattern.compile(
        "password|passcode|passphrase|secret|(?:verification|security) code|card number|\\b(?:pin|otp|cvv|cvc)\\b");

    enum Phase { IDLE, RECORDING, NAMING }

    private volatile Phase phase = Phase.IDLE;
    private long startedMs;
    private String lastPkg = "";
    private final List<JSONObject> events = new ArrayList<>();
    private final Map<String, String> before = new HashMap<>();
    private final java.util.concurrent.atomic.AtomicBoolean looking = new java.util.concurrent.atomic.AtomicBoolean();
    private final java.util.concurrent.ScheduledExecutorService looks = java.util.concurrent.Executors.newSingleThreadScheduledExecutor();
    private RecordingPrivacy privacy;

    synchronized boolean recording() { return phase == Phase.RECORDING; }
    synchronized boolean naming() { return phase == Phase.NAMING; }
    synchronized boolean active() { return phase != Phase.IDLE; }

    synchronized void abort() {
        phase = Phase.IDLE;
        events.clear();
        lastPkg = "";
        if (privacy != null) { privacy.close(); privacy = null; }
    }

    // "Stop" ends the watching and keeps what was seen; while a name is asked for it lets it go.
    boolean stopped(Session s) {
        return active() && handleCommand(s, recording() ? "done" : "cancel");
    }

    synchronized boolean handleCommand(Session s, String rawText) {
        if (rawText == null) return false;
        String trimmed = rawText.trim();
        if (trimmed.isEmpty()) return false;

        if (phase == Phase.NAMING) {
            if (isCancelCommand(trimmed)) {
                abort();
                s.showNotice("Routine discarded.");
                return true;
            }
            // A long sentence is somebody talking, no name.
            if (trimmed.split("\\s+").length > 8) return false;
            String name = extractName(trimmed);
            if (name.isEmpty()) {
                s.showNotice("What should I call this routine?");
                return true;
            }
            String json = toJsonArray().toString();
            abort();
            s.step = "Saving routine…";
            s.draw();
            new Thread(() -> {
                String msg;
                try {
                    s.settingInput(json, "watch", "finish", name, "--save");
                    msg = "Saved routine “" + name + "”.";
                } catch (Exception failed) {
                    msg = "Could not save that routine.";
                }
                String told = msg;
                s.ui.post(() -> {
                    s.step = "";
                    s.refreshSpeech();
                    s.showNotice(told);
                });
            }).start();
            return true;
        }

        if (phase == Phase.RECORDING) {
            if (isCancelCommand(trimmed) && !trimmed.toLowerCase(Locale.ROOT).startsWith("no")) {
                abort();
                Hands.reloadTriggers();
                s.step = "";
                s.showNotice("Stopped watching.");
                return true;
            }
            if (isDoneCommand(trimmed)) {
                Hands.reloadTriggers();
                events.removeIf(e -> !mayKeep(e));
                if (events.isEmpty()) {
                    abort();
                    s.step = "";
                    s.showNotice("Nothing was recorded.");
                    return true;
                }
                phase = Phase.NAMING;
                s.step = "Name this routine";
                s.showNotice("What should I call this routine?");
                return true;
            }
            return false;
        }

        if (!s.running() && isStartCommand(trimmed)) {
            if (!Hands.connected()) {
                s.showNotice("Enable Openfall in Accessibility settings first.");
                return true;
            }
            start(s);
            return true;
        }
        return false;
    }

    synchronized void start(Session s) {
        events.clear();
        before.clear();
        lastPkg = "";
        startedMs = SystemClock.uptimeMillis();
        privacy = new RecordingPrivacy(s);
        privacy.refresh();
        phase = Phase.RECORDING;
        Hands.reloadTriggers();
        s.step = "Watching… say “done”";
        s.showNotice("Watching. Do the task, then say “done”.");
    }

    synchronized void onEvent(Hands service, AccessibilityEvent event) {
        if (phase != Phase.RECORDING || event == null) return;
        if (SystemClock.uptimeMillis() - startedMs > MAX_RECORD_MS || events.size() >= MAX_EVENTS) {
            events.removeIf(e -> !mayKeep(e));
            phase = events.isEmpty() ? Phase.IDLE : Phase.NAMING;
            Hands.reloadTriggers();
            Session s = Session.get(service);
            s.ui.post(() -> {
                s.step = phase == Phase.NAMING ? "Name this routine" : "";
                s.showNotice(phase == Phase.NAMING ? "Time limit reached. What should I call this routine?" : "Stopped watching.");
            });
            return;
        }
        int type = event.getEventType();
        if (type == AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED || type == AccessibilityEvent.TYPE_VIEW_SCROLLED) before.clear();
        if (type != AccessibilityEvent.TYPE_VIEW_CLICKED) look(service);
        if (type != AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED
                && type != AccessibilityEvent.TYPE_VIEW_CLICKED
                && type != AccessibilityEvent.TYPE_VIEW_TEXT_CHANGED) {
            return;
        }
        int winId = event.getWindowId();
        if (winId >= 0 && winId == service.secureWindow()) return;
        CharSequence pkgCs = event.getPackageName();
        String pkg = pkgCs == null ? "" : pkgCs.toString();
        if (pkg.isEmpty() || pkg.equals(service.getPackageName())) return;
        AccessibilityWindowInfo win = service.activeWindow();
        if (win != null && win.getId() == service.secureWindow()) return;
        if (!service.allowed(pkg, service.activityOf(winId), win)) return;
        String appLabel = service.frontLabel(pkg);
        if (appLabel == null || appLabel.isEmpty()) return;
        if (privacy != null) {
            privacy.refresh();
            // Not known yet: kept for now, and looked up again before anything is saved.
            if (privacy.app(pkg, () -> appLabel) == RecordingPrivacy.App.BLOCKED) return;
        }

        try {
            if (type == AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED) {
                CharSequence cls = event.getClassName();
                String c = cls == null ? "" : cls.toString();
                if (c.contains("Toast") || c.startsWith("android.inputmethodservice.")) return;
                if (!pkg.equals(lastPkg)) {
                    lastPkg = pkg;
                    events.add(new JSONObject()
                        .put("kind", "switch_app")
                        .put("app", appLabel).put("pkg", pkg)
                        .put("window_kind", "normal"));
                }
            } else if (type == AccessibilityEvent.TYPE_VIEW_CLICKED) {
                if (event.isPassword()) return;
                AccessibilityNodeInfo src = event.getSource();
                if (src != null && Screen.password(src)) return;
                // The app has acted already: "Follow" may say "Following" by now.
                String was = src == null ? null : before.get(place(src)), label = was != null ? was : labelOf(src, event);
                if (label.isEmpty() || isSensitiveLabel(label)) return;
                String role = roleOf(src);
                String region = regionOf(service, src);
                events.add(new JSONObject()
                    .put("kind", "click")
                    .put("app", appLabel).put("pkg", pkg)
                    .put("window_kind", "normal")
                    .put("control", controlJson(role, label, region)));
            } else if (type == AccessibilityEvent.TYPE_VIEW_TEXT_CHANGED) {
                if (event.isPassword()) return;
                AccessibilityNodeInfo src = event.getSource();
                if (src == null || !src.isEditable() || Screen.password(src)) return;
                String fieldLabel = fieldLabelOf(src);
                if (fieldLabel.isEmpty() || isSensitiveLabel(fieldLabel)) return;
                CharSequence txt = src.getText();
                String value = txt == null ? "" : txt.toString();
                if (value.isEmpty() || src.isShowingHintText()) return;
                String region = regionOf(service, src);
                JSONObject ev = new JSONObject()
                    .put("kind", "field_text")
                    .put("app", appLabel).put("pkg", pkg)
                    .put("window_kind", "normal")
                    .put("control", controlJson("textfield", fieldLabel, region))
                    .put("text", value);
                // Coalesce consecutive edits to the same field (never keep a keystroke log).
                if (!events.isEmpty()) {
                    JSONObject prev = events.get(events.size() - 1);
                    if ("field_text".equals(prev.optString("kind"))
                            && appLabel.equals(prev.optString("app"))
                            && prev.optJSONObject("control") != null
                            && fieldLabel.equals(prev.optJSONObject("control").optString("label"))) {
                        events.set(events.size() - 1, ev);
                        return;
                    }
                }
                events.add(ev);
            }
        } catch (Exception ignored) {}
    }

    private static String place(AccessibilityNodeInfo n) {
        Rect r = new Rect();
        n.getBoundsInScreen(r);
        return n.getClassName() + r.flattenToString();
    }

    // What the buttons are called now, for the tap that comes next.
    private void look(Hands service) {
        if (!looking.compareAndSet(false, true)) return;
        looks.schedule(() -> {
            looking.set(false);
            if (phase != Phase.RECORDING) return;
            try {
                AccessibilityWindowInfo win = service.activeWindow();
                if (win == null || win.getId() == service.secureWindow()) return;
                Map<String, String> now = new HashMap<>();
                java.util.ArrayDeque<AccessibilityNodeInfo> left = new java.util.ArrayDeque<>();
                AccessibilityNodeInfo root = win.getRoot();
                if (root != null) left.add(root);
                for (int n = 0; n < 600 && !left.isEmpty(); ++n) {
                    AccessibilityNodeInfo node = left.poll();
                    if (Screen.password(node)) continue;
                    if (node.isClickable() && !node.isEditable() && node.isVisibleToUser()) {
                        String label = labelOf(node, null);
                        if (!label.isEmpty()) now.put(place(node), label);
                    }
                    for (int i = 0; i < node.getChildCount(); ++i) {
                        AccessibilityNodeInfo child = node.getChild(i);
                        if (child != null) left.add(child);
                    }
                }
                synchronized (this) { before.clear(); before.putAll(now); }
            } catch (RuntimeException gone) { }
        }, 250, java.util.concurrent.TimeUnit.MILLISECONDS);
    }

    private boolean mayKeep(JSONObject e) {
        String pkg = (String) e.remove("pkg"), app = e.optString("app");
        return pkg == null || privacy == null || privacy.app(pkg, () -> app) == RecordingPrivacy.App.ALLOWED;
    }

    private synchronized JSONArray toJsonArray() {
        JSONArray arr = new JSONArray();
        for (JSONObject ev : events) arr.put(ev);
        return arr;
    }

    private static JSONObject controlJson(String role, String label, String region) throws Exception {
        JSONObject place = new JSONObject();
        if (region != null && !region.isEmpty()) place.put("region", region);
        return new JSONObject()
            .put("role", role)
            .put("label", label)
            .put("place", place);
    }

    private static String labelOf(AccessibilityNodeInfo src, AccessibilityEvent event) {
        if (src != null) {
            CharSequence t = src.getText();
            if (t != null && t.length() > 0) return cleanLabel(t.toString());
            CharSequence d = src.getContentDescription();
            if (d != null && d.length() > 0) return cleanLabel(d.toString());
            for (int i = 0; i < src.getChildCount(); i++) {
                AccessibilityNodeInfo ch = src.getChild(i);
                if (ch == null || Screen.password(ch)) continue;
                CharSequence ct = ch.getText();
                if (ct != null && ct.length() > 0) return cleanLabel(ct.toString());
                CharSequence cd = ch.getContentDescription();
                if (cd != null && cd.length() > 0) return cleanLabel(cd.toString());
            }
        }
        if (event == null) return "";
        if (event.getContentDescription() != null && event.getContentDescription().length() > 0) {
            return cleanLabel(event.getContentDescription().toString());
        }
        List<CharSequence> list = event.getText();
        if (list != null && !list.isEmpty() && list.get(0) != null) {
            return cleanLabel(list.get(0).toString());
        }
        return "";
    }

    private static String fieldLabelOf(AccessibilityNodeInfo src) {
        CharSequence hint = src.getHintText();
        if (hint != null && hint.length() > 0) return cleanLabel(hint.toString());
        CharSequence desc = src.getContentDescription();
        if (desc != null && desc.length() > 0) return cleanLabel(desc.toString());
        AccessibilityNodeInfo labeledBy = src.getLabeledBy();
        if (labeledBy != null && labeledBy.getText() != null && labeledBy.getText().length() > 0) {
            return cleanLabel(labeledBy.getText().toString());
        }
        return "";
    }

    private static String cleanLabel(String s) {
        String out = s.trim().replaceAll("\\s+", " ");
        return out.length() > 80 ? out.substring(0, 80) : out;
    }

    static String roleOf(AccessibilityNodeInfo src) {
        if (src == null) return "button";
        if (src.isEditable()) return "textfield";
        CharSequence cls = src.getClassName();
        String c = cls == null ? "" : cls.toString().toLowerCase(Locale.ROOT);
        if (c.contains("checkbox")) return "checkbox";
        if (c.contains("switch") || c.contains("toggle")) return "switch";
        if (c.contains("tab")) return "tab";
        if (c.contains("edittext")) return "textfield";
        if (c.contains("button")) return "button";
        return "button";
    }

    static String regionOf(Hands service, AccessibilityNodeInfo src) {
        if (src == null) return "center";
        Rect r = new Rect();
        src.getBoundsInScreen(r);
        if (r.isEmpty()) return "center";
        DisplayMetrics dm = service.getResources().getDisplayMetrics();
        return regionForBounds(r.centerX(), r.centerY(), dm.widthPixels, dm.heightPixels);
    }

    static String regionForBounds(int cx, int cy, int width, int height) {
        if (width <= 0 || height <= 0) return "center";
        float nx = (float) cx / (float) width;
        float ny = (float) cy / (float) height;
        if (ny < 0.33f) return nx < 0.5f ? "top-left" : "top-right";
        if (ny > 0.67f) return nx < 0.5f ? "bottom-left" : "bottom-right";
        return "center";
    }

    static boolean isSensitiveLabel(String label) {
        String low = label == null ? "" : label.toLowerCase(Locale.ROOT);
        // Whole words: "Shopping" holds a pin, and "hotpot" an otp.
        return SENSITIVE.matcher(low).find();
    }

    static boolean isStartCommand(String text) {
        String s = normalizeCmd(text);
        return s.equals("watch me") || s.equals("learn this") || s.equals("watch how i do this")
            || s.equals("record a routine") || s.equals("start watching") || s.equals("learn by watching");
    }

    static boolean isDoneCommand(String text) {
        String s = normalizeCmd(text);
        return s.equals("done") || s.equals("i'm done") || s.equals("im done") || s.equals("that's it")
            || s.equals("stop watching") || s.equals("finish recording") || s.equals("stop recording");
    }

    static boolean isCancelCommand(String text) {
        String s = normalizeCmd(text);
        return s.equals("cancel") || s.equals("discard") || s.equals("never mind")
            || s.equals("forget it") || s.equals("no");
    }

    static String extractName(String text) {
        String t = text.trim().replaceAll("[.!?]+$", "").trim();
        String low = t.toLowerCase(Locale.ROOT);
        for (String p : new String[]{"call it ", "name it ", "save as ", "save it as "}) {
            if (low.startsWith(p)) { t = t.substring(p.length()).trim(); break; }
        }
        t = t.replaceAll("^[\"“”']+|[\"“”']+$", "").trim();
        return t.length() > 60 ? t.substring(0, 60).trim() : t;
    }

    private static String normalizeCmd(String text) {
        String s = text.trim().replaceAll("[.!?]+$", "").toLowerCase(Locale.ROOT).replace('’', '\'');
        if (s.startsWith("please ")) s = s.substring(7).trim();
        return s;
    }
}
