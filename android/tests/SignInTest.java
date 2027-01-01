package org.openfall;

import java.io.*;
import java.math.BigInteger;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.*;
import java.security.interfaces.RSAPublicKey;
import java.util.*;
import java.util.concurrent.FutureTask;
import org.json.*;

public final class SignInTest {
    // Android does not check "assert".
    private static void yes(boolean right) { if (!right) throw new AssertionError(); }
    private static String plain(byte[] b) { return Base64.getUrlEncoder().withoutPadding().encodeToString(b); }
    private static String plain(String s) { return plain(s.getBytes(StandardCharsets.UTF_8)); }
    private static byte[] bytes(BigInteger n) { return n.toByteArray(); }

    private static String token(KeyPair pair, String head, JSONObject says) throws Exception {
        String words = plain(head)+"."+plain(says.toString());
        Signature s = Signature.getInstance("SHA256withRSA");
        s.initSign(pair.getPrivate());
        s.update(words.getBytes(StandardCharsets.US_ASCII));
        return words+"."+plain(s.sign());
    }
    private static JSONObject says() throws JSONException {
        return new JSONObject().put("iss","https://auth.openai.com").put("aud","client-1").put("exp",2000).put("nonce","n-1").put("sub","person");
    }
    private static JSONObject keys(KeyPair pair) throws JSONException {
        RSAPublicKey key = (RSAPublicKey)pair.getPublic();
        return new JSONObject().put("keys",new JSONArray().put(new JSONObject().put("kty","RSA").put("kid","k").put("n",plain(bytes(key.getModulus()))).put("e",plain(bytes(key.getPublicExponent())))));
    }

    // Needs Android's own JSON, so it runs on the emulator.
    static void tokens() throws Exception {
        KeyPairGenerator make = KeyPairGenerator.getInstance("RSA");
        make.initialize(2048);
        KeyPair pair = make.generateKeyPair(), other = make.generateKeyPair();
        JSONObject keys = keys(pair);
        String head = "{\"alg\":\"RS256\",\"kid\":\"k\"}", good = token(pair,head,says());
        yes(SignIn.right(good,keys,"client-1","n-1",1000));
        yes(SignIn.right(token(pair,head,says().put("aud",new JSONArray().put("x").put("client-1"))),keys,"client-1","n-1",1000));
        // Somebody else's signature, another program, another question, too old, changed on the way, not signed at all.
        yes(!SignIn.right(token(other,head,says()),keys,"client-1","n-1",1000));
        yes(!SignIn.right(good,keys,"client-2","n-1",1000));
        yes(!SignIn.right(good,keys,"client-1","n-2",1000));
        yes(!SignIn.right(good,keys,"client-1","n-1",2060));
        yes(!SignIn.right(token(pair,head,says().put("iss","https://auth.example")),keys,"client-1","n-1",1000));
        yes(!SignIn.right(token(pair,head,says().put("sub","")),keys,"client-1","n-1",1000));
        String[] parts = good.split("\\.");
        yes(!SignIn.right(parts[0]+"."+plain(says().put("sub","other").toString())+"."+parts[2],keys,"client-1","n-1",1000));
        yes(!SignIn.right(plain("{\"alg\":\"none\",\"kid\":\"k\"}")+"."+parts[1]+".",keys,"client-1","n-1",1000));
        for (String odd : new String[]{"","..","a.b.c",parts[0]+"."+parts[1]}) yes(!SignIn.right(odd,keys,"client-1","n-1",1000));
        make.initialize(1024);
        KeyPair weak = make.generateKeyPair();
        yes(!SignIn.right(token(weak,head,says()),keys(weak),"client-1","n-1",1000));
    }

    private static String call(int port, String line) throws IOException {
        try (Socket s = new Socket(InetAddress.getByName("127.0.0.1"),port)) {
            s.setSoTimeout(3000);
            s.getOutputStream().write((line+"\r\n\r\n").getBytes(StandardCharsets.US_ASCII));
            StringBuilder all = new StringBuilder();
            try { for (int c; (c = s.getInputStream().read()) != -1 && c != '\n';) all.append((char)c); } catch (SocketException reset) { }
            return all.toString();
        }
    }
    private static String waits(String... calls) throws Exception {
        try (SignIn.Door door = new SignIn.Door(0,"/back")) {
            FutureTask<String> answer = new FutureTask<>(() -> {
                try { return door.wait("s-1",4000).get("code"); } catch (SignIn.Problem no) { return "no: "+no.getMessage(); }
            });
            new Thread(answer).start();
            for (String c : calls) call(door.port,c);
            return answer.get();
        }
    }
    private static void doors() throws Exception {
        assert waits("GET /back?code=c%2D1&state=s-1 HTTP/1.1").equals("c-1");
        // What is not the answer to this question neither ends the waiting nor counts.
        assert waits("GET / HTTP/1.1","POST /back?code=x&state=s-1 HTTP/1.1","GET /back?code=x&state=other HTTP/1.1","GET /back?code=x HTTP/1.1",
            "GET /back?error=denied&state=other HTTP/1.1","nonsense","GET /back?state=%zz HTTP/1.1","GET /back?code=c-2&state=s-1 HTTP/1.1").equals("c-2");
        assert waits("GET /back?error=access_denied&state=s-1 HTTP/1.1").startsWith("no: You did not allow it");
        try (SignIn.Door first = new SignIn.Door(0,"/back"); SignIn.Door second = new SignIn.Door(first.port,"/back")) { assert first.port != second.port; }
    }

    public static void main(String[] args) throws Exception {
        assert SignIn.query("a","b c","d","x&y=z").equals("a=b%20c&d=x%26y%3Dz");
        doors();
        System.out.println("sign-in passed");
    }
}
