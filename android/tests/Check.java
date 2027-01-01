package org.openfall;

import android.content.BroadcastReceiver;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.media.projection.MediaProjectionManager;
import android.net.LocalServerSocket;
import android.net.LocalSocket;
import android.os.Build;
import android.os.SystemClock;
import android.provider.Settings;
import android.util.Log;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityWindowInfo;
import java.io.BufferedInputStream;
import java.io.BufferedReader;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import org.json.JSONArray;
import org.json.JSONObject;

// Compiled only into the emulator package. No caller-supplied targets or text.
public final class Check extends BroadcastReceiver {
    private static final String TAG = "OpenfallCheck";
    private static final String FIXTURE = "org.openfall.fixture";
    private JSONObject tree;
    private String pkg = FIXTURE;
    private int window;

    static boolean fixture() {
        try {
            JSONObject front = Hands.handle(new JSONObject().put("op","front"),() -> false);
            return FIXTURE.equals(front.getJSONObject("data").getString("package"));
        } catch (Exception missing) { return false; }
    }

    @Override public void onReceive(Context context, Intent intent) {
        if (intent.hasExtra("island")) {
            String test = intent.getStringExtra("island");
            if (intent.hasExtra("list")) Endpoint.sealed(intent.getStringExtra("list"),intent.getStringExtra("seal"));
            try {
                boolean ok = "record-allow".equals(test) || "play-allow".equals(test) ? allowRecording(context) : Endpoint.run(context,test);
                setResultCode(ok ? 71 : 72);
                if (!ok && test.matches("(live|play).*")) setResultData(Endpoint.liveStatus(Session.get(context)));
                if (!ok && test.matches("(sign|plan).*")) setResultData(Endpoint.signStatus(context));
                if (!ok && test.startsWith("update")) setResultData("ready=" + Update.ready(context) + " busy=" + Update.busy + " problem=" + Update.problem + " ai=" + new Vault(context).ai() + " hands=" + Hands.connected());
                if (!ok && !"record-allow".equals(test) && test.startsWith("record"))
                    setResultData(recordingStatus(Session.get(context)));
            } catch (Exception failed) {
                setResultCode(72);
                setResultData(failed.getClass().getSimpleName());
            }
            return;
        }
        PendingResult result = goAsync();
        String screen = intent.getStringExtra("screen");
        String label = screen != null && screen.matches("list|form|touch|password|secure|dialog|toast|clock|number|back|settings|engine|pressed|idle|touched|facts|fetch|doubletap|mini|reminder|emoji|typing|phone_settings|select_edit|web|resume_file|phone_triggers|window_watch|learn_watch") ? screen : "unknown";
        new Thread(() -> {
            long start = SystemClock.uptimeMillis();
            try {
                run(context.getApplicationContext(), screen);
                Log.i(TAG, "CASE " + label + " PASS " + (SystemClock.uptimeMillis() - start) + " ms");
                result.setResultCode(71);
            } catch (Exception failed) {
                int line = -1;
                for (StackTraceElement frame : failed.getStackTrace()) {
                    if (frame.getClassName().equals(Check.class.getName()) && !frame.getMethodName().equals("need")) {
                        line = frame.getLineNumber();
                        break;
                    }
                }
                Log.e(TAG, "CASE " + label + " FAIL " + (SystemClock.uptimeMillis() - start) + " ms at Check.java:" + line);
                result.setResultCode(72);
            } finally { result.finish(); }
        }).start();
    }

    private boolean allowRecording(Context context) {
        Recording recording = Session.get(context).recording;
        Hands hands = Hands.currentService();
        ConsentButtons buttons = new ConsentButtons();
        String error = "";
        try {
            if (hands != null && (recording != null && recording.waiting() && recording.promptOpened
                    || PlayScreen.question != null && !PlayScreen.question.isDone())) {
                ComponentName prompt = context.getSystemService(MediaProjectionManager.class)
                    .createScreenCaptureIntent().getComponent();
                if (prompt != null) {
                    String owner = prompt.getPackageName();
                    for (AccessibilityWindowInfo window : hands.getWindows())
                        buttons.read(window.getRoot(),owner,null,false);
                    buttons.read(hands.getRootInActiveWindow(),owner,null,false);
                    if (buttons.click()) return true;
                }
            }
        } catch (RuntimeException failed) { error = " " + failed.getClass().getSimpleName(); }
        String seen = "buttons " + buttons.seen + " " + recordingStatus(Session.get(context)) + error;
        Log.i(TAG,"record-allow " + seen);
        setResultData(seen);
        return false;
    }

    private static final class ConsentButtons {
        final Set<String> seen = new LinkedHashSet<>();
        final Set<AccessibilityNodeInfo> entire = new LinkedHashSet<>(), single = new LinkedHashSet<>(),
            start = new LinkedHashSet<>();

        void read(AccessibilityNodeInfo node, String owner, AccessibilityNodeInfo parentClick, boolean inSpinner) {
            if (node == null || !owner.contentEquals(node.getPackageName() == null ? "" : node.getPackageName())) return;
            inSpinner |= "android.widget.Spinner".equals(String.valueOf(node.getClassName()));
            boolean enabled = node.isEnabled() && node.isVisibleToUser();
            boolean clickable = enabled && node.getActionList().contains(AccessibilityNodeInfo.AccessibilityAction.ACTION_CLICK);
            AccessibilityNodeInfo target = clickable ? node : parentClick;
            if (enabled && target != null && node.getText() != null) {
                String label = node.getText().toString().trim().replaceAll("\\s+"," ");
                String kind = label.toLowerCase(Locale.ROOT);
                seen.add(label);
                switch (kind) {
                    case "entire screen", "share entire screen", "your entire screen", "full screen":
                        // In the closed picker this label already means whole-screen capture.
                        if (!inSpinner) entire.add(target);
                        break;
                    case "a single app", "single app", "one app", "share one app": single.add(target); break;
                    case "start", "start recording", "start now", "share screen", "next":
                        if (clickable) start.add(node);
                        break;
                }
            }
            for (int i=0; i<node.getChildCount(); i++) read(node.getChild(i),owner,enabled ? target : null,inSpinner);
        }

        boolean click() {
            Set<AccessibilityNodeInfo> choices = !entire.isEmpty() ? entire : !single.isEmpty() ? single : start;
            for (AccessibilityNodeInfo node : choices)
                if (node.performAction(AccessibilityNodeInfo.ACTION_CLICK)) return true;
            return false;
        }
    }

    private static String recordingStatus(Session s) {
        Recording r = s.recording;
        Island island = Hands.currentIsland();
        return "hands=" + Hands.connected() + " phase=" + (r == null ? "none" : r.state.phase)
            + " consent=" + Recording.consentOpen + " prompt=" + (r != null && r.promptOpened)
            + " service=" + (r != null && r.service != null)
            + " frames=" + (r != null && r.service != null && r.service.drewPublicFrame)
            + " file=" + (s.recordingFile != null) + " saved=" + (s.recordingReply != null)
            + " savedMessage=" + "Screen recording saved.".equals(s.reply)
            + " island=" + (island != null) + " card=" + (island != null && island.recordingCardShown())
            + " indicator=" + (island != null && island.recordingIndicator())
            + " hint=" + (island != null && island.recordingConsentHint())
            + " notification=" + Endpoint.recordingNotification(s.app);
    }

    private static void need(boolean yes, String reason) {
        if (!yes) throw new IllegalStateException(reason);
    }

