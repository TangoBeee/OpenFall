package org.openfall;

import android.accessibilityservice.AccessibilityService;
import android.accessibilityservice.AccessibilityButtonController;
import android.app.KeyguardManager;
import android.app.admin.DevicePolicyManager;
import android.content.ComponentName;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.graphics.Rect;
import android.net.Uri;
import android.os.PowerManager;
import android.provider.AlarmClock;
import android.provider.Settings;
import android.util.DisplayMetrics;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityWindowInfo;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.function.BooleanSupplier;
import java.util.concurrent.atomic.AtomicLong;
import org.json.JSONArray;
import org.json.JSONObject;

public final class Hands extends AccessibilityService {
    private static volatile Hands current;
    volatile Screen front;
    volatile long changes;
    volatile long windowChanges;
    volatile long lastWindowChangeMs;
    static final AtomicLong serial = new AtomicLong();
    private final Map<Integer, String> activities = new HashMap<>();
    private Set<String> blockedPackages;
    private Set<String> blockedActivities;
    private String settingsPackage;
    private String systemUiPackage;

    synchronized boolean changed(long before, BooleanSupplier stopped) throws InterruptedException {
        long end = android.os.SystemClock.uptimeMillis()+450;
        while (before == changes && !stopped.getAsBoolean()) {
            long left = end-android.os.SystemClock.uptimeMillis();
            if (left <= 0) break;
            wait(left);
        }
        return changes != before;
    }

    synchronized void settle(long quietMs, long limitMs, BooleanSupplier stopped) throws InterruptedException {
        long now = android.os.SystemClock.uptimeMillis();
        long end = now + limitMs;
        long last = windowChanges;
        long quietUntil = now + quietMs;
        while (!stopped.getAsBoolean()) {
            now = android.os.SystemClock.uptimeMillis();
            if (windowChanges != last) {
                last = windowChanges;
                quietUntil = now + quietMs;
            }
            if (now >= quietUntil || now >= end) break;
            wait(Math.min(quietUntil, end) - now);
        }
    }

    private Island island;
    private final AccessibilityButtonController.AccessibilityButtonCallback button =
        new AccessibilityButtonController.AccessibilityButtonCallback() {
            @Override public void onClicked(AccessibilityButtonController controller) {
                try { startActivity(Main.listen(Hands.this)); }
                catch (RuntimeException denied) { }
            }
        };

    @Override protected void onServiceConnected() {
        current = this;
        island = new Island(this);
        getAccessibilityButtonController().registerAccessibilityButtonCallback(button);
        Session.get(this).draw();
    }

    private volatile boolean watching;
    private synchronized void watch(boolean active) {
        if (watching == active) return;
        try {
            android.accessibilityservice.AccessibilityServiceInfo info = getServiceInfo();
            if (info == null) return;
            info.eventTypes = AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED | AccessibilityEvent.TYPE_WINDOWS_CHANGED;
            if (active) info.eventTypes |= AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED
                | AccessibilityEvent.TYPE_VIEW_SCROLLED | AccessibilityEvent.TYPE_VIEW_TEXT_CHANGED
                | AccessibilityEvent.TYPE_VIEW_CLICKED | AccessibilityEvent.TYPE_VIEW_FOCUSED;
            setServiceInfo(info);
            watching = active;
        } catch (RuntimeException disconnected) { }
    }

    static void idle() {
        Hands service = current;
        if (service != null) synchronized (service) {
            service.front = null;
            service.watch(false);
        }
    }

    static void show(String step, String reply) {
        Hands service = current;
        if (service != null) service.island.show(step, reply);
    }
    @Override public void onInterrupt() { front = null; }
    @Override public void onDestroy() {
        getAccessibilityButtonController().unregisterAccessibilityButtonCallback(button);
        if (island != null) island.show("", "");
        if (current == this) {
            current = null;
            Session session = Session.get(this);
            if (session.running()) session.stop();
        }
        front = null;
        super.onDestroy();
    }

