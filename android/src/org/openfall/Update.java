package org.openfall;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageInstaller;
import android.os.Build;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.nio.charset.StandardCharsets;
import org.json.JSONObject;

// A newer Openfall: looked for once a day, fetched and put in after one press. The engine checks that it
// was signed for exactly this version; Android itself takes it only with the key of the installed one.
final class Update {
    static final String FILE = "Openfall-Android.apk", DAMAGED = "The update could not be checked, so it was not installed.";
    private static final String CHANNEL = "updates";
    private static final long DAY = 86400000;
    static volatile String problem = "";
    static volatile boolean busy;
    private static volatile boolean looking;
    private static volatile String where;

    private static SharedPreferences prefs(Context c) { return c.getSharedPreferences("setup",0); }

    /** The repository that built this app; empty in one of your own, which never asks. */
    private static String where(Session s) throws Exception {
        if (where == null) where = s.setting("update","where");
        return where;
    }
    /** Known only after the first look. */
    static boolean able() { return where != null && !where.isEmpty(); }
    static boolean on(Context c) { return prefs(c).getBoolean("updates",true); }
    /** The newer version that waits, or an empty text. */
    static String ready(Context c) { return prefs(c).getString("update_tag",""); }

    static void look(Session s, boolean now) {
        if (looking || busy || !on(s.app) || !now && Endpoint.preview()) return;
        looking = true;
        new Thread(() -> {
            try {
                String from = where(s);
                SharedPreferences prefs = prefs(s.app);
                String known = prefs.getString("update_tag","");
                // After it was put in, it is not newer any more.
                if (!known.isEmpty() && !newer(s,known)) { prefs.edit().remove("update_tag").apply(); known = ""; }
                long age = System.currentTimeMillis() - prefs.getLong("update_asked",0);
                if (from.isEmpty() || !now && age >= 0 && age < DAY) return;
                // Written down before asking, so that a failure is not repeated all day either.
                prefs.edit().putLong("update_asked",System.currentTimeMillis()).apply();
                ByteArrayOutputStream page = new ByteArrayOutputStream();
                load("https://api.github.com/repos/" + from + "/releases/latest",page,1 << 20);
                JSONObject release = new JSONObject(new String(page.toByteArray(),StandardCharsets.UTF_8));
                String tag = release.getString("tag_name");
                // A release may be without an app for phones.
                if (tag.equals(known) || !release.getJSONArray("assets").toString().contains("\"" + FILE + "\"") || !newer(s,tag)) return;
                prefs.edit().putString("update_tag",tag).apply();
                tell(s.app,tag);
            } catch (Exception offline) { }
            finally { looking = false; s.ui.post(() -> redraw(s)); }
        }).start();
    }
    private static boolean newer(Session s, String tag) throws Exception { return s.setting("update","newer",tag).equals("true"); }

    private static void redraw(Session s) { if (s.screen != null) s.screen.updated(); }

