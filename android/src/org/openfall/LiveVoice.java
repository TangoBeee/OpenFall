package org.openfall;

import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.*;
import org.json.JSONObject;

// One talk with a live voice service: its engine, the microphone's way into it and what it reports.
final class LiveVoice implements Runnable {
    private final Session s;
    private final BlockingQueue<String> lines = new LinkedBlockingQueue<>(400);
    private final long begun = android.os.SystemClock.elapsedRealtime();
    private volatile java.lang.Process child;
    volatile Bridge bridge;
    private volatile boolean closed;
    private volatile String why = "";
    boolean ready;
    Session.Job busy;

    // Before the service answers, up to eight seconds of speech wait here.
    final OutputStream sink = new OutputStream() {
        @Override public void write(int one) { }
        @Override public void write(byte[] pcm) {
            if (!closed) lines.offer("{\"audio\":\""+android.util.Base64.encodeToString(pcm,android.util.Base64.NO_WRAP)+"\"}");
        }
    };

    LiveVoice(Session session) { s = session; }

    private void send(String name, Object value) {
        try { lines.offer(new JSONObject().put(name,value).toString()); }
        catch (org.json.JSONException impossible) { }
    }
    void line(String line) { if (line != null) send("line",line); }
    void stopTask() {
        // A full queue of microphone samples must not swallow Stop.
        lines.clear();
        send("stop",true);
    }

    void close() {
        closed = true;
        lines.clear();
        busy = null;
        Bridge b = bridge;
        if (b != null) b.close();
        java.lang.Process p = child;
        if (p != null) new Thread(p::destroyForcibly).start();
    }

    private void input() {
        try (OutputStream out = child.getOutputStream()) {
            while (!closed) {
                String line = lines.poll(1,TimeUnit.SECONDS);
                if (line == null) continue;
                out.write((line+"\n").getBytes(StandardCharsets.UTF_8));
                out.flush();
            }
        } catch (IOException | InterruptedException lost) { }
    }

    private void read(InputStream stream, java.util.function.Consumer<String> each) {
        try (BufferedReader in = new BufferedReader(new InputStreamReader(stream,StandardCharsets.UTF_8))) {
            String line;
            while ((line = in.readLine()) != null) {
                String one = line;
                s.ui.post(() -> { if (!closed) each.accept(one); });
            }
        } catch (IOException lost) { }
    }

    private void told(String line) {
        if (line.startsWith("\001later-changed") || line.equals("\001automatic on")) s.laterChanged();
        else if (busy == null && line.startsWith("\001problem ")) why = line.substring(line.indexOf(' ',9)+1).trim();
        else if (line.startsWith("\001")) { if (busy != null) s.event(busy,line,false); }
        else if (!line.trim().isEmpty()) why = line.trim();
    }

    private void event(String line) {
        try {
            JSONObject e = new JSONObject(line);
            String text = e.optString("text");
            switch (e.optString("ev")) {
                case "ready": ready = true; s.draw(); break;
                case "heard":
                    if (s.local(text)) stopTask();
                    else if (busy == null && !s.running() && !text.isEmpty()) { s.words = text; s.draw(); }
                    break;
                case "aside": if (busy != null) s.heard(text); break;
                case "working": if (busy == null) busy = s.beginLive(this); if (busy == null) stopTask(); break;
                case "ignored": s.words = ""; s.draw(); break;
                case "done": over(text.isEmpty() ? "Done." : text); break;
                case "stopped": over(text.equals("Interrupted") ? "Stopped." : text); break;
                default:
            }
        } catch (org.json.JSONException broken) { }
    }

    private void over(String text) {
        Session.Job job = busy;
        busy = null;
        s.words = "";
        if (job != null && s.job == job) s.finish(text);
        else s.draw();
    }

    @Override public void run() {
        try (Bridge link = new Bridge(s)) {
            bridge = link;
            if (closed || link.ai == null || !link.ai.speaks()) return;
            ProcessBuilder builder = s.engine("live","--events","--provider",link.ai == Ai.GEMINI ? "gemini-live" : "realtime");
            builder.environment().put("OPENFALL_SOCKET",link.name);
            builder.environment().put("OPENFALL_WORD",link.word);
            builder.environment().put("OPENFALL_ASKS","voice");
            builder.environment().put("OPENFALL_BAR_STATUS","1");
            builder.environment().put("OPENFALL_BAR_OVERLAY","1");
            child = builder.start();
            if (closed) return;
            new Thread(link::serve).start();
            new Thread(this::input).start();
            Thread notes = new Thread(() -> read(child.getErrorStream(),this::told));
            notes.start();
            read(child.getInputStream(),this::event);
            child.waitFor();
            notes.join();
        } catch (Exception failed) {
            // Never log what was said or process errors.
        } finally {
            java.lang.Process p = child;
            if (p != null) p.destroyForcibly();
            s.ui.post(() -> {
                if (closed) return;
                closed = true;
                s.liveEnded(this,why,android.os.SystemClock.elapsedRealtime()-begun);
            });
        }
    }
}
