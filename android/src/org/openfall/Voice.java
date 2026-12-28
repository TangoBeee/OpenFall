package org.openfall;

import android.content.Context;
import android.content.Intent;
import android.os.*;
import android.speech.*;
import android.speech.tts.TextToSpeech;
import android.speech.tts.UtteranceProgressListener;
import java.util.List;

final class Voice {
    private final Session owner;
    private final Context context;
    private final Handler ui = new Handler(Looper.getMainLooper());
    private SpeechRecognizer mic;
    private TextToSpeech speaker;
    private Audio audio;
    private ParcelFileDescriptor source;
    private int failures;
    private boolean fallback;

    boolean live() { return audio != null ? audio.capturing : mic != null; }
    void capture(Audio from) {
        ui.post(() -> {
            if (audio != from) return;
            if (!from.capturing) reset(0);
            owner.draw();
        });
    }
    void level(Audio from, float value) {
        ui.post(() -> { if (from == audio) Hands.level(value); });
    }
    void lost(Audio from) {
        ui.post(() -> { if (audio == from) unavailable(); });
    }
    void begin(Audio from) {
        ui.post(() -> { if (audio == from && from.capturing && owner.canListen()) recognize(); });
    }

    Voice(Session owner, Context context) { this.owner = owner; this.context = context; }

    void quiet() {
        if (audio != null) {
            audio.closed = true;
            audio.reset(0);
            audio = null;
        }
        reset(0);
    }

    void afterTask() { if (speaker != null) quiet(); }

    static boolean available(Context context) {
        return Build.VERSION.SDK_INT >= 31 && SpeechRecognizer.isOnDeviceRecognitionAvailable(context);
    }

    private void reset(long delay) {
        owner.words = "";
        if (source != null) try { source.close(); } catch (java.io.IOException ignored) {}
        source = null;
        if (audio != null) audio.reset(delay);
        owner.turn.typing();
        ui.removeCallbacksAndMessages(null);
        if (mic != null) {
            SpeechRecognizer old = mic;
            mic = null;
            try { old.cancel(); } catch (RuntimeException disconnected) {}
            try { old.destroy(); } catch (RuntimeException disconnected) {}
        }
        if (speaker != null) {
            try { speaker.stop(); } catch (RuntimeException disconnected) {}
            try { speaker.shutdown(); } catch (RuntimeException disconnected) {}
            speaker = null;
        }
        Hands.level(0);
    }

    void listen() {
        if (!owner.canListen() || mic != null || speaker != null || audio != null) return;
        if (!available(context)) {
            noSpeech();
            return;
        }
        if (Build.VERSION.SDK_INT >= 33 && !fallback) {
            audio = new Audio(this);
            new Thread(audio).start();
        } else recognize();
    }

    private void recognize() {
        if (!owner.canListen() || mic != null) return;
        int id = owner.turn.listen();
        try {
            mic = SpeechRecognizer.createOnDeviceSpeechRecognizer(context);
            mic.setRecognitionListener(new RecognitionListener() {
                public void onReadyForSpeech(Bundle b) {}
                public void onBeginningOfSpeech() {}
                public void onRmsChanged(float v) { if (audio == null && owner.turn.accept(id)) Hands.level(Math.max(0,Math.min(1,v/10))); }
                public void onBufferReceived(byte[] b) {}
                public void onEndOfSpeech() {}
                public void onEvent(int type, Bundle b) {}
                private String first(Bundle b) {
                    List<String> list = b == null ? null : b.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION);
                    return list == null || list.isEmpty() || list.get(0) == null ? "" : list.get(0);
                }
                public void onPartialResults(Bundle b) {
                    if (!owner.turn.accept(id)) return;
                    String said = first(b);
                    if (Turn.stop(said) && owner.running()) owner.stop();
                    else if (owner.first() && !said.isEmpty()) { owner.words = said; owner.draw(); }
                }
                public void onResults(Bundle b) {
                    if (!owner.turn.accept(id)) return;
                    String words = first(b);
                    failures = 0;
                    reset(100);
                    owner.heard(words);
                    listen();
                    owner.draw();
                }
                public void onError(int error) {
                    if (!owner.turn.accept(id)) return;
                    if (error == SpeechRecognizer.ERROR_NO_MATCH || error == SpeechRecognizer.ERROR_SPEECH_TIMEOUT) {
                        failures = 0;
                        reset(120);
                        if (audio == null) ui.postDelayed(Voice.this::listen,120);
                        owner.draw();
                    } else if (error == SpeechRecognizer.ERROR_LANGUAGE_NOT_SUPPORTED
                            || error == SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE) {
                        noSpeech();
                    } else {
                        if (audio != null && error == SpeechRecognizer.ERROR_CLIENT) fallback = true;
                        unavailable();
                    }
                }
            });
            Intent intent = new Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
                .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
                .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS,true)
                .putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE,true);
            if (audio != null && Build.VERSION.SDK_INT >= 33) {
                source = audio.source();
                intent.putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE,source)
                    .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_SAMPLING_RATE,16000)
                    .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_CHANNEL_COUNT,1)
                    .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_ENCODING,android.media.AudioFormat.ENCODING_PCM_16BIT);
            }
            mic.startListening(intent);
            ui.postDelayed(() -> { if (owner.turn.accept(id)) unavailable(); },30000);
            owner.draw();
        } catch (Exception failed) { unavailable(); }
    }

    private void noSpeech() {
        quiet();
        owner.listening = false;
        owner.reply = "On-device speech is unavailable. Hold the island to type.";
        owner.draw();
    }

    private void unavailable() {
        quiet();
        owner.draw();
        if (owner.canListen()) ui.postDelayed(this::listen,400L << Math.min(failures++,5));
    }

    // Never feed the question back to the recognizer as an answer.
    void ask(String text) {
        quiet();
        int id = owner.turn.listen();
        Runnable done = () -> {
            if (!owner.turn.accept(id)) return;
            quiet();
            listen();
        };
        // The answer is waited for in any case, should the voice never say that it is through.
        ui.postDelayed(done,6000+130L*text.length());
        try { speaker = new TextToSpeech(context, status -> ui.post(() -> {
            if (!owner.turn.accept(id)) return;
            try {
                android.speech.tts.Voice voice = status == TextToSpeech.SUCCESS ? speaker.getVoice() : null;
                if (voice == null || voice.isNetworkConnectionRequired()) { done.run(); return; }
                speaker.setOnUtteranceProgressListener(new UtteranceProgressListener() {
                    public void onStart(String s) {}
                    public void onDone(String s) { ui.post(done); }
                    public void onError(String s) { ui.post(done); }
                });
                if (speaker.speak(text, TextToSpeech.QUEUE_FLUSH, null, "ask") == TextToSpeech.ERROR) done.run();
            } catch (RuntimeException disconnected) { done.run(); }
        })); } catch (RuntimeException unavailable) { done.run(); }
    }
}
