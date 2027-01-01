package org.openfall;

import android.Manifest;
import android.app.KeyguardManager;
import android.content.*;
import android.content.pm.PackageManager;
import android.net.ConnectivityManager;
import android.net.Network;
import android.os.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.Map;
import java.util.HashSet;
import java.util.Set;
import java.util.concurrent.*;
import org.json.JSONObject;

final class Session {
    private static Session instance;
    static Session get(Context c) {
        if (instance == null) instance = new Session(c.getApplicationContext());
        return instance;
    }

    final Context app;
    final Turn turn = new Turn();
    final LearnWatch learnWatch = new LearnWatch();
    final Voice voice;
    final Handler ui = new Handler(Looper.getMainLooper());
    Main screen;
    Work work;
    Job job;
    Recording recording;
    android.net.Uri recordingFile, recordingReply;
    private Parts waiting;
    private String waitingQuestion;
    String taskList() { return job != null && job.parts != null ? job.parts.list(false) : step; }
    String step = "", reply = "", question = "";
    boolean typing;
    boolean dictating;
    boolean copyable;
    String lastEdit = "";
    boolean active, listening, expanded, computer, offeringAuto;
    private long addressedUntil, endedAt = -1000000;
    private Meaning meaning;
    private Set<String> shortcuts = new HashSet<>();
    private boolean loadingSpeech;
    private final Runnable due = () -> { laterRequested = true; checkLater(); };
    private final Runnable expireAutoOffer = () -> { if (offeringAuto) cancelAutoOffer(); };
    private boolean checkingLater, laterRequested;
    private int lifetime, jobStops;
    private boolean stoppingJob;
    private JSONObject waitingDue;
    private long waitingSince;
    private final java.util.Map<String, JSONObject> miniPending = new java.util.HashMap<>();
    String action = "", retry = "", words = "";
    // What was asked when the AI could not go on. It is offered again once that is set right.
    private String unasked = "";
    String preview = "", draft = "";
    android.graphics.Bitmap picture;
    /** The pictures of an answer, and which of them is shown. */
    Drawing drawing;
    int page;
    private final Runnable nextPage = () -> turn(1);

    void turn(int by) {
        ui.removeCallbacks(nextPage);
        if (drawing == null || page+by < 0 || page+by >= drawing.pages.length) return;
        page += by;
        picture = drawing.pages[page];
        if (page+1 < drawing.pages.length) ui.postDelayed(nextPage,drawing.time[page]);
        draw();
    }
    private volatile java.lang.Process linkedListener;
    private ConnectivityManager.NetworkCallback linkNetwork;
    volatile boolean linking;
    final Runnable hide = () -> { dismiss(); draw(); };

    void dismiss() {
        ui.removeCallbacks(hide);
        reply = action = retry = "";
        copyable = false;
        picture = null;
        drawing = null;
        page = 0;
        ui.removeCallbacks(nextPage);
        recordingReply = null;
        expanded = false;
    }

    void copyReply() {
        if (reply.isEmpty()) return;
        ClipboardManager cm = app.getSystemService(ClipboardManager.class);
        if (cm != null) cm.setPrimaryClip(ClipData.newPlainText("Openfall", reply));
        android.widget.Toast.makeText(app, "Copied", android.widget.Toast.LENGTH_SHORT).show();
    }

    void expand() {
        expanded = !expanded;
        ui.removeCallbacks(hide);
        if (!expanded) ui.postDelayed(hide,5500);
        draw();
    }

    void recover() {
        if ("retry".equals(action)) submit(retry,false);
        else if ("key".equals(action)) {
            unasked = retry;
            dismiss();
            pause();
            app.startActivity(new Intent(app,Main.class).setAction("org.openfall.KEY").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        }
    }

    void start(boolean text) {
        if (locked()) return;
        active = true;
        typing = text || !mic();
        listening = !typing;
        addressedUntil = listening ? SystemClock.elapsedRealtime()+20000 : 0;
        liveFailed = false;
        if (listening) refreshSpeech();
        if (!running()) dismiss();
        Update.look(this,false);
        try { app.startForegroundService(new Intent(app,Work.class)); }
        catch (RuntimeException denied) { blocked(); }
        draw();
    }

    void ready() {
        if (running() && !job.started) {
            job.started = true;
            new Thread(job).start();
        }
        if (turn.pending != 0) ask();
        else voice.listen();
        laterChanged();
        draw();
    }

    void pause() {
        voice.abandonEnrollment();
        listening = typing = false;
        voice.quiet();
        if (!running()) closeLive();
        draw();
    }

    void toggle() {
        if (typing) {
            typing = false;
            resumeLater();
            voice.listen();
            draw();
        } else if (listening) pause();
        else {
            try { app.startActivity(Main.listen(app)); }
            catch (RuntimeException denied) { type(); }
        }
    }

    void settings() {
        try { app.startActivity(new Intent(app,Main.class).setAction("org.openfall.SETTINGS").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)); }
        catch (RuntimeException denied) { }
    }

    void speak() {
        typing = false;
        if (listening) { voice.listen(); draw(); }
        else toggle();
    }

    void blocked() {
        if (!locked()) android.widget.Toast.makeText(app,
            "Android blocked Openfall in the background. Allow it under Battery in Settings.",
            android.widget.Toast.LENGTH_LONG).show();
        active = false;
        end();
    }

    void end() {
        unasked = "";
        voice.abandonEnrollment();
        stopRecording();
        learnWatch.abort();
        boolean was = active;
        active = listening = typing = offeringAuto = false;
        lastEdit = "";
        lifetime++;
        ui.removeCallbacks(due);
        ui.removeCallbacks(expireAutoOffer);
        ReminderAlarm.sync(app);
        voice.quiet();
        finish("");
        closeLive();
        if (work != null) work.end();
        if (was && !locked()) android.widget.Toast.makeText(app,"Session ended",android.widget.Toast.LENGTH_SHORT).show();
    }

    private Session(Context c) { app = c; voice = new Voice(this,c); }

    boolean saving;
    String saved;
    String selectedModel(Ai ai) {
        if (ai == null) return "";
        return app.getSharedPreferences("setup", 0).getString("model_" + ai.name(), "").trim();
    }
    String customBase() { return Ai.normalizeCustomBase(app.getSharedPreferences("setup", 0).getString("custom_base", "")); }

