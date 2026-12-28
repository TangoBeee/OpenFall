package org.openfall;

import java.nio.file.*;
import javax.xml.parsers.DocumentBuilderFactory;
import org.w3c.dom.*;

public class PersonTest {
    static String read(String path) throws Exception { return Files.readString(Path.of(path)); }
    static String source(String name) throws Exception { return read("android/src/org/openfall/"+name+".java"); }
    static boolean has(String tag, String name) throws Exception {
        NodeList nodes = DocumentBuilderFactory.newInstance().newDocumentBuilder()
            .parse("android/AndroidManifest.xml").getElementsByTagName(tag);
        for (int i=0; i<nodes.getLength(); i++)
            if (name.equals(((Element)nodes.item(i)).getAttribute("android:name"))) return true;
        return false;
    }
    public static void main(String[] args) throws Exception {
        String main = source("Main"), bridge = source("Bridge"), session = source("Session");
        java.util.List<String> failures = new java.util.ArrayList<>();
        if (!main.contains("getComponent()") || !read("android/AndroidManifest.xml").contains("android:name=\".Listen\" android:exported=\"false\""))
            failures.add("external launch starts mic");
        if (!bridge.contains("catch (Exception rejected)") || !bridge.contains("if (claimed) break"))
            failures.add("bad handshake closes listener");
        if (!session.contains("new Vault(app).save") || !session.contains("new Thread(() ->"))
            failures.add("main thread keystore");
        if (!source("Island").contains("InvalidDisplayException") || !source("Island").contains("catch (IllegalArgumentException"))
            failures.add("detached overlay");
        if (!main.contains("ActivityNotFoundException")) failures.add("missing settings");
        if (!read("crates/desktop/src/main.rs").contains("PR_SET_PDEATHSIG") || !session.contains("OPENFALL_PARENT"))
            failures.add("orphan after parent death");
        if (!session.contains("new Thread(p::destroyForcibly)")) failures.add("blocking process shutdown");
        if (source("Work").contains("session.step")) failures.add("task text in notification");
        if (!source("Vault").contains("if (enabled()) throw")) failures.add("silent key removal failure");
        if (!source("Voice").contains("list.get(0) == null")) failures.add("null recognition result");
        String hands = source("Hands"), screen = source("Screen"), work = source("Work");
        if (!main.contains("R.string.service_description") || !read("android/res/values/strings.xml").contains("screenshot"))
            failures.add("setup does not disclose screen access");
        if (!screen.contains("final String activity") || !hands.contains("!front.activity.equals(act)"))
            failures.add("protection reused across activities");
        if (!screen.contains("hidden(by)") || !screen.contains("by.getWindowId()"))
            failures.add("sensitive field used as label");
        if (!hands.contains("current != this") || !hands.contains("isInteractive()")
                || !hands.contains("if (blocked(stopped)) return") || !hands.contains("session.stop()"))
            failures.add("late launch or detached service");
        if (!screen.contains("OutOfMemoryError")) failures.add("screenshot allocation failure");
        if (!work.contains("session.spoken && session.mic()") || !session.contains("if (spoken && !locked()"))
            failures.add("typed work activates microphone");
        if (!main.contains("IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS")
                || !source("Island").contains("IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS"))
            failures.add("task views exposed to content capture");
        if (!session.contains("ACTION_SCREEN_OFF") || !session.contains("unregisterReceiver"))
            failures.add("reply remains over lock screen after Work ends");
        if (!hands.contains("front = null;") || !session.contains("Hands.idle()"))
            failures.add("last screen retained after work");
        if (!read("android/AndroidManifest.xml").contains("android:dataExtractionRules="))
            failures.add("no explicit device transfer exclusions");
        if (!main.contains("FLAG_WINDOW_IS_PARTIALLY_OBSCURED")) failures.add("partial overlay can disguise approval");
        if (!main.contains("getLastNonConfigurationInstance()") || !main.contains("onRetainNonConfigurationInstance()"))
            failures.add("rotation loses draft and leaves typing active");
        if (source("Voice").split("speaker.getVoice", -1).length > 2 || !source("Voice").contains("catch (RuntimeException disconnected)"))
            failures.add("speech service lost during async setup");
        if (!bridge.contains("new Thread(call).start()") || !bridge.contains("call.socket.close()"))
            failures.add("stalled model stream blocks next handshake");
        if (source("Vault").contains("file.readFully()")) failures.add("unbounded provider file");
        if (read("android/res/xml/accessibility.xml").contains("typeWindowContentChanged")
                || !hands.contains("TYPE_WINDOW_CONTENT_CHANGED") || !hands.contains("setServiceInfo("))
            failures.add("idle service receives content changes");
        if (!hands.contains("AccessibilityEvent.WINDOWS_CHANGE_REMOVED")) failures.add("closed window state retained");
        if (!source("Tile").contains("catch (") || !hands.contains("catch (RuntimeException denied)"))
            failures.add("shortcut launch denial crashes service");
        if (read("scripts/package-android.sh").contains("OPENFALL_DEVICE_TEST")
                || !read("scripts/check-android-device.sh").contains("package-android.sh --device-test"))
            failures.add("inherited test flag selects receiver build");
        if (!bridge.contains("if (!started) {") || !bridge.contains("calls.remove(call)"))
            failures.add("peer error can end model listener");
        assert failures.isEmpty() : failures;
        assert bridge.contains("getPeerCredentials().getUid() != Process.myUid()") && bridge.contains("MessageDigest.isEqual");
        assert read("android/res/xml/accessibility.xml").contains("android:canRetrieveWindowContent=\"true\"");
        assert read("android/AndroidManifest.xml").contains("android.permission.BIND_ACCESSIBILITY_SERVICE");
        assert !has("receiver",".Check") && !has("activity",".Check");
        assert read("scripts/package-android.sh").contains("out=build/openfall-check.apk");
        assert !source("Hands").contains("getSource(") && !source("Hands").contains("getText(");
        Turn t = new Turn();
        assert Turn.stop(" Stop! ") && !Turn.stop("stop later");
        assert Turn.more("再来", true).equals("\001perhaps 再来");
        assert Turn.more("one more", false).equals("\001more one more");
        assert Turn.more("a\n\001yes 1",false)==null && Turn.more("語".repeat(3000),true)==null;
        System.out.println("voice");
        int old = t.listen();
        t.typing();
        assert !t.accept(old) && t.accept(t.listen());
        assert has("service",".Tile") && has("action","android.intent.action.ASSIST")
            && has("meta-data","android.app.shortcuts") && read("android/res/xml/accessibility.xml").contains("flagRequestAccessibilityButton");
        assert source("Main").lines().anyMatch(line -> line.trim().equals("import android.app.role.RoleManager;"));
        System.out.println("entry");
        assert !Turn.external("self","self") && Turn.external("self","ink");
        assert source("Island").contains("FLAG_NOT_TOUCHABLE") && !has("uses-permission","android.permission.SYSTEM_ALERT_WINDOW");
        System.out.println("overlay");
        int before = t.listen();
        t.ask(7);
        assert !t.accept(before);
        assert t.answer(7,"yes please",false)==null && t.answer(6,"yes",false)==null;
        assert t.answer(7,"yes",true)==null && t.answer(7,"Yes.",false).equals("\001yes 7");
        assert t.answer(7,"yes",false)==null;
        t.ask(8);
        assert t.answer(8,"no",false).equals("\001no 8");
        t.ask(9);
        int stale = t.listen();
        t.ask(10);
        assert !t.accept(stale) && t.answer(9,"yes",false)==null;
        t.ask(0);
        assert t.answer(10,"yes",false)==null;
        System.out.println("approval");
        assert source("Vault").contains("AndroidKeyStore") && source("Vault").contains("getNoBackupFilesDir");
        assert !source("Session").contains("OPENAI_API_KEY") && read("android/AndroidManifest.xml").contains("android:allowBackup=\"false\"");
        javax.crypto.SecretKey key = javax.crypto.KeyGenerator.getInstance("AES").generateKey();
        byte[] sample = "sample".getBytes(java.nio.charset.StandardCharsets.UTF_8);
        byte[] sealed = Envelope.seal(key,sample);
        assert !java.util.Arrays.equals(sealed,Envelope.seal(key,sample));
        assert java.util.Arrays.equals(sample,Envelope.open(key,sealed));
        for (int n : new int[]{0,28,29,1052,1053}) {
            byte[] data = new byte[n];
            try {
                assert Envelope.read(new java.io.ByteArrayInputStream(data),n).length == n;
                assert n == 29 || n == 1052;
            } catch (java.io.IOException bad) { assert n < 29 || n > 1052; }
        }
        try {
            Envelope.read(new java.io.ByteArrayInputStream(new byte[28]),29);
            throw new AssertionError("short provider file accepted");
        } catch (java.io.EOFException expected) {}
        assert source("Vault").contains("setInstanceFollowRedirects(false)");
        System.out.println("setup");
        assert has("service",".Work") && source("Work").contains("startForeground(")
            && source("Work").contains("channel.setSound(null,null)") && !source("Main").contains("destroyForcibly");
        System.out.println("lifetime");
        String doc = read("docs/android.md");
        assert doc.contains("adb install") && doc.contains("Accessibility") && doc.contains("package-android.sh");
        assert doc.contains("target SDK 35") && doc.contains("specialUse") && doc.contains("Google Play")
            && doc.contains("--device-test") && doc.contains("notification shade") : "Android platform and distribution limits";
        System.out.println("docs");
    }
}
