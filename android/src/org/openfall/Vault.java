package org.openfall;

import android.content.Context;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.AtomicFile;
import java.io.*;
import java.net.HttpURLConnection;
import java.nio.charset.StandardCharsets;
import java.security.KeyStore;
import java.util.Arrays;
import javax.crypto.*;


final class Vault {
    private static final String NAME = "openfall.provider";
    private final AtomicFile file;
    Vault(Context c) { file = new AtomicFile(new File(c.getNoBackupFilesDir(),"provider")); }
    boolean enabled() { return file.getBaseFile().exists(); }

    // The file begins with the name of the service. One from before there was a choice has none.
    private byte[] all() throws IOException {
        try (FileInputStream in = file.openRead()) {
            long size = in.getChannel().size();
            if (size < 28 || size > 1100) throw new IOException();
            byte[] all = new byte[(int)size];
            new DataInputStream(in).readFully(all);
            return all;
        }
    }
    private static Ai named(byte[] all) {
        for (Ai ai : Ai.values()) {
            byte[] name = (ai.name()+"\n").getBytes(StandardCharsets.US_ASCII);
            if (all.length > name.length && Arrays.equals(name,Arrays.copyOf(all,name.length))) return ai;
        }
        return null;
    }
    Ai ai() {
        if (!enabled()) return null;
        try {
            Ai named = named(all());
            return named != null ? named : Ai.OPENAI;
        } catch (IOException unreadable) { return Ai.OPENAI; }
    }

    private SecretKey key(String alias, boolean create) throws Exception {
        KeyStore store = KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        if (!create || store.containsAlias(alias)) return (SecretKey)store.getKey(alias,null);
        KeyGenerator generator = KeyGenerator.getInstance("AES","AndroidKeyStore");
        generator.init(new KeyGenParameterSpec.Builder(alias,KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .build());
        return generator.generateKey();
    }

    void save(Ai ai, String value) throws Exception {
        save(ai, value, false);
    }

    void save(Ai ai, String value, boolean allowEmpty) throws Exception {
        if (!allowEmpty && value.isEmpty()) {
            file.delete();
            if (enabled()) throw new IOException();
            return;
        }
        value = value.trim();
        if (!(allowEmpty && ai == Ai.CUSTOM && value.isEmpty()) && !value.matches("[!-~]{1,1024}"))
            throw new IllegalArgumentException();
        byte[] sealed = Envelope.seal(key(NAME+".v2",true),value.getBytes(StandardCharsets.UTF_8));
        FileOutputStream out = file.startWrite();
        try {
            out.write((ai.name()+"\n").getBytes(StandardCharsets.US_ASCII));
            out.write(sealed);
            file.finishWrite(out);
        } catch (Exception failed) { file.failWrite(out); throw failed; }
    }

    private byte[] read(Ai ai) throws Exception {
        byte[] all = all();
        Ai named = named(all);
        if ((named != null ? named : Ai.OPENAI) != ai) throw new IOException();
        int from = named == null ? 0 : named.name().length()+1;
        byte[] sealed = Envelope.read(new ByteArrayInputStream(all,from,all.length-from),all.length-from);
        SecretKey current = key(NAME+".v2",false);
        if (current != null) {
            try { return Envelope.open(current,sealed); }
            catch (java.security.GeneralSecurityException old) { }
        }
        return Envelope.open(key(NAME,false),sealed);
    }

    // Opens the live connection and sends the engine's request with the key in it.
    java.net.Socket live(Ai ai, String head) throws Exception {
        byte[] secret = read(ai);
        try {
            String signed = ai.live(head,new String(secret,StandardCharsets.UTF_8));
            if (signed == null) throw new IOException();
            java.net.Socket far = Endpoint.tunnel(ai.host());
            try {
                far.getOutputStream().write(signed.getBytes(StandardCharsets.US_ASCII));
                far.getOutputStream().flush();
                return far;
            } catch (IOException lost) { far.close(); throw lost; }
        } finally { Arrays.fill(secret,(byte)0); }
    }

    java.util.List<String> models(Ai ai, String customBase) {
        String root = ai == Ai.CUSTOM ? Ai.normalizeCustomBase(customBase) : ai.base;
        if (root.isEmpty()) return java.util.Collections.emptyList();
        byte[] secret;
        try { secret = read(ai); }
        catch (Exception unavailable) { return java.util.Collections.emptyList(); }
        try {
            if (ai == Ai.CUSTOM && secret.length == 0 && !Ai.isLocalBase(customBase))
                return java.util.Collections.emptyList();
            return Provider.models(Endpoint.open(root + ai.modelsPath()), ai, secret);
        } catch (Exception unavailable) {
            return java.util.Collections.emptyList();
        } finally {
            Arrays.fill(secret, (byte) 0);
        }
    }

    void stream(Ai ai, String customBase, String url, String[] headers, byte[] body, OutputStream out, Bridge.Completion call) throws Exception {
        if (!ai.allows(url, customBase)) { Provider.status(out,0,"network",0); return; }
        byte[] secret;
        try { secret = read(ai); }
        catch (Exception unavailable) {
            Thread.sleep(350);
            try { secret = read(ai); }
            catch (Exception failed) { Provider.status(out,0,"vault",0); return; }
        }
        try {
            if (ai == Ai.CUSTOM && secret.length == 0 && !Ai.isLocalBase(customBase)) {
                Provider.status(out, 0, "vault", 0);
                return;
            }
            HttpURLConnection c = Endpoint.open(url);
            call.connection = c;
            if (call.closed()) { c.disconnect(); return; }
            Provider.stream(c,ai,headers,body,secret,out);
        } finally {
            Arrays.fill(secret,(byte)0);
            call.connection = null;
        }
    }
}