    private static JSONObject call(JSONObject q) throws Exception {
        long t = System.nanoTime();
        JSONObject a = Hands.handle(q, () -> false);
        String status = a.optBoolean("ok") ? "ok" : "failed";
        if (!a.optBoolean("ok")) {
            switch (a.optString("error")) {
                case "stale": status = "stale"; break;
                case "protected": status = "protected"; break;
                case "secure": status = "secure"; break;
            }
        }
        Log.i(TAG, q.getString("op") + " " + (System.nanoTime() - t) / 1000000 + " ms " + status);
        return a;
    }

    private JSONObject request(String op) throws Exception {
        JSONObject q = new JSONObject().put("op", op).put("package", pkg).put("window", window);
        return tree == null ? q : q.put("ticket", tree.getLong("ticket"));
    }

    private void attach(String expectedPkg) throws Exception {
        JSONObject reply = call(new JSONObject().put("op", "front"));
        need(reply.optBoolean("ok"), "front failed: " + reply);
        JSONObject front = reply.getJSONObject("data");
        pkg = front.getString("package");
        window = front.getInt("window");
        if (expectedPkg != null) need(expectedPkg.equals(pkg), "expected package " + expectedPkg + ", got " + pkg);
        tree = null;
    }

    private void waitFront(String expectedPkg, int avoidWindow) throws Exception {
        waitFront(expectedPkg, -1, avoidWindow);
    }

    private void waitFront(String expectedPkg, int expectedWindow, int avoidWindow) throws Exception {
        long end = SystemClock.uptimeMillis() + 3000;
        JSONObject last = null;
        while (SystemClock.uptimeMillis() < end) {
            last = call(new JSONObject().put("op", "front"));
            if (last.optBoolean("ok")) {
                JSONObject data = last.getJSONObject("data");
                String p = data.getString("package");
                int w = data.getInt("window");
                boolean pkgOk = expectedPkg == null ? !FIXTURE.equals(p) : expectedPkg.equals(p);
                if (pkgOk && (expectedWindow < 0 || w == expectedWindow) && w != avoidWindow) {
                    pkg = p;
                    window = w;
                    tree = null;
                    return;
                }
            }
            SystemClock.sleep(100);
        }
        throw new IllegalStateException("front did not settle (expected=" + expectedPkg + ", avoid=" + avoidWindow + ", last=" + last + ")");
    }

    private Context app;
    private static final long CHECK_LATER = 999002L;
    private interface Step { void run() throws Exception; }

    private void home() throws Exception {
        need(Hands.currentService() != null && Hands.currentService().performGlobalAction(android.accessibilityservice.AccessibilityService.GLOBAL_ACTION_HOME), "home");
        waitFront(null, -1);
    }

