package org.openfall;

import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.Locale;

final class Provider {
    static void status(OutputStream out, int code, String kind, int delay) throws IOException {
        out.write((code+" "+kind+" "+Math.max(0,delay)+"\n").getBytes(StandardCharsets.US_ASCII));
        out.flush();
    }

    private static String reason(HttpURLConnection c, int code) {
        if (code != 429 && code != 400) return "refused";
        try (InputStream in = c.getErrorStream()) {
            if (in != null) {
                byte[] bytes = new byte[16384];
                int n = 0, count;
                while (n < bytes.length && (count = in.read(bytes,n,bytes.length-n)) > 0) n += count;
                String s = new String(bytes,0,n,StandardCharsets.UTF_8).toLowerCase(Locale.ROOT);
                if (code == 429 && (s.contains("quota") || s.contains("billing") || s.contains("credit")
                        || s.contains("spending limit") || s.contains("budget"))) return "quota";
                if (code == 400 && s.contains("reasoning_effort")) return "effort";
            }
        } catch (IOException ignored) {}
        return "refused";
    }

    static void stream(HttpURLConnection c, byte[] body, byte[] secret, OutputStream out) throws IOException {
        boolean streaming = false;
        try {
            c.setInstanceFollowRedirects(false);
            c.setUseCaches(false);
            c.setConnectTimeout(10000);
            c.setReadTimeout(60000);
            c.setRequestMethod("POST");
            c.setDoOutput(true);
            c.setFixedLengthStreamingMode(body.length);
            c.setRequestProperty("Content-Type","application/json");
            c.setRequestProperty("Authorization","Bearer " + new String(secret,StandardCharsets.UTF_8));
            try (OutputStream request = c.getOutputStream()) { request.write(body); }
            int code = c.getResponseCode();
            if (code != 200) {
                int delay = c.getHeaderFieldInt("Retry-After",0);
                status(out,code,reason(c,code),delay);
                return;
            }
            try (InputStream in = c.getInputStream()) {
                streaming = true;
                status(out,200,"ok",0);
                byte[] buffer = new byte[8192];
                int count;
                while ((count = in.read(buffer)) != -1) out.write(buffer,0,count);
            }
        } catch (IOException failed) {
            if (!streaming) status(out,0,failed instanceof SocketTimeoutException ? "timeout" : "network",0);
        } finally { c.disconnect(); }
    }
}
