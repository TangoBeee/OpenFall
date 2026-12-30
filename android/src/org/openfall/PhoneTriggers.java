package org.openfall;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.net.ConnectivityManager;
import android.net.Network;
import android.os.BatteryManager;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.view.accessibility.AccessibilityWindowInfo;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import org.json.JSONArray;
import org.json.JSONObject;

// Runs stored event triggers from later.json inside the existing accessibility service.
// Everything comes from the system by itself: nothing is polled, and nothing runs while nothing is waited for.
final class PhoneTriggers {
    static final class Trigger {
        final long id;
        final String kind;
        final String name;
        final String suffix;
        final String text;
        final boolean remind;

        Trigger(long id, String kind, String name, String suffix, String text, boolean remind) {
            this.id = id;
            this.kind = kind;
            this.name = name;
            this.suffix = suffix;
            this.text = text;
            this.remind = remind;
        }
    }

    private final Hands service;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private volatile List<Trigger> active = new ArrayList<>();
    private final Map<Long, Boolean> belowArmed = new HashMap<>();
    private boolean powerRegistered, netRegistered, apps;
    private Boolean up;
    private String lastPkg = "";
    private String lastLabel = "";

    private final BroadcastReceiver powerReceiver = new BroadcastReceiver() {
        @Override public void onReceive(Context c, Intent intent) {
            if (intent == null) return;
            String action = intent.getAction();
            if (Intent.ACTION_POWER_CONNECTED.equals(action)) {
                fireKind("power");
            } else if (Intent.ACTION_POWER_DISCONNECTED.equals(action)) {
                fireKind("battery");
            } else if (Intent.ACTION_BATTERY_CHANGED.equals(action)) {
                int level = intent.getIntExtra(BatteryManager.EXTRA_LEVEL, -1);
                int scale = intent.getIntExtra(BatteryManager.EXTRA_SCALE, -1);
                if (level >= 0 && scale > 0) {
                    int pct = (level * 100) / scale;
                    onBatteryPercent(pct);
                }
            }
        }
    };

    private final ConnectivityManager.NetworkCallback net = new ConnectivityManager.NetworkCallback() {
        @Override public void onAvailable(Network n) { handler.post(() -> online(true)); }
        @Override public void onLost(Network n) { handler.post(() -> online(false)); }
    };

    private void online(boolean now) {
        if (!netRegistered) return;
        Boolean was = up;
        up = now;
        if (was != null && was != now) fireKind(now ? "online" : "offline");
    }

    PhoneTriggers(Hands service) {
        this.service = service;
    }

    void reload() {
        List<Trigger> parsed = readTriggers(new File(service.getFilesDir(), "later.json"));
        active = parsed;
        boolean needPower = false;
        boolean needBattery = false;
        boolean needNet = false, needApps = false;
        for (Trigger t : parsed) {
            if ("power".equals(t.kind) || "battery".equals(t.kind)) needPower = true;
            else if ("battery_low".equals(t.kind)) needBattery = true;
            else if ("online".equals(t.kind) || "offline".equals(t.kind)) needNet = true;
            else if ("open".equals(t.kind) || "quit".equals(t.kind)) needApps = true;
        }
        updatePowerReceiver(needPower || needBattery, needBattery);
        updateNet(needNet);
        if (needApps && !apps) {
            // The app that is open already was not opened now.
            AccessibilityWindowInfo w = service.activeWindow();
            String pkg = w == null ? null : Hands.windowPackage(w);
            lastPkg = pkg == null ? "" : pkg;
            lastLabel = pkg == null ? "" : service.frontLabel(pkg);
        }
        apps = needApps;
        java.util.Set<Long> keep = new java.util.HashSet<>();
        for (Trigger t : parsed) keep.add(t.id);
        belowArmed.keySet().retainAll(keep);
    }

    void stop() {
        updatePowerReceiver(false, false);
        updateNet(false);
        apps = false;
        active = new ArrayList<>();
        belowArmed.clear();
    }

