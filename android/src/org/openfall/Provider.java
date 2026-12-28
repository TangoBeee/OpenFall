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

    private static String reason(HttpURLConnection c, Ai ai, int code) {
        if (code != 429 && code != 400 && code != 403) return "refused";
        try (InputStream in = c.getErrorStream()) {
            if (in != null) {
                byte[] bytes = new byte[16384];
                int n = 0, count;
                while (n < bytes.length && (count = in.read(bytes,n,bytes.length-n)) > 0) n += count;
                String s = new String(bytes,0,n,StandardCharsets.UTF_8).toLowerCase(Locale.ROOT);
                // Google calls every limit a quota, also the one that passes in a minute.
                if (ai == Ai.GEMINI) {
                    if (code == 429) return s.contains("perday") || s.contains("quota_exceeded") ? "quota" : "refused";
                    if (s.contains("api key") || s.contains("api_key")) return "key";
                } else if (code == 429 && (s.contains("quota") || s.contains("billing") || s.contains("credit")
                        || s.contains("spending limit") || s.contains("spend limit") || s.contains("budget"))
                        || s.contains("credit balance") || code == 403 && s.contains("limit exceeded")) return "quota";
                if (code == 400) {
                    if (s.contains("reasoning") || s.contains("effort") || s.contains("thinking")) return "effort";
                    if (s.contains("service_tier") || s.contains("service tier") || s.contains("ultrafast")) return "tier";
                    if (s.contains("temperature")) return "temperature";
                }
            }
        } catch (IOException ignored) {}
        return "refused";
    }

    // Whether the service says that it does not know this key. Anything else, such as no network, is no answer.
    static boolean wrong(HttpURLConnection c, Ai ai, byte[] secret) {
        try {
            c.setInstanceFollowRedirects(false);
            c.setUseCaches(false);
            c.setConnectTimeout(5000);
            c.setReadTimeout(5000);
            if (ai == Ai.ANTHROPIC) c.setRequestProperty("anthropic-version","2023-06-01");
            ai.sign(c,secret);
            int code = c.getResponseCode();
            // A key with few rights may not list the models and still answer.
            return code == 401 || ai == Ai.GEMINI && (code == 400 || code == 403) && reason(c,ai,code).equals("key");
        } catch (IOException | RuntimeException unknown) { return false; }
        finally { c.disconnect(); }
    }

    static void stream(HttpURLConnection c, Ai ai, String[] headers, byte[] body, byte[] secret, OutputStream out) throws IOException {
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
            for (String h : headers) {
                int colon = h.indexOf(": ");
                if (colon > 0) c.addRequestProperty(h.substring(0,colon),h.substring(colon+2));
            }
            ai.sign(c,secret);
            try (OutputStream request = c.getOutputStream()) { request.write(body); }
            int code = c.getResponseCode();
            if (code != 200) {
                int delay = c.getHeaderFieldInt("Retry-After",ai == Ai.GEMINI && code == 429 ? 10 : 0);
                status(out,code,reason(c,ai,code),delay);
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
