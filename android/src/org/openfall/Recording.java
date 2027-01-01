package org.openfall;

import android.content.ClipData;
import android.content.Intent;
import android.net.Uri;
import android.os.SystemClock;
import android.widget.Toast;
import java.util.concurrent.CompletableFuture;

final class Recording {
    private static long nextId;
    static volatile boolean consentOpen;
    final long id = ++nextId;
    final Session session;
    final RecordingRequest request;
    final RecordingState state;
    final boolean spoken;
    final CompletableFuture<Boolean> ready = new CompletableFuture<>();
    Session.Job task;
    RecordingConsent consent;
    boolean promptOpened;
    CaptureRecording service;
    private final Runnable tick = this::tick;

    Recording(Session session, RecordingRequest request, boolean spoken, Session.Job task) {
        this.session = session;
        this.request = request;
        this.spoken = spoken;
        this.task = task;
        state = new RecordingState(request.seconds());
    }

    boolean waiting() { return state.phase == RecordingState.Phase.CONSENT; }
    boolean running() { return state.phase == RecordingState.Phase.RUNNING; }

    void launch() {
        consentOpen = true;
        session.draw();
        // A gesture already handed to Android must finish before the permission window appears.
        session.ui.postDelayed(() -> {
            if (!waiting()) return;
            try {
                session.app.startActivity(new Intent(session.app,RecordingConsent.class).putExtra("id",id)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            } catch (RuntimeException denied) { complete(null,"Could not open recording permission."); }
        }, Hands.recordingGestureDelay());
    }

    void approve(RecordingConsent activity, Intent data) {
        if (!state.approve()) return;
        try {
            activity.startForegroundService(new Intent(activity,CaptureRecording.class).putExtra("id",id).putExtra("consent",data));
        } catch (RuntimeException denied) { complete(null,"Could not start recording."); }
    }

    void promoted() {
        if (consent != null) consent.finish();
        session.draw();
    }

    void began() {
        if (!state.run(SystemClock.elapsedRealtime())) return;
        afterConsent();
        tick();
    }

    private void afterConsent() {
        if (!running()) return;
        if (consentOpen) session.ui.postDelayed(this::afterConsent,50);
        else {
            ready.complete(true);
            if (!request.task().isEmpty()) session.startRecordedTask(this);
        }
    }

    void taskEnded() {
        state.taskEnded(SystemClock.elapsedRealtime());
        if (running()) {
            session.ui.removeCallbacks(tick);
            tick();
        }
    }

    void privateScreen() {
        if (running()) message("Recording is holding the last picture on private screens.");
    }

    private String timeLimitMessage = "";

    private void tick() {
        if (!running()) return;
        long now = SystemClock.elapsedRealtime();
        boolean locked = session.locked();
        if (state.expired(now,0,locked)) {
            if (!locked && state.timeLimitReached(now)) timeLimitMessage = "Stopped after 10 minutes. ";
            stop();
            return;
        }
        session.draw();
        session.ui.postDelayed(tick,Math.max(0,Math.min(250,state.remaining(SystemClock.elapsedRealtime()))));
    }

    long seconds() { return Math.max(0,(SystemClock.elapsedRealtime()-state.started)/1000); }

    void stop() {
        boolean starting = state.phase == RecordingState.Phase.STARTING;
        if (!state.stop()) return;
        session.ui.removeCallbacks(tick);
        if (consent != null) consent.cancel();
        if (service != null) service.finishCapture();
        else if (!starting) complete(null,"");
        session.draw();
    }

    void finishing() {
        if (running() && state.stop()) {
            session.ui.removeCallbacks(tick);
            session.draw();
        }
    }

    void complete(Uri file, String message) {
        if (session.recording != this) return;
        state.finish();
        ready.complete(false);
        session.ui.removeCallbacks(tick);
        session.recording = null;
        Hands.watchRecording(false);
        if (consent == null) consentClosed();
        if (file != null) session.recordingSaved(file,(message.isEmpty() ? timeLimitMessage : message) + "Screen recording saved.");
        else if (!message.isEmpty()) message(message);
        session.draw();
    }

    void consentClosed() {
        consentOpen = false;
        Hands.lookAgain();
        if (session.job != null && session.job.bridge != null) session.job.bridge.changed();
    }

    private void message(String text) {
        if (!session.locked()) Toast.makeText(session.app,text,Toast.LENGTH_SHORT).show();
    }

    static void file(Session s, Uri file, boolean share) {
        if (file == null || s.locked() || consentOpen) return;
        Intent intent = new Intent(share ? Intent.ACTION_SEND : Intent.ACTION_VIEW)
            .setType("video/mp4").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        intent.setClipData(ClipData.newRawUri("Screen recording",file));
        if (share) intent.putExtra(Intent.EXTRA_STREAM,file);
        else intent.setDataAndType(file,"video/mp4");
        try {
            s.app.startActivity((share ? Intent.createChooser(intent,"Share screen recording") : intent)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        } catch (RuntimeException unavailable) {
            Toast.makeText(s.app,"Could not open the recording.",Toast.LENGTH_SHORT).show();
        }
    }
}