    void removeKey() {
        saving = true;
        bySigning = false;
        stopSigning();
        new Thread(() -> {
            String result = "";
            try {
                Vault vault = new Vault(app);
                vault.leave();
                vault.save(Ai.OPENAI, "", false);
                app.getSharedPreferences("setup", 0).edit().remove("custom_base").apply();
            } catch (Exception failed) {
                result = "Android couldn’t remove the key, unlock your phone and try again.";
            }
            String told = result;
            ui.post(() -> {
                saving = false;
                saved = told;
                if (screen != null) screen.saved();
            });
        }).start();
    }

    // A sign-in that is under way in the browser. A new one, or a key, takes its place.
    private volatile SignIn.Door door;
    boolean signing() { return door != null; }
    void stopSigning() {
        SignIn.Door old = door;
        door = null;
        if (old != null) old.close();
    }
    void signIn(Ai ai) {
        if (saving) return;
        stopSigning();
        SignIn.Door mine;
        try { door = mine = ai == Ai.CHATGPT ? SignIn.chatGptDoor() : new SignIn.Door(0,"/callback"); }
        catch (IOException none) { signed("The browser can’t come back to Openfall on this phone. Use a key instead."); return; }
        SignIn.Browser browser = url -> ui.post(() -> {
            if (door != mine) return;
            try { Endpoint.browse(screen != null ? screen : app,url); }
            catch (RuntimeException none) { stopSigning(); signed("There is no browser on this phone. Use a key instead."); }
        });
        new Thread(() -> {
            String result = "";
            try (SignIn.Door waits = mine) {
                String value = ai == Ai.CHATGPT ? SignIn.chatGpt(app,waits,browser,300000) : SignIn.openRouter(waits,browser,300000);
                if (door != mine) return;
                Vault vault = new Vault(app);
                vault.leave();
                vault.save(ai,value);
                app.getSharedPreferences("setup",0).edit().remove("custom_base").apply();
            } catch (SignIn.Problem told) { result = told.getMessage(); }
            catch (Exception failed) { result = "Android couldn’t save the sign-in, unlock your phone and try again."; }
            String told = result;
            ui.post(() -> {
                if (door != mine) return;
                door = null;
                signed(told);
                // Back from the browser.
                try { app.startActivity(new Intent(app,Main.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)); } catch (RuntimeException denied) { }
                if (told.isEmpty()) offerAgain();
            });
        }).start();
    }
    boolean bySigning;
    private void signed(String told) {
        bySigning = true;
        saved = told;
        if (screen != null) screen.saved();
    }

    // Tried once with the service: only a clear no keeps a key out, not a missing connection.
    // For custom servers, address and key are saved together only on success.
    void save(Ai ai, String given, String customBase) {
        saving = true;
        bySigning = false;
        stopSigning();
        String root = ai == Ai.CUSTOM ? Ai.normalizeCustomBase(customBase) : ai.base;
        boolean allowEmpty = ai == Ai.CUSTOM && Ai.isLocalBase(root);
        new Thread(() -> {
            String result = "", value = given;
            boolean offline = false;
            try {
                if (result.isEmpty() && !root.isEmpty() && (!value.isEmpty() || allowEmpty)
                    && Provider.wrong(Endpoint.open(root + ai.probe), ai, value.getBytes(StandardCharsets.UTF_8)))
                    result = ai.title + " doesn’t know this key. Copy it again and paste all of it.";
            } catch (IOException lost) { offline = true; }
            try {
                if (result.isEmpty()) {
                    Vault vault = new Vault(app);
                    vault.leave();
                    vault.save(ai, value, allowEmpty);
                    SharedPreferences.Editor ed = app.getSharedPreferences("setup", 0).edit();
                    if (ai == Ai.CUSTOM) ed.putString("custom_base", root);
                    else ed.remove("custom_base");
                    ed.apply();
                }
            } catch (Exception failed) {
                result = "Android couldn’t save the key, unlock your phone and try again.";
            }
            String told = result;
            boolean unchecked = offline;
            ui.post(() -> {
                saving = false;
                saved = told;
                if (screen != null) screen.saved();
                if (told.isEmpty()) {
                    if (unchecked && !locked()) android.widget.Toast.makeText(app,
                        ai == Ai.CUSTOM ? "Saved, but your server doesn’t answer yet."
                            : "Saved the " + ai.title + " key, but there is no internet connection to check it yet.",
                        android.widget.Toast.LENGTH_LONG).show();
                    offerAgain();
                }
            });
        }).start();
    }

    private void offerAgain() {
        String again = unasked;
        unasked = "";
        if (again.isEmpty() || !active || running() || locked()) return;
        dismiss();
        reply = "Saved. Shall I go on with what you asked?";
        action = "retry";
        retry = again;
        ui.postDelayed(hide,30000);
        draw();
    }

    boolean running() { return job != null; }
    boolean locked() {
        return !app.getSystemService(PowerManager.class).isInteractive()
            || app.getSystemService(KeyguardManager.class).isKeyguardLocked();
    }
    boolean mic() {
        return app.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED;
    }
    boolean canListen() { return active && listening && work != null && mic() && !locked() && !typing && preview.isEmpty(); }

    void draw() {
        if (screen != null) screen.render();
        Hands.show(this);
        if (work != null) work.update();
    }

    void type() {
        if (!active || work == null) {
            try { app.startActivity(Main.listen(app).putExtra("type",true)); }
            catch (RuntimeException denied) { }
            return;
        }
        typing = true;
        voice.abandonEnrollment();
        voice.quiet();
        draw();
    }

    ProcessBuilder engine(String... args) {
        File home = app.getFilesDir();
        java.util.ArrayList<String> command = new java.util.ArrayList<>();
        command.add(app.getApplicationInfo().nativeLibraryDir + "/libopenfall.so");
        java.util.Collections.addAll(command,args);
        ProcessBuilder result = new ProcessBuilder(command).directory(home);
        result.environment().put("OPENFALL_PARENT",Integer.toString(android.os.Process.myPid()));
        result.environment().put("OPENFALL_HOME",home.getPath());
        result.environment().put("HOME",home.getPath());
        result.environment().put("TMPDIR",app.getCacheDir().getPath());
        return result;
    }

