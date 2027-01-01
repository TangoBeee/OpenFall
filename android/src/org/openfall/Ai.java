package org.openfall;

import java.net.HttpURLConnection;
import java.nio.charset.StandardCharsets;

// The services that can do the thinking. Requests go only to these addresses.
enum Ai {
    OPENROUTER("openrouter","OpenRouter","https://openrouter.ai/api/v1/","key","https://openrouter.ai/settings/keys","sk-or-"),
    // The person's own ChatGPT plan, after signing in. There is no key to paste.
    CHATGPT("chatgpt","ChatGPT","https://api.openai.com/v1/","models","",""),
    OPENAI("openai","OpenAI","https://api.openai.com/v1/","models","https://platform.openai.com/api-keys","sk-"),
    ANTHROPIC("anthropic","Anthropic","https://api.anthropic.com/v1/","models?limit=1","https://platform.claude.com/settings/keys","sk-ant-"),
    GEMINI("gemini","Gemini","https://generativelanguage.googleapis.com/v1beta/","models?pageSize=1","https://aistudio.google.com/apikey","AIza"),
    // A hosted service with an access key. Not shown while it has no address.
    OPENFALL("openai","Openfall","","models","","of-"),
    // User-configured OpenAI-compatible endpoint (HTTPS or local loopback).
    CUSTOM("openai","Custom server","","models","","");

    final String engine, title, base, probe, site;
    private final String start;
    Ai(String engine,String title,String base,String probe,String site,String start) {
        this.engine = engine; this.title = title; this.base = base; this.probe = probe; this.site = site; this.start = start;
    }

    boolean shown() { return !base.isEmpty() || this == CUSTOM; }

    String modelsPath() {
        switch (this) {
            case ANTHROPIC: return "models?limit=100";
            case GEMINI: return "models?pageSize=100";
            default: return "models";
        }
    }

    private static boolean isLocalHost(String host) {
        return "127.0.0.1".equals(host) || "localhost".equalsIgnoreCase(host);
    }

    static String normalizeCustomBase(String raw) {
        if (raw == null) return "";
        String s = raw.trim();
        if (s.isEmpty() || s.length() > 256 || s.contains("..") || s.chars().anyMatch(c -> c <= 32 || c >= 127)) return "";
        android.net.Uri uri = android.net.Uri.parse(s);
        String scheme = uri.getScheme(), host = uri.getHost();
        if (host == null || host.isEmpty()) return "";
        if (!"https".equals(scheme) && !("http".equals(scheme) && isLocalHost(host))) return "";
        return s.endsWith("/") ? s : s + "/";
    }

    static boolean isLocalBase(String raw) {
        String s = normalizeCustomBase(raw);
        if (s.isEmpty()) return false;
        return isLocalHost(android.net.Uri.parse(s).getHost());
    }

    // A key usually shows whose it is, so a wrong choice on the page does not matter.
    static Ai of(String key,Ai chosen) {
        if (chosen == CUSTOM) return CUSTOM;
        Ai found = chosen;
        int length = 0;
        for (Ai ai : values()) if (ai.shown() && !ai.start.isEmpty() && key.startsWith(ai.start) && ai.start.length() > length) { found = ai; length = ai.start.length(); }
        // Other services of the same kind may use the short beginning too.
        return found == OPENAI && chosen == OPENFALL ? chosen : found;
    }

    boolean allows(String url) { return allows(url, ""); }

    boolean allows(String url, String customBase) {
        String root = this == CUSTOM ? normalizeCustomBase(customBase) : base;
        return !root.isEmpty() && url.startsWith(root) && !url.contains("..") && url.substring(root.length()).matches("[A-Za-z0-9_./:?=-]{1,200}");
    }

    // Which of them can be spoken with, and where.
    boolean speaks() { return this == OPENAI || this == GEMINI; }
    String host() { return this == GEMINI ? "generativelanguage.googleapis.com" : "api.openai.com"; }

    // The engine's request for a live connection with the key in it. Null when it asks for anything else.
    String live(String head,String key) {
        if (!speaks() || key.isEmpty() || !head.endsWith("\r\n\r\n")) return null;
        String path = this == GEMINI ? "/ws/google\\.ai\\.generativelanguage\\.v1beta\\.GenerativeService\\.BidiGenerateContent"
            : "/v1/realtime\\?model=[A-Za-z0-9._-]{1,120}";
        String[] lines = head.substring(0,head.length()-4).split("\r\n",-1);
        boolean host = false;
        for (int i=1;i<lines.length;i++) {
            String low = lines[i].toLowerCase(java.util.Locale.ROOT);
            if (low.startsWith("host:")) {
                if (host || !low.substring(5).trim().equals(host())) return null;
                host = true;
            } else if (!low.matches("(connection|upgrade|sec-websocket-(version|key)): ?[!-~ ]{1,200}")) return null;
        }
        if (!host || !lines[0].matches("GET "+path+" HTTP/1\\.1")) return null;
        lines[0] += "\r\n"+(this == GEMINI ? "x-goog-api-key: " : "Authorization: Bearer ")+key;
        return String.join("\r\n",lines)+"\r\n\r\n";
    }

    void sign(HttpURLConnection c,byte[] secret) {
        if (secret == null || secret.length == 0) return;
        String key = new String(secret,StandardCharsets.UTF_8);
        if (this == ANTHROPIC) c.setRequestProperty("x-api-key",key);
        else if (this == GEMINI) c.setRequestProperty("x-goog-api-key",key);
        else c.setRequestProperty("Authorization","Bearer "+key);
    }
}
