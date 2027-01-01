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
        assert Turn.picture("show me the window") && !Turn.picture("show me the window tomorrow");
        assert source("Island").contains("dot = demo ? \"dot\".equals(s.preview) : !s.active && ");
        assert source("Island").contains("input.post(this::keyboard)") && source("Island").contains("input.requestFocus()");
        assert Turn.words("Notes is open 👍 · 1 step verified · 0.4s").equals("Notes is open 👍");
        assert Turn.words("Done 👍 · 3 verified, 1 not · 12.0s").equals("Done 👍") && Turn.words("8,611 m 🏔️ · 0.4s").equals("8,611 m 🏔️");
        assert Turn.words("Lunch · 1 pm").equals("Lunch · 1 pm") && Turn.words("").isEmpty();
        assert Turn.computer("On my Mac open notes").equals("open notes");
        assert Turn.computer("open notes on my computer.").equals("open notes");
        assert Turn.computer("open notes on my machine") == null;
        assert Turn.computer("on my macbook shelf") == null;
        assert Turn.computer("on my computer") == null;
        String main = source("Main"), bridge = source("Bridge"), session = source("Session");
        java.util.List<String> failures = new java.util.ArrayList<>();
        if (!read("android/AndroidManifest.xml").contains("android:name=\".Launch\" android:exported=\"false\"") || !has("activity-alias",".Assist") || !read("android/AndroidManifest.xml").contains("android.permission.BIND_VOICE_INTERACTION") || !read("android/AndroidManifest.xml").contains("android:name=\".Listen\" android:exported=\"false\""))
            failures.add("external launch starts mic");
        if (!bridge.contains("catch (Exception rejected)") || !bridge.contains("if (claimed) break"))
            failures.add("bad handshake closes listener");
        if (!session.contains("new Vault(app);") || !session.contains("new Thread(() ->"))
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
        String deviceCheck = read("android/tests/Check.java");
        if (!hands.contains("GLOBAL_ACTION_DISMISS_NOTIFICATION_SHADE")
                || !deviceCheck.contains("waitFront(settings, settingsWindow, -1);"))
            failures.add("back from quick settings must dismiss the shade and return to the original Settings window");
        if (!deviceCheck.contains("if (\"engine\".equals(screen)) {\n            waitFront(FIXTURE, -1);"))
            failures.add("engine case must wait for the fixture before starting");
        if (!deviceCheck.contains("|engine|pressed|")) failures.add("pressed case is reported as unknown");
        if (!main.contains("R.string.service_description") || !read("android/res/values/strings.xml").contains("screenshot"))
            failures.add("setup does not disclose screen access");
        if (!screen.contains("final String activity") || !hands.contains("!front.activity.equals(act)"))
            failures.add("protection reused across activities");
        if (!screen.contains("hidden(by)") || !screen.contains("by.getWindowId()"))
            failures.add("sensitive field used as label");
        if (!hands.contains("current != this") || !hands.contains("isInteractive()")
                || !hands.contains("if (blocked(stopped)) return") || !hands.contains("session.end()"))
            failures.add("late launch or detached service");
        if (!screen.contains("OutOfMemoryError")) failures.add("screenshot allocation failure");
        if (!work.contains("session.listening && session.mic()") || !session.contains("listening = !typing"))
            failures.add("typed work activates microphone");
        if (!main.contains("IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS")
                || !source("Island").contains("IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS"))
            failures.add("task views exposed to content capture");
        if (!hands.contains("ACTION_SCREEN_OFF") || !hands.contains("unregisterReceiver") || !hands.contains("island.clear()"))
            failures.add("reply remains over lock screen after Work ends");
        if (!hands.contains("front = null;") || !session.contains("Hands.idle()"))
            failures.add("last screen retained after work");
        if (!read("android/AndroidManifest.xml").contains("android:dataExtractionRules="))
            failures.add("no explicit device transfer exclusions");
        if (!main.contains("FLAG_WINDOW_IS_PARTIALLY_OBSCURED")) failures.add("partial overlay can disguise approval");
        if (!source("Island").contains("input.setText(s.draft)") || !source("Island").contains("s.draft = text.toString()"))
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
        if (!source("Tile").contains("catch (") || !session.contains("catch (RuntimeException denied) { type(); }"))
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
        assert has("category","android.intent.category.HOME") && has("action","android.intent.action.CHOOSER") : "home screen counts as protected";
        assert !has("receiver",".Check") && !has("activity",".Check");
        assert read("scripts/package-android.sh").contains("out=build/openfall-check.apk");
        assert !source("Hands").contains("getSource(") && !source("Hands").contains("event.getText(");
        assert !source("Vault").contains("setUnlockedDeviceRequired(true)");
        assert source("Island").contains("Turn.send(") && Turn.send("Press once",true);
        assert !Turn.send("Press once",false) && !Turn.send("",true) && !Turn.send("  ",true);
        assert !session.contains("Check Accessibility and your agent settings");
        assert !source("Endpoint").contains("127.0.0.1") && !source("Endpoint").contains("return true;");
        assert !source("Main").contains("voice.quiet()") && !session.contains("screen != null || running()");
        Turn t = new Turn();
        assert Turn.stop(" Stop! ") && Turn.stop("please stop now.") && Turn.stop("Hey Openfall, stop it!") && !Turn.stop("stop later");
        assert "open notes".equals(Turn.addressed("Hey Openfall open notes"));
        assert "remind me".equals(Turn.addressed("Openfall, remind me"));
        assert Turn.addressed("plain words") == null;
        assert Turn.correction("actually make it two") && Turn.correction("wait no") && !Turn.correction("waiting for mail");
        assert Turn.stop("Never mind.") && Turn.stop("रुको") && !Turn.stop("cancel my order") && Turn.reply("Yes, please!") && Turn.reply("haan ji") && !Turn.reply("No, no.") && !Turn.reply("don’t")
            && Turn.reply("okay") == null && Turn.reply("yes no") == null && Turn.reply("yes tomorrow") == null;
        for (String s : new String[]{"stop","Stop it.","openfall stop","रुको"}) assert Turn.pause(s,false) == 15 : s;
        assert Turn.pause("yes",true) == 15 && Turn.pause("yes",false) == Turn.PAUSE && Turn.pause("",true) == Turn.PAUSE;
        for (String s : new String[]{"open maps","Can you open spotify","hey openfall open the camera","turn on auto mode"}) assert Turn.pause(s,false) == 25 : s;
        for (String s : new String[]{"send this to","open maps and","find me a hotel in","message my","set an alarm for","इसे माँ को"}) assert Turn.pause(s,false) == 80 : s;
        for (String s : new String[]{"what is the weather today","send hi to Ana","set an alarm for seven","turn the wifi on","zoom in","delete this"}) assert Turn.pause(s,false) == Turn.PAUSE : s;
        assert Turn.polite("Yeah, okay") && Turn.polite("thank you so much!") && !Turn.polite("the cheaper one") && Turn.certain("open maps") && !Turn.certain("open the door for him when he comes");
        assert Turn.limit("the red one",true,999) == 0.5 && Turn.limit("no the red one",true,999) == 0.3 && Turn.limit("the red one",false,10) == 0.5 && Turn.limit("the red one",false,100) == 0.75;
        assert "open maps".equals(Turn.bare("Okay, so open maps")) && "okay".equals(Turn.bare("okay"));
        assert "good morning".equals(Turn.shortcut("  Good   Morning! "));
        try (java.io.InputStream in = Files.newInputStream(Path.of("native/macos/meant/meant.bin"))) {
            Meaning m = new Meaning(in);
            double ask = m.score("open the calendar", false);
            double talk = m.score("yeah I think we should probably head out soon", false);
            assert ask > 0.5 && talk < 0.5 && ask > talk : "request should score above casual talk";
        }
        assert source("Voice").contains("isOnDeviceRecognitionAvailable") && source("Voice").contains("owner.first() && !said.isEmpty()");
        assert session.contains("Meaning") && session.contains("phone-due") && session.contains("\\001later-changed") && session.contains("\\001shortcuts-changed") && session.contains("\\001phone-late ");
        assert main.contains("\"Memory\"") && main.contains("\"API spending\"") && main.contains("\"Scheduled tasks\"") && main.contains("\"On-device\"") && main.contains("\"Unavailable\"");
        assert hands.contains("s.work.update()");
        assert read("scripts/package-android.sh").contains("meant.bin") && read("scripts/package-android.sh").contains("speech-NOTICE");
        assert Turn.more("再来", true).equals("\001perhaps 再来");
        assert Turn.more("one more", false).equals("\001more one more");
        assert Turn.more("a\n\001yes 1",false)==null && Turn.more("語".repeat(3000),true)==null;
        System.out.println("voice");
        int old = t.listen();
        t.typing();
        assert !t.accept(old) && t.accept(t.listen());
        assert has("service",".Tile") && has("action","android.intent.action.ASSIST")
            && has("meta-data","android.app.shortcuts") && !read("android/res/xml/accessibility.xml").contains("flagRequestAccessibilityButton");
        assert source("Main").lines().anyMatch(line -> line.trim().equals("import android.app.role.RoleManager;"));
        System.out.println("entry");
        assert !Turn.external("self","self") && Turn.external("self","ink");
        assert source("Island").contains("FLAG_NOT_TOUCH_MODAL") && source("Island").contains("setTouchableRegion") && source("Island").contains("FLAG_WINDOW_IS_PARTIALLY_OBSCURED") && !has("uses-permission","android.permission.SYSTEM_ALERT_WINDOW");
        System.out.println("overlay");
        int before = t.listen();
        t.ask(7);
        assert !t.accept(before);
        assert t.answer(7,"yes tomorrow",false)==null && t.answer(6,"yes",false)==null;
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
        for (int n : new int[]{0,27,28,1052,Envelope.MOST+28,Envelope.MOST+29}) {
            byte[] data = new byte[n];
            try {
                assert Envelope.read(new java.io.ByteArrayInputStream(data),n).length == n;
                assert n >= 28 && n <= Envelope.MOST+28;
            } catch (java.io.IOException bad) { assert n < 28 || n > Envelope.MOST+28; }
        }
        try {
            Envelope.read(new java.io.ByteArrayInputStream(new byte[28]),29);
            throw new AssertionError("short provider file accepted");
        } catch (java.io.EOFException expected) {}
        assert source("Provider").contains("setInstanceFollowRedirects(false)");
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
