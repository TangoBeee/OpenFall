package org.openfall;

import android.content.Context;
import android.content.SharedPreferences;
import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import org.json.*;

// Signing in with the person's own browser instead of pasting a key, where the service offers that to other
// programs: ChatGPT and OpenRouter. No password is ever seen here. The engine on the computers does the same.
final class SignIn {
    static final class Problem extends Exception { Problem(String words) { super(words); } }
    static final String AWAY = "can’t be reached, check your internet and try again.";
    private static final String AUTH = "https://auth.openai.com/", RESOURCE = "https://api.openai.com/v1";
    private static final String SCOPE = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
    private static final String PLAN = "chatgpt.tokens.use.direct", BACK = "/auth/callback";
    // Not a name of this program, only where a new one is given.
    private static final String NEW = "dynamic_agent_client";

    // Waits on this phone, and only there, for the browser to come back.
    static final class Door implements Closeable {
        private final List<ServerSocket> doors = new ArrayList<>();
        private final String path;
        final int port;
        private volatile boolean closed;
        Door(int wish, String path) throws IOException {
            this.path = path;
            InetAddress here = InetAddress.getByAddress(new byte[]{127,0,0,1});
            ServerSocket first;
            try { first = new ServerSocket(wish,8,here); }
            catch (IOException taken) { first = new ServerSocket(0,8,here); }
            doors.add(first);
            port = first.getLocalPort();
            // "localhost" is the other kind of address in some browsers.
            byte[] six = new byte[16];
            six[15] = 1;
            try { doors.add(new ServerSocket(port,8,InetAddress.getByAddress(six))); } catch (IOException none) { }
            for (ServerSocket d : doors) d.setSoTimeout(60);
        }
        @Override public void close() {
            closed = true;
            for (ServerSocket d : doors) try { d.close(); } catch (IOException gone) { }
        }

        // Only an answer to this very question counts: it carries the state back. One service leaves that out of a no.
        Map<String,String> wait(String state, long millis) throws IOException, Problem {
            long end = System.nanoTime() + millis * 1000000;
            while (System.nanoTime() < end) for (ServerSocket door : doors) {
                if (closed) throw new IOException();
                try (Socket s = door.accept()) {
                    s.setSoTimeout(2000);
                    Map<String,String> back = read(s);
                    if (back == null) { answer(s,"404 Not Found","There is nothing here."); continue; }
                    boolean ours = state.equals(back.get("state"));
                    if (back.containsKey("error") && (ours || !back.containsKey("state"))) {
                        answer(s,"200 OK","Nothing was changed. Go back to Openfall.");
                        throw new Problem("You did not allow it, so nothing was changed.");
                    }
                    if (!ours || !back.containsKey("code")) { answer(s,"400 Bad Request","This page does not belong to a sign-in that is waiting."); continue; }
                    answer(s,"200 OK","Done. Go back to Openfall.");
                    return back;
                } catch (SocketTimeoutException nobody) {
                } catch (IOException lost) { if (closed) throw lost; }
            }
            throw new Problem("Nobody finished signing in, so nothing was changed. Try again when you are ready.");
        }
        private Map<String,String> read(Socket s) throws IOException {
            InputStream in = s.getInputStream();
            StringBuilder line = new StringBuilder();
            for (int c; line.length() < 16384 && (c = in.read()) != -1 && c != '\n';) line.append((char)c);
            String[] words = line.toString().trim().split(" ");
            if (words.length != 3 || !words[0].equals("GET") || !words[1].startsWith(path+"?")) return null;
            Map<String,String> all = new HashMap<>();
            for (String pair : words[1].substring(path.length()+1).split("&")) {
                int at = pair.indexOf('=');
                if (at > 0 && at < pair.length()-1) try { all.putIfAbsent(pair.substring(0,at),URLDecoder.decode(pair.substring(at+1),"UTF-8")); }
                catch (IllegalArgumentException odd) { }
            }
            return all;
        }
        private static void answer(Socket s, String status, String words) throws IOException {
            byte[] page = ("<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width\"><title>Openfall</title><style>:root{color-scheme:light dark}"
                +"body{font:18px system-ui;display:grid;place-items:center;min-height:90vh;margin:0 24px;text-align:center}</style><p>"+words).getBytes(StandardCharsets.UTF_8);
            OutputStream out = s.getOutputStream();
            out.write(("HTTP/1.1 "+status+"\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: "+page.length
                +"\r\ncache-control: no-store\r\nreferrer-policy: no-referrer\r\nconnection: close\r\n\r\n").getBytes(StandardCharsets.US_ASCII));
            out.write(page);
            out.flush();
        }
    }

