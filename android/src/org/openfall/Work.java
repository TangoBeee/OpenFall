package org.openfall;

import android.app.*;
import android.content.*;
import android.content.pm.ServiceInfo;
import android.os.*;

public final class Work extends Service {
    private static final String CHANNEL = "requests";
    private static final int ID = 1;
    private Session session;
    private NotificationManager manager;
    private int types;
    private final BroadcastReceiver locks = new BroadcastReceiver() {
        @Override public void onReceive(Context c, Intent intent) {
            if (!session.running()) return;
            Bridge bridge = session.job.bridge;
            if (bridge != null) bridge.changed();
            session.voice.quiet();
            if (!session.locked()) {
                if (session.turn.pending != 0) session.ask();
                else if (session.spoken) session.voice.listen();
            }
            session.draw();
        }
    };

    @Override public void onCreate() {
        super.onCreate();
        session = Session.get(this);
        manager = getSystemService(NotificationManager.class);
        NotificationChannel channel = new NotificationChannel(CHANNEL,"Requests",NotificationManager.IMPORTANCE_LOW);
        channel.setSound(null,null);
        channel.enableVibration(false);
        manager.createNotificationChannel(channel);
        IntentFilter filter = new IntentFilter(Intent.ACTION_SCREEN_OFF);
        filter.addAction(Intent.ACTION_USER_PRESENT);
        filter.addAction(Intent.ACTION_SCREEN_ON);
        registerReceiver(locks,filter);
    }

    private Notification notification() {
        Intent view = new Intent(this,Main.class).setAction("org.openfall.VIEW");
        Intent stop = new Intent(this,Work.class).setAction("stop");
        return new Notification.Builder(this,CHANNEL)
            .setSmallIcon(android.R.drawable.ic_btn_speak_now)
            .setOngoing(true).setOnlyAlertOnce(true)
            .setVisibility(Notification.VISIBILITY_SECRET)
            .setContentTitle("Openfall")
            .setContentText(session.locked() ? "Waiting for unlock" : session.turn.pending != 0 ? "Waiting for approval" : "Working…")
            .setContentIntent(PendingIntent.getActivity(this,2,view,PendingIntent.FLAG_IMMUTABLE))
            .addAction(new Notification.Action.Builder((android.graphics.drawable.Icon)null,"Stop",
                PendingIntent.getService(this,3,stop,PendingIntent.FLAG_IMMUTABLE)).build())
            .build();
    }

    @Override public int onStartCommand(Intent intent, int flags, int id) {
        if (intent != null && "stop".equals(intent.getAction())) {
            session.stop();
            stopSelf(id);
            return START_NOT_STICKY;
        }
        Session.Job job = session.job;
        types = Build.VERSION.SDK_INT >= 34 ? ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE : 0;
        if (session.spoken && session.mic()) types |= ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE;
        try { startForeground(ID,notification(),types); }
        catch (RuntimeException denied) {
            session.finish("Couldn’t start. Try again with Openfall open.");
            stopSelf(id);
            return START_NOT_STICKY;
        }
        if (job == null) { end(); return START_NOT_STICKY; }
        session.work = this;
        if (!job.started) {
            job.started = true;
            new Thread(job).start();
            if (session.spoken) session.voice.listen();
        }
        return START_NOT_STICKY;
    }

    void update() { manager.notify(ID,notification()); }

    void end() {
        session.work = null;
        stopForeground(STOP_FOREGROUND_REMOVE);
        stopSelf();
    }

    @Override public void onDestroy() {
        unregisterReceiver(locks);
        if (session.work == this) { session.work = null; session.stop(); }
        super.onDestroy();
    }

    @Override public IBinder onBind(Intent intent) { return null; }
}
