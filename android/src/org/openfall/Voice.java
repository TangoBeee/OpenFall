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
    // Not emptied with each sentence.
    private final Handler later = new Handler(Looper.getMainLooper());
    private SpeechRecognizer mic;
    private TextToSpeech speaker;
    private Audio audio;
    private ParcelFileDescriptor source;
    private int failures, mute;
    // What was heard of this sentence so far. Some phones never say that a sentence is over, or say it
    // without the words.
    private String partial = "";
    private Runnable settle;
    private boolean fallback;
    private final VoicePrint voicePrint;
    private float[] profile, enrollment;
    private int sentences;

    boolean printOn() { return profile != null; }
    boolean enrolling() { return enrollment != null; }
    boolean canCheckVoice() { return Build.VERSION.SDK_INT >= 33 && !fallback && available(context) && VoicePrint.available(); }
    String prompt() { return "Say short sentence " + (sentences + 1) + " of 3."; }

    void startVoicePrint() {
        if (!canCheckVoice() || !owner.mic() || owner.locked() || owner.running()) return;
        quiet();
        enrollment = new float[24];
        sentences = 0;
        notice(prompt());
        owner.start(false);
        listen();
    }
    void abandonEnrollment() { enrollment = null; }
    void cancelVoicePrint() { owner.pause(); }
    void removeVoicePrint() {
        if (!voicePrint.remove()) { notice("Could not remove your voice print."); return; }
        profile = null;
        quiet();
        listen();
        notice("Only my voice is off.");
    }
    private void notice(String text) {
        android.widget.Toast.makeText(context,text,android.widget.Toast.LENGTH_SHORT).show();
    }
    private void captured(String words) {
        float[] bands = new float[8];
        VoicePrint.Capture capture = audio == null ? null : audio.samples();
        int frames = capture == null ? 0 : capture.read(bands);
        reset(100);
        if (enrollment != null) {
            if (frames < 7) { notice("Could not hear enough of that sentence. Try again."); return; }
            System.arraycopy(bands,0,enrollment,sentences++ * bands.length,bands.length);
            if (!VoicePrint.consistent(enrollment,sentences)) {
                sentences = 0;
                notice(VoicePrint.RETRY);
                return;
            }
            if (sentences < 3) { notice(prompt()); return; }
            if (voicePrint.save(enrollment)) {
                profile = enrollment;
                notice("Only my voice is on.");
            } else notice("Could not save your voice print.");
            cancelVoicePrint();
            return;
        }
        if (words.isEmpty()) return;
        int match = VoicePrint.compare(profile,bands,frames);
        if (match < 0) { notice(VoicePrint.OTHER); return; }
        if (match == 0) notice(VoicePrint.UNSURE);
        if (!owner.dictateHeard(words)) owner.heard(words);
    }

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
    // Nothing more comes from the microphone for this sentence.
    void ended(Audio from) {
        ui.post(() -> { if (audio == from && settle != null) ui.postDelayed(settle,1200); });
    }
    private void sentence(String words) {
        failures = mute = 0;
        if (profile != null || enrollment != null) captured(words);
        else {
            reset(100);
            if (!owner.dictateHeard(words)) owner.heard(words);
        }
        listen();
        owner.draw();
    }
    void begin(Audio from) {
        ui.post(() -> { if (audio == from && from.capturing && owner.canListen()) recognize(); });
    }

    Voice(Session owner, Context context) {
        this.owner = owner;
        this.context = context;
        voicePrint = new VoicePrint(context);
        profile = voicePrint.load();
    }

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
        partial = "";
        settle = null;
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
        if (!owner.canListen()) return;
        boolean live = owner.liveVoice();
        if (audio != null && (audio.sink != null) != live) quiet();
        if (!owner.canListen() || mic != null || speaker != null || audio != null) return;
        if ((profile != null || enrollment != null) && !canCheckVoice()) {
            enrollment = null;
            owner.listening = false;
            owner.reply = VoicePrint.UNAVAILABLE;
            notice(owner.reply);
            owner.draw();
            return;
        }
        if (live) {
            audio = new Audio(this,owner.openLive());
            new Thread(audio).start();
            return;
        }
        if (!available(context)) {
            noSpeech();
            return;
        }
        if (Build.VERSION.SDK_INT >= 33 && !fallback) {
            audio = new Audio(this,null);
            new Thread(audio).start();
        } else recognize();
    }

    private void recognize() {
        if (!owner.canListen() || mic != null) return;
        int id = owner.turn.listen();
        partial = "";
        settle = () -> {
            if (!owner.turn.accept(id)) return;
            if (!partial.isEmpty()) { sentence(partial); return; }
            // It does not take the sound from us: then it has to listen by itself.
            if (++mute >= 2) fallback = true;
            unavailable();
        };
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
                    if (!said.isEmpty()) partial = said;
                    if (audio != null && enrollment == null && !owner.dictating) audio.patience = Turn.pause(said,owner.turn.pending != 0);
                    if (profile != null || enrollment != null) return;
                    if (owner.dictating) {
                        if (!said.isEmpty()) { owner.words = said; owner.draw(); }
                        return;
                    }
                    if (Turn.stop(said) && owner.running()) owner.stop();
                    else if (owner.first() && !said.isEmpty()) { owner.words = said; owner.draw(); }
                }
                public void onResults(Bundle b) {
                    if (!owner.turn.accept(id)) return;
                    String words = first(b);
                    sentence(words.isEmpty() ? partial : words);
                }
                public void onError(int error) {
                    if (!owner.turn.accept(id)) return;
                    if (!partial.isEmpty()) { sentence(partial); return; }
                    if (error == SpeechRecognizer.ERROR_NO_MATCH || error == SpeechRecognizer.ERROR_SPEECH_TIMEOUT) {
                        failures = 0;
                        if (enrollment != null) captured("");
                        else reset(120);
                        if (audio == null) ui.postDelayed(Voice.this::listen,120);
                        owner.draw();
                    } else if (error == SpeechRecognizer.ERROR_LANGUAGE_NOT_SUPPORTED && !american
                            && java.util.Locale.getDefault().getLanguage().equals("en")) {
                        american = true;
                        unavailable();
                    } else if (error == SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE && Build.VERSION.SDK_INT >= 33 && !fetched) fetch();
                    else if (error == SpeechRecognizer.ERROR_LANGUAGE_NOT_SUPPORTED || error == SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE) noSpeech();
                    else {
                        // Not every phone's recognizer takes the sound from us: then it listens by itself.
                        if (error == SpeechRecognizer.ERROR_CLIENT || error == SpeechRecognizer.ERROR_AUDIO || failures >= 1) fallback = true;
                        unavailable();
                        // It must not look as if it listened when nothing comes of it.
                        if (failures >= 4 && !owner.running() && owner.reply.isEmpty()) {
                            owner.reply = "Your phone’s speech recognition doesn’t answer (" + error + "). Tap the island to type.";
                            owner.draw();
                        }
                    }
                }
            });
            Intent intent = wanted();
            if (audio != null && Build.VERSION.SDK_INT >= 33) {
                source = audio.source(profile != null || enrollment != null);
                intent.putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE,source)
                    .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_SAMPLING_RATE,16000)
                    .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_CHANNEL_COUNT,1)
                    .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_ENCODING,android.media.AudioFormat.ENCODING_PCM_16BIT);
            }
            mic.startListening(intent);
            ui.postDelayed(() -> { if (owner.turn.accept(id)) settle.run(); },30000);
            owner.draw();
        } catch (Exception failed) { unavailable(); }
    }

    private boolean american, fetched;
    private Intent wanted() {
        Intent intent = new Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS,true)
            .putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE,true);
        return american ? intent.putExtra(RecognizerIntent.EXTRA_LANGUAGE,"en-US") : intent;
    }

    // Android has the recognizer but not yet the words of this language: it gets them once, by itself.
    @android.annotation.TargetApi(33)
    private void fetch() {
        fetched = true;
        quiet();
        owner.reply = "Android is getting its speech files. Speak again in a minute, or tap the island to type.";
        owner.draw();
        // The service that has just said no is still closing.
        later.postDelayed(this::load,600);
    }
    @android.annotation.TargetApi(33)
    private void load() {
        SpeechRecognizer loader = SpeechRecognizer.createOnDeviceSpeechRecognizer(context);
        Runnable again = () -> {
            try { loader.destroy(); } catch (RuntimeException disconnected) {}
            if (owner.reply.startsWith("Android is getting")) { owner.reply = ""; owner.draw(); }
            listen();
        };
        if (Build.VERSION.SDK_INT >= 34) loader.triggerModelDownload(wanted(),context.getMainExecutor(),new ModelDownloadListener() {
            public void onProgress(int percent) {}
            public void onSuccess() { again.run(); }
            public void onScheduled() {
                // It comes when Android finds time for it. Until then we look now and then.
                fetched = false;
                later.postDelayed(again,20000);
            }
            public void onError(int error) {
                try { loader.destroy(); } catch (RuntimeException disconnected) {}
                noSpeech();
            }
        });
        else {
            loader.triggerModelDownload(wanted());
            later.postDelayed(again,30000);
        }
    }

    private void noSpeech() {
        quiet();
        enrollment = null;
        owner.listening = false;
        owner.reply = "On-device speech is unavailable. Tap the island to type.";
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
