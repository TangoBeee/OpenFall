package org.openfall;

import android.accessibilityservice.AccessibilityService;
import android.accessibilityservice.GestureDescription;
import android.graphics.Bitmap;
import android.graphics.Path;
import android.graphics.Rect;
import android.hardware.HardwareBuffer;
import android.media.Image;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.SystemClock;
import android.view.Display;
import android.view.WindowManager;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityWindowInfo;
import java.io.BufferedInputStream;
import java.io.OutputStream;
import java.nio.ByteBuffer;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.List;
import java.util.function.BooleanSupplier;
import org.json.JSONArray;
import org.json.JSONObject;

// Eyes and one finger for what moves by itself, in the one window it began in.
final class Play {
    static final int SIDE = 960;
    // Android refuses more than three single pictures a second.
    private static final long APART = 340;
    private enum Kind { DOWN, MOVE, UP }
    private record Touch(Kind kind, float x, float y, int ms) {}
    private record Picture(long n, int w, int h, byte[] rgba, long began) {}
    private static final class Refused extends Exception {
        Refused(String why) { super(why); }
    }

    private final Hands service;
    private final Session session;
    private final BooleanSupplier stopped;
    private final String owner;
    private final int window;
    private final Rect bounds = new Rect(), area, screen;
    private final HandlerThread eyesThread = new HandlerThread("Openfall eyes"), fingerThread = new HandlerThread("Openfall finger"),
        guardThread = new HandlerThread("Openfall guard");
    private final Handler eyes, finger, guard;
    private volatile boolean closed;
    private Picture last;
    private String refused;
    private boolean shooting;
    private int shot, misses;
    private volatile long asked;
    private PlayScreen stream;
    // The finger.
    private final ArrayDeque<Touch> queue = new ArrayDeque<>();
    private GestureDescription.StrokeDescription stroke;
    private float atX, atY;
    private boolean busy, lifting;
    private long tappedAt;
    private int sent;
    private long touchedAt, cancelledAt = -10000, since = SystemClock.uptimeMillis();
    private boolean taken;
    // What lies above the window, and when that was looked at.
    private volatile List<Rect> above = List.of(), ours = List.of();
    private volatile long checkedAt, checkedChange = -1;
    private final Object looking = new Object();

    private Play(Hands service, Session session, JSONObject q, BooleanSupplier stopped) throws Exception {
        this.service = service;
        this.session = session;
        this.stopped = stopped;
        owner = q.getString("package");
        window = q.getInt("window");
        AccessibilityWindowInfo w = service.activeWindow();
        if (w == null) throw new Refused("stale");
        w.getBoundsInScreen(bounds);
        screen = service.getSystemService(WindowManager.class).getMaximumWindowMetrics().getBounds();
        check();
        area = field(w);
        eyesThread.start();
        fingerThread.start();
        eyes = new Handler(eyesThread.getLooper());
        finger = new Handler(fingerThread.getLooper());
        guardThread.start();
        guard = new Handler(guardThread.getLooper());
        guard.post(this::watch);
    }

    /** Serves one engine until it leaves. */
    static void serve(Session session, BufferedInputStream in, OutputStream out, BooleanSupplier stopped) throws Exception {
        Play p = null;
        try {
            while (!stopped.getAsBoolean()) {
                JSONObject q = Bridge.read(in);
                byte[] pixels = null;
                JSONObject reply = new JSONObject();
                try {
                    Object data;
                    if (p == null) {
                        Hands service = Hands.currentService();
                        if (service == null) throw new Refused("service");
                        if (!"begin".equals(q.getString("op"))) throw new Refused("stale");
                        p = new Play(service,session,q,stopped);
                        p.see(PlayScreen.current);
                        data = new JSONObject().put("place",new JSONArray(new int[]{p.area.left,p.area.top,p.area.width(),p.area.height()}))
                            .put("streams",p.stream != null);
                    } else if ("frame".equals(q.getString("op"))) {
                        Picture now = p.frame(q.getLong("after"),q.getLong("wait"));
                        if (now == null) data = new JSONObject().put("same",true).put("fresh",p.fresh());
                        else {
                            pixels = p.masked(now);                            data = new JSONObject().put("n",now.n).put("w",now.w).put("h",now.h).put("fresh",p.fresh()).put("streams",p.stream != null);
                        }
                    } else data = p.act(q);
                    reply.put("ok",true).put("data",data);
                } catch (Refused why) { reply.put("error",why.getMessage()); }
                catch (RuntimeException | org.json.JSONException failed) { reply.put("error","unknown"); pixels = null; }
                Bridge.send(out,reply);
                if (pixels != null) { out.write(pixels); out.flush(); }
            }
        } finally { if (p != null) p.close(); }
    }

