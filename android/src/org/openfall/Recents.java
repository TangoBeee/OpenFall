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
        String before = w == null ? home : Hands.windowPackage(w);
        boolean front = pkg.equals(before);
        Recents all = new Recents(hands,label,stopped);
        if (!hands.performGlobalAction(AccessibilityService.GLOBAL_ACTION_RECENTS)) return "open";
        AccessibilityNodeInfo card = all.wait(home,1300);
        all.other = card == null && !all.lists(home);
        if (all.other) card = all.wait(home,300);
        // Only the cards near by carry their name, so it goes page by page to the older ones until nothing moves.
        String seen = "";
        for (int i=0;card == null && i<30 && !stopped.getAsBoolean();i++) {
            String now = all.shown(home);
            if (now.equals(seen)) break;
            seen = now;
            // The names of the next two are there already.
            if (all.older(home)) all.older(home);
            else all.stroke(all.screen.width()/4f,all.screen.height()*.45f,all.screen.width()*3/4f,all.screen.height()*.45f,500);
            card = all.wait(home,450);
        }
        String end = "absent";
        for (int go=0;card != null && go<3 && !stopped.getAsBoolean();go++) {
            Rect r = new Rect();
            card.getBoundsInScreen(r);
            if (go > 1 || !all.close(card,home))
                all.stroke(r.centerX(),r.centerY(),r.centerX(),all.screen.top+all.screen.height()*.04f,160);
            long limit = android.os.SystemClock.uptimeMillis()+1200;
            do {
                Thread.sleep(80);
                card = all.card(home);
            } while (card != null && android.os.SystemClock.uptimeMillis() < limit);
            end = card == null ? "closed" : "open";
        }
        if (!stopped.getAsBoolean()) all.leave(front && end.equals("closed") || before == null ? home : before,home);
        return end;
    }

    // What the card itself offers for it: "Close" in the language of the phone, known by its name inside.
    private boolean close(AccessibilityNodeInfo card, String home) {
        for (AccessibilityNodeInfo.AccessibilityAction a : card.getActionList()) {
            if (a.getLabel() == null) continue;
            String name = a.getLabel().toString();
            try { name += " "+hands.getPackageManager().getResourcesForApplication(home).getResourceEntryName(a.getId()); }
            catch (android.content.pm.PackageManager.NameNotFoundException | android.content.res.Resources.NotFoundException unknown) { }
            if (name.toLowerCase(Locale.ROOT).matches(".*(close|dismiss).*") && !name.toLowerCase(Locale.ROOT).contains("all")) return card.performAction(a.getId());
        }
        return card.performAction(AccessibilityNodeInfo.ACTION_DISMISS);
    }

    private int back;
    // On some phones the list belongs to the system and not to the home screen.
    private boolean other;
    private boolean older(String home) {
        for (AccessibilityNodeInfo n : nodes(home)) {
            Rect r = new Rect();
            n.getBoundsInScreen(r);
            if (!n.isVisibleToUser() || r.width() < screen.width()*.8f || r.height() < screen.height()/3) continue;
            List<AccessibilityNodeInfo.AccessibilityAction> can = n.getActionList();
            // The newest is in front, so at first it goes only one way.
            if (back == 0) back = can.contains(AccessibilityNodeInfo.AccessibilityAction.ACTION_SCROLL_BACKWARD) ? AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD
                : can.contains(AccessibilityNodeInfo.AccessibilityAction.ACTION_SCROLL_FORWARD) ? AccessibilityNodeInfo.ACTION_SCROLL_FORWARD : 0;
            if (back != 0 && n.performAction(back)) return true;
        }
        return false;
    }

    // Back to what was in front. Not every phone's list goes away with "back".
    private void leave(String to, String home) throws InterruptedException {
        boolean start = to.equals(home);
        hands.performGlobalAction(start ? AccessibilityService.GLOBAL_ACTION_HOME : AccessibilityService.GLOBAL_ACTION_BACK);
        long end = android.os.SystemClock.uptimeMillis()+500;
        while (!start && android.os.SystemClock.uptimeMillis() < end) {
            Thread.sleep(80);
            AccessibilityWindowInfo w = hands.activeWindow();
            if (w != null && to.equals(Hands.windowPackage(w))) return;
        }
        android.content.Intent there = start ? null : hands.getPackageManager().getLaunchIntentForPackage(to);
        if (there != null) hands.startActivity(there);
        else if (!start) hands.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME);
        Thread.sleep(250);
    }

    private List<AccessibilityNodeInfo> nodes(String home) {
        List<AccessibilityNodeInfo> all = new ArrayList<>();
        for (AccessibilityWindowInfo w : hands.getWindows()) {
            String owner = Hands.windowPackage(w);
            if (!home.equals(owner) && !(other && "com.android.systemui".equals(owner))) continue;
            int from = all.size();
            // The whole list at once, instead of asking for each part of it.
            AccessibilityNodeInfo root = android.os.Build.VERSION.SDK_INT >= 33 ? w.getRoot(AccessibilityNodeInfo.FLAG_PREFETCH_DESCENDANTS_BREADTH_FIRST) : w.getRoot();
            if (root != null) all.add(root);
            for (int at=from;at<all.size() && all.size()-from<600;at++)
                for (int i=0;i<all.get(at).getChildCount();i++) { AccessibilityNodeInfo c = all.get(at).getChild(i); if (c != null) all.add(c); }
        }
        return all;
    }

    // What the list shows now, by place.
    private String shown(String home) {
        StringBuilder all = new StringBuilder();
        Rect r = new Rect();
        for (AccessibilityNodeInfo n : nodes(home)) {
            n.getBoundsInScreen(r);
            if (n.isVisibleToUser() && r.width() > screen.width()/8 && r.height() > screen.height()/4) all.append(n.getContentDescription()).append(r.left).append(' ');
        }
        return all.toString();
    }

    private boolean lists(String home) {
        for (AccessibilityNodeInfo n : nodes(home)) for (AccessibilityNodeInfo.AccessibilityAction a : n.getActionList())
            if (a.getLabel() != null && n.isVisibleToUser() && size(n).height() > screen.height()/4 && size(n).width() < screen.width()*.95f) return true;
        return false;
    }
    private static Rect size(AccessibilityNodeInfo n) {
        Rect r = new Rect();
        n.getBoundsInScreen(r);
        return r;
    }

    // The card once it stands still, or null when everything stands still without it.
    private AccessibilityNodeInfo wait(String home, long millis) throws InterruptedException {
        long end = android.os.SystemClock.uptimeMillis()+millis;
        String before = "";
        for (int same=0;!stopped.getAsBoolean();) {
            AccessibilityNodeInfo card = card(home);
            String now = card == null ? shown(home) : size(card).toShortString();
            same = now.equals(before) ? same+1 : 0;
            before = now;
            if (card != null && same > 0) return card;
            if (card == null && (same > 1 && lists(home) || android.os.SystemClock.uptimeMillis() > end)) return null;
            Thread.sleep(50);
        }
        return null;
    }

    // The large picture of the app. An icon of the same name on the home screen is small.
    private AccessibilityNodeInfo card(String home) {
        for (AccessibilityNodeInfo n : nodes(home)) {
            if (!named(n.getContentDescription()) && !named(n.getText())) continue;
            AccessibilityNodeInfo at = n;
            for (int up=0;at != null && up<4;up++,at=at.getParent()) {
                Rect r = new Rect();
                at.getBoundsInScreen(r);
                if (r.height() > screen.height()*.9f && r.width() > screen.width()*.95f) break;
                if (r.height() <= screen.height()/4) continue;
                // One beside the screen counts as well when it offers to be closed from there.
                boolean offers = false;
                for (AccessibilityNodeInfo.AccessibilityAction a : at.getActionList()) offers |= a.getLabel() != null;
                if (offers || r.width() > screen.width()/4 && Rect.intersects(r,screen) && at.isVisibleToUser()) return at;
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
