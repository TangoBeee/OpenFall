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

    void save(String value) throws Exception {
        if (value.isEmpty()) {
            file.delete();
            if (enabled()) throw new IOException();
            return;
        }
        value = value.trim();
        if (!value.matches("[!-~]{1,1024}")) throw new IllegalArgumentException();
        byte[] sealed = Envelope.seal(key(NAME+".v2",true),value.getBytes(StandardCharsets.UTF_8));
        FileOutputStream out = file.startWrite();
        try {
            out.write(sealed);
            file.finishWrite(out);
        } catch (Exception failed) { file.failWrite(out); throw failed; }
    }

    private byte[] read() throws Exception {
        byte[] sealed;
        try (FileInputStream in = file.openRead()) {
            sealed = Envelope.read(in,in.getChannel().size());
        }
        SecretKey current = key(NAME+".v2",false);
        if (current != null) {
            try { return Envelope.open(current,sealed); }
            catch (java.security.GeneralSecurityException old) { }
        }
        return Envelope.open(key(NAME,false),sealed);
    }

    void stream(byte[] body, OutputStream out, Bridge.Completion call) throws Exception {
        byte[] secret;
        try { secret = read(); }
        catch (Exception unavailable) {
            Thread.sleep(350);
            try { secret = read(); }
            catch (Exception failed) { Provider.status(out,0,"vault",0); return; }
        }
        try {
            HttpURLConnection c = Endpoint.open();
            call.connection = c;
            if (call.closed()) { c.disconnect(); return; }
            Provider.stream(c,body,secret,out);
        } finally {
            Arrays.fill(secret,(byte)0);
            call.connection = null;
        }
    }
}