    // The page in a browser, all between the bars elsewhere.
    private Rect field(AccessibilityWindowInfo w) {
        Rect all = new Rect(bounds);
        for (Rect r : above) {
            if (r.width() < bounds.width() || r.height() * 4 > bounds.height()) continue;
            if (r.top <= all.top) all.top = Math.max(all.top,r.bottom);
            else if (r.bottom >= all.bottom) all.bottom = Math.min(all.bottom,r.top);
        }
        ArrayDeque<AccessibilityNodeInfo> todo = new ArrayDeque<>();
        AccessibilityNodeInfo root = w.getRoot();
        if (root != null) todo.add(root);
        for (int seen = 0; !todo.isEmpty() && seen < 200; seen++) {
            AccessibilityNodeInfo n = todo.poll();
            if (String.valueOf(n.getClassName()).endsWith("WebView") && n.isVisibleToUser()) {
                Rect r = new Rect();
                n.getBoundsInScreen(r);
                if (r.intersect(all) && (long)r.width() * r.height() * 5 > 2L * all.width() * all.height()) return r;
            }
            for (int i = 0; i < Math.min(n.getChildCount(),32); i++) {
                AccessibilityNodeInfo child = n.getChild(i);
                if (child != null) todo.add(child);
            }
        }
        return all;
    }

    // Asking Android takes longer than a picture may: that is done beside, and here only what came of it is read.
    private void watch() {
        if (closed) return;
        if (SystemClock.uptimeMillis() - asked < 1000) try { examine(service.windowChanges); }
        catch (Refused | RuntimeException told) { checkedAt = 0; }
        guard.postDelayed(this::watch,35);
    }

    private void check() throws Refused {
        if (closed) throw new Refused("protected");
        long change = service.windowChanges;
        // Android says itself when a window comes, goes or moves. A slow answer holds nothing up.
        if (change != checkedChange || SystemClock.uptimeMillis() - checkedAt > 400) examine(change);
    }

    // Still this window, in front, at its place, and one that may be seen.
    private void examine(long change) throws Refused { synchronized (looking) {
        long now = SystemClock.uptimeMillis();
        if (service.locked()) throw new Refused("locked");
        if (closed || service.blocked(stopped)) throw new Refused("protected");
        List<AccessibilityWindowInfo> all = service.getWindows();
        AccessibilityWindowInfo w = service.activeWindow();
        Rect r = new Rect();
        if (w != null) w.getBoundsInScreen(r);
        if (w == null || w.getId() != window || !owner.equals(Hands.windowPackage(w)) || !r.equals(bounds)) throw new Refused("stale");
        if (!service.allowed(owner,service.activityOf(window),w)) throw new Refused("protected");
        if (service.secureWindow() == window) throw new Refused("secure");
        List<Rect> others = new ArrayList<>(), own = new ArrayList<>();
        for (AccessibilityWindowInfo o : all) {
            if (o.getId() == window) break;
            Rect cover = new Rect();
            o.getBoundsInScreen(cover);
            if (cover.isEmpty() || !Rect.intersects(cover,bounds) || service.draws(o.getId())) continue;
            boolean mine = o.getType() == AccessibilityWindowInfo.TYPE_ACCESSIBILITY_OVERLAY
                && service.getPackageName().equals(Hands.windowPackage(o));
            (mine ? own : others).add(cover);
        }
        above = others;
        ours = own;
        checkedAt = now;
        checkedChange = change;
    } }

    // Pictures.

    private Picture frame(long after, long wait) throws Exception {
        asked = SystemClock.uptimeMillis();
        check();
        return next(after,wait);
    }
    private synchronized Picture next(long after, long wait) throws Exception {
        long now = SystemClock.uptimeMillis(), end = now + Math.min(wait,3000);
        asked = now;
        if (stream != null && PlayScreen.current != stream) see(null);
        if (stream == null && !shooting) { shooting = true; misses = 0; eyes.post(this::shoot); }
        while (!closed && !stopped.getAsBoolean()) {
            if (refused != null) throw new Refused(refused);
            // What was seen before the last touch says nothing about what came of it.
            if (last != null && last.n > after && (wait == 0 || !busy && queue.isEmpty() && last.began >= touchedAt)) break;
            long left = end - SystemClock.uptimeMillis();
            if (left <= 0) break;
            wait(left);
        }
        return last != null && last.n > after ? last : null;
    }

