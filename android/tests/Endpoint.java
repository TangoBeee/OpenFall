package org.openfall;

import android.content.Context;
import android.view.View;
import android.view.ViewGroup;
import android.widget.*;
import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import org.json.*;

// Only the diagnostic APK has this implementation. Never contact a real provider.
final class Endpoint {
    static boolean preview() { return true; }
    private static volatile String mode = "";
    private static volatile int calls, probes;
    private static ServerSocket server;

    static HttpURLConnection open(String url) throws IOException {
        if (server == null) throw new IOException();
        return (HttpURLConnection)new URL("http://127.0.0.1:"+server.getLocalPort()+"/"+url).openConnection(Proxy.NO_PROXY);
    }

    // The live connection: the real service with a key that does not exist, or the pretend one below.
    static Socket tunnel(String host) throws IOException {
        if (mode.equals("live-tls")) {
            javax.net.ssl.SSLSocket s = (javax.net.ssl.SSLSocket)javax.net.ssl.SSLSocketFactory.getDefault().createSocket(host,443);
            s.startHandshake();
            return s;
        }
        return new Socket(InetAddress.getByName("127.0.0.1"),server.getLocalPort());
    }

    private static void say(OutputStream out,String text) throws IOException {
        byte[] b = text.getBytes(StandardCharsets.UTF_8);
        out.write(0x81);
        if (b.length < 126) out.write(b.length);
        else { out.write(126); out.write(b.length>>8); out.write(b.length&255); }
        out.write(b);
        out.flush();
    }

    private static volatile int sounds;
    static String liveStatus(Session s) {
        return "open=" + (s.live != null) + " ready=" + (s.live != null && s.live.ready) + " running=" + s.running()
            + " score=" + java.util.Arrays.toString(score()) + " picture=" + sawPicture + " streams=" + (PlayScreen.current != null) + " calls=" + calls + " sounds=" + sounds + " listening=" + s.listening + " reply=" + s.reply + " step=" + s.step;
    }

    private static void talk(ServerSocket socket) {
        while (!socket.isClosed()) try (Socket peer = socket.accept()) {
            DataInputStream in = new DataInputStream(new BufferedInputStream(peer.getInputStream()));
            OutputStream out = peer.getOutputStream();
            StringBuilder head = new StringBuilder();
            while (head.indexOf("\r\n\r\n") < 0) head.append((char)in.readUnsignedByte());
            java.util.regex.Matcher key = java.util.regex.Pattern.compile("(?i)sec-websocket-key: (\\S+)").matcher(head);
            if (!key.find() || !head.toString().contains("Authorization: Bearer sk-pretend\r\n") || !head.toString().startsWith("GET /v1/realtime?model=")) continue;
            String accept = android.util.Base64.encodeToString(java.security.MessageDigest.getInstance("SHA-1")
                .digest((key.group(1)+"258EAFA5-E914-47DA-95CA-C5AB0DC85B11").getBytes(StandardCharsets.US_ASCII)),android.util.Base64.NO_WRAP);
            out.write(("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: "+accept+"\r\n\r\n").getBytes(StandardCharsets.US_ASCII));
            out.flush();
            String screen = "";
            sounds = 0;
            while (true) {
                int op = in.readUnsignedByte()&15, size = in.readUnsignedByte()&127;
                long length = size == 126 ? in.readUnsignedShort() : size == 127 ? in.readLong() : size;
                byte[] mask = new byte[4], data = new byte[(int)length];
                in.readFully(mask);
                in.readFully(data);
                if (op == 8) break;
                if (op != 1) continue;
                for (int i=0;i<data.length;i++) data[i] ^= mask[i&3];
                JSONObject e = new JSONObject(new String(data,StandardCharsets.UTF_8));
                switch (e.getString("type")) {
                    case "session.update" -> say(out,"{\"type\":\"session.updated\"}");
                    case "conversation.item.create" -> {
                        JSONArray content = e.getJSONObject("item").optJSONArray("content");
                        String text = content == null ? "" : content.getJSONObject(0).optString("text");
                        if (text.contains("Star")) screen = text;
                    }
                    case "input_audio_buffer.append" -> {
                        if (++sounds != 10) continue;
                        String id = "\",\"item_id\":\"said1\"";
                        say(out,"{\"type\":\"input_audio_buffer.speech_started"+id+"}");
                        say(out,"{\"type\":\"input_audio_buffer.speech_stopped"+id+"}");
                        say(out,"{\"type\":\"input_audio_buffer.committed"+id+"}");
                        say(out,"{\"type\":\"conversation.item.input_audio_transcription.completed"+id+",\"transcript\":\"Please find the star control and switch it on\"}");
                    }
                    case "response.create" -> {
                        String n = String.valueOf(++calls);
                        JSONObject body = new JSONObject().put("messages",new JSONArray().put(new JSONObject().put("role","user").put("content",screen)));
                        String star = calls == 1 ? Check.elementId(body,"Star") : null;
                        JSONObject act = new JSONObject().put("steps",star == null ? new JSONArray()
                            : new JSONArray().put(new JSONObject().put("op","click").put("id",star)));
                        if (star == null) act.put("done","Finished");
                        say(out,new JSONObject().put("type","response.created").put("response",new JSONObject().put("id","r"+n)
                            .put("metadata",e.getJSONObject("response").getJSONObject("metadata"))).toString());
                        say(out,new JSONObject().put("type","response.function_call_arguments.done").put("response_id","r"+n)
                            .put("call_id","c"+n).put("name","act").put("arguments",act.toString()).toString());
                        say(out,"{\"type\":\"response.done\",\"response\":{\"id\":\"r"+n+"\",\"status\":\"completed\"}}");
                    }
                    default -> { }
                }
            }
        } catch (Exception over) { }
    }

