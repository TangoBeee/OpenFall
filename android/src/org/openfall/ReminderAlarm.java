package org.openfall;

import android.app.AlarmManager;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.os.Build;
import org.json.JSONObject;

// Delivers due reminders as notifications even when no Openfall session is running.
public final class ReminderAlarm extends BroadcastReceiver {
    static final String CHANNEL = "reminders";
    private static final int REQUEST_CODE = 7001;

    static void schedule(Context app, long epochSeconds) {
        AlarmManager am = app.getSystemService(AlarmManager.class);
        if (am == null) return;
        PendingIntent pi = PendingIntent.getBroadcast(
            app, REQUEST_CODE, new Intent(app, ReminderAlarm.class),
            PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        if (epochSeconds <= 0) {
            am.cancel(pi);
            return;
        }
        long triggerAt = Math.max(System.currentTimeMillis() + 1000L, epochSeconds * 1000L);
        try {
            if (Build.VERSION.SDK_INT < 31 || am.canScheduleExactAlarms()) {
                am.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, triggerAt, pi);
            } else {
                am.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, triggerAt, pi);
            }
        } catch (SecurityException denied) {
            try { am.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, triggerAt, pi); }
            catch (RuntimeException ignored) { }
        } catch (RuntimeException ignored) { }
    }

    static boolean runNow(Context app) {
        Context c = app.getApplicationContext();
        try {
            JSONObject res = new JSONObject(Session.get(c).setting("later", "phone-remind"));
            boolean posted = false;
            if (res.has("message")) posted = post(c, res.optString("message"));
            schedule(c, res.has("next") ? res.optLong("next") : res.optLong("at", 0));
            return posted;
        } catch (Exception ignored) {
            return false;
        }
    }

    static void sync(Context app) {
        Context c = app.getApplicationContext();
        new Thread(() -> runNow(c)).start();
    }

    private static void runAsync(Context context, PendingResult pending) {
        Context c = context.getApplicationContext();
        new Thread(() -> {
            try { runNow(c); }
            finally { pending.finish(); }
        }).start();
    }

    @Override public void onReceive(Context context, Intent intent) {
        runAsync(context, goAsync());
    }

    public static final class Boot extends BroadcastReceiver {
        @Override public void onReceive(Context context, Intent intent) {
            String action = intent == null ? null : intent.getAction();
            if (!Intent.ACTION_BOOT_COMPLETED.equals(action)
                && !Intent.ACTION_MY_PACKAGE_REPLACED.equals(action)) return;
            runAsync(context, goAsync());
        }
    }

    private static boolean post(Context c, String message) {
        if (message == null || message.isEmpty()) return false;
        NotificationManager nm = c.getSystemService(NotificationManager.class);
        if (nm == null) return false;
        NotificationChannel ch = new NotificationChannel(CHANNEL, "Reminders", NotificationManager.IMPORTANCE_HIGH);
        nm.createNotificationChannel(ch);
        PendingIntent open = PendingIntent.getActivity(
            c, 7002, new Intent(c, Main.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        Notification n = new Notification.Builder(c, CHANNEL)
            .setSmallIcon(R.drawable.sound)
            .setContentTitle("Openfall")
            .setContentText(message)
            .setStyle(new Notification.BigTextStyle().bigText(message))
            .setAutoCancel(true)
            .setContentIntent(open)
            .build();
        try {
            nm.notify((int) (System.currentTimeMillis() & 0x7fffffff), n);
            return true;
        } catch (SecurityException ignored) {
            return false;
        }
    }
}
