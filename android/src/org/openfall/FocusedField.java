package org.openfall;

import android.os.Bundle;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction;
import android.view.accessibility.AccessibilityWindowInfo;
import java.util.function.BooleanSupplier;
import org.json.JSONObject;

final class FocusedField {
    private static String text(CharSequence value) { return value == null ? "" : value.toString(); }

    static long fieldId(AccessibilityNodeInfo node) {
        long h = node.hashCode() & 0x7fffffffL;
        return h == 0 ? 1L : h;
    }

    static boolean isSecret(AccessibilityNodeInfo n, int window, String owner) {
        if (Screen.hidden(n)) return true;
        String hint = text(n.getHintText());
        String name = text(n.getContentDescription());
        String label = text(n.getViewIdResourceName());
        AccessibilityNodeInfo by = n.getLabeledBy();
        if (by != null) {
            if (by.getWindowId() != window || !owner.contentEquals(text(by.getPackageName()))
                    || Screen.hidden(by) || by.isEditable()) return true;
            String lt = text(by.getText());
            if (!lt.isEmpty()) name = (name + " " + lt).trim();
        }
        if (!hint.isEmpty()) name = (name + " " + hint).trim();
        String shortLabel = label.substring(label.lastIndexOf('/') + 1);
        return Screen.secretText(name) || Screen.secretText(shortLabel);
    }

    private static boolean editable(AccessibilityNodeInfo n) {
        return n.isEditable() || n.getActionList().contains(AccessibilityAction.ACTION_SET_TEXT);
    }

    private static String value(AccessibilityNodeInfo n) {
        return n.isShowingHintText() ? "" : text(n.getText());
    }

    private static JSONObject ok(Object data) throws Exception {
        return new JSONObject().put("ok", true).put("data", data);
    }

    private static JSONObject error(String reason) throws Exception {
        return new JSONObject().put("error", reason);
    }

    private static AccessibilityNodeInfo focusedNode(Hands service, String pkg, int window) {
        AccessibilityWindowInfo w = service.activeWindow();
        if (w == null || w.getId() != window || !pkg.equals(Hands.windowPackage(w))) return null;
        if (w.getId() == service.secureWindow() || !service.allowed(pkg, service.activityOf(window), w)) return null;
        AccessibilityNodeInfo focus = service.findFocus(AccessibilityNodeInfo.FOCUS_INPUT);
        if (focus == null || !focus.refresh() || !focus.isFocused() || !focus.isVisibleToUser() || !focus.isEnabled())
            return null;
        if (focus.getWindowId() != window || !pkg.contentEquals(text(focus.getPackageName()))) return null;
        return focus;
    }

    private static JSONObject findReadOnlySelection(AccessibilityNodeInfo n, int window, String pkg, int depth) throws Exception {
        if (n == null || depth > 24) return null;
        if (n.getWindowId() != window || !pkg.contentEquals(text(n.getPackageName()))) return null;
        if (Screen.hidden(n) || isSecret(n, window, pkg)) return null;
        if (n.isVisibleToUser() && !editable(n)) {
            String val = value(n);
            int start = n.getTextSelectionStart();
            int end = n.getTextSelectionEnd();
            if (start > end) { int tmp = start; start = end; end = tmp; }
            if (start >= 0 && end > start && end <= val.length()) {
                return new JSONObject()
                    .put("editable", false)
                    .put("text", val)
                    .put("start", start)
                    .put("end", end)
                    .put("secure", false);
            }
        }
        int children = Math.min(n.getChildCount(), 40);
        for (int i = 0; i < children; i++) {
            JSONObject found = findReadOnlySelection(n.getChild(i), window, pkg, depth + 1);
            if (found != null) return found;
        }
        return null;
    }

    static JSONObject handle(Hands service, JSONObject q, BooleanSupplier stopped) throws Exception {
        if (stopped.getAsBoolean()) return error("protected");
        String op = q.getString("op");
        String pkg = q.getString("package");
        int window = q.getInt("window");
        if ("selection".equals(op)) {
            AccessibilityNodeInfo focus = focusedNode(service, pkg, window);
            if (focus != null) {
                if (isSecret(focus, window, pkg)) return ok(new JSONObject().put("secure", true));
                String val = value(focus);
                int start = focus.getTextSelectionStart();
                int end = focus.getTextSelectionEnd();
                if (start > end) { int tmp = start; start = end; end = tmp; }
                if (start >= 0 && end > start && end <= val.length()) {
                    return ok(new JSONObject()
                        .put("field", fieldId(focus))
                        .put("text", val)
                        .put("start", start)
                        .put("end", end)
                        .put("editable", editable(focus))
                        .put("secure", false));
                }
            }
            AccessibilityWindowInfo w = service.activeWindow();
            if (w == null || w.getId() != window || !pkg.equals(Hands.windowPackage(w))
                    || w.getId() == service.secureWindow()
                    || !service.allowed(pkg, service.activityOf(window), w)) return ok(JSONObject.NULL);
            AccessibilityNodeInfo root = w.getRoot();
            if (root == null || !root.refresh()) return ok(JSONObject.NULL);
            JSONObject ro = findReadOnlySelection(root, window, pkg, 0);
            return ok(ro == null ? JSONObject.NULL : ro);
        }
        AccessibilityNodeInfo focus = focusedNode(service, pkg, window);
        if ("focused_text".equals(op)) {
            if (focus == null) return ok(JSONObject.NULL);
            if (isSecret(focus, window, pkg)) return ok(new JSONObject().put("secure", true));
            boolean edit = editable(focus);
            String val = value(focus);
            int start = focus.getTextSelectionStart();
            int end = focus.getTextSelectionEnd();
            if (start < 0 || end < 0) { start = val.length(); end = val.length(); }
            if (start > end) { int tmp = start; start = end; end = tmp; }
            if (start < 0 || end > val.length()) return ok(JSONObject.NULL);
            return ok(new JSONObject()
                .put("field", fieldId(focus))
                .put("text", val)
                .put("start", start)
                .put("end", end)
                .put("editable", edit)
                .put("secure", false));
        }
        if (focus == null) return error("stale");
        if (isSecret(focus, window, pkg)) return error("protected");
        if (!editable(focus)) return error("failed");
        long field = q.getLong("field");
        String expected = q.getString("expected");
        int start = q.getInt("start");
        int end = q.getInt("end");
        if (fieldId(focus) != field || !expected.equals(value(focus))) return error("stale");
        if (start < 0 || end < start || end > expected.length()) return error("failed");
        if ("focused_select".equals(op)) {
            Bundle sel = new Bundle();
            sel.putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT, start);
            sel.putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT, end);
            return focus.performAction(AccessibilityNodeInfo.ACTION_SET_SELECTION, sel)
                ? ok(true) : error("failed");
        }
        if ("focused_replace".equals(op)) {
            long before = service.changes;
            String with = q.getString("with");
            String updated = expected.substring(0, start) + with + expected.substring(end);
            Bundle args = new Bundle();
            args.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, updated);
            if (!focus.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, args)) return error("failed");
            int caret = start + with.length();
            Bundle sel = new Bundle();
            sel.putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT, caret);
            sel.putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT, caret);
            focus.performAction(AccessibilityNodeInfo.ACTION_SET_SELECTION, sel);
            service.changed(before, stopped);
            return ok(true);
        }
        return error("protected");
    }
}
