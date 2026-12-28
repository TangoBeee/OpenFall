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
import org.json.JSONArray;
import org.json.JSONObject;

public final class Hands extends AccessibilityService {
    private static volatile Hands current;
    private volatile Front front;

    private static final class Front {
        final String owner;
        final int window;
        Front(String owner, int window) { this.owner = owner; this.window = window; }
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
        super.onDestroy();
    }

    @Override public void onAccessibilityEvent(AccessibilityEvent event) {
        CharSequence owner = event.getPackageName();
        if (owner == null) front = null;
        else if (Turn.external(getPackageName(), owner.toString()))
            front = new Front(owner.toString(), event.getWindowId());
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

    static JSONObject handle(JSONObject q) throws Exception {
        Hands service = current;
        if (service == null) return new JSONObject().put("error", "service");
        return service.dispatch(q);
    }

    private JSONObject dispatch(JSONObject q) throws Exception {
        JSONObject ok = new JSONObject().put("ok", true);
        Intent intent;
        switch (q.getString("op")) {
            case "front": {
                Front f = front;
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
            case "home": return ok.put("ok", performGlobalAction(GLOBAL_ACTION_HOME));
            case "back": return ok.put("ok", performGlobalAction(GLOBAL_ACTION_BACK));
            case "recents": return ok.put("ok", performGlobalAction(GLOBAL_ACTION_RECENTS));
            case "notifications": return ok.put("ok", performGlobalAction(GLOBAL_ACTION_NOTIFICATIONS));
            // Events cannot establish whether a window is secure.
            default: return new JSONObject().put("error", "protected");
        }
        startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        return ok;
    }
}