    java.lang.Process linkProcess(String action) throws IOException {
        return engine("link",action).redirectError(new File("/dev/null")).start();
    }

    synchronized void stopLinkedListener() {
        java.lang.Process old = linkedListener;
        linkedListener = null;
        if (old != null) old.destroy();
    }

    void linkedReady() {
        if (linking || !new File(app.getFilesDir(),"linked.db").isFile()) return;
        if (linkNetwork == null) {
            ConnectivityManager.NetworkCallback callback = new ConnectivityManager.NetworkCallback() {
                @Override public void onAvailable(Network network) { ui.post(Session.this::syncLinks); }
            };
            try {
                app.getSystemService(ConnectivityManager.class).registerDefaultNetworkCallback(callback);
                linkNetwork = callback;
            } catch (RuntimeException unavailable) { }
        }
        syncLinks();
    }

    void syncLinks() {
        if (linking || !new File(app.getFilesDir(),"linked.db").isFile()) return;
        new Thread(() -> {
            try {
                synchronized (this) {
                    if (linking) return;
                    if (linkedListener == null || !linkedListener.isAlive()) linkedListener = linkProcess("listen");
                }
                java.lang.Process sync = linkProcess("sync");
                sync.getOutputStream().close();
                sync.waitFor();
            } catch (Exception unavailable) { }
        }).start();
    }

    void stopLinks() {
        ConnectivityManager.NetworkCallback callback = linkNetwork;
        linkNetwork = null;
        if (callback != null) try { app.getSystemService(ConnectivityManager.class).unregisterNetworkCallback(callback); }
        catch (RuntimeException ignored) { }
        stopLinkedListener();
    }

    private void connected(Map<String,String> env, Bridge link) {
        if (link.ai == Ai.OPENFALL) env.put("OPENAI_BASE_URL",link.ai.base);
        else if (link.ai == Ai.CUSTOM && !customBase().isEmpty()) env.put("OPENAI_BASE_URL",customBase());
        if (link.ai == Ai.CHATGPT) env.put("OPENFALL_CHATGPT_MODELS",SignIn.offered(app));
        env.put("OPENFALL_SOCKET",link.name);
        env.put("OPENFALL_WORD",link.word);
    }

    // The chosen AI says whether a watched window meets its condition. Null without an AI.
    JSONObject judge(JSONObject window) throws Exception {
        try (Bridge link = new Bridge(this)) {
            if (link.ai == null) return null;
            ProcessBuilder builder = engine("later","judge",link.ai.engine,selectedModel(link.ai))
                .redirectError(new File("/dev/null"));
            connected(builder.environment(),link);
            java.lang.Process child = builder.start();
            Runnable late = child::destroy;
            ui.postDelayed(late,30000);
            try {
                new Thread(link::serve).start();
                try (java.io.OutputStream out = child.getOutputStream()) { out.write(window.toString().getBytes(StandardCharsets.UTF_8)); }
                ByteArrayOutputStream bytes = new ByteArrayOutputStream();
                try (InputStream in = child.getInputStream()) {
                    byte[] part = new byte[4096];
                    for (int n; (n = in.read(part)) != -1 && bytes.size() < 65536;) bytes.write(part,0,n);
                }
                if (child.waitFor() != 0) throw new IOException("No answer");
                return new JSONObject(bytes.toString("UTF-8"));
            } finally { ui.removeCallbacks(late); child.destroy(); }
        }
    }

    String setting(String... args) throws Exception {
        return settingInput(null, args);
    }

    String settingInput(String input, String... args) throws Exception {
        java.lang.Process child = engine(args).redirectError(new File("/dev/null")).start();
        try {
            if (input != null) {
                child.getOutputStream().write(input.getBytes(StandardCharsets.UTF_8));
                child.getOutputStream().flush();
            }
            child.getOutputStream().close();
            int limit = args.length > 0 && "log".equals(args[0]) ? 30 * (48 * 1024 + 1) + 1 : 131072;
            ByteArrayOutputStream bytes = new ByteArrayOutputStream();
            try (InputStream in = child.getInputStream()) {
                byte[] part = new byte[4096];
                for (int n; (n = in.read(part)) != -1;) {
                    if (bytes.size()+n > limit) throw new IOException("Engine output too long");
                    bytes.write(part,0,n);
                }
            }
            if (child.waitFor() != 0) throw new IOException("Engine command failed");
            return new String(bytes.toByteArray(),StandardCharsets.UTF_8).trim();
        } finally { if (child.isAlive()) child.destroyForcibly(); }
    }

    LiveVoice live;
    private boolean liveFailed;

    // Speech goes straight to the service, for those who switched it on. Anything else uses the phone's own recognition.
    boolean liveVoice() {
        if (liveFailed || !app.getSharedPreferences("setup",0).getBoolean("live_voice",false)
            || voice.printOn() || voice.enrolling() || job != null && job.live == null) return false;
        Ai ai = new Vault(app).ai();
        return ai != null && ai.speaks();
    }

    void setLiveVoice(boolean on) {
        app.getSharedPreferences("setup",0).edit().putBoolean("live_voice",on).apply();
        liveFailed = false;
        if (running()) return;
        closeLive();
        voice.quiet();
        voice.listen();
        draw();
    }

    OutputStream openLive() {
        if (live == null) {
            live = new LiveVoice(this);
            new Thread(live).start();
        }
        return live.sink;
    }

    void closeLive() {
        LiveVoice old = live;
        live = null;
        if (old != null) old.close();
    }

    Job beginLive(LiveVoice from) {
        if (from != live || running() || locked()) return null;
        words = "";
        begin(new Job(from));
        return job;
    }

    void liveEnded(LiveVoice from, String why, long lasted) {
        if (from != live) return;
        live = null;
        voice.quiet();
        // A service ends a long talk by itself. One that ends at once would do so again.
        if (lasted < 60000) liveFailed = true;
        if (job != null && job.live == from) finish(why.isEmpty() ? "The connection was lost." : why);
        else {
            if (liveFailed && active && !locked()) {
                dismiss();
                reply = (why.isEmpty() ? "Live voice is not available." : why) + " I’m listening the usual way.";
                ui.postDelayed(hide,8000);
            }
            voice.listen();
        }
        draw();
    }

