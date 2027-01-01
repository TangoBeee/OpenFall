package org.openfall;

import android.content.ContentResolver;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.UriPermission;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.os.SystemClock;
import android.provider.OpenableColumns;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityWindowInfo;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;
import java.util.function.BooleanSupplier;
import org.json.JSONObject;

// Keeps one user-chosen resume on the phone via Storage Access Framework and taps it in system file pickers.
final class ResumeFile {
    private static final String PREFS = "setup";
    private static final String KEY_URI = "resume_uri";
    private static final String KEY_NAME = "resume_name";
    private static final long MAX_BYTES = 10L * 1024L * 1024L;
    private static final String[] MIME_TYPES = {
        "application/pdf",
        "application/msword",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "text/plain",
        "application/rtf",
        "application/vnd.oasis.opendocument.text"
    };

    private static CompletableFuture<Uri> pendingPick;
    private static long pickId;

    private ResumeFile() {}

    static Intent pickIntent() {
        return new Intent(Intent.ACTION_OPEN_DOCUMENT)
            .addCategory(Intent.CATEGORY_OPENABLE)
            .setType("*/*")
            .putExtra(Intent.EXTRA_MIME_TYPES, MIME_TYPES)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
    }

    static boolean has(Context c) {
        Uri uri = uri(c);
        if (uri == null) return false;
        if (!hasPermission(c, uri)) {
            clearPrefs(c);
            return false;
        }
        return true;
    }

    static String name(Context c) {
        if (!has(c)) return "";
        return c.getSharedPreferences(PREFS, 0).getString(KEY_NAME, "resume.pdf");
    }

    static Uri uri(Context c) {
        String raw = c.getSharedPreferences(PREFS, 0).getString(KEY_URI, "");
        if (raw == null || raw.isEmpty()) return null;
        try { return Uri.parse(raw); } catch (RuntimeException bad) { return null; }
    }

    private static boolean hasPermission(Context c, Uri uri) {
        try {
            for (UriPermission p : c.getContentResolver().getPersistedUriPermissions()) {
                if (uri.equals(p.getUri()) && p.isReadPermission()) return true;
            }
        } catch (RuntimeException ignored) {}
        return false;
    }

