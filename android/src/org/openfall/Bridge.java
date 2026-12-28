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
    private volatile boolean closed;

    Bridge() throws IOException { server = new LocalServerSocket(name); }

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
        try {
            while (!closed) {
                try (LocalSocket socket = server.accept()) {
                    client = socket;
                    if (closed || socket.getPeerCredentials().getUid() != Process.myUid()) continue;
                    socket.setSoTimeout(5000);
                    BufferedInputStream in = new BufferedInputStream(socket.getInputStream());
                    OutputStream out = socket.getOutputStream();
                    if (!MessageDigest.isEqual(word.getBytes(StandardCharsets.UTF_8),
                            read(in).getString("word").getBytes(StandardCharsets.UTF_8))) continue;
                    server.close();
                    socket.setSoTimeout(0);
                    send(out, new JSONObject().put("ok", true));
                    while (!closed) {
                        JSONObject q = read(in);
                        JSONObject reply;
                        try { reply = Hands.handle(q); }
                        catch (Exception unavailable) { reply = new JSONObject(); }
                        send(out, reply);
                    }
                }
            }
        } catch (Exception disconnected) {
            // EOF ends the only session. Never log requests or exception text.
        } finally { close(); }
    }

    @Override public void close() {
        closed = true;
        try { server.close(); } catch (IOException ignored) {}
        LocalSocket socket = client;
        if (socket != null) try { socket.close(); } catch (IOException ignored) {}
    }
}