    // Said into a live talk, and done by the app itself.
    boolean local(String text) {
        if (locked() || text.isEmpty()) return false;
        String called = Turn.addressed(text);
        String request = called == null ? text.trim() : called;
        if (learnWatch.handleCommand(this,request) || recordingCommand(request,true)) return true;
        if (!offeringAuto && Turn.autoWish(request) == null && Look.wish(request) == null) return false;
        submit(request,true,false);
        return true;
    }

    void refreshSpeech() {
        if (!active || loadingSpeech) return;
        loadingSpeech = true;
        Meaning loaded = meaning;
        new Thread(() -> {
            Meaning model = loaded;
            if (model == null) {
                try (InputStream in = app.getAssets().open("meant.bin")) { model = new Meaning(in); }
                catch (IOException unavailable) {}
            }
            Set<String> keys = null;
            try {
                org.json.JSONArray list = new org.json.JSONArray(setting("memory","shortcut-phrases"));
                keys = new HashSet<>();
                for (int i = 0; i < list.length(); i++) keys.add(list.getString(i));
            } catch (Exception unavailable) {}
            try {
                org.json.JSONArray starts = new org.json.JSONArray(setting("phone-typing-starts"));
                if (keys == null) keys = new HashSet<>();
                for (int i = 0; i < starts.length(); i++) keys.add(starts.getString(i));
            } catch (Exception unavailable) {}
            try {
                org.json.JSONArray routines = new org.json.JSONArray(setting("watch", "list"));
                if (keys == null) keys = new HashSet<>();
                for (int i = 0; i < routines.length(); i++) {
                    String rn = routines.getJSONObject(i).optString("name", "");
                    if (!rn.isEmpty()) keys.add(Turn.shortcut(rn));
                }
            } catch (Exception unavailable) {}
            Meaning result = model;
            Set<String> phrases = keys;
            ui.post(() -> {
                meaning = result;
                if (phrases != null) shortcuts = phrases;
                loadingSpeech = false;
            });
        }).start();
    }

    void laterChanged() {
        ui.removeCallbacks(due);
        laterRequested = true;
        ReminderAlarm.sync(app);
        Hands.reloadTriggers();
        resumeLater();
    }

    void showNotice(String message) {
        if (locked() || message == null || message.isEmpty()) return;
        dismiss();
        reply = message;
        ui.postDelayed(hide, Math.min(30000, 5000 + reply.length() * 55L));
        draw();
    }

    private final java.util.ArrayDeque<JSONObject> waitingTriggers = new java.util.ArrayDeque<>();

    void deliverTrigger(JSONObject task) {
        String text = task.optString("text", "").trim();
        if (text.isEmpty()) return;
        if (task.optBoolean("remind", false)) {
            ReminderAlarm.post(app, "⏰ " + text);
            if (!locked()) showNotice(text);
            return;
        }
        if (!active || work == null || locked() || running() || typing) {
            if (waitingDue != null) { if (waitingTriggers.size() < 10) waitingTriggers.add(task); return; }
            waitingDue = task;
            waitingSince = SystemClock.elapsedRealtime();
            laterRequested = true;
            return;
        }
        begin(new Job(text, false, false, task));
        draw();
    }

    private void resumeLater() {
        if (laterRequested && active && work != null && !locked() && !running() && !typing) {
            ui.removeCallbacks(due);
            ui.post(due);
        }
    }

    private void checkLater() {
        if (checkingLater || stoppingJob || !active || work == null || locked() || running() || typing) return;
        laterRequested = false;
        if (waitingDue != null) {
            JSONObject result = waitingDue;
            waitingDue = waitingTriggers.poll();
            laterRequested = waitingDue != null;
            try {
                if (result.has("text") && !result.has("question") && SystemClock.elapsedRealtime()-waitingSince > 1800000)
                    result.put("question","“"+result.optString("text")+"” was due earlier, and I could not do it then. Shall I do it now?");
            } catch (org.json.JSONException impossible) { }
            deliverDue(result);
            return;
        }
        checkingLater = true;
        int session = lifetime, stops = jobStops;
        new Thread(() -> {
            JSONObject result = null;
            try { if (!locked()) result = new JSONObject(setting("later","phone-due")); }
            catch (Exception unavailable) {}
            JSONObject found = result;
            ui.post(() -> {
                checkingLater = false;
                if (found == null || stops != jobStops && found.optBoolean("job")) { resumeLater(); return; }
                if (session != lifetime || !active || locked() || running() || typing) {
                    laterRequested = true;
                    // The engine has already taken it off its list: kept here until it can be done.
                    if (found.has("text") || found.has("message")) {
                        if (waitingDue == null) { waitingDue = found; waitingSince = SystemClock.elapsedRealtime(); }
                        else waitingTriggers.add(found);
                    }
                    resumeLater();
                    return;
                }
                if (laterRequested && found.has("at")) resumeLater();
                else deliverDue(found);
            });
        }).start();
    }

    private void deliverDue(JSONObject dueTask) {
        ReminderAlarm.schedule(app, dueTask.optLong("remind_at", 0));
        if (dueTask.has("at")) {
            long delay = dueTask.optLong("at")*1000 - System.currentTimeMillis();
            ui.postDelayed(due,Math.max(250,delay));
        } else if (dueTask.has("message")) {
            String message = dueTask.optString("message");
            if (screen != null) android.widget.Toast.makeText(app,message,android.widget.Toast.LENGTH_LONG).show();
            finish(message);
            ui.removeCallbacks(due);
            ui.postDelayed(due,4000);
        } else if (dueTask.has("text")) {
            laterRequested = true;
            begin(new Job(dueTask.optString("text"),false,false,dueTask));
            draw();
        }
    }

