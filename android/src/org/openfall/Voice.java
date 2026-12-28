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
    String state = "";

    Voice(Session owner, Context context) { this.owner = owner; this.context = context; }

    void quiet() {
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
        state = "";
    }

    void listen() {
        quiet();
        if (!owner.canListen()) return;
        int id = owner.turn.listen();
        try {
            boolean local = Build.VERSION.SDK_INT >= 31 && SpeechRecognizer.isOnDeviceRecognitionAvailable(context);
            if (!local && !SpeechRecognizer.isRecognitionAvailable(context)) { unavailable(); return; }
            state = local ? "Listening on device" : "Android speech · may use network";
            mic = local ? SpeechRecognizer.createOnDeviceSpeechRecognizer(context)
                        : SpeechRecognizer.createSpeechRecognizer(context);
            mic.setRecognitionListener(new RecognitionListener() {
                public void onReadyForSpeech(Bundle b) {}
                public void onBeginningOfSpeech() {}
                public void onRmsChanged(float v) {}
                public void onBufferReceived(byte[] b) {}
                public void onEndOfSpeech() {}
                public void onEvent(int type, Bundle b) {}
                private String first(Bundle b) {
                    List<String> list = b == null ? null : b.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION);
                    return list == null || list.isEmpty() || list.get(0) == null ? "" : list.get(0);
                }
                public void onPartialResults(Bundle b) {
                    if (owner.turn.accept(id) && Turn.stop(first(b))) owner.stop();
                }
                public void onResults(Bundle b) {
                    if (!owner.turn.accept(id)) return;
                    String words = first(b);
                    quiet();
                    owner.heard(words);
                }
                public void onError(int error) {
                    if (!owner.turn.accept(id)) return;
                    quiet();
                    if (owner.running() && (error == SpeechRecognizer.ERROR_NO_MATCH ||
                            error == SpeechRecognizer.ERROR_SPEECH_TIMEOUT)) ui.postDelayed(Voice.this::listen, 400);
                    else unavailable();
                }
            });
            mic.startListening(new Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
                .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
                .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS,true));
            owner.draw();
        } catch (RuntimeException failed) { unavailable(); }
    }

    private void unavailable() {
        quiet();
        state = "Mic unavailable · type instead";
        owner.draw();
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