    static String query(String... pairs) {
        StringBuilder all = new StringBuilder();
        try {
            for (int i=0;i<pairs.length;i+=2) all.append(i == 0 ? "" : "&").append(pairs[i]).append('=').append(URLEncoder.encode(pairs[i+1],"UTF-8").replace("+","%20"));
        } catch (UnsupportedEncodingException never) { throw new AssertionError(never); }
        return all.toString();
    }

    private static final class Answer { int code; String text; }
    private static Answer send(String url, String body, String bearer) throws IOException {
        HttpURLConnection c = Endpoint.open(url);
        try {
            c.setInstanceFollowRedirects(false);
            c.setUseCaches(false);
            c.setConnectTimeout(8000);
            c.setReadTimeout(12000);
            if (!bearer.isEmpty()) c.setRequestProperty("Authorization","Bearer "+bearer);
            if (body != null) {
                byte[] bytes = body.getBytes(StandardCharsets.US_ASCII);
                c.setDoOutput(true);
                c.setRequestProperty("Content-Type","application/x-www-form-urlencoded");
                c.setFixedLengthStreamingMode(bytes.length);
                try (OutputStream out = c.getOutputStream()) { out.write(bytes); }
            }
            Answer a = new Answer();
            a.code = c.getResponseCode();
            ByteArrayOutputStream all = new ByteArrayOutputStream();
            try (InputStream in = a.code < 400 ? c.getInputStream() : c.getErrorStream()) {
                byte[] part = new byte[8192];
                if (in != null) for (int n; all.size() < 1048576 && (n = in.read(part)) > 0;) all.write(part,0,n);
            }
            a.text = all.toString("UTF-8");
            return a;
        } finally { c.disconnect(); }
    }
    private static JSONObject json(String s) { try { return new JSONObject(s); } catch (JSONException odd) { return new JSONObject(); } }

    // ---------------------------------------------------------------- OpenRouter

    interface Browser { void open(String url) throws Problem; }

    static String openRouter(Door door, Browser browser, long millis) throws Exception {
        String secret = Provider.secret(), state = Provider.secret();
        browser.open(Provider.signIn(secret)+"&"+query("callback_url","http://localhost:"+door.port+"/callback","state",state));
        String code = door.wait(state,millis).get("code"), key;
        try { key = Provider.key(Endpoint.open(Ai.OPENROUTER.base+"auth/keys"),code,secret); }
        catch (IOException lost) { throw new Problem("OpenRouter "+AWAY); }
        if (key == null) throw new Problem("OpenRouter did not accept this sign-in. Try again.");
        return key;
    }

    // ---------------------------------------------------------------- ChatGPT, paid with the person's own plan

    private static SharedPreferences kept(Context c) { return c.getSharedPreferences("chatgpt",0); }
    static String offered(Context c) { return kept(c).getString("models","{}"); }

    static Door chatGptDoor() throws IOException { return new Door(1455,BACK); }

