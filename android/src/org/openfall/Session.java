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
    boolean active, listening, expanded, direct, computer;
    String action = "", retry = "", words = "";
    String preview = "", draft = "";
    android.graphics.Bitmap picture;
    final Runnable hide = () -> { dismiss(); draw(); };

    void dismiss() {
        ui.removeCallbacks(hide);
        reply = action = retry = "";
        picture = null;
        expanded = false;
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
        direct = listening;
        if (!running()) dismiss();
        try { app.startForegroundService(new Intent(app,Work.class)); }
        catch (RuntimeException denied) { end(); }
        draw();
    }

    void ready() {
        if (running() && !job.started) {
            job.started = true;
            new Thread(job).start();
        }
        if (turn.pending != 0) ask();
        else voice.listen();
        draw();
    }

    void pause() {
        listening = typing = false;
        voice.quiet();
        draw();
    }

    void toggle() {
        if (typing) {
            typing = false;
            voice.listen();
            draw();
        } else if (listening) pause();
        else {
            try { app.startActivity(Main.listen(app)); }
            catch (RuntimeException denied) { type(); }
        }
    }

    void speak() {
        typing = false;
        if (listening) { voice.listen(); draw(); }
        else toggle();
    }

    void end() {
        boolean was = active;
        active = listening = typing = false;
        finish("");
        if (work != null) work.end();
        if (was && !locked()) android.widget.Toast.makeText(app,"Session ended",android.widget.Toast.LENGTH_SHORT).show();
    }

    private Session(Context c) { app = c; voice = new Voice(this,c); }

    boolean saving;
    String saved;
    // Tried once with the service: only a clear no keeps a key out, not a missing connection.
    void save(Ai ai,String value) {
        saving = true;
        new Thread(() -> {
            String result = "";
            try {
                if (!value.isEmpty() && Provider.wrong(Endpoint.open(ai.base+ai.probe),ai,value.getBytes(StandardCharsets.UTF_8)))
                    result = ai.title+" doesn’t know this key. Copy it again and paste all of it.";
            } catch (IOException offline) { }
            try { if (result.isEmpty()) new Vault(app).save(ai,value); }
            catch (Exception failed) { result = "Android couldn’t save the key, unlock your phone and try again."; }
            String told = result;
            ui.post(() -> {
                saving = false;
                saved = told;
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
        voice.quiet();
        draw();
    }

    void heard(String text) {
        if (locked()) return;
        if (Turn.stop(text)) { stop(); return; }
        if (turn.pending != 0) {
            if (!answer(turn.pending,text) && job != null && job.remote && Turn.valid(text)) submit(text,true);
        } else if (Turn.valid(text)) submit(text,true);

        else draw();
    }

    void submit(String text, boolean speech) {
        if (locked()) return;
        if (Turn.stop(text)) { stop(); return; }
        if (!Turn.valid(text) || !active || work == null) return;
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
        if (running()) {
            job.write(Turn.more(text,speech));
            voice.listen();
        } else {
            spoken = speech;
            step = "Starting…";
            dismiss();
            job = new Job(text.trim());
            direct = false;
            job.started = true;
            new Thread(job).start();
            voice.listen();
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
            else if (line.equals("\001linked-devices")) {
                if (!locked() && screen != null) screen.openLinks();
                else if (!locked()) {
                    try { app.startActivity(new Intent(app,Main.class).setAction("org.openfall.LINKED").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)); }
                    catch (RuntimeException denied) { }
                }
                return;
            }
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
                question = q.getString("question") + "\n" + q.getString("about");
                step = "Allow this step?";
                ask();
                return;
            } else if (line.equals("\001settled " + turn.pending)) {
                turn.ask(0);
                question = "";
                voice.quiet();
                voice.listen();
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
        dismiss();
        Hands.idle();
        if (!locked() && active && !message.isEmpty()) {
            reply = message;
            if (old != null && message.equals(old.problem)) {
                action = old.action;
                if ("retry".equals(action) && !old.ambient) retry = old.request;
                else if ("retry".equals(action)) action = "";
            }
            ui.postDelayed(hide,Math.min(30000,4000+reply.length()*55L));
        }
        voice.listen();
        draw();
    }

    final class Job implements Runnable {
        private final BlockingQueue<String> lines = new LinkedBlockingQueue<>();
        private volatile java.lang.Process child;
        volatile Bridge bridge;
        private volatile boolean cancelled;
        boolean started;

        final StringBuilder output = new StringBuilder();
        String action = "", problem = "";
        final String request;
        final boolean remote;
        final boolean ambient = spoken && !direct;
        boolean nothing;

        Job(String text) {
            String directed = Turn.computer(text);
            remote = computer || directed != null;
            request = directed == null ? text : directed;
            if (remote) { write(request); return; }
            if (ambient) write("\001heard");
            if (spoken) write("\001also ");
            write(text);
        }

        void write(String line) { lines.offer(line); }
        void cancel() {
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
            File home = app.getFilesDir();
            ProcessBuilder builder = new ProcessBuilder(app.getApplicationInfo().nativeLibraryDir + "/libopenfall.so",
                "link","phone").directory(home);
            builder.environment().put("OPENFALL_PARENT",Integer.toString(android.os.Process.myPid()));
            builder.environment().put("HOME",home.getPath());
            builder.environment().put("OPENFALL_HOME",home.getPath());
            builder.environment().put("TMPDIR",app.getCacheDir().getPath());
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
                File home = app.getFilesDir();
                ProcessBuilder builder = new ProcessBuilder(app.getApplicationInfo().nativeLibraryDir + "/libopenfall.so",
                    "run","--provider",link.ai == null ? "local" : link.ai.engine).directory(home);
                Map<String,String> env = builder.environment();
                if (link.ai == Ai.OPENFALL) env.put("OPENAI_BASE_URL",link.ai.base);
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
                boolean success = ok;
                ui.post(() -> {
                    if (job != this) return;
                    String answer = output.toString().trim();
                    finish(nothing ? "" : !problem.isEmpty() ? problem :
                        !answer.isEmpty() ? answer : success ? "Done." : "The task stopped, check the screen before trying again.");
                });
            }
        }
    }
}
