package org.openfall;

import android.net.LocalServerSocket;
import android.net.LocalSocket;
import android.os.Process;
import java.io.BufferedInputStream;
import java.io.ByteArrayOutputStream;
import java.io.Closeable;
import java.io.IOException;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.UUID;
import org.json.JSONObject;

final class Bridge implements Closeable {
    final String name = "openfall." + UUID.randomUUID();
    final String word = UUID.randomUUID().toString();
    private final LocalServerSocket server;
    private volatile LocalSocket client;
    volatile boolean closed;
    private final Session session;
    private final Vault vault;
    final Ai ai;
    private final LocalServerSocket model;
    private final LocalServerSocket fetch;
    private final java.util.Set<Completion> calls = new java.util.HashSet<>();
    private final java.util.Set<Fetch> fetches = new java.util.HashSet<>();

    Bridge(Session session) throws IOException {
        this.session = session;
        vault = new Vault(session.app);
        ai = vault.ai();
        server = new LocalServerSocket(name);
        try { model = ai != null ? new LocalServerSocket(name + ".model") : null; }
        catch (IOException failed) { server.close(); throw failed; }
        try { fetch = new LocalServerSocket(name + ".fetch"); }
        catch (IOException failed) {
            if (model != null) try { model.close(); } catch (IOException ignored) {}
            server.close();
            throw failed;
        }
    }

    synchronized void changed() { notifyAll(); }

    private synchronized void unlocked() throws Exception {
        while (!closed && session.locked()) wait();
        if (closed) throw new IOException();
    }

    private synchronized void awaitRecordingConsent() throws InterruptedException {
        while (!closed && Recording.consentOpen && !session.locked()) wait();
    }

    private boolean authorized(LocalSocket socket, BufferedInputStream in) throws Exception {
        if (closed || socket.getPeerCredentials().getUid() != Process.myUid()) return false;
        socket.setSoTimeout(5000);
        return MessageDigest.isEqual(word.getBytes(StandardCharsets.UTF_8),
            read(in).getString("word").getBytes(StandardCharsets.UTF_8));
    }

    // One separate socket per completion. Early answers can close it without losing the desktop.
    private void completions() {
        while (!closed) {
            LocalSocket socket;
            try { socket = model.accept(); }
            catch (IOException stopped) { return; }
            Completion call = new Completion(socket);
            boolean started = false;
            try {
                if (socket.getPeerCredentials().getUid() != Process.myUid()) continue;
                synchronized (this) {
                    if (closed || calls.size() >= 4) continue;
                    calls.add(call);
                }
                new Thread(call).start();
                started = true;
            } catch (Exception | OutOfMemoryError rejected) {
                // A failed peer cannot end the listener.
            } finally {
                if (!started) {
                    synchronized (this) { calls.remove(call); }
                    try { socket.close(); } catch (IOException ignored) {}
                }
            }
        }
    }

    final class Completion implements Runnable {
        final LocalSocket socket;
        volatile java.net.HttpURLConnection connection;
        Completion(LocalSocket socket) { this.socket = socket; }
        boolean closed() { return Bridge.this.closed; }

        @Override public void run() {
            try (LocalSocket client = socket) {
                BufferedInputStream in = new BufferedInputStream(client.getInputStream());
                if (!authorized(client,in)) return;
                OutputStream out = client.getOutputStream();
                send(out, new JSONObject().put("ok",true));
                JSONObject to = read(in);
                org.json.JSONArray given = to.getJSONArray("headers");
                String[] headers = new String[given.length()];
                for (int i=0;i<headers.length;i++) headers[i] = given.getString(i);
                java.io.DataInputStream input = new java.io.DataInputStream(in);
                int size = input.readInt();
                if (size <= 0 || size > 4194304) return;
                byte[] body = new byte[size];
                input.readFully(body);
                unlocked();
                vault.stream(ai,session.customBase(),to.getString("url"),headers,body,out,this);
            } catch (Exception | OutOfMemoryError failed) {
                // EOF before the final event is an error to the engine.
            } finally { synchronized (Bridge.this) { calls.remove(this); } }
        }
    }

    private static JSONObject read(BufferedInputStream in) throws Exception {
        ByteArrayOutputStream line = new ByteArrayOutputStream();
        while (line.size() <= 65535) {
            int c = in.read();
            if (c < 0) break;
            if (c == '\n') return new JSONObject(line.toString("UTF-8"));
            line.write(c);
        }
        throw new IOException();
    }

