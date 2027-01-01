package org.openfall;

import android.media.*;
import android.os.ParcelFileDescriptor;
import java.io.*;
import java.util.ArrayDeque;

// Keep a short lead-in in RAM so the first consonant reaches the recognizer.
final class Audio implements Runnable {
    private final Voice voice;
    volatile boolean closed, capturing;
    volatile long resume;
    // Pieces of 20 ms without a sound that end the sentence. The words heard so far decide.
    volatile int patience = Turn.PAUSE;
    private volatile OutputStream pipe;
    private volatile boolean pending;
    private volatile VoicePrint.Capture samples;
    VoicePrint.Capture samples() { return samples; }

    // Speech goes here instead of to the recognizer, at 24 kHz. Silence does not.
    final OutputStream sink;

    Audio(Voice voice, OutputStream sink) { this.voice = voice; this.sink = sink; }

    void reset(long delay) {
        resume = android.os.SystemClock.elapsedRealtime()+delay;
        OutputStream old = pipe;
        pipe = null;
        samples = null;
        pending = false;
        patience = Turn.PAUSE;
        if (old != null && old != sink) try { old.close(); } catch (IOException ignored) {}
    }

    ParcelFileDescriptor source(boolean checkVoice) throws IOException {
        samples = checkVoice ? new VoicePrint.Capture() : null;
        ParcelFileDescriptor[] pair = ParcelFileDescriptor.createPipe();
        pipe = new ParcelFileDescriptor.AutoCloseOutputStream(pair[1]);
        return pair[0];
    }

    public void run() {
        AudioRecord record = null;
        try {
            InputStream told = Endpoint.microphone();
            int rate = sink == null ? 16000 : 24000;
            record = new AudioRecord(MediaRecorder.AudioSource.VOICE_RECOGNITION,rate,
                AudioFormat.CHANNEL_IN_MONO,AudioFormat.ENCODING_PCM_16BIT,
                Math.max(8192,AudioRecord.getMinBufferSize(rate,AudioFormat.CHANNEL_IN_MONO,AudioFormat.ENCODING_PCM_16BIT)));
            record.startRecording();
            ArrayDeque<byte[]> recent = new ArrayDeque<>();
            int loud = 0, quiet = 0, frames = 0;
            double floor = 80;
            while (!closed) {
                byte[] data = new byte[rate/25];
                int n = told == null ? record.read(data,0,data.length) : told.readNBytes(data,0,data.length);
                if (told != null) android.os.SystemClock.sleep(20);
                if (n <= 0) break;
                if (closed) return;
                if (frames++ % 10 == 0) {
                    AudioRecordingConfiguration config = record.getActiveRecordingConfiguration();
                    boolean enabled = config == null || !config.isClientSilenced();
                    if (enabled != capturing) {
                        capturing = enabled;
                        voice.capture(this);
                    }
                }
                if (!capturing || android.os.SystemClock.elapsedRealtime() < resume) {
                    recent.clear();
                    loud = quiet = 0;
                    continue;
                }
                double sum = 0;
                for (int i=1;i<n;i+=2) {
                    int sample = (data[i]<<8) | (data[i-1]&255);
                    sum += sample*sample;
                }
                double rms = Math.sqrt(sum*2/n);
                if (frames%4 == 0) voice.level(this,(float)Math.min(1,rms/2500));
                boolean speech = rms > Math.max(180,3*floor);
                if (!speech) floor += (rms-floor)*0.04;
                loud = speech ? loud+1 : 0;
                quiet = speech ? 0 : quiet+1;
                recent.add(data);
                if (recent.size() > (pending ? 60 : 16)) recent.remove();
                if (loud >= 3 && !pending) {
                    pending = true;
                    if (sink == null) voice.begin(this);
                    else pipe = sink;
                }
                OutputStream out = pipe;
                if (out != null) {
                    try {
                        VoicePrint.Capture capture = samples;
                        while (!recent.isEmpty() && out == pipe) {
                            byte[] next = recent.remove();
                            if (capture != null) capture.add(next);
                            out.write(next);
                        }
                        if (quiet > (sink == null ? patience : Turn.PAUSE) && out == pipe) {
                            pipe = null;
                            if (sink == null) { out.close(); voice.ended(this); }
                            else pending = false;
                        }
                    } catch (IOException ended) { if (pipe == out) pipe = null; }
                }
            }
        } catch (RuntimeException | IOException unavailable) {
            // Another recorder can own the microphone during a call.
        } finally {
            if (record != null) record.release();
            if (!closed) voice.lost(this);
        }
    }
}
