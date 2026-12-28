package org.openfall;

import android.Manifest;
import android.app.Activity;
import android.app.role.RoleManager;
import android.content.*;
import android.os.*;
import android.provider.Settings;
import android.text.*;
import android.view.*;
import android.view.inputmethod.EditorInfo;
import android.widget.*;

public final class Main extends Activity {
    private Session session;
    private SharedPreferences prefs;
    private LinearLayout column;
    private EditText input;
    private TextView status, reply, question;
    private Button yes, no;
    private int page;
    private boolean listen, clearing;
    private String draft = "";

    static Intent listen(Context c) {
        return new Intent().setClassName(c, c.getPackageName() + ".Listen").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
    }

    private boolean fromButton(Intent intent) {
        return new ComponentName(this,getPackageName() + ".Listen").equals(intent.getComponent());
    }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        session = Session.get(this);
        prefs = getSharedPreferences("setup",MODE_PRIVATE);
        listen = state == null && fromButton(getIntent());
        page = prefs.getBoolean("ready",false) ? 4 : 0;
        if (getLastNonConfigurationInstance() instanceof String retained) draft = retained;
        else if (session.screen == null && !session.running()) session.typing = false;
        if (state != null) page = state.getInt("page",page);
        show(session.saving || session.saved != null ? 3 : page);
    }

    @Override public Object onRetainNonConfigurationInstance() { return draft; }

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
        super.onSaveInstanceState(out);
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        listen = fromButton(intent);
        if (page == 4 && hasWindowFocus()) begin();
    }

    @Override protected void onResume() {
        super.onResume();
        session.screen = this;
        saved();
        session.draw();
    }

    @Override public void onWindowFocusChanged(boolean focus) {
        super.onWindowFocusChanged(focus);
        if (focus) begin();
    }

    private void begin() {
        if (page != 4 || !listen || session.screen != this || session.locked()) return;
        listen = false;
        if (session.turn.pending != 0) return;
        if (input.length() == 0 && session.mic()) {
            session.typing = false;
            session.voice.listen();
        }
    }

    @Override protected void onPause() {
        if (session.screen == this) session.screen = null;
        if (!session.running() || !session.spoken && session.turn.pending == 0) session.voice.quiet();
        session.draw();
        super.onPause();
    }

    private TextView label(String words, int size) {
        TextView view = new TextView(this);
        view.setTextSize(size);
        view.setText(words);
        view.setSaveEnabled(false);
        column.addView(view);
        return view;
    }

    private Button button(String words, Runnable action) {
        Button b = new Button(this);
        b.setText(words);
        b.setAllCaps(false);
        b.setFilterTouchesWhenObscured(true);
        b.setOnClickListener(v -> action.run());
        column.addView(b);
        return b;
    }

    private EditText field(String hint) {
        EditText e = new EditText(this);
        e.setSingleLine(true);
        e.setHint(hint);
        e.setSaveEnabled(false);
        e.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO);
        e.setImeOptions(EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING | EditorInfo.IME_ACTION_GO);
        column.addView(e);
        return e;
    }

    private void show(int next) {
        page = next;
        ScrollView scroll = new ScrollView(this);
        column = new LinearLayout(this);
        column.setImportantForContentCapture(View.IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS);
        column.setOrientation(LinearLayout.VERTICAL);
        int p = (int)(22 * getResources().getDisplayMetrics().density);
        column.setPadding(p,p*2,p,p*2);
        scroll.addView(column);
        setContentView(scroll);
        label("Openfall",26);
        switch (page) {
            case 0:
                label("Ask to open an app or page, set an alarm, or bring up the dialer. You stay in control.",18);
                button("Get started", () -> show(1));
                break;
            case 1:
                label(getString(R.string.service_description),18);
                button("Open Android Accessibility", () -> {
                    try { startActivity(new Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)); }
                    catch (ActivityNotFoundException | SecurityException unavailable) { label("Open Accessibility in Settings.",16); }
                });
                button("Continue", () -> show(2));
                break;
            case 2:
                label("Use your voice or type. We use on-device speech when available. Otherwise Android’s speech service may send audio online. Say stop to cancel.",18);
                button("Use microphone", () -> requestPermissions(new String[]{Manifest.permission.RECORD_AUDIO},2));
                button("Type instead", () -> show(3));
                break;
            case 3:
                if (session.saving) { label("Saving…",18); break; }
                label("Use simple commands offline, or send requests and task context to OpenAI with your own API key. Usage may cost money.",18);
                EditText key = field("OpenAI API key");
                key.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
                button("Save key", () -> {
                    if (key.length() == 0) { key.setError("Enter your key"); return; }
                    String value = key.getText().toString();
                    key.getText().clear();
                    save(value);
                });
                button("Offline only · remove saved key", () -> save(""));
                if (prefs.getBoolean("ready",false)) button("Keep current choice", () -> show(4));
                break;
            default:
                status = label("",16);
                question = label("",18);
                yes = button("Allow once", () -> {});
                no = button("Deny", () -> {});
                input = field("Ask or add a detail");
                input.setText(draft);
                input.setSelection(input.length());
                input.setShowSoftInputOnFocus(false);
                input.requestFocus();
                input.setShowSoftInputOnFocus(true);
                input.addTextChangedListener(new TextWatcher() {
                    public void beforeTextChanged(CharSequence s,int start,int count,int after) {}
                    public void onTextChanged(CharSequence s,int start,int before,int count) {
                        if (!clearing && count > 0) session.type();
                    }
                    public void afterTextChanged(Editable e) { draft = e.toString(); }
                });
                input.setOnEditorActionListener((v,id,event) -> { send(); return true; });
                button("Run",this::send);
                button("Listen", () -> {
                    session.typing = false;
                    if (session.mic()) session.voice.listen();
                    else requestPermissions(new String[]{Manifest.permission.RECORD_AUDIO},4);
                });
                button("Stop",session::stop);
                reply = label("",18);
                button("Setup", () -> {
                    if (!session.running()) { session.voice.quiet(); show(1); }
                });
                RoleManager roles = getSystemService(RoleManager.class);
                if (roles.isRoleAvailable(RoleManager.ROLE_ASSISTANT) && !roles.isRoleHeld(RoleManager.ROLE_ASSISTANT))
                    button("Choose as assistant", () -> startActivityForResult(roles.createRequestRoleIntent(RoleManager.ROLE_ASSISTANT),5));
                render();
                begin();
        }
    }

    private void save(String value) {
        if (session.saving) return;
        session.save(value);
        show(3);
    }

    void saved() {
        if (session.saved == null) return;
        boolean ok = session.saved;
        session.saved = null;
        if (!ok) { show(3); label("Couldn’t save that choice.",16); return; }
        prefs.edit().putBoolean("ready",true).apply();
        listen = false;
        if (Build.VERSION.SDK_INT >= 33 && !getSystemService(android.app.NotificationManager.class).areNotificationsEnabled())
            requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS},3);
        else show(4);
    }

    @Override public void onRequestPermissionsResult(int code,String[] names,int[] results) {
        super.onRequestPermissionsResult(code,names,results);
        if (code == 2) show(3);
        else if (code == 3) show(4);
        else if (code == 4 && session.mic()) { listen = true; begin(); }
    }

    private void send() {
        session.voice.quiet();
        String words = input.getText().toString();
        clearing = true;
        input.getText().clear();
        clearing = false;
        session.submit(words,false);
    }

    void render() {
        if (page != 4 || reply == null) return;
        boolean locked = session.locked();
        int n = session.turn.pending;
        Session.Job job = session.job;
        status.setText(locked ? "Unlock to continue" : (session.step + "  " + session.voice.state).trim());
        reply.setText(locked ? "" : session.reply);
        question.setText(locked ? "" : session.question);
        yes.setVisibility(!locked && n != 0 ? View.VISIBLE : View.GONE);
        no.setVisibility(yes.getVisibility());
        yes.setOnClickListener(v -> { if (session.job == job) session.answer(n,"yes"); });
        no.setOnClickListener(v -> { if (session.job == job) session.answer(n,"no"); });
    }
}
