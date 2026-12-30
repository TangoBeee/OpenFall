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
                String id = Check.elementId(request,"Star");
                String response = count == 0 && id != null ? "click "+id : "done \"Finished\"";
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
        if (test.equals("start")) {
            if (s.screen == null || !new Vault(c).enabled()) return false;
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
