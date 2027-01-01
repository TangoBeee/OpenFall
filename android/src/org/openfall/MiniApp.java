package org.openfall;

import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.graphics.Insets;
import android.graphics.Typeface;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.util.AtomicFile;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.accessibility.AccessibilityNodeInfo;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;
import java.io.ByteArrayInputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.function.BiConsumer;
import org.json.JSONArray;
import org.json.JSONObject;

// Sandboxed offline WebView for validated mini apps: no network, no file/content access, no JS bridge.
public final class MiniApp extends Activity {
    private static final int NOTES_LIMIT = 4096;
    private static final long NOTES_POLL_MS = 3000L;
    private static volatile MiniApp active;
    private static volatile String activeId = "";
    private final Handler ui = new Handler(Looper.getMainLooper());
    private WebView web;
    private String lastSavedNotes = "";
    private final Runnable pollNotes = new Runnable() {
        @Override public void run() {
            syncNotes();
            if (web != null && !isFinishing() && !isDestroyed()) ui.postDelayed(this, NOTES_POLL_MS);
        }
    };

    static boolean validId(String id) {
        return id != null && id.matches("(?:[0-9a-f]{2}){1,80}");
    }

    private static File notesFile(Context app, String id) {
        return new File(new File(new File(app.getFilesDir(), "mini-apps"), id), "notes");
    }

    static String readNotes(Context app, String id) {
        if (!validId(id)) return "";
        File f = notesFile(app, id);
        if (!f.isFile()) return "";
        try (FileInputStream in = new FileInputStream(f)) {
            byte[] buf = new byte[NOTES_LIMIT + 1];
            int total = 0, n;
            while (total < buf.length && (n = in.read(buf, total, buf.length - total)) != -1) total += n;
            if (total > NOTES_LIMIT) return "";
            return new String(buf, 0, total, StandardCharsets.UTF_8);
        } catch (IOException ignored) {
            return "";
        }
    }

    private static boolean writeNotes(Context app, String id, String notes) {
        if (!validId(id) || notes == null) return false;
        byte[] bytes = notes.getBytes(StandardCharsets.UTF_8);
        if (bytes.length > NOTES_LIMIT) return false;
        File f = notesFile(app, id);
        File dir = f.getParentFile();
        if (dir == null || !dir.isDirectory()) return false;
        AtomicFile atomic = new AtomicFile(f);
        FileOutputStream out = null;
        try {
            out = atomic.startWrite();
            out.write(bytes);
            atomic.finishWrite(out);
            return true;
        } catch (IOException failed) {
            if (out != null) atomic.failWrite(out);
            return false;
        }
    }