    // Whether it can show what came of the last tap. The screen is drawn anew only when something changes.
    private synchronized boolean fresh() {
        return !lifting && last != null && (last.began >= tappedAt || stream != null && SystemClock.uptimeMillis() - tappedAt > 60);
    }

    private synchronized void put(int w, int h, byte[] rgba, long began) {
        last = new Picture(last == null ? 1 : last.n + 1,w,h,rgba,began);
        misses = 0;
        notifyAll();
    }

    // Other windows are no part of the game, whatever stands in them.
    private byte[] masked(Picture p) throws Refused {
        if (stream == null && Build.VERSION.SDK_INT >= 34) return p.rgba;
        check();
        byte[] out = p.rgba;
        for (List<Rect> all : List.of(above,ours)) for (Rect r : all) {
            Rect cut = new Rect(r);
            if (!cut.intersect(area)) continue;
            if (out == p.rgba) out = out.clone();
            int left = (cut.left - area.left) * p.w / area.width(), right = Math.min(p.w,(cut.right - area.left) * p.w / area.width() + 1);
            int top = (cut.top - area.top) * p.h / area.height(), bottom = Math.min(p.h,(cut.bottom - area.top) * p.h / area.height() + 1);
            for (int y = top; y < bottom; y++) java.util.Arrays.fill(out,(y * p.w + left) * 4,(y * p.w + right) * 4,(byte)128);
        }
        return out;
    }

    private void shoot() {
        int id;
        synchronized (this) {
            if (closed || stream != null || SystemClock.uptimeMillis() - asked > 800) { shooting = false; return; }
            id = ++shot;
        }
        long began = SystemClock.uptimeMillis();
        AccessibilityService.TakeScreenshotCallback answer = new AccessibilityService.TakeScreenshotCallback() {
            @Override public void onSuccess(AccessibilityService.ScreenshotResult result) {
                try (HardwareBuffer buffer = result.getHardwareBuffer()) {
                    if (!current(id)) return;
                    Bitmap hard = Bitmap.wrapHardwareBuffer(buffer,result.getColorSpace());
                    if (hard == null) { again(id,100,true); return; }
                    Bitmap soft = hard.copy(Bitmap.Config.ARGB_8888,false);
                    hard.recycle();
                    pixels(soft,began);
                    again(id,Math.max(1,began + APART - SystemClock.uptimeMillis()),false);
                } catch (RuntimeException | OutOfMemoryError failed) { again(id,150,true); }
            }
            @Override public void onFailure(int code) {
                if (code == AccessibilityService.ERROR_TAKE_SCREENSHOT_SECURE_WINDOW) refuse("secure");
                else again(id,code == AccessibilityService.ERROR_TAKE_SCREENSHOT_INTERVAL_TIME_SHORT ? 40 : 120,
                    code != AccessibilityService.ERROR_TAKE_SCREENSHOT_INTERVAL_TIME_SHORT);
            }
        };
        try {
            if (Build.VERSION.SDK_INT >= 34) service.takeScreenshotOfWindow(window,eyes::post,answer);
            else service.takeScreenshot(Display.DEFAULT_DISPLAY,eyes::post,answer);
            // Now and then Android never answers.
            eyes.postDelayed(() -> again(id,0,true),900);
        } catch (RuntimeException failed) { again(id,150,true); }
    }
    private synchronized boolean current(int id) { return !closed && id == shot; }
    private synchronized void refuse(String why) { refused = why; notifyAll(); }
    private synchronized void again(int id, long in, boolean missed) {
        if (closed || id != shot) return;
        if (missed && ++misses > 8) { refuse("unknown"); return; }
        shot++;
        eyes.postDelayed(this::shoot,in);
    }

