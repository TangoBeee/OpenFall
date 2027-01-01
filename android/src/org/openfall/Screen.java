package org.openfall;

import android.accessibilityservice.AccessibilityService;
import android.accessibilityservice.GestureDescription;
import android.graphics.Bitmap;
import android.graphics.Path;
import android.graphics.Rect;
import android.hardware.HardwareBuffer;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.text.InputType;
import android.view.Display;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction;
import android.view.accessibility.AccessibilityWindowInfo;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;
import java.util.function.BooleanSupplier;
import org.json.JSONArray;
import org.json.JSONObject;

final class Screen {
    private static final int COPY_LIMIT = 5000;
    final Hands service;
    final String owner;
    final int window;
    final String activity;
    private String verdict;
    private long ticket;
    private List<Item> seen;
    volatile long scrollChanges;
    private boolean clean, complete, seenComplete, afterScroll;
    private Rect area;
    private long deadline;
    private int count;
    private int size;
    private int above, below;
    private boolean whole;

    private static final String[] SECRET_WORDS = {
        "pin", "otp", "2fa", "cvv", "cvc", "ssn", "mfa", "tan", "bic"
    };
    private static final String[] SECRET_PHRASES = {
        "passphrase", "pass word", "password", "passcode", "passwd",
        "credit card", "debit card", "card number", "card expiry", "card expiration",
        "exp date", "expiration date", "pin code", "security code", "verification code",
        "auth code", "sms code", "confirmation code", "access code", "sort code",
        "bank code", "swift code", "routing number", "bank account", "account number",
        "iban", "one time", "one-time", "totp", "smsotp", "2faappotp",
        "secret", "api key", "apikey", "token", "seed phrase", "recovery phrase",
        "private key", "social security"
    };

    Screen(Hands s, String pkg, int id, String name) {
        service = s; owner = pkg; window = id; activity = name;
    }

    private static void require(boolean ok) {
        if (!ok) throw new IllegalStateException();
    }

    private AccessibilityWindowInfo activeWindow() {
        require(service.front == this && window >= 0);
        if (!service.allowed(owner, activity, null)) throw new SecurityException();
        AccessibilityWindowInfo w = service.activeWindow();
        require(w != null && w.getId() == window && owner.equals(Hands.windowPackage(w)));
        if (!service.allowed(owner, activity, w)) throw new SecurityException();
        require(!bounds(w).isEmpty());
        return w;
    }

    private static Rect bounds(AccessibilityWindowInfo w) {
        Rect bounds = new Rect();
        w.getBoundsInScreen(bounds);
        return bounds;
    }

    private Rect current() { return bounds(activeWindow()); }

    private AccessibilityWindowInfo check() {
        AccessibilityWindowInfo w = activeWindow();
        // While bars come and go Android tells another size for a moment. Only the very same one goes on.
        if (Looper.myLooper() != service.getMainLooper()) {
            for (int i = 0; i < 6 && !bounds(w).equals(area); ++i) {
                SystemClock.sleep(40);
                w = activeWindow();
            }
        }
        require(bounds(w).equals(area));
        return w;
    }

    synchronized int useTicket(JSONObject q) throws Exception {
        require(seen != null && ticket == q.getLong("ticket")
            && window == q.getInt("window") && owner.equals(q.getString("package")));
        int type = check().getType();
        seen = null;
        return type;
    }

    private void picture(CompletableFuture<Object> answer, boolean model, int retries) {
        if (answer.isDone()) return;
        try {
            if (!WindowRead.readyForPicture(model, this::check)) {
                answer.complete("stale");
                return;
            }
            java.util.concurrent.atomic.AtomicBoolean heard = new java.util.concurrent.atomic.AtomicBoolean();
            boolean hidOverlay = Build.VERSION.SDK_INT < 34;
            AccessibilityService.TakeScreenshotCallback callback = new AccessibilityService.TakeScreenshotCallback() {
                @Override public void onFailure(int code) {
                    if (heard.getAndSet(true)) return;
                    if (hidOverlay) service.hideOverlayForShot(false);
                    if (code == AccessibilityService.ERROR_TAKE_SCREENSHOT_SECURE_WINDOW) {
                        answer.complete("secure");
                    } else if (retries > 0 && code == AccessibilityService.ERROR_TAKE_SCREENSHOT_INTERVAL_TIME_SHORT) {
                        new Handler(service.getMainLooper()).postDelayed(() -> picture(answer, model, retries - 1), 350);
                    } else if (retries > 0 && (code == AccessibilityService.ERROR_TAKE_SCREENSHOT_INTERNAL_ERROR
                            || code == AccessibilityService.ERROR_TAKE_SCREENSHOT_INVALID_WINDOW)) {
                        new Handler(service.getMainLooper()).postDelayed(() -> picture(answer, model, retries - 1), 250);
                    } else {
                        answer.complete("unknown");
                    }
                }
                @Override public void onSuccess(AccessibilityService.ScreenshotResult result) {
                    try (HardwareBuffer buffer = result.getHardwareBuffer()) {
                        if (heard.getAndSet(true)) return;
                        if (hidOverlay) service.hideOverlayForShot(false);
                        if (answer.isDone()) return;
                        if (!WindowRead.readyForPicture(false, Screen.this::check)) { answer.complete("stale"); return; }
                        if (!model && Build.VERSION.SDK_INT >= 34) { answer.complete("public"); return; }
                        Bitmap hardware = Bitmap.wrapHardwareBuffer(buffer, result.getColorSpace());
                        require(hardware != null);
                        Bitmap pixels;
                        try { pixels = hardware.copy(Bitmap.Config.ARGB_8888, false); }
                        finally { hardware.recycle(); }
                        try { answer.complete(model ? encode(pixels) : probe(pixels)); }
                        finally { pixels.recycle(); }
                    } catch (Exception | OutOfMemoryError failed) { answer.complete("unknown"); }
                }
            };
            if (Build.VERSION.SDK_INT >= 34) service.takeScreenshotOfWindow(window, Runnable::run, callback);
            else {
                service.hideOverlayForShot(true);
                try { service.takeScreenshot(Display.DEFAULT_DISPLAY, Runnable::run, callback); }
                catch (RuntimeException failed) { service.hideOverlayForShot(false); throw failed; }
            }
            // Android sometimes loses its own listener to the garbage collector and never answers.
            new Handler(service.getMainLooper()).postDelayed(() -> {
                if (!heard.getAndSet(true)) {
                    if (hidOverlay) service.hideOverlayForShot(false);
                    if (retries > 0) picture(answer, model, retries - 1);
                    else answer.complete("unknown");
                }
            }, 700);
        } catch (IllegalStateException settling) {
            // A window that has moved for good is read again, waiting does not bring it back.
            if (model && retries < 7) answer.complete("stale");
            else if (retries > 0) new Handler(service.getMainLooper()).postDelayed(() -> picture(answer, model, retries - 1), 200);
            else answer.complete("unknown");
        } catch (Exception | OutOfMemoryError failed) { answer.complete("unknown"); }
    }

