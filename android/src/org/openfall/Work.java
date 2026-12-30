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
    private String last = "";

    @Override public void onCreate() {
        super.onCreate();
        session = Session.get(this);
        manager = getSystemService(NotificationManager.class);
        NotificationChannel channel = new NotificationChannel(CHANNEL,"Requests",NotificationManager.IMPORTANCE_LOW);
        channel.setSound(null,null);
        channel.enableVibration(false);
        manager.createNotificationChannel(channel);
    }

    private Notification.Action action(String name, int id) {
        Intent intent = new Intent(this,Work.class).setAction(name);
        return new Notification.Action.Builder((android.graphics.drawable.Icon)null,name,
            PendingIntent.getService(this,id,intent,PendingIntent.FLAG_IMMUTABLE)).build();
    }

    private String state() {
        return session.locked() ? "Paused" : session.turn.pending != 0 ? "Waiting for approval"
            : session.running() ? "Working…" : session.canListen() && session.voice.live() ? "Listening" : "Paused";
    }

    private Notification notification() {
        last = state();
        return new Notification.Builder(this,CHANNEL)
            .setSmallIcon(R.drawable.sound)
            .setOngoing(true).setOnlyAlertOnce(true)
            .setVisibility(Notification.VISIBILITY_SECRET)
            .setContentTitle("Openfall")
            .setContentText(last)
            .setContentIntent(PendingIntent.getActivity(this,2,Main.listen(this),PendingIntent.FLAG_IMMUTABLE))
            .addAction(action("Pause",3)).addAction(action("End",4)).addAction(action("Stop",5))
            .build();
    }

    @Override public int onStartCommand(Intent intent, int flags, int id) {
        if (!session.active || intent == null) { stopSelf(id); return START_NOT_STICKY; }
        String action = intent.getAction();
        if ("End".equals(action)) session.end();
        else if ("Pause".equals(action)) session.pause();
        else if ("Stop".equals(action)) session.stop();
        else {
            int types = Build.VERSION.SDK_INT >= 34 ? ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE : 0;
            if (session.listening && session.mic()) types |= ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE;
            try {
                startForeground(ID,notification(),types);
                session.work = this;
                session.ready();
            } catch (RuntimeException denied) {
                session.blocked();
                stopSelf(id);
            } finally { Launch.ready(); }
        }
        return START_NOT_STICKY;
    }

    void update() {
        if (!last.equals(state())) manager.notify(ID,notification());
    }

    void end() {
        session.work = null;
        stopForeground(STOP_FOREGROUND_REMOVE);
        stopSelf();
    }

    @Override public void onDestroy() {
        if (session.work == this) { session.work = null; session.end(); }
        super.onDestroy();
    }

    @Override public IBinder onBind(Intent intent) { return null; }
}