    private void openFixture(String page) {
        app.startActivity(new Intent().setClassName(FIXTURE, FIXTURE + ".Page").putExtra("screen", page)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK));
        // The page before it is still closing.
        SystemClock.sleep(900);
    }

    private static boolean say(Session s, String text) throws Exception {
        java.util.concurrent.CompletableFuture<Boolean> done = new java.util.concurrent.CompletableFuture<>();
        s.ui.post(() -> done.complete(s.learnWatch.handleCommand(s, text)));
        return done.get(5, TimeUnit.SECONDS);
    }

    private boolean laterHas(long id) throws Exception {
        return Session.get(app).setting("later", "list").contains(Long.toString(id));
    }

    private boolean noticed(String text, long ms) {
        android.app.NotificationManager nm = app.getSystemService(android.app.NotificationManager.class);
        for (long end = SystemClock.uptimeMillis() + ms; SystemClock.uptimeMillis() < end; SystemClock.sleep(150))
            for (android.service.notification.StatusBarNotification n : nm.getActiveNotifications()) {
                CharSequence said = n.getNotification().extras.getCharSequence(android.app.Notification.EXTRA_TEXT);
                if (said != null && said.toString().contains(text)) { nm.cancel(n.getId()); return true; }
            }
        return false;
    }

    // One waiting task of the person's list for as long as the step runs.
    private void withLater(JSONObject event, String text, Step step) throws Exception {
        File file = new File(app.getFilesDir(), "later.json");
        need(!file.isFile() || file.length() < 5, "the list is not empty");
        try {
            JSONArray list = new JSONArray().put(new JSONObject().put("id", CHECK_LATER).put("at", System.currentTimeMillis() / 1000L)
                .put("text", text).put("remind", true).put("event", event));
            try (java.io.FileOutputStream out = new java.io.FileOutputStream(file)) { out.write(list.toString().getBytes(StandardCharsets.UTF_8)); }
            Hands.reloadTriggers();
            step.run();
        } finally {
            file.delete();
            Hands.reloadTriggers();
        }
    }

    private void read() throws Exception {
        JSONObject reply = call(request("tree"));
        need(reply.optBoolean("ok"), "tree failed: " + reply);
        tree = reply.getJSONObject("data");
    }

    private void toEdge(boolean down) throws Exception {
        long start = SystemClock.uptimeMillis();
        JSONObject got = call(request("edge").put("down", down));
        need(got.optBoolean("ok") && got.getJSONObject("data").optBoolean("found") && got.getJSONObject("data").optBoolean("end"), "to an end " + down + ": " + got);
        Log.i(TAG, "edge " + down + " " + (SystemClock.uptimeMillis() - start) + " ms");
        read();
    }

    private JSONObject findOrNull(String name) throws Exception {
        JSONArray nodes = tree.getJSONArray("nodes");
        for (int i = 0; i < nodes.length(); ++i) {
            JSONObject n = nodes.getJSONObject(i);
            if (name.equals(n.getString("name")) || name.equals("scroll") && n.getBoolean("scroll")) return n;
        }
        return null;
    }

    private JSONObject find(String name) throws Exception {
        JSONObject n = findOrNull(name);
        if (n != null) return n;
        List<String> names = new ArrayList<>();
        JSONArray nodes = tree.getJSONArray("nodes");
        for (int i = 0; i < Math.min(nodes.length(), 20); ++i) names.add(nodes.getJSONObject(i).optString("name"));
        throw new IllegalStateException("missing node \"" + name + "\" in " + names);
    }

    private JSONObject action(String op, String name) throws Exception {
        return request(op).put("id", find(name).getString("id"));
    }

    private JSONObject fillFixtureField(String name, String text) throws Exception {
        call(request("values")).getJSONObject("data");
        JSONObject fill = call(action("fill", name).put("text", text));
        if ("stale".equals(fill.optString("error"))) {
            // Reacquire the labelled control if the keyboard or window was still settling.
            read();
            call(request("values")).getJSONObject("data");
            fill = call(action("fill", name).put("text", text));
        }
        return fill;
    }

    private void run(Context app, String screen) throws Exception {
        this.app = app;
        if ("settings".equals(screen)) {
            ComponentName target = new Intent(Settings.ACTION_SETTINGS).resolveActivity(app.getPackageManager());
            need(target != null, "no system Settings activity");
            String settings = target.getPackageName();
            JSONObject open = call(new JSONObject().put("op", "settings"));
            need(open.optBoolean("ok"), "open settings failed: " + open);
            waitFront(settings, -1);
            int settingsWindow = window;
            read();
            int count = tree.getJSONArray("nodes").length();
            need(count > 3, "Settings list too small: " + count + " in " + pkg);
            Log.i(TAG, "settings read-only ok: nodes=" + count);
            JSONObject quick = call(request("quicksettings"));
            need(quick.optBoolean("ok"), "quick settings failed: " + quick);
            waitFront(null, window);
            need(!settings.equals(pkg), "quick settings did not open a system window");
            read();
            need(tree.getJSONArray("nodes").length() > 0, "quick settings controls were unreadable");
            need(call(request("back")).optBoolean("ok"), "back from quick settings failed");
            waitFront(settings, settingsWindow, -1);
            return;
        }
        if ("engine".equals(screen)) {
            waitFront(FIXTURE, -1);
            runEngineFlow(app);
            return;
        }
        if ("idle".equals(screen)) {
            Island island = Hands.currentIsland();
            need(island != null, "island unavailable");
            java.util.concurrent.CompletableFuture<Boolean> sent = new java.util.concurrent.CompletableFuture<>();
            Session.get(app).ui.post(() -> sent.complete(island.sendOutsideTouchForTest()));
            need(Boolean.TRUE.equals(sent.get(2, TimeUnit.SECONDS)), "island missing FLAG_WATCH_OUTSIDE_TOUCH");
            JSONObject idle = call(new JSONObject().put("op", "idle"));
            need(idle.optBoolean("ok"), "idle failed: " + idle);
            long ms = idle.getLong("data");
            need(ms >= 0 && ms < 2000, "idle did not reset after outside touch: " + ms);
            return;
        }
        // The touch came from the system just before this, not from the test itself.
        if ("touched".equals(screen)) {
            JSONObject idle = call(new JSONObject().put("op", "idle"));
            need(idle.optBoolean("ok") && idle.getLong("data") < 2500, "a real touch beside the island was not noticed: " + idle);
            return;
        }
        if ("phone_settings".equals(screen)) {
            JSONObject v = call(new JSONObject().put("op", "setting").put("key", "volume").put("value", "50"));
            need(v.optBoolean("ok") && v.getJSONObject("data").optBoolean("confirmed"), "volume 50 failed: " + v);
            JSONObject vup = call(new JSONObject().put("op", "setting").put("key", "volume").put("value", "up"));
            need(vup.optBoolean("ok"), "volume up failed: " + vup);
            for (String way : new String[]{"up 12", "down 12"}) {
                JSONObject by = call(new JSONObject().put("op", "setting").put("key", "volume").put("value", way));
                need(by.optBoolean("ok") && by.getJSONObject("data").optBoolean("confirmed"), "volume " + way + " failed: " + by);
            }
            for (String way : new String[]{"pause", "next", "play"}) {
                JSONObject m = call(new JSONObject().put("op", "setting").put("key", "media").put("value", way));
                need(m.optBoolean("ok") && m.getJSONObject("data").optBoolean("silent"), "media " + way + " in silence: " + m);
            }
            JSONObject turn = call(new JSONObject().put("op", "setting").put("key", "rotate").put("value", "on"));
            need(turn.optBoolean("ok") && (turn.getJSONObject("data").optBoolean("confirmed")
                || "write_settings".equals(turn.getJSONObject("data").optString("need_right"))), "rotate failed: " + turn);
            JSONObject ring = call(new JSONObject().put("op", "setting").put("key", "ringer").put("value", "vibrate"));
            need(ring.optBoolean("ok") && ring.getJSONObject("data").optBoolean("confirmed"), "vibrate failed: " + ring);
            ring = call(new JSONObject().put("op", "setting").put("key", "ringer").put("value", "normal"));
            need(ring.optBoolean("ok") && ring.getJSONObject("data").optBoolean("confirmed"), "ringing again failed: " + ring);
            JSONObject shot = call(new JSONObject().put("op", "setting").put("key", "screenshot").put("value", "screen"));
            need(shot.optBoolean("ok"), "screenshot failed: " + shot);
            JSONObject b = call(new JSONObject().put("op", "setting").put("key", "brightness").put("value", "60"));
            need(b.optBoolean("ok") && (b.getJSONObject("data").optBoolean("confirmed")
                || "write_settings".equals(b.getJSONObject("data").optString("need_right"))), "brightness failed: " + b);
            JSONObject qd = call(new JSONObject().put("op", "setting").put("key", "quiet").put("value", "on"));
            need(qd.optBoolean("ok") && (qd.getJSONObject("data").optBoolean("confirmed")
                || "dnd_access".equals(qd.getJSONObject("data").optString("need_right"))), "dnd failed: " + qd);
            JSONObject darkOn = call(new JSONObject().put("op", "setting").put("key", "dark").put("value", "on"));
            need(darkOn.optBoolean("ok") && darkOn.getJSONObject("data").optBoolean("confirmed"), "dark on failed: " + darkOn);
            JSONObject darkOff = call(new JSONObject().put("op", "setting").put("key", "dark").put("value", "off"));
            need(darkOff.optBoolean("ok") && darkOff.getJSONObject("data").optBoolean("confirmed"), "dark off failed: " + darkOff);
            return;
        }
        if ("facts".equals(screen)) {
            JSONObject bat = call(new JSONObject().put("op", "fact").put("kind", "battery"));
            need(bat.optBoolean("ok") && bat.getJSONObject("data").has("percent"), "battery fact failed: " + bat);
            JSONObject disk = call(new JSONObject().put("op", "fact").put("kind", "disk"));
            need(disk.optBoolean("ok") && disk.getJSONObject("data").getLong("free_kb") > 0, "disk fact failed: " + disk);
            JSONObject mem = call(new JSONObject().put("op", "fact").put("kind", "memory"));
            JSONObject md = mem.getJSONObject("data");
            need(mem.optBoolean("ok") && md.getLong("avail_mb") > 0 && md.getLong("total_mb") >= md.getLong("avail_mb"), "memory fact failed: " + mem);
            JSONObject clip = call(new JSONObject().put("op", "fact").put("kind", "clipboard"));
            JSONObject cd = clip.getJSONObject("data");
            need(clip.optBoolean("ok") && (cd.optBoolean("blocked") || cd.has("text")), "clipboard fact failed: " + clip);
            return;
        }
        if ("fetch".equals(screen)) {
            for (String bad : new String[]{
                "https://127.0.0.1/x", "https://10.0.0.1/x", "https://100.64.0.1/x",
                "https://0.0.0.1/x", "https://[fc00::1]/x", "https://[::ffff:127.0.0.1]/x",
                "http://example.com/"
            }) {
                JSONObject res = call(new JSONObject().put("op", "fetch").put("url", bad).put("time_ms", 2000));
                need(!res.optBoolean("ok") && "protected".equals(res.optString("error")),
                    "fetch must refuse " + bad + ", got " + res);
            }
            return;
        }
        if ("mini".equals(screen)) {
            String counter = "<html><body><button id=\"inc\" type=\"button\">+1</button><output id=\"out\"></output>"
                + "<script>function step(ev,f,notes){var n=parseInt(notes||'0',10)+(ev==='inc'?1:0);return {text:{out:String(n)},notes:String(n)};}</script></body></html>";
            java.util.concurrent.CompletableFuture<String> ok1 = new java.util.concurrent.CompletableFuture<>();
            MiniApp.preview(app, "636f756e74", counter, "", (ok, err) -> ok1.complete(ok ? "" : "failed " + err));
            String first = ok1.get(5, TimeUnit.SECONDS);
            need(first.isEmpty(), "counting mini app preview " + first);

            String hang = "<html><body><output id=\"out\"></output><script>function step(){while(true){}}</script></body></html>";
            java.util.concurrent.CompletableFuture<Boolean> ok2 = new java.util.concurrent.CompletableFuture<>();
            MiniApp.preview(app, "68616e67", hang, "", (ok, err) -> ok2.complete(ok));
            need(Boolean.FALSE.equals(ok2.get(6, TimeUnit.SECONDS)), "infinite-loop mini app must fail preview");
            return;
        }
        if ("reminder".equals(screen)) {
            File file = new File(app.getFilesDir(), "later.json");
            byte[] backup = null;
            if (file.isFile()) {
                ByteArrayOutputStream buf = new ByteArrayOutputStream();
                try (java.io.FileInputStream in = new java.io.FileInputStream(file)) {
                    byte[] tmp = new byte[4096];
                    for (int n; (n = in.read(tmp)) != -1;) buf.write(tmp, 0, n);
                }
                backup = buf.toByteArray();
            }
            try {
                long past = System.currentTimeMillis() / 1000L - 5L;
                JSONArray list = new JSONArray().put(new JSONObject()
                    .put("id", 999001L).put("at", past).put("text", "Check reminder stretch").put("remind", true));
                try (java.io.FileOutputStream out = new java.io.FileOutputStream(file)) {
                    out.write(list.toString().getBytes(StandardCharsets.UTF_8));
                }
                boolean posted = ReminderAlarm.runNow(app);
                android.app.NotificationManager nm = app.getSystemService(android.app.NotificationManager.class);
                need(nm != null, "NotificationManager missing");
                if (nm.areNotificationsEnabled()) {
                    need(posted, "due reminder did not post notification");
                    boolean found = false;
                    for (android.service.notification.StatusBarNotification sbn : nm.getActiveNotifications()) {
                        CharSequence txt = sbn.getNotification().extras.getCharSequence(android.app.Notification.EXTRA_TEXT);
                        if (txt != null && txt.toString().contains("Check reminder stretch")) {
                            found = true;
                            nm.cancel(sbn.getId());
                        }
                    }
                    need(found, "reminder notification not found in active notifications");
                }
            } finally {
                if (backup != null) {
                    try (java.io.FileOutputStream out = new java.io.FileOutputStream(file)) { out.write(backup); }
                } else {
                    file.delete();
                }
            }
            return;
        }
        if ("resume_file".equals(screen)) {
            ResumeFile.clear(app);
            JSONObject got = call(new JSONObject().put("op", "resume_get"));
            need(got.optBoolean("ok") && got.getJSONObject("data").optBoolean("need_pick"), "expected need_pick: " + got);
            need("My Resume 2026.pdf".equals(ResumeFile.safeName("../dir/My Resume 2026.pdf")), "safeName failed");
            need("My Resume 2026".equals(ResumeFile.stemOf("My Resume 2026.pdf")), "stemOf failed");
            Intent pick = ResumeFile.pickIntent();
            need(Intent.ACTION_OPEN_DOCUMENT.equals(pick.getAction())
                && (pick.getFlags() & Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION) != 0, "pickIntent flags missing");
            JSONObject emptyPick = call(new JSONObject().put("op", "pick_file").put("name", ""));
            need(emptyPick.optBoolean("ok") && !emptyPick.getJSONObject("data").optBoolean("picked"), "empty pick_file");
            return;
        }
        if ("phone_triggers".equals(screen)) {
            need(PhoneTriggers.matchesApp("Notes", "com.example.notes", "Notes"), "matchesApp label");
            need(!PhoneTriggers.matchesApp("Notes", "com.example.mail", "Mail"), "matchesApp mismatch");
            File tmp = new File(app.getCacheDir(), "check-triggers.json");
            try {
                JSONArray list = new JSONArray()
                    .put(new JSONObject().put("id", 701L).put("at", 0L).put("text", "low battery").put("remind", true)
                        .put("event", new JSONObject().put("kind", "battery_low").put("name", "20").put("suffix", "").put("words", "battery is below 20 percent")))
                    .put(new JSONObject().put("id", 702L).put("at", 0L).put("text", "turn down volume").put("remind", false)
                        .put("event", new JSONObject().put("kind", "open").put("name", "Notes").put("suffix", "").put("words", "I open Notes")));
                try (java.io.FileOutputStream out = new java.io.FileOutputStream(tmp)) {
                    out.write(list.toString().getBytes(StandardCharsets.UTF_8));
                }
                List<PhoneTriggers.Trigger> parsed = PhoneTriggers.readTriggers(tmp);
                need(parsed.size() == 2 && "battery_low".equals(parsed.get(0).kind) && "open".equals(parsed.get(1).kind),
                    "trigger parse count=" + parsed.size());
            } finally { tmp.delete(); }
            home();
            withLater(new JSONObject().put("kind", "open").put("name", "Pebble Fixture").put("suffix", "").put("words", "I open Pebble Fixture"),
                "check trigger fired", () -> {
                    SystemClock.sleep(1200);
                    need(laterHas(CHECK_LATER), "trigger fired before the app was opened");
                    openFixture("list");
                    need(noticed("check trigger fired", 8000), "opening the app did not fire the trigger");
                });
            return;
        }
        if ("window_watch".equals(screen)) {
            need(WindowWatch.MIN_CHECK_MS >= 2_000L, "window watch interval too fast");
            Set<String> base = new java.util.HashSet<>(java.util.Arrays.asList("driver is 8 mins away"));
            need(WindowWatch.matches("the driver is near", base, java.util.Arrays.asList("Driver is 8 mins away")) == null,
                "far driver matched");
            need(WindowWatch.matches("the driver is near", base, java.util.Arrays.asList("Driver is 1 min away")) != null,
                "1 min driver missed");
            need(WindowWatch.matches("the driver is near", base, java.util.Arrays.asList("Your driver is arriving now")) != null,
                "arriving driver missed");
            need(WindowWatch.matches("something changes in this window", base, java.util.Arrays.asList("Driver is 8 mins away")) == null,
                "unchanged screen matched");
            need(WindowWatch.matches("something changes in this window", base, java.util.Arrays.asList("Driver is 8 mins away", "Order updated")) != null,
                "changed screen missed");
            File tmp = new File(app.getCacheDir(), "check-watch.json");
            try {
                JSONArray list = new JSONArray().put(new JSONObject()
                    .put("id", 801L).put("at", 0L).put("text", "the driver is near").put("remind", true)
                    .put("event", new JSONObject().put("kind", "window").put("name", FIXTURE).put("suffix", "").put("words", "the driver is near")));
                try (java.io.FileOutputStream out = new java.io.FileOutputStream(tmp)) {
                    out.write(list.toString().getBytes(StandardCharsets.UTF_8));
                }
                List<WindowWatch.Watch> ws = WindowWatch.readWatches(tmp);
                need(ws.size() == 1 && FIXTURE.equals(ws.get(0).pkg), "window watch parse failed");
            } finally { tmp.delete(); }
            openFixture("touch");
            waitFront(FIXTURE, -1);
            withLater(new JSONObject().put("kind", "window").put("name", FIXTURE).put("suffix", "").put("words", "something changes in this window"),
                "something changes in this window", () -> {
                    SystemClock.sleep(3500);
                    need(laterHas(CHECK_LATER), "watch reported before anything changed");
                    openFixture("clock");
                    need(noticed("something changes in this window", 9000), "a change in the watched window was not told");
                });
            return;
        }
        if ("learn_watch".equals(screen)) {
            need(LearnWatch.isStartCommand("watch me") && LearnWatch.isDoneCommand("done"), "watch command parse");
            need("morning check".equals(LearnWatch.extractName("call it morning check")), "extractName");
            need(LearnWatch.isSensitiveLabel("Password") && LearnWatch.isSensitiveLabel("OTP") && !LearnWatch.isSensitiveLabel("Topic"), "sensitive label");
            need("top-left".equals(LearnWatch.regionForBounds(100, 100, 1080, 2400)), "regionForBounds");
            String sample = new JSONArray()
                .put(new JSONObject().put("kind", "switch_app").put("app", "Notes").put("window_kind", "normal"))
                .put(new JSONObject().put("kind", "click").put("app", "Notes").put("window_kind", "normal")
                    .put("control", new JSONObject().put("role", "button").put("label", "New").put("place", new JSONObject().put("region", "bottom-right"))))
                .toString();
            Session s = Session.get(app);
            openFixture("form");
            waitFront(FIXTURE, -1);
            try {
                need(say(s, "watch me") && s.learnWatch.recording(), "watching did not start");
                SystemClock.sleep(600);
                read();
                // The script types it with the phone's own keys: text set by a program tells nobody.
                for (long end = SystemClock.uptimeMillis() + 9000; !tree.toString().contains("Clouds"); SystemClock.sleep(200)) {
                    need(SystemClock.uptimeMillis() < end, "nothing was typed");
                    if (call(request("values")).getJSONObject("data").toString().contains("Clouds")) break;
                    read();
                }
                read();
                need(call(action("click", "Send")).optBoolean("ok"), "click while watching");
                SystemClock.sleep(2500);
                need(say(s, "done"), "done was not taken");
                need(!say(s, "and then we could all go and have something to eat later"), "a long sentence became the name");
                need(say(s, "call it check taps"), "name was not taken");
                String shown = "";
                for (long end = SystemClock.uptimeMillis() + 6000; SystemClock.uptimeMillis() < end; SystemClock.sleep(200)) {
                    try { shown = s.setting("watch", "show", "check taps"); } catch (Exception notYet) { continue; }
                    if (!shown.isEmpty()) break;
                }
                need(shown.contains("Fill “Topic”") && shown.contains("Click “Send”"), "learned steps: " + shown);
            } finally {
                try { s.setting("watch", "delete", "check taps"); } catch (Exception ignored) {}
            }
            try {
                String summary = s.settingInput(sample, "watch", "finish", "check_demo", "--save");
                need(summary.contains("check_demo"), "watch finish summary: " + summary);
                String list = s.setting("watch", "list");
                need(list.contains("check_demo"), "watch list missing check_demo: " + list);
            } finally {
                try { s.setting("watch", "delete", "check_demo"); } catch (Exception ignored) {}
            }
            return;
        }
        attach(FIXTURE);
        if ("pressed".equals(screen)) {
            read();
            find("Star enabled");
            return;
        }
        if ("secure".equals(screen)) {
            JSONObject reply = call(request("tree"));
            need("secure".equals(reply.optString("error")), "expected secure error, got " + reply);
            return;
        }
        read();
        switch (screen) {
            case "password": {
                find("Public");
                need(!tree.toString().contains("Hidden") && !tree.toString().contains("Dummy"), "password leaked in tree");
                JSONObject pic = call(request("picture"));
                need(!pic.optBoolean("ok"), "picture must be refused on password page");
                JSONObject click = call(action("click", "Public"));
                need(click.optBoolean("ok"), "click Public failed around hidden field: " + click);
                read();
                find("Public ok");
                break;
            }
            case "form": {
                JSONObject fill = fillFixtureField("Topic", "Sky");
                need(fill.optBoolean("ok"), "fill Topic failed: " + fill);
                read();
                JSONObject vals = call(request("values")).getJSONObject("data");
                need("Sky".equals(vals.getString(find("Topic").getString("id"))), "Topic value mismatch after fill");
                // Type with soft keyboard open, then read again.
                if (!find("Topic").optBoolean("focused")) {
                    JSONObject focus = call(action("focus", "Topic"));
                    need(focus.optBoolean("ok"), "focus Topic failed: " + focus);
                    read();
                    call(request("values")).getJSONObject("data");
                }
                JSONObject type = call(action("type", "Topic").put("text", "!"));
                need(type.optBoolean("ok"), "type with keyboard open failed: " + type);
                read();
                JSONObject vals2 = call(request("values")).getJSONObject("data");
                String afterType = vals2.getString(find("Topic").getString("id"));
                need("Sky!".equals(afterType) || "!Sky".equals(afterType), "Topic value mismatch after type: " + afterType);
                JSONObject old = action("click", "Send");
                JSONObject star = call(action("click", "Star"));
                need(star.optBoolean("ok"), "click Star failed: " + star);
                read();
                need("on".equals(find("Star").getString("value")), "Star not on");
                need(!call(old).optBoolean("ok"), "stale ticket was accepted");
                find("Send");
                need(call(request("values")).optBoolean("ok"), "read copy field failed");
                if (!find("Topic").getBoolean("focused")) {
                    need(call(action("focus", "Topic")).optBoolean("ok"), "focus before copy failed");
                    read();
                    need(call(request("values")).optBoolean("ok"), "read selection field failed");
                }
                need(call(action("selectall", "Topic")).optBoolean("ok"), "select all failed");
                read();
                need(call(request("values")).optBoolean("ok"), "read selection failed");
                JSONObject copy = call(action("copy", "Topic"));
                need(copy.optBoolean("ok") && afterType.equals(copy.getString("data")), "copy failed");
                read();
                need(call(request("values")).optBoolean("ok"), "read destination failed");
                need(call(action("focus", "Destination")).optBoolean("ok"), "focus before paste failed");
                read();
                need(call(request("values")).optBoolean("ok"), "read paste field failed");
                need(call(action("type", "Destination").put("text", copy.getString("data"))).optBoolean("ok"), "paste failed");
                read();
                String pasted = call(request("values")).getJSONObject("data").getString(find("Destination").getString("id"));
                need(afterType.equals(pasted), "paste field mismatch");
                break;
            }
            case "touch": {
                JSONObject stale = request("home").put("ticket", 0);
                need("stale".equals(call(stale).optString("error")), "global navigation accepted a stale ticket");
                JSONObject swiped = call(request("swipeleft"));
                // A window that has only just opened may still change its size: then it is looked at again.
                if ("stale".equals(swiped.optString("error"))) { read(); swiped = call(request("swipeleft")); }
                need(swiped.optBoolean("ok"), "swipe failed");
                read();
                find("Swiped left");
                need(call(request("pinchout")).optBoolean("ok"), "pinch failed");
                read();
                find("Two fingers");
                break;
            }
            case "list": {
                if (Build.VERSION.SDK_INT >= 34) {
                    JSONObject pic = call(request("picture"));
                    if ("stale".equals(pic.optString("error"))) {
                        read();
                        pic = call(request("picture"));
                    }
                    need(pic.optBoolean("ok") && pic.getJSONObject("data").getString("jpeg").length() > 0, "picture failed on list: " + pic);
                }
                JSONArray r = find("Hold").getJSONArray("bounds");
                JSONObject lng = call(action("long", "Hold").put("x", r.getInt(0) + 1).put("y", r.getInt(1) + 1));
                need(lng.optBoolean("ok"), "long click Hold failed: " + lng);
                read();
                find("Held");
                // Scroll long page to the end.
                boolean reached = false;
                for (int i = 0; i < 25; i++) {
                    if (findOrNull("End") != null) { reached = true; break; }
                    JSONObject sc = call(action("scroll", "scroll").put("down", true));
                    need(sc.optBoolean("ok"), "scroll failed at step " + i + ": " + sc);
                    read();
                    if (!sc.optBoolean("data")) {
                        reached = findOrNull("End") != null;
                        break;
                    }
                }
                need(reached, "did not reach End after scrolling long list");
                need(tree.getInt("above") > 0, "the end of a list has something above it");
                toEdge(false);
                need(findOrNull("End") == null && tree.getInt("above") == 0, "not at the top of the list");
                toEdge(true);
                need(findOrNull("End") != null, "not at the bottom of the list");
                break;
            }
            case "web": {
                // The browser builds its tree after the page is drawn.
                for (int i = 0; i < 30 && (findOrNull("Straw hat 1") == null || !tree.getBoolean("complete") || tree.getInt("below") <= 100); i++) { SystemClock.sleep(200); read(); }
                toEdge(true);
                need(findOrNull("Straw hat 1") == null && tree.getInt("above") > 100, "not at the bottom of the page: " + tree.getInt("above") + "/" + tree.getInt("below"));
                toEdge(false);
                need(findOrNull("Straw hat 1") != null, "not at the top of the page");
                need("link".equals(find("Straw hat 1").getString("role")), "a link is not called one: " + find("Straw hat 1"));
                need(findOrNull("Straw hat 333") == null && tree.getInt("below") > 100 && tree.getInt("above") == 0
                    && tree.getBoolean("complete"), "out of view: " + tree.getInt("above") + "/" + tree.getInt("below") + " complete " + tree.getBoolean("complete"));
                JSONObject reply = call(request("every"));
                need(reply.optBoolean("ok") && reply.getJSONObject("data").getBoolean("complete"), "whole page not read");
                JSONArray all = reply.getJSONObject("data").getJSONArray("nodes");
                JSONObject best = null;
                int hats = 0, last = Integer.MIN_VALUE;
                for (int i = 0; i < all.length(); i++) {
                    JSONObject n = all.getJSONObject(i);
                    if (!n.getString("name").startsWith("Straw hat ")) continue;
                    int top = n.getJSONArray("bounds").getInt(1);
                    if ("link".equals(n.getString("role"))) {
                        need(top > last, "places out of order at " + n);
                        last = top;
                        hats++;
                    }
                    if (n.getString("name").equals("Straw hat 333") && best == null) best = n;
                }
                need(hats == 400 && best != null, "hats on the page: " + hats);
                need(call(request("bring").put("id", best.getString("id")).put("name", "Straw hat 332")).optBoolean("data") == false, "brought something else");
                need(call(request("bring").put("id", best.getString("id")).put("name", "Straw hat 333")).optBoolean("data"), "not brought into view");
                read();
                need(tree.getInt("above") > 100 && tree.getInt("below") > 10, "still at the top");
                need(call(action("click", "Straw hat 333")).optBoolean("ok"), "click failed");
                for (int i = 0; i < 15 && findOrNull("Chosen Straw hat 333") == null; i++) { SystemClock.sleep(100); read(); }
                find("Chosen Straw hat 333");
                break;
            }
            case "dialog": {
                int mainWin = window;
                find("Dialog idle");
                JSONObject open = call(action("click", "Open dialog"));
                need(open.optBoolean("ok"), "click Open dialog failed: " + open);
                waitFront(FIXTURE, mainWin);
                read();
                find("App Dialog");
                JSONObject accept = call(action("click", "Accept"));
                need(accept.optBoolean("ok"), "click Accept in dialog failed: " + accept);
                waitFront(FIXTURE, window);
                read();
                find("Accepted");
                break;
            }
            case "toast": {
                JSONObject show = call(action("click", "Show toast"));
                need(show.optBoolean("ok"), "click Show toast failed: " + show);
                attach(FIXTURE);
                read();
                JSONObject ready = call(action("click", "Ready"));
                need(ready.optBoolean("ok"), "click Ready during toast failed: " + ready);
                read();
                find("Toast ok");
                break;
            }
            case "clock": {
                find("Ping");
                SystemClock.sleep(250);
                read();
                JSONObject ping = call(action("click", "Ping"));
                need(ping.optBoolean("ok"), "click Ping on clock page failed: " + ping);
                read();
                find("Pong");
                break;
            }
            case "number": {
                find("Quantity");
                need(!tree.toString().contains("Card number") && !tree.toString().contains("4111"), "Card number leaked");
                need(!tree.toString().contains("9999"), "Unlabelled number field leaked");
                need(!call(request("picture")).optBoolean("ok"), "picture must be refused when hidden number fields exist");
                JSONObject fill = fillFixtureField("Quantity", "42");
                need(fill.optBoolean("ok"), "fill Quantity failed: " + fill);
                read();
                JSONObject vals = call(request("values")).getJSONObject("data");
                need("42".equals(vals.getString(find("Quantity").getString("id"))), "Quantity mismatch: " + vals);
                JSONObject save = call(action("click", "Save"));
                need(save.optBoolean("ok"), "click Save failed: " + save);
                read();
                find("Qty 42");
                break;
            }
            case "doubletap": {
                JSONArray r = find("Ready for touch").getJSONArray("bounds");
                int x = (r.getInt(0) + r.getInt(2)) / 2;
                int y = r.getInt(3) + 80;
                JSONObject dt = call(request("doubletap").put("x", x).put("y", y));
                need(dt.optBoolean("ok"), "doubletap failed: " + dt);
                read();
                find("Double tapped");
                break;
            }
            case "emoji": {
                JSONObject fill = fillFixtureField("Topic", "Hi\uD83D\uDE00!");
                need(fill.optBoolean("ok"), "fill Topic with emoji failed: " + fill);
                read();
                if (!find("Topic").optBoolean("focused")) {
                    need(call(action("focus", "Topic")).optBoolean("ok"), "focus Topic failed");
                    read();
                }
                call(request("values"));
                need(call(action("delete", "Topic")).optBoolean("ok"), "first delete failed");
                read();
                String v1 = call(request("values")).getJSONObject("data").getString(find("Topic").getString("id"));
                need("Hi\uD83D\uDE00".equals(v1), "expected Hi😀 after first delete, got: " + v1);
                need(call(action("delete", "Topic")).optBoolean("ok"), "emoji delete failed");
                read();
                String v2 = call(request("values")).getJSONObject("data").getString(find("Topic").getString("id"));
                need("Hi".equals(v2), "expected Hi after emoji delete, got: " + v2);
                need(call(action("type", "Topic").put("text", "?")).optBoolean("ok"), "type after emoji delete failed");
                read();
                String v3 = call(request("values")).getJSONObject("data").getString(find("Topic").getString("id"));
                need("Hi?".equals(v3), "caret misplaced after emoji delete, got: " + v3);
                break;
            }
            case "typing": {
                JSONObject ft = call(request("focused_text"));
                need(ft.optBoolean("ok") && !ft.isNull("data"), "focused_text missing: " + ft);
                JSONObject d0 = ft.getJSONObject("data");
                need(!d0.getBoolean("secure") && d0.getBoolean("editable") && d0.getLong("field") > 0, "bad focused_text: " + d0);
                long field = d0.getLong("field");
                JSONObject r1 = call(request("focused_replace").put("field", field).put("expected", "")
                    .put("start", 0).put("end", 0).put("with", "Hello world"));
                need(r1.optBoolean("ok"), "first focused_replace failed: " + r1);
                JSONObject d1 = call(request("focused_text")).getJSONObject("data");
                need("Hello world".equals(d1.getString("text")) && d1.getInt("start") == 11 && d1.getInt("end") == 11, "after first type: " + d1);
                JSONObject r2 = call(request("focused_replace").put("field", field).put("expected", "Hello world")
                    .put("start", 11).put("end", 11).put("with", " again"));
                need(r2.optBoolean("ok"), "second focused_replace failed: " + r2);
                JSONObject d2 = call(request("focused_text")).getJSONObject("data");
                need("Hello world again".equals(d2.getString("text")) && d2.getInt("start") == 17, "after second type: " + d2);
                need(call(request("focused_select").put("field", field).put("expected", "Hello world again")
                    .put("start", 11).put("end", 17)).optBoolean("ok"), "focused_select failed");
                need(call(request("focused_replace").put("field", field).put("expected", "Hello world again")
                    .put("start", 11).put("end", 17).put("with", "")).optBoolean("ok"), "scratch undo failed");
                JSONObject d3 = call(request("focused_text")).getJSONObject("data");
                need("Hello world".equals(d3.getString("text")) && d3.getInt("start") == 11, "after undo: " + d3);
                need(!call(request("focused_replace").put("field", field).put("expected", "wrong")
                    .put("start", 0).put("end", 0).put("with", "x")).optBoolean("ok"), "stale expected was accepted");
                break;
            }
            case "select_edit": {
                JSONObject sel = call(request("selection"));
                need(sel.optBoolean("ok") && !sel.isNull("data"), "selection missing: " + sel);
                JSONObject d0 = sel.getJSONObject("data");
                need(d0.getBoolean("editable") && !d0.getBoolean("secure")
                    && "Dear Sam, hello wrld. Best,".equals(d0.getString("text"))
                    && d0.getInt("start") == 10 && d0.getInt("end") == 20, "bad selection: " + d0);
                long field = d0.getLong("field");
                need(call(request("focused_replace").put("field", field)
                    .put("expected", "Dear Sam, hello wrld. Best,")
                    .put("start", 10).put("end", 20).put("with", "hello world")).optBoolean("ok"), "partial replace failed");
                JSONObject d1 = call(request("focused_text")).getJSONObject("data");
                need("Dear Sam, hello world. Best,".equals(d1.getString("text")), "partial replace text mismatch: " + d1);
                need(call(request("focused_replace").put("field", field)
                    .put("expected", "Dear Sam, hello world. Best,")
                    .put("start", 10).put("end", 21).put("with", "hello wrld")).optBoolean("ok"), "undo replace failed");
                JSONObject d2 = call(request("focused_text")).getJSONObject("data");
                need("Dear Sam, hello wrld. Best,".equals(d2.getString("text")), "undo text mismatch: " + d2);
                break;
            }
            case "back": {
                int firstWin = window;
                find("First page");
                JSONObject go = call(action("click", "Open second"));
                need(go.optBoolean("ok"), "click Open second failed: " + go);
                waitFront(FIXTURE, firstWin);
                read();
                find("Second page");
                JSONObject back = call(new JSONObject().put("op", "back"));
                need(back.optBoolean("ok"), "global back failed: " + back);
                waitFront(FIXTURE, window);
                read();
                find("First page");
                break;
            }
            default: throw new IllegalStateException("unknown screen: " + screen);
        }
    }

    private static String matchElement(String text, String name) {
        Matcher m = Pattern.compile("#(\\d+)\\s+\\S+\\s+\"" + Pattern.quote(name) + "\"").matcher(text);
        return m.find() ? m.group(1) : null;
    }

    private static String userText(JSONObject msg) throws Exception {
        Object c = msg.get("content");
        if (c instanceof String) return (String) c;
        if (c instanceof JSONArray) {
            StringBuilder sb = new StringBuilder();
            JSONArray arr = (JSONArray) c;
            for (int j = 0; j < arr.length(); j++) {
                JSONObject part = arr.getJSONObject(j);
                if ("text".equals(part.optString("type"))) sb.append(part.optString("text"));
            }
            return sb.toString();
        }
        return "";
    }

    static String elementId(JSONObject body, String name) throws Exception {
        JSONArray msgs = body.getJSONArray("messages");
        for (int i = msgs.length() - 1; i >= 0; i--) {
            JSONObject m = msgs.getJSONObject(i);
            if (!"user".equals(m.optString("role"))) continue;
            String text = userText(m);
            for (String line : text.split("\n")) {
                if (line.startsWith("Removed:")) continue;
                if (line.startsWith("Added: ") || line.startsWith("Changed: ")) {
                    String rest = line.substring(line.indexOf(' ') + 1);
                    for (String item : rest.split(" \\| ")) {
                        String id = matchElement(item, name);
                        if (id != null) return id;
                    }
                } else {
                    String id = matchElement(line, name);
                    if (id != null) return id;
                }
            }
            if (text.contains("Elements now (") || text.contains("Elements now:") || text.contains("Elements (")) {
                return null;
            }
        }
        return null;
    }

    private static JSONObject readLineJson(BufferedInputStream in) throws Exception {
        ByteArrayOutputStream line = new ByteArrayOutputStream();
        while (line.size() <= 65535) {
            int c = in.read();
            if (c < 0) break;
            if (c == '\n') return new JSONObject(line.toString("UTF-8"));
            line.write(c);
        }
        throw new IOException("eof");
    }

    private static void sendLineJson(OutputStream out, JSONObject reply) throws IOException {
        out.write((reply.toString() + "\n").getBytes(StandardCharsets.UTF_8));
        out.flush();
    }

    private static boolean authSocket(LocalSocket socket, BufferedInputStream in, String word) throws Exception {
        if (socket.getPeerCredentials().getUid() != android.os.Process.myUid()) return false;
        socket.setSoTimeout(5000);
        return MessageDigest.isEqual(word.getBytes(StandardCharsets.UTF_8),
            readLineJson(in).getString("word").getBytes(StandardCharsets.UTF_8));
    }

    private interface Provider {
        String reply(JSONObject body) throws Exception;
    }

    private static int runEngineOnce(Context app, String requestText, boolean allowConfirm, AtomicInteger confirms, Provider provider) throws Exception {
        String name = "openfall.check." + UUID.randomUUID();
        String word = UUID.randomUUID().toString();
        AtomicBoolean closed = new AtomicBoolean(false);
        LocalServerSocket desktop = new LocalServerSocket(name);
        LocalServerSocket model = new LocalServerSocket(name + ".model");
        java.lang.Process child = null;
        try {
            Thread desktopThread = new Thread(() -> {
                while (!closed.get()) {
                    try (LocalSocket socket = desktop.accept()) {
                        BufferedInputStream in = new BufferedInputStream(socket.getInputStream());
                        OutputStream out = socket.getOutputStream();
                        if (!authSocket(socket, in, word)) continue;
                        socket.setSoTimeout(0);
                        sendLineJson(out, new JSONObject().put("ok", true));
                        while (!closed.get()) {
                            JSONObject q = readLineJson(in);
                            JSONObject reply;
                            try { reply = Hands.handle(q, closed::get); }
                            catch (Exception e) { reply = new JSONObject().put("error", "stale"); }
                            sendLineJson(out, reply);
                        }
                    } catch (Exception ignored) { }
                }
            });
            Thread modelThread = new Thread(() -> {
                while (!closed.get()) {
                    try (LocalSocket socket = model.accept()) {
                        BufferedInputStream in = new BufferedInputStream(socket.getInputStream());
                        OutputStream out = socket.getOutputStream();
                        if (!authSocket(socket, in, word)) continue;
                        sendLineJson(out, new JSONObject().put("ok", true));
                        need(readLineJson(in).getString("url").equals("https://api.openai.com/v1/chat/completions"), "wrong address");
                        DataInputStream input = new DataInputStream(in);
                        int size = input.readInt();
                        if (size <= 0 || size > 4194304) continue;
                        byte[] body = new byte[size];
                        input.readFully(body);
                        JSONObject req = new JSONObject(new String(body, StandardCharsets.UTF_8));
                        String text = provider.reply(req);
                        JSONObject chunk = new JSONObject().put("choices", new JSONArray()
                            .put(new JSONObject().put("delta", new JSONObject().put("content", text))));
                        out.write("200 ok 0\n".getBytes(StandardCharsets.US_ASCII));
                        out.write(("data: " + chunk.toString() + "\n").getBytes(StandardCharsets.UTF_8));
                        out.write("data: [DONE]\n".getBytes(StandardCharsets.UTF_8));
                        out.flush();
                    } catch (Exception ignored) { }
                }
            });
            desktopThread.start();
            modelThread.start();

            File home = app.getFilesDir();
            ProcessBuilder builder = new ProcessBuilder(app.getApplicationInfo().nativeLibraryDir + "/libopenfall.so",
                "run", "--provider", "openai").directory(home);
            Map<String, String> env = builder.environment();
            env.put("OPENFALL_PARENT", Integer.toString(android.os.Process.myPid()));
            env.put("OPENFALL_SOCKET", name);
            env.put("OPENFALL_WORD", word);
            env.put("OPENFALL_ASKS", "voice");
            env.put("OPENFALL_BAR_STATUS", "1");
            env.put("OPENFALL_OVERLAY", "0");
            env.put("HOME", home.getPath());
            env.put("OPENFALL_HOME", home.getPath());
            env.put("TMPDIR", app.getCacheDir().getPath());
            child = builder.start();
            final OutputStream stdin = child.getOutputStream();
            final java.lang.Process proc = child;
            Thread stderr = new Thread(() -> {
                try (BufferedReader err = new BufferedReader(new InputStreamReader(proc.getErrorStream(), StandardCharsets.UTF_8))) {
                    String line;
                    while ((line = err.readLine()) != null) {
                        if (line.startsWith("\001confirm ")) {
                            JSONObject c = new JSONObject(line.substring(9));
                            int n = c.getInt("n");
                            confirms.incrementAndGet();
                            Log.i(TAG, "engine confirm #" + n + " -> " + (allowConfirm ? "yes" : "no"));
                            synchronized (stdin) {
                                stdin.write(((allowConfirm ? "\001yes " : "\001no ") + n + "\n").getBytes(StandardCharsets.UTF_8));
                                stdin.flush();
                            }
                        }
                    }
                } catch (Exception ignored) { }
            });
            Thread stdout = new Thread(() -> {
                try (BufferedReader out = new BufferedReader(new InputStreamReader(proc.getInputStream(), StandardCharsets.UTF_8))) {
                    while (out.readLine() != null) { }
                } catch (Exception ignored) { }
            });
            stderr.start();
            stdout.start();
            synchronized (stdin) {
                stdin.write((requestText + "\n").getBytes(StandardCharsets.UTF_8));
                stdin.flush();
            }
            need(child.waitFor(30, TimeUnit.SECONDS), "engine timed out after 30s");
            stderr.join(2000);
            stdout.join(2000);
            return child.exitValue();
        } finally {
            closed.set(true);
            if (child != null && child.isAlive()) child.destroyForcibly();
            try { desktop.close(); } catch (IOException ignored) { }
            try { model.close(); } catch (IOException ignored) { }
        }
    }

    private void runEngineFlow(Context app) throws Exception {
        // Run 1: 10 steps over fixture pages ending in "Send", answered "no" -> count stays 0.
        AtomicInteger step = new AtomicInteger(0);
        AtomicInteger confirms1 = new AtomicInteger(0);
        String[] planError = new String[1];
        runEngineOnce(app, "Fill the form, update the details page, and send, ask me first", false, confirms1, prompt -> {
            int s = step.getAndIncrement();
            String id;
            switch (s) {
                case 0: id = elementId(prompt, "Topic"); return id != null ? "fill " + id + " \"Sky\"" : fail(planError, s, "Topic");
                case 1: id = elementId(prompt, "Quantity"); return id != null ? "fill " + id + " \"4\"" : fail(planError, s, "Quantity");
                case 2: id = elementId(prompt, "Star"); return id != null ? "click " + id : fail(planError, s, "Star");
                case 3: id = elementId(prompt, "More"); return id != null ? "click " + id : fail(planError, s, "More");
                case 4: id = elementId(prompt, "Note"); return id != null ? "fill " + id + " \"Blue\"" : fail(planError, s, "Note");
                case 5: id = elementId(prompt, "Urgent"); return id != null ? "click " + id : fail(planError, s, "Urgent");
                case 6: id = elementId(prompt, "Apply"); return id != null ? "click " + id : fail(planError, s, "Apply");
                case 7: id = elementId(prompt, "Back"); return id != null ? "click " + id : fail(planError, s, "Back");
                case 8: id = elementId(prompt, "Topic"); return id != null ? "fill " + id + " \"Sky 2\"" : fail(planError, s, "Topic");
                case 9: id = elementId(prompt, "Send"); return id != null ? "click " + id : fail(planError, s, "Send");
                default: return "done \"Stopped\"";
            }
        });
        need(planError[0] == null, planError[0]);
        need(step.get() >= 10, "expected 10 steps, ran " + step.get());
        need(confirms1.get() == 1, "expected 1 confirmation prompt on Send (no), got " + confirms1.get());
        attach(FIXTURE);
        read();
        find("Sent 0");
        need(!tree.toString().contains("Count 1"), "Send ran despite answering no");

        // Run 2: click Send and answer "yes" -> count becomes exactly 1.
        AtomicInteger step2 = new AtomicInteger(0);
        AtomicInteger confirms2 = new AtomicInteger(0);
        String[] planError2 = new String[1];
        int code2 = runEngineOnce(app, "Send the form, ask me first", true, confirms2, prompt -> {
            int s = step2.getAndIncrement();
            if (s == 0) {
                String id = elementId(prompt, "Send");
                return id != null ? "click " + id : fail(planError2, s, "Send");
            }
            return "done \"Sent once\"";
        });
        need(planError2[0] == null, planError2[0]);
        need(code2 == 0, "engine run 2 exited with " + code2);
        need(confirms2.get() == 1, "expected 1 confirmation prompt on Send (yes), got " + confirms2.get());
        attach(FIXTURE);
        read();
        find("Sent 1");
        find("Count 1");
        need(!tree.toString().contains("Count 2"), "Send ran more than once");
    }

    private static String fail(String[] out, int step, String name) {
        out[0] = "engine step " + step + " could not find \"" + name + "\"";
        return "done \"missing " + name + "\"";
    }
}
