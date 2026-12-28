package org.openfall;

import java.io.*;
import java.nio.*;
import java.util.*;

// The same two on-device classifiers and feature layout as native/macos/Meant.swift.
final class Meaning {
    private static final int SIZE = 1 << 18, PART = SIZE + 8;
    private final ByteBuffer model;

    Meaning(InputStream stream) throws IOException {
        byte[] bytes = new byte[2 * PART];
        new DataInputStream(stream).readFully(bytes);
        if (stream.read() != -1) throw new IOException("Unexpected speech model size");
        model = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN);
    }

    double score(String text, boolean after) {
        int[] plain = new int[text.length() * 3 + 2];
        int n = 1;
        plain[0] = ' ';
        for (int c : text.toLowerCase(Locale.ROOT).codePoints().toArray()) {
            int kind = Character.getType(c);
            if (kind == Character.DECIMAL_DIGIT_NUMBER) plain[n++] = '0';
            else if (Character.isLetter(c) || kind >= Character.NON_SPACING_MARK && kind <= Character.COMBINING_SPACING_MARK
                    || kind == Character.LETTER_NUMBER || kind == Character.OTHER_NUMBER) plain[n++] = c;
            else if (c == '\'' || c == '’') plain[n++] = '\'';
            else if (plain[n-1] != ' ') plain[n++] = ' ';
        }
        if (plain[n-1] != ' ') plain[n++] = ' ';
        if (n <= 2) return 0;
        Set<Integer> pieces = new HashSet<>();
        int[] gaps = new int[n];
        int count = 0;
        for (int i = 0; i < n; i++) {
            if (plain[i] == ' ') gaps[count++] = i;
            for (int len = 2; len <= 4 && i + len <= n; len++) add(pieces,len,plain,i,i+len);
        }
        for (int k = 0; k + 1 < count; k++) {
            add(pieces,10,plain,gaps[k],gaps[k+1]+1);
            if (k + 2 < count) add(pieces,11,plain,gaps[k],gaps[k+2]+1);
        }
        add(pieces,12,plain,0,gaps[1]+1);
        add(pieces,13,plain,gaps[count-2],n);
        if (count > 2) add(pieces,14,plain,0,gaps[2]+1);
        int at = after ? PART : 0;
        int sum = 0;
        for (int piece : pieces) sum += model.get(at+8+piece);
        return 1 / (1 + Math.exp(-(model.getFloat(at+4) + model.getFloat(at)*sum/(float)Math.sqrt(pieces.size()))));
    }

    private static void add(Set<Integer> pieces,int kind,int[] plain,int first,int end) {
        int hash = (int)2166136261L ^ kind;
        for (int i = first; i < end; i++) {
            hash = (hash ^ plain[i]) * 16777619;
            hash ^= hash >>> 15;
        }
        pieces.add(hash & (SIZE-1));
    }
}