    private void pixels(Bitmap all, long began) {
        // Of a window on newer phones, of the whole screen on others.
        Rect whole = Build.VERSION.SDK_INT >= 34 ? bounds : screen;
        float kx = (float)all.getWidth() / whole.width(), ky = (float)all.getHeight() / whole.height();
        int x = Math.max(0,Math.round((area.left - whole.left) * kx)), y = Math.max(0,Math.round((area.top - whole.top) * ky));
        int w = Math.min(all.getWidth() - x,Math.round(area.width() * kx)), h = Math.min(all.getHeight() - y,Math.round(area.height() * ky));
        float k = Math.min(1f,(float)SIDE / Math.max(w,h));
        android.graphics.Matrix scale = new android.graphics.Matrix();
        scale.setScale(k,k);
        Bitmap part = Bitmap.createBitmap(all,x,y,w,h,scale,true);
        try {
            ByteBuffer out = ByteBuffer.allocate(part.getByteCount());
            part.copyPixelsToBuffer(out);
            put(part.getWidth(),part.getHeight(),out.array(),began);
        } finally {
            if (part != all) part.recycle();
            all.recycle();
        }
    }

    // The whole screen as it is drawn, when the person has allowed that.
    private synchronized void see(PlayScreen from) {
        if (stream != null) stream.rest(this);
        stream = from;
        boolean hide = from != null || Build.VERSION.SDK_INT < 34;
        service.hideOverlayForShot(hide);
        if (from == null) return;
        float k = Math.min(1f,(float)SIDE / Math.max(area.width(),area.height()));
        if (!from.show(this,Math.round(screen.width() * k),Math.round(screen.height() * k),eyes)) stream = null;
    }

    void image(Image i) {
        long now = SystemClock.uptimeMillis();
        Image.Plane plane = i.getPlanes()[0];
        ByteBuffer from = plane.getBuffer();
        float kx = (float)i.getWidth() / screen.width(), ky = (float)i.getHeight() / screen.height();
        int x = Math.round((area.left - screen.left) * kx), y = Math.round((area.top - screen.top) * ky);
        int w = Math.min(i.getWidth() - x,Math.round(area.width() * kx)), h = Math.min(i.getHeight() - y,Math.round(area.height() * ky));
        byte[] out = new byte[w * h * 4];
        for (int row = 0; row < h; row++) {
            from.position((y + row) * plane.getRowStride() + x * 4);
            from.get(out,row * w * 4,w * 4);
        }
        put(w,h,out,now);
    }

    // The finger. Android does one stroke at a time: each piece begins when the one before is done.