    static void open(Context app, String id, String name, String html, String sources) {
        Intent i = new Intent(app, MiniApp.class)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP)
            .putExtra("id", id)
            .putExtra("name", name)
            .putExtra("html", html)
            .putExtra("sources", sources);
        try { app.startActivity(i); } catch (RuntimeException ignored) { }
    }

    static void closeIfShowing(String id) {
        MiniApp cur = active;
        if (cur != null && id != null && id.equals(activeId)) cur.runOnUiThread(cur::finish);
    }

    private static void configure(WebView view) {
        WebSettings s = view.getSettings();
        s.setJavaScriptEnabled(true);
        s.setBlockNetworkLoads(true);
        s.setBlockNetworkImage(true);
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(false);
        s.setDomStorageEnabled(false);
        s.setDatabaseEnabled(false);
        s.setGeolocationEnabled(false);
        s.setSupportMultipleWindows(false);
    }

    // The page itself arrives as a data: address; everything else it asks for is refused.
    private static WebResourceResponse blocked(WebResourceRequest r) {
        if (r.isForMainFrame() && "data".equals(r.getUrl().getScheme())) return null;
        return new WebResourceResponse("text/plain", "UTF-8", 403, "Blocked", null, new ByteArrayInputStream(new byte[0]));
    }

    // Load the page and run its first step("start") in a hidden WebView on the main thread with a 3s limit.
    static void preview(Context app, String id, String html, String sources, BiConsumer<Boolean, String> callback) {
        Context c = app.getApplicationContext();
        Handler main = new Handler(Looper.getMainLooper());
        main.post(() -> {
            AtomicBoolean done = new AtomicBoolean(false);
            WebView[] holder = new WebView[1];
            Runnable[] timeout = new Runnable[1];
            BiConsumer<Boolean, String> finish = (ok, err) -> {
                if (!done.compareAndSet(false, true)) return;
                if (timeout[0] != null) main.removeCallbacks(timeout[0]);
                WebView w = holder[0];
                holder[0] = null;
                if (w != null) {
                    try { w.stopLoading(); w.destroy(); } catch (RuntimeException ignored) { }
                }
                callback.accept(ok, err == null ? "" : err);
            };
            timeout[0] = () -> finish.accept(false, "Timed out loading the mini app.");
            main.postDelayed(timeout[0], 3000L);
            try {
                WebView w = new WebView(c);
                holder[0] = w;
                configure(w);
                w.setWebViewClient(new WebViewClient() {
                    @Override public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) { return true; }
                    @Override public WebResourceResponse shouldInterceptRequest(WebView v, WebResourceRequest r) {
                        return blocked(r);
                    }
                    @Override public boolean onRenderProcessGone(WebView v, RenderProcessGoneDetail detail) {
                        finish.accept(false, "The mini app stopped working.");
                        return true;
                    }
                    @Override public void onPageFinished(WebView v, String url) {
                        if (done.get()) return;
                        v.evaluateJavascript(
                            "JSON.stringify({ok:!!(window.__openfall&&window.__openfall.ok),err:String((window.__openfall&&window.__openfall.err)||window.__openfallErr||'')})",
                            raw -> {
                                if (done.get()) return;
                                try {
                                    String json = new JSONArray("[" + raw + "]").getString(0);
                                    JSONObject obj = new JSONObject(json);
                                    boolean ok = obj.optBoolean("ok", false);
                                    String err = obj.optString("err", "");
                                    finish.accept(ok, ok ? "" : (err.isEmpty() ? "The mini app failed to start." : err));
                                } catch (Exception failed) {
                                    finish.accept(false, "The mini app failed to start.");
                                }
                            });
                    }
                });
                String notes = readNotes(c, id);
                w.loadDataWithBaseURL(null, wrap(html, sources, notes, false), "text/html", "UTF-8", null);
            } catch (RuntimeException failed) {
                finish.accept(false, "Could not start mini-app preview.");
            }
        });
    }

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        getWindow().setDecorFitsSystemWindows(false);
        active = this;
        render(getIntent());
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        syncNotes();
        setIntent(intent);
        render(intent);
    }

    @Override protected void onResume() {
        super.onResume();
        ui.removeCallbacks(pollNotes);
        ui.postDelayed(pollNotes, NOTES_POLL_MS);
    }

    @Override protected void onPause() {
        ui.removeCallbacks(pollNotes);
        syncNotes();
        super.onPause();
    }

    @Override protected void onDestroy() {
        ui.removeCallbacks(pollNotes);
        if (active == this) { active = null; activeId = ""; }
        if (web != null) { web.destroy(); web = null; }
        super.onDestroy();
    }

    private void syncNotes() {
        WebView w = web;
        String id = activeId;
        if (w == null || !validId(id)) return;
        w.evaluateJavascript("window.__openfall ? window.__openfall.notes : null", raw -> {
            if (raw == null || "null".equals(raw)) return;
            try {
                String val = new JSONArray("[" + raw + "]").getString(0);
                if (!val.equals(lastSavedNotes) && writeNotes(getApplicationContext(), id, val)) {
                    lastSavedNotes = val;
                }
            } catch (Exception ignored) { }
        });
    }

    private void render(Intent intent) {
        if (intent == null) { finish(); return; }
        activeId = intent.getStringExtra("id") == null ? "" : intent.getStringExtra("id");
        String name = intent.getStringExtra("name");
        String html = intent.getStringExtra("html");
        String sources = intent.getStringExtra("sources");
        if (html == null || html.isEmpty()) { finish(); return; }
        if (name == null || name.isEmpty()) name = "Mini app";

        boolean dark = (getResources().getConfiguration().uiMode & 48) == 32;
        int ink = dark ? 0xfffafafa : 0xff101010;
        int paper = dark ? 0xff101010 : 0xfffafafa;
        int quiet = dark ? 0xffa8a8a8 : 0xff5c5c5c;
        int flags = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
            | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;

        float d = getResources().getDisplayMetrics().density;
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(paper);
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            Insets safe = insets.getInsets(
                WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
            v.setPadding(safe.left, safe.top, safe.right, safe.bottom);
            return insets;
        });

        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        int pad = Math.round(16 * d);
        bar.setPadding(pad, Math.round(12 * d), pad, Math.round(12 * d));
        TextView title = new TextView(this);
        title.setText(name);
        title.setTextColor(ink);
        title.setTextSize(18);
        title.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        title.setAccessibilityHeading(true);
        bar.addView(title, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
        TextView close = new TextView(this);
        close.setText("Close");
        close.setTextColor(quiet);
        close.setTextSize(15);
        close.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        close.setGravity(Gravity.CENTER);
        close.setMinWidth(Math.round(48 * d));
        close.setMinHeight(Math.round(48 * d));
        close.setPadding(pad, 0, Math.round(4 * d), 0);
        close.setContentDescription("Close " + name);
        close.setAccessibilityDelegate(new View.AccessibilityDelegate() {
            @Override public void onInitializeAccessibilityNodeInfo(View v, AccessibilityNodeInfo n) {
                super.onInitializeAccessibilityNodeInfo(v, n);
                n.setClassName(Button.class.getName());
            }
        });
        close.setOnClickListener(v -> finish());
        bar.addView(close);
        root.addView(bar, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        if (web != null) web.destroy();
        web = new WebView(this);
        web.setBackgroundColor(paper);
        configure(web);
        web.setWebViewClient(new WebViewClient() {
            @Override public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) { return true; }
            @Override public WebResourceResponse shouldInterceptRequest(WebView v, WebResourceRequest r) {
                return blocked(r);
            }
            @Override public boolean onRenderProcessGone(WebView v, RenderProcessGoneDetail detail) {
                ui.removeCallbacks(pollNotes);
                if (web != null) {
                    ViewGroup parent = (ViewGroup) web.getParent();
                    if (parent != null) parent.removeView(web);
                    web.destroy();
                    web = null;
                }
                Toast.makeText(MiniApp.this, "The mini app stopped working.", Toast.LENGTH_LONG).show();
                finish();
                return true;
            }
        });
        root.addView(web, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        setContentView(root);
        WindowInsetsController controller = getWindow().getInsetsController();
        if (controller != null) controller.setSystemBarsAppearance(dark ? 0 : flags, flags);

        String notes = readNotes(this, activeId);
        lastSavedNotes = notes;
        web.loadDataWithBaseURL(null, wrap(html, sources, notes, dark), "text/html", "UTF-8", null);
    }

    private static String wrap(String raw, String sources, String initialNotes, boolean dark) {
        String inner = raw;
        int b1 = raw.indexOf("<body>");
        int b2 = raw.lastIndexOf("</body>");
        if (b1 >= 0 && b2 > b1) inner = raw.substring(b1 + 6, b2);
        inner = inner.replace("<![CDATA[", "").replace("]]>", "");
        String footer = sources != null && !sources.isEmpty()
            ? "<p class=\"src\">Sources: " + escape(sources) + "</p>" : "";
        String bg = dark ? "#101010" : "#fafafa";
        String fg = dark ? "#fafafa" : "#101010";
        String fieldBg = dark ? "#242424" : "#ededeb";
        String border = dark ? "#383838" : "#d0d0ce";
        String muted = dark ? "#a8a8a8" : "#5c5c5c";
        String btnBg = dark ? "#fafafa" : "#101010";
        String btnFg = dark ? "#101010" : "#fafafa";
        String safeNotes = JSONObject.quote(initialNotes == null ? "" : initialNotes)
            .replace("<", "\\u003c").replace(">", "\\u003e");
        return "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">"
            + "<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">"
            + "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline';\">"
            + "<style>:root{color-scheme:light dark;}"
            + "body{font-family:sans-serif;background:" + bg + ";color:" + fg + ";margin:16px;line-height:1.45;overflow-wrap:anywhere;}"
            + "input,button{font-size:16px;padding:10px 12px;margin:6px 4px 6px 0;border-radius:10px;border:1px solid " + border + ";background:" + fieldBg + ";color:" + fg + ";}"
            + "button{background:" + btnBg + ";border-color:" + btnBg + ";color:" + btnFg + ";min-height:44px;}"
            + "output{display:block;margin:10px 0;font-size:18px;font-weight:600;white-space:pre-wrap;}"
            + ".src{margin-top:20px;font-size:12px;color:" + muted + ";}</style>"
            + "<script>window.__openfallErr='';window.onerror=function(m){if(!window.__openfallErr)window.__openfallErr=String(m||'script error');};</script>"
            + "</head><body><main>"
            + inner + footer
            + "</main><script>(function(){var st={ok:false,err:'',notes:" + safeNotes + "};window.__openfall=st;var timer=null;"
            + "function utf8Len(s){try{return new TextEncoder().encode(s).length;}catch(e){return s.length*3;}}"
            + "function readFields(){var f=Object.create(null);var els=document.querySelectorAll('input[id]');"
            + "for(var i=0;i<els.length;i++){var e=els[i];f[e.id]=e.type==='checkbox'?!!e.checked:String(e.value||'').slice(0,4096);}return f;}"
            + "function apply(res){"
            + "if(typeof res.notes==='string'&&utf8Len(res.notes)<=4096)st.notes=res.notes;"
            + "if(res.fields&&typeof res.fields==='object'){for(var k in res.fields){if(!Object.prototype.hasOwnProperty.call(res.fields,k))continue;var e=document.getElementById(k);"
            + "if(e&&e.tagName==='INPUT'){if(e.type==='checkbox')e.checked=res.fields[k]===true||res.fields[k]==='true';else e.value=String(res.fields[k]).slice(0,4096);}}}"
            + "if(res.text&&typeof res.text==='object'){for(var k in res.text){if(!Object.prototype.hasOwnProperty.call(res.text,k))continue;var o=document.getElementById(k);"
            + "if(o&&o.tagName==='OUTPUT')o.textContent=String(res.text[k]);}}"
            + "if(timer){clearTimeout(timer);timer=null;}"
            + "if(typeof res.after==='number'&&res.after>=100&&res.after<=86400000){timer=setTimeout(function(){run('tick');},res.after);}}"
            + "function run(ev){if(typeof step!=='function'){st.err=window.__openfallErr||'step function missing';return false;}"
            + "try{var res=step(ev,readFields(),st.notes);if(!res||typeof res!=='object'){st.err='step must return an object';return false;}apply(res);return true;}"
            + "catch(e){st.err=String(e&&e.message?e.message:e);return false;}}"
            + "document.addEventListener('input',function(){run('input');});"
            + "document.addEventListener('change',function(){run('input');});"
            + "document.addEventListener('click',function(e){var b=e.target&&e.target.closest?e.target.closest('button[id]'):null;if(b)run(b.id);});"
            + "if(run('start'))st.ok=true;})();</script></body></html>";
    }

    private static String escape(String s) {
        return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;");
    }
}
