package org.openfall;

import android.accessibilityservice.AccessibilityService;
import android.accessibilityservice.GestureDescription;
import android.app.KeyguardManager;
import android.content.pm.ApplicationInfo;
import android.graphics.Bitmap;
import android.graphics.Path;
import android.graphics.Rect;
import android.hardware.HardwareBuffer;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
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
    final Hands service;
    final String owner;
    final int window;
    final String activity;
    private String verdict;
    private long ticket;
    private List<Item> seen;
    private boolean clean;
    private Rect area;
    private long deadline;
    private int count;
    private int size;

    Screen(Hands s, String pkg, int id, String name) {
        service = s; owner = pkg; window = id; activity = name;
    }

    private static void require(boolean ok) {
        if (!ok) throw new SecurityException();
    }

    private Rect current() throws Exception {
        require(service.front == this && window >= 0 && Turn.external(service.getPackageName(),owner)
            && !service.getSystemService(KeyguardManager.class).isKeyguardLocked());
        ApplicationInfo app = service.getPackageManager().getApplicationInfo(owner,0);
        require((app.flags & (ApplicationInfo.FLAG_SYSTEM | ApplicationInfo.FLAG_UPDATED_SYSTEM_APP)) == 0);
        for (AccessibilityWindowInfo w : service.getWindows()) {
            if (!w.isActive()) continue;
            require(w.isFocused() && w.getId() == window && w.getType() == AccessibilityWindowInfo.TYPE_APPLICATION);
            Rect bounds = new Rect();
            w.getBoundsInScreen(bounds);
            require(!bounds.isEmpty());
            return bounds;
        }
        throw new SecurityException();
    }

    private void check() throws Exception { require(current().equals(area)); }

    private void picture(CompletableFuture<Object> answer, boolean model, boolean retry) {
        if (answer.isDone()) return;
        try {
            check();
            AccessibilityService.TakeScreenshotCallback callback = new AccessibilityService.TakeScreenshotCallback() {
                @Override public void onFailure(int code) {
                    if (retry && code == AccessibilityService.ERROR_TAKE_SCREENSHOT_INTERVAL_TIME_SHORT) {
                        new Handler(service.getMainLooper()).postDelayed(() -> picture(answer,model,false), 1100);
                    } else answer.complete(code == AccessibilityService.ERROR_TAKE_SCREENSHOT_SECURE_WINDOW ? "secure" : "unknown");
                }
                @Override public void onSuccess(AccessibilityService.ScreenshotResult result) {
                    try (HardwareBuffer buffer = result.getHardwareBuffer()) {
                        if (answer.isDone()) return;
                        if (!model && Build.VERSION.SDK_INT >= 34) { answer.complete("public"); return; }
                        Bitmap hardware = Bitmap.wrapHardwareBuffer(buffer,result.getColorSpace());
                        require(hardware != null);
                        Bitmap pixels;
                        try { pixels = hardware.copy(Bitmap.Config.ARGB_8888,false); }
                        finally { hardware.recycle(); }
                        try { answer.complete(model ? encode(pixels) : probe(pixels)); }
                        finally { pixels.recycle(); }
                    } catch (Exception failed) { answer.complete("unknown"); }
                }
            };
            if (Build.VERSION.SDK_INT >= 34) service.takeScreenshotOfWindow(window,Runnable::run,callback);
            else service.takeScreenshot(Display.DEFAULT_DISPLAY,Runnable::run,callback);
        } catch (Exception failed) { answer.complete("unknown"); }
    }

    private Object picture(boolean model) throws Exception {
        CompletableFuture<Object> answer = new CompletableFuture<>();
        picture(answer,model,true);
        try { return answer.get(3,TimeUnit.SECONDS); }
        catch (java.util.concurrent.TimeoutException timeout) { answer.cancel(false); return "unknown"; }
    }

    private String probe(Bitmap pixels) {
        Rect region = new Rect(area);
        require(new Rect(0,0,pixels.getWidth(),pixels.getHeight()).contains(region));
        // Exclude bars, keyboards and overlays from evidence of non-black pixels.
        for (AccessibilityWindowInfo w : service.getWindows()) {
            if (w.getId() == window) break;
            Rect cover = new Rect();
            w.getBoundsInScreen(cover);
            if (!Rect.intersects(region,cover)) continue;
            if (cover.top <= region.top) region.top = cover.bottom;
            else region.bottom = cover.top;
        }
        require(!region.isEmpty());
        int[] row = new int[region.width()];
        for (int y = region.top; y < region.bottom; ++y) {
            pixels.getPixels(row,0,row.length,region.left,y,row.length,1);
            for (int pixel : row) if ((pixel & 0xffffff) != 0) return "public";
        }
        return "secure";
    }

    private static String text(CharSequence value) { return value == null ? "" : value.toString(); }
    private static boolean hidden(AccessibilityNodeInfo n) {
        if (n.isPassword() || (Build.VERSION.SDK_INT >= 34 && n.isAccessibilityDataSensitive())) return true;
        int input = n.getInputType();
        int kind = input & InputType.TYPE_MASK_CLASS;
        int variant = input & InputType.TYPE_MASK_VARIATION;
        if (kind == InputType.TYPE_CLASS_NUMBER) return true;
        return kind == InputType.TYPE_CLASS_TEXT && (variant == InputType.TYPE_TEXT_VARIATION_PASSWORD
            || variant == InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD || variant == InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD);
    }

    private static final class Item {
        final AccessibilityNodeInfo node;
        final JSONObject data;
        final Rect box;
        final int start, end;
        Item(AccessibilityNodeInfo n, Rect r, JSONObject d) {
            node = n; box = r; data = d;
            start = n.getTextSelectionStart(); end = n.getTextSelectionEnd();
        }
        String value() {
            return node.isShowingHintText() ? "" : text(node.getText());
        }
    }

    private void visit(AccessibilityNodeInfo n, String id, int depth, List<Item> items) throws Exception {
        if (++count > 1024 || depth > 40 || SystemClock.uptimeMillis() > deadline) { clean = false; return; }
        require(n.getWindowId() == window && owner.contentEquals(text(n.getPackageName())));
        if (hidden(n)) { clean = false; return; }
        Rect r = new Rect();
        n.getBoundsInScreen(r);
        if (n.isVisibleToUser() && r.intersect(area)) {
            boolean edit = n.isEditable() || n.getActionList().contains(AccessibilityAction.ACTION_SET_TEXT);
            String hint = text(n.getHintText());
            String name = text(n.getContentDescription());
            String label = text(n.getViewIdResourceName());
            if (edit) {
                AccessibilityNodeInfo by = n.getLabeledBy();
                if (by != null) {
                    String lt = text(by.getText());
                    if (!lt.isEmpty()) name = (name + " " + lt).trim();
                }
                if (!hint.isEmpty()) name = (name + " " + hint).trim();
                if (name.isEmpty()) name = label.substring(label.lastIndexOf('/')+1);
                if (name.isEmpty()) { clean = false; return; }
            } else if (name.isEmpty()) name = text(n.getText());
            String value = n.isCheckable() ? (n.isChecked() ? "on" : "off") : text(n.getStateDescription());
            String role = edit ? "textfield" : n.isCheckable() ? "checkbox" : n.isClickable() ? "button"
                : n.isScrollable() ? "scroll" : n.isHeading() ? "heading" : "text";
            if (edit || !name.isEmpty() || n.isClickable() || n.isLongClickable() || n.isScrollable() || n.isCheckable()) {
                JSONObject d = new JSONObject().put("id",id).put("role",role).put("name",name).put("value",value)
                    .put("label",label).put("bounds",new JSONArray(new int[]{r.left,r.top,r.right,r.bottom}))
                    .put("enabled",n.isEnabled()).put("focused",n.isFocused()).put("selected",n.isSelected())
                    .put("click",n.isClickable()).put("long",n.isLongClickable()).put("edit",edit)
                    .put("scroll",n.isScrollable()).put("sensitive",false);
                require((size += d.toString().length()) < 250000);
                items.add(new Item(n,r,d));
            }
        }
        int children = n.getChildCount();
        for (int i = 0; i < children; ++i) {
            AccessibilityNodeInfo child = n.getChild(i);
            if (child == null) continue;
            visit(child,id+"."+i,depth+1,items);
        }
    }

    private List<Item> scan() throws Exception {
        check();
        count = size = 0;
        deadline = SystemClock.uptimeMillis()+450;
        List<Item> items = new ArrayList<>();
        AccessibilityNodeInfo root = service.getRootInActiveWindow();
        require(root != null && root.refresh());
        visit(root,"0",0,items);
        check();
        return items;
    }

    private JSONObject error(String reason) throws Exception { return new JSONObject().put("error",reason); }
    private JSONObject ok(Object value) throws Exception { return new JSONObject().put("ok",true).put("data",value); }

    synchronized JSONObject request(JSONObject q, BooleanSupplier stopped) throws Exception {
        require(owner.equals(q.getString("package")) && window == q.getInt("window") && !stopped.getAsBoolean());
        String op = q.getString("op");
        if (op.equals("tree")) {
            seen = null;
            area = current();
            if (verdict == null) verdict = (String)picture(false);
            if (!"public".equals(verdict)) return error(verdict);
            clean = true;
            List<Item> items = scan();
            JSONArray nodes = new JSONArray();
            for (Item item : items) nodes.put(item.data);
            ticket = Hands.serial.incrementAndGet();
            seen = items;
            return ok(new JSONObject().put("public",true).put("package",owner).put("window",window)
                .put("ticket",ticket).put("nodes",nodes));
        }
        require(seen != null && ticket == q.getLong("ticket"));
        check();
        if (op.equals("values")) {
            JSONObject values = new JSONObject();
            for (Item item : seen) if (item.data.getBoolean("edit")) {
                String value = item.value();
                require((size += value.length()) < 250000);
                item.data.put("value",value);
                values.put(item.data.getString("id"),value);
            }
            check();
            return ok(values);
        }
        return act(q,stopped);
    }

    private List<Item> fresh() throws Exception {
        List<Item> live = scan();
        require(live.size() == seen.size());
        for (int i = 0; i < live.size(); i++) {
            Item a = seen.get(i), b = live.get(i);
            require(a.node.equals(b.node) && a.start == b.start && a.end == b.end);
            if (a.data.getBoolean("edit")) {
                String value = a.data.getString("value");
                a.data.put("value",b.data.getString("value"));
                require(a.data.toString().equals(b.data.toString()));
                a.data.put("value",value);
                b.data.put("value",b.value());
            }
            require(a.data.toString().equals(b.data.toString()));
        }
        return live;
    }

    private JSONObject act(JSONObject q, BooleanSupplier stopped) throws Exception {
        String action = q.getString("op");
        List<Item> live = fresh();
        if (action.equals("picture")) {
            require(clean && Build.VERSION.SDK_INT >= 34 && !stopped.getAsBoolean());
            Object image = picture(true);
            if (image instanceof String) return error((String)image);
            fresh();
            require(clean && !stopped.getAsBoolean());
            return ok(image);
        }
        seen = null;
        long before = service.changes;
        Item target = null;
        for (Item item : live) if (item.data.getString("id").equals(q.optString("id"))) target = item;
        check();
        require(!stopped.getAsBoolean());
        boolean sent;
        if (action.equals("drag") || action.equals("tap") || action.equals("long")) {
            int x = q.getInt("x"), y = q.getInt("y");
            if (action.equals("long") && target != null && target.node.isLongClickable()) {
                require(target.node.isEnabled() && target.box.contains(x,y));
                sent = target.node.performAction(AccessibilityNodeInfo.ACTION_LONG_CLICK);
            } else sent = gesture(x,y,q.optInt("tx",x),q.optInt("ty",y),action,stopped);
        } else {
            require(target != null && target.node.isEnabled());
            AccessibilityNodeInfo n = target.node;
            Rect r = target.box;
            switch (action) {
                case "focus": sent = n.performAction(AccessibilityNodeInfo.ACTION_FOCUS); break;
                case "click":
                    sent = n.getActionList().contains(AccessibilityAction.ACTION_CLICK)
                        ? n.performAction(AccessibilityNodeInfo.ACTION_CLICK)
                        : gesture(r.centerX(),r.centerY(),r.centerX(),r.centerY(),"tap",stopped);
                    break;
                case "scroll":
                    boolean down = q.getBoolean("down");
                    AccessibilityAction scroll = down ? AccessibilityAction.ACTION_SCROLL_FORWARD : AccessibilityAction.ACTION_SCROLL_BACKWARD;
                    AccessibilityAction vertical = down ? AccessibilityAction.ACTION_SCROLL_DOWN : AccessibilityAction.ACTION_SCROLL_UP;
                    int dy = (down ? 1 : -1)*r.height()/3;
                    if (n.getActionList().contains(vertical)) sent = n.performAction(vertical.getId());
                    else if (n.getActionList().contains(scroll)) sent = n.performAction(scroll.getId());
                    else sent = gesture(r.centerX(),r.centerY()+dy,r.centerX(),r.centerY()-dy,"swipe",stopped);
                    break;
                case "enter":
                    require(n.isFocused() && target.data.getBoolean("edit"));
                    sent = n.performAction(AccessibilityAction.ACTION_IME_ENTER.getId());
                    break;
                case "type":
                case "fill":
                    require(target.data.getBoolean("edit"));
                    String insert = q.getString("text");
                    Bundle args = new Bundle();
                    if (action.equals("type")) {
                        int a = target.start, b = target.end;
                        String old = target.data.getString("value");
                        require(n.isFocused() && a >= 0 && b >= a && b <= old.length());
                        insert = old.substring(0,a)+insert+old.substring(b);
                    }
                    args.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE,insert);
                    sent = n.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT,args);
                    break;
                default: return error("protected");
            }
        }
        if (!sent) return error("failed");
        return ok(service.changed(before,stopped));
    }

    private boolean gesture(int x, int y, int tx, int ty, String kind, BooleanSupplier stopped) throws Exception {
        require(clean && area.contains(x,y) && area.contains(tx,ty));
        Rect path = new Rect(Math.min(x,tx),Math.min(y,ty),Math.max(x,tx)+1,Math.max(y,ty)+1);
        for (AccessibilityWindowInfo w : service.getWindows()) {
            if (w.getId() == window) break;
            Rect r = new Rect();
            w.getBoundsInScreen(r);
            require(!Rect.intersects(path,r));
        }
        Path p = new Path();
        p.moveTo(x,y);
        if (x != tx || y != ty) p.lineTo(tx,ty);
        long duration = kind.equals("tap") ? 60 : kind.equals("swipe") ? 270 : 700;
        GestureDescription g = new GestureDescription.Builder()
            .addStroke(new GestureDescription.StrokeDescription(p,0,duration)).build();
        CompletableFuture<Boolean> done = new CompletableFuture<>();
        check();
        require(!stopped.getAsBoolean());
        if (!service.dispatchGesture(g,new AccessibilityService.GestureResultCallback() {
            @Override public void onCompleted(GestureDescription g) { done.complete(true); }
            @Override public void onCancelled(GestureDescription g) { done.complete(false); }
        },null)) return false;
        return done.get(1500,TimeUnit.MILLISECONDS);
    }

    private JSONObject encode(Bitmap source) throws Exception {
        float scale = Math.min(1f, 960f / Math.max(source.getWidth(),source.getHeight()));
        int w = Math.round(source.getWidth()*scale), h = Math.round(source.getHeight()*scale);
        Bitmap b = Bitmap.createScaledBitmap(source,w,h,true);
        try {
            java.io.ByteArrayOutputStream bytes = new java.io.ByteArrayOutputStream();
            require(b.compress(Bitmap.CompressFormat.JPEG,82,bytes) && bytes.size() < 700000);
            int tw = Math.max(1,w/8), th = Math.max(1,h/8);
            Bitmap small = Bitmap.createScaledBitmap(b,tw,th,true);
            byte[] thumb = new byte[tw*th];
            for (int i = 0; i < thumb.length; ++i) {
                int c = small.getPixel(i%tw,i/tw);
                thumb[i] = (byte)(((c>>16 & 255)+2*(c>>8 & 255)+(c & 255))/4);
            }
            if (small != b) small.recycle();
            return new JSONObject().put("thumb",android.util.Base64.encodeToString(thumb,android.util.Base64.NO_WRAP))
                .put("jpeg",android.util.Base64.encodeToString(bytes.toByteArray(),android.util.Base64.NO_WRAP))
                .put("rect",new JSONArray(new int[]{area.left,area.top,area.width(),area.height()}));
        } finally { if (b != source) b.recycle(); }
    }
}