    // What the vault is to keep. The name of this program stays outside it: it says nothing about a person.
    static String chatGpt(Context c, Door door, Browser browser, long millis) throws Exception {
        final String no = "ChatGPT did not accept this sign-in. Try again.";
        SharedPreferences kept = kept(c);
        String host = kept.getString("host",""), known = kept.getString("client","");
        if (host.isEmpty()) kept.edit().putString("host",host = "urn:uuid:"+UUID.randomUUID()).apply();
        String verifier = Provider.secret(), state = Provider.secret(), nonce = Provider.secret(), back = "http://127.0.0.1:"+door.port+BACK;
        browser.open(AUTH+"api/accounts/authorize?"+query("client_id",known.isEmpty() ? NEW : known,"ext_agent_host_id",host,"response_type","code","redirect_uri",back,
            "scope",SCOPE,"resource",RESOURCE,"state",state,"nonce",nonce,"code_challenge_method","S256","code_challenge",Provider.challenge(verifier))
            +(known.isEmpty() ? "&agent_name_hint=Openfall" : ""));
        Map<String,String> came = door.wait(state,millis);
        String client = came.containsKey("client_id") ? came.get("client_id") : known;
        if (client.isEmpty() || client.equals(NEW) || !known.isEmpty() && !known.equals(client)) throw new Problem(no);
        try {
            Answer got = send(AUTH+"api/accounts/oauth/token",query("grant_type","authorization_code","client_id",client,"code",came.get("code"),
                "code_verifier",verifier,"redirect_uri",back,"resource",RESOURCE),"");
            if (got.code >= 500) throw new Problem("ChatGPT has trouble just now. Try again in a minute.");
            if (got.code != 200) throw new Problem(no);
            JSONObject v = json(got.text);
            Answer keys = send(AUTH+".well-known/jwks.json",null,"");
            if (keys.code != 200) throw new IOException();
            if (!right(v.optString("id_token"),json(keys.text),client,nonce,System.currentTimeMillis()/1000)) throw new Problem(no);
            if (!Arrays.asList(v.optString("scope").split(" ")).contains(PLAN))
                throw new Problem("You signed in, but did not allow Openfall to use your ChatGPT plan. Sign in again and allow it, or add a key.");
            JSONObject record = take(new JSONObject().put("client",client),v);
            if (record == null) throw new Problem(no);
            list(c,record.getString("access"));
            kept.edit().putString("client",client).apply();
            return record.toString();
        } catch (IOException lost) { throw new Problem("ChatGPT "+AWAY); }
    }

    // Is this a sign-in that OpenAI signed, for this program and for this very question?
    static boolean right(String token, JSONObject keys, String client, String nonce, long now) {
        try {
            String[] parts = token.split("\\.",-1);
            if (parts.length != 3) return false;
            Base64.Decoder plain = Base64.getUrlDecoder();
            JSONObject head = new JSONObject(new String(plain.decode(parts[0]),StandardCharsets.UTF_8)), says = new JSONObject(new String(plain.decode(parts[1]),StandardCharsets.UTF_8));
            if (!"RS256".equals(head.optString("alg"))) return false;
            JSONArray all = keys.getJSONArray("keys");
            JSONObject key = null;
            for (int i=0;i<all.length();i++) if (key == null && all.getJSONObject(i).optString("kid").equals(head.getString("kid")) && "RSA".equals(all.getJSONObject(i).optString("kty"))) key = all.getJSONObject(i);
            if (key == null) return false;
            java.math.BigInteger n = new java.math.BigInteger(1,plain.decode(key.getString("n")));
            if (n.bitLength() < 2048) return false;
            java.security.Signature s = java.security.Signature.getInstance("SHA256withRSA");
            s.initVerify(java.security.KeyFactory.getInstance("RSA").generatePublic(new java.security.spec.RSAPublicKeySpec(n,new java.math.BigInteger(1,plain.decode(key.getString("e"))))));
            s.update((parts[0]+"."+parts[1]).getBytes(StandardCharsets.US_ASCII));
            if (!s.verify(plain.decode(parts[2]))) return false;
            boolean meant = client.equals(says.optString("aud"));
            JSONArray several = says.optJSONArray("aud");
            if (several != null) for (int i=0;i<several.length();i++) meant |= client.equals(several.optString(i));
            return meant && "https://auth.openai.com".equals(says.optString("iss")) && says.getLong("exp")+60 > now
                && nonce.equals(says.optString("nonce")) && !says.optString("sub").isEmpty();
        } catch (Exception odd) { return false; }
    }

