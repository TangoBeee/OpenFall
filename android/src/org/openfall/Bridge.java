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
    volatile javax.net.ssl.HttpsURLConnection connection;
    private final Session session;
    private final Vault vault;
    final boolean online;
    private final LocalServerSocket model;
    private volatile LocalSocket stream;

    Bridge(Session session) throws IOException {
        this.session = session;
        vault = new Vault(session.app);
        online = vault.enabled();
        server = new LocalServerSocket(name);
        try { model = online ? new LocalServerSocket(name + ".model") : null; }
        catch (IOException failed) { server.close(); throw failed; }
    }

    synchronized void changed() { notifyAll(); }

    private synchronized void unlocked() throws Exception {
        while (!closed && session.locked()) wait();
        if (closed) throw new IOException();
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
            try (LocalSocket socket = model.accept()) {
                stream = socket;
                BufferedInputStream in = new BufferedInputStream(socket.getInputStream());
                if (!authorized(socket,in)) continue;
                OutputStream out = socket.getOutputStream();
                send(out, new JSONObject().put("ok",true));
                java.io.DataInputStream input = new java.io.DataInputStream(in);
                int size = input.readInt();
                if (size <= 0 || size > 4194304) continue;
                byte[] body = new byte[size];
                input.readFully(body);
                unlocked();
                vault.stream(body,out,this);
            } catch (Exception failed) {
                // EOF before the final event is an error to the engine.
            } finally { stream = null; }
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

    void serve() {
        if (online) new Thread(this::completions).start();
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
                        unlocked();
                        try { reply = Hands.handle(q,() -> closed); }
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
        LocalSocket active = stream;
        if (active != null) try { active.close(); } catch (IOException ignored) {}
        javax.net.ssl.HttpsURLConnection c = connection;
        if (c != null) new Thread(c::disconnect).start();
        try { server.close(); } catch (IOException ignored) {}
        LocalSocket socket = client;
        if (socket != null) try { socket.close(); } catch (IOException ignored) {}
    }
}
