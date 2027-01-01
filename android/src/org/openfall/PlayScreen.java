package org.openfall;

import android.app.Activity;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.Service;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.graphics.PixelFormat;
import android.hardware.display.DisplayManager;
import android.hardware.display.VirtualDisplay;
import android.media.Image;
import android.media.ImageReader;
import android.media.projection.MediaProjection;
import android.media.projection.MediaProjectionManager;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;
import java.util.function.BooleanSupplier;

// The screen as it is drawn, for playing: allowed once a task, looked at only while something is played.
public final class PlayScreen extends Service {
    private static final int NOTIFICATION = 31;
    private static final String CHANNEL = "play-screen";
    static volatile PlayScreen current;
    static volatile CompletableFuture<Boolean> question;
    static volatile long request;
    private static Object owner;

    static synchronized PlayScreen forTask(Object turn) {
        return owner == turn ? current : null;
    }
    private MediaProjection projection;
    private VirtualDisplay display;
    private ImageReader reader;
    private Play player;

    /** Null when the person does not want it, or says nothing for a while. */
    static PlayScreen ask(Session s, Object turn, BooleanSupplier stopped) throws Exception {
        if (current != null) return forTask(turn);
        if (s.recording != null || Recording.consentOpen || s.locked()) return null;
        CompletableFuture<Boolean> answer = new CompletableFuture<>();
        Thread.sleep(Hands.recordingGestureDelay());
        long id;
        synchronized (PlayScreen.class) {
            if (stopped.getAsBoolean() || s.locked() || Recording.consentOpen || current != null) return null;
            id = ++request;
            owner = turn;
            question = answer;
            Recording.consentOpen = true;
        }
        boolean yes = false;
        try {
            s.app.startActivity(new Intent(s.app,PlayConsent.class).putExtra("request",id).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            for (int i = 0; i < 100 && !stopped.getAsBoolean() && !s.locked(); i++) {
                try { yes = answer.get(250,TimeUnit.MILLISECONDS); break; }
                catch (TimeoutException waiting) { }
            }
        } catch (RuntimeException denied) { }
        finally {
            answer.complete(false);
            s.ui.post(() -> PlayConsent.cancel(id));
            Recording.consentOpen = false;
            Hands.lookAgain();
        }
        return yes ? forTask(turn) : null;
    }

    static void end(Object turn) {
        PlayScreen now;
        synchronized (PlayScreen.class) {
            if (turn != owner) return;
            owner = null;
            if (question != null) question.complete(false);
            now = current;
            current = null;
        }
        if (now != null) {
            if (Looper.myLooper() == Looper.getMainLooper()) now.stop();
            else new Handler(Looper.getMainLooper()).post(now::stop);
        }
    }

    @Override public int onStartCommand(Intent intent, int flags, int id) {
        CompletableFuture<Boolean> answer = question;
        if (projection != null) return START_NOT_STICKY;
        try {
            NotificationManager manager = getSystemService(NotificationManager.class);
            manager.createNotificationChannel(new NotificationChannel(CHANNEL,"Playing",NotificationManager.IMPORTANCE_LOW));
            startForeground(NOTIFICATION,new Notification.Builder(this,CHANNEL).setSmallIcon(R.drawable.sound)
                .setContentTitle("Openfall sees the screen to play").setOngoing(true).build(),
                ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION);
            if (intent == null || intent.getLongExtra("request",-1) != request || answer == null || answer.isDone()) { stop(); return START_NOT_STICKY; }
            Intent consent = Build.VERSION.SDK_INT >= 33 ? intent.getParcelableExtra("consent",Intent.class)
                : intent.getParcelableExtra("consent");
            projection = getSystemService(MediaProjectionManager.class).getMediaProjection(Activity.RESULT_OK,consent);
            projection.registerCallback(new MediaProjection.Callback() {
                @Override public void onStop() { stop(); }
            },new Handler(Looper.getMainLooper()));
            synchronized (PlayScreen.class) {
                if (answer == question && !answer.isDone()) {
                    current = this;
                    if (answer.complete(true)) return START_NOT_STICKY;
                }
            }
            stop();
        } catch (RuntimeException unavailable) {
            if (answer != null) answer.complete(false);
            stop();
        }
        return START_NOT_STICKY;
    }

    synchronized boolean show(Play to, int width, int height, Handler on) {
        if (projection == null) return false;
        ImageReader next = null;
        try {
            next = ImageReader.newInstance(width,height,PixelFormat.RGBA_8888,3);
            next.setOnImageAvailableListener(r -> {
                try (Image i = r.acquireLatestImage()) { if (i != null) to.image(i); }
                catch (RuntimeException closed) { }
            },on);
            int density = getResources().getDisplayMetrics().densityDpi;
            if (display == null) display = projection.createVirtualDisplay("Openfall play",width,height,density,
                DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR,next.getSurface(),null,null);
            else {
                display.resize(width,height,density);
                display.setSurface(next.getSurface());
            }
            if (display == null) return false;
            if (reader != null) reader.close();
            reader = next;
            player = to;
            return true;
        } catch (RuntimeException unavailable) { return false; }
        finally { if (next != null && next != reader) next.close(); }
    }

    // Nothing is looked at between two games.
    synchronized void rest(Play from) {
        if (player != from) return;
        player = null;
        try { if (display != null) display.setSurface(null); } catch (RuntimeException gone) { }
        if (reader != null) reader.close();
        reader = null;
    }

    private synchronized void stop() {
        if (current == this) current = null;
        if (player != null) rest(player);
        if (display != null) try { display.release(); } catch (RuntimeException gone) { }
        display = null;
        MediaProjection old = projection;
        projection = null;
        if (old != null) try { old.stop(); } catch (RuntimeException gone) { }
        stopForeground(STOP_FOREGROUND_REMOVE);
        stopSelf();
    }

    @Override public void onDestroy() { stop(); super.onDestroy(); }
    @Override public IBinder onBind(Intent intent) { return null; }
}