    void heard(String text) {
        if (!canListen()) return;
        if (Turn.stop(text)) { if (!learnWatch.stopped(this)) stop(); return; }
        String called = Turn.addressed(text);
        String request = called == null ? text.trim() : called;
        if (!Turn.valid(request)) return;
        if (learnWatch.active() && learnWatch.handleCommand(this, request)) return;
        if (RecordingRequest.heardImmediate(request, recording != null) && recordingCommand(request,true)) return;
        if (turn.pending != 0) {
            if (answer(turn.pending,request) || job == null) return;
            if (job.remote) { if (called != null) submit(request,true,false); }
            // "No, the other one": not this step, and what they want instead.
            else if (called != null && !Turn.polite(request) || Turn.correction(request) && request.contains(" ")) {
                answer(turn.pending,"no");
                submit(request,true,false);
            }
            return;
        }
        boolean first = first();
        double since = (SystemClock.elapsedRealtime()-endedAt)/1000.0;
        boolean explicit = called != null || !running() && shortcuts.contains(Turn.shortcut(request));
        if (!explicit && !first && Turn.polite(request)) return;
        String bare = Turn.bare(request);
        double score = Turn.certain(bare) ? 1 : meaning == null ? 0 : meaning.score(bare,false);
        if (meaning != null && (running() || since < 90)) score = Math.max(score,meaning.score(bare,true));
        if (running() && job.remote && !explicit) {
            if (Turn.picture(request) || Turn.correction(request) && score >= 0.5) submit(request,true,false);
        } else if (explicit || first && !Turn.polite(request) || score >= Turn.limit(request,running(),since)) {
            submit(request,true,false);
        } else if (running() && (score >= 0.15 || Turn.correction(request)) || since < 90 && score >= 0.3) {
            // In doubt: the agent, which knows what it is doing, finds out whether it was for it.
            submit(request,true,true);
        }
    }

    boolean dictateHeard(String text) {
        if (!dictating || job == null || locked()) return false;
        if (!Turn.valid(text)) return true;
        job.write("\001type " + text.trim());
        return true;
    }

    // They have just turned the microphone on: what comes now is for it, and is shown as it is said.
    boolean first() { return !running() && SystemClock.elapsedRealtime() <= addressedUntil; }

    void submit(String text, boolean speech) { submit(text,speech,false); }

    boolean autoMode() { return app.getSharedPreferences("setup", 0).getBoolean("auto", false); }

    void setAuto(boolean on) {
        offeringAuto = false;
        ui.removeCallbacks(expireAutoOffer);
        app.getSharedPreferences("setup", 0).edit().putBoolean("auto", on).apply();
        if (job != null && !job.remote) job.write(on ? "\001auto on" : "\001auto off");
        reply = on ? "Auto mode is on ⚡️ I won’t ask any more" : "Auto mode is off 👍 I ask before risky steps again";
        ui.removeCallbacks(hide);
        ui.postDelayed(hide, 4500);
        draw();
    }

    void offerAuto() {
        if (autoMode()) {
            reply = "Auto mode is on. Say “auto mode off” to end it";
            ui.removeCallbacks(hide);
            ui.postDelayed(hide, 4000);
            draw();
            return;
        }
        typing = false;
        dismiss();
        offeringAuto = true;
        ui.removeCallbacks(expireAutoOffer);
        ui.postDelayed(expireAutoOffer, 60000L);
        draw();
    }

    void cancelAutoOffer() {
        offeringAuto = false;
        ui.removeCallbacks(expireAutoOffer);
        reply = "Auto mode stays off.";
        ui.removeCallbacks(hide);
        ui.postDelayed(hide, 3500);
        draw();
    }

    private void submit(String text, boolean speech, boolean ambient) {
        if (locked()) return;
        if (Turn.stop(text)) { if (!learnWatch.stopped(this)) stop(); return; }
        if (!Turn.valid(text) || !active || work == null) return;
        if (!ambient) unasked = "";
        if (!ambient && learnWatch.handleCommand(this, text)) return;
        if (!ambient && recordingCommand(text,speech)) return;
        Boolean autoWish = Turn.autoWish(text);
        if (autoWish != null) {
            if (Boolean.TRUE.equals(autoWish)) offerAuto();
            else setAuto(false);
            return;
        }
        if (offeringAuto) {
            Boolean yn = Turn.reply(text);
            if (Boolean.FALSE.equals(yn)) { cancelAutoOffer(); return; }
            if (Boolean.TRUE.equals(yn)) {
                step = "Tap Turn On to switch on auto mode";
                draw();
                return;
            }
            offeringAuto = false;
            ui.removeCallbacks(expireAutoOffer);
        }
        if (!ambient && job != null && job.parts != null && text.toLowerCase(java.util.Locale.ROOT).startsWith("stop ")) {
            Parts group = job.parts;
            int hit = group.named(text);
            if (hit >= 0) {
                group.record(hit,"stopped",false);
                if (hit == group.at) { job.cancel(); advance(group); }
                draw();
            }
            return;
        }
        if (job != null && job.remote && Turn.picture(text)) {
            job.write("picture");
            typing = false;
            draw();
            return;
        }
        if (turn.pending != 0) {
            if (!answer(turn.pending,text)) {
                if (job != null && job.remote && Turn.valid(text)) {
                    turn.ask(0);
                    question = "";
                    voice.quiet();
                    job.write(Turn.more(text,false));
                    step = "Working…";
                    voice.listen();
                } else step = "Say yes or no, or tap below";
                draw();
            }
            return;
        }
        typing = false;
        Look.Wish lookWish = Look.wish(text);
        if (lookWish != null) {
            SharedPreferences prefs = app.getSharedPreferences("setup", 0);
            lookWish.applyTo(Look.load(prefs)).save(prefs);
            Hands.sampleLook();
            reply = lookWish.reply();
            ui.removeCallbacks(hide);
            ui.postDelayed(hide, 3500);
            draw();
            return;
        }
        if (running()) {
            job.write(Turn.more(text,ambient));
            voice.listen();
        } else if (waiting != null && !ambient) {
            Parts group = waiting;
            waiting = null;
            begin(new Job(text.trim(),speech,false,null,group,waitingQuestion));
        } else begin(new Job(text.trim(),speech,ambient,null));
        draw();
    }

