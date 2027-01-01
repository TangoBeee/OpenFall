package org.openfall;

import android.app.*;
import android.content.*;
import android.content.pm.ServiceInfo;
import android.graphics.Point;
import android.hardware.display.DisplayManager;
import android.hardware.display.VirtualDisplay;
import android.media.*;
import android.media.projection.*;
import android.net.Uri;
import android.os.*;
import android.provider.MediaStore;
import android.view.Display;
import android.view.Surface;
import java.io.IOException;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;

public final class CaptureRecording extends Service {
    static final int NOTIFICATION = 29;
    private static final String CHANNEL = "screen-recording";
    private static final long FILE_LIMIT = RecordingState.MAX_BYTES - 4_000_000;
    private Recording recording;
    private HandlerThread thread;
    private Handler worker;
    private boolean foreground;
    private volatile boolean stopping;
    private MediaProjection projection;
    private VirtualDisplay display;
    private MediaRecorder recorder;
    private Surface encoder;
    private RecordingFrames frames;
    private RecordingPrivacy privacy;
    private ParcelFileDescriptor output;
    private Uri pending;
    private boolean started, ended;
    private Display phone;
    private int density, sourceWidth, sourceHeight, rotation;
    private long nextCheck, nextSizeCheck, changes = -1, allowAfter;
    private boolean allowed, warned;
    private String holdReason, stopMessage = "";
    private long holdSince;
    volatile boolean drewPublicFrame;
    private final Runnable frame = this::frame;

    private final MediaProjection.Callback callback = new MediaProjection.Callback() {
        @Override public void onStop() { stopping = true; finishOnWorker(); }
        @Override public void onCapturedContentResize(int width, int height) {
            if (!stopping && display != null) try { resize(width,height); }
            catch (RuntimeException failed) { finishOnWorker(); }
        }
    };

    @Override public int onStartCommand(Intent intent, int flags, int id) {
        if (intent != null && "stop".equals(intent.getAction())) {
            if (recording != null) recording.stop();
            else stopSelf(id);
            return START_NOT_STICKY;
        }
        if (recording != null) return START_NOT_STICKY;
        Recording next = Session.get(this).recording;
        if (intent == null || next == null || next.id != intent.getLongExtra("id",0)) {
            stopSelf(id);
            return START_NOT_STICKY;
        }
        recording = next;
        next.service = this;
        stopping = next.state.phase == RecordingState.Phase.STOPPING;
        boolean mic = !stopping && next.request.mic() && next.session.mic();
        boolean audio = mic;
        try {
            Notification notification = notification();
            try {
                promote(notification,mic);
            } catch (SecurityException denied) {
                if (!mic) throw denied;
                audio = false;
                promote(notification,false);
            }
            foreground = true;
            next.promoted();
            if (stopping) { done(null,""); return START_NOT_STICKY; }
            if (next.request.mic() && !audio) micUnavailable();
            thread = new HandlerThread("Openfall screen recording");
            thread.start();
            worker = new Handler(thread.getLooper());
            Intent consent = Build.VERSION.SDK_INT >= 33 ? intent.getParcelableExtra("consent",Intent.class)
                : intent.getParcelableExtra("consent");
            boolean withAudio = audio;
            worker.post(() -> startCapture(consent,withAudio));
        } catch (RuntimeException unavailable) { done(null,"Could not start recording."); }
        return START_NOT_STICKY;
    }

    private void promote(Notification notification, boolean mic) {
        int type = ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION;
        if (mic) type |= ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE;
        startForeground(NOTIFICATION,notification,type);
    }

    private Notification notification() {
        NotificationManager manager = getSystemService(NotificationManager.class);
        manager.createNotificationChannel(new NotificationChannel(CHANNEL,"Screen recording",NotificationManager.IMPORTANCE_LOW));
        PendingIntent stop = PendingIntent.getService(this,NOTIFICATION,new Intent(this,CaptureRecording.class)
            .setAction("stop"),PendingIntent.FLAG_IMMUTABLE);
        return new Notification.Builder(this,CHANNEL).setSmallIcon(R.drawable.sound).setContentTitle("Recording screen")
            .setOngoing(true).setOnlyAlertOnce(true)
            .addAction(new Notification.Action.Builder((android.graphics.drawable.Icon)null,"Stop recording",stop).build()).build();
    }

    private void micUnavailable() {
        recording.session.ui.post(() -> {
            if (!recording.session.locked()) android.widget.Toast.makeText(this,
                "Microphone unavailable. Recording the screen only.",android.widget.Toast.LENGTH_SHORT).show();
        });
    }

