package org.openfall;

import android.content.Context;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.AtomicFile;
import java.io.*;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.security.KeyStore;
import java.util.Arrays;
import javax.crypto.*;
import javax.net.ssl.HttpsURLConnection;

final class Vault {
    private static final String NAME = "openfall.provider";
    private final AtomicFile file;
    Vault(Context c) { file = new AtomicFile(new File(c.getNoBackupFilesDir(),"provider")); }
    boolean enabled() { return file.getBaseFile().exists(); }

    private SecretKey key(boolean create) throws Exception {
        KeyStore store = KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        if (!create || store.containsAlias(NAME)) return (SecretKey)store.getKey(NAME,null);
        KeyGenerator generator = KeyGenerator.getInstance("AES","AndroidKeyStore");
        generator.init(new KeyGenParameterSpec.Builder(NAME,KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setUnlockedDeviceRequired(true).build());
        return generator.generateKey();
    }

    void save(String value) throws Exception {
        if (value.isEmpty()) {
            file.delete();
            if (enabled()) throw new IOException();
            return;
        }
        if (!value.matches("[!-~]{1,1024}")) throw new IllegalArgumentException();
        byte[] sealed = Envelope.seal(key(true),value.getBytes(StandardCharsets.UTF_8));
        FileOutputStream out = file.startWrite();
        try {
            out.write(sealed);
            file.finishWrite(out);
        } catch (Exception failed) { file.failWrite(out); throw failed; }
    }

    void stream(byte[] body, OutputStream out, Bridge.Completion call) throws Exception {
        byte[] sealed;
        try (FileInputStream in = file.openRead()) {
            sealed = Envelope.read(in,in.getChannel().size());
        }
        byte[] secret = Envelope.open(key(false),sealed);
        HttpsURLConnection c = (HttpsURLConnection)new URL("https://api.openai.com/v1/chat/completions").openConnection();
        call.connection = c;
        try {
            c.setInstanceFollowRedirects(false);
            c.setUseCaches(false);
            c.setConnectTimeout(10000);
            c.setReadTimeout(60000);
            c.setRequestMethod("POST");
            c.setDoOutput(true);
            c.setFixedLengthStreamingMode(body.length);
            c.setRequestProperty("Content-Type","application/json");
            c.setRequestProperty("Authorization","Bearer " + new String(secret,StandardCharsets.UTF_8));
            if (call.closed()) return;
            try (OutputStream request = c.getOutputStream()) { request.write(body); }
            if (c.getResponseCode() != 200) return;
            try (InputStream in = c.getInputStream()) {
                byte[] buffer = new byte[8192];
                int count;
                while (!call.closed() && (count = in.read(buffer)) != -1) out.write(buffer,0,count);
            }
        } finally {
            Arrays.fill(secret,(byte)0);
            c.disconnect();
            call.connection = null;
        }
    }
}