    static synchronized File save(Context c, Uri uri) {
        if (uri == null) return null;
        ContentResolver cr = c.getContentResolver();
        Uri old = uri(c);
        try {
            cr.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION);
            String display = safeName(queryName(cr, uri));
            File file = copy(c, uri, display);
            if (file == null) return null;
            c.getSharedPreferences(PREFS, 0).edit()
                .putString(KEY_URI, uri.toString())
                .putString(KEY_NAME, display)
                .apply();
            return file;
        } catch (RuntimeException failed) { return null; }
        finally {
            Uri saved = uri(c);
            Uri unused = uri.equals(saved) ? old : uri;
            if (unused != null && !unused.equals(saved)) try {
                cr.releasePersistableUriPermission(unused, Intent.FLAG_GRANT_READ_URI_PERMISSION);
            } catch (RuntimeException ignored) { }
        }
    }

    static synchronized void clear(Context c) {
        Uri u = uri(c);
        if (u != null) {
            try {
                c.getContentResolver().releasePersistableUriPermission(u, Intent.FLAG_GRANT_READ_URI_PERMISSION);
            } catch (RuntimeException ignored) {}
        }
        clearPrefs(c);
        deleteDir(new File(c.getFilesDir(), "resume"));
    }

    private static void clearPrefs(Context c) {
        c.getSharedPreferences(PREFS, 0).edit().remove(KEY_URI).remove(KEY_NAME).apply();
    }

    static synchronized File materialize(Context c) {
        Uri u = uri(c);
        if (u == null || !hasPermission(c, u)) return null;
        String display = safeName(c.getSharedPreferences(PREFS, 0).getString(KEY_NAME, "resume.pdf"));
        return copy(c, u, display);
    }

    private static File copy(Context c, Uri u, String display) {
        File dir = new File(c.getFilesDir(), "resume");
        if (!dir.isDirectory() && !dir.mkdirs()) return null;
        File target = new File(dir, display);
        File tmp = new File(dir, ".tmp_" + display);
        try (InputStream in = c.getContentResolver().openInputStream(u)) {
            if (in == null) return null;
            try (FileOutputStream out = new FileOutputStream(tmp)) {
                byte[] buf = new byte[8192];
                long total = 0;
                int n;
                while ((n = in.read(buf)) != -1) {
                    total += n;
                    if (total > MAX_BYTES) {
                        tmp.delete();
                        return null;
                    }
                    out.write(buf, 0, n);
                }
            }
            if (!tmp.renameTo(target)) {
                tmp.delete();
                return null;
            }
            File[] existing = dir.listFiles();
            if (existing != null) for (File f : existing) if (!f.equals(target)) f.delete();
            return target;
        } catch (IOException | SecurityException failed) {
            tmp.delete();
            return null;
        }
    }

    static void finishPick(long id, Uri uri) {
        synchronized (ResumePick.class) {
            if (pendingPick != null && pickId == id) pendingPick.complete(uri);
        }
    }

    static String safeName(String raw) {
        if (raw == null) return "resume.pdf";
        String s = raw.trim();
        int slash = Math.max(s.lastIndexOf('/'), s.lastIndexOf('\\'));
        if (slash >= 0) s = s.substring(slash + 1);
        StringBuilder clean = new StringBuilder();
        for (int i = 0; i < s.length() && clean.length() < 120; i++) {
            char ch = s.charAt(i);
            if (ch >= 32 && ch != '/' && ch != '\\' && ch != '\0') clean.append(ch);
        }
        String out = clean.toString().trim();
        if (out.isEmpty() || out.equals(".") || out.equals("..")) return "resume.pdf";
        if (out.startsWith(".")) out = "resume" + out;
        return out;
    }

    private static String queryName(ContentResolver cr, Uri uri) {
        try (Cursor cur = cr.query(uri, new String[]{OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (cur != null && cur.moveToFirst()) {
                int idx = cur.getColumnIndex(OpenableColumns.DISPLAY_NAME);
                if (idx >= 0) return cur.getString(idx);
            }
        } catch (RuntimeException ignored) {}
        String last = uri.getLastPathSegment();
        return last == null ? "resume.pdf" : last;
    }

    private static void deleteDir(File dir) {
        File[] list = dir.listFiles();
        if (list != null) for (File f : list) f.delete();
        dir.delete();
    }

    static JSONObject handle(Hands h, JSONObject q, BooleanSupplier stopped) throws Exception {
        String op = q.getString("op");
        JSONObject ok = new JSONObject().put("ok", true);
        if ("resume_get".equals(op)) {
            if (!has(h)) return ok.put("data", new JSONObject().put("need_pick", true));
            File f = materialize(h);
            if (f == null) {
                clearPrefs(h);
                return ok.put("data", new JSONObject().put("need_pick", true));
            }
            return ok.put("data", new JSONObject().put("path", f.getPath()).put("name", f.getName()));
        }
        if ("resume_pick".equals(op)) {
            CompletableFuture<Uri> wait = new CompletableFuture<>();
            long id;
            synchronized (ResumePick.class) {
                if (pendingPick != null) return ok.put("data", new JSONObject().put("cancelled", true));
                pendingPick = wait;
                id = ++pickId;
            }
            Uri picked = null;
            try {
                Intent i = new Intent(h, ResumePick.class).putExtra("pick",id).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                h.startActivity(i);
                long deadline = SystemClock.uptimeMillis() + 90_000L;
                while (!stopped.getAsBoolean() && SystemClock.uptimeMillis() < deadline) {
                    try { picked = wait.get(250, TimeUnit.MILLISECONDS); break; }
                    catch (TimeoutException stillOpen) {}
                }
            } catch (RuntimeException failed) {
                return new JSONObject().put("error", "unavailable");
            } finally {
                synchronized (ResumePick.class) { pendingPick = null; }
            }
            File f = stopped.getAsBoolean() ? null : save(h,picked);
            if (f == null) return ok.put("data", new JSONObject().put("cancelled", true));
            return ok.put("data", new JSONObject().put("path", f.getPath()).put("name", f.getName()));
        }
        if ("pick_file".equals(op)) {
            String targetName = q.optString("name", "").trim();
            String originPkg = q.optString("origin_package", "");
            if (targetName.isEmpty()) return ok.put("data", new JSONObject().put("picked", false));
            boolean picked = pickInSystemPicker(h, targetName, originPkg, stopped);
            return ok.put("data", new JSONObject().put("picked", picked));
        }
        return new JSONObject().put("error", "unavailable");
    }

    // Waits for the system file picker to open, then taps the file like a person (searching if needed).
    private static boolean pickInSystemPicker(Hands h, String fileName, String originPkg, BooleanSupplier stopped) {
        long openDeadline = SystemClock.uptimeMillis() + 4500L;
        AccessibilityWindowInfo picker = null;
        String pickerPkg = null;
        while (!stopped.getAsBoolean() && SystemClock.uptimeMillis() < openDeadline) {
            AccessibilityWindowInfo w = h.activeWindow();
            String pkg = w == null ? null : Hands.windowPackage(w);
            if (w != null && pkg != null && !pkg.equals(originPkg) && !pkg.equals(h.getPackageName())
                    && h.allowed(pkg, h.activityOf(w.getId()), w)) {
                picker = w;
                pickerPkg = pkg;
                break;
            }
            SystemClock.sleep(150);
        }
        if (picker == null) return false;
        String stem = stemOf(fileName);
        if (tapMatchingItem(h, pickerPkg, fileName, stem, stopped)) {
            return waitReturnToOrigin(h, originPkg, pickerPkg, stopped);
        }
        // Not immediately visible: try the picker's own Search button/field.
        if (searchInPicker(h, pickerPkg, fileName, stopped)) {
            SystemClock.sleep(500);
            if (tapMatchingItem(h, pickerPkg, fileName, stem, stopped)) {
                return waitReturnToOrigin(h, originPkg, pickerPkg, stopped);
            }
        }
        return false;
    }

    static String stemOf(String name) {
        int dot = name.lastIndexOf('.');
        return dot > 0 ? name.substring(0, dot) : name;
    }

    private static boolean tapMatchingItem(Hands h, String pickerPkg, String fileName, String stem, BooleanSupplier stopped) {
        long deadline = SystemClock.uptimeMillis() + 2500L;
        while (!stopped.getAsBoolean() && SystemClock.uptimeMillis() < deadline) {
            AccessibilityWindowInfo w = h.activeWindow();
            if (w == null || !pickerPkg.equals(Hands.windowPackage(w))) return false;
            AccessibilityNodeInfo root = w.getRoot();
            if (root != null) {
                List<AccessibilityNodeInfo> exact = new ArrayList<>();
                List<AccessibilityNodeInfo> byStem = new ArrayList<>();
                collectMatches(root, fileName, stem, null, exact, byStem);
                AccessibilityNodeInfo target = !exact.isEmpty() ? exact.get(0)
                    : (byStem.size() == 1 ? byStem.get(0) : null);
                if (target != null && target.performAction(AccessibilityNodeInfo.ACTION_CLICK)) {
                    SystemClock.sleep(350);
                    confirmPickerIfNeeded(h, pickerPkg);
                    return true;
                }
            }
            SystemClock.sleep(200);
        }
        return false;
    }

    private static void collectMatches(
            AccessibilityNodeInfo node, String fileName, String stem,
            AccessibilityNodeInfo clickableParent,
            List<AccessibilityNodeInfo> exact, List<AccessibilityNodeInfo> byStem) {
        if (node == null || !node.isVisibleToUser()) return;
        AccessibilityNodeInfo clickTarget = (node.isEnabled() && node.isClickable()) ? node : clickableParent;
        if (!node.isEditable()) {
            String text = nodeText(node);
            if (!text.isEmpty() && clickTarget != null) {
                if (text.equalsIgnoreCase(fileName)) exact.add(clickTarget);
                else if (!stem.isEmpty() && text.equalsIgnoreCase(stem)) byStem.add(clickTarget);
            }
        }
        for (int i = 0; i < node.getChildCount(); i++) {
            collectMatches(node.getChild(i), fileName, stem, clickTarget, exact, byStem);
        }
    }

    private static void confirmPickerIfNeeded(Hands h, String pickerPkg) {
        AccessibilityWindowInfo w = h.activeWindow();
        if (w == null || !pickerPkg.equals(Hands.windowPackage(w))) return;
        AccessibilityNodeInfo root = w.getRoot();
        if (root == null) return;
        AccessibilityNodeInfo btn = findButton(root, "select", "open", "done", "choose", "add");
        if (btn != null && btn.isEnabled()) btn.performAction(AccessibilityNodeInfo.ACTION_CLICK);
    }

    private static boolean searchInPicker(Hands h, String pickerPkg, String query, BooleanSupplier stopped) {
        AccessibilityWindowInfo w = h.activeWindow();
        if (w == null || !pickerPkg.equals(Hands.windowPackage(w))) return false;
        AccessibilityNodeInfo root = w.getRoot();
        if (root == null) return false;
        AccessibilityNodeInfo field = findSearchField(root);
        if (field == null) {
            AccessibilityNodeInfo btn = findButton(root, "search");
            if (btn == null || !btn.performAction(AccessibilityNodeInfo.ACTION_CLICK)) return false;
            SystemClock.sleep(350);
            if (stopped.getAsBoolean()) return false;
            w = h.activeWindow();
            if (w == null || !pickerPkg.equals(Hands.windowPackage(w)) || w.getRoot() == null) return false;
            field = findSearchField(w.getRoot());
        }
        if (field == null) return false;
        Bundle args = new Bundle();
        args.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, query);
        return field.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, args);
    }

    private static AccessibilityNodeInfo findSearchField(AccessibilityNodeInfo node) {
        if (node == null || !node.isVisibleToUser()) return null;
        if (node.isEditable() && node.isEnabled() && !Screen.password(node)) return node;
        for (int i = 0; i < node.getChildCount(); i++) {
            AccessibilityNodeInfo found = findSearchField(node.getChild(i));
            if (found != null) return found;
        }
        return null;
    }

    private static AccessibilityNodeInfo findButton(AccessibilityNodeInfo node, String... names) {
        if (node == null || !node.isVisibleToUser()) return null;
        if (node.isEnabled() && node.isClickable() && !node.isEditable()) {
            String t = nodeText(node).toLowerCase(Locale.ROOT);
            for (String n : names) if (t.equals(n)) return node;
        }
        for (int i = 0; i < node.getChildCount(); i++) {
            AccessibilityNodeInfo found = findButton(node.getChild(i), names);
            if (found != null) return found;
        }
        return null;
    }

    private static String nodeText(AccessibilityNodeInfo node) {
        CharSequence t = node.getText();
        if (t != null && t.length() > 0) return t.toString().trim();
        CharSequence d = node.getContentDescription();
        return d == null ? "" : d.toString().trim();
    }

    private static boolean waitReturnToOrigin(Hands h, String originPkg, String pickerPkg, BooleanSupplier stopped) {
        long deadline = SystemClock.uptimeMillis() + 4000L;
        while (!stopped.getAsBoolean() && SystemClock.uptimeMillis() < deadline) {
            AccessibilityWindowInfo w = h.activeWindow();
            String pkg = w == null ? null : Hands.windowPackage(w);
            if (pkg != null && (pkg.equals(originPkg) || !pkg.equals(pickerPkg))) return true;
            SystemClock.sleep(150);
        }
        return false;
    }
}