    private Object picture(boolean model) throws Exception {
        CompletableFuture<Object> answer = new CompletableFuture<>();
        picture(answer, model, 8);
        try { return answer.get(4, TimeUnit.SECONDS); }
        catch (java.util.concurrent.TimeoutException timeout) { answer.cancel(false); return "unknown"; }
    }

    private String probe(Bitmap pixels) {
        Rect region = new Rect(area);
        require(new Rect(0, 0, pixels.getWidth(), pixels.getHeight()).contains(region));
        // Exclude bars, keyboards and overlays from evidence of non-black pixels.
        for (AccessibilityWindowInfo w : service.getWindows()) {
            if (w.getId() == window) break;
            Rect cover = new Rect();
            w.getBoundsInScreen(cover);
            if (!Rect.intersects(region, cover)) continue;
            if (cover.top <= region.top) region.top = cover.bottom;
            else region.bottom = cover.top;
        }
        require(!region.isEmpty());
        int[] row = new int[region.width()];
        for (int y = region.top; y < region.bottom; ++y) {
            pixels.getPixels(row, 0, row.length, region.left, y, row.length, 1);
            for (int pixel : row) if ((pixel & 0xffffff) != 0) return "public";
        }
        return "secure";
    }

    private static String text(CharSequence value) { return value == null ? "" : value.toString(); }

