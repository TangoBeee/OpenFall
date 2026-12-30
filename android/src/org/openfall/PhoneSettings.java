package org.openfall;

import android.accessibilityservice.AccessibilityService;
import android.app.NotificationManager;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.res.Configuration;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraManager;
import android.media.AudioManager;
import android.net.Uri;
import android.os.SystemClock;
import android.provider.Settings;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityWindowInfo;
import java.util.Locale;
import java.util.function.BooleanSupplier;
import org.json.JSONObject;

final class PhoneSettings {
    private static JSONObject ok(Object data) throws Exception {
        return new JSONObject().put("ok", true).put("data", data);
    }

    private static JSONObject error(String reason) throws Exception {
        return new JSONObject().put("error", reason);
    }

    static boolean matchesLabel(String text, String[] keywords) {
        if (text == null) return false;
        String clean = text.trim().toLowerCase(Locale.ROOT).replace('’', '\'');
        for (String kw : keywords) {
            if (clean.equals(kw)) return true;
        }
        return false;
    }

    private static String textOf(CharSequence cs) { return cs == null ? "" : cs.toString(); }

    static JSONObject handle(Hands service, JSONObject q, BooleanSupplier stopped) throws Exception {
        if (stopped.getAsBoolean()) return error("protected");
        String op = q.getString("op");
        if ("setting_right_check".equals(op)) {
            String right = q.getString("right");
            if ("write_settings".equals(right)) return ok(Settings.System.canWrite(service));
            if ("dnd_access".equals(right)) {
                NotificationManager nm = service.getSystemService(NotificationManager.class);
                return ok(nm != null && nm.isNotificationPolicyAccessGranted());
            }
            return error("unavailable");
        }
        if ("setting_right".equals(op)) {
            String right = q.getString("right");
            Intent intent;
            if ("write_settings".equals(right)) {
                intent = new Intent(Settings.ACTION_MANAGE_WRITE_SETTINGS,
                    Uri.parse("package:" + service.getPackageName()));
            } else if ("dnd_access".equals(right)) {
                intent = new Intent(Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS);
            } else {
                return error("unavailable");
            }
            try {
                service.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                return ok(true);
            } catch (ActivityNotFoundException | SecurityException denied) {
                return error("unavailable");
            }
        }
        String key = q.getString("key");
        String value = q.getString("value");
        switch (key) {
            case "volume": return volume(service, value);
            case "brightness": return brightness(service, value);
            case "torch": return torch(service, value);
            case "rotate": return rotate(service, value);
            case "ringer": return ringer(service, value);
            case "media": return media(service, value, stopped);
            case "screenshot": return press(service, AccessibilityService.GLOBAL_ACTION_TAKE_SCREENSHOT);
            case "lock": return press(service, AccessibilityService.GLOBAL_ACTION_LOCK_SCREEN);
            case "power": return press(service, AccessibilityService.GLOBAL_ACTION_POWER_DIALOG);
            case "quiet": return quiet(service, value);
            case "wifi": return togglePanel(service, Settings.ACTION_WIFI_SETTINGS,
                new String[]{"use wi-fi", "wi-fi", "wifi"}, "on".equals(value), stopped);
            case "bluetooth": return togglePanel(service, Settings.ACTION_BLUETOOTH_SETTINGS,
                new String[]{"use bluetooth", "bluetooth"}, "on".equals(value), stopped);
            case "dark":
                if (dark(service) == "on".equals(value)) return ok(new JSONObject().put("confirmed", true));
                return togglePanel(service, Settings.ACTION_DISPLAY_SETTINGS,
                new String[]{"dark theme", "dark mode"}, "on".equals(value), stopped);
            default: return error("unavailable");
        }
    }