    // The new permission in place of the old one. Null when it cannot be one.
    private static JSONObject take(JSONObject old, JSONObject v) throws JSONException {
        String access = v.optString("access_token"), refresh = v.optString("refresh_token",old.optString("refresh"));
        // They are written into a header and a form.
        if (!access.matches("[!-~]{1,12000}") || !refresh.matches("[!-~]{1,6000}")) return null;
        return new JSONObject().put("client",old.getString("client")).put("access",access).put("refresh",refresh)
            .put("expires",System.currentTimeMillis()/1000+v.optLong("expires_in",3600)).put("from",v.optLong("earliest_refresh_at",0));
    }

    // The models of this account, with only what is needed of the list.
    private static void list(Context c, String access) {
        try {
            Answer got = send(RESOURCE+"/models",null,access);
            JSONArray all = got.code == 200 ? json(got.text).optJSONArray("models") : null, rows = new JSONArray();
            if (all != null) for (int i=0;i<all.length() && i<60;i++) {
                JSONObject row = new JSONObject();
                for (String k : new String[]{"slug","visibility","description","supported_reasoning_levels"}) if (all.getJSONObject(i).has(k)) row.put(k,all.getJSONObject(i).get(k));
                rows.put(row);
            }
            if (rows.length() > 0) kept(c).edit().putString("models",new JSONObject().put("models",rows).toString()).apply();
        } catch (IOException | JSONException later) { }
    }
    static List<String> models(Context c) {
        List<String> all = new ArrayList<>();
        JSONArray rows = json(offered(c)).optJSONArray("models");
        if (rows != null) for (int i=0;i<rows.length();i++) {
            JSONObject row = rows.optJSONObject(i);
            if (row != null && "list".equals(row.optString("visibility"))) all.add(row.optString("slug"));
        }
        return all;
    }

    // A record that is good for the next minutes: the same one, a new one to keep, or null when the person has to
    // sign in again. `not` is a permission that was just refused.
    static JSONObject fresh(Context c, JSONObject r, String not) throws IOException, JSONException {
        long now = System.currentTimeMillis()/1000, end = r.optLong("expires");
        boolean refused = r.getString("access").equals(not);
        if (!refused && end > now+120) return r;
        boolean still = !refused && end > now+5;
        if (still && now < r.optLong("from")) return r;
        Answer got;
        try {
            got = send(AUTH+"api/accounts/oauth/token",query("grant_type","refresh_token","client_id",r.getString("client"),"refresh_token",r.getString("refresh"),"resource",RESOURCE),"");
        } catch (IOException lost) { if (still) return r; throw lost; }
        if (got.code == 200) {
            JSONObject next = take(r,json(got.text));
            if (next == null) throw new IOException();
            return next;
        }
        JSONObject said = json(got.text), inner = said.optJSONObject("error");
        String why = inner != null ? inner.optString("code") : said.optString("error");
        if (why.matches("invalid_grant|invalid_refresh_token|token_expired|refresh_token_(expired|invalidated|reused)")) return null;
        if (still) return r;
        throw new IOException();
    }

    static void leave(Context c, JSONObject r) {
        kept(c).edit().remove("models").apply();
        try { send(AUTH+"api/accounts/oauth/revoke",query("token",r.getString("refresh"),"token_type_hint","refresh_token","client_id",r.getString("client")),""); }
        catch (IOException | JSONException untold) { }
    }
}