    // Once for each version, and without a sound.
    private static void tell(Context c, String tag) {
        NotificationManager manager = c.getSystemService(NotificationManager.class);
        manager.createNotificationChannel(new NotificationChannel(CHANNEL,"New versions",NotificationManager.IMPORTANCE_LOW));
        PendingIntent open = PendingIntent.getActivity(c,7003,new Intent(c,Main.class).setAction("org.openfall.UPDATE").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        try {
            manager.notify(7003,new Notification.Builder(c,CHANNEL).setSmallIcon(R.drawable.sound).setContentTitle("Openfall " + name(tag) + " is here")
                .setContentText("Tap to update").setAutoCancel(true).setContentIntent(open).build());
        } catch (SecurityException off) { }
    }
    static String name(String tag) { return tag.startsWith("v") ? tag.substring(1) : tag; }

    private static void load(String url, OutputStream out, long most) throws IOException {
        HttpURLConnection c = Endpoint.open(url);
        try {
            c.setConnectTimeout(15000);
            c.setReadTimeout(30000);
            c.setRequestProperty("User-Agent","Openfall");
            if (c.getResponseCode() != 200) throw new IOException("status");
            try (InputStream in = c.getInputStream()) {
                byte[] part = new byte[65536];
                for (int n; (n = in.read(part)) != -1;) {
                    if ((most -= n) < 0) throw new IOException("size");
                    out.write(part,0,n);
                }
            }
        } finally { c.disconnect(); }
    }

    /** Fetches, checks and hands it to Android, which asks the person the first time. */
    static void install(Session s) {
        String tag = ready(s.app);
        if (busy || tag.isEmpty()) return;
        busy = true;
        problem = "";
        redraw(s);
        new Thread(() -> {
            File dir = new File(s.app.getCacheDir(),"update");
            String failed = "The update could not be downloaded. Check the internet and try again.";
            try {
                String from = "https://github.com/" + where(s) + "/releases/download/" + tag + "/";
                clear(dir);
                if (!dir.mkdirs()) throw new IOException("room");
                for (String name : new String[]{"Openfall-update.txt","Openfall-update.sig",FILE})
                    try (OutputStream out = new FileOutputStream(new File(dir,name))) { load(from + name,out,200L << 20); }
                failed = DAMAGED;
                if (!s.setting("update","check",tag,dir.getPath()).equals("good")) throw new IOException("seal");
                failed = "Android did not take the update.";
                hand(s,new File(dir,FILE));
                failed = "";
            } catch (Exception why) { }
            finally { clear(dir); }
            if (!failed.isEmpty()) ended(s,failed);
        }).start();
    }
    private static void clear(File dir) {
        File[] all = dir.listFiles();
        if (all != null) for (File f : all) f.delete();
        dir.delete();
    }
    static void ended(Session s, String why) {
        busy = false;
        problem = why;
        s.ui.post(() -> redraw(s));
    }

    private static void hand(Session s, File apk) throws IOException {
        PackageInstaller installer = s.app.getPackageManager().getPackageInstaller();
        PackageInstaller.SessionParams how = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        // Never another app under this press.
        how.setAppPackageName(s.app.getPackageName());
        if (Build.VERSION.SDK_INT >= 31) how.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED);
        int id = installer.createSession(how);
        try (PackageInstaller.Session session = installer.openSession(id)) {
            try (OutputStream out = session.openWrite("openfall",0,apk.length()); InputStream in = new FileInputStream(apk)) {
                byte[] part = new byte[65536];
                for (int n; (n = in.read(part)) != -1;) out.write(part,0,n);
                session.fsync(out);
            }
            // Android writes its answer into it, so it may change; it leads only to the receiver below.
            session.commit(PendingIntent.getBroadcast(s.app,id,new Intent(s.app,Answer.class),
                PendingIntent.FLAG_UPDATE_CURRENT | (Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0)).getIntentSender());
        } catch (IOException | RuntimeException failed) { installer.abandonSession(id); throw failed; }
    }

    public static final class Answer extends BroadcastReceiver {
        @Override public void onReceive(Context c, Intent intent) {
            Session s = Session.get(c);
            int status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS,PackageInstaller.STATUS_FAILURE);
            if (status == PackageInstaller.STATUS_SUCCESS) { ended(s,""); return; }
            if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
                Intent ask = Build.VERSION.SDK_INT >= 33 ? intent.getParcelableExtra(Intent.EXTRA_INTENT,Intent.class) : intent.getParcelableExtra(Intent.EXTRA_INTENT);
                try { c.startActivity(ask.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)); ended(s,""); return; }
                catch (RuntimeException blocked) { }
            }
            ended(s,status == PackageInstaller.STATUS_FAILURE_ABORTED ? "" : status == PackageInstaller.STATUS_FAILURE_STORAGE ? "There is no room for the update."
                : "Android did not take the update.");
        }
    }
}