    /** What Android itself says: the page with the switch is drawn anew just when it is switched. */
    private static boolean dark(Hands service) {
        return (service.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
    }

    private static JSONObject press(Hands service, int action) throws Exception {
        return service.performGlobalAction(action) ? ok(new JSONObject().put("confirmed", true)) : error("unavailable");
    }

    /** The key of a headset: it reaches whatever plays, or what played last. Nothing is started that did not play. */
    private static JSONObject media(Hands service, String value, BooleanSupplier stopped) throws Exception {
        AudioManager am = service.getSystemService(AudioManager.class);
        if (am == null) return error("unavailable");
        boolean play = "play".equals(value), pause = "pause".equals(value);
        if (!play && !am.isMusicActive()) return ok(new JSONObject().put("silent", true));
        if (play && am.isMusicActive()) return ok(new JSONObject().put("confirmed", true));
        int key = play ? KeyEvent.KEYCODE_MEDIA_PLAY : pause ? KeyEvent.KEYCODE_MEDIA_PAUSE
            : "next".equals(value) ? KeyEvent.KEYCODE_MEDIA_NEXT : KeyEvent.KEYCODE_MEDIA_PREVIOUS;
        am.dispatchMediaKeyEvent(new KeyEvent(KeyEvent.ACTION_DOWN, key));
        am.dispatchMediaKeyEvent(new KeyEvent(KeyEvent.ACTION_UP, key));
        if (!play && !pause) return ok(new JSONObject().put("confirmed", true));
        long end = SystemClock.uptimeMillis() + 2000;
        while (am.isMusicActive() != play && SystemClock.uptimeMillis() < end && !stopped.getAsBoolean()) SystemClock.sleep(50);
        boolean done = am.isMusicActive() == play;
        return ok(play && !done ? new JSONObject().put("silent", true) : new JSONObject().put("confirmed", done));
    }

    private static JSONObject rotate(Hands service, String value) throws Exception {
        if (!Settings.System.canWrite(service)) return ok(new JSONObject().put("need_right", "write_settings"));
        int want = "on".equals(value) ? 1 : 0;
        Settings.System.putInt(service.getContentResolver(), Settings.System.ACCELEROMETER_ROTATION, want);
        return ok(new JSONObject().put("confirmed",
            Settings.System.getInt(service.getContentResolver(), Settings.System.ACCELEROMETER_ROTATION, -1) == want));
    }

    private static JSONObject ringer(Hands service, String value) throws Exception {
        AudioManager am = service.getSystemService(AudioManager.class);
        NotificationManager nm = service.getSystemService(NotificationManager.class);
        if (am == null || nm == null) return error("unavailable");
        int want = "silent".equals(value) ? AudioManager.RINGER_MODE_SILENT
            : "vibrate".equals(value) ? AudioManager.RINGER_MODE_VIBRATE : AudioManager.RINGER_MODE_NORMAL;
        // Into silence and out of it needs the same right as Do Not Disturb.
        if (am.getRingerMode() != want && !nm.isNotificationPolicyAccessGranted()
                && (want == AudioManager.RINGER_MODE_SILENT || am.getRingerMode() == AudioManager.RINGER_MODE_SILENT))
            return ok(new JSONObject().put("need_right", "dnd_access"));
        am.setRingerMode(want);
        long end = SystemClock.uptimeMillis() + 1000;
        while (am.getRingerMode() != want && SystemClock.uptimeMillis() < end) SystemClock.sleep(50);
        return ok(new JSONObject().put("confirmed", am.getRingerMode() == want));
    }

    private static JSONObject volume(Hands service, String value) throws Exception {
        AudioManager am = service.getSystemService(AudioManager.class);
        if (am == null) return error("unavailable");
        int stream = AudioManager.STREAM_MUSIC;
        if (value.startsWith("up ") || value.startsWith("down ")) {
            boolean up = value.startsWith("up ");
            int by, max = am.getStreamMaxVolume(stream);
            try { by = Integer.parseInt(value.substring(value.indexOf(' ') + 1)); }
            catch (NumberFormatException bad) { return error("failed"); }
            if (by < 1 || by > 100 || max <= 0) return error("failed");
            // Phones have some 15 steps: at least one of them, or nothing would be heard.
            int steps = Math.max(1, Math.round(max * by / 100f)), now = am.getStreamVolume(stream);
            int want = Math.max(am.getStreamMinVolume(stream), Math.min(max, up ? now + steps : now - steps));
            if (up) am.adjustStreamVolume(stream, AudioManager.ADJUST_UNMUTE, 0);
            am.setStreamVolume(stream, want, AudioManager.FLAG_SHOW_UI);
            return ok(new JSONObject().put("confirmed", am.getStreamVolume(stream) == want));
        }
        switch (value) {
            case "up":
                am.adjustStreamVolume(stream, AudioManager.ADJUST_RAISE, AudioManager.FLAG_SHOW_UI);
                return ok(new JSONObject().put("confirmed", true));
            case "down":
                am.adjustStreamVolume(stream, AudioManager.ADJUST_LOWER, AudioManager.FLAG_SHOW_UI);
                return ok(new JSONObject().put("confirmed", true));
            case "mute":
                am.adjustStreamVolume(stream, AudioManager.ADJUST_MUTE, AudioManager.FLAG_SHOW_UI);
                return ok(new JSONObject().put("confirmed", true));
            case "unmute":
                am.adjustStreamVolume(stream, AudioManager.ADJUST_UNMUTE, AudioManager.FLAG_SHOW_UI);
                return ok(new JSONObject().put("confirmed", true));
            default:
                int pct;
                try { pct = Integer.parseInt(value); }
                catch (NumberFormatException bad) { return error("failed"); }
                if (pct < 0 || pct > 100) return error("failed");
                int max = am.getStreamMaxVolume(stream);
                if (max <= 0) return error("unavailable");
                int target = Math.round(max * pct / 100f);
                if (pct > 0) am.adjustStreamVolume(stream, AudioManager.ADJUST_UNMUTE, 0);
                am.setStreamVolume(stream, target, AudioManager.FLAG_SHOW_UI);
                boolean ok = am.getStreamVolume(stream) == target;
                return ok(new JSONObject().put("confirmed", ok));
        }
    }

    private static JSONObject brightness(Hands service, String value) throws Exception {
        int pct;
        if ("up".equals(value) || "down".equals(value)) {
            int now = Settings.System.getInt(service.getContentResolver(), Settings.System.SCREEN_BRIGHTNESS, 128);
            pct = Math.max(2, Math.min(100, Math.round(now * 100f / 255f) + ("up".equals(value) ? 20 : -20)));
        } else {
            try { pct = Integer.parseInt(value); }
            catch (NumberFormatException bad) { return error("failed"); }
        }
        if (pct < 1 || pct > 100) return error("failed");
        if (!Settings.System.canWrite(service)) {
            return ok(new JSONObject().put("need_right", "write_settings"));
        }
        int target = Math.max(1, Math.min(255, Math.round(pct * 255f / 100f)));
        Settings.System.putInt(service.getContentResolver(),
            Settings.System.SCREEN_BRIGHTNESS_MODE, Settings.System.SCREEN_BRIGHTNESS_MODE_MANUAL);
        Settings.System.putInt(service.getContentResolver(), Settings.System.SCREEN_BRIGHTNESS, target);
        int got = Settings.System.getInt(service.getContentResolver(), Settings.System.SCREEN_BRIGHTNESS, -1);
        return ok(new JSONObject().put("confirmed", Math.abs(got - target) <= 2));
    }

    private static JSONObject torch(Hands service, String value) throws Exception {
        CameraManager cm = service.getSystemService(CameraManager.class);
        if (cm == null) return error("unavailable");
        String picked = null;
        try {
            for (String id : cm.getCameraIdList()) {
                CameraCharacteristics c = cm.getCameraCharacteristics(id);
                Boolean flash = c.get(CameraCharacteristics.FLASH_INFO_AVAILABLE);
                if (!Boolean.TRUE.equals(flash)) continue;
                picked = id;
                Integer facing = c.get(CameraCharacteristics.LENS_FACING);
                if (facing != null && facing == CameraCharacteristics.LENS_FACING_BACK) break;
            }
            if (picked == null) return error("unavailable");
            cm.setTorchMode(picked, "on".equals(value));
            return ok(new JSONObject().put("confirmed", true));
        } catch (Exception unavailable) {
            return error("unavailable");
        }
    }

    private static JSONObject quiet(Hands service, String value) throws Exception {
        NotificationManager nm = service.getSystemService(NotificationManager.class);
        if (nm == null) return error("unavailable");
        if (!nm.isNotificationPolicyAccessGranted()) {
            return ok(new JSONObject().put("need_right", "dnd_access"));
        }
        int target = "on".equals(value)
            ? NotificationManager.INTERRUPTION_FILTER_PRIORITY
            : NotificationManager.INTERRUPTION_FILTER_ALL;
        nm.setInterruptionFilter(target);
        int got = nm.getCurrentInterruptionFilter();
        boolean confirmed = "on".equals(value)
            ? got != NotificationManager.INTERRUPTION_FILTER_ALL
            : got == NotificationManager.INTERRUPTION_FILTER_ALL;
        return ok(new JSONObject().put("confirmed", confirmed));
    }

    private static final class SwitchPair {
        final AccessibilityNodeInfo toggle;
        final AccessibilityNodeInfo click;
        SwitchPair(AccessibilityNodeInfo toggle, AccessibilityNodeInfo click) {
            this.toggle = toggle;
            this.click = click;
        }
    }

    private static boolean hasLabel(AccessibilityNodeInfo node, String[] keywords, int depth) {
        if (node == null || depth > 5) return false;
        if (matchesLabel(textOf(node.getText()), keywords)
                || matchesLabel(textOf(node.getContentDescription()), keywords)) return true;
        int n = Math.min(node.getChildCount(), 16);
        for (int i = 0; i < n; i++) {
            if (hasLabel(node.getChild(i), keywords, depth + 1)) return true;
        }
        return false;
    }

    private static AccessibilityNodeInfo findCheckable(AccessibilityNodeInfo node, int depth) {
        if (node == null || depth > 5) return null;
        if (node.isVisibleToUser() && node.isEnabled() && node.isCheckable()) return node;
        int n = Math.min(node.getChildCount(), 16);
        for (int i = 0; i < n; i++) {
            AccessibilityNodeInfo found = findCheckable(node.getChild(i), depth + 1);
            if (found != null) return found;
        }
        return null;
    }

    private static SwitchPair findSwitch(AccessibilityNodeInfo node, String[] keywords, int depth) {
        if (node == null || depth > 24) return null;
        if (node.isVisibleToUser() && node.isEnabled()) {
            if (node.isCheckable() && (matchesLabel(textOf(node.getText()), keywords)
                    || matchesLabel(textOf(node.getContentDescription()), keywords))) {
                return new SwitchPair(node, node);
            }
            if (node.isClickable() && hasLabel(node, keywords, 0)) {
                AccessibilityNodeInfo sw = findCheckable(node, 0);
                if (sw != null) return new SwitchPair(sw, sw.isClickable() ? sw : node);
            }
        }
        int n = Math.min(node.getChildCount(), 40);
        for (int i = 0; i < n; i++) {
            SwitchPair found = findSwitch(node.getChild(i), keywords, depth + 1);
            if (found != null) return found;
        }
        return null;
    }

    private static AccessibilityNodeInfo findScrollable(AccessibilityNodeInfo node, int depth) {
        if (node == null || depth > 16) return null;
        if (node.isVisibleToUser() && node.isScrollable()) return node;
        int n = Math.min(node.getChildCount(), 32);
        for (int i = 0; i < n; i++) {
            AccessibilityNodeInfo found = findScrollable(node.getChild(i), depth + 1);
            if (found != null) return found;
        }
        return null;
    }

    private static JSONObject togglePanel(Hands service, String action, String[] keywords, boolean wantOn,
            BooleanSupplier stopped) throws Exception {
        boolean isDark = Settings.ACTION_DISPLAY_SETTINGS.equals(action);
        AccessibilityWindowInfo beforeWin = service.activeWindow();
        int prevWin = beforeWin == null ? -1 : beforeWin.getId();
        try {
            service.startActivity(new Intent(action).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        } catch (ActivityNotFoundException | SecurityException unavailable) {
            return error("unavailable");
        }
        AccessibilityWindowInfo panel = null;
        long openEnd = SystemClock.uptimeMillis() + 3000, same = SystemClock.uptimeMillis() + 1000;
        while (!stopped.getAsBoolean() && SystemClock.uptimeMillis() < openEnd) {
            AccessibilityWindowInfo w = service.activeWindow();
            // After a second it is the page that was open already.
            if (w != null && (w.getId() != prevWin || SystemClock.uptimeMillis() > same && w.getType() == AccessibilityWindowInfo.TYPE_APPLICATION
                    && service.isSettings(Hands.windowPackage(w)))) {
                String pkg = Hands.windowPackage(w);
                if (pkg != null && service.allowed(pkg, service.activityOf(w.getId()), w)) {
                    panel = w;
                    break;
                }
            }
            SystemClock.sleep(100);
        }
        if (panel == null) return error("unavailable");
        boolean confirmed = false;
        try {
            // The page may still be filling: only then is there neither the switch nor anything to scroll.
            long filled = SystemClock.uptimeMillis() + 2000;
            long end = SystemClock.uptimeMillis() + 9000;
            long calm = 0;
            int clicks = 0;
            int seen = -1;
            boolean again = false;
            for (int scroll = 0; !stopped.getAsBoolean() && SystemClock.uptimeMillis() < end;) {
                if (scroll >= 5) {
                    // Scrolled through and not there: it may have been another settings page. Once more from its top.
                    if (again) break;
                    again = true;
                    scroll = 0;
                    seen = -1;
                    service.startActivity(new Intent(action).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP));
                    filled = SystemClock.uptimeMillis() + 2000;
                    SystemClock.sleep(200);
                }
                AccessibilityWindowInfo w = service.activeWindow();
                AccessibilityNodeInfo root = w == null ? null : w.getRoot();
                if (root == null || !root.refresh()) {
                    if (SystemClock.uptimeMillis() > filled) break;
                    SystemClock.sleep(100);
                    continue;
                }
                if (w.getId() != seen) {
                    // Another page came to the front: it is looked through from its start.
                    seen = w.getId();
                    panel = w;
                    scroll = 0;
                    calm = SystemClock.uptimeMillis() + 400;
                }
                SwitchPair found = findSwitch(root, keywords, 0);
                if (found == null && SystemClock.uptimeMillis() < calm) {
                    SystemClock.sleep(50);
                    continue;
                }
                if (isDark && dark(service) == wantOn) { confirmed = true; break; }
                if (found != null) {
                    if (found.toggle.isChecked() == wantOn) {
                        confirmed = true;
                        break;
                    }
                    long before = service.changes;
                    if (found.click.performAction(AccessibilityNodeInfo.ACTION_CLICK)) {
                        service.changed(before, stopped);
                        long waitEnd = SystemClock.uptimeMillis() + 2500;
                        while (!stopped.getAsBoolean() && SystemClock.uptimeMillis() < waitEnd) {
                            if (isDark && dark(service) == wantOn) { confirmed = true; break; }
                            AccessibilityWindowInfo cur = service.activeWindow();
                            AccessibilityNodeInfo r = cur == null ? null : cur.getRoot();
                            SwitchPair after = r != null && r.refresh() ? findSwitch(r, keywords, 0) : null;
                            if (after != null && after.toggle.isChecked() == wantOn) {
                                confirmed = true;
                                break;
                            }
                            SystemClock.sleep(100);
                        }
                    }
                    // A page that is being drawn anew may swallow the tap: look again, and tap once more if it is still off.
                    if (confirmed || ++clicks > 1) break;
                    continue;
                }
                AccessibilityNodeInfo scroller = findScrollable(root, 0);
                if (scroller == null || !scroller.performAction(AccessibilityNodeInfo.ACTION_SCROLL_FORWARD)) {
                    if (SystemClock.uptimeMillis() > filled) scroll = 5;
                    SystemClock.sleep(100);
                    continue;
                }
                scroll++;
                SystemClock.sleep(200);
            }
        } finally {
            long beforeBack = service.changes;
            service.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK);
            try { service.changed(beforeBack, stopped); } catch (InterruptedException ignored) {}
            // Until it is really gone, or this "back" closes the next page that is opened.
            for (long gone = SystemClock.uptimeMillis() + 1000; SystemClock.uptimeMillis() < gone; SystemClock.sleep(50)) {
                AccessibilityWindowInfo now = service.activeWindow();
                if (now != null && now.getId() != panel.getId()) break;
            }
        }
        return ok(new JSONObject().put("confirmed", confirmed));
    }
}