    @Override public synchronized void onAccessibilityEvent(AccessibilityEvent event) {
        int type = event.getEventType();
        if (type == AccessibilityEvent.TYPE_VIEW_SCROLLED) {
            Screen screen = front;
            if (screen != null && screen.window == event.getWindowId()) screen.scrollChanges++;
        } else if (type == AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED) {
            CharSequence pkg = event.getPackageName();
            CharSequence cls = event.getClassName();
            int id = event.getWindowId();
            if (pkg != null && cls != null && id >= 0) {
                String p = pkg.toString(), c = cls.toString();
                if (!c.contains("Toast") && !c.startsWith("android.inputmethodservice.")) {
                    try {
                        getPackageManager().getActivityInfo(new ComponentName(p, c), 0);
                        activities.put(id, c);
                    } catch (Exception ignored) {
                        if (!activities.containsKey(id)) activities.put(id, c);
                    }
                    if (front != null && front.window == id && !front.activity.equals(activities.get(id))) front = null;
                }
            }
            windowChanges++;
            lastWindowChangeMs = android.os.SystemClock.uptimeMillis();
        } else if (type == AccessibilityEvent.TYPE_WINDOWS_CHANGED) {
            if ((event.getWindowChanges() & AccessibilityEvent.WINDOWS_CHANGE_REMOVED) != 0) {
                int id = event.getWindowId();
                activities.remove(id);
                if (front != null && front.window == id) front = null;
            }
            windowChanges++;
            lastWindowChangeMs = android.os.SystemClock.uptimeMillis();
        }
        changes++;
        notifyAll();
    }

    static String windowPackage(AccessibilityWindowInfo w) {
        AccessibilityNodeInfo root = w.getRoot();
        if (root == null) return null;
        CharSequence pkg = root.getPackageName();
        return pkg == null ? null : pkg.toString();
    }

    private boolean isShade(AccessibilityWindowInfo w, Rect r) {
        DisplayMetrics dm = getResources().getDisplayMetrics();
        if (r.height() < dm.heightPixels / 2 || r.width() < dm.widthPixels / 2) return false;
        String pkg = windowPackage(w);
        return pkg != null && isSystemUi(pkg);
    }

    private boolean isSystemUi(String pkg) {
        if (pkg == null) return false;
        initRoles();
        if (pkg.equals(settingsPackage)) return false;
        if (pkg.equals(systemUiPackage)) return true;
        if (systemUiPackage == null) {
            List<AccessibilityWindowInfo> list = getWindows();
            if (list != null) {
                for (AccessibilityWindowInfo w : list) {
                    if (w.getType() == AccessibilityWindowInfo.TYPE_SYSTEM && !w.isActive() && !w.isFocused()) {
                        String bar = windowPackage(w);
                        if (bar != null && !bar.equals(settingsPackage)) { systemUiPackage = bar; break; }
                    }
                }
            }
            if (pkg.equals(systemUiPackage)) return true;
        }
        return systemUiPackage == null
            && getPackageManager().checkPermission("android.permission.STATUS_BAR_SERVICE", pkg)
                == PackageManager.PERMISSION_GRANTED
            && !launchers().containsKey(pkg);
    }

    // Active application window from the system window list; keyboard, toasts, bars and our overlay never replace it.
    AccessibilityWindowInfo activeWindow() {
        List<AccessibilityWindowInfo> list = getWindows();
        if (list == null) return null;
        AccessibilityWindowInfo focusedApp = null;
        AccessibilityWindowInfo activeApp = null;
        AccessibilityWindowInfo activeShade = null;
        for (AccessibilityWindowInfo w : list) {
            int type = w.getType();
            if (type == AccessibilityWindowInfo.TYPE_INPUT_METHOD
                || type == AccessibilityWindowInfo.TYPE_ACCESSIBILITY_OVERLAY
                || type == AccessibilityWindowInfo.TYPE_SPLIT_SCREEN_DIVIDER
                || type == AccessibilityWindowInfo.TYPE_MAGNIFICATION_OVERLAY) continue;
            Rect r = new Rect();
            w.getBoundsInScreen(r);
            if (r.isEmpty()) continue;
            if (type == AccessibilityWindowInfo.TYPE_APPLICATION) {
                if (w.isFocused() && w.isActive()) return w;
                if (focusedApp == null && w.isFocused()) focusedApp = w;
                if (activeApp == null && w.isActive()) activeApp = w;
            } else if (type == AccessibilityWindowInfo.TYPE_SYSTEM) {
                if (activeShade == null && w.isActive() && w.isFocused() && isShade(w, r)) activeShade = w;
            }
        }
        if (activeShade != null) return activeShade;
        if (focusedApp != null) return focusedApp;
        return activeApp;
    }

