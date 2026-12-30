package org.openfall;

import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.FutureTask;

public final class ProviderTest {
    private static final byte[] REQUEST = "{\"stream\":true}".getBytes(StandardCharsets.US_ASCII);
    private static String ask(int port) throws Exception {
        HttpURLConnection c = (HttpURLConnection)new URL("http://127.0.0.1:"+port+"/").openConnection(Proxy.NO_PROXY);
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        Provider.stream(c,Ai.OPENAI,new String[]{"anthropic-version: 1"},REQUEST,"pretend".getBytes(StandardCharsets.US_ASCII),out);
        return out.toString("UTF-8");
    }

    // The secret goes with the code and never into the address of the page.
    private static String signIn(int code,String response,String given) throws Exception {
        try (ServerSocket server = new ServerSocket(0,1,InetAddress.getByName("127.0.0.1"))) {
            FutureTask<Void> reply = new FutureTask<>(() -> {
                try (Socket socket = server.accept()) {
                    socket.setSoTimeout(3000);
                    InputStream in = socket.getInputStream();
                    StringBuilder all = new StringBuilder();
                    while (!all.toString().endsWith("\"S256\"}")) all.append((char)in.read());
                    assert all.toString().startsWith("POST /auth/keys ") && all.toString().contains("{\"code\":\"c-1\",\"code_verifier\":\"hidden\"");
                    socket.getOutputStream().write(("HTTP/1.1 "+code+" Test\r\nConnection: close\r\n\r\n"+response).getBytes(StandardCharsets.US_ASCII));
                }
                return null;
            });
            if (given.equals("c-1")) new Thread(reply).start();
            String key = Provider.key((HttpURLConnection)new URL("http://127.0.0.1:"+server.getLocalPort()+"/auth/keys").openConnection(Proxy.NO_PROXY),given,"hidden");
            if (given.equals("c-1")) reply.get();
            return key;
        }
    }
    private static void signIns() throws Exception {
        assert Provider.signIn("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").contains("code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&");
        assert Provider.secret().length() == 64 && !Provider.secret().equals(Provider.secret());
        assert "sk-or-v1-pretend-key".equals(signIn(200,"{\"key\": \"sk-or-v1-pretend-key\",\"user\":null}","c-1"));
        assert signIn(403,"{}","c-1") == null && signIn(200,"","c\",\"x\":\"") == null;
        for (String odd : new String[]{"{}","{\"key\":\"evil\\nheader\"}"}) {
            try { signIn(200,odd,"c-1"); assert false; } catch (IOException right) { }
        }
    }

    private static void check(int code,String response,String expected) throws Exception {
        try (ServerSocket server = new ServerSocket(0,1,InetAddress.getByName("127.0.0.1"))) {
            FutureTask<Boolean> reply = new FutureTask<>(() -> {
                try (Socket socket = server.accept()) {
                    socket.setSoTimeout(3000);
                    BufferedReader in = new BufferedReader(new InputStreamReader(socket.getInputStream(),StandardCharsets.US_ASCII));
                    String line;
                    boolean auth = false;
                    while (!(line = in.readLine()).isEmpty()) auth |= line.equals("Authorization: Bearer pretend");
                    assert auth;
                    for (byte b : REQUEST) assert in.read() == b;
                    PrintWriter out = new PrintWriter(socket.getOutputStream(),true,StandardCharsets.US_ASCII);
                    out.print("HTTP/1.1 "+code+" Test\r\nConnection: close\r\nRetry-After: 3\r\n\r\n"+response);
                    out.flush();
                    return true;
                }
            });
            new Thread(reply).start();
            String result = ask(server.getLocalPort());
            assert reply.get();
            assert expected.equals(result) : code+" "+result;
        }
    }

    public static void main(String[] args) throws Exception {
        signIns();
        String get = "GET /v1/realtime?model=gpt-realtime-2.1-mini HTTP/1.1\r\n", rest = "Host: api.openai.com\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: abc=\r\n\r\n";
        assert Ai.OPENAI.live(get+rest,"k").equals(get+"Authorization: Bearer k\r\n"+rest);
        for (String bad : new String[]{"GET /v1/files HTTP/1.1\r\n"+rest,get+rest.replace("api.openai.com","example.com"),
            get+"Authorization: x\r\n"+rest,get+rest.replace("Host: api.openai.com\r\n",""),get.replace("GET","POST")+rest})
            assert Ai.OPENAI.live(bad,"k") == null;
        assert Ai.GEMINI.live(get+rest,"k") == null && Ai.ANTHROPIC.live(get+rest,"k") == null;
        for (int code : new int[]{401,403,404,429,500}) check(code,"private body",code+" refused 3\n");
        check(429,"{\"code\":\"insufficient_quota\",\"message\":\"private\"}","429 quota 3\n");
        check(400,"bad reasoning_effort","400 effort 3\n");
        check(403,"{\"message\":\"Key limit exceeded (total limit)\"}","403 quota 3\n");
        check(400,"Your credit balance is too low","400 quota 3\n");
        check(400,"unknown service_tier","400 tier 3\n");
        for (String tail : new String[]{"","data: [DONE]\n"}) {
            String chunk = "data: {\"choices\":[{\"delta\":{\"content\":\"click 7\"}}]}\n"+tail;
            check(200,chunk,"200 ok 0\n"+chunk);
        }
        int port;
        try (ServerSocket free = new ServerSocket(0,1,InetAddress.getByName("127.0.0.1"))) { port = free.getLocalPort(); }
        assert ask(port).equals("0 network 0\n");
        assert Ai.of("sk-or-v1-abc",Ai.OPENAI) == Ai.OPENROUTER && Ai.of("sk-ant-abc",Ai.OPENROUTER) == Ai.ANTHROPIC;
        assert Ai.of("sk-proj-abc",Ai.GEMINI) == Ai.OPENAI && Ai.of("AIzaabc",Ai.OPENAI) == Ai.GEMINI && Ai.of("other",Ai.GEMINI) == Ai.GEMINI;
        assert !Ai.OPENFALL.shown() && !Ai.OPENFALL.allows("https://example.com/") && Ai.of("of-abc",Ai.OPENAI) == Ai.OPENAI;
        assert Ai.OPENROUTER.allows("https://openrouter.ai/api/v1/chat/completions");
        for (String url : new String[]{"https://openrouter.ai.example.com/api/v1/chat","http://openrouter.ai/api/v1/chat","https://openrouter.ai/api/v1/../x","https://openrouter.ai/api/v1/x@y","https://api.openai.com/v1/models"})
            assert !Ai.OPENROUTER.allows(url) : url;
        System.out.println("provider");
    }
}
