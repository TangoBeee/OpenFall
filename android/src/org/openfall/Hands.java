package org.openfall;

import android.accessibilityservice.AccessibilityService;
import android.app.KeyguardManager;
import android.app.admin.DevicePolicyManager;
import android.content.ActivityNotFoundException;
import android.content.ComponentName;
import android.content.ContentUris;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.graphics.Rect;
import android.net.Uri;
import android.os.Build;
import android.os.PowerManager;
import android.provider.AlarmClock;
import android.provider.CalendarContract;
import android.provider.MediaStore;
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
    private volatile long lastUserTouchMs;
    private volatile long ourGestureUntilMs;
    static final AtomicLong serial = new AtomicLong();

    void markAgentGesture(long durationMs) {
        long until = android.os.SystemClock.uptimeMillis() + Math.max(400L, durationMs + 400L);
        if (until > ourGestureUntilMs) ourGestureUntilMs = until;
    }
    void noteOutsideTouch(long atMs) {
        if (atMs > ourGestureUntilMs) lastUserTouchMs = atMs;
    }
    long touchedByPerson() { return lastUserTouchMs; }
    boolean draws(int id) { return overlay != null && overlay.owns(id); }
    static Hands currentService() { return current; }
    static Island currentIsland() {
        Hands h = current;
        return h == null ? null : h.island;
    }
    private final Map<Integer, String> activities = new java.util.concurrent.ConcurrentHashMap<>();
    private volatile long recordingChange;
    private volatile long passwordFocusAt = -240;

    static long recordingGestureDelay() {
        Hands h = current;
        return h == null ? 0 : Math.max(0,h.ourGestureUntilMs - android.os.SystemClock.uptimeMillis());
    }

    static long recordingChange() {
        Hands h = current;
        return h == null ? -1 : h.recordingChange;
    }

    static String recordingHold(RecordingPrivacy privacy) {
        Hands h = current;
        if (h == null || h.locked() || Recording.consentOpen) return RecordingPrivacy.UNKNOWN;
        try {
            List<AccessibilityWindowInfo> windows = h.getWindows();
            AccessibilityWindowInfo front = h.activeWindow(windows);
            AccessibilityNodeInfo focus = h.findFocus(AccessibilityNodeInfo.FOCUS_INPUT);
            if (focus != null && Screen.password(focus)) return "password:" + focus.getWindowId();
            if (front == null) return RecordingPrivacy.UNKNOWN;
            String hold = h.windowRecordingHold(front,privacy);
            if (hold != null && !hold.isEmpty()) return hold;
            for (AccessibilityWindowInfo w : windows) {
                if (w.getType() != AccessibilityWindowInfo.TYPE_APPLICATION || w.getId() == front.getId()) continue;
                String other = h.windowRecordingHold(w,privacy);
                if (other != null && !other.isEmpty()) return other;
                if (other != null) hold = other;
            }
            if (focus == null && android.os.SystemClock.uptimeMillis() < h.passwordFocusAt + 240)
                return RecordingPrivacy.UNKNOWN;
            return hold;
        } catch (RuntimeException unknown) { return RecordingPrivacy.UNKNOWN; }
    }

    private String windowRecordingHold(AccessibilityWindowInfo w, RecordingPrivacy privacy) {
        int id = w.getId();
        if (id == secure) return "secure:" + id;
        String pkg = windowPackage(w);
        if (pkg == null) return RecordingPrivacy.UNKNOWN;
        if (!allowed(pkg,activities.get(id),w)) return "window:" + id;
        return switch (privacy.app(pkg,() -> frontLabel(pkg))) {
            case ALLOWED -> null;
            case BLOCKED -> "keep-out:" + pkg;
            case PENDING -> RecordingPrivacy.UNKNOWN;
        };
    }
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
    private Overlay overlay;
    PhoneTriggers triggers;
    WindowWatch windowWatch;
    private volatile int secure = -1;
    int secureWindow() { return secure; }
    String activityOf(int id) { return activities.getOrDefault(id, ""); }
    static void overlay(String json) {
        Hands h = current;
        if (h != null && h.overlay != null && enabled(h)) h.getMainExecutor().execute(() -> h.overlay.handle(json));
    }
    static void sampleLook() {
        Hands h = current;
        if (h != null && h.overlay != null && enabled(h)) h.getMainExecutor().execute(() -> h.overlay.sample());
    }
    static void clearOverlay() {
        Hands h = current;
        if (h != null && h.overlay != null) h.getMainExecutor().execute(() -> h.overlay.clear());
    }
    void hideOverlayForShot(boolean hide) {
        Overlay o = overlay;
        if (o == null) return;
        if (android.os.Looper.myLooper() == getMainLooper()) { o.setHiddenForShot(hide); return; }
        java.util.concurrent.CompletableFuture<Boolean> done = new java.util.concurrent.CompletableFuture<>();
        getMainExecutor().execute(() -> {
            o.setHiddenForShot(hide);
            done.complete(true);
        });
        try { done.get(1, java.util.concurrent.TimeUnit.SECONDS); }
        catch (Exception ignored) {}
    }
    static boolean connected() { return current != null; }
    static boolean enabled(android.content.Context c) {
        String list = Settings.Secure.getString(c.getContentResolver(),Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES);
        ComponentName us = new ComponentName(c,Hands.class);
        if (list != null) for (String item : list.split(":")) if (us.equals(ComponentName.unflattenFromString(item))) return true;
        return false;
    }

    private final android.content.BroadcastReceiver locks = new android.content.BroadcastReceiver() {
        @Override public void onReceive(android.content.Context c, Intent intent) {
            Session s = Session.get(c);
            boolean off = Intent.ACTION_SCREEN_OFF.equals(intent.getAction()) || s.locked();
            if (s.running() && s.job.bridge != null) s.job.bridge.changed();
            if (off) {
                if (s.running() && s.job.bridge != null) s.job.bridge.endGame();
                s.stopRecording();
                s.learnWatch.abort();
                if (s.dictating) s.stop();
                s.lastEdit = "";
                s.voice.quiet();
                if (!s.running()) s.closeLive();
                s.laterChanged();
                s.dismiss();
                s.typing = false;
                island.clear();
                if (overlay != null) overlay.clear();
                if (s.work != null) s.work.update();
            } else {
                if (s.turn.pending != 0) s.ask();
                else s.voice.listen();
                s.laterChanged();
                s.draw();
            }
        }
    };

    void protectedWindow(int id) {
        getMainExecutor().execute(() -> {
            if (current != this) return;
            secure = id;
            recordingChange++;
            refresh();
        });
    }

    // The island hides while the system asks about recording; no window event has to follow its end.
    static void lookAgain() {
        Hands h = current;
        if (h != null) h.getMainExecutor().execute(h::refresh);
    }

    private void refresh() {
        if (current != this) return;
        Session s = Session.get(this);
        boolean hidden = false;
        try {
            AccessibilityWindowInfo w = activeWindow();
            if (w != null) {
                int id = w.getId();
                String pkg = windowPackage(w);
                hidden = id == secure || pkg != null && !pkg.equals(getPackageName())
                    && !allowed(pkg,activities.get(id),w);
            }
        } catch (RuntimeException unavailable) { hidden = true; }
        island.hidden = hidden;
        if (hidden && overlay != null) overlay.clear();
        show(s);
    }

    void avoid(Rect area) throws Exception {
        Island i = island;
        if (i == null || !i.overlaps(area)) return;
        java.util.concurrent.CompletableFuture<Boolean> moved = new java.util.concurrent.CompletableFuture<>();
        getMainExecutor().execute(() -> {
            i.aside();
            moved.complete(true);
        });
        moved.get(1,java.util.concurrent.TimeUnit.SECONDS);
    }

    @Override protected void onServiceConnected() {
        current = this;
        island = new Island(this);
        overlay = new Overlay(this);
        triggers = new PhoneTriggers(this);
        windowWatch = new WindowWatch(this);
        triggers.reload();
        windowWatch.reload();
        syncWatch();
        android.content.IntentFilter filter = new android.content.IntentFilter(Intent.ACTION_SCREEN_OFF);
        filter.addAction(Intent.ACTION_USER_PRESENT);
        filter.addAction(Intent.ACTION_SCREEN_ON);
        registerReceiver(locks,filter);
        Session s = Session.get(this);
        s.draw();
        s.linkedReady();
        refresh();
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

    void syncWatch() {
        Session s = Session.get(this);
        boolean need = s.recording != null || s.running()
            || s.learnWatch.recording()
            || (windowWatch != null && windowWatch.active());
        watch(need);
    }

    static void idle() {
        Hands service = current;
        if (service != null) {
            synchronized (service) {
                service.front = null;
                service.syncWatch();
            }
            if (service.overlay != null) service.getMainExecutor().execute(() -> service.overlay.clear());
        }
    }

    static void watchRecording(boolean running) {
        Hands service = current;
        if (service != null) service.watch(running || Session.get(service).running() || Session.get(service).learnWatch.recording()
            || (service.windowWatch != null && service.windowWatch.active()));
    }

    static void reloadTriggers() {
        Hands h = current;
        if (h != null) h.getMainExecutor().execute(() -> {
            if (h.triggers != null) h.triggers.reload();
            if (h.windowWatch != null) h.windowWatch.reload();
            h.syncWatch();
        });
    }

    static void show(Session s) {
        Hands h = current;
        if (h != null && h.island != null) h.island.show(s);
    }

    static void level(float value) {
        Hands h = current;
        if (h != null && h.island != null) h.island.level(value);
    }

    @Override public void onConfigurationChanged(android.content.res.Configuration config) {
        super.onConfigurationChanged(config);
        front = null;
        if (island != null) {
            island.clear();
            island = new Island(this);
            refresh();
        }
    }

    @Override public void onInterrupt() { front = null; }
    private void disconnect() {
        if (current != this) return;
        current = null;
        if (triggers != null) triggers.stop();
        if (windowWatch != null) windowWatch.stop();
        if (overlay != null) overlay.clear();
        if (island != null) { unregisterReceiver(locks); island.clear(); }
        Session session = Session.get(this);
        session.end();
        if (session.screen == null) session.stopLinks();
        front = null;
        watching = false;
    }

    @Override public boolean onUnbind(Intent intent) {
        disconnect();
        return super.onUnbind(intent);
    }

    @Override public void onDestroy() {
        disconnect();
        super.onDestroy();
    }

    @Override public synchronized void onAccessibilityEvent(AccessibilityEvent event) {
        int type = event.getEventType();
        if (island != null && island.owns(event.getWindowId())) return;
        if (overlay != null && overlay.owns(event.getWindowId())) return;
        if (type == AccessibilityEvent.TYPE_VIEW_FOCUSED)
            passwordFocusAt = event.isPassword() ? android.os.SystemClock.uptimeMillis() : -240;
        if (type == AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED || type == AccessibilityEvent.TYPE_WINDOWS_CHANGED
                || type == AccessibilityEvent.TYPE_VIEW_FOCUSED) recordingChange++;
        if (getPackageName().contentEquals(event.getPackageName() == null ? "" : event.getPackageName())) return;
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
                    // The shade, a keyboard or a dialog of the system is not leaving the app.
                    if (triggers != null && triggers.apps() && (launchers().containsKey(p) || p.equals(homePackage()))
                            && allowed(p, activities.get(id), null))
                        triggers.onAppChanged(p, frontLabel(p));
                }
            }
            windowChanges++;
            lastWindowChangeMs = android.os.SystemClock.uptimeMillis();
        } else if (type == AccessibilityEvent.TYPE_WINDOWS_CHANGED) {
            if ((event.getWindowChanges() & AccessibilityEvent.WINDOWS_CHANGE_REMOVED) != 0) {
                int id = event.getWindowId();
                activities.remove(id);
                if (secure == id) secure = -1;
                if (front != null && front.window == id) front = null;
            }
            windowChanges++;
            lastWindowChangeMs = android.os.SystemClock.uptimeMillis();
        }
        if (type == AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED || type == AccessibilityEvent.TYPE_WINDOWS_CHANGED)
            refresh();
        if (windowWatch != null && windowWatch.active() && (type == AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED
                || type == AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED || type == AccessibilityEvent.TYPE_WINDOWS_CHANGED
                || type == AccessibilityEvent.TYPE_VIEW_TEXT_CHANGED)) {
            CharSequence ep = event.getPackageName();
            windowWatch.onScreenEvent(ep == null ? null : ep.toString());
        }
        Session.get(this).learnWatch.onEvent(this, event);
        changes++;
        notifyAll();
    }

    static String windowPackage(AccessibilityWindowInfo w) {
        AccessibilityNodeInfo root = w.getRoot();
        if (root == null) return null;
        CharSequence pkg = root.getPackageName();
        return pkg == null ? null : pkg.toString();
    }

    boolean isSettings(String pkg) { initRoles(); return pkg != null && pkg.equals(settingsPackage); }

    private boolean isShade(AccessibilityWindowInfo w, Rect r) {
        DisplayMetrics dm = getResources().getDisplayMetrics();
        if (r.height() < dm.heightPixels / 2 || r.width() < dm.widthPixels / 2) return false;
        String pkg = windowPackage(w);
        return pkg != null && isSystemUi(pkg);
    }

    // The preview of a new screenshot and the volume panel say they are as large as the screen, but they show something
    // only in a corner or at the side. The shade begins at the top.
    private boolean smallPanel(AccessibilityWindowInfo w) {
        DisplayMetrics dm = getResources().getDisplayMetrics();
        AccessibilityNodeInfo root = w.getRoot();
        Rect shown = new Rect(), one = new Rect();
        java.util.ArrayDeque<AccessibilityNodeInfo> open = new java.util.ArrayDeque<>();
        if (root != null) open.add(root);
        for (int n = 0; !open.isEmpty() && n < 60; n++) {
            AccessibilityNodeInfo node = open.poll();
            boolean says = node.getText() != null || node.getContentDescription() != null || node.isClickable();
            if (says && node != root && node.isVisibleToUser()) { node.getBoundsInScreen(one); shown.union(one); }
            for (int i = 0; i < node.getChildCount(); i++) { AccessibilityNodeInfo c = node.getChild(i); if (c != null) open.add(c); }
        }
        return !shown.isEmpty() && (shown.width() < dm.widthPixels / 2 || shown.top > dm.heightPixels / 2);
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
        return activeWindow(getWindows());
    }

    private AccessibilityWindowInfo activeWindow(List<AccessibilityWindowInfo> list) {
        if (list == null) return null;
        AccessibilityWindowInfo focusedApp = null;
        AccessibilityWindowInfo activeApp = null;
        AccessibilityWindowInfo activeShade = null;
        AccessibilityWindowInfo top = null;
        boolean small = false;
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
                // The list goes from the front to the back.
                if (top == null) top = w;
            } else if (type == AccessibilityWindowInfo.TYPE_SYSTEM) {
                if (activeShade == null && w.isActive() && w.isFocused() && isShade(w, r)) {
                    if (smallPanel(w)) small = true;
                    else activeShade = w;
                }
            }
        }
        if (activeShade != null) return activeShade;
        if (focusedApp != null) return focusedApp;
        // A small panel took the focus: the app behind it is still what the person has before them.
        return activeApp == null && small ? top : activeApp;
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
        if (Recording.consentOpen || !Turn.external(getPackageName(), owner)) return false;
        if (getSystemService(KeyguardManager.class).isKeyguardLocked()) return false;
        initRoles();
        if (blockedPackages.contains(owner)) return false;
        if (activity != null && !activity.isEmpty()) {
            if (blockedActivities.contains(new ComponentName(owner, activity).flattenToString())) return false;
            String low = activity.toLowerCase(Locale.ROOT);
            if (low.contains("accessibility") || low.contains("deviceadmin")
                || low.contains("grantpermission") || low.contains("requestpermission")
                || low.contains("packageinstaller") || low.contains("installpackage")
                || low.contains("biometric") || low.contains("mediaprojection") || low.contains("confirmdevicecredential")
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

    private String homePackage() {
        ResolveInfo home = getPackageManager().resolveActivity(
            new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME), PackageManager.MATCH_DEFAULT_ONLY);
        return home == null ? "" : home.activityInfo.packageName;
    }

    String frontLabel(String pkg) {
        ResolveInfo launcher = launchers().get(pkg);
        return launcher == null ? appLabel(pkg) : launcher.loadLabel(getPackageManager()).toString();
    }

    static JSONObject handle(JSONObject q, BooleanSupplier stopped) throws Exception {
        Hands service = current;
        if (service == null) return new JSONObject().put("error", "service");
        if (!service.watching) synchronized (service) {
            if (!stopped.getAsBoolean()) service.watch(true);
        }
        return service.dispatch(q,stopped);
    }

    boolean locked() {
        return !getSystemService(PowerManager.class).isInteractive()
            || getSystemService(KeyguardManager.class).isKeyguardLocked();
    }

    boolean blocked(BooleanSupplier stopped) {
        return current != this || Recording.consentOpen || locked() || stopped.getAsBoolean();
    }

    private JSONObject dispatch(JSONObject q, BooleanSupplier stopped) throws Exception {
        JSONObject ok = new JSONObject().put("ok", true);
        if (locked()) return new JSONObject().put("error","locked");
        if (blocked(stopped))
            return new JSONObject().put("error","protected");
        long before = changes;
        String op = q.getString("op");
        Intent intent;
        switch (op) {
            case "idle": {
                long touched = lastUserTouchMs;
                long ms = touched == 0 ? 3600000L : Math.max(0L, android.os.SystemClock.uptimeMillis() - touched);
                return ok.put("data", ms);
            }
            case "fact": {
                String kind = q.getString("kind");
                if ("battery".equals(kind)) {
                    android.os.BatteryManager bm = getSystemService(android.os.BatteryManager.class);
                    int pct = bm == null ? -1 : bm.getIntProperty(android.os.BatteryManager.BATTERY_PROPERTY_CAPACITY);
                    return ok.put("data", new JSONObject().put("percent", pct));
                } else if ("disk".equals(kind)) {
                    android.os.StatFs fs = new android.os.StatFs(android.os.Environment.getDataDirectory().getPath());
                    return ok.put("data", new JSONObject().put("free_kb", fs.getAvailableBytes() / 1024L));
                } else if ("memory".equals(kind)) {
                    android.app.ActivityManager am = getSystemService(android.app.ActivityManager.class);
                    if (am == null) return new JSONObject().put("error", "unavailable");
                    android.app.ActivityManager.MemoryInfo mi = new android.app.ActivityManager.MemoryInfo();
                    am.getMemoryInfo(mi);
                    return ok.put("data", new JSONObject()
                        .put("avail_mb", mi.availMem / (1024L * 1024L))
                        .put("total_mb", mi.totalMem / (1024L * 1024L)));
                } else if ("clipboard".equals(kind)) {
                    Session s = Session.get(this);
                    boolean focused = (s.screen != null && s.screen.hasWindowFocus())
                        || (island != null && island.hasFocus());
                    if (!focused) return ok.put("data", new JSONObject().put("blocked", true));
                    android.content.ClipboardManager cm = getSystemService(android.content.ClipboardManager.class);
                    String text = "";
                    if (cm != null && cm.hasPrimaryClip()) {
                        android.content.ClipData clip = cm.getPrimaryClip();
                        if (clip != null && clip.getItemCount() > 0 && clip.getItemAt(0).getText() != null)
                            text = clip.getItemAt(0).getText().toString();
                    }
                    return ok.put("data", new JSONObject().put("text", text));
                }
                return new JSONObject().put("error", "unavailable");
            }
            case "selection":
            case "focused_text":
            case "focused_select":
            case "focused_replace":
                return FocusedField.handle(this, q, () -> blocked(stopped));
            case "setting":
            case "setting_right":
            case "setting_right_check":
                return PhoneSettings.handle(this, q, () -> blocked(stopped));
            case "resume_get":
            case "resume_pick":
            case "pick_file":
                return ResumeFile.handle(this, q, () -> blocked(stopped));
            case "fetch": {
                return fetchPage(q, stopped, null);
            }
            case "front": {
                Screen f = resolveFront(stopped);
                if (f == null || !allowed(f.owner, f.activity, null)) return new JSONObject().put("error", "protected");
                String label = frontLabel(f.owner);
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
            case "quit": {
                String pkg = q.getString("package");
                if (!launchers().containsKey(pkg) || !allowed(pkg,"",null)) return new JSONObject().put("error","protected");
                return ok.put("data",Recents.quit(this,pkg,q.getString("label"),homePackage(),() -> blocked(stopped)));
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
            case "timer":
                int seconds = q.getInt("seconds");
                if (seconds < 1 || seconds > 86400) return new JSONObject().put("error","failed");
                intent = new Intent(AlarmClock.ACTION_SET_TIMER).putExtra(AlarmClock.EXTRA_LENGTH, seconds)
                    .putExtra(AlarmClock.EXTRA_SKIP_UI, false);
                break;
            case "dial": intent = new Intent(Intent.ACTION_DIAL, Uri.fromParts("tel", q.getString("number"), null)); break;
            case "map": intent = new Intent(Intent.ACTION_VIEW, Uri.parse("geo:0,0?q=" + Uri.encode(q.getString("place")))); break;
            case "dialer": intent = new Intent(Intent.ACTION_DIAL); break;
            case "messages": intent = new Intent(Intent.ACTION_SENDTO, Uri.parse("smsto:")); break;
            case "drafttext":
                String number = q.getString("number");
                if (!number.matches("[+]?[0-9]{3,15}")) return new JSONObject().put("error","failed");
                intent = new Intent(Intent.ACTION_SENDTO, Uri.fromParts("smsto", number, null))
                    .putExtra("sms_body", q.getString("text"));
                break;
            case "calendar":
                intent = new Intent(Intent.ACTION_VIEW, ContentUris.withAppendedId(
                    CalendarContract.CONTENT_URI.buildUpon().appendPath("time").build(), System.currentTimeMillis()));
                break;
            case "event": intent = new Intent(Intent.ACTION_INSERT, CalendarContract.Events.CONTENT_URI); break;
            case "camera": intent = new Intent(MediaStore.INTENT_ACTION_STILL_IMAGE_CAMERA); break;
            case "photos": intent = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_APP_GALLERY); break;
            case "files": intent = picker("*/*"); break;
            case "internet": intent = new Intent(Settings.Panel.ACTION_INTERNET_CONNECTIVITY); break;
            case "wifi": intent = new Intent(Settings.ACTION_WIFI_SETTINGS); break;
            case "bluetooth": intent = new Intent(Settings.ACTION_BLUETOOTH_SETTINGS); break;
            case "display": intent = new Intent(Settings.ACTION_DISPLAY_SETTINGS); break;
            case "battery": intent = new Intent(Intent.ACTION_POWER_USAGE_SUMMARY); break;
            case "sound": intent = new Intent(Settings.ACTION_SOUND_SETTINGS); break;
            case "appsettings": intent = new Intent(Settings.ACTION_APPLICATION_SETTINGS); break;
            case "location": intent = new Intent(Settings.ACTION_LOCATION_SOURCE_SETTINGS); break;
            case "storage": intent = new Intent(Settings.ACTION_INTERNAL_STORAGE_SETTINGS); break;
            case "volume": intent = new Intent(Settings.Panel.ACTION_VOLUME); break;
            case "share":
                intent = Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain")
                        .putExtra(Intent.EXTRA_TEXT, q.getString("text")), null);
                break;
            case "home": return global(q, GLOBAL_ACTION_HOME, before, stopped);
            case "back": return global(q, GLOBAL_ACTION_BACK, before, stopped);
            case "recents": return global(q, GLOBAL_ACTION_RECENTS, before, stopped);
            case "notifications": return global(q, GLOBAL_ACTION_NOTIFICATIONS, before, stopped);
            case "quicksettings": return global(q, GLOBAL_ACTION_QUICK_SETTINGS, before, stopped);
            case "splitscreen": return global(q, GLOBAL_ACTION_TOGGLE_SPLIT_SCREEN, before, stopped);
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
        try { systemWindowType(q, stopped); }
        catch (SecurityException denied) { return new JSONObject().put("error","protected"); }
        catch (IllegalStateException changed) { return new JSONObject().put("error","stale"); }
        try {
            try { startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)); }
            catch (ActivityNotFoundException missing) {
                if (!"photos".equals(op)) throw missing;
                if (blocked(stopped)) return new JSONObject().put("error","protected");
                startActivity(picker("image/*").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            }
        }
        catch (ActivityNotFoundException missing) { return new JSONObject().put("error","unavailable"); }
        catch (SecurityException denied) { return new JSONObject().put("error","protected"); }
        changed(before, stopped);
        return ok;
    }

    private static boolean isPrivateV4(int b0, int b1, int b2, int b3) {
        if (b0 == 0 || b0 == 10 || b0 == 127 || b0 >= 224) return true;
        if (b0 == 100 && (b1 & 0xC0) == 64) return true;
        if (b0 == 169 && b1 == 254) return true;
        if (b0 == 172 && (b1 & 0xF0) == 16) return true;
        if (b0 == 192 && b1 == 168) return true;
        return false;
    }

    static boolean isPrivateAddress(java.net.InetAddress addr) {
        if (addr == null || addr.isAnyLocalAddress() || addr.isLoopbackAddress()
            || addr.isLinkLocalAddress() || addr.isSiteLocalAddress() || addr.isMulticastAddress())
            return true;
        byte[] b = addr.getAddress();
        if (b.length == 4) {
            return isPrivateV4(b[0] & 0xFF, b[1] & 0xFF, b[2] & 0xFF, b[3] & 0xFF);
        }
        if (b.length == 16) {
            int b0 = b[0] & 0xFF, b1 = b[1] & 0xFF, b2 = b[2] & 0xFF, b3 = b[3] & 0xFF;
            // fc00::/7 (unique local) and fe80::/10 (link-local)
            if ((b0 & 0xFE) == 0xFC) return true;
            if (b0 == 0xFE && (b1 & 0xC0) == 0x80) return true;
            // ::ffff:0:0/96 (IPv4-mapped) or ::/96 (IPv4-compatible)
            boolean zero0to7 = (b0 | b1 | b2 | b3 | (b[4] & 0xFF) | (b[5] & 0xFF) | (b[6] & 0xFF) | (b[7] & 0xFF)) == 0;
            int b8 = b[8] & 0xFF, b9 = b[9] & 0xFF, b10 = b[10] & 0xFF, b11 = b[11] & 0xFF;
            if (zero0to7 && b8 == 0 && b9 == 0 && ((b10 == 0 && b11 == 0) || (b10 == 0xFF && b11 == 0xFF))) {
                return isPrivateV4(b[12] & 0xFF, b[13] & 0xFF, b[14] & 0xFF, b[15] & 0xFF);
            }
            // ::ffff:0:0:0/96 (IPv4-translated)
            if (zero0to7 && b8 == 0xFF && b9 == 0xFF && b10 == 0 && b11 == 0) {
                return isPrivateV4(b[12] & 0xFF, b[13] & 0xFF, b[14] & 0xFF, b[15] & 0xFF);
            }
            // 64:ff9b::/96 (NAT64 well-known) and 64:ff9b:1::/48 (NAT64 local)
            if (b0 == 0x00 && b1 == 0x64 && b2 == 0xFF && b3 == 0x9B) {
                if ((b[4] & 0xFF) == 0 && (b[5] & 0xFF) == 1) return true;
                if (((b[4] & 0xFF) | (b[5] & 0xFF) | (b[6] & 0xFF) | (b[7] & 0xFF) | b8 | b9 | b10 | b11) == 0) {
                    return isPrivateV4(b[12] & 0xFF, b[13] & 0xFF, b[14] & 0xFF, b[15] & 0xFF);
                }
            }
            // 2002::/16 (6to4)
            if (b0 == 0x20 && b1 == 0x02) {
                return isPrivateV4(b2, b3, b[4] & 0xFF, b[5] & 0xFF);
            }
            // 2001:0000::/32 (Teredo: inverted IPv4 in last 4 bytes)
            if (b0 == 0x20 && b1 == 0x01 && b2 == 0x00 && b3 == 0x00) {
                return isPrivateV4((~b[12]) & 0xFF, (~b[13]) & 0xFF, (~b[14]) & 0xFF, (~b[15]) & 0xFF);
            }
        }
        return false;
    }

    static JSONObject fetchPage(JSONObject q, BooleanSupplier stopped,
            java.util.function.Consumer<java.net.HttpURLConnection> onConnect) throws Exception {
        String url = q.getString("url");
        int timeMs = Math.max(1000, Math.min(15000, q.optInt("time_ms", 6000)));
        boolean noRedirect = q.optBoolean("no_redirect", false);
        long deadline = android.os.SystemClock.uptimeMillis() + timeMs;
        android.os.Handler timer = new android.os.Handler(android.os.Looper.getMainLooper());
        for (int hops = 0; hops < 6; hops++) {
            long left = deadline - android.os.SystemClock.uptimeMillis();
            if (left <= 0 || stopped.getAsBoolean()) return new JSONObject().put("error", "failed");
            Uri uri = Uri.parse(url);
            String host = uri.getHost();
            if (!"https".equals(uri.getScheme()) || host == null || host.isEmpty())
                return new JSONObject().put("error", "protected");
            java.net.InetAddress[] addrs = java.net.InetAddress.getAllByName(host);
            if (addrs == null || addrs.length == 0) return new JSONObject().put("error", "failed");
            for (java.net.InetAddress addr : addrs) {
                if (isPrivateAddress(addr)) return new JSONObject().put("error", "protected");
            }
            left = deadline - android.os.SystemClock.uptimeMillis();
            if (left <= 0 || stopped.getAsBoolean()) return new JSONObject().put("error", "failed");
            java.net.HttpURLConnection conn = (java.net.HttpURLConnection) new java.net.URL(url).openConnection();
            conn.setInstanceFollowRedirects(false);
            conn.setConnectTimeout((int) Math.min(3000L, left));
            conn.setReadTimeout((int) left);
            conn.setRequestProperty("User-Agent", "Openfall/0.3");
            if (onConnect != null) onConnect.accept(conn);
            Runnable cut = () -> new Thread(conn::disconnect).start();
            timer.postDelayed(cut, left);
            try {
                if (stopped.getAsBoolean()) return new JSONObject().put("error", "failed");
                int code = conn.getResponseCode();
                if (code >= 300 && code < 400) {
                    String loc = conn.getHeaderField("Location");
                    if (noRedirect || loc == null || loc.isEmpty()) return new JSONObject().put("error", "failed");
                    url = new java.net.URL(new java.net.URL(url), loc).toString();
                    continue;
                }
                if (code != 200) return new JSONObject().put("error", "failed");
                String kind = conn.getContentType();
                String low = kind == null ? "" : kind.toLowerCase(Locale.ROOT);
                if (!low.isEmpty() && !low.startsWith("text/") && !low.contains("json") && !low.contains("xml"))
                    return new JSONObject().put("error", "failed");
                java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
                try (java.io.InputStream in = conn.getInputStream()) {
                    byte[] buf = new byte[4096];
                    int n;
                    while ((n = in.read(buf)) != -1) {
                        if (stopped.getAsBoolean() || android.os.SystemClock.uptimeMillis() >= deadline)
                            return new JSONObject().put("error", "failed");
                        int keep = Math.min(n, 2 * 1024 * 1024 - out.size());
                        if (keep > 0) out.write(buf, 0, keep);
                        if (out.size() >= 2 * 1024 * 1024) break;
                    }
                }
                return new JSONObject().put("ok", true).put("data",
                    new JSONObject().put("url", url).put("body", out.toString("UTF-8")));
            } finally {
                timer.removeCallbacks(cut);
                if (onConnect != null) onConnect.accept(null);
                conn.disconnect();
            }
        }
        return new JSONObject().put("error", "failed");
    }

    private static Intent picker(String type) {
        return new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(type);
    }

    private int systemWindowType(JSONObject q, BooleanSupplier stopped) throws Exception {
        if (blocked(stopped)) throw new SecurityException();
        if (!q.has("ticket")) return -1;
        Screen screen = front;
        if (screen == null) throw new IllegalStateException();
        int type = screen.useTicket(q);
        if (blocked(stopped)) throw new SecurityException();
        return type;
    }

    private JSONObject global(JSONObject q, int action, long before, BooleanSupplier stopped) throws Exception {
        int type;
        try { type = systemWindowType(q, stopped); }
        catch (SecurityException denied) { return new JSONObject().put("error","protected"); }
        catch (IllegalStateException changed) { return new JSONObject().put("error","stale"); }
        // Dismiss the verified shade directly, without injecting Back into the app underneath.
        if (action == GLOBAL_ACTION_BACK && type == AccessibilityWindowInfo.TYPE_SYSTEM && Build.VERSION.SDK_INT >= 31)
            action = GLOBAL_ACTION_DISMISS_NOTIFICATION_SHADE;
        if (!performGlobalAction(action))
            return new JSONObject().put("error",action == GLOBAL_ACTION_TOGGLE_SPLIT_SCREEN ? "split" : "failed");
        return new JSONObject().put("ok",true).put("data",changed(before,stopped));
    }
}