    private static volatile java.io.File sound;
    static InputStream microphone() throws IOException {
        if (sound == null) return null;
        InputStream said = new FileInputStream(sound);
        byte[] none = new byte[32000*60];
        java.util.Random room = new java.util.Random(1);
        for (int i=0;i<none.length;i+=2) none[i] = (byte)(room.nextInt(21)-10);
        return new SequenceInputStream(new SequenceInputStream(new ByteArrayInputStream(none,0,32000),said),new ByteArrayInputStream(none));
    }
    // The phone's own browser, at a pretend ChatGPT and OpenRouter that say yes at once.
    static void browse(Context c, String url) {
        c.startActivity(new android.content.Intent(android.content.Intent.ACTION_VIEW,android.net.Uri.parse("http://127.0.0.1:"+server.getLocalPort()+"/"+url))
            .setPackage("com.android.chrome").addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK));
    }
    private static volatile String told = "";
    static String signStatus(Context c) { return "told=" + told + " ai=" + new Vault(c).ai() + " models=" + SignIn.offered(c) + " signing=" + Session.get(c).signing() + " saved=" + Session.get(c).saved + " reply=" + Session.get(c).reply; }
    private static String b64(byte[] b) { return java.util.Base64.getUrlEncoder().withoutPadding().encodeToString(b); }
    private static java.util.Map<String,String> form(String s) {
        java.util.Map<String,String> all = new java.util.HashMap<>();
        for (String p : s.split("&")) if (p.indexOf('=') > 0) all.put(p.substring(0,p.indexOf('=')),URLDecoder.decode(p.substring(p.indexOf('=')+1),StandardCharsets.UTF_8));
        return all;
    }
    private static void plan(ServerSocket socket) {
        java.util.Map<String,String> asked = new java.util.HashMap<>();
        java.security.KeyPair pair;
        try {
            java.security.KeyPairGenerator g = java.security.KeyPairGenerator.getInstance("RSA");
            g.initialize(2048);
            pair = g.generateKeyPair();
        } catch (java.security.GeneralSecurityException never) { return; }
        int given = 0, good = 0;
        while (!socket.isClosed()) try (Socket peer = socket.accept()) {
            peer.setSoTimeout(4000);
            BufferedReader in = new BufferedReader(new InputStreamReader(peer.getInputStream(),StandardCharsets.ISO_8859_1));
            String first = in.readLine(), header, bearer = "";
            int length = 0;
            while (!(header = in.readLine()).isEmpty()) {
                if (header.toLowerCase(java.util.Locale.ROOT).startsWith("content-length:")) length = Integer.parseInt(header.substring(15).trim());
                if (header.startsWith("Authorization: Bearer ")) bearer = header.substring(22);
            }
            char[] chars = new char[length];
            for (int i=0;i<length;) i += in.read(chars,i,length-i);
            String body = new String(new String(chars).getBytes(StandardCharsets.ISO_8859_1),StandardCharsets.UTF_8), answer = "{}", more = "";
            int code = 200;
            if (first.contains("/authorize?") || first.contains("openrouter.ai/auth?")) {
                asked = form(first.substring(first.indexOf('?')+1,first.lastIndexOf(' ')));
                boolean router = first.contains("openrouter");
                code = 302;
                more = "Location: "+asked.get(router ? "callback_url" : "redirect_uri")+"?state="+asked.get("state")
                    +(mode.equals("sign-no") ? "&error=access_denied" : router ? "&code=c-1" : "&code=c-1&client_id=oaiapp_test")+"\r\n";
                told += router ? "router " : "page ";
            } else if (first.contains("/oauth/token")) {
                java.util.Map<String,String> f = form(body);
                boolean begins = "authorization_code".equals(f.get("grant_type"));
                if (begins ? !"c-1".equals(f.get("code")) || !Provider.challenge(f.get("code_verifier")).equals(asked.get("code_challenge")) : !("refresh-"+given).equals(f.get("refresh_token"))) code = 400;
                good = ++given;
                String head = b64("{\"alg\":\"RS256\",\"kid\":\"k\"}".getBytes(StandardCharsets.UTF_8))+"."+b64(new JSONObject().put("iss","https://auth.openai.com")
                    .put("aud","oaiapp_test").put("sub","somebody").put("nonce",asked.get("nonce")).put("exp",4102444800L).toString().getBytes(StandardCharsets.UTF_8));
                java.security.Signature s = java.security.Signature.getInstance("SHA256withRSA");
                s.initSign(pair.getPrivate());
                s.update(head.getBytes(StandardCharsets.US_ASCII));
                // The first one is nearly over, so the first request has to renew it.
                answer = new JSONObject().put("access_token","access-"+given).put("refresh_token","refresh-"+given).put("id_token",mode.equals("sign-forged") ? head+"."+b64(new byte[256]) : head+"."+b64(s.sign()))
                    .put("expires_in",begins ? 30 : 3600).put("scope","openid chatgpt.tokens.use.direct").toString();
                told += begins ? "token " : "renewed ";
            } else if (first.contains("jwks.json")) {
                java.security.interfaces.RSAPublicKey k = (java.security.interfaces.RSAPublicKey)pair.getPublic();
                answer = new JSONObject().put("keys",new JSONArray().put(new JSONObject().put("kty","RSA").put("kid","k").put("e","AQAB").put("n",b64(java.util.Arrays.copyOfRange(k.getModulus().toByteArray(),1,257))))).toString();
            } else if (first.contains("/revoke")) told += "revoked ";
            else if (first.contains("/auth/keys")) answer = "{\"key\":\"sk-or-pretend-key\"}";
            else if (!bearer.equals("access-"+good)) { code = 401; told += "refused "; }
            else if (first.contains("/models")) answer = "{\"models\":[{\"slug\":\"big\",\"visibility\":\"list\",\"description\":\"The most capable.\"},{\"slug\":\"quick\",\"visibility\":\"list\",\"description\":\"Good at computer use.\",\"supported_reasoning_levels\":[{\"effort\":\"low\"}]}]}";
            else if (first.contains("/responses ")) {
                JSONObject request = new JSONObject(body);
                JSONArray input = request.getJSONArray("input"), messages = new JSONArray();
                if (!request.getString("model").equals("quick") || request.getBoolean("store") || !input.getJSONObject(0).getString("role").equals("developer")) { told += "wrong "; continue; }
                for (int i=0;i<input.length();i++) {
                    JSONArray parts = input.getJSONObject(i).getJSONArray("content");
                    messages.put(new JSONObject().put("role",input.getJSONObject(i).getString("role")).put("content",parts.getJSONObject(parts.length()-1).getString("text")));
                }
                if (calls == 1 && !told.contains("refused")) { good = -1; code = 401; told += "refused "; }
                else {
                    String id = Check.elementId(new JSONObject().put("messages",messages),"Star"), says = calls++ == 0 && id != null ? "click "+id : "done \"Finished\"";
                    answer = "event: x\ndata: "+new JSONObject().put("type","response.output_text.delta").put("output_index",0).put("delta",says)
                        +"\n\nevent: y\ndata: {\"type\":\"response.completed\",\"response\":{\"id\":\"r\",\"usage\":{\"input_tokens\":9,\"output_tokens\":2}}}\n\n";
                }
            } else code = 404;
            OutputStream out = peer.getOutputStream();
            out.write(("HTTP/1.1 "+code+" Test\r\nConnection: close\r\n"+more+"\r\n"+(code == 302 ? "" : answer)).getBytes(StandardCharsets.UTF_8));
            out.flush();
        } catch (Exception disconnected) { }
    }

    private static void serve(ServerSocket socket) {
        while (!socket.isClosed()) try (Socket peer = socket.accept()) {
            peer.setSoTimeout(4000);
            BufferedReader in = new BufferedReader(new InputStreamReader(peer.getInputStream(),StandardCharsets.ISO_8859_1));
            String header, first = in.readLine();
            Ai ai = null;
            for (Ai one : Ai.values()) if (!one.base.isEmpty() && first.contains(" /"+one.base)) ai = one;
            boolean fake = false, version = false;
            int length = 0;
            while (!(header = in.readLine()).isEmpty()) {
                fake |= header.equalsIgnoreCase(switch (ai) {
                    case ANTHROPIC -> "x-api-key: sk-ant-pretend";
                    case GEMINI -> "x-goog-api-key: AIza-pretend";
                    case OPENROUTER -> "Authorization: Bearer sk-or-pretend";
                    default -> "Authorization: Bearer sk-pretend";
                });
                version |= header.toLowerCase(java.util.Locale.ROOT).startsWith("anthropic-version:");
                if (header.toLowerCase(java.util.Locale.ROOT).startsWith("content-length:"))
                    length = Integer.parseInt(header.substring(15).trim());
            }
            if (first.startsWith("GET ")) {
                probes++;
                PrintWriter out = new PrintWriter(peer.getOutputStream(),true);
                out.print("HTTP/1.1 "+(fake && (ai != Ai.ANTHROPIC || version) ? 200 : 401)+" Test\r\nConnection: close\r\n\r\n{}");
                out.flush();
                continue;
            }
            if (!fake || length <= 0 || length > 4194304) continue;
            char[] chars = new char[length];
            for (int i=0;i<length;) {
                int n = in.read(chars,i,length-i);
                if (n < 0) throw new EOFException();
                i += n;
            }
            JSONObject request = new JSONObject(new String(new String(chars).getBytes(StandardCharsets.ISO_8859_1),StandardCharsets.UTF_8));
            if (!switch (ai) {
                case ANTHROPIC -> version && request.getString("model").startsWith("claude-") && first.contains("/messages ");
                case GEMINI -> request.has("contents") && first.contains(":streamGenerateContent?alt=sse ");
                case OPENROUTER -> request.getJSONObject("provider").getBoolean("zdr") && request.has("messages");
                default -> "gpt-6-luna".equals(request.getString("model")) && request.has("reasoning_effort") && request.has("messages");
            }) continue;
            if (ai == Ai.GEMINI) {
                JSONArray messages = new JSONArray(), contents = request.getJSONArray("contents");
                for (int i=0;i<contents.length();i++) {
                    JSONArray parts = contents.getJSONObject(i).getJSONArray("parts");
                    messages.put(new JSONObject().put("role",contents.getJSONObject(i).getString("role"))
                        .put("content",parts.getJSONObject(parts.length()-1).getString("text")));
                }
                request.put("messages",messages);
            }
            int count = calls++;
            String test = mode;
            int code = test.equals("quota") ? 429 : test.matches("[0-9]+") ? Integer.parseInt(test) : 200;
            PrintWriter out = new PrintWriter(new OutputStreamWriter(peer.getOutputStream(),StandardCharsets.UTF_8),true);
            out.print("HTTP/1.1 "+code+" Test\r\nConnection: close\r\nRetry-After: 1\r\nContent-Type: text/event-stream\r\n\r\n");
            if (code != 200) {
                out.println(test.equals("quota") ? "{\"error\":{\"code\":\"insufficient_quota\"}}" : "{\"error\":{\"message\":\"private fixture\"}}");
            } else if (test.equals("cut")) out.println("data: {");
            else {
                String id = mode.startsWith("play") ? null : Check.elementId(request,"Star");
                String response = count == 0 && id != null ? "click "+id : "done \"Finished\"";
                if (mode.startsWith("play")) response = playing(request.getJSONArray("messages").toString());
                String said = JSONObject.quote(response);
                out.println(switch (ai) {
                    case ANTHROPIC -> "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n"
                        +"data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":"+said+"}}\n\ndata: {\"type\":\"message_stop\"}\n";
                    case GEMINI -> "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":"+said+"}]},\"finishReason\":\"STOP\"}]}\n";
                    default -> "data: {\"choices\":[{\"delta\":{\"content\":"+said+"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]";
                });
            }
        } catch (Exception disconnected) { }
    }

    // A release that is this very app, with a list that was signed outside.
    private static byte[] list = {}, seal = {};
    static void sealed(String l, String s) {
        list = bytes(l);
        seal = s.getBytes(StandardCharsets.UTF_8);
    }
    private static byte[] bytes(String hex) {
        byte[] b = new byte[hex.length() / 2];
        for (int i = 0; i < b.length; i++) b[i] = (byte)Integer.parseInt(hex.substring(2 * i,2 * i + 2),16);
        return b;
    }
    private static void releases(ServerSocket socket, String apk) {
        while (!socket.isClosed()) try (Socket s = socket.accept()) {
            BufferedReader in = new BufferedReader(new InputStreamReader(s.getInputStream()));
            String asked = in.readLine();
            for (String line; (line = in.readLine()) != null && !line.isEmpty();) { }
            OutputStream out = s.getOutputStream();
            boolean app = asked.contains(".apk");
            byte[] body = asked.contains("releases/latest") ? "{\"tag_name\":\"v9.0.0\",\"assets\":[{\"name\":\"Openfall-Android.apk\"}]}".getBytes(StandardCharsets.UTF_8)
                : asked.contains("update.txt") ? list : asked.contains("update.sig") ? seal : app ? java.nio.file.Files.readAllBytes(java.nio.file.Paths.get(apk)) : new byte[0];
            // Another file under the same name.
            if (app && mode.equals("update-other")) body[body.length / 2] ^= 1;
            out.write(("HTTP/1.1 200 OK\r\nContent-Length: " + body.length + "\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.UTF_8));
            out.write(body);
            out.flush();
        } catch (IOException gone) { }
    }

    private static volatile long playedAt;
    private static volatile boolean sawPicture;
    // What a model would say to these two games.
    private static String playing(String prompt) {
        if (!prompt.contains("LIVE CONTROL")) return "play";
        if (playedAt == 0) {
            playedAt = android.os.SystemClock.uptimeMillis();
            sawPicture = prompt.contains("data:image");
            return "reflex \"go\"\nwhile (time() < 9) {\n" + (mode.startsWith("play-fast")
                ? "  const red = find(\"red\"), me = find(\"orange\");\n  if (red && me && red.left > me.left && red.left - me.right < W * 0.2) tap(\"space\");"
                : "  const o = find(\"blue\");\n  if (o) click(o.x, o.y);") + "\n  wait(0.02);\n}\nend\n";
        }
        return android.os.SystemClock.uptimeMillis() - playedAt < 9000 ? "keep" : "done \"Finished\"";
    }
    private static int[] score() {
        java.util.ArrayDeque<android.view.accessibility.AccessibilityNodeInfo> todo = new java.util.ArrayDeque<>();
        Hands h = Hands.currentService();
        if (h != null && h.getRootInActiveWindow() != null) todo.add(h.getRootInActiveWindow());
        while (!todo.isEmpty()) {
            android.view.accessibility.AccessibilityNodeInfo n = todo.poll();
            String[] words = String.valueOf(n.getContentDescription()).split(" ");
            if (words.length == 4 && words[0].equals("Score")) return new int[]{Integer.parseInt(words[1]),Integer.parseInt(words[3])};
            for (int i=0;i<n.getChildCount();i++) if (n.getChild(i) != null) todo.add(n.getChild(i));
        }
        return new int[]{-1,-1};
    }

    private static View find(View view,String title) {
        if (title == null && view instanceof EditText) return view;
        if (view instanceof Button && ((Button)view).getText().toString().equals(title)
            || title != null && title.contentEquals(view.getContentDescription() == null ? "" : view.getContentDescription())) return view;
        if (view instanceof ViewGroup g) for (int i=0;i<g.getChildCount();i++) {
            View v = find(g.getChildAt(i),title);
            if (v != null) return v;
        }
        return null;
    }

    static boolean recordingNotification(Context c) {
        for (android.service.notification.StatusBarNotification n :
                c.getSystemService(android.app.NotificationManager.class).getActiveNotifications()) {
            if (n.getId() == CaptureRecording.NOTIFICATION) return true;
        }
        return false;
    }

    static boolean run(Context c,String test) throws Exception {
        Session s = Session.get(c);
        if (test.equals("record")) return s.recordingCommand("record my screen for 20 seconds",false) && s.recording != null;
        if (test.equals("record-three"))
            return s.recordingCommand("record my screen for 3 seconds",false) && s.recording != null;
        if (test.equals("record-started"))
            return s.recording != null && (s.recording.state.phase == RecordingState.Phase.STARTING || s.recording.running());
        if (test.equals("record-frames"))
            return s.recording != null && s.recording.service != null && s.recording.service.drewPublicFrame;
        if (test.equals("record-consent")) {
            Island island = Hands.currentIsland();
            return s.recording != null && s.recording.waiting() && s.recording.promptOpened
                && island != null && island.recordingConsentHint() && !island.recordingIndicator()
                && "protected".equals(Hands.handle(new JSONObject().put("op","back"),() -> false).optString("error"));
        }
        if (test.equals("record-clean") || test.equals("record-saved")) {
            Island island = Hands.currentIsland();
            boolean saved = test.equals("record-saved");
            if (saved ? s.recordingReply == null || !"Screen recording saved.".equals(s.reply) : s.recordingFile != null)
                return false;
            if (s.recording != null || Recording.consentOpen || island == null
                    || saved && !island.recordingCardShown()
                    || island.recordingIndicator() || island.recordingConsentHint()) return false;
            return !recordingNotification(c);
        }
        // The same as if the phone's recognizer had written it down.
        if (test.startsWith("heard-")) {
            if (!s.active || s.work == null || s.running()) return false;
            s.typing = false;
            s.listening = true;
            s.reply = "";
            s.heard(test.equals("heard-close") ? "Close Chrome" : "Open Chrome");
            return s.running();
        }
        if (test.startsWith("said-")) return !s.running() && s.reply.startsWith(test.equals("said-open") ? "Opening" : test.equals("said-closed") ? "Chrome is closed" : "Chrome is not open");
        if (test.startsWith("sound")) {
            java.io.File f = new java.io.File("/data/local/tmp/said.pcm");
            sound = test.equals("sound") ? f : null;
            return sound == null || f.canRead();
        }
        if (test.equals("plan-why")) { told = "active=" + s.active + " running=" + s.running() + " work=" + (s.work != null) + " listening=" + s.listening + " typing=" + s.typing + " words=" + s.words + " speech=" + Voice.available(c) + " front=" + Hands.handle(new JSONObject().put("op","front"),() -> false); return false; }
        // Through the phone's real browser, with a pretend service behind it.
        if (test.equals("sign-rules")) { SignInTest.tokens(); return true; }
        if (test.startsWith("sign-")) {
            if (s.screen == null) return false;
            if (server != null) server.close();
            server = new ServerSocket(0,8,InetAddress.getByName("127.0.0.1"));
            ServerSocket socket = server;
            mode = test;
            told = "";
            calls = 0;
            new Thread(() -> plan(socket)).start();
            return find(s.screen.getWindow().getDecorView(),test.equals("sign-router") ? "Continue with OpenRouter" : "Continue with ChatGPT").performClick();
        }
        if (test.equals("signed-plan")) return !s.signing() && new Vault(c).ai() == Ai.CHATGPT && told.equals("page token ") && new Vault(c).models(Ai.CHATGPT,"").toString().equals("[big, quick]");
        if (test.equals("signed-router")) return !s.signing() && new Vault(c).ai() == Ai.OPENROUTER && told.contains("router") && told.contains("revoked");
        if (test.equals("signed-not")) return !s.signing() && new Vault(c).ai() == null && told.contains("page");
        if (test.equals("plan-ask")) {
            if (!s.active || s.running() || s.work == null || !Check.fixture()) return false;
            s.submit("Please find the star control on this screen and switch it on for me",false);
            return true;
        }
        if (test.equals("plan-check")) return !s.running() && s.reply.contains("Finished") && told.equals("page token renewed refused renewed ") && calls > 1;
        if (test.equals("forget")) { s.end(); new Vault(c).save(Ai.OPENAI,""); return new Vault(c).ai() == null; }
        // The key itself tells whose it is, whatever was chosen on the page.
        if (test.startsWith("save-")) {
            if (s.screen == null) return false;
            if (server != null) server.close();
            server = new ServerSocket(0,4,InetAddress.getByName("127.0.0.1"));
            ServerSocket socket = server;
            probes = 0;
            new Thread(() -> serve(socket)).start();
            View view = s.screen.getWindow().getDecorView();
            ((EditText)find(view,null)).setText(" "+test.substring(5)+" \n");
            return find(view,"Save key").performClick();
        }
        if (test.startsWith("has-")) return !s.saving && probes == 1 && String.valueOf(new Vault(c).ai()).equals(test.substring(4));
        // "begin" is the same without an AI, for somebody who went through the setup.
        if (test.equals("begin")) c.getSharedPreferences("setup",0).edit().putBoolean("ready",true).commit();
        if (test.equals("start") || test.equals("begin")) {
            if (s.screen == null || test.equals("start") && !new Vault(c).enabled()) return false;
            return find(s.screen.getWindow().getDecorView(),"Start Openfall").performClick();
        }
        if (test.equals("check")) {
            if (s.running() || s.reply.contains("private fixture") || s.reply.contains("pretend")) return false;
            String expected = switch (mode) {
                case "401","403" -> "refused your key";
                case "404" -> "model";
                case "quota" -> "credit";
                case "429" -> "rate limit";
                case "500" -> "busy";
                case "cut" -> "interrupted";
                case "network" -> "internet";
                case "offline" -> "needs AI";
                default -> "Finished";
            };
            return s.reply.contains(expected) && (mode.matches("401|403|404|quota") ? calls == 1 :
                mode.matches("500|429|cut") ? calls > 1 : !mode.equals("good") || calls > 0);
        }
        if (test.equals("repair")) {
            if (!s.action.equals("key") || s.retry.isEmpty()) return false;
            s.recover();
            return s.action.isEmpty();
        }
        if (test.equals("offered")) return s.action.equals("retry") && s.reply.startsWith("Saved.") && !s.retry.isEmpty() && !s.running();
        if (test.equals("again")) {
            if (server != null) server.close();
            server = new ServerSocket(0,4,InetAddress.getByName("127.0.0.1"));
            ServerSocket socket = server;
            mode = "good";
            calls = 0;
            new Thread(() -> serve(socket)).start();
            s.recover();
            return s.running();
        }
        if (test.matches("good|401|403|404|quota|429|500|cut|network|offline")) {
            if (!s.active || s.running() || s.work == null || !Check.fixture()) return false;
            if (server != null) server.close();
            server = new ServerSocket(0,4,InetAddress.getByName("127.0.0.1"));
            ServerSocket socket = server;
            mode = test;
            calls = 0;
            if (mode.equals("network") || mode.equals("offline")) socket.close();
            else new Thread(() -> serve(socket)).start();
            if (mode.equals("offline")) new Vault(c).save(Ai.OPENAI,"");
            if (mode.equals("good")) { s.type(); return true; }
            s.submit("Please find the star control on this screen and switch it on for me",false);
            return true;
        }
        if (test.equals("live") || test.equals("live-tls")) {
            if (!s.active || s.running() || s.work == null || !Check.fixture()) return false;
            if (server != null) server.close();
            server = new ServerSocket(0,4,InetAddress.getByName("127.0.0.1"));
            ServerSocket socket = server;
            mode = test;
            calls = 0;
            if (test.equals("live")) new Thread(() -> talk(socket)).start();
            s.setLiveVoice(true);
            // The emulator has no voice: this stands for half a second of one.
            if (test.equals("live")) for (int i=0;i<25;i++) s.openLive().write(new byte[960]);
            return true;
        }
        if (test.equals("live-check")) return s.live != null && s.live.ready && !s.running() && s.reply.equals("Finished") && calls > 1;
        if (test.equals("live-refused")) return s.live == null && s.listening && s.reply.startsWith("The provider refused your key") && !s.reply.contains("pretend");
        if (test.equals("play-fast") || test.equals("play-slow")) {
            if (!s.active || s.running() || s.work == null || !Check.fixture()) return false;
            if (server != null) server.close();
            server = new ServerSocket(0,4,InetAddress.getByName("127.0.0.1"));
            ServerSocket socket = server;
            mode = test;
            calls = 0;
            playedAt = 0;
            new Thread(() -> serve(socket)).start();
            s.submit("Play this game for me",false);
            return true;
        }
        if (test.equals("play-asks")) return Recording.consentOpen && PlayScreen.question != null && !PlayScreen.question.isDone();
        if (test.equals("play-check")) {
            int[] now = score();
            if (s.running() || PlayScreen.current != null || !s.reply.contains("Finished") || !sawPicture) return false;
            return mode.equals("play-fast") ? now[0] >= 5 && now[0] + now[1] == 6 : now[0] >= 8 && now[1] == 0;
        }
        if (test.equals("update-look")) {
            if (server != null) server.close();
            server = new ServerSocket(0,4,InetAddress.getByName("127.0.0.1"));
            ServerSocket socket = server;
            new Thread(() -> releases(socket,s.app.getApplicationInfo().sourceDir)).start();
            Update.look(s,true);
            return true;
        }
        if (test.equals("update-kept")) return Hands.connected() && String.valueOf(new Vault(s.app).ai()).equals("OPENAI");
        if (test.equals("update-found")) return Update.ready(s.app).equals("v9.0.0") && !Update.busy;
        if (test.equals("update-other") || test.equals("update-good")) { mode = test; Update.install(s); return Update.busy; }
        if (test.equals("update-refused")) return !Update.busy && Update.problem.equals(Update.DAMAGED);
        if (test.equals("update-asked")) return !Update.busy && Update.problem.isEmpty();
        if (test.equals("live-off")) { s.setLiveVoice(false); return s.live == null; }
        if (test.equals("end")) { s.end(); return true; }
        if (!test.matches("rest|listening|words|working|reply|question|text|dot|clear")) return false;
        if (s.active || !Hands.connected()) return false;
        s.dismiss();
        s.preview = test.equals("clear") ? "" : test;
        s.listening = test.equals("listening") || test.equals("words");
        s.typing = test.equals("text");
        s.words = test.equals("words") ? "Show my next meeting" : "";
        s.step = test.equals("working") ? "Looking for the time" : "";
        s.reply = test.equals("reply") ? "Your next meeting is at 3:30 this afternoon. I’ve opened the details." : "";
        s.question = test.equals("question") ? "Send the updated invitation to the group?" : "";
        s.draw();
        Hands.level(.8f);
        return true;
    }
}