    boolean recordingCommand(String text, boolean spoken) {
        Island island = Hands.currentIsland();
        RecordingRequest command = RecordingRequest.parse(text,
            recordingReply != null && island != null && island.recordingCardShown());
        if (command == null) return false;
        switch (command.kind()) {
            case STOP:
                typing = false;
                if (recording != null) stopRecording();
                else android.widget.Toast.makeText(app,"No recording is running.",android.widget.Toast.LENGTH_SHORT).show();
                voice.listen();
                draw();
                return true;
            case SHARE:
            case SHOW:
                if (recordingFile == null || turn.pending != 0 || running() || offeringAuto || Recording.consentOpen) return false;
                typing = false;
                Recording.file(this,recordingFile,command.kind() == RecordingRequest.Kind.SHARE);
                voice.listen();
                draw();
                return true;
            case START:
                if (offeringAuto || turn.pending != 0) return false;
                if (running() && !command.task().isEmpty()) {
                    android.widget.Toast.makeText(app,"Finish the current task first.",android.widget.Toast.LENGTH_SHORT).show();
                    return true;
                }
                if (startRecording(command,spoken,null) == null)
                    android.widget.Toast.makeText(app,"Recording is already open or unavailable.",android.widget.Toast.LENGTH_SHORT).show();
                return true;
        }
        return false;
    }

    private Recording startRecording(RecordingRequest command, boolean spoken, Job task) {
        if (recording != null || Recording.consentOpen || !Hands.connected() || locked()) return null;
        typing = false;
        words = "";
        recordingFile = recordingReply = null;
        Recording next = new Recording(this,command,spoken,task);
        recording = next;
        Hands.watchRecording(true);
        next.launch();
        voice.listen();
        return next;
    }

    void startRecordedTask(Recording next) {
        if (next != recording || !next.running()) return;
        if (running()) {
            next.stop();
            return;
        }
        Job task = new Job(next.request.task(),next.spoken,false,null);
        next.task = task;
        begin(task);
    }

    void stopRecording() { if (recording != null) recording.stop(); }

    void recordingSaved(android.net.Uri file, String message) {
        recordingFile = file;
        if (locked()) return;
        showRecordingReply(file,message);
    }

    private void showRecordingReply(android.net.Uri file, String message) {
        dismiss();
        recordingReply = file;
        reply = message;
        ui.postDelayed(hide,15000);
    }

    JSONObject modelRecording(Bridge from, java.util.function.BooleanSupplier closed) throws Exception {
        CompletableFuture<Recording> requested = new CompletableFuture<>();
        ui.post(() -> {
            Job owner = job;
            requested.complete(closed.getAsBoolean() || owner == null || owner.bridge != from || turn.pending != 0
                ? null : startRecording(new RecordingRequest(RecordingRequest.Kind.START,0,false,""),false,owner));
        });
        Recording next = requested.get();
        while (next != null && !closed.getAsBoolean()) {
            try {
                if (next.ready.get(250,TimeUnit.MILLISECONDS)) return new JSONObject().put("ok",true);
                break;
            } catch (TimeoutException waiting) { }
        }
        return new JSONObject().put("error","protected");
    }

    private void advance(Parts parts) {
        turn.pending = 0;
        question = "";
        voice.quiet();
        if (!parts.next()) { finish(parts.list(true)); return; }
        begin(new Job(parts.tasks[parts.at],false,false,null,parts,null));
        draw();
    }

    private void begin(Job next) {
        recordingFile = null;
        addressedUntil = 0;
        step = "Starting…";
        dismiss();
        job = next;
        job.started = true;
        if (next.live == null) {
            closeLive();
            new Thread(job).start();
        }
        voice.listen();
    }

    boolean answer(int n, String words) {
        String line = turn.answer(n,words,locked());
        if (line == null) return false;
        voice.quiet();
        typing = false;
        question = "";
        step = "Working…";
        job.write(line);
        draw();
        voice.listen();
        return true;
    }

    void ask() {
        voice.quiet();
        if (canListen() && turn.pending != 0) voice.ask(question);
        draw();
    }

