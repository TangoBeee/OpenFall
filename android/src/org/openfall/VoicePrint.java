package org.openfall;

import android.content.Context;
import android.util.AtomicFile;
import java.io.*;

final class VoicePrint {
    static final String RETRY = "The samples sounded too different. Start again with sentence 1.";
    static final String UNSURE = "Voice match uncertain.";
    static final String OTHER = "Voice ignored.";
    static final String UNAVAILABLE = "Only my voice is unavailable on this device.";
    private static final int BANDS = 8;
    private static final int COUNT = 3 * BANDS;
    private final AtomicFile file;

    VoicePrint(Context context) {
        file = new AtomicFile(new File(context.getFilesDir(),"voice-print-v1"));
    }

    static boolean available() { return Library.loaded; }

    private static final class Library {
        static final boolean loaded = load();
        private static boolean load() {
            try { System.loadLibrary("openfall_voice"); return true; }
            catch (LinkageError unavailable) { return false; }
        }
    }

    float[] load() {
        try (DataInputStream input = new DataInputStream(file.openRead())) {
            float[] profile = new float[COUNT];
            for (int i = 0; i < COUNT; i += BANDS) {
                float total = 0;
                for (int j = i; j < i + BANDS; j++) {
                    float n = input.readFloat();
                    if (!(n >= 0 && n <= 1)) return null;
                    profile[j] = n;
                    total += n;
                }
                if (Math.abs(total-1) >= 0.01) return null;
            }
            return input.read() < 0 ? profile : null;
        } catch (IOException damaged) { return null; }
    }

    boolean save(float[] profile) {
        FileOutputStream stream = null;
        try {
            stream = file.startWrite();
            DataOutputStream output = new DataOutputStream(stream);
            for (float band : profile) output.writeFloat(band);
            file.finishWrite(stream);
            return load() != null;
        } catch (IOException failed) {
            file.failWrite(stream);
            return false;
        }
    }

    boolean remove() {
        file.delete();
        return !file.getBaseFile().exists();
    }

    static final class Capture {
        private final short[] pcm = new short[128000];
        private int size;
        synchronized void add(byte[] data) {
            for (int i = 1; i < data.length && size < pcm.length; i += 2)
                pcm[size++] = (short)((data[i]<<8) | (data[i-1]&255));
        }
        synchronized int read(float[] bands) { return features(pcm,size,bands); }
    }

    private static native int features(short[] pcm, int count, float[] bands);
    static native boolean consistent(float[] profile, int count);
    static native int compare(float[] profile, float[] bands, int frames);
}
