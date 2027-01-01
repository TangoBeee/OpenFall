package org.openfall;

import android.accessibilityservice.AccessibilityService;
import android.accessibilityservice.GestureDescription;
import android.graphics.*;
import android.view.accessibility.*;
import java.util.*;
import java.util.function.BooleanSupplier;

// Closes an app the way a person does it: in the list of recent apps, pushed away.
final class Recents {
    private final Hands hands;
    private final String label;
    private final BooleanSupplier stopped;
    private final Rect screen;
    private Recents(Hands hands, String label, BooleanSupplier stopped) {
        this.hands = hands;
        this.label = label;
        this.stopped = stopped;
        screen = hands.getSystemService(android.view.WindowManager.class).getMaximumWindowMetrics().getBounds();
    }

    // "closed", "absent" when it is not among them, "open" when it stays.
    static String quit(Hands hands, String pkg, String label, String home, BooleanSupplier stopped) throws InterruptedException {
        AccessibilityWindowInfo w = hands.activeWindow();
        boolean front = w != null && pkg.equals(Hands.windowPackage(w));
        Recents all = new Recents(hands,label,stopped);
        if (!hands.performGlobalAction(AccessibilityService.GLOBAL_ACTION_RECENTS)) return "open";
        AccessibilityNodeInfo card = all.wait(home,2000);
        // The older ones are further to the left.
        for (int i=0;card == null && i<6 && !stopped.getAsBoolean();i++) {
            all.stroke(all.screen.width()/4f,all.screen.height()*.45f,all.screen.width()*3/4f,all.screen.height()*.45f,220);
            card = all.wait(home,500);
        }
        String end = "absent";
        for (int go=0;card != null && go<2 && !stopped.getAsBoolean();go++) {
            Rect r = new Rect();
            card.getBoundsInScreen(r);
            if (go > 0 || !card.performAction(AccessibilityNodeInfo.ACTION_DISMISS))
                all.stroke(r.centerX(),r.centerY(),r.centerX(),all.screen.top+all.screen.height()*.04f,160);
            long limit = android.os.SystemClock.uptimeMillis()+1500;
            do {
                Thread.sleep(80);
                card = all.card(home);
            } while (card != null && android.os.SystemClock.uptimeMillis() < limit);
            end = card == null ? "closed" : "open";
        }
        if (!stopped.getAsBoolean())
            hands.performGlobalAction(front && end.equals("closed") ? AccessibilityService.GLOBAL_ACTION_HOME : AccessibilityService.GLOBAL_ACTION_BACK);
        Thread.sleep(250);
        return end;
    }

    private AccessibilityNodeInfo wait(String home, long millis) throws InterruptedException {
        long end = android.os.SystemClock.uptimeMillis()+millis;
        Rect before = new Rect(), now = new Rect();
        while (!stopped.getAsBoolean()) {
            AccessibilityNodeInfo card = card(home);
            if (card != null) {
                card.getBoundsInScreen(now);
                // It has to stand still first.
                if (now.equals(before)) return card;
                before.set(now);
            }
            if (android.os.SystemClock.uptimeMillis() > end) return null;
            Thread.sleep(90);
        }
        return null;
    }

    // The large picture of the app. An icon of the same name on the home screen is small.
    private AccessibilityNodeInfo card(String home) {
        for (AccessibilityWindowInfo w : hands.getWindows()) {
            String owner = Hands.windowPackage(w);
            if (owner == null || !owner.equals(home) && !owner.equals("com.android.systemui")) continue;
            ArrayDeque<AccessibilityNodeInfo> todo = new ArrayDeque<>();
            AccessibilityNodeInfo root = w.getRoot();
            if (root != null) todo.add(root);
            for (int seen=0;!todo.isEmpty() && seen<600;seen++) {
                AccessibilityNodeInfo n = todo.remove();
                if (named(n.getContentDescription()) || named(n.getText())) {
                    AccessibilityNodeInfo at = n;
                    for (int up=0;at != null && up<4;up++,at=at.getParent()) {
                        Rect r = new Rect();
                        at.getBoundsInScreen(r);
                        if (r.height() > screen.height()*.9f && r.width() > screen.width()*.95f) break;
                        if (r.height() > screen.height()/4 && r.width() > screen.width()/4 && Rect.intersects(r,screen) && at.isVisibleToUser()) return at;
                    }
                }
                for (int i=0;i<n.getChildCount();i++) { AccessibilityNodeInfo c = n.getChild(i); if (c != null) todo.add(c); }
            }
        }
        return null;
    }
    private boolean named(CharSequence s) {
        if (s == null) return false;
        String t = s.toString().trim();
        return t.equalsIgnoreCase(label) || t.toLowerCase(Locale.ROOT).startsWith(label.toLowerCase(Locale.ROOT)+",");
    }

    private void stroke(float x, float y, float tx, float ty, long millis) throws InterruptedException {
        Path p = new Path();
        p.moveTo(x,y);
        p.lineTo(tx,ty);
        java.util.concurrent.CountDownLatch done = new java.util.concurrent.CountDownLatch(1);
        boolean sent = hands.dispatchGesture(new GestureDescription.Builder().addStroke(new GestureDescription.StrokeDescription(p,0,millis)).build(),
            new AccessibilityService.GestureResultCallback() {
                @Override public void onCompleted(GestureDescription g) { done.countDown(); }
                @Override public void onCancelled(GestureDescription g) { done.countDown(); }
            },null);
        if (sent) done.await(1500,java.util.concurrent.TimeUnit.MILLISECONDS);
    }
}
