package org.openfall;

import android.Manifest;
import android.app.KeyguardManager;
import android.content.*;
import android.content.pm.PackageManager;
import android.os.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.Map;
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
    final Voice voice;
    final Handler ui = new Handler(Looper.getMainLooper());
    Main screen;
    Work work;
    Job job;
    String step = "", reply = "", question = "";
    boolean spoken, typing;
    private boolean bubble;
    private final Runnable hide = () -> { dismiss(); draw(); };
    private final BroadcastReceiver screenOff = new BroadcastReceiver() {
        @Override public void onReceive(Context c, Intent intent) { hide.run(); }
    };

    private void dismiss() {
        if (!bubble) return;
        bubble = false;
        ui.removeCallbacks(hide);
        app.unregisterReceiver(screenOff);
    }

    private Session(Context c) { app = c; voice = new Voice(this,c); }

    boolean saving;
    Boolean saved;
    void save(String value) {
        saving = true;
        new Thread(() -> {
            boolean ok;
            try { new Vault(app).save(value); ok = true; }
            catch (Exception failed) { ok = false; }
            boolean result = ok;
            ui.post(() -> {
                saving = false;
                saved = result;
                if (screen != null) screen.saved();
            });
        }).start();
    }

    boolean running() { return job != null; }
    boolean locked() {
        return !app.getSystemService(PowerManager.class).isInteractive()
            || app.getSystemService(KeyguardManager.class).isKeyguardLocked();
    }
    boolean mic() {
        return app.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED;
    }
    boolean canListen() { return mic() && !locked() && !typing && (screen != null || running() && spoken); }

    void draw() {
        boolean hidden = locked();
        if (screen != null) screen.render();
        Hands.show(hidden || screen != null || !running() ? "" : step,
            hidden || screen != null ? "" : turn.pending != 0 ? question : bubble ? reply : "");
        if (work != null && running()) work.update();
    }

    void type() {
        typing = true;
        voice.quiet();
        draw();
    }

    void heard(String text) {
        if (locked()) return;
        if (Turn.stop(text)) { stop(); return; }
        if (turn.pending != 0) {
            if (!answer(turn.pending,text)) voice.listen();
        } else if (Turn.valid(text)) submit(text,true);
        else if (running()) voice.listen();
        else draw();
    }

    void submit(String text, boolean speech) {
        if (locked()) return;
        if (Turn.stop(text)) { stop(); return; }
        if (!Turn.valid(text)) { reply = "Enter one short request."; draw(); return; }
        if (turn.pending != 0) {
            if (!answer(turn.pending,text)) { step = "Say yes or no, or tap below"; draw(); }
            return;
        }
        typing = false;
        if (running()) {
            job.write(Turn.more(text,speech));
            if (spoken) voice.listen();
        } else {
            spoken = speech;
            step = "Starting…";
            reply = "";
            dismiss();
            job = new Job(text.trim());
            try { app.startForegroundService(new Intent(app,Work.class)); }
            catch (RuntimeException denied) { finish("Couldn’t start. Try again."); return; }
        }
        draw();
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
        if (spoken) voice.listen();
        return true;
    }

    void ask() {
        voice.quiet();
        if (spoken && !locked() && !typing && turn.pending != 0) voice.ask(question);
        draw();
    }

    void event(Job from, String line, boolean output) {
        if (job != from) return;
        try {
            if (output) reply += (reply.isEmpty() ? "" : "\n") + line;
            else if (line.startsWith("\001confirm ")) {
                JSONObject q = new JSONObject(line.substring(9));
                turn.ask(q.getInt("n"));
                question = q.getString("question") + "\n" + q.getString("about");
                step = "Allow this step?";
                ask();
                return;
            } else if (line.equals("\001settled " + turn.pending)) {
                turn.ask(0);
                question = "";
                voice.quiet();
                if (spoken) voice.listen();
            } else if (line.startsWith("\001status ") && turn.pending == 0) step = line.substring(8);
            else return;
            draw();
        } catch (Exception invalid) { stop(); }
    }

    void stop() { finish("Stopped."); }

    void finish(String message) {
        Job old = job;
        job = null;
        if (old != null) old.cancel();
        voice.quiet();
        turn.ask(0);
        question = step = "";
        spoken = false;
        reply = message;
        dismiss();
        Hands.idle();
        if (old != null && screen == null && !locked()) {
            app.registerReceiver(screenOff,new IntentFilter(Intent.ACTION_SCREEN_OFF));
            bubble = true;
            ui.postDelayed(hide,5500);
        }
        if (work != null) work.end();
        draw();
    }

    final class Job implements Runnable {
        private final BlockingQueue<String> lines = new LinkedBlockingQueue<>();
        private volatile java.lang.Process child;
        volatile Bridge bridge;
        private volatile boolean cancelled;
        boolean started;

        Job(String text) {
            if (spoken) write("\001also ");
            write(text);
        }

        void write(String line) { lines.offer(line); }
        void cancel() {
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

        @Override public void run() {
            boolean ok = false;
            try (Bridge link = new Bridge(Session.this)) {
                bridge = link;
                if (cancelled) return;
                File home = app.getFilesDir();
                ProcessBuilder builder = new ProcessBuilder(app.getApplicationInfo().nativeLibraryDir + "/libopenfall.so",
                    "run","--provider",link.online ? "openai" : "local").directory(home);
                Map<String,String> env = builder.environment();
                env.put("OPENFALL_PARENT",Integer.toString(android.os.Process.myPid()));
                env.put("OPENFALL_SOCKET",link.name);
                env.put("OPENFALL_WORD",link.word);
                env.put("OPENFALL_ASKS","voice");
                env.put("OPENFALL_BAR_STATUS","1");
                env.put("OPENFALL_OVERLAY","0");
                env.put("HOME",home.getPath());
                env.put("OPENFALL_HOME",home.getPath());
                env.put("TMPDIR",app.getCacheDir().getPath());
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
                String fallback = ok ? "Done." : "Couldn’t finish. Check Accessibility and your agent settings.";
                ui.post(() -> { if (job == this) finish(reply.isEmpty() ? fallback : reply); });
            }
        }
    }
}
