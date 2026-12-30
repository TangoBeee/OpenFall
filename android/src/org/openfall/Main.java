package org.openfall;

import android.Manifest;
import android.app.Activity;
import android.app.role.RoleManager;
import android.content.*;
import android.graphics.*;
import android.graphics.drawable.GradientDrawable;
import android.os.Build;
import android.os.Bundle;
import android.os.PowerManager;
import android.provider.Settings;
import android.text.InputType;
import android.view.*;
import android.view.inputmethod.EditorInfo;
import android.widget.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import org.json.*;

public final class Main extends Activity {
    private Session session;
    private SharedPreferences prefs;
    private LinearLayout column;
    private int page, ink, paper, soft, quiet;
    private boolean away, connected, updating;
    private Ai maker = Ai.OPENROUTER;
    private String problem = "";
    private boolean linking, linkShare;
    private JSONObject devices = new JSONObject();
    private String linkMessage = "";
    private int linkForm;
    private String invitation = "";
    private String settingText = "", settingState = "";
    private String instructionsDraft;
    private boolean readingSetting, forgetMemory, loadingModels;
    private TextView sessionStatus;

    static Intent listen(Context c) {
        return new Intent().setClassName(c,c.getPackageName()+".Listen").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
    }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        getWindow().setDecorFitsSystemWindows(false);
        if (!Endpoint.preview()) getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        session = Session.get(this);
        prefs = getSharedPreferences("setup",MODE_PRIVATE);
        page = prefs.getBoolean("ready",false) ? 4 : 0;
        Ai has = new Vault(this).ai();
        if (has != null) maker = has;
        if (state != null) {
            page = state.getInt("page",page);
            maker = Ai.values()[state.getInt("maker",0)];
            updating = state.getBoolean("updating",false);
        }
        route(getIntent());
    }

    private void route(Intent intent) {
        String url = intent.getDataString();
        if (Intent.ACTION_VIEW.equals(intent.getAction()) && !linking && url != null && url.length() < 500
                && url.matches("openfall://pair/(?:[0-9]{1,3}(?:[.][0-9]{1,3}){3}:[0-9]{1,5}/[0-9a-f]{16}|[0-9a-f]{128}/[A-Za-z0-9.:/_-]{4,300})")) {
            invitation = url;
            intent.setData(null);
            linkForm = 2;
            show(7);
            return;
        }
        if (Endpoint.preview() && intent.hasExtra("page")) page = intent.getIntExtra("page",0);
        else if ("org.openfall.UPDATE".equals(intent.getAction()) && prefs.getBoolean("ready",false)) page = 5;
        else if ("org.openfall.KEY".equals(intent.getAction()) && prefs.getBoolean("ready",false)) page = 3;
        else if ("org.openfall.LINKED".equals(intent.getAction())) { openLinks(); return; }
        show(session.saving || session.saved != null ? 6 : page);
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        route(intent);
    }

    @Override public boolean dispatchTouchEvent(MotionEvent event) {
        if ((event.getFlags() & MotionEvent.FLAG_WINDOW_IS_PARTIALLY_OBSCURED) != 0) {
            MotionEvent cancel = MotionEvent.obtain(event);
            cancel.setAction(MotionEvent.ACTION_CANCEL);
            super.dispatchTouchEvent(cancel);
            cancel.recycle();
            return true;
        }
        return super.dispatchTouchEvent(event);
    }

    @Override protected void onSaveInstanceState(Bundle out) {
        out.putInt("page",page);
        out.putInt("maker",maker.ordinal());
        out.putBoolean("updating",updating);
        super.onSaveInstanceState(out);
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request == 6 && result == RESULT_OK && data != null && data.getData() != null) {
            android.net.Uri selected = data.getData();
            new Thread(() -> {
                boolean saved = ResumeFile.save(getApplicationContext(),selected) != null;
                runOnUiThread(() -> {
                    if (isFinishing() || isDestroyed()) return;
                    if (!saved) Toast.makeText(this, "Could not keep access to that file.", Toast.LENGTH_LONG).show();
                    if (page == 5) show(5);
                });
            }).start();
        }
    }

    @Override protected void onResume() {
        super.onResume();
        session.screen = this;
        saved();
        if (away && (page == 1 || page == 4 || page == 5)) show(page);
        away = false;
        session.draw();
        session.linkedReady();
        boolean resumeUpdate = updating;
        updating = false;
        if (resumeUpdate && getPackageManager().canRequestPackageInstalls()) update();
        Update.resume(this);
        Update.look(session,false);
        if (new File(getFilesDir(),"linked.db").isFile()) loadLinks();
        if (page >= 8 && page != 12) loadEnginePage(null);
    }

    @Override protected void onPause() {
        if (session.voice.enrolling()) session.voice.cancelVoicePrint();
        if (page == 11) settingText = "";
        if (session.screen == this) session.screen = null;
        session.draw();
        super.onPause();
    }

    @Override protected void onDestroy() {
        if (!Hands.connected()) session.stopLinks();
        super.onDestroy();
    }

    private int dp(int n) { return Math.round(n*getResources().getDisplayMetrics().density); }

    private void add(View v,int gap) {
        LinearLayout.LayoutParams row = new LinearLayout.LayoutParams(-1,-2);
        row.topMargin = dp(gap);
        column.addView(v,row);
    }

    private TextView text(String words,int size,int color) {
        TextView t = new TextView(this);
        t.setTextSize(size);
        t.setText(words);
        t.setTextColor(color);
        t.setLineSpacing(dp(3),1);
        if (size > 16) t.setTypeface(Typeface.create("sans-serif-medium",0));
        return t;
    }

    private TextView label(String words) {
        TextView t = text(words,16,quiet);
        add(t,8);
        return t;
    }

    private GradientDrawable shape(int color,int radius) {
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(color);
        bg.setCornerRadius(dp(radius));
        return bg;
    }

    private android.graphics.drawable.Drawable press(GradientDrawable bg) {
        return new android.graphics.drawable.RippleDrawable(android.content.res.ColorStateList.valueOf(0x33888888),bg,shape(-1,16));
    }

    private void tap(View v,Runnable action) {
        v.setFilterTouchesWhenObscured(true);
        v.setOnClickListener(x -> action.run());
    }

    private void button(String words,boolean primary,Runnable action) {
        Button b = new Button(this);
        b.setText(words);
        b.setTextSize(16);
        b.setTypeface(Typeface.create("sans-serif-medium",0));
        b.setTextColor(primary ? paper : ink);
        b.setAllCaps(false);
        b.setStateListAnimator(null);
        GradientDrawable bg = shape(primary ? ink : 0,64);
        b.setBackground(new android.graphics.drawable.RippleDrawable(android.content.res.ColorStateList.valueOf(0x44888888),bg,shape(-1,64)));
        b.setMinHeight(dp(52));
        b.setPadding(dp(16),dp(12),dp(16),dp(12));
        tap(b,action);
        add(b,8);
    }

    private ImageView icon(int image,String name,Runnable action) {
        ImageView v = new ImageView(this);
        v.setImageResource(image);
        v.setColorFilter(ink);
        v.setScaleType(ImageView.ScaleType.CENTER);
        v.setContentDescription(name);
        v.setBackground(new android.graphics.drawable.RippleDrawable(android.content.res.ColorStateList.valueOf(0x33888888),null,shape(-1,24)));
        tap(v,action);
        return v;
    }

    // Everything added after this stands at the bottom, in reach of the thumb.
    private void space() { column.addView(new View(this),new LinearLayout.LayoutParams(-1,dp(24),1)); }

    private void settings(String action) {
        try { startActivity(new Intent(action)); }
        catch (ActivityNotFoundException | SecurityException unavailable) {
            Toast.makeText(this,"Open this switch in Android settings.",Toast.LENGTH_LONG).show();
        }
    }

    private void app() {
        startActivity(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS,android.net.Uri.parse("package:"+getPackageName())));
    }

    private void access() {
        boolean tried = prefs.getBoolean("accessTried",false), on = Hands.enabled(this);
        boolean blocked = tried && !on && Build.VERSION.SDK_INT >= 33;
        label(on ? "Openfall lost its connection to the screen. Switch it off and on again."
            : getString(R.string.service_description));
        if (blocked) label("Is the switch grey? Open App info, tap ⋮ and allow restricted settings.");
        space();
        button("Open Accessibility",true,() -> {
            prefs.edit().putBoolean("accessTried",true).apply();
            away = true;
            settings(Settings.ACTION_ACCESSIBILITY_SETTINGS);
        });
        if (blocked) button("App info",false,() -> { away = true; app(); });
    }

    // The first line stands at the same place on every page: how far, or back, or settings.
    private void header() {
        LinearLayout row = new LinearLayout(this);
        row.setGravity(Gravity.CENTER_VERTICAL);
        if (page < 4 && !prefs.getBoolean("ready",false)) {
            for (int i=0;i<4;i++) {
                View bar = new View(this);
                bar.setBackground(shape(i<=page ? ink : soft,2));
                LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(dp(24),dp(4));
                at.rightMargin = dp(8);
                row.addView(bar,at);
            }
            row.setContentDescription("Step "+(page+1)+" of 4");
        } else if (page != 4) {
            ImageView back = icon(R.drawable.back,"Back",this::back);
            back.setTranslationX(-dp(12));
            row.addView(back,dp(48),dp(48));
        } else {
            row.setGravity(Gravity.CENTER_VERTICAL | Gravity.END);
            ImageView gear = icon(R.drawable.sliders,"Settings",() -> show(5));
            gear.setTranslationX(dp(12));
            row.addView(gear,dp(48),dp(48));
        }
        column.addView(row,-1,dp(48));
    }

    private LinearLayout group() {
        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setBackground(shape(soft,16));
        card.setClipToOutline(true);
        add(card,16);
        return card;
    }

    private void row(LinearLayout card,String name,Object value,Runnable action) {
        if (card.getChildCount() > 0) {
            View line = new View(this);
            line.setBackgroundColor((ink & 0xffffff) | 0x14000000);
            LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-1,1);
            at.leftMargin = dp(16);
            card.addView(line,at);
        }
        LinearLayout row = new LinearLayout(this);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setMinimumHeight(dp(56));
        row.setPadding(dp(16),dp(8),dp(16),dp(8));
        row.setBackground(press(shape(0,16)));
        row.addView(text(name,16,ink),new LinearLayout.LayoutParams(0,-2,1));
        if (value instanceof Boolean on) {
            Switch s = new Switch(this);
            s.setChecked(on);
            s.setClickable(false);
            s.setFocusable(false);
            GradientDrawable track = shape(on ? ink : 0xff8a8a8a,64), thumb = shape(on ? paper : 0xffffffff,64);
            track.setSize(dp(48),dp(28));
            thumb.setSize(dp(20),dp(20));
            s.setTrackDrawable(track);
            s.setThumbDrawable(new android.graphics.drawable.InsetDrawable(thumb,dp(4)));
            s.setSwitchMinWidth(dp(48));
            row.addView(s);
        } else {
            TextView v = text((String)value,16,quiet);
            v.setPadding(dp(16),0,0,0);
            row.addView(v);
        }
        tap(row,action);
        card.addView(row,-1,-2);
    }

    private static String on(boolean yes) { return yes ? "On" : "Off"; }

    private void show(int next) {
        boolean changed = page != next && column != null;
        boolean back = next < page;
        page = next;
        sessionStatus = null;
        connected = Hands.connected();
        boolean dark = (getResources().getConfiguration().uiMode & 48) == 32;
        ink = dark ? 0xfffafafa : 0xff101010;
        paper = dark ? 0xff101010 : 0xfffafafa;
        soft = dark ? 0xff242424 : 0xffededeb;
        quiet = dark ? 0xffa8a8a8 : 0xff5c5c5c;
        int flags = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
        ScrollView scroll = new ScrollView(this);
        scroll.setBackgroundColor(paper);
        scroll.setFillViewport(true);
        scroll.setVerticalScrollBarEnabled(false);
        scroll.setOnApplyWindowInsetsListener((v,insets) -> {
            Insets safe = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
            v.setPadding(safe.left,safe.top,safe.right,safe.bottom);
            return insets;
        });
        column = new LinearLayout(this);
        column.setImportantForContentCapture(View.IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS);
        column.setOrientation(LinearLayout.VERTICAL);
        column.setPadding(dp(24),dp(8),dp(24),dp(16));
        scroll.addView(column);
        setContentView(scroll);
        // The controller exists only once the window has its content.
        getWindow().getInsetsController().setSystemBarsAppearance(dark ? 0 : flags,flags);
        header();
        if (page != 5) {
            ImageView mark = new ImageView(this);
            mark.setImageResource(R.drawable.mark);
            mark.setColorFilter(ink);
            LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(dp(40),dp(40));
            at.topMargin = dp(16);
            column.addView(mark,at);
        }
        TextView title = text(new String[]{"Openfall","Let it use the screen","Talk to it","Choose your AI","Openfall","Settings",maker.title,"Linked devices","Memory","API spending","Scheduled tasks","What Openfall did lately","Look","My instructions","Preview","App notes","Workflows","External tools"}[page],28,ink);
        title.setAccessibilityHeading(true);
        add(title,page == 5 ? 8 : 16);
        switch (page) {
            case 0:
                label("Say what you want done and watch it happen in your apps.");
                demo();
                button("Get started",true,() -> { show(1); render(); });
                break;
            case 1:
                access();
                break;
            case 2:
                label("Talk to Openfall from any app. The microphone is on only while the island is awake.");
                space();
                button("Allow microphone",true,() -> requestPermissions(new String[]{Manifest.permission.RECORD_AUDIO},2));
                button("I’ll type instead",false,() -> show(3));
                break;
            case 3:
                ai();
                break;
            case 4:
                home();
                break;
            case 6:
                key();
                break;
            case 7:
                linkedPage();
                break;
            case 8: case 9: case 10: case 11: case 13: case 14: case 15: case 16: case 17:
                enginePage();
                break;
            case 12:
                lookPage();
                break;
            default:
                options();
        }
        if (page == 11 && !settingText.isEmpty()) scroll.post(() -> scroll.fullScroll(View.FOCUS_DOWN));
        if (changed && android.animation.ValueAnimator.areAnimatorsEnabled()) {
            column.setAlpha(0);
            column.setTranslationX(dp(back ? -16 : 16));
            column.animate().alpha(1).translationX(0).setDuration(220)
                .setInterpolator(new android.view.animation.PathInterpolator(.23f,1,.32f,1)).start();
        }
    }

    private void update() {
        if (Update.busy) return;
        // It ends what is going on here.
        if (session.running()) { Toast.makeText(this,"Finish the current task first.",Toast.LENGTH_SHORT).show(); return; }
        if (!getPackageManager().canRequestPackageInstalls()) {
            try {
                startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,android.net.Uri.parse("package:"+getPackageName())));
                updating = away = true;
                Toast.makeText(this,"Allow Openfall to install its update.",Toast.LENGTH_LONG).show();
            } catch (ActivityNotFoundException | SecurityException unavailable) {
                Toast.makeText(this,"Open this switch in Android settings.",Toast.LENGTH_LONG).show();
            }
            return;
        }
        Update.install(session);
    }

    void updated() { if (page == 5 && !isDestroyed()) show(5); }

    // What it is, shown rather than told.
    private void demo() {
        LinearLayout stage = new LinearLayout(this);
        stage.setOrientation(LinearLayout.VERTICAL);
        stage.setGravity(Gravity.CENTER);
        stage.setPadding(0,dp(32),0,dp(32));
        stage.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        LinearLayout pill = new LinearLayout(this);
        pill.setGravity(Gravity.CENTER_VERTICAL);
        pill.setPadding(dp(16),dp(8),dp(16),dp(8));
        pill.setMinimumHeight(dp(48));
        GradientDrawable black = shape(0xff000000,24);
        black.setStroke(1,0x1fffffff);
        pill.setBackground(black);
        ImageView bird = new ImageView(this);
        bird.setImageResource(R.drawable.mark);
        pill.addView(bird,dp(24),dp(24));
        TextView words = text("",16,0xffffffff);
        words.setPadding(dp(12),0,dp(12),0);
        pill.addView(words,new LinearLayout.LayoutParams(-2,-2,1));
        ImageView sound = new ImageView(this);
        sound.setImageResource(R.drawable.sound);
        pill.addView(sound,dp(24),dp(24));
        stage.addView(pill,-2,-2);
        TextView done = text("",16,0xffffffff);
        done.setBackground(shape(0xff000000,20));
        done.setPadding(dp(16),dp(12),dp(16),dp(12));
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-2,-2);
        at.topMargin = dp(8);
        stage.addView(done,at);
        column.addView(stage,new LinearLayout.LayoutParams(-1,-2,1));
        boolean moves = android.animation.ValueAnimator.areAnimatorsEnabled() && !Endpoint.preview();
        String[] said = {"Set an alarm for 7:30","Find a cafe near me","Turn on dark mode"},
            result = {"Your alarm is set ⏰","Three are open now ☕","It’s dark now 🌙"};
        new Runnable() {
            int beat;
            public void run() {
                if (page != 0 || !moves && beat > 0 || beat > 0 && !stage.isAttachedToWindow()) return;
                int n = beat/2%said.length;
                boolean answer = beat++%2 == 1;
                if (!moves) { words.setText(said[0]); done.setText(result[0]); return; }
                if (!answer) {
                    done.animate().alpha(0).translationY(-dp(12)).setDuration(160).start();
                    words.animate().alpha(0).setDuration(120).withEndAction(() -> {
                        words.setText(said[n]);
                        words.animate().alpha(1).setDuration(200).start();
                    }).start();
                } else {
                    done.setText(result[n]);
                    done.animate().alpha(1).translationY(0).setDuration(300)
                        .setInterpolator(new android.view.animation.PathInterpolator(.23f,1,.32f,1)).start();
                }
                stage.postDelayed(this,answer ? 2600 : 1400);
            }
        }.run();
    }

    private void ai() {
        Ai used = new Vault(this).ai();
        label("It does the thinking. You bring a key and pay that service for what you use.");
        LinearLayout card = group();
        for (Ai ai : Ai.values()) if (ai.shown()) row(card,ai.title,ai == used ? "In use" : "→",() -> { maker = ai; show(6); });
        if (used != null) {
            String curModel = session.selectedModel(used);
            row(card,"Model",curModel.isEmpty() ? "Default" : curModel,() -> pickModel(used));
        }
        space();
        button(used != null ? "Remove key" : "Go on without AI",false,this::removeKey);
    }

    private void pickModel(Ai used) {
        if (loadingModels) return;
        loadingModels = true;
        String base = session.customBase();
        new Thread(() -> {
            java.util.List<String> fetched = new Vault(this).models(used, base);
            runOnUiThread(() -> {
                loadingModels = false;
                if (isDestroyed() || isFinishing()) return;
                String[] choices = new String[1 + fetched.size()];
                String[] labels = new String[choices.length + 1];
                choices[0] = "";
                labels[0] = "Default";
                for (int i = 0; i < fetched.size(); i++) {
                    choices[i + 1] = fetched.get(i);
                    labels[i + 1] = fetched.get(i);
                }
                labels[choices.length] = "Custom model…";
                new android.app.AlertDialog.Builder(this)
                    .setTitle("Choose model")
                    .setItems(labels, (d, which) -> {
                        if (which < choices.length) {
                            prefs.edit().putString("model_" + used.name(), choices[which]).apply();
                            show(3);
                        } else {
                            EditText input = new EditText(this);
                            input.setSingleLine(true);
                            input.setHint("e.g. gpt-4.1 or llama3.2");
                            input.setText(session.selectedModel(used));
                            new android.app.AlertDialog.Builder(this)
                                .setTitle("Custom model")
                                .setView(input)
                                .setPositiveButton("Save", (d2, w2) -> {
                                    String m = input.getText().toString().trim();
                                    if (m.matches("[A-Za-z0-9_.:/-]{0,120}")) {
                                        prefs.edit().putString("model_" + used.name(), m).apply();
                                        show(3);
                                    }
                                })
                                .setNegativeButton("Cancel", null)
                                .show();
                        }
                    })
                    .setNegativeButton("Close", null)
                    .show();
            });
        }).start();
    }

    private void key() {
        if (session.saving) { label("Trying your key…"); return; }
        label("Your requests and what is on the screen go to "+maker.title+".");
        EditText baseField = null;
        if (maker == Ai.CUSTOM) {
            baseField = new EditText(this);
            baseField.setSingleLine(true);
            baseField.setHint("https://api.example.com/v1/ or http://127.0.0.1:11434/v1/");
            baseField.setText(prefs.getString("custom_base", ""));
            baseField.setTextSize(15);
            baseField.setTextColor(ink);
            baseField.setHintTextColor(quiet);
            baseField.setBackground(shape(soft,16));
            baseField.setPadding(dp(16),dp(14),dp(16),dp(14));
            baseField.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
            add(baseField,16);
        }
        final EditText serverInput = baseField;
        LinearLayout field = new LinearLayout(this);
        field.setGravity(Gravity.CENTER_VERTICAL);
        field.setBackground(shape(soft,16));
        EditText key = new EditText(this);
        key.setSingleLine(true);
        key.setHint(maker == Ai.CUSTOM ? "Key (optional on localhost)" : maker == Ai.OPENROUTER && !session.signing.isEmpty() ? "Code from the page" : maker.title+" key");
        key.setTextSize(16);
        key.setTextColor(ink);
        key.setHintTextColor(quiet);
        key.setBackground(null);
        key.setPadding(dp(16),dp(16),dp(8),dp(16));
        key.setSaveEnabled(false);
        key.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO);
        key.setImeOptions(EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING | EditorInfo.IME_ACTION_DONE);
        key.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        key.setTypeface(Typeface.DEFAULT);
        field.addView(key,new LinearLayout.LayoutParams(0,-2,1));
        TextView paste = text("Paste",16,ink);
        paste.setTypeface(Typeface.create("sans-serif-medium",0));
        paste.setGravity(Gravity.CENTER);
        paste.setPadding(dp(16),0,dp(16),0);
        paste.setMinHeight(dp(48));
        tap(paste,() -> {
            ClipData clip = getSystemService(ClipboardManager.class).getPrimaryClip();
            CharSequence words = clip == null || clip.getItemCount() == 0 ? null : clip.getItemAt(0).getText();
            if (words != null) { key.setText(words.toString().trim()); key.setSelection(key.length()); }
        });
        field.addView(paste);
        add(field,24);
        TextView wrong = label(problem);
        problem = "";
        wrong.setTextColor(ink);
        wrong.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        space();
        button(maker == Ai.OPENROUTER && !session.signing.isEmpty() ? "Go on" : "Save key",true,() -> {
            String base = "";
            if (maker == Ai.CUSTOM) {
                base = Ai.normalizeCustomBase(serverInput == null ? "" : serverInput.getText().toString());
                if (base.isEmpty()) {
                    wrong.setText("Enter an https:// or http://127.0.0.1:... server URL.");
                    return;
                }
            }
            String value = key.getText().toString().trim();
            boolean allowEmpty = maker == Ai.CUSTOM && Ai.isLocalBase(base);
            if (!(allowEmpty && value.isEmpty()) && !value.matches("[!-~]{1,1024}")) {
                wrong.setText(value.isEmpty() ? "Paste your key first." : "Paste the whole key, without spaces inside.");
                return;
            }
            key.getText().clear();
            if (!value.isEmpty() && (maker != Ai.OPENROUTER || session.signing.isEmpty() || value.startsWith("sk-"))) maker = Ai.of(value,maker);
            save(value,base);
        });
        if (maker == Ai.OPENROUTER) button("Sign in with OpenRouter",false,() -> {
            try {
                String secret = Provider.secret();
                startActivity(new Intent(Intent.ACTION_VIEW,android.net.Uri.parse(Provider.signIn(secret))));
                session.signing = secret;
                problem = "Allow Openfall there, copy the code and paste it here.";
                render();
            } catch (ActivityNotFoundException | java.security.GeneralSecurityException none) { wrong.setText("There is no browser on this phone. Paste a key instead."); }
        });
        if (!maker.site.isEmpty()) button("Get a key",false,() -> {
            try { startActivity(new Intent(Intent.ACTION_VIEW,android.net.Uri.parse(maker.site))); }
            catch (ActivityNotFoundException none) { wrong.setText(maker.site); }
        });
    }

    private void home() {
        boolean has = new Vault(this).enabled();
        if (!connected && !Endpoint.preview()) { access(); return; }
        LinearLayout stage = new LinearLayout(this);
        stage.setOrientation(LinearLayout.VERTICAL);
        stage.setGravity(Gravity.CENTER);
        stage.setPadding(0,dp(32),0,dp(32));
        LinearLayout pill = new LinearLayout(this);
        pill.setGravity(Gravity.CENTER_VERTICAL);
        pill.setPadding(dp(24),0,dp(24),0);
        GradientDrawable black = shape(0xff000000,64);
        black.setStroke(1,0x1fffffff);
        pill.setBackground(new android.graphics.drawable.RippleDrawable(android.content.res.ColorStateList.valueOf(0x44ffffff),black,null));
        pill.setElevation(dp(8));
        ImageView bird = new ImageView(this);
        bird.setImageResource(R.drawable.mark);
        pill.addView(bird,dp(32),dp(32));
        TextView go = text(session.active ? "Go on" : "Start",20,0xffffffff);
        go.setGravity(Gravity.CENTER);
        pill.addView(go,new LinearLayout.LayoutParams(0,-2,1));
        ImageView sound = new ImageView(this);
        sound.setImageResource(R.drawable.sound);
        pill.addView(sound,dp(32),dp(32));
        pill.setContentDescription("Start Openfall");
        pill.setOnTouchListener((v,e) -> {
            int kind = e.getActionMasked();
            if (kind == MotionEvent.ACTION_DOWN) v.animate().scaleX(.97f).scaleY(.97f).setDuration(120).start();
            else if (kind == MotionEvent.ACTION_UP || kind == MotionEvent.ACTION_CANCEL) v.animate().scaleX(1).scaleY(1).setDuration(160).start();
            return false;
        });
        tap(pill,() -> start(""));
        stage.addView(pill,dp(240),dp(72));
        TextView hint = text("It stays with you in every app. Just speak.",16,quiet);
        hint.setGravity(Gravity.CENTER);
        hint.setPadding(0,dp(16),0,0);
        stage.addView(hint);
        sessionStatus = text("",16,ink);
        sessionStatus.setGravity(Gravity.CENTER);
        sessionStatus.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        stage.addView(sessionStatus);
        showSessionStatus();
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-1,-2,1);
        column.addView(stage,at);
        LinearLayout card = group();
        if (devices.optBoolean("linked") && !devices.optBoolean("admin")) {
            row(card,"Run on",session.computer ? devices.optString("computer","Computer") : "This phone",() -> {
                if (session.running()) return;
                session.computer = !session.computer;
                show(4);
            });
        }
        String[] tries = has ? new String[]{"Find a cafe near me","Turn on dark mode","Set an alarm for 7:30"}
            : new String[]{"Set an alarm for 7:30","Open Settings","Scroll down"};
        for (String words : tries) row(card,"“"+words+"”","→",() -> start(words));
    }

    private void options() {
        String waits = Update.ready(this);
        if (!waits.isEmpty() || Update.busy) {
            row(group(),"Update to "+Update.name(waits),Update.busy ? "Getting it…" : "Install",this::update);
            if (!Update.problem.isEmpty()) label(Update.problem);
        }
        LinearLayout first = group();
        Ai ai = new Vault(this).ai();
        row(first,"AI",ai != null ? ai.title : "None",() -> show(3));
        boolean auto = session.autoMode();
        row(first,"Auto mode: never ask",auto,() -> {
            if (auto) {
                session.setAuto(false);
                show(5);
            } else {
                new android.app.AlertDialog.Builder(this)
                    .setTitle("Turn on auto mode?")
                    .setMessage("Openfall will not ask you anything any more. When you say “order it”, “pay the bill”, “send it” or “delete it”, it does that at once, and some of it cannot be undone.\n\nIt still does only what you asked for. It never types passwords, card numbers or codes, and never pays twice for one request.")
                    .setPositiveButton("Turn On",(d,w) -> { session.setAuto(true); show(5); })
                    .setNegativeButton("Cancel",null)
                    .show();
            }
        });
        row(first,"Look","→",() -> show(12));
        row(first,"Preview","→",() -> openEnginePage(14));
        row(first,"My instructions","→",() -> openEnginePage(13));
        row(first,"App notes","→",() -> openEnginePage(15));
        row(first,"Workflows","→",() -> openEnginePage(16));
        row(first,"External tools","→",() -> openEnginePage(17));
        row(first,"Linked devices","→",this::openLinks);
        row(first,"Memory","→",() -> openEnginePage(8));
        row(first,"API spending","→",() -> openEnginePage(9));
        row(first,"Scheduled tasks","→",() -> openEnginePage(10));
        row(first,"What Openfall did lately…","→",() -> openEnginePage(11));
        LinearLayout island = group();
        boolean dot = prefs.getBoolean("dot",true);
        row(island,"Dot at the edge",dot,() -> {
            prefs.edit().putBoolean("dot",!dot).apply();
            show(5);
        });
        RoleManager roles = getSystemService(RoleManager.class);
        if (roles.isRoleAvailable(RoleManager.ROLE_ASSISTANT)) {
            boolean held = roles.isRoleHeld(RoleManager.ROLE_ASSISTANT);
            row(island,"Assistant gesture",on(held),() -> {
                away = true;
                if (held) settings(Settings.ACTION_VOICE_INPUT_SETTINGS);
                else startActivityForResult(roles.createRequestRoleIntent(RoleManager.ROLE_ASSISTANT),5);
            });
        }
        LinearLayout phone = group();
        row(phone,"Accessibility",on(Hands.connected()),() -> { away = true; settings(Settings.ACTION_ACCESSIBILITY_SETTINGS); });
        String speech = !session.mic() ? "Off" : Voice.available(this) ? "On-device" : "Unavailable";
        row(phone,"Microphone",speech,() -> {
            away = true;
            if (session.mic()) app();
            else requestPermissions(new String[]{Manifest.permission.RECORD_AUDIO},4);
        });
        Voice voice = session.voice;
        String print = voice.enrolling() ? voice.prompt() : voice.printOn() ? "On" : voice.canCheckVoice() ? "Off" : "Unavailable";
        row(phone,"Only my voice",print,() -> {
            android.app.AlertDialog.Builder dialog = new android.app.AlertDialog.Builder(this).setTitle("Only my voice");
            if (voice.enrolling()) dialog.setMessage(voice.prompt())
                .setPositiveButton("Cancel setup",(d,w) -> { voice.cancelVoicePrint(); show(5); });
            else if (voice.printOn()) dialog.setMessage("Your voice print stays on this device.")
                .setPositiveButton("Remove voice print",(d,w) -> { voice.removeVoicePrint(); show(5); });
            else if (!voice.canCheckVoice()) dialog.setMessage(VoicePrint.UNAVAILABLE);
            else if (!session.mic()) dialog.setMessage("Allow the microphone to set up Only my voice.");
            else if (session.running()) dialog.setMessage("Finish the current task first.");
            else dialog.setMessage("Say three short sentences. Your voice print stays on this device.")
                .setPositiveButton("Set up",(d,w) -> { voice.startVoicePrint(); show(5); });
            dialog.setNegativeButton("Close",null).show();
        });
        Ai speaker = new Vault(this).ai();
        boolean speaks = speaker != null && speaker.speaks(), live = prefs.getBoolean("live_voice",false);
        row(phone,"Live voice",!speaks ? "Unavailable" : voice.printOn() ? "Off" : live,() -> {
            if (speaks && live) { session.setLiveVoice(false); show(5); return; }
            android.app.AlertDialog.Builder dialog = new android.app.AlertDialog.Builder(this).setTitle("Live voice");
            if (!speaks) dialog.setMessage("This needs an OpenAI or Gemini key.");
            else if (voice.printOn()) dialog.setMessage("Turn off Only my voice first.");
            else dialog.setMessage("Answers start sooner. While the microphone is on, what is said near the phone goes to "+speaker.title+" as sound, and it costs more than normal requests.")
                .setPositiveButton("Turn on",(d,w) -> { session.setLiveVoice(true); show(5); });
            dialog.setNegativeButton("Close",null).show();
        });
        boolean free = getSystemService(PowerManager.class).isIgnoringBatteryOptimizations(getPackageName());
        row(phone,"Battery",free ? "Always ready" : "Limited",() -> { away = true; settings(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS); });
        row(phone,"Modify system settings",on(Settings.System.canWrite(this)),() -> {
            away = true;
            try { startActivity(new Intent(Settings.ACTION_MANAGE_WRITE_SETTINGS, android.net.Uri.parse("package:" + getPackageName()))); }
            catch (ActivityNotFoundException | SecurityException unavailable) {
                Toast.makeText(this,"Open this switch in Android settings.",Toast.LENGTH_LONG).show();
            }
        });
        android.app.NotificationManager nm = getSystemService(android.app.NotificationManager.class);
        row(phone,"Do Not Disturb access",on(nm != null && nm.isNotificationPolicyAccessGranted()),() -> {
            away = true;
            settings(Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS);
        });
        if (Update.able()) {
            boolean look = Update.on(this);
            row(phone,"Look for new versions",look,() -> { prefs.edit().putBoolean("updates",!look).apply(); show(5); });
        }
        boolean hasResume = ResumeFile.has(this);
        row(phone,"Resume",hasResume ? ResumeFile.name(this) : "Not set",() -> {
            if (!hasResume) {
                away = true;
                try { startActivityForResult(ResumeFile.pickIntent(), 6); }
                catch (ActivityNotFoundException | SecurityException unavailable) {
                    Toast.makeText(this,"No file picker is available.",Toast.LENGTH_LONG).show();
                }
            } else {
                new android.app.AlertDialog.Builder(this).setTitle("Resume")
                    .setMessage(ResumeFile.name(this) + " stays on this phone only.")
                    .setPositiveButton("Choose another",(d,w) -> {
                        away = true;
                        try { startActivityForResult(ResumeFile.pickIntent(), 6); }
                        catch (ActivityNotFoundException | SecurityException unavailable) {
                            Toast.makeText(this,"No file picker is available.",Toast.LENGTH_LONG).show();
                        }
                    })
                    .setNeutralButton("Remove",(d,w) -> new Thread(() -> {
                        ResumeFile.clear(getApplicationContext());
                        runOnUiThread(() -> { if (!isDestroyed() && !isFinishing() && page == 5) show(5); });
                    }).start())
                    .setNegativeButton("Close",null).show();
            }
        });
        if (!free) add(text("Some phones stop apps to save battery. Allow Openfall there if the dot goes away.",14,quiet),16);
    }

    private void openEnginePage(int next) {
        settingText = settingState = "";
        instructionsDraft = null;
        forgetMemory = false;
        show(next);
        loadEnginePage(null);
    }

    private void loadEnginePage(String change) {
        if (readingSetting || Endpoint.preview()) return;
        int current = page;
        if (current < 8 || isDestroyed()) return;
        if (change != null && session.running()) {
            Toast.makeText(this,"Finish the current task first.",Toast.LENGTH_SHORT).show();
            return;
        }
        readingSetting = true;
        new Thread(() -> {
            String content, state = "";
            try {
                if (current == 14) {
                    if (change != null) session.setting("mode", change);
                    content = session.setting("mode");
                    prefs.edit().putString("run_mode", content.trim()).apply();
                } else if (current == 15) {
                    content = session.setting("notes", "list");
                } else if (current == 16) {
                    content = session.setting("workflow", "list", "--json");
                } else if (current == 17) {
                    content = session.setting("tools", "list");
                } else {
                    String command = current == 8 ? "memory" : current == 9 ? "spending" : current == 10 ? "later" : current == 13 ? "instructions" : "log";
                    if (change != null) {
                        if (current == 13) session.settingInput(change, "instructions", "set");
                        else session.setting(command, change);
                    }
                    content = current == 11 ? session.setting(command,"30") : session.setting(command);
                    if (current == 8) state = session.setting("memory","state");
                }
            } catch (Exception failed) {
                content = "Could not read or update this setting.";
            }
            String result = content, mode = state;
            runOnUiThread(() -> {
                readingSetting = false;
                if (!isDestroyed() && page == current && !session.locked()) {
                    settingText = result;
                    settingState = mode;
                    show(page);
                } else if (!isDestroyed() && page >= 8 && page != current) loadEnginePage(null);
                if (change != null && current == 8) session.refreshSpeech();
                if (current == 14) session.draw();
            });
        }).start();
    }

    private void runEngineAction(String input, String... args) {
        if (readingSetting || Endpoint.preview() || isDestroyed()) return;
        if (session.running()) {
            Toast.makeText(this,"Finish the current task first.",Toast.LENGTH_SHORT).show();
            return;
        }
        readingSetting = true;
        new Thread(() -> {
            String msg = "";
            try { msg = session.settingInput(input, args); }
            catch (Exception failed) { msg = "Could not update this setting."; }
            String out = msg;
            runOnUiThread(() -> {
                readingSetting = false;
                if (!isDestroyed()) {
                    if (!out.isEmpty()) Toast.makeText(this, out, Toast.LENGTH_SHORT).show();
                    loadEnginePage(null);
                }
            });
        }).start();
    }

    private void enginePage() {
        if (page == 8) {
            label("See what Openfall remembers, including facts you shared with linked devices.");
            LinearLayout actions = group();
            if (!settingState.isEmpty()) {
                boolean on = "on".equals(settingState);
                row(actions,"Remember between tasks",on,() -> loadEnginePage(on ? "off" : "on"));
            }
            if (forgetMemory) {
                row(actions,"Forget memory on this phone","Forget",() -> {
                    forgetMemory = false;
                    loadEnginePage("forget");
                });
                row(actions,"Keep memory","Cancel",() -> { forgetMemory = false; show(8); });
            } else row(actions,"Forget memory on this phone","→",() -> { forgetMemory = true; show(8); });
            label("Say “when I say …, do …” to make a voice shortcut.");
        } else if (page == 9) {
            label("Today’s reported API costs and daily limit.");
            LinearLayout actions = group();
            EditText amount = linkField(actions,"Daily limit in US dollars",false);
            amount.setInputType(InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_FLAG_DECIMAL);
            row(actions,"Save daily limit","→",() -> {
                String value = amount.getText().toString().trim();
                if (!value.matches("[0-9]*[.]?[0-9]+")) {
                    amount.setError("Enter a positive dollar amount.");
                    return;
                }
                double parsed = Double.parseDouble(value);
                if (!Double.isFinite(parsed) || parsed <= 0) {
                    amount.setError("Enter a positive dollar amount.");
                    return;
                }
                loadEnginePage(value);
            });
            row(actions,"Turn off daily limit","→",() -> loadEnginePage("off"));
        } else if (page == 11) {
            label("Your last tasks, their steps, and what happened. This log stays on this device.");
            LinearLayout actions = group();
            row(actions,"Copy","→",() -> getSystemService(ClipboardManager.class)
                .setPrimaryClip(ClipData.newPlainText("What Openfall did lately",settingText)));
            row(actions,"Clear","→",() -> loadEnginePage("clear"));
        } else if (page == 13) {
            label("Sent with every task as your own wishes (at most 1,500 characters). They never approve risky steps or turn off questions.");
            LinearLayout card = group();
            EditText box = new EditText(this);
            box.setTextColor(ink);
            box.setHintTextColor(quiet);
            box.setHint("Use the mail app of this computer. Answer in German.");
            box.setMinLines(4);
            box.setMaxLines(8);
            box.setGravity(Gravity.TOP | Gravity.START);
            box.setFilters(new android.text.InputFilter[]{new android.text.InputFilter.LengthFilter(1500)});
            box.setText(instructionsDraft != null ? instructionsDraft : settingText);
            box.addTextChangedListener(new android.text.TextWatcher() {
                @Override public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
                @Override public void onTextChanged(CharSequence s, int start, int before, int count) {}
                @Override public void afterTextChanged(android.text.Editable s) { instructionsDraft = s.toString(); }
            });
            box.setPadding(dp(16), dp(12), dp(16), dp(12));
            card.addView(box, new LinearLayout.LayoutParams(-1, -2));
            row(card, "Save", "→", () -> {
                instructionsDraft = null;
                loadEnginePage(box.getText().toString().trim());
            });
            row(card, "Clear", "→", () -> {
                instructionsDraft = null;
                loadEnginePage("");
            });
            LinearLayout mem = group();
            row(mem, "What Openfall remembers", "→", () -> openEnginePage(8));
            return;
        } else if (page == 14) {
            String cur = settingText.trim();
            LinearLayout actions = group();
            row(actions,"Off",!"preview".equals(cur) && !"guide".equals(cur),() -> loadEnginePage("run"));
            row(actions,"Preview (dry run)","preview".equals(cur),() -> loadEnginePage("preview"));
            row(actions,"Guide me","guide".equals(cur),() -> loadEnginePage("guide"));
            return;
        } else if (page == 15) {
            try {
                JSONObject notes = new JSONObject(settingText.isEmpty() ? "{}" : settingText);
                java.util.ArrayList<String> apps = new java.util.ArrayList<>();
                java.util.Iterator<String> it = notes.keys();
                while (it.hasNext()) apps.add(it.next());
                java.util.Collections.sort(apps);
                if (!apps.isEmpty()) {
                    LinearLayout list = group();
                    for (String app : apps) {
                        String note = notes.optString(app, "");
                        String shortNote = note.length() > 48 ? note.substring(0, 48) + "…" : note;
                        row(list, app + ": " + shortNote, "Remove", () -> runEngineAction(null, "notes", app, "--clear"));
                    }
                }
            } catch (Exception ignored) {}
            LinearLayout form = group();
            EditText appField = linkField(form, "App name", false);
            EditText noteField = linkField(form, "Instruction for this app", false);
            row(form, "Save", "→", () -> {
                String a = appField.getText().toString().trim();
                String t = noteField.getText().toString().trim();
                if (a.isEmpty()) { appField.setError("Enter an app name."); return; }
                runEngineAction(null, "notes", a, t.isEmpty() ? "--clear" : t);
            });
            return;
        } else if (page == 16) {
            try {
                JSONArray arr = new JSONArray(settingText.isEmpty() ? "[]" : settingText);
                if (arr.length() > 0) {
                    LinearLayout list = group();
                    for (int i = 0; i < arr.length(); i++) {
                        JSONObject wf = arr.optJSONObject(i);
                        if (wf == null) continue;
                        String name = wf.optString("name", "");
                        if (name.isEmpty()) continue;
                        JSONArray params = wf.optJSONArray("params");
                        row(list, name, "→", () -> {
                            android.app.AlertDialog.Builder dlg = new android.app.AlertDialog.Builder(this).setTitle(name);
                            java.util.ArrayList<String> keys = new java.util.ArrayList<>();
                            java.util.ArrayList<EditText> inputs = new java.util.ArrayList<>();
                            if (params != null && params.length() > 0) {
                                LinearLayout box = new LinearLayout(this);
                                box.setOrientation(LinearLayout.VERTICAL);
                                box.setPadding(dp(20), dp(8), dp(20), 0);
                                for (int j = 0; j < params.length(); j++) {
                                    String p = params.optString(j, "");
                                    if (p.isEmpty()) continue;
                                    EditText f = new EditText(this);
                                    f.setHint(p);
                                    f.setSingleLine();
                                    box.addView(f);
                                    keys.add(p);
                                    inputs.add(f);
                                }
                                dlg.setView(box);
                            }
                            dlg.setPositiveButton("Run", (d, w) -> {
                                if (keys.isEmpty()) {
                                    start("run workflow " + name);
                                } else {
                                    StringBuilder sb = new StringBuilder("run workflow ").append(name).append(" with ");
                                    for (int j = 0; j < keys.size(); j++) {
                                        if (j > 0) sb.append("; ");
                                        String v = inputs.get(j).getText().toString().trim();
                                        boolean quote = v.isEmpty() || v.indexOf(';') >= 0 || v.indexOf('=') >= 0
                                            || v.indexOf('"') >= 0 || v.indexOf('\\') >= 0
                                            || v.indexOf('\n') >= 0 || v.indexOf('\r') >= 0;
                                        sb.append(keys.get(j)).append('=').append(quote ? JSONObject.quote(v) : v);
                                    }
                                    start(sb.toString());
                                }
                            });
                            dlg.setNeutralButton("Forget", (d, w) -> runEngineAction(null, "workflow", "forget", name));
                            dlg.setNegativeButton("Cancel", null);
                            dlg.show();
                        });
                    }
                }
            } catch (Exception ignored) {}
            LinearLayout form = group();
            EditText wfNameField = linkField(form, "Name (e.g. daily-mail)", false);
            EditText wfReqField = linkField(form, "Request to record", false);
            row(form, "Save workflow", "→", () -> {
                String n = wfNameField.getText().toString().trim();
                String r = wfReqField.getText().toString().trim();
                if (n.isEmpty() || r.isEmpty()) { wfNameField.setError("Enter a name and request."); return; }
                start("save workflow " + n + ": " + r);
            });
            return;
        } else if (page == 17) {
            boolean enabled = false;
            JSONArray servers = null;
            try {
                JSONObject obj = new JSONObject(settingText.isEmpty() ? "{}" : settingText);
                enabled = obj.optBoolean("enabled", false);
                servers = obj.optJSONArray("servers");
            } catch (Exception ignored) {}
            final boolean on = enabled;
            LinearLayout actions = group();
            row(actions, "Enable external tools", on, () -> runEngineAction(null, "tools", on ? "off" : "on"));
            if (servers != null && servers.length() > 0) {
                LinearLayout list = group();
                for (int i = 0; i < servers.length(); i++) {
                    JSONObject s = servers.optJSONObject(i);
                    if (s == null) continue;
                    String name = s.optString("name", "");
                    if (name.isEmpty()) continue;
                    String kind = s.optString("kind", "stdio");
                    String ro = s.optBoolean("read_only", false) ? " · read-only" : "";
                    boolean srvOn = s.optBoolean("enabled", false);
                    row(list, name + " (" + kind + ro + ")", srvOn ? "On" : "Off", () -> new android.app.AlertDialog.Builder(this)
                        .setTitle(name)
                        .setPositiveButton(srvOn ? "Disable" : "Enable", (d, w) -> runEngineAction(null, "tools", srvOn ? "disable" : "enable", name))
                        .setNeutralButton("Remove", (d, w) -> runEngineAction(null, "tools", "remove", name))
                        .setNegativeButton("Cancel", null)
                        .show());
                }
            }
            LinearLayout form = group();
            EditText nameField = linkField(form, "Name (e.g. calendar)", false);
            EditText urlField = linkField(form, "https://...", false);
            EditText keyField = linkField(form, "Key (optional)", true);
            row(form, "Add external tool", "→", () -> {
                String n = nameField.getText().toString().trim();
                String u = urlField.getText().toString().trim();
                String k = keyField.getText().toString().trim();
                if (n.isEmpty() || u.isEmpty()) { nameField.setError("Name and URL are required."); return; }
                if (k.isEmpty()) runEngineAction(null, "tools", "add", n, "--url", u);
                else runEngineAction(k + "\n", "tools", "add", n, "--url", u, "--bearer-stdin");
            });
            return;
        } else {
            label("Tasks and reminders run during an unlocked Openfall session. Say “what is scheduled” or “cancel the reminder”.");
        }
        if (!settingText.isEmpty()) {
            TextView contents = text(settingText,16,ink);
            if (page == 11) contents.setTextIsSelectable(true);
            add(contents,12);
        }
    }

    private void lookPage() {
        Look cur = Look.load(prefs);
        label("Colour");
        LinearLayout colors = group();
        for (int i = 0; i < Look.COLORS.length; i++) {
            String id = Look.COLORS[i];
            row(colors, Look.COLOR_LABELS[i], cur.color.equals(id) ? "✓" : "", () -> {
                new Look(id, cur.size, cur.speed).save(prefs);
                Hands.sampleLook();
                show(12);
            });
        }
        label("Words on screen");
        LinearLayout sizes = group();
        for (int i = 0; i < Look.SIZES.length; i++) {
            String id = Look.SIZES[i];
            row(sizes, Look.SIZE_LABELS[i], cur.size.equals(id) ? "✓" : "", () -> {
                new Look(cur.color, id, cur.speed).save(prefs);
                Hands.sampleLook();
                show(12);
            });
        }
        label("Cursor speed");
        LinearLayout speeds = group();
        for (int i = 0; i < Look.SPEEDS.length; i++) {
            String id = Look.SPEEDS[i];
            row(speeds, Look.SPEED_LABELS[i], cur.speed.equals(id) ? "✓" : "", () -> {
                new Look(cur.color, cur.size, id).save(prefs);
                Hands.sampleLook();
                show(12);
            });
        }
    }

    void openLinks() {
        linkForm = 0;
        show(7);
        loadLinks();
    }

    private void loadLinks() {
        new Thread(() -> {
            JSONObject status;
            try {
                Process p = session.linkProcess("devices-ui");
                p.getOutputStream().close();
                try (BufferedReader in = new BufferedReader(new InputStreamReader(p.getInputStream(),StandardCharsets.UTF_8))) {
                    status = new JSONObject(in.readLine());
                }
            } catch (Exception unavailable) {
                status = new JSONObject();
            }
            JSONObject found = status;
            runOnUiThread(() -> {
                devices = found;
                if (page == 4 && !linking) show(4);
                if (page == 7 && !linking && linkForm == 0) show(7);
            });
        }).start();
    }

    private EditText linkField(LinearLayout card,String hint,boolean secret) {
        EditText field = new EditText(this);
        field.setTextColor(ink);
        field.setHintTextColor(quiet);
        field.setHint(hint);
        field.setSingleLine(true);
        field.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO);
        field.setInputType(InputType.TYPE_CLASS_TEXT | (secret ? InputType.TYPE_TEXT_VARIATION_PASSWORD : InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS));
        card.addView(field,new LinearLayout.LayoutParams(-1,-2));
        return field;
    }

    private CheckBox shareSwitch(LinearLayout card) {
        CheckBox share = new CheckBox(this);
        share.setText("Usually share what I ask Openfall to remember");
        share.setTextColor(ink);
        share.setChecked(linkShare);
        share.setOnCheckedChangeListener((b,on) -> linkShare = on);
        card.addView(share);
        return share;
    }

    private void linkedPage() {
        if (!linkMessage.isEmpty()) label(linkMessage);
        if (linking) return;
        boolean linked = devices.optBoolean("linked"), admin = devices.optBoolean("admin");
        if (linkForm == 2 && !linked) {
            label("Paste the invitation from the computer.");
            LinearLayout card = group();
            EditText room = linkField(card,"Invitation from the computer",false);
            if (!invitation.isEmpty()) {
                room.setText(invitation);
                invitation = "";
            }
            shareSwitch(card);
            row(card,"Join","→",() -> {
                try {
                    JSONObject setup = new JSONObject().put("room",room.getText().toString().trim()).put("share",linkShare);
                    runLink("join-ui",setup.toString());
                } catch (JSONException invalid) { }
            });
            return;
        }
        if (linkForm == 3 && !linked) {
            label("Enter your wss:// relay address and access key.");
            LinearLayout card = group();
            EditText address = linkField(card,"Relay address (wss://)",false);
            EditText access = linkField(card,"Relay access key",true);
            shareSwitch(card);
            row(card,"Continue","→",() -> {
                try {
                    JSONObject setup = new JSONObject().put("address",address.getText().toString().trim())
                        .put("access",access.getText().toString().trim()).put("share",linkShare);
                    runLink("pair-ui",setup.toString());
                } catch (JSONException invalid) { }
            });
            return;
        }
        if (!linked) label("Pair once and choose what to remember on all your devices.");
        if (linked && !admin) label("Add or remove devices on the computer that started the link.");
        LinearLayout card = group();
        JSONArray peers = devices.optJSONArray("peers");
        for (int i = 0; peers != null && i < peers.length(); i++) {
            JSONObject peer = peers.optJSONObject(i);
            if (peer == null) continue;
            String name = peer.optString("name");
            row(card,name,admin ? "Remove…" : "Linked",() -> {
                if (!admin) return;
                new android.app.AlertDialog.Builder(this).setTitle("Remove " + name + "?")
                    .setMessage("The device will stop receiving new shared facts.")
                    .setNegativeButton("Cancel",null).setPositiveButton("Remove",(d,w) -> runLink("remove-ui",peer.optString("id"))).show();
            });
        }
        if (!linked) shareSwitch(card);
        if (!linked || admin) row(card,"Link a device","→",() -> {
            if (linked) runLink("pair-ui","{}");
            else try { runLink("pair-ui",new JSONObject().put("share",linkShare).toString()); } catch (JSONException ignored) { }
        });
        if (!linked) row(card,"Join a computer","→",() -> { linkForm = 2; show(7); });
        if (!linked) row(card,"Use my own relay","→",() -> { linkForm = 3; show(7); });
    }

    private void runLink(String operation,String setup) {
        if (linking) return;
        linking = true;
        session.linking = true;
        linkMessage = "Waiting for the other device…";
        show(7);
        new Thread(() -> {
            session.stopLinkedListener();
            try {
                Process p = session.linkProcess(operation);
                OutputStream input = p.getOutputStream();
                input.write((setup + "\n").getBytes(StandardCharsets.UTF_8));
                input.flush();
                try (BufferedReader in = new BufferedReader(new InputStreamReader(p.getInputStream(),StandardCharsets.UTF_8))) {
                    for (String line; (line = in.readLine()) != null;) {
                        String event = line;
                        runOnUiThread(() -> linkEvent(p,input,event));
                    }
                } finally { input.close(); }
            } catch (Exception unavailable) {
                runOnUiThread(() -> linkMessage = "Linked memory is unavailable.");
            }
            runOnUiThread(() -> {
                linking = false;
                session.linking = false;
                linkForm = 0;
                session.linkedReady();
                loadLinks();
            });
        }).start();
    }

    private void linkEvent(Process p,OutputStream input,String line) {
        try {
            JSONObject event = new JSONObject(line);
            JSONObject data = event.optJSONObject("data");
            switch (event.optString("event")) {
                case "taken":
                    new android.app.AlertDialog.Builder(this).setTitle("Linked devices")
                        .setMessage(event.optString("data","Start over with this device?"))
                        .setPositiveButton("Start over",(d,w) -> linkAnswer(input,"yes\n"))
                        .setNegativeButton("Cancel",(d,w) -> linkAnswer(input,"no\n"))
                        .setOnCancelListener(d -> linkAnswer(input,"no\n")).show();
                    break;
                case "invite":
                    if (data == null) return;
                    LinearLayout box = new LinearLayout(this);
                    box.setOrientation(LinearLayout.VERTICAL);
                    box.setGravity(Gravity.CENTER_HORIZONTAL);
                    box.setPadding(dp(20),dp(12),dp(20),dp(4));
                    String qr = data.optString("qr");
                    if (!qr.isEmpty()) {
                        String[] rows = qr.split("\n");
                        int n = rows.length, pad = 4, side = n + pad * 2;
                        Bitmap map = Bitmap.createBitmap(side,side,Bitmap.Config.RGB_565);
                        map.eraseColor(Color.WHITE);
                        for (int y = 0; y < n; y++) for (int x = 0; x < rows[y].length(); x++)
                            if (rows[y].charAt(x) == '1') map.setPixel(x + pad,y + pad,Color.BLACK);
                        ImageView img = new ImageView(this);
                        img.setImageBitmap(Bitmap.createScaledBitmap(map,dp(200),dp(200),false));
                        box.addView(img,new LinearLayout.LayoutParams(dp(200),dp(200)));
                    }
                    TextView code = text(data.optString("invitation"),14,ink);
                    code.setTextIsSelectable(true);
                    code.setPadding(0,dp(12),0,0);
                    box.addView(code);
                    new android.app.AlertDialog.Builder(this).setTitle("Link a device")
                        .setMessage("Scan with your camera or paste this invitation in Join a computer within 90 seconds.")
                        .setView(box).setPositiveButton("Continue",null).setNegativeButton("Cancel",(d,w) -> p.destroy())
                        .setOnCancelListener(d -> p.destroy()).show();
                    break;
                case "confirm":
                    if (data == null) return;
                    new android.app.AlertDialog.Builder(this).setTitle("Pair with " + data.optString("name") + "?")
                        .setMessage("Both devices must show " + data.optString("code") + ".")
                        .setPositiveButton("Pair",(d,w) -> linkAnswer(input,"yes\n"))
                        .setNegativeButton("Cancel",(d,w) -> linkAnswer(input,"no\n"))
                        .setOnCancelListener(d -> linkAnswer(input,"no\n")).show();
                    break;
                default:
                    linkMessage = event.optString("data","Linked memory is unavailable.");
            }
        } catch (JSONException plain) { linkMessage = line; }
    }

    private void linkAnswer(OutputStream input,String answer) {
        new Thread(() -> {
            try { input.write(answer.getBytes(StandardCharsets.UTF_8)); input.flush(); }
            catch (IOException lost) { }
        }).start();
    }

    private void back() {
        if (page == 7) {
            if (linkForm != 0 && !linking) { linkForm = 0; show(7); } else show(5);
        } else if (page >= 8) show(5);
        else if (page == 5) {
            if (session.voice.enrolling()) session.voice.cancelVoicePrint();
            show(4);
        }
        else if (page == 6) show(3);
        else if (page == 3 && prefs.getBoolean("ready",false)) show(5);
        else if (page > 0 && page < 4) show(page-1);
        else super.onBackPressed();
    }

    @Override public void onBackPressed() { back(); }

    private void start(String example) {
        if (!Hands.connected()) { show(4); return; }
        if (!example.isEmpty()) session.draft = example;
        if (!session.active || !session.listening || !example.isEmpty()) startActivity(listen(this).putExtra("type",!example.isEmpty()));
        moveTaskToBack(true);
    }

    private void save(String value, String base) {
        if (session.saving) return;
        session.save(maker,value,base);
        show(6);
    }

    private void removeKey() {
        if (session.saving) return;
        session.removeKey();
    }

    void saved() {
        if (session.saved == null) return;
        problem = session.saved;
        session.saved = null;
        if (!problem.isEmpty()) { show(6); return; }
        boolean first = !prefs.getBoolean("ready",false);
        prefs.edit().putBoolean("ready",true).apply();
        show(4);
        if (first && Build.VERSION.SDK_INT >= 33 && !getSystemService(android.app.NotificationManager.class).areNotificationsEnabled())
            requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS},3);
    }

    @Override public void onRequestPermissionsResult(int code,String[] names,int[] results) {
        super.onRequestPermissionsResult(code,names,results);
        if (code == 2) show(3);
        else if (code == 4) {
            if (!session.mic() && !shouldShowRequestPermissionRationale(Manifest.permission.RECORD_AUDIO)) app();
            show(5);
        }
    }

    private void showSessionStatus() {
        if (sessionStatus == null) return;
        String content = session.locked() ? "" : session.reply.isEmpty() ? session.step : session.reply;
        sessionStatus.setText(content);
        sessionStatus.setVisibility(content.isEmpty() ? View.GONE : View.VISIBLE);
    }

    void render() {
        if (Endpoint.preview()) return;
        showSessionStatus();
        if (page == 1 && Hands.connected()) show(session.mic() ? 3 : 2);
        else if (page == 4 && connected != Hands.connected()) show(4);
    }
}
