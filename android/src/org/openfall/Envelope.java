package org.openfall;

import java.io.*;
import java.nio.ByteBuffer;
import javax.crypto.Cipher;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

final class Envelope {
    static final int MOST = 20000;
    static byte[] read(InputStream in, long size) throws IOException {
        // Twelve bytes of IV, the key or the sign-in, and a sixteen-byte tag.
        if (size < 28 || size > MOST + 28) throw new IOException();
        byte[] sealed = new byte[(int)size];
        new DataInputStream(in).readFully(sealed);
        return sealed;
    }

    static byte[] seal(SecretKey key, byte[] bytes) throws Exception {
        Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
        cipher.init(Cipher.ENCRYPT_MODE,key);
        byte[] iv = cipher.getIV();
        if (iv.length != 12) throw new IllegalStateException();
        byte[] data = cipher.doFinal(bytes);
        return ByteBuffer.allocate(iv.length + data.length).put(iv).put(data).array();
    }

    static byte[] open(SecretKey key, byte[] data) throws Exception {
        Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
        cipher.init(Cipher.DECRYPT_MODE,key,new GCMParameterSpec(128,data,0,12));
        return cipher.doFinal(data,12,data.length-12);
    }
}
