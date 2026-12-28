package org.openfall;

import android.accessibilityservice.AccessibilityService;
import android.accessibilityservice.AccessibilityButtonController;
import android.content.Intent;
import android.content.pm.ResolveInfo;
import android.net.Uri;
import android.provider.AlarmClock;
import android.provider.Settings;
import android.view.accessibility.AccessibilityEvent;
import java.util.HashMap;
import java.util.Map;
import java.util.function.BooleanSupplier;
import java.util.concurrent.atomic.AtomicLong;
import org.json.JSONArray;
import org.json.JSONObject;

public final class Hands extends AccessibilityService {
    private static volatile Hands current;
    volatile Screen front;
    volatile long changes;
    static final AtomicLong serial = new AtomicLong();

    synchronized boolean changed(long before, BooleanSupplier stopped) throws InterruptedException {
        long end = android.os.SystemClock.uptimeMillis()+450;
        while (before == changes && !stopped.getAsBoolean()) {
            long left = end-android.os.SystemClock.uptimeMillis();
            if (left <= 0) break;
            wait(left);
        }
        return changes != before;
    }

    private Island island;
    private final AccessibilityButtonController.AccessibilityButtonCallback button =
        new AccessibilityButtonController.AccessibilityButtonCallback() {
            @Override public void onClicked(AccessibilityButtonController controller) {
                startActivity(Main.listen(Hands.this));
            }
        };

    @Override protected void onServiceConnected() {
        current = this;
        island = new Island(this);
        getAccessibilityButtonController().registerAccessibilityButtonCallback(button);
        Session.get(this).draw();
    }

    static void show(String step, String reply) {
        Hands service = current;
        if (service != null) service.island.show(step, reply);
    }
    @Override public void onInterrupt() { front = null; }
    @Override public void onDestroy() {
        getAccessibilityButtonController().unregisterAccessibilityButtonCallback(button);
        if (island != null) island.show("", "");
        if (current == this) current = null;
        front = null;
        super.onDestroy();
    }

    @Override public synchronized void onAccessibilityEvent(AccessibilityEvent event) {
        if (event.getEventType() == AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED) {
            CharSequence pkg = event.getPackageName();
            String name = String.valueOf(event.getClassName());
            int id = event.getWindowId();
            if (pkg == null || id < 0) front = null;
            else if (front == null || front.window != id || !front.owner.contentEquals(pkg) || !front.activity.equals(name))
                front = new Screen(this,pkg.toString(),id,name);
        }
        changes++;
        notifyAll();
    }

    private Map<String, ResolveInfo> launchers() {
        Intent query = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER);
        Map<String, ResolveInfo> apps = new HashMap<>();
        for (ResolveInfo r : getPackageManager().queryIntentActivities(query, 0)) {
            String pkg = r.activityInfo.packageName;
            if (r.activityInfo.exported && !getPackageName().equals(pkg)) apps.putIfAbsent(pkg, r);
        }
        return apps;
    }

    private JSONObject app(String pkg, ResolveInfo r) throws Exception {
        return new JSONObject().put("package", pkg).put("label", r.loadLabel(getPackageManager()).toString());
    }

    static JSONObject handle(JSONObject q, BooleanSupplier stopped) throws Exception {
        Hands service = current;
        if (service == null) return new JSONObject().put("error", "service");
        return service.dispatch(q,stopped);
    }

    private JSONObject dispatch(JSONObject q, BooleanSupplier stopped) throws Exception {
        JSONObject ok = new JSONObject().put("ok", true);
        if (stopped.getAsBoolean() || getSystemService(android.app.KeyguardManager.class).isKeyguardLocked())
            return new JSONObject().put("error","protected");
        long before = changes;
        Intent intent;
        switch (q.getString("op")) {
            case "front": {
                Screen f = front;
                if (f == null) return new JSONObject();
                ResolveInfo r = launchers().get(f.owner);
                if (r == null) return new JSONObject();
                return ok.put("data", app(f.owner, r).put("window", f.window));
            }
            case "apps": {
                JSONArray list = new JSONArray();
                for (Map.Entry<String, ResolveInfo> e : launchers().entrySet())
                    list.put(app(e.getKey(), e.getValue()));
                return ok.put("data", list);
            }
            case "open": {
                String pkg = q.getString("package");
                ResolveInfo r = launchers().get(pkg);
                if (r == null) return new JSONObject();
                intent = Intent.makeMainActivity(new android.content.ComponentName(pkg, r.activityInfo.name));
                break;
            }
            case "page": {
                Uri uri = Uri.parse(q.getString("url"));
                if (!"https".equals(uri.getScheme()) || uri.getHost() == null) return new JSONObject();
                intent = new Intent(Intent.ACTION_VIEW, uri).addCategory(Intent.CATEGORY_BROWSABLE);
                if (!q.isNull("package")) intent.setPackage(q.getString("package"));
                break;
            }
            case "settings": intent = new Intent(Settings.ACTION_SETTINGS); break;
            case "alarm":
                intent = new Intent(AlarmClock.ACTION_SET_ALARM)
                        .putExtra(AlarmClock.EXTRA_HOUR, q.getInt("hour"))
                        .putExtra(AlarmClock.EXTRA_MINUTES, q.getInt("minute"))
                        .putExtra(AlarmClock.EXTRA_SKIP_UI, false);
                break;
            case "alarms": intent = new Intent(AlarmClock.ACTION_SHOW_ALARMS); break;
            case "dial": intent = new Intent(Intent.ACTION_DIAL, Uri.fromParts("tel", q.getString("number"), null)); break;
            case "share":
                intent = Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain")
                        .putExtra(Intent.EXTRA_TEXT, q.getString("text")), null);
                break;
            case "home": return global(GLOBAL_ACTION_HOME, before, stopped);
            case "back": return global(GLOBAL_ACTION_BACK, before, stopped);
            case "recents": return global(GLOBAL_ACTION_RECENTS, before, stopped);
            case "notifications": return global(GLOBAL_ACTION_NOTIFICATIONS, before, stopped);
            default:
                Screen screen = front;
                try { if (screen != null) return screen.request(q,stopped); }
                catch (Exception stale) { return new JSONObject().put("error","stale"); }
                return new JSONObject().put("error","protected");
        }
        startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        if (q.getString("op").equals("open")) changed(before,stopped);
        return ok;
    }

    private JSONObject global(int action, long before, BooleanSupplier stopped) throws Exception {
        if (!performGlobalAction(action)) return new JSONObject().put("error","failed");
        return new JSONObject().put("ok",true).put("data",changed(before,stopped));
    }
}
