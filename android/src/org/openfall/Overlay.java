package org.openfall;

import android.animation.ValueAnimator;
import android.content.SharedPreferences;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.PixelFormat;
import android.graphics.RectF;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.view.View;
import android.view.WindowManager;
import java.util.ArrayList;
import java.util.List;
import org.json.JSONArray;
import org.json.JSONObject;
import static android.view.WindowManager.LayoutParams.*;

// Click-through overlay for the shown cursor and drawings on Android.
final class Overlay extends View {
    private final Hands service;
    private final WindowManager windows;
    private final SharedPreferences prefs;
    private final WindowManager.LayoutParams layout;
    private final Handler ui = new Handler(Looper.getMainLooper());
    private final Paint stroke = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint plate = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint words = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final List<JSONObject> sketches = new ArrayList<>();
    private final Runnable hide = this::clear;
    private final Runnable hideSample = () -> {
        hasCursor = false;
        caption = "";
        rippleAt = 0;
        if (sketches.isEmpty()) clear();
        else invalidate();
    };

    private Look look;
    private float fromX, fromY, toX, toY;
    private long movedAt, flightMs = 180;
    private boolean hasCursor;
    private long rippleAt;
    private float rippleX, rippleY;
    private String caption = "";
    int windowId = -1;

    Overlay(Hands service) {
        super(service);
        this.service = service;
        this.windows = service.getSystemService(WindowManager.class);
        this.prefs = service.getSharedPreferences("setup", 0);
        this.look = Look.load(prefs);
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        setImportantForContentCapture(IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS);
        layout = new WindowManager.LayoutParams(
            MATCH_PARENT, MATCH_PARENT, TYPE_ACCESSIBILITY_OVERLAY,
            FLAG_NOT_TOUCHABLE | FLAG_NOT_FOCUSABLE | FLAG_LAYOUT_IN_SCREEN | FLAG_LAYOUT_NO_LIMITS,
            PixelFormat.TRANSLUCENT
        );
        layout.setFitInsetsTypes(0);
        layout.setTitle("Openfall overlay");
        addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> {
            windowId = createAccessibilityNodeInfo().getWindowId();
        });
    }

    private float dp(float n) { return n * service.getResources().getDisplayMetrics().density; }
    private float sp(float n) { return n * service.getResources().getDisplayMetrics().scaledDensity; }
    boolean owns(int id) { return id >= 0 && windowId == id; }

    private void attach() {
        if (!Hands.enabled(service) || getParent() != null) return;
        setVisibility(unseen ? View.INVISIBLE : View.VISIBLE);
        try { windows.addView(this, layout); }
        catch (RuntimeException ignored) {}
    }

    private boolean unseen;
    void setHiddenForShot(boolean hidden) {
        unseen = hidden;
        if (getParent() != null) setVisibility(hidden ? View.INVISIBLE : View.VISIBLE);
    }

    void clear() {
        ui.removeCallbacks(hide);
        ui.removeCallbacks(hideSample);
        sketches.clear();
        hasCursor = false;
        caption = "";
        rippleAt = 0;
        if (getParent() != null) {
            try { windows.removeViewImmediate(this); }
            catch (IllegalArgumentException ignored) {}
        }
    }

    void sample() {
        look = Look.load(prefs);
        if (Session.get(service).running()) {
            if (getParent() != null) invalidate();
            return;
        }
        attach();
        if (getParent() == null) return;
        int w = windows.getCurrentWindowMetrics().getBounds().width();
        int h = windows.getCurrentWindowMetrics().getBounds().height();
        float cx = w * 0.5f, cy = h * 0.42f;
        fromX = cx - dp(96);
        fromY = cy + dp(24);
        toX = cx;
        toY = cy;
        movedAt = SystemClock.uptimeMillis();
        flightMs = look.flightMs(350, false);
        hasCursor = true;
        rippleAt = movedAt + flightMs;
        rippleX = cx;
        rippleY = cy;
        caption = "Openfall";
        ui.removeCallbacks(hideSample);
        ui.postDelayed(hideSample, 2200);
        invalidate();
    }

    void handle(String jsonLine) {
        try {
            JSONObject ev = new JSONObject(jsonLine);
            String kind = ev.optString("ev");
            look = Look.load(prefs);
            if ("end".equals(kind)) {
                clear();
                return;
            }
            if ("clear".equals(kind)) {
                sketches.clear();
                if (!hasCursor) clear();
                else invalidate();
                return;
            }
            if ("aim".equals(kind) || "click".equals(kind)) {
                JSONArray r = ev.optJSONArray("rect");
                if (r == null || r.length() < 4) return;
                attach();
                if (getParent() == null) return;
                float cx = (float)(r.optDouble(0) + r.optDouble(2) / 2.0);
                float cy = (float)(r.optDouble(1) + r.optDouble(3) / 2.0);
                if (!hasCursor) { fromX = cx; fromY = cy; }
                else { float[] cur = cursorPos(); fromX = cur[0]; fromY = cur[1]; }
                toX = cx;
                toY = cy;
                movedAt = SystemClock.uptimeMillis();
                if ("click".equals(kind)) {
                    flightMs = look.flightMs(90, true);
                    rippleAt = movedAt;
                    rippleX = cx;
                    rippleY = cy;
                } else if (ev.has("land")) {
                    long baseMs = Math.round((ev.optDouble("land") - System.currentTimeMillis() / 1000.0) * 1000.0);
                    flightMs = look.flightMs(baseMs, true);
                } else {
                    flightMs = look.flightMs(180, false);
                }
                hasCursor = true;
                caption = ev.optString("text", "");
                ui.removeCallbacks(hideSample);
                ui.removeCallbacks(hide);
                ui.postDelayed(hide, 6000);
                invalidate();
            } else if ("draw".equals(kind)) {
                JSONArray shapes = ev.optJSONArray("shapes");
                if (shapes == null) return;
                attach();
                if (getParent() == null) return;
                for (int i = 0; i < shapes.length(); i++) {
                    JSONObject s = shapes.optJSONObject(i);
                    if (s != null) sketches.add(s);
                }
                ui.removeCallbacks(hide);
                ui.postDelayed(hide, 15000);
                invalidate();
            }
        } catch (Exception ignored) {}
    }

    private float[] cursorPos() {
        if (!ValueAnimator.areAnimatorsEnabled() || flightMs <= 0) return new float[]{toX, toY};
        float t = Math.min(1f, Math.max(0f, (SystemClock.uptimeMillis() - movedAt) / (float) flightMs));
        float e = 1f - (1f - t) * (1f - t) * (1f - t);
        return new float[]{fromX + (toX - fromX) * e, fromY + (toY - fromY) * e};
    }

    @Override protected void onDraw(Canvas c) {
        int accent = look.colorArgb();
        float textPx = sp(look.wordSp());
        words.setTextSize(textPx);
        words.setColor(0xFFFAF8F2);
        plate.setColor(0xE81C1A18);
        plate.setStyle(Paint.Style.FILL);
        boolean animate = false;

        for (JSONObject s : sketches) drawShape(c, s, accent);

        if (hasCursor) {
            float[] pos = cursorPos();
            long now = SystemClock.uptimeMillis();
            if (ValueAnimator.areAnimatorsEnabled() && now - movedAt < flightMs) animate = true;
            if (rippleAt > 0 && now >= rippleAt && now - rippleAt < 380) {
                float rt = (now - rippleAt) / 380f;
                stroke.setStyle(Paint.Style.STROKE);
                stroke.setStrokeWidth(dp(2.5f));
                stroke.setColor((accent & 0x00FFFFFF) | (Math.round(230 * (1f - rt)) << 24));
                c.drawCircle(rippleX, rippleY, dp(6 + 22 * rt), stroke);
                animate = true;
            }
            drawArrow(c, pos[0], pos[1], accent);
            if (!caption.isEmpty()) drawLabel(c, pos[0] + dp(16), pos[1] + dp(20), caption, accent);
        }
        if (animate) postInvalidateOnAnimation();
    }

    private void drawArrow(Canvas c, float x, float y, int color) {
        float s = dp(1.2f);
        Path p = new Path();
        p.moveTo(x, y);
        p.lineTo(x, y + 17 * s);
        p.lineTo(x + 4.5f * s, y + 13 * s);
        p.lineTo(x + 7.5f * s, y + 20 * s);
        p.lineTo(x + 10 * s, y + 19 * s);
        p.lineTo(x + 7 * s, y + 12 * s);
        p.lineTo(x + 13 * s, y + 12 * s);
        p.close();
        fill.setStyle(Paint.Style.FILL);
        fill.setColor(color);
        c.drawPath(p, fill);
        stroke.setStyle(Paint.Style.STROKE);
        stroke.setStrokeWidth(dp(1.5f));
        stroke.setColor(Color.WHITE);
        c.drawPath(p, stroke);
    }

    private void drawLabel(Canvas c, float x, float y, String text, int borderColor) {
        if (text == null || text.isEmpty()) return;
        String shown = text.length() > 80 ? text.substring(0, 80) : text;
        float w = words.measureText(shown);
        Paint.FontMetrics fm = words.getFontMetrics();
        float h = fm.descent - fm.ascent;
        float padX = dp(8), padY = dp(5);
        float left = Math.max(dp(4), Math.min(x, getWidth() - w - 2 * padX - dp(4)));
        float top = Math.max(dp(4), Math.min(y, getHeight() - h - 2 * padY - dp(4)));
        RectF r = new RectF(left, top, left + w + 2 * padX, top + h + 2 * padY);
        c.drawRoundRect(r, dp(6), dp(6), plate);
        stroke.setStyle(Paint.Style.STROKE);
        stroke.setStrokeWidth(dp(1.5f));
        stroke.setColor(borderColor);
        c.drawRoundRect(r, dp(6), dp(6), stroke);
        c.drawText(shown, left + padX, top + padY - fm.ascent, words);
    }

    private void drawShape(Canvas c, JSONObject s, int defaultColor) {
        int color = Look.parseColor(s.optString("color", null), defaultColor);
        float width = dp((float) Math.max(1.0, Math.min(40.0, s.optDouble("width", 3.5))));
        String label = s.optString("text", "");
        stroke.setStyle(Paint.Style.STROKE);
        stroke.setStrokeWidth(width);
        stroke.setColor(color);
        stroke.setStrokeCap(Paint.Cap.ROUND);
        String kind = s.optString("kind", "");
        if ("line".equals(kind) || "arrow".equals(kind)) {
            JSONArray a = s.optJSONArray("from"), b = s.optJSONArray("to");
            if (a == null || b == null || a.length() < 2 || b.length() < 2) return;
            float ax = (float) a.optDouble(0), ay = (float) a.optDouble(1);
            float bx = (float) b.optDouble(0), by = (float) b.optDouble(1);
            c.drawLine(ax, ay, bx, by, stroke);
            if ("arrow".equals(kind)) {
                float dx = bx - ax, dy = by - ay, d = (float) Math.hypot(dx, dy);
                if (d > 1f) {
                    float ux = dx / d, uy = dy / d, len = Math.min(d * 0.6f, Math.max(dp(10), width * 3.2f));
                    float hx = bx - ux * len, hy = by - uy * len;
                    Path head = new Path();
                    head.moveTo(bx, by);
                    head.lineTo(hx - uy * len * 0.5f, hy + ux * len * 0.5f);
                    head.lineTo(hx + uy * len * 0.5f, hy - ux * len * 0.5f);
                    head.close();
                    fill.setStyle(Paint.Style.FILL);
                    fill.setColor(color);
                    c.drawPath(head, fill);
                }
            }
            if (!label.isEmpty()) drawLabel(c, ax, ay - dp(28), label, color);
        } else if ("rect".equals(kind) || "ellipse".equals(kind)) {
            JSONArray r = s.optJSONArray("rect");
            if (r == null || r.length() < 4) return;
            RectF box = new RectF((float) r.optDouble(0), (float) r.optDouble(1),
                (float)(r.optDouble(0) + r.optDouble(2)), (float)(r.optDouble(1) + r.optDouble(3)));
            if ("rect".equals(kind)) c.drawRoundRect(box, dp(4), dp(4), stroke);
            else c.drawOval(box, stroke);
            if (!label.isEmpty()) drawLabel(c, box.left, box.top - dp(28), label, color);
        } else if ("text".equals(kind)) {
            JSONArray a = s.optJSONArray("from");
            if (a != null && a.length() >= 2) drawLabel(c, (float) a.optDouble(0), (float) a.optDouble(1), label, color);
        }
    }
}