    private ComponentName resolvedActivity(Intent intent) {
        ResolveInfo r = getPackageManager().resolveActivity(intent, PackageManager.MATCH_DEFAULT_ONLY);
        return r == null || r.activityInfo == null ? null
            : new ComponentName(r.activityInfo.packageName, r.activityInfo.name);
    }

    private synchronized void initRoles() {
        if (blockedPackages != null) return;
        blockedPackages = new HashSet<>();
        blockedActivities = new HashSet<>();
        ComponentName perm = resolvedActivity(new Intent("android.content.pm.action.REQUEST_PERMISSIONS"));
        if (perm != null) blockedPackages.add(perm.getPackageName());
        ComponentName managePerm = resolvedActivity(new Intent("android.intent.action.MANAGE_APP_PERMISSIONS"));
        if (managePerm != null) blockedPackages.add(managePerm.getPackageName());
        ComponentName install = resolvedActivity(new Intent(Intent.ACTION_VIEW)
            .setDataAndType(Uri.parse("content://openfall/app.apk"), "application/vnd.android.package-archive"));
        if (install != null) blockedPackages.add(install.getPackageName());
        ComponentName uninstall = resolvedActivity(new Intent(Intent.ACTION_DELETE, Uri.parse("package:" + getPackageName())));
        if (uninstall != null) blockedPackages.add(uninstall.getPackageName());
        ComponentName acc = resolvedActivity(new Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS));
        if (acc != null) blockedActivities.add(acc.flattenToString());
        ComponentName admin = resolvedActivity(new Intent(DevicePolicyManager.ACTION_ADD_DEVICE_ADMIN));
        if (admin != null) blockedActivities.add(admin.flattenToString());
        ComponentName settings = resolvedActivity(new Intent(Settings.ACTION_SETTINGS));
        settingsPackage = settings == null ? null : settings.getPackageName();
        blockedPackages.remove(settingsPackage);
    }

    boolean allowed(String owner, String activity, AccessibilityWindowInfo w) {
        if (!Turn.external(getPackageName(), owner)) return false;
        if (getSystemService(KeyguardManager.class).isKeyguardLocked()) return false;
        initRoles();
        if (blockedPackages.contains(owner)) return false;
        if (activity != null && !activity.isEmpty()) {
            if (blockedActivities.contains(new ComponentName(owner, activity).flattenToString())) return false;
            String low = activity.toLowerCase(Locale.ROOT);
            if (low.contains("accessibility") || low.contains("deviceadmin")
                || low.contains("grantpermission") || low.contains("requestpermission")
                || low.contains("packageinstaller") || low.contains("installpackage")
                || low.contains("biometric") || low.contains("confirmdevicecredential")
                || low.contains("chooselock")) return false;
        }
        if (w != null) {
            if (owner.equals(settingsPackage) && w.getTitle() != null) {
                String title = w.getTitle().toString().toLowerCase(Locale.ROOT);
                if (title.contains("accessibility") || title.contains("device admin")) return false;
            }
            if (isSystemUi(owner)) {
                Rect r = new Rect();
                w.getBoundsInScreen(r);
                return w.getType() == AccessibilityWindowInfo.TYPE_SYSTEM && w.isActive() && w.isFocused() && isShade(w, r);
            }
            if (w.getType() != AccessibilityWindowInfo.TYPE_APPLICATION) return false;
        } else if (isSystemUi(owner)) {
            AccessibilityWindowInfo active = activeWindow();
            if (active == null || !owner.equals(windowPackage(active))) return false;
            Rect r = new Rect();
            active.getBoundsInScreen(r);
            return active.getType() == AccessibilityWindowInfo.TYPE_SYSTEM && active.isActive() && active.isFocused() && isShade(active, r);
        }
        return true;
    }

    Screen resolveFront(BooleanSupplier stopped) throws InterruptedException {
        long end = android.os.SystemClock.uptimeMillis() + 1000;
        while (!stopped.getAsBoolean()) {
            AccessibilityWindowInfo w = activeWindow();
            if (w != null) {
                String pkg = windowPackage(w);
                int id = w.getId();
                if (pkg != null && id >= 0) {
                    synchronized (this) {
                        if (stopped.getAsBoolean()) return null;
                        String act = activities.getOrDefault(id, "");
                        if (front == null || front.window != id || !front.owner.equals(pkg) || !front.activity.equals(act)) {
                            front = new Screen(this, pkg, id, act);
                        }
                        return front;
                    }
                }
            }
            long left = end - android.os.SystemClock.uptimeMillis();
            if (left <= 0) break;
            settle(80, Math.min(200, left), stopped);
        }
        synchronized (this) { front = null; }
        return null;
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

    private String appLabel(String pkg) {
        try {
            return getPackageManager().getApplicationLabel(getPackageManager().getApplicationInfo(pkg, 0)).toString();
        } catch (Exception failed) { return null; }
    }

    static JSONObject handle(JSONObject q, BooleanSupplier stopped) throws Exception {
        Hands service = current;
        if (service == null) return new JSONObject().put("error", "service");
        if (!service.watching) synchronized (service) {
            if (!stopped.getAsBoolean()) service.watch(true);
        }
        return service.dispatch(q,stopped);
    }

    private boolean blocked(BooleanSupplier stopped) {
        return current != this || !getSystemService(PowerManager.class).isInteractive()
            || getSystemService(KeyguardManager.class).isKeyguardLocked() || stopped.getAsBoolean();
    }

    private JSONObject dispatch(JSONObject q, BooleanSupplier stopped) throws Exception {
        JSONObject ok = new JSONObject().put("ok", true);
        if (blocked(stopped))
            return new JSONObject().put("error","protected");
        long before = changes;
        Intent intent;
        switch (q.getString("op")) {
            case "front": {
                Screen f = resolveFront(stopped);
                if (f == null || !allowed(f.owner, f.activity, null)) return new JSONObject().put("error", "protected");
                ResolveInfo r = launchers().get(f.owner);
                String label = r != null ? r.loadLabel(getPackageManager()).toString() : appLabel(f.owner);
                if (label == null) return new JSONObject().put("error", "protected");
                return ok.put("data", new JSONObject().put("package", f.owner).put("label", label).put("window", f.window));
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
                intent = Intent.makeMainActivity(new ComponentName(pkg, r.activityInfo.name));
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
            default: {
                BooleanSupplier stop = () -> blocked(stopped);
                try {
                    return WindowRead.run(q.getString("op"), stop, () -> {
                        Screen screen = resolveFront(stopped);
                        if (screen == null || !allowed(screen.owner, screen.activity, null))
                            return new JSONObject().put("error", "protected");
                        return screen.request(q, stop);
                    });
                }
                catch (SecurityException blocked) { return new JSONObject().put("error", "protected"); }
                catch (Exception stale) { return new JSONObject().put("error", "stale"); }
            }
        }
        if (blocked(stopped)) return new JSONObject().put("error","protected");
        startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        if (q.getString("op").equals("open") || q.getString("op").equals("settings")) changed(before, stopped);
        return ok;
    }

    private JSONObject global(int action, long before, BooleanSupplier stopped) throws Exception {
        if (blocked(stopped)) return new JSONObject().put("error","protected");
        if (!performGlobalAction(action)) return new JSONObject().put("error","failed");
        return new JSONObject().put("ok",true).put("data",changed(before,stopped));
    }
}