    static List<Trigger> readTriggers(File file) {
        List<Trigger> out = new ArrayList<>();
        if (!file.isFile()) return out;
        try {
            ByteArrayOutputStream buf = new ByteArrayOutputStream();
            try (FileInputStream in = new FileInputStream(file)) {
                byte[] tmp = new byte[4096];
                for (int n; (n = in.read(tmp)) != -1;) {
                    if (buf.size() + n > 512 * 1024) return out;
                    buf.write(tmp, 0, n);
                }
            }
            JSONArray arr = new JSONArray(new String(buf.toByteArray(), StandardCharsets.UTF_8));
            for (int i = 0; i < arr.length(); i++) {
                JSONObject item = arr.optJSONObject(i);
                if (item == null || item.optBoolean("paused", false)) continue;
                JSONObject ev = item.optJSONObject("event");
                if (ev == null) continue;
                String kind = ev.optString("kind", "");
                if (kind.isEmpty() || "window".equals(kind)) continue;
                out.add(new Trigger(
                    item.optLong("id", 0),
                    kind,
                    ev.optString("name", ""),
                    ev.optString("suffix", ""),
                    item.optString("text", ""),
                    item.optBoolean("remind", false)
                ));
            }
        } catch (Exception ignored) {}
        return out;
    }

    private void updatePowerReceiver(boolean want, boolean includeBattery) {
        if (powerRegistered) {
            try { service.unregisterReceiver(powerReceiver); } catch (RuntimeException ignored) {}
            powerRegistered = false;
        }
        if (!want) return;
        IntentFilter filter = new IntentFilter();
        filter.addAction(Intent.ACTION_POWER_CONNECTED);
        filter.addAction(Intent.ACTION_POWER_DISCONNECTED);
        if (includeBattery) filter.addAction(Intent.ACTION_BATTERY_CHANGED);
        try {
            if (Build.VERSION.SDK_INT >= 33) {
                service.registerReceiver(powerReceiver, filter, Context.RECEIVER_NOT_EXPORTED);
            } else {
                service.registerReceiver(powerReceiver, filter);
            }
            powerRegistered = true;
        } catch (RuntimeException ignored) {}
    }

    private void updateNet(boolean want) {
        if (netRegistered == want) return;
        ConnectivityManager cm = service.getSystemService(ConnectivityManager.class);
        if (cm == null) return;
        try {
            if (want) {
                up = cm.getActiveNetwork() != null;
                cm.registerDefaultNetworkCallback(net);
            } else cm.unregisterNetworkCallback(net);
            netRegistered = want;
        } catch (RuntimeException unavailable) { }
    }

    // Label lookups are only worth it while an app is waited for.
    boolean apps() { return apps; }

    void onAppChanged(String pkg, String label) {
        if (pkg == null || pkg.isEmpty() || pkg.equals(lastPkg)) return;
        String prevPkg = lastPkg;
        String prevLabel = lastLabel;
        lastPkg = pkg;
        lastLabel = label == null ? "" : label;
        List<Trigger> list = active;
        if (list.isEmpty()) return;
        for (Trigger t : list) {
            if ("open".equals(t.kind) && matchesApp(t.name, pkg, lastLabel)) {
                fire(t.id);
            } else if ("quit".equals(t.kind) && !prevPkg.isEmpty() && matchesApp(t.name, prevPkg, prevLabel)) {
                fire(t.id);
            }
        }
    }

    static boolean matchesApp(String target, String pkg, String label) {
        if (target == null || target.isEmpty()) return false;
        String want = target.trim().toLowerCase(Locale.ROOT);
        if (label != null && !label.isEmpty() && label.trim().toLowerCase(Locale.ROOT).equals(want)) return true;
        return pkg != null && pkg.trim().toLowerCase(Locale.ROOT).equals(want);
    }

    List<Long> onBatteryPercent(int pct) {
        List<Long> fired = new ArrayList<>();
        if (pct < 0 || pct > 100) return fired;
        for (Trigger t : active) {
            if (!"battery_low".equals(t.kind)) continue;
            int threshold;
            try { threshold = Integer.parseInt(t.name.trim()); }
            catch (NumberFormatException bad) { continue; }
            Boolean known = belowArmed.get(t.id);
            if (known == null) { belowArmed.put(t.id, pct < threshold); continue; }
            boolean wasBelow = known;
            if (pct < threshold && !wasBelow) {
                belowArmed.put(t.id, true);
                fired.add(t.id);
                fire(t.id);
            } else if (pct >= threshold + 2 && wasBelow) {
                belowArmed.put(t.id, false);
            }
        }
        return fired;
    }

    private void fireKind(String kind) {
        for (Trigger t : active) {
            if (kind.equals(t.kind)) fire(t.id);
        }
    }

    private void fire(long id) {
        if (id <= 0) return;
        new Thread(() -> {
            try {
                Session s = Session.get(service);
                String raw = s.setting("later", "event", Long.toString(id));
                if (raw.isEmpty()) return;
                JSONObject task = new JSONObject(raw);
                s.ui.post(() -> s.deliverTrigger(task));
            } catch (Exception ignored) {}
        }).start();
    }
}