    private static String normalize(String s) {
        StringBuilder out = new StringBuilder(s.length() + 8);
        boolean prevLowerOrDigit = false;
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (Character.isUpperCase(c) && prevLowerOrDigit) out.append(' ');
            if (c == '-' || c == '_' || c == '/' || c == ':') out.append(' ');
            else out.append(Character.toLowerCase(c));
            prevLowerOrDigit = Character.isLowerCase(c) || Character.isDigit(c);
        }
        return out.toString();
    }

    static boolean secretText(String text) {
        if (text == null || text.isEmpty()) return false;
        String norm = normalize(text);
        for (String phrase : SECRET_PHRASES) {
            if (norm.contains(phrase)) return true;
        }
        for (String tok : norm.split("[^\\p{Alnum}]+")) {
            for (String w : SECRET_WORDS) {
                if (tok.startsWith(w)) {
                    boolean restDigits = true;
                    for (int j = w.length(); j < tok.length(); j++) {
                        if (!Character.isDigit(tok.charAt(j))) { restDigits = false; break; }
                    }
                    if (restDigits) return true;
                }
            }
        }
        return false;
    }

    static boolean hidden(AccessibilityNodeInfo n) {
        return password(n) || (Build.VERSION.SDK_INT >= 34 && n.isAccessibilityDataSensitive());
    }

    static boolean password(AccessibilityNodeInfo n) {
        if (n.isPassword()) return true;
        int input = n.getInputType();
        int kind = input & InputType.TYPE_MASK_CLASS;
        int variant = input & InputType.TYPE_MASK_VARIATION;
        if (kind == InputType.TYPE_CLASS_NUMBER && variant == InputType.TYPE_NUMBER_VARIATION_PASSWORD) return true;
        return kind == InputType.TYPE_CLASS_TEXT && (variant == InputType.TYPE_TEXT_VARIATION_PASSWORD
            || variant == InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD || variant == InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD);
    }

    private static final class Item extends Control {
        final AccessibilityNodeInfo node;
        final JSONObject data;
        final Rect box;
        final int start, end;
        Item(AccessibilityNodeInfo n, Rect r, JSONObject d, String position) throws Exception {
            super(n.getWindowId(), d.getString("id"), text(n.getClassName()), d.getString("label"),
                d.getString("name"), d.getString("role"), position);
            node = n; box = r; data = d;
            start = n.getTextSelectionStart(); end = n.getTextSelectionEnd();
        }
        String value() {
            return node.isShowingHintText() ? "" : text(node.getText());
        }
    }

    // A browser cuts what is out of view to the edge of the page and tells its true place beside it.
    private static Rect placed(AccessibilityNodeInfo n) {
        Rect r = new Rect();
        n.getBoundsInScreen(r);
        Bundle more = n.getExtras();
        r.top = more.getInt("AccessibilityNodeInfo.unclippedTop", r.top);
        r.bottom = more.getInt("AccessibilityNodeInfo.unclippedBottom", r.bottom);
        return r;
    }

    // A native list only holds the rows in view and says that it goes on. A page holds everything.
    private void further(AccessibilityNodeInfo n, Rect r) {
        if (!n.isScrollable() || r.height() * 2 < area.height() || !web(n).isEmpty()) return;
        List<AccessibilityAction> can = n.getActionList();
        if (can.contains(AccessibilityAction.ACTION_SCROLL_BACKWARD) || can.contains(AccessibilityAction.ACTION_SCROLL_UP)) above++;
        if (can.contains(AccessibilityAction.ACTION_SCROLL_FORWARD) || can.contains(AccessibilityAction.ACTION_SCROLL_DOWN)) below++;
        if (whole && above + below > 0) complete = false;
    }

    private static String web(AccessibilityNodeInfo n) { return text(n.getExtras().getCharSequence("AccessibilityNodeInfo.chromeRole")); }

    private void visit(AccessibilityNodeInfo n, String id, int depth, Rect bounds, String position, List<Item> items) throws Exception {
        if (++count > (whole ? 9000 : 1024) || depth > (whole ? 80 : 40) || SystemClock.uptimeMillis() > deadline) { complete = clean = false; return; }
        require(n.getWindowId() == window && owner.contentEquals(text(n.getPackageName())));
        if (hidden(n)) { clean = false; return; }
        Rect r = placed(n);
        boolean visible = n.isVisibleToUser();
        // What is out of view is counted, not read: a long page would use up the time.
        if (!whole && !visible && !r.isEmpty() && (r.bottom <= bounds.top || r.top >= bounds.bottom)) {
            if (n.isClickable() || n.getChildCount() > 0) { if (r.bottom <= bounds.top) above++; else below++; }
            return;
        }
        // A recycled list cell can keep both its path and its label.
        AccessibilityNodeInfo.CollectionItemInfo cell = n.getCollectionItemInfo();
        if (cell != null) position += "/" + cell.getRowIndex() + "," + cell.getColumnIndex();
        if (whole ? !r.isEmpty() : visible && r.intersect(bounds)) {
            further(n, r);
            boolean edit = n.isEditable() || n.getActionList().contains(AccessibilityAction.ACTION_SET_TEXT);
            String hint = text(n.getHintText());
            String name = text(n.getContentDescription());
            String label = text(n.getViewIdResourceName());
            if (edit) {
                AccessibilityNodeInfo by = n.getLabeledBy();
                if (by != null) {
                    if (by.getWindowId() != window || !owner.contentEquals(text(by.getPackageName())) || hidden(by) || by.isEditable()) {
                        clean = false;
                        return;
                    }
                    String lt = text(by.getText());
                    if (!lt.isEmpty()) name = (name + " " + lt).trim();
                }
                if (!hint.isEmpty()) name = (name + " " + hint).trim();
                String shortLabel = label.substring(label.lastIndexOf('/') + 1);
                if (name.isEmpty()) name = shortLabel;
                if (name.isEmpty() || secretText(name) || secretText(shortLabel)) { clean = false; return; }
            } else if (name.isEmpty()) name = text(n.getText());
            String value = n.isCheckable() ? (n.isChecked() ? "on" : "off") : text(n.getStateDescription());
            String cls = text(n.getClassName());
            String role = edit ? "textfield" : n.isCheckable() ? (cls.endsWith("Switch") ? "switch" : "checkbox")
                : "link".equals(web(n)) ? "link" : n.isClickable() ? "button" : n.isScrollable() ? "scroll" : n.isHeading() ? "heading" : "text";
            if (edit || !name.isEmpty() || n.isClickable() || n.isLongClickable() || n.isScrollable() || n.isCheckable()) {
                JSONObject d = new JSONObject().put("id", id).put("role", role).put("name", name).put("value", value)
                    .put("label", label).put("bounds", new JSONArray(new int[]{r.left, r.top, r.right, r.bottom}))
                    .put("enabled", n.isEnabled()).put("focused", n.isFocused()).put("selected", n.isSelected())
                    .put("click", n.isClickable()).put("long", n.isLongClickable()).put("edit", edit)
                    .put("scroll", n.isScrollable()).put("sensitive", false);
                require((size += d.toString().length()) < (whole ? 900000 : 250000));
                items.add(new Item(n, r, d, position));
            }
        }
        int children = n.getChildCount();
        for (int i = 0; i < children; ++i) {
            AccessibilityNodeInfo child = n.getChild(i);
            if (child == null) { complete = false; continue; }
            visit(child, id + "." + i, depth + 1, bounds, position, items);
        }
    }

    private List<Item> scan(Rect bounds) throws Exception { return scan(bounds, false); }

    private List<Item> scan(Rect bounds, boolean all) throws Exception {
        boolean fixed = bounds == null;
        AccessibilityWindowInfo w = fixed ? check() : activeWindow();
        if (fixed) bounds = new Rect();
        w.getBoundsInScreen(bounds);
        if (fixed) require(bounds.equals(area));
        complete = true;
        count = size = above = below = 0;
        whole = all;
        deadline = SystemClock.uptimeMillis() + (all ? 2500 : 450);
        List<Item> items = new ArrayList<>();
        AccessibilityNodeInfo root = w.getRoot();
        require(root != null && root.refresh());
        visit(root, "0", 0, bounds, "", items);
        if (fixed) check();
        return items;
    }

    /** The thing with this path, scrolled into view by its own app. */
    private boolean bring(JSONObject q, BooleanSupplier stopped) throws Exception {
        AccessibilityNodeInfo n = activeWindow().getRoot();
        String[] way = q.getString("id").split("\\.");
        for (int i = 1; n != null && i < way.length; i++) {
            require(n.getWindowId() == window && owner.contentEquals(text(n.getPackageName())) && !hidden(n));
            int at = Integer.parseInt(way[i]);
            n = at < n.getChildCount() ? n.getChild(at) : null;
        }
        if (n == null || hidden(n)) return false;
        String name = text(n.getContentDescription());
        if (name.isEmpty()) name = text(n.getText());
        if (!n.isEditable() && !name.equals(q.getString("name"))) return false;
        require(!stopped.getAsBoolean());
        if (!n.performAction(AccessibilityAction.ACTION_SHOW_ON_SCREEN.getId())) return false;
        seen = null;
        afterScroll = true;
        Rect last = null;
        for (int i = 0; i < 12 && !stopped.getAsBoolean(); i++) {
            service.settle(40, 80, stopped);
            if (!n.refresh()) return false;
            Rect r = placed(n);
            if (n.isVisibleToUser() && r.equals(last)) return true;
            last = r;
        }
        return false;
    }

    private JSONObject error(String reason) throws Exception { return new JSONObject().put("error", reason); }
    private JSONObject ok(Object value) throws Exception { return new JSONObject().put("ok", true).put("data", value); }

    private static boolean sameItems(List<Item> aList, List<Item> bList) throws Exception {
        if (aList == null || bList == null || aList.size() != bList.size()) return false;
        for (int i = 0; i < aList.size(); i++) {
            Item a = aList.get(i), b = bList.get(i);
            if (!a.node.equals(b.node) || a.start != b.start || a.end != b.end) return false;
            if (a.data.toString().equals(b.data.toString())) continue;
            boolean interactive = a.data.getBoolean("click") || a.data.getBoolean("long")
                || a.data.getBoolean("edit") || a.data.getBoolean("scroll")
                || !"text".equals(a.data.getString("role"));
            if (interactive || !a.box.equals(b.box)) return false;
        }
        return true;
    }

    private String findUrl(AccessibilityNodeInfo root) {
        java.util.ArrayDeque<AccessibilityNodeInfo> queue = new java.util.ArrayDeque<>();
        queue.add(root);
        int seen = 0;
        while (!queue.isEmpty() && ++seen <= 120) {
            AccessibilityNodeInfo n = queue.poll();
            if (n == null || n.getWindowId() != window || !owner.contentEquals(text(n.getPackageName())) || hidden(n)) continue;
            String cls = text(n.getClassName());
            if (cls.endsWith("WebView")) continue;
            if (n.isVisibleToUser() && !n.isShowingHintText()) {
                String res = text(n.getViewIdResourceName()).toLowerCase(java.util.Locale.ROOT);
                boolean bar = n.isEditable() || cls.endsWith("EditText")
                    || res.contains("url") || res.contains("address") || res.contains("location");
                if (bar) {
                    if (n.isFocused()) continue;
                    String val = text(n.getText()).trim();
                    if (looksLikeUrl(val)) return val;
                }
            }
            int children = Math.min(n.getChildCount(), 32);
            for (int i = 0; i < children; ++i) {
                AccessibilityNodeInfo child = n.getChild(i);
                if (child != null) queue.add(child);
            }
        }
        return null;
    }

    private static boolean looksLikeUrl(String s) {
        if (s.isEmpty() || s.length() > 4096) return false;
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (Character.isWhitespace(c) || Character.isISOControl(c)) return false;
        }
        if (s.contains("://") || s.startsWith("about:") || s.startsWith("file:")) return true;
        int slash = s.indexOf('/');
        String authority = slash >= 0 ? s.substring(0, slash) : s;
        int colon = authority.indexOf(':');
        String host = colon >= 0 ? authority.substring(0, colon) : authority;
        return host.equalsIgnoreCase("localhost")
            || (host.contains(".") && !host.startsWith(".") && !host.endsWith("."));
    }

    synchronized JSONObject request(JSONObject q, BooleanSupplier stopped) throws Exception {
        require(owner.equals(q.getString("package")) && window == q.getInt("window") && !stopped.getAsBoolean());
        String op = q.getString("op");
        if (op.equals("url")) {
            AccessibilityWindowInfo w = activeWindow();
            AccessibilityNodeInfo root = w.getRoot();
            if (root == null || !root.refresh()) return ok(JSONObject.NULL);
            String url = findUrl(root);
            return ok(url != null ? url : JSONObject.NULL);
        }
        if (op.equals("tree")) {
            seen = null;
            long end = SystemClock.uptimeMillis() + 1000;
            // Scroll events can arrive while the rows are still moving in the same window.
            boolean settlingWindow = WindowRead.needsStableTree(afterScroll, verdict == null,
                SystemClock.uptimeMillis() - service.lastWindowChangeMs);
            List<Item> items = null;
            List<Item> prev = null;
            Rect prevArea = null;
            long previous = -1;
            IllegalStateException last = null;
            while (!stopped.getAsBoolean()) {
                try {
                    if (settlingWindow && prev == null) {
                        long since = SystemClock.uptimeMillis() - service.lastWindowChangeMs;
                        if (since < 120) {
                            long left = end - SystemClock.uptimeMillis();
                            if (left > 0) service.settle(80, Math.min(250, left), stopped);
                        }
                    }
                    area = current();
                    if (verdict == null) {
                        String v = (String) picture(false);
                        require(!"stale".equals(v));
                        if ("public".equals(v) || "secure".equals(v)) verdict = v;
                        else {
                            WindowRead.check(this, service.front);
                            return error(v);
                        }
                    }
                    if (!"public".equals(verdict)) { service.protectedWindow(window); return error(verdict); }
                    clean = true;
                    long revision = service.windowChanges + scrollChanges;
                    items = scan(null);
                    if (complete || !items.isEmpty()) {
                        boolean matches = settlingWindow && prev != null && area.equals(prevArea) && sameItems(prev, items);
                        boolean stable = WindowRead.stableScan(revision, service.windowChanges + scrollChanges,
                            settlingWindow, previous, matches);
                        previous = revision;
                        if (stable || SystemClock.uptimeMillis() >= end) break;
                        prev = items;
                        prevArea = new Rect(area);
                    }
                } catch (IllegalStateException settling) {
                    // A late activity event retires this screen permanently.
                    WindowRead.check(this, service.front);
                    items = null;
                    last = settling;
                    prev = null;
                    prevArea = null;
                    if (SystemClock.uptimeMillis() >= end) throw settling;
                }
                long left = end - SystemClock.uptimeMillis();
                if (left <= 0) break;
                service.settle(settlingWindow && prev != null ? 60 : 120, Math.min(300, left), stopped);
            }
            require(!stopped.getAsBoolean());
            WindowRead.check(this, service.front);
            if (items == null) throw last != null ? last : new IllegalStateException();
            JSONArray nodes = new JSONArray();
            for (Item item : items) nodes.put(item.data);
            ticket = Hands.serial.incrementAndGet();
            seen = items;
            seenComplete = complete;
            afterScroll = false;
            int over = above, under = below;
            return ok(new JSONObject().put("public", true).put("clean", clean).put("package", owner).put("window", window)
                .put("ticket", ticket).put("nodes", nodes).put("above", over).put("below", under).put("complete", seenComplete));
        }
        if (op.equals("every")) {
            require("public".equals(verdict) && area != null);
            JSONArray nodes = new JSONArray();
            for (Item item : scan(null, true)) nodes.put(item.data);
            return ok(new JSONObject().put("public", true).put("clean", clean).put("package", owner).put("window", window)
                .put("nodes", nodes).put("complete", complete));
        }
        if (op.equals("bring")) {
            require("public".equals(verdict));
            return ok(bring(q, stopped));
        }
        if (op.equals("edge")) {
            require("public".equals(verdict));
            return ok(edge(q.getBoolean("down"), stopped));
        }
        require(seen != null && ticket == q.getLong("ticket"));
        if (op.equals("click")) return click(q.getString("id"), stopped);
        if (op.equals("values")) {
            activeWindow();
            JSONObject values = new JSONObject();
            for (Item item : seen) if (item.data.getBoolean("edit")) {
                String value = item.value();
                require((size += value.length()) < 250000);
                item.data.put("value", value);
                values.put(item.data.getString("id"), value);
            }
            activeWindow();
            return ok(values);
        }
        check();
        return act(q, stopped);
    }

    /** To the top or the bottom of the largest thing here that scrolls up and down. A feed without an end is left after some seconds. */
    private JSONObject edge(boolean down, BooleanSupplier stopped) throws Exception {
        AccessibilityNodeInfo best = null;
        long most = 0;
        java.util.ArrayDeque<AccessibilityNodeInfo> open = new java.util.ArrayDeque<>();
        AccessibilityNodeInfo root = activeWindow().getRoot();
        if (root != null) open.add(root);
        for (int n = 0; !open.isEmpty() && n < 4000; n++) {
            AccessibilityNodeInfo node = open.poll();
            List<AccessibilityAction> can = node.getActionList();
            boolean along = can.contains(AccessibilityAction.ACTION_SCROLL_UP) || can.contains(AccessibilityAction.ACTION_SCROLL_DOWN);
            boolean across = can.contains(AccessibilityAction.ACTION_SCROLL_LEFT) || can.contains(AccessibilityAction.ACTION_SCROLL_RIGHT);
            if (node.isScrollable() && node.isVisibleToUser() && (along || !across)) {
                Rect r = new Rect();
                node.getBoundsInScreen(r);
                long size = (long) r.width() * r.height();
                if (size > most) { most = size; best = node; }
            }
            for (int i = 0; i < node.getChildCount(); i++) { AccessibilityNodeInfo c = node.getChild(i); if (c != null) open.add(c); }
        }
        JSONObject told = new JSONObject().put("found", best != null);
        if (best == null) return told;
        seen = null;
        afterScroll = true;
        AccessibilityAction vertical = down ? AccessibilityAction.ACTION_SCROLL_DOWN : AccessibilityAction.ACTION_SCROLL_UP;
        AccessibilityAction step = down ? AccessibilityAction.ACTION_SCROLL_FORWARD : AccessibilityAction.ACTION_SCROLL_BACKWARD;
        // A browser tells of the whole page, also of what is out of view: straight to its last or first thing.
        if (String.valueOf(best.getClassName()).endsWith("WebView")) {
            AccessibilityNodeInfo last = best;
            for (int deep = 0; deep < 60 && last.getChildCount() > 0; deep++) {
                AccessibilityNodeInfo next = last.getChild(down ? last.getChildCount() - 1 : 0);
                if (next == null) break;
                last = next;
            }
            long before = service.changes;
            if (last != best && last.performAction(AccessibilityAction.ACTION_SHOW_ON_SCREEN.getId())) service.changed(before, stopped);
        }
        long until = SystemClock.uptimeMillis() + 6000;
        int still = 0;
        while (SystemClock.uptimeMillis() < until) {
            require(!stopped.getAsBoolean());
            activeWindow();
            if (!best.refresh()) break;
            List<AccessibilityAction> can = best.getActionList();
            AccessibilityAction use = can.contains(vertical) ? vertical : can.contains(step) ? step : null;
            long before = service.changes;
            // The end is where it can go no further, asked twice: a list may still be moving or loading.
            if (use != null && best.performAction(use.getId()) && service.changed(before, stopped)) { still = 0; continue; }
            if (++still > 2) return told.put("end", true);
            SystemClock.sleep(150);
        }
        return told.put("end", false);
    }

    private List<Item> fresh(String targetId) throws Exception {
        List<Item> live = scan(null);
        verify(live, targetId);
        return live;
    }

    private void verify(List<Item> live, String targetId) throws Exception {
        require(live.size() == seen.size());
        for (int i = 0; i < live.size(); i++) {
            Item a = seen.get(i), b = live.get(i);
            require(a.node.equals(b.node) && a.start == b.start && a.end == b.end);
            if (a.data.getBoolean("edit")) {
                String value = a.data.getString("value");
                a.data.put("value", b.data.getString("value"));
                require(a.data.toString().equals(b.data.toString()));
                a.data.put("value", value);
                b.data.put("value", b.value());
            }
            if (a.data.toString().equals(b.data.toString())) continue;
            // Live text updates (such as a ticking clock) on a non-interactive node do not make controls stale.
            boolean interactive = a.data.getBoolean("click") || a.data.getBoolean("long")
                || a.data.getBoolean("edit") || a.data.getBoolean("scroll")
                || !"text".equals(a.data.getString("role"));
            require(!interactive && !a.data.getString("id").equals(targetId) && a.box.equals(b.box));
        }
    }

    private JSONObject click(String id, BooleanSupplier stopped) throws Exception {
        require(seenComplete);
        Rect bounds = new Rect();
        List<Item> live = scan(bounds);
        Item target = Control.find(seen, live, id);
        require(complete && target != null && target.node.isEnabled());
        boolean direct = target.node.getActionList().contains(AccessibilityAction.ACTION_CLICK);
        service.avoid(target.box);
        if (direct) activeWindow();
        else {
            // A coordinate fallback still needs the entire original layout.
            require(area.equals(bounds));
            verify(live, id);
            check();
        }
        require(!stopped.getAsBoolean());
        long before = service.changes;
        seen = null;
        try {
            Rect r = target.box;
            boolean sent = direct ? target.node.performAction(AccessibilityNodeInfo.ACTION_CLICK)
                : gesture(r.centerX(), r.centerY(), r.centerX(), r.centerY(), "tap", stopped);
            return sent ? ok(service.changed(before, stopped)) : error("failed");
        } catch (Exception uncertain) {
            // Dispatch may already have succeeded. Never invite a retry.
            return error("failed");
        }
    }

    private JSONObject act(JSONObject q, BooleanSupplier stopped) throws Exception {
        String action = q.getString("op");
        String targetId = q.optString("id");
        List<Item> live = fresh(targetId);
        if (action.equals("picture")) {
            require(clean && Build.VERSION.SDK_INT >= 34 && !stopped.getAsBoolean());
            Object image = picture(true);
            if (image instanceof String) return error((String) image);
            fresh("");
            require(clean && !stopped.getAsBoolean());
            return ok(image);
        }
        seen = null;
        long before = service.changes;
        Item target = null;
        for (Item item : live) if (item.data.getString("id").equals(targetId)) target = item;
        check();
        require(!stopped.getAsBoolean());
        boolean sent;
        if (action.startsWith("swipe") || action.startsWith("pinch")) {
            sent = touch(action, stopped);
        } else if (action.equals("drag") || action.equals("tap") || action.equals("long") || action.equals("doubletap")) {
            int x = q.getInt("x"), y = q.getInt("y");
            service.avoid(new Rect(x,y,x+1,y+1));
            if (action.equals("long") && target != null && target.node.isLongClickable()) {
                require(target.node.isEnabled() && target.box.contains(x, y));
                check();
                require(!stopped.getAsBoolean());
                sent = target.node.performAction(AccessibilityNodeInfo.ACTION_LONG_CLICK);
            } else if (action.equals("doubletap")) {
                sent = doubleTap(x, y, stopped);
            } else sent = gesture(x, y, q.optInt("tx", x), q.optInt("ty", y), action, stopped);
        } else {
            require(target != null && target.node.isEnabled());
            AccessibilityNodeInfo n = target.node;
            Rect r = target.box;
            switch (action) {
                case "focus": sent = n.performAction(AccessibilityNodeInfo.ACTION_FOCUS); break;
                case "scroll":
                    boolean down = q.getBoolean("down");
                    AccessibilityAction scroll = down ? AccessibilityAction.ACTION_SCROLL_FORWARD : AccessibilityAction.ACTION_SCROLL_BACKWARD;
                    AccessibilityAction vertical = down ? AccessibilityAction.ACTION_SCROLL_DOWN : AccessibilityAction.ACTION_SCROLL_UP;
                    int dy = (down ? 1 : -1) * r.height() / 3;
                    if (n.getActionList().contains(vertical)) sent = n.performAction(vertical.getId());
                    else if (n.getActionList().contains(scroll)) sent = n.performAction(scroll.getId());
                    else sent = gesture(r.centerX(), r.centerY() + dy, r.centerX(), r.centerY() - dy, "swipe", stopped);
                    break;
                case "enter":
                    require(n.isFocused() && target.data.getBoolean("edit"));
                    sent = n.performAction(AccessibilityAction.ACTION_IME_ENTER.getId());
                    break;
                case "next": {
                    require(n.isFocused() && target.data.getBoolean("edit"));
                    AccessibilityNodeInfo nextNode = n.focusSearch(android.view.View.FOCUS_FORWARD);
                    sent = nextNode != null && nextNode.performAction(AccessibilityNodeInfo.ACTION_FOCUS);
                    break;
                }
                case "delete": {
                    require(n.isFocused() && target.data.getBoolean("edit"));
                    String old = target.data.getString("value");
                    int a = target.start, b = target.end;
                    if (a < 0 && b < 0) { a = old.length(); b = old.length(); }
                    require(a >= 0 && b >= a && b <= old.length());
                    int cut = b > a ? a : a > 0 ? Character.offsetByCodePoints(old, a, -1) : 0;
                    String after = old.substring(0, cut) + old.substring(b);
                    Bundle delArgs = new Bundle();
                    delArgs.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, after);
                    sent = n.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, delArgs);
                    if (sent) {
                        Bundle sel = new Bundle();
                        sel.putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT, cut);
                        sel.putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT, cut);
                        n.performAction(AccessibilityNodeInfo.ACTION_SET_SELECTION, sel);
                    }
                    break;
                }
                case "selectall":
                case "copy":
                    require(n.isFocused() && target.data.getBoolean("edit"));
                    String value = target.value();
                    if (action.equals("copy")) {
                        if (target.start < 0 || target.end <= target.start || target.end > value.length()
                            || target.end - target.start > COPY_LIMIT) return error("clipboard");
                        String copied = value.substring(target.start, target.end);
                        if (copied.chars().anyMatch(Character::isISOControl)) return error("clipboard");
                        return ok(copied);
                    }
                    Bundle selection = new Bundle();
                    selection.putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT, 0);
                    selection.putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT, value.length());
                    sent = n.performAction(AccessibilityNodeInfo.ACTION_SET_SELECTION, selection);
                    break;
                case "type":
                case "fill":
                    require(target.data.getBoolean("edit"));
                    String insert = q.getString("text");
                    Bundle args = new Bundle();
                    if (action.equals("type")) {
                        int a = target.start, b = target.end;
                        String old = target.data.getString("value");
                        if (a < 0 && b < 0) { a = old.length(); b = old.length(); }
                        require(n.isFocused() && a >= 0 && b >= a && b <= old.length());
                        insert = old.substring(0, a) + insert + old.substring(b);
                    }
                    args.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, insert);
                    try {
                        if (!n.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, args)) return error("failed");
                        afterScroll = false;
                        return ok(service.changed(before, stopped));
                    } catch (Exception uncertain) {
                        // The edit may already have happened.
                        return error("failed");
                    }
                default: return error("protected");
            }
        }
        if (!sent) return error("failed");
        afterScroll = action.equals("scroll") || action.startsWith("swipe") || action.startsWith("pinch");
        return ok(service.changed(before, stopped));
    }

    private boolean touch(String action, BooleanSupplier stopped) throws Exception {
        int x = area.centerX(), y = area.centerY();
        int dx = area.width() / 4, dy = area.height() / 4;
        require(dx > 2 && dy > 2);
        switch (action) {
            case "swipeleft": return gesture(x+dx, y, x-dx, y, "swipe", stopped);
            case "swiperight": return gesture(x-dx, y, x+dx, y, "swipe", stopped);
            case "swipeup": return gesture(x, y+dy, x, y-dy, "swipe", stopped);
            case "swipedown": return gesture(x, y-dy, x, y+dy, "swipe", stopped);
            case "pinchin":
            case "pinchout":
                int far = Math.min(dx, dy), near = Math.max(2, far / 3);
                int from = action.equals("pinchin") ? far : near;
                int to = action.equals("pinchin") ? near : far;
                return strokes(stopped, 320, true, new int[]{x-from,y,x-to,y}, new int[]{x+from,y,x+to,y});
            default: return false;
        }
    }

    private boolean doubleTap(int x, int y, BooleanSupplier stopped) throws Exception {
        require(clean && area.contains(x, y));
        Rect path = new Rect(x, y, x + 1, y + 1);
        service.avoid(path);
        for (AccessibilityWindowInfo w : service.getWindows()) {
            if (w.getId() == window) break;
            if (w.getType() == AccessibilityWindowInfo.TYPE_ACCESSIBILITY_OVERLAY
                && service.getPackageName().equals(Hands.windowPackage(w))) continue;
            Rect r = new Rect();
            w.getBoundsInScreen(r);
            require(!Rect.intersects(path, r));
        }
        Path first = new Path();
        first.moveTo(x, y);
        Path second = new Path();
        second.moveTo(x, y);
        GestureDescription built = new GestureDescription.Builder()
            .addStroke(new GestureDescription.StrokeDescription(first, 0, 50))
            .addStroke(new GestureDescription.StrokeDescription(second, 110, 50))
            .build();
        return dispatchOnce(built, 160, stopped);
    }

    private boolean gesture(int x, int y, int tx, int ty, String kind, BooleanSupplier stopped) throws Exception {
        long duration = kind.equals("tap") ? 60 : kind.equals("swipe") ? 270 : 700;
        return strokes(stopped, duration, kind.equals("swipe"), new int[]{x,y,tx,ty});
    }

    private boolean dispatchOnce(GestureDescription built, long duration, BooleanSupplier stopped) throws Exception {
        CompletableFuture<Boolean> done = new CompletableFuture<>();
        check();
        service.markAgentGesture(duration);
        require(!stopped.getAsBoolean());
        if (!service.dispatchGesture(built, new AccessibilityService.GestureResultCallback() {
            @Override public void onCompleted(GestureDescription g) { done.complete(true); }
            @Override public void onCancelled(GestureDescription g) { done.complete(false); }
        }, null)) return false;
        return done.get(1500, TimeUnit.MILLISECONDS);
    }

    private boolean strokes(BooleanSupplier stopped, long duration, boolean retryCancelled, int[]... paths) throws Exception {
        require(clean);
        Rect path = new Rect();
        GestureDescription.Builder gesture = new GestureDescription.Builder();
        for (int[] points : paths) {
            int x = points[0], y = points[1], tx = points[2], ty = points[3];
            require(area.contains(x, y) && area.contains(tx, ty));
            path.union(Math.min(x, tx), Math.min(y, ty), Math.max(x, tx) + 1, Math.max(y, ty) + 1);
            Path p = new Path();
            p.moveTo(x, y);
            if (x != tx || y != ty) p.lineTo(tx, ty);
            gesture.addStroke(new GestureDescription.StrokeDescription(p, 0, duration));
        }
        service.avoid(path);
        for (AccessibilityWindowInfo w : service.getWindows()) {
            if (w.getId() == window) break;
            if (w.getType() == AccessibilityWindowInfo.TYPE_ACCESSIBILITY_OVERLAY
                && service.getPackageName().equals(Hands.windowPackage(w))) continue;
            Rect r = new Rect();
            w.getBoundsInScreen(r);
            require(!Rect.intersects(path, r));
        }
        GestureDescription built = gesture.build();
        long changesBefore = service.changes;
        long scrollBefore = scrollChanges;
        long windowsBefore = service.windowChanges;
        if (dispatchOnce(built, duration, stopped)) return true;
        // A busy phone can cancel a swipe or pinch before anything moves; try once more only when untouched.
        if (retryCancelled && !stopped.getAsBoolean()
            && service.changes == changesBefore && scrollChanges == scrollBefore && service.windowChanges == windowsBefore) {
            return dispatchOnce(built, duration, stopped);
        }
        return false;
    }

    private JSONObject encode(Bitmap source) throws Exception {
        float scale = Math.min(1f, 960f / Math.max(source.getWidth(), source.getHeight()));
        int w = Math.round(source.getWidth() * scale), h = Math.round(source.getHeight() * scale);
        Bitmap b = Bitmap.createScaledBitmap(source, w, h, true);
        try {
            java.io.ByteArrayOutputStream bytes = new java.io.ByteArrayOutputStream();
            require(b.compress(Bitmap.CompressFormat.JPEG, 82, bytes) && bytes.size() < 700000);
            int tw = Math.max(1, w / 8), th = Math.max(1, h / 8);
            Bitmap small = Bitmap.createScaledBitmap(b, tw, th, true);
            byte[] thumb = new byte[tw * th];
            for (int i = 0; i < thumb.length; ++i) {
                int c = small.getPixel(i % tw, i / tw);
                thumb[i] = (byte) (((c >> 16 & 255) + 2 * (c >> 8 & 255) + (c & 255)) / 4);
            }
            if (small != b) small.recycle();
            return new JSONObject().put("thumb", android.util.Base64.encodeToString(thumb, android.util.Base64.NO_WRAP))
                .put("jpeg", android.util.Base64.encodeToString(bytes.toByteArray(), android.util.Base64.NO_WRAP))
                .put("rect", new JSONArray(new int[]{area.left, area.top, area.width(), area.height()}));
        } finally { if (b != source) b.recycle(); }
    }
}