    @SuppressWarnings("deprecation")
    private void startCapture(Intent consent, boolean mic) {
        try {
            if (stopping || recording.session.locked()) { finishOnWorker(); return; }
            projection = getSystemService(MediaProjectionManager.class).getMediaProjection(Activity.RESULT_OK,consent);
            projection.registerCallback(callback,worker);
            phone = getSystemService(DisplayManager.class).getDisplay(Display.DEFAULT_DISPLAY);
            rotation = phone.getRotation();
            Point size = new Point();
            phone.getRealSize(size);
            android.util.DisplayMetrics metrics = new android.util.DisplayMetrics();
            phone.getRealMetrics(metrics);
            density = metrics.densityDpi;
            int[] dims = RecordingState.size(size.x,size.y);
            sourceWidth = dims[0];
            sourceHeight = dims[1];
            privacy = new RecordingPrivacy(recording.session);
            ContentValues values = new ContentValues();
            String suffix = new SimpleDateFormat("yyyy-MM-dd HH.mm.ss",Locale.ROOT).format(new Date());
            values.put(MediaStore.Video.Media.DISPLAY_NAME,"Screen Recording " + suffix + ".mp4");
            values.put(MediaStore.Video.Media.RELATIVE_PATH,Environment.DIRECTORY_MOVIES + "/Openfall");
            values.put(MediaStore.Video.Media.MIME_TYPE,"video/mp4");
            values.put(MediaStore.Video.Media.IS_PENDING,1);
            pending = getContentResolver().insert(MediaStore.Video.Media.EXTERNAL_CONTENT_URI,values);
            if (pending == null) throw new IOException();
            output = getContentResolver().openFileDescriptor(pending,"rw");
            if (output == null) throw new IOException();
            try { startRecorder(mic); }
            catch (IOException | RuntimeException unavailable) {
                if (!mic) throw unavailable;
                if (recorder != null) recorder.release();
                recorder = null;
                startRecorder(false);
                micUnavailable();
            }
            encoder = recorder.getSurface();
            frames = new RecordingFrames(sourceWidth,sourceHeight);
            frames.create(encoder);
            frames.input.setDefaultBufferSize(sourceWidth,sourceHeight);
            frames.input.setOnFrameAvailableListener(t -> frames.dirty = true,worker);
            if (stopping || recording.session.locked()) { finishOnWorker(); return; }
            display = projection.createVirtualDisplay("Openfall recording",sourceWidth,sourceHeight,density,
                DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR,frames.surface,null,worker);
            if (display == null) throw new IOException();
            recorder.start();
            started = true;
            allowAfter = SystemClock.uptimeMillis()+240;
            recording.session.ui.post(recording::began);
            frame();
        } catch (IOException | RuntimeException failed) { finishOnWorker(); }
    }