    private static void send(OutputStream out, JSONObject reply) throws IOException {
        out.write((reply.toString() + "\n").getBytes(StandardCharsets.UTF_8));
        out.flush();
    }

    // Separate sockets for web page reads so fetching never holds up Hands and Stop disconnects at once.
    private void fetchLoop() {
        while (!closed) {
            LocalSocket socket;
            try { socket = fetch.accept(); }
            catch (IOException stopped) { return; }
            Fetch req = new Fetch(socket);
            boolean started = false;
            try {
                if (socket.getPeerCredentials().getUid() != Process.myUid()) continue;
                synchronized (this) {
                    if (closed || fetches.size() >= 6) continue;
                    fetches.add(req);
                }
                new Thread(req).start();
                started = true;
            } catch (Exception | OutOfMemoryError rejected) {
            } finally {
                if (!started) {
                    synchronized (this) { fetches.remove(req); }
                    try { socket.close(); } catch (IOException ignored) {}
                }
            }
        }
    }

    final class Fetch implements Runnable {
        final LocalSocket socket;
        volatile java.net.HttpURLConnection connection;
        Fetch(LocalSocket socket) { this.socket = socket; }

        @Override public void run() {
            try (LocalSocket client = socket) {
                BufferedInputStream in = new BufferedInputStream(client.getInputStream());
                if (!authorized(client, in)) return;
                OutputStream out = client.getOutputStream();
                send(out, new JSONObject().put("ok", true));
                JSONObject q = read(in);
                JSONObject reply;
                try { reply = Hands.fetchPage(q, () -> closed, c -> connection = c); }
                catch (Exception failed) { reply = new JSONObject().put("error", "failed"); }
                send(out, reply);
            } catch (Exception | OutOfMemoryError ignored) {
            } finally {
                connection = null;
                synchronized (Bridge.this) { fetches.remove(this); }
            }
        }
    }

    void serve() {
        if (ai != null) new Thread(this::completions).start();
        new Thread(this::fetchLoop).start();
        try {
            while (!closed) {
                LocalSocket next = server.accept();
                boolean claimed = false;
                try (LocalSocket socket = next) {
                    client = socket;
                    BufferedInputStream in = new BufferedInputStream(socket.getInputStream());
                    OutputStream out = socket.getOutputStream();
                    if (!authorized(socket,in)) continue;
                    claimed = true;
                    server.close();
                    socket.setSoTimeout(0);
                    send(out, new JSONObject().put("ok", true));
                    while (!closed) {
                        JSONObject q = read(in);
                        JSONObject reply;
                        try {
                            if (Recording.consentOpen) awaitRecordingConsent();
                            reply = "recordscreen".equals(q.optString("op")) ? session.modelRecording(this,() -> closed)
                                : Hands.handle(q,() -> closed);
                        }
                        catch (Exception unavailable) { reply = new JSONObject(); }
                        send(out, reply);
                    }
                } catch (Exception rejected) {
                    // Only the authenticated runner can end the session.
                    if (claimed) break;
                } finally { client = null; }
            }
        } catch (Exception disconnected) {
            // EOF ends the only session. Never log requests or exception text.
        } finally { close(); }
    }

    @Override public void close() {
        synchronized (this) { if (closed) return; closed = true; notifyAll(); }
        if (model != null) try { model.close(); } catch (IOException ignored) {}
        try { fetch.close(); } catch (IOException ignored) {}
        Completion[] active;
        Fetch[] activeFetches;
        synchronized (this) {
            active = calls.toArray(new Completion[0]);
            activeFetches = fetches.toArray(new Fetch[0]);
        }
        for (Completion call : active) {
            try { call.socket.close(); } catch (IOException ignored) {}
            java.net.HttpURLConnection c = call.connection;
            if (c != null) new Thread(c::disconnect).start();
        }
        for (Fetch req : activeFetches) {
            try { req.socket.close(); } catch (IOException ignored) {}
            java.net.HttpURLConnection c = req.connection;
            if (c != null) new Thread(c::disconnect).start();
        }
        try { server.close(); } catch (IOException ignored) {}
        LocalSocket socket = client;
        if (socket != null) try { socket.close(); } catch (IOException ignored) {}
    }
}