    private Object act(JSONObject q) throws Exception {
        String op = q.getString("op");
        JSONObject done = new JSONObject();
        if (op.equals("stream")) return allow();
        // Lifting it is always right.
        if (!op.equals("up")) check();
        switch (op) {
            case "free": free(); break;
            case "down": {
                int x = q.getInt("x"), y = q.getInt("y");
                if (!area.contains(x,y)) return done.put("covered",true);
                synchronized (this) { for (Rect r : above) if (r.contains(x,y)) return done.put("covered",true); }
                service.avoid(new Rect(x,y,x + 1,y + 1));
                add(new Touch(Kind.DOWN,x,y,1));
                break;
            }
            case "drag": add(new Touch(Kind.MOVE,within(q.getInt("x"),area.left,area.right),within(q.getInt("y"),area.top,area.bottom),12)); break;
            case "up": add(new Touch(Kind.UP,0,0,1)); break;
            case "wheel": {
                int far = Math.round(q.getInt("lines") * 48 * service.getResources().getDisplayMetrics().density);
                int most = area.height() * 2 / 5, y = area.centerY();
                far = Math.max(-most,Math.min(most,far));
                add(new Touch(Kind.DOWN,area.centerX(),y + far / 2f,1));
                add(new Touch(Kind.MOVE,area.centerX(),y - far / 2f,160));
                add(new Touch(Kind.UP,0,0,1));
                break;
            }
            case "letter": case "enter": {
                AccessibilityNodeInfo n = service.findFocus(AccessibilityNodeInfo.FOCUS_INPUT);
                if (n == null || n.getWindowId() != window || !n.isEditable() || Screen.hidden(n)) throw new Refused("unknown");
                boolean sent;
                if (op.equals("enter")) sent = n.performAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_IME_ENTER.getId());
                else {
                    String before = n.isShowingHintText() || n.getText() == null ? "" : n.getText().toString();
                    Bundle text = new Bundle();
                    text.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE,before + q.getString("text"));
                    sent = n.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT,text);
                }
                if (!sent) throw new Refused("unknown");
                synchronized (this) { touchedAt = SystemClock.uptimeMillis(); }
                break;
            }
            default: throw new Refused("unknown");
        }
        return done;
    }
    private static float within(int v, int from, int to) { return Math.max(from + 1,Math.min(to - 2,v)); }

    private synchronized void free() throws Refused {
        // A stroke of ours that Android never ended.
        if (busy && SystemClock.uptimeMillis() - touchedAt > 1500) cancelled(sent);
        if (taken || service.touchedByPerson() > since) throw new Refused("taken");
    }

    private synchronized void add(Touch t) {
        // Only the newest place counts for a finger that is on its way.
        if (t.kind == Kind.MOVE && !queue.isEmpty() && queue.peekLast().kind == Kind.MOVE) queue.pollLast();
        if (t.kind != Kind.MOVE) { tappedAt = SystemClock.uptimeMillis(); lifting = t.kind == Kind.UP && (busy || stroke != null); }
        queue.add(t);
        pump();
    }

    private synchronized void pump() {
        while (!busy && !queue.isEmpty()) {
            Touch t = queue.poll();
            Path path = new Path();
            if (t.kind == Kind.DOWN) {
                if (stroke != null) { queue.addFirst(t); t = new Touch(Kind.UP,0,0,1); }
            } else if (stroke == null || t.kind == Kind.MOVE && t.x == atX && t.y == atY) continue;
            if (t.kind == Kind.DOWN) {
                path.moveTo(t.x,t.y);
                stroke = new GestureDescription.StrokeDescription(path,0,t.ms,true);
            } else {
                path.moveTo(atX,atY);
                if (t.kind == Kind.MOVE) path.lineTo(t.x,t.y);
                stroke = stroke.continueStroke(path,0,t.ms,t.kind == Kind.MOVE);
            }
            if (t.kind != Kind.UP) { atX = t.x; atY = t.y; }
            GestureDescription built = new GestureDescription.Builder().addStroke(stroke).build();
            if (t.kind == Kind.UP) stroke = null;
            busy = true;
            touchedAt = SystemClock.uptimeMillis();
            service.markAgentGesture(t.ms);
            int id = ++sent;
            if (!service.dispatchGesture(built,new AccessibilityService.GestureResultCallback() {
                @Override public void onCompleted(GestureDescription g) { done(id); }
                @Override public void onCancelled(GestureDescription g) { cancelled(id); }
            },finger)) cancelled(id);
        }
    }
    private synchronized void done(int id) {
        if (id != sent) return;
        busy = false;
        touchedAt = SystemClock.uptimeMillis();
        if (lifting && stroke == null && queue.isEmpty()) { lifting = false; tappedAt = touchedAt; }
        notifyAll();
        pump();
    }
    // The person's own finger ends ours at once. A busy phone does so too, but not twice in a row.
    private synchronized void cancelled(int id) {
        if (id != sent || !busy) return;
        busy = false;
        stroke = null;
        queue.clear();
        lifting = false;
        long now = SystemClock.uptimeMillis();
        if (now - cancelledAt < 2000) taken = true;
        cancelledAt = touchedAt = now;
        notifyAll();
    }

    private boolean allow() throws Exception {
        if (stream != null) return true;
        PlayScreen got = PlayScreen.ask(session,stopped);
        // Until the game is in front again, and their finger was on the question, not on the game.
        for (long end = SystemClock.uptimeMillis() + 3000;;) {
            try { check(); break; }
            catch (Refused notYet) { if (SystemClock.uptimeMillis() > end || stopped.getAsBoolean()) throw notYet; }
            Thread.sleep(40);
        }
        synchronized (this) { since = SystemClock.uptimeMillis(); }
        if (got != null) see(got);
        return stream != null;
    }

    private void close() {
        synchronized (this) {
            // No finger stays on the glass.
            queue.clear();
            if (stroke != null) { busy = false; queue.add(new Touch(Kind.UP,0,0,1)); pump(); }
            closed = true;
            if (stream != null) stream.rest(this);
            stream = null;
            notifyAll();
        }
        service.hideOverlayForShot(false);
        eyesThread.quitSafely();
        guardThread.quit();
        finger.postDelayed(fingerThread::quit,300);
    }
}