    void event(Job from, String line, boolean output) {
        if (job != from) return;
        try {
            if (output) { from.output.append(line).append('\n'); return; }
            else if (from.remote && line.startsWith("\001picture ")) {
                if (locked()) return;
                byte[] bytes = android.util.Base64.decode(line.substring(9),android.util.Base64.NO_WRAP);
                picture = android.graphics.BitmapFactory.decodeByteArray(bytes,0,bytes.length);
                reply = picture == null ? "Cannot show this window safely." : "On the computer";
                ui.removeCallbacks(hide);
                ui.postDelayed(hide,8000);
            }
            else if (line.startsWith("\001explain ")) {
                if (!locked()) from.drawn = line.substring(9);
                return;
            }
            else if (line.equals("\001linked-devices")) {
                if (!locked() && screen != null) screen.openLinks();
                else if (!locked()) {
                    try { app.startActivity(new Intent(app,Main.class).setAction("org.openfall.LINKED").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)); }
                    catch (RuntimeException denied) { }
                }
                return;
            }
            else if (line.equals("\001automatic on")) {
                if (!from.remote) laterChanged();
                return;
            }
            else if (line.startsWith("\001later-changed")) {
                String tail = line.length() > 14 ? line.substring(14).trim() : "";
                if (!tail.isEmpty()) {
                    try { ReminderAlarm.schedule(app, Long.parseLong(tail)); }
                    catch (NumberFormatException ignored) { ReminderAlarm.sync(app); }
                    ui.removeCallbacks(due);
                    laterRequested = true;
                    Hands.reloadTriggers();
                    resumeLater();
                } else {
                    laterChanged();
                }
                return;
            }
            else if (line.equals("\001reminder-set")) {
                android.app.NotificationManager nm = app.getSystemService(android.app.NotificationManager.class);
                boolean allowed = nm != null && nm.areNotificationsEnabled()
                    && (Build.VERSION.SDK_INT < 33
                        || app.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED);
                if (!allowed) from.noNotifications = true;
                return;
            }
            else if (line.startsWith("\001mini ")) {
                JSONObject m = new JSONObject(line.substring(6));
                String kind = m.optString("kind");
                String id = m.optString("id");
                if ("preview".equals(kind)) {
                    int seq = m.optInt("seq", 0);
                    JSONObject page = m.optJSONObject("page");
                    String html = m.optString("rendered", page == null ? "" : page.optString("html"));
                    String name = page == null ? "" : page.optString("name");
                    if (page == null || html.isEmpty() || name.isEmpty()) {
                        from.write("\001mini-result " + seq + " failed Invalid mini app.");
                        return;
                    }
                    org.json.JSONArray src = page.optJSONArray("sources");
                    StringBuilder sb = new StringBuilder();
                    if (src != null) for (int i = 0; i < src.length(); i++) {
                        if (i > 0) sb.append(", ");
                        sb.append(src.optString(i));
                    }
                    String sources = sb.toString();
                    JSONObject staged = new JSONObject()
                        .put("name", name).put("html", html).put("sources", sources);
                    MiniApp.preview(app, id, html, sources, (ok, err) -> {
                        if (job != from) return;
                        if (ok) {
                            miniPending.put(id + ":" + seq, staged);
                            from.write("\001mini-result " + seq + " ok");
                        } else {
                            String clean = err.replaceAll("[\\r\\n\\p{Cntrl}]+", " ").trim();
                            from.write("\001mini-result " + seq + (clean.isEmpty() ? " failed" : " failed " + clean));
                        }
                    });
                } else if ("show".equals(kind)) {
                    int seq = m.optInt("seq", 0);
                    JSONObject page = miniPending.remove(id + ":" + seq);
                    if (page != null && !locked()) {
                        MiniApp.open(app, id, page.optString("name"), page.optString("html"), page.optString("sources"));
                    }
                } else if ("delete".equals(kind)) {
                    MiniApp.closeIfShowing(id);
                }
                return;
            }
            else if (line.startsWith("\001parts ") && !from.remote && from.parts == null) {
                from.plan = new Parts(new JSONObject(line.substring(7)));
                return;
            }
            else if (line.equals("\001job")) { from.ofJob = true; return; }
            else if (line.equals("\001asks")) { from.asks = true; return; }
            else if (line.equals("\001shortcuts-changed")) { from.refreshShortcuts = true; return; }
            else if (line.equals("\001nothing")) { from.nothing = true; return; }
            else if (line.startsWith("\001problem ")) {
                String[] parts = line.split(" ",3);
                if (parts.length == 3) { from.action = parts[1]; from.problem = parts[2]; }
                return;
            }
            else if (line.startsWith("\001confirm ")) {
                JSONObject q = new JSONObject(line.substring(9));
                typing = false;
                turn.ask(q.getInt("n"));
                question = (from.parts == null ? "" : from.parts.labels[from.parts.at] + ". ") + q.getString("question") + "\n" + q.getString("about");
                step = "Allow this step?";
                ask();
                return;
            } else if (line.equals("\001settled " + turn.pending)) {
                turn.ask(0);
                question = "";
                voice.quiet();
                voice.listen();
            } else if (line.equals("\001typing on")) {
                dictating = true;
            } else if (line.equals("\001typing off")) {
                dictating = false;
            } else if (line.startsWith("\001edit ")) {
                lastEdit = line.substring(6);
                return;
            } else if (line.equals("\001copy")) {
                from.copyable = true;
                return;
            } else if (line.startsWith("\001overlay ")) {
                if (!locked()) Hands.overlay(line.substring(9));
                return;
            } else if (line.startsWith("\001status ") && turn.pending == 0) step = line.substring(8);
            else return;
            draw();
        } catch (Exception invalid) { stop(); }
    }

    void stop() {
        // A job waits then for "go on", including when stopped between pieces.
        if ((job == null || job.ofJob) && !stoppingJob) {
            ++jobStops;
            stoppingJob = true;
            waitingTriggers.removeIf(task -> task.optBoolean("job"));
            if (waitingDue != null && waitingDue.optBoolean("job")) waitingDue = waitingTriggers.poll();
            new Thread(() -> {
                try { setting("later","rest"); } catch (Exception unavailable) {}
                ui.post(() -> { stoppingJob = false; laterRequested = true; resumeLater(); });
            }).start();
        }
        waiting = null;
        finish("Stopped.");
    }

    void finish(String said) {
        String message = Turn.words(said);
        Job old = job;
        job = null;
        dictating = false;
        if (old != null && recording != null && recording.task == old) {
            if (recording.running()) recording.taskEnded();
            else if (recording.waiting() || recording.state.phase == RecordingState.Phase.STARTING) recording.stop();
        }
        android.net.Uri saved = recordingReply;
        String savedMessage = reply;
        offeringAuto = false;
        ui.removeCallbacks(expireAutoOffer);
        if (old != null) old.cancel();
        if (old != null && !old.nothing) endedAt = SystemClock.elapsedRealtime();
        voice.afterTask();
        turn.pending = 0;
        question = step = "";
        dismiss();
        Hands.idle();
        if (!listening || locked()) closeLive();
        if (!locked() && active && !message.isEmpty()) {
            reply = message;
            copyable = old != null && old.copyable;
            if (old != null && message.equals(old.problem)) {
                action = old.action;
                if (("retry".equals(action) || "key".equals(action)) && !old.ambient) retry = old.request;
                else if ("retry".equals(action)) action = "";
            }
            long time = Math.min(30000,4000+reply.length()*55L);
            if (old != null && !old.drawn.isEmpty()) drawing = Drawing.of(old.drawn,Math.min(3,app.getResources().getDisplayMetrics().density));
            if (drawing != null) {
                picture = drawing.pages[page = 0];
                long all = 2000;
                for (long each : drawing.time) all += each;
                time = Math.max(time,all);
                if (drawing.pages.length > 1) ui.postDelayed(nextPage,drawing.time[0]);
            }
            ui.postDelayed(hide,time);
        }
        if (saved != null && saved.equals(recordingFile) && !locked()) showRecordingReply(saved,savedMessage);
        voice.listen();
        resumeLater();
        if (old != null && listening && old.refreshShortcuts) refreshSpeech();
        draw();
    }

    final class Job implements Runnable {
        private final BlockingQueue<String> lines = new LinkedBlockingQueue<>();
        private volatile java.lang.Process child;
        volatile Bridge bridge;
        private volatile boolean cancelled;
        boolean started;

        final StringBuilder output = new StringBuilder();
        String action = "", problem = "", drawn = "";
        final String request;
        final boolean remote;
        final boolean ambient;
        boolean nothing, refreshShortcuts, noNotifications, copyable, asks, ofJob;
        Parts plan;
        final Parts parts;
        final LiveVoice live;

        // A request inside a live talk: its engine goes on when this is over.
        Job(LiveVoice talk) {
            live = talk;
            bridge = talk.bridge;
            request = "";
            remote = ambient = false;
            parts = null;
        }

        Job(String text,boolean spoken,boolean ambient,JSONObject dueTask) {
            this(text,spoken,ambient,dueTask,null,null);
        }
        Job(String text,boolean spoken,boolean ambient,JSONObject dueTask,Parts group,String previous) {
            live = null;
            parts = group;
            this.ambient = ambient;
            String directed = group == null && dueTask == null ? Turn.computer(text) : null;
            remote = group == null && dueTask == null && (computer || directed != null);
            request = directed == null ? text : directed;
            if (remote) { write(request); return; }
            ofJob = dueTask != null && dueTask.optBoolean("job");
            // The next piece of a job is what the person asked for, not something that starts by itself.
            if (ofJob) { if (autoMode()) write("\001auto on"); write(text); return; }
            if (dueTask != null) {
                write("\001fired");
                if (dueTask.has("place") && !dueTask.isNull("place")) write("\001place "+dueTask.optString("place"));
                if (dueTask.has("question")) write("\001phone-late "+dueTask.optString("question"));
            }
            if (dueTask == null && group == null && !lastEdit.isEmpty()) write("\001edit " + lastEdit);
            if (group != null) {
                write(group.input());
                if (previous != null) write("\001asked {\"task\":" + JSONObject.quote(group.tasks[group.at]) + ",\"question\":" + JSONObject.quote(previous) + "}");
            } else if (dueTask == null && !ambient) write("\001divide");
            if (dueTask == null && autoMode()) write("\001auto on");
            if (ambient) write("\001heard");
            if (spoken) write("\001also ");
            write(text);
        }

        void write(String line) {
            if (live != null) live.line(line);
            else lines.offer(line);
        }
        void cancel() {
            if (live != null) {
                if (bridge != null) bridge.endGame();
                if (live.busy == this) { live.busy = null; live.stopTask(); }
                return;
            }
            if (remote && !cancelled) {
                lines.clear();
                lines.offer("stop");
                lines.offer("");
                return;
            }
            cancelled = true;
            lines.offer("");
            java.lang.Process p = child;
            if (p != null && p.isAlive()) new Thread(p::destroyForcibly).start();
            Bridge b = bridge;
            if (b != null) b.close();
        }

        private void input() {
            try {
                OutputStream out = child.getOutputStream();
                while (!cancelled) {
                    String line = lines.take();
                    if (line.isEmpty()) return;
                    out.write((line + "\n").getBytes(StandardCharsets.UTF_8));
                    out.flush();
                }
            } catch (Exception lost) { cancel(); }
        }

        private void read(InputStream stream, boolean output) {
            try (BufferedReader in = new BufferedReader(new InputStreamReader(stream, StandardCharsets.UTF_8))) {
                String line;
                while ((line = in.readLine()) != null) {
                    String message = line;
                    ui.post(() -> event(this,message,output));
                }
            } catch (IOException lost) { cancel(); }
        }

        private void runPhone() throws Exception {
            ProcessBuilder builder = engine("link","phone");
            child = builder.start();
            new Thread(this::input).start();
            Thread events = new Thread(() -> read(child.getErrorStream(),false));
            events.start();
            read(child.getInputStream(),true);
            child.waitFor();
            events.join();
        }

        @Override public void run() {
            if (remote) {
                try { runPhone(); } catch (Exception unavailable) { }
                finally {
                    cancelled = true;
                    cancel();
                    ui.post(() -> {
                        if (job != this) return;
                        String result = output.toString().trim();
                        finish(result.isEmpty() ? "The computer is asleep, off or out of reach." : result);
                    });
                }
                return;
            }
            boolean ok = false;
            try (Bridge link = new Bridge(Session.this)) {
                bridge = link;
                if (cancelled) return;
                String chosenModel = selectedModel(link.ai);
                ProcessBuilder builder = !chosenModel.isEmpty() && link.ai != null
                    ? engine("run","--provider",link.ai.engine,"--model",chosenModel)
                    : engine("run","--provider",link.ai == null ? "local" : link.ai.engine);
                Map<String,String> env = builder.environment();
                connected(env,link);
                env.put("OPENFALL_ASKS","voice");
                env.put("OPENFALL_BAR_STATUS","1");
                env.put("OPENFALL_BAR_OVERLAY","1");
                child = builder.start();
                if (cancelled) return;
                new Thread(link::serve).start();
                new Thread(this::input).start();
                Thread events = new Thread(() -> read(child.getErrorStream(),false));
                events.start();
                read(child.getInputStream(),true);
                ok = child.waitFor() == 0;
                events.join();
            } catch (Exception failed) {
                // Never log requests or process errors.
            } finally {
                cancel();
                boolean success = ok;
                ui.post(() -> {
                    if (job != this) return;
                    String answer = output.toString().trim();
                    if (active && !locked() && success && plan != null) { advance(plan); return; }
                    if (active && !locked() && parts != null) {
                        if (success && asks) {
                            waiting = parts;
                            waitingQuestion = answer;
                            finish(parts.labels[parts.at] + ". " + answer);
                            return;
                        }
                        boolean done = success && !nothing && problem.isEmpty() && !answer.isEmpty();
                        parts.record(parts.at,done ? answer : "failed",done);
                        advance(parts);
                        return;
                    }
                    if (noNotifications && !answer.isEmpty())
                        answer += "\nNotifications are off for Openfall. Allow them in Settings so reminders can show.";
                    finish(nothing ? "" : !problem.isEmpty() ? problem :
                        !answer.isEmpty() ? answer : success ? "Done." : "The task stopped, check the screen before trying again.");
                });
            }
        }
    }
}
