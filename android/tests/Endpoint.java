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
    private static volatile int calls;
    private static ServerSocket server;

    static HttpURLConnection open() throws IOException {
        if (server == null) throw new IOException();
        return (HttpURLConnection)new URL("http://127.0.0.1:"+server.getLocalPort()+"/").openConnection(Proxy.NO_PROXY);
    }

    private static void serve(ServerSocket socket) {
        while (!socket.isClosed()) try (Socket peer = socket.accept()) {
            peer.setSoTimeout(4000);
            BufferedReader in = new BufferedReader(new InputStreamReader(peer.getInputStream(),StandardCharsets.ISO_8859_1));
            String header;
            boolean fake = false;
            int length = 0;
            while (!(header = in.readLine()).isEmpty()) {
                if (header.equalsIgnoreCase("Authorization: Bearer pretend")) fake = true;
                if (header.toLowerCase(java.util.Locale.ROOT).startsWith("content-length:"))
                    length = Integer.parseInt(header.substring(15).trim());
            }
            if (!fake || length <= 0 || length > 4194304) continue;
            char[] chars = new char[length];
            for (int i=0;i<length;) {
                int n = in.read(chars,i,length-i);
                if (n < 0) throw new EOFException();
                i += n;
            }
            JSONObject request = new JSONObject(new String(new String(chars).getBytes(StandardCharsets.ISO_8859_1),StandardCharsets.UTF_8));
            if (!request.getBoolean("stream") || !"gpt-6-luna".equals(request.getString("model"))
                    || !request.has("reasoning_effort") || !request.has("messages")) continue;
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
                out.println("data: "+new JSONObject().put("choices",new JSONArray().put(new JSONObject()
                    .put("delta",new JSONObject().put("content",response)).put("finish_reason","stop"))));
                out.println();
                out.println("data: [DONE]");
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

    static boolean run(Context c,String test) throws Exception {
        Session s = Session.get(c);
        if (test.equals("save")) {
            if (s.screen == null) return false;
            View view = s.screen.getWindow().getDecorView();
            ((EditText)find(view,null)).setText(" pretend \n");
            return find(view,"Save key").performClick();
        }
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
            if (mode.equals("offline")) new Vault(c).save("");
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
