package org.openfall;

import android.graphics.Color;
import android.graphics.PixelFormat;
import android.graphics.drawable.GradientDrawable;
import android.view.*;
import android.widget.*;
import static android.view.WindowManager.LayoutParams.*;

final class Island {
    private final WindowManager windows;
    private final LinearLayout column;
    private final TextView step, reply;

    Island(Hands service) {
        windows = service.getSystemService(WindowManager.class);
        column = new LinearLayout(service);
        column.setImportantForContentCapture(View.IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS);
        column.setOrientation(LinearLayout.VERTICAL);
        column.setGravity(Gravity.CENTER);
        column.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        step = bubble(service, 1);
        reply = bubble(service, 3);
    }

    private TextView bubble(Hands service, int lines) {
        int p = (int)(8 * service.getResources().getDisplayMetrics().density);
        TextView v = new TextView(service);
        v.setTextSize(14);
        v.setTextColor(Color.WHITE);
        v.setMaxLines(lines);
        v.setMaxWidth(p * 36);
        v.setEllipsize(android.text.TextUtils.TruncateAt.END);
        v.setPadding(p*2,p,p*2,p);
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(Color.BLACK);
        bg.setCornerRadius(p*3);
        v.setBackground(bg);
        LinearLayout.LayoutParams size = new LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT);
        size.topMargin = p/2;
        column.addView(v,size);
        return v;
    }

    void show(String status, String message) {
        if (status.isEmpty() && message.isEmpty()) {
            step.setText("");
            reply.setText("");
            if (column.getParent() != null) {
                try { windows.removeViewImmediate(column); }
                catch (IllegalArgumentException detached) { }
            }
            return;
        }
        step.setText(status);
        step.setVisibility(status.isEmpty() ? View.GONE : View.VISIBLE);
        reply.setText(message);
        reply.setVisibility(message.isEmpty() ? View.GONE : View.VISIBLE);
        if (column.getParent() == null) {
            WindowManager.LayoutParams params = new WindowManager.LayoutParams(WRAP_CONTENT, WRAP_CONTENT,
                TYPE_ACCESSIBILITY_OVERLAY, FLAG_NOT_FOCUSABLE | FLAG_NOT_TOUCHABLE | FLAG_SECURE,
                PixelFormat.TRANSLUCENT);
            params.gravity = Gravity.TOP | Gravity.CENTER_HORIZONTAL;
            try { windows.addView(column, params); }
            catch (WindowManager.BadTokenException | WindowManager.InvalidDisplayException | SecurityException disconnected) { }
        }
    }
}