    @SuppressWarnings("deprecation")
    private void startRecorder(boolean mic) throws IOException {
        recorder = Build.VERSION.SDK_INT >= 31 ? new MediaRecorder(this) : new MediaRecorder();
        if (mic) recorder.setAudioSource(MediaRecorder.AudioSource.MIC);
        recorder.setVideoSource(MediaRecorder.VideoSource.SURFACE);
        recorder.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4);
        recorder.setVideoEncoder(MediaRecorder.VideoEncoder.H264);
        if (mic) {
            recorder.setAudioEncoder(MediaRecorder.AudioEncoder.AAC);
            recorder.setAudioChannels(1);
            recorder.setAudioEncodingBitRate(96000);
        }
        recorder.setVideoSize(sourceWidth,sourceHeight);
        recorder.setVideoFrameRate(RecordingFrames.FPS);
        recorder.setVideoEncodingBitRate(8_000_000);
        recorder.setMaxFileSize(RecordingState.MAX_BYTES - 2_000_000);
        recorder.setOutputFile(output.getFileDescriptor());
        recorder.setOnInfoListener((r, what, extra) -> {
            if (what == MediaRecorder.MEDIA_RECORDER_INFO_MAX_FILESIZE_APPROACHING
                || what == MediaRecorder.MEDIA_RECORDER_INFO_MAX_FILESIZE_REACHED) sizeLimit();
        });
        recorder.setOnErrorListener((r, what, extra) -> finishOnWorker());
        recorder.prepare();
    }

    private void resize(int width, int height) {
        if (width <= 0 || height <= 0) return;
        int[] dims = RecordingState.size(width,height);
        if (sourceWidth == dims[0] && sourceHeight == dims[1]) return;
        sourceWidth = dims[0];
        sourceHeight = dims[1];
        frames.discard();
        allowAfter = SystemClock.uptimeMillis()+240;
        frames.input.setDefaultBufferSize(sourceWidth,sourceHeight);
        display.resize(sourceWidth,sourceHeight,density);
    }

    @SuppressWarnings("deprecation")
    private void frame() {
        long now = SystemClock.uptimeMillis();
        try {
            if (stopping || recording.session.locked()) { finishOnWorker(); return; }
            if (phone.getRotation() != rotation) {
                rotation = phone.getRotation();
                frames.discard();
                allowAfter = now+240;
                Point size = new Point();
                phone.getRealSize(size);
                resize(size.x,size.y);
            }
            long change = Hands.recordingChange();
            if (now >= nextCheck || changes != change) {
                boolean updated = privacy.refresh();
                boolean changed = changes != change || updated;
                changes = change;
                String reason = Hands.recordingHold(privacy);
                boolean publicScreen = reason == null;
                if (changed || publicScreen != allowed) {
                    frames.discard();
                    allowAfter = now+240;
                }
                if (!java.util.Objects.equals(reason,holdReason)) {
                    holdReason = reason;
                    holdSince = now;
                }
                if (!warned && reason != null && !reason.isEmpty() && now-holdSince >= 1000
                        && change == Hands.recordingChange()) {
                    warned = true;
                    recording.session.ui.post(recording::privateScreen);
                }
                allowed = publicScreen;
                nextCheck = now+120;
            }
            if (now >= nextSizeCheck) {
                if (output.getStatSize() >= FILE_LIMIT) { sizeLimit(); return; }
                nextSizeCheck = now+250;
            }
            boolean accept = allowed && now >= allowAfter && changes == Hands.recordingChange();
            boolean fresh = frames.dirty;
            frames.draw(now,sourceWidth,sourceHeight,accept);
            if (!drewPublicFrame && accept && fresh) drewPublicFrame = true;
            worker.postAtTime(frame,Math.max(now+1000/RecordingFrames.FPS,SystemClock.uptimeMillis()+1));
        } catch (RuntimeException failed) { finishOnWorker(); }
    }

    private void sizeLimit() {
        if (!stopping) stopMessage = "Stopped at the size limit. ";
        finishOnWorker();
    }

    void finishCapture() {
        stopping = true;
        if (worker != null) worker.post(this::finishOnWorker);
    }

    private void finishOnWorker() {
        if (ended) return;
        ended = stopping = true;
        if (started) recording.session.ui.post(recording::finishing);
        worker.removeCallbacks(frame);
        if (privacy != null) privacy.close();
        if (display != null) try { display.release(); } catch (RuntimeException ignored) {}
        if (frames != null) try { frames.close(); } catch (RuntimeException ignored) {}
        boolean playable = false;
        if (started) try { recorder.stop(); playable = true; } catch (RuntimeException unfinished) {}
        if (encoder != null) try { encoder.release(); } catch (RuntimeException ignored) {}
        if (recorder != null) try { recorder.release(); } catch (RuntimeException ignored) {}
        if (projection != null) {
            try { projection.unregisterCallback(callback); } catch (RuntimeException ignored) {}
            try { projection.stop(); } catch (RuntimeException ignored) {}
        }
        if (output != null) try { output.close(); } catch (IOException ignored) {}
        Uri saved = publish(playable);
        String message = saved != null ? stopMessage : started ? "Recording was too short or could not be saved."
            : recording.state.phase == RecordingState.Phase.STOPPING ? "" : "Could not start recording.";
        recording.session.ui.post(() -> done(saved,message));
        thread.quitSafely();
    }

    private Uri publish(boolean playable) {
        if (pending == null) return null;
        try {
            if (playable && hasVideo()) {
                ContentValues ready = new ContentValues();
                ready.put(MediaStore.Video.Media.IS_PENDING,0);
                if (getContentResolver().update(pending,ready,null,null) == 1) return pending;
            }
        } catch (IOException | RuntimeException unavailable) { }
        try { getContentResolver().delete(pending,null,null); } catch (RuntimeException ignored) {}
        return null;
    }

    private boolean hasVideo() throws IOException {
        MediaExtractor file = new MediaExtractor();
        try (ParcelFileDescriptor fd = getContentResolver().openFileDescriptor(pending,"r")) {
            if (fd == null || fd.getStatSize() > RecordingState.MAX_BYTES) return false;
            file.setDataSource(fd.getFileDescriptor());
            for (int i=0; i<file.getTrackCount(); i++) {
                MediaFormat track = file.getTrackFormat(i);
                if (!MediaFormat.MIMETYPE_VIDEO_AVC.equals(track.getString(MediaFormat.KEY_MIME))) continue;
                file.selectTrack(i);
                return file.getSampleTime() >= 0 && (file.getSampleFlags() & MediaExtractor.SAMPLE_FLAG_SYNC) != 0;
            }
            return false;
        } finally { file.release(); }
    }

    private void done(Uri saved, String message) {
        if (foreground) {
            stopForeground(STOP_FOREGROUND_REMOVE);
            foreground = false;
        }
        if (recording.consent != null) recording.consent.finish();
        recording.complete(saved,message);
        stopSelf();
    }

    @Override public void onDestroy() {
        finishCapture();
        super.onDestroy();
    }

    @Override public IBinder onBind(Intent intent) { return null; }
}
