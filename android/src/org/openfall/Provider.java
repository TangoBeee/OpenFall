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
        if (ai == Ai.CHATGPT && code == 401) return "plan_again";
        if (code != 429 && code != 400 && code != 403) return "refused";
        try (InputStream in = c.getErrorStream()) {
            if (in != null) {
                byte[] bytes = new byte[16384];
                int n = 0, count;
                while (n < bytes.length && (count = in.read(bytes,n,bytes.length-n)) > 0) n += count;
                String s = new String(bytes,0,n,StandardCharsets.UTF_8).toLowerCase(Locale.ROOT);
                if (ai == Ai.CHATGPT) {
                    if (s.contains("usage_limit_exceeded")) return "plan_limit";
                    if (s.contains("invalid_user") || s.contains("chatpass_v2_")) return "plan_again";
                    return code == 403 ? "plan_denied" : "refused";
                }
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
    // Signing in to OpenRouter: only the fingerprint of the secret goes to the page, the secret itself with the code.
    static String secret() {
        byte[] random = new byte[48];
        new java.security.SecureRandom().nextBytes(random);
        return java.util.Base64.getUrlEncoder().withoutPadding().encodeToString(random);
    }
    static String challenge(String secret) throws java.security.GeneralSecurityException {
        byte[] print = java.security.MessageDigest.getInstance("SHA-256").digest(secret.getBytes(StandardCharsets.US_ASCII));
        return java.util.Base64.getUrlEncoder().withoutPadding().encodeToString(print);
    }
    static String signIn(String secret) throws java.security.GeneralSecurityException {
        return "https://openrouter.ai/auth?code_challenge="+challenge(secret)
            +"&code_challenge_method=S256&key_label=Openfall";
    }
    // The key for this code. Null when the code was refused.
    static String key(HttpURLConnection c,String code,String secret) throws IOException {
        if (!code.matches("[A-Za-z0-9._~+/=-]{1,512}")) return null;
        try {
            c.setInstanceFollowRedirects(false);
            c.setUseCaches(false);
            c.setConnectTimeout(8000);
            c.setReadTimeout(10000);
            c.setDoOutput(true);
            c.setRequestProperty("Content-Type","application/json");
            byte[] body = ("{\"code\":\""+code+"\",\"code_verifier\":\""+secret+"\",\"code_challenge_method\":\"S256\"}").getBytes(StandardCharsets.US_ASCII);
            c.setFixedLengthStreamingMode(body.length);
            try (OutputStream out = c.getOutputStream()) { out.write(body); }
            int status = c.getResponseCode();
            if (status >= 400 && status < 500) return null;
            if (status != 200 && status != 201) throw new IOException("status "+status);
            ByteArrayOutputStream all = new ByteArrayOutputStream();
            try (InputStream in = c.getInputStream()) {
                byte[] part = new byte[4096];
                for (int n; all.size() < 65536 && (n = in.read(part)) > 0;) all.write(part,0,n);
            }
            java.util.regex.Matcher found = java.util.regex.Pattern.compile("\"key\"\\s*:\\s*\"(sk-or-[A-Za-z0-9_-]{8,500})\"").matcher(all.toString("UTF-8"));
            if (!found.find()) throw new IOException("no key");
            return found.group(1);
        } finally { c.disconnect(); }
    }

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

    private static final String[] NON_TEXT = {
        "embed", "whisper", "tts", "dall-e", "image", "audio", "realtime", "transcribe",
        "moderation", "sora", "babbage", "davinci", "veo", "imagen", "lyria", "aqa",
        "rerank", "speech", "video", "music"
    };

    private static boolean textModelId(String id) {
        if (id == null || !id.matches("[A-Za-z0-9_.:/-]{1,120}")) return false;
        String low = id.toLowerCase(Locale.ROOT);
        for (String skip : NON_TEXT) if (low.contains(skip)) return false;
        return true;
    }

    // Fetch text-writing models from the maker's models endpoint, newest first where dated, capped at 40.
    static java.util.List<String> models(HttpURLConnection c, Ai ai, byte[] secret) {
        java.util.List<String> empty = java.util.Collections.emptyList();
        try {
            c.setInstanceFollowRedirects(false);
            c.setUseCaches(false);
            c.setConnectTimeout(5000);
            c.setReadTimeout(8000);
            if (ai == Ai.ANTHROPIC) c.setRequestProperty("anthropic-version", "2023-06-01");
            ai.sign(c, secret);
            if (c.getResponseCode() != 200) return empty;
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            try (InputStream in = c.getInputStream()) {
                byte[] buf = new byte[8192];
                int n;
                while ((n = in.read(buf)) != -1) {
                    if (out.size() + n > 4 * 1024 * 1024) break;
                    out.write(buf, 0, n);
                }
            }
            org.json.JSONObject root = new org.json.JSONObject(out.toString("UTF-8"));
            org.json.JSONArray arr = root.optJSONArray(ai == Ai.GEMINI ? "models" : "data");
            if (arr == null) return empty;
            final class Entry {
                final String id;
                final long created;
                Entry(String id, long created) { this.id = id; this.created = created; }
            }
            java.util.List<Entry> entries = new java.util.ArrayList<>();
            boolean hasDates = false;
            for (int i = 0; i < arr.length(); i++) {
                org.json.JSONObject item = arr.optJSONObject(i);
                if (item == null) continue;
                String id;
                if (ai == Ai.GEMINI) {
                    org.json.JSONArray methods = item.optJSONArray("supportedGenerationMethods");
                    boolean gen = false;
                    if (methods != null) {
                        for (int j = 0; j < methods.length(); j++) {
                            if ("generateContent".equals(methods.optString(j))) { gen = true; break; }
                        }
                    }
                    if (!gen) continue;
                    id = item.optString("name", "");
                    if (id.startsWith("models/")) id = id.substring(7);
                } else {
                    if (ai == Ai.OPENROUTER) {
                        org.json.JSONObject arch = item.optJSONObject("architecture");
                        if (arch != null) {
                            org.json.JSONArray outs = arch.optJSONArray("output_modalities");
                            if (outs != null) {
                                boolean writesText = false;
                                for (int j = 0; j < outs.length(); j++) {
                                    if ("text".equalsIgnoreCase(outs.optString(j))) { writesText = true; break; }
                                }
                                if (!writesText) continue;
                            } else {
                                String mod = arch.optString("modality", "");
                                int arrow = mod.indexOf("->");
                                if (arrow >= 0 && !mod.substring(arrow + 2).toLowerCase(Locale.ROOT).contains("text")) continue;
                            }
                        }
                    }
                    id = item.optString("id", "");
                }
                if (!textModelId(id)) continue;
                long created = item.optLong("created", 0L);
                if (created == 0L && item.has("created_at")) {
                    try { created = java.time.Instant.parse(item.optString("created_at")).getEpochSecond(); }
                    catch (Exception ignored) { }
                }
                if (created > 0L) hasDates = true;
                entries.add(new Entry(id, created));
            }
            if (hasDates) {
                entries.sort((a, b) -> Long.compare(b.created, a.created));
            }
            java.util.LinkedHashSet<String> unique = new java.util.LinkedHashSet<>();
            for (Entry e : entries) {
                unique.add(e.id);
                if (unique.size() >= 40) break;
            }
            return new java.util.ArrayList<>(unique);
        } catch (Exception unavailable) {
            return empty;
        } finally {
            c.disconnect();
        }
    }

    static void stream(HttpURLConnection c, Ai ai, String[] headers, byte[] body, byte[] secret, OutputStream out) throws IOException {
        stream(c,ai,headers,body,secret,out,false);
    }
    // False when the key was refused and another one may be tried: then nothing was told yet.
    static boolean stream(HttpURLConnection c, Ai ai, String[] headers, byte[] body, byte[] secret, OutputStream out, boolean again) throws IOException {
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
            if (code == 401 && again) return false;
            if (code != 200) {
                int delay = c.getHeaderFieldInt("Retry-After",ai == Ai.GEMINI && code == 429 ? 10 : 0);
                status(out,code,reason(c,ai,code),delay);
                return true;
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
        return true;
    }
}
