package org.openfall;

import android.animation.ValueAnimator;
import android.content.SharedPreferences;
import android.graphics.*;
import android.graphics.drawable.GradientDrawable;
import android.os.Build;
import android.text.TextUtils;
import android.view.*;
import android.view.inputmethod.*;
import android.widget.*;
import static android.view.WindowManager.LayoutParams.*;

final class Island {
    private final Hands service;
    private final Session s;
    private final SharedPreferences prefs;
    private final WindowManager windows;
    private final Panel pill, bubble;
    private final TextView label, recording, modeTag;
    private final EditText input;
    private final ImageView bird, stop, send;
    private final Wave wave;
    private int width, height, top, goal, side;
    private boolean dot, aside, working, live, editing;
    boolean hidden;
    private String shown = "";
    private Session.Job asked;
    private int number;
    private ValueAnimator size;
    private volatile long lastBubbleTouchMs;
    private final Runnable restore = () -> { aside = false; showCurrent(); };
    private int dp(float n) { return Math.round(n*service.getResources().getDisplayMetrics().density); }
    private void showCurrent() { show(s); }
    private boolean motion() { return ValueAnimator.areAnimatorsEnabled(); }

    private final class Panel extends LinearLayout {
        final WindowManager.LayoutParams layout;
        volatile Rect bounds = new Rect();
        int id = -1;
        final boolean lower;
        Panel(boolean lower) {
            super(Island.this.service);
            this.lower = lower;
            setGravity(Gravity.CENTER);
            setOrientation(lower ? VERTICAL : HORIZONTAL);
            setImportantForContentCapture(IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS);
            setImportantForAutofill(IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS);
            setBackground(round(Color.BLACK,lower ? 22 : 100));
            setClipToOutline(true);
            layout = new WindowManager.LayoutParams(WRAP_CONTENT,WRAP_CONTENT,TYPE_ACCESSIBILITY_OVERLAY,
                FLAG_NOT_TOUCH_MODAL | FLAG_LAYOUT_IN_SCREEN | (!lower ? FLAG_WATCH_OUTSIDE_TOUCH : 0),
                PixelFormat.TRANSLUCENT);
            layout.setFitInsetsTypes(0);
            layout.gravity = Gravity.TOP | Gravity.CENTER_HORIZONTAL;
            layout.softInputMode = SOFT_INPUT_ADJUST_NOTHING;
            layout.setTitle(lower ? "Openfall answer" : "Openfall");
            addOnLayoutChangeListener((v,l,t,r,b,ol,ot,or,ob) -> {
                id = createAccessibilityNodeInfo().getWindowId();
                if (Build.VERSION.SDK_INT >= 33 && getRootSurfaceControl() != null) {
                    Path path = new Path();
                    float radius = lower ? dp(22) : (b-t)/2f;
                    path.addRoundRect(0,0,r-l,b-t,radius,radius,Path.Direction.CW);
                    Region region = new Region();
                    region.setPath(path,new Region(0,0,r-l,b-t));
                    getRootSurfaceControl().setTouchableRegion(region);
                }
            });
        }
        @Override public boolean dispatchTouchEvent(MotionEvent e) {
            if (lower && e.getActionMasked() != MotionEvent.ACTION_OUTSIDE) {
                lastBubbleTouchMs = android.os.SystemClock.uptimeMillis();
            }
            return super.dispatchTouchEvent(e);
        }
        @Override public boolean onFilterTouchEventForSecurity(MotionEvent e) {
            return (e.getFlags() & (MotionEvent.FLAG_WINDOW_IS_OBSCURED | MotionEvent.FLAG_WINDOW_IS_PARTIALLY_OBSCURED)) == 0;
        }
        void place(int w, int h, int y, boolean focus, boolean secure) {
            int x = Math.max(-(width-w)/2,Math.min((width-w)/2,side));
            int flags = FLAG_NOT_TOUCH_MODAL | FLAG_LAYOUT_IN_SCREEN
                | (!lower ? FLAG_WATCH_OUTSIDE_TOUCH : 0)
                | (focus ? 0 : FLAG_NOT_FOCUSABLE)
                | (secure && !Endpoint.preview() ? FLAG_SECURE : 0);
            boolean add = getParent() == null;
            if (!add && layout.x == x && layout.y == y && layout.width == w && layout.height == h && layout.flags == flags) return;
            layout.x = x;
            layout.y = y;
            layout.width = w;
            layout.height = h;
            layout.flags = flags;
            int left = (width-w)/2+x;
            bounds = new Rect(left,y,left+w,y+h);
            try {
                if (add) windows.addView(this,layout);
                else windows.updateViewLayout(this,layout);
            } catch (WindowManager.BadTokenException | WindowManager.InvalidDisplayException | SecurityException | IllegalArgumentException ignored) {}
        }
        void remove() {
            animate().cancel();
            bounds = new Rect();
            if (getParent() != null) try { windows.removeViewImmediate(this); }
            catch (IllegalArgumentException detached) {}
        }
    }

    private GradientDrawable round(int color,int radius) {
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(color);
        bg.setStroke(1,0x1fffffff);
        bg.setCornerRadius(dp(radius));
        return bg;
    }

    private TextView text(String value) {
        TextView t = new TextView(service);
        t.setText(value);
        t.setTextColor(Color.WHITE);
        t.setTextSize(15);
        t.setTypeface(Typeface.create("sans-serif-medium",Typeface.NORMAL));
        t.setGravity(Gravity.CENTER);
        t.setIncludeFontPadding(false);
        return t;
    }

    private TextView button(String title,Runnable run) {
        TextView b = text(title);
        b.setBackground(round(0xff272727,24));
        b.setMinHeight(dp(48));
        b.setPadding(dp(12),dp(8),dp(12),dp(8));
        b.setFilterTouchesWhenObscured(true);
        b.setAccessibilityDelegate(new View.AccessibilityDelegate() {
            @Override public void onInitializeAccessibilityNodeInfo(View v,android.view.accessibility.AccessibilityNodeInfo n) {
                super.onInitializeAccessibilityNodeInfo(v,n);
                n.setClassName(Button.class.getName());
            }
        });
        b.setOnClickListener(v -> run.run());
        return b;
    }

    private LinearLayout.LayoutParams middle() {
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(0,WRAP_CONTENT,1);
        at.leftMargin = at.rightMargin = dp(8);
        return at;
    }

    // 48 dp wide to the finger, smaller to the eye.
    private ImageView icon(int image,String name,int size,Runnable run) {
        ImageView v = new ImageView(service) {
            @Override protected void onMeasure(int w,int h) {
                super.onMeasure(w,h);
                int side = (getMeasuredWidth()-dp(size))/2, ends = Math.max(0,(getMeasuredHeight()-dp(size))/2);
                setPadding(side,ends,side,ends);
            }
            @Override public CharSequence getAccessibilityClassName() { return Button.class.getName(); }
        };
        v.setImageResource(image);
        v.setContentDescription(name);
        v.setFilterTouchesWhenObscured(true);
        v.setOnClickListener(x -> run.run());
        pill.addView(v,dp(48),MATCH_PARENT);
        return v;
    }

    private void send() {
        String words = input.getText().toString();
        if (words.trim().isEmpty()) return;
        input.setText("");
        s.submit(words,false);
    }

    // An empty field offers the microphone, words offer to be sent.
    private void face() {
        boolean talk = input.getText().toString().trim().isEmpty() && s.mic();
        send.setImageResource(talk ? R.drawable.talk : R.drawable.send);
        send.setContentDescription(talk ? "Speak" : "Send");
        send.setAlpha(talk || input.length() > 0 ? 1f : .4f);
        send.setOnClickListener(v -> { if (talk) s.speak(); else send(); });
    }

    Island(Hands service) {
        this.service = service;
        s = Session.get(service);
        prefs = service.getSharedPreferences("setup",0);
        windows = service.getSystemService(WindowManager.class);
        pill = new Panel(false);
        bubble = new Panel(true);
        bubble.setPadding(dp(16),dp(16),dp(16),dp(16));
        bird = new ImageView(service);
        bird.setImageResource(R.drawable.mark);
        pill.addView(bird,dp(20),dp(20));
        modeTag = text("");
        modeTag.setTextSize(11);
        modeTag.setSingleLine();
        LinearLayout.LayoutParams tagAt = new LinearLayout.LayoutParams(WRAP_CONTENT,WRAP_CONTENT);
        tagAt.leftMargin = dp(6);
        pill.addView(modeTag,tagAt);
        label = text("");
        label.setSingleLine();
        label.setEllipsize(TextUtils.TruncateAt.END);
        label.setGravity(Gravity.START);
        pill.addView(label,middle());
        input = new EditText(service) {
            @Override public boolean onKeyPreIme(int key,KeyEvent event) {
                if (key != KeyEvent.KEYCODE_BACK) return super.onKeyPreIme(key,event);
                if (event.getAction() == KeyEvent.ACTION_UP) s.toggle();
                return true;
            }
            // The keyboard opens only for a window that already has the focus.
            @Override public void onWindowFocusChanged(boolean has) {
                super.onWindowFocusChanged(has);
                if (has) post(Island.this::keyboard);
            }
        };
        input.setBackground(null);
        input.setSingleLine();
        input.setTextSize(16);
        input.setTextColor(Color.WHITE);
        input.setHintTextColor(0xffaaaaaa);
        input.setHint("Ask Openfall…");
        input.setSaveEnabled(false);
        input.setImeOptions(EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING | EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_ACTION_SEND);
        input.addTextChangedListener(new android.text.TextWatcher() {
            public void beforeTextChanged(CharSequence t,int start,int count,int after) {}
            public void onTextChanged(CharSequence t,int start,int before,int count) {}
            public void afterTextChanged(android.text.Editable text) { s.draft = text.toString(); face(); }
        });
        input.setOnEditorActionListener((v,id,event) -> {
            if (Turn.send(v.getText().toString(),event == null || event.getAction() == KeyEvent.ACTION_DOWN)) send();
            return true;
        });
        input.setPadding(0,0,0,0);
        pill.addView(input,middle());
        wave = new Wave();
        pill.addView(wave,dp(24),dp(24));
        recording = text("");
        recording.setTextColor(0xffff635d);
        recording.setMinWidth(dp(48));
        recording.setGravity(Gravity.CENTER);
        recording.setOnClickListener(v -> s.stopRecording());
        recording.setVisibility(View.GONE);
        pill.addView(recording,WRAP_CONTENT,MATCH_PARENT);
        stop = icon(R.drawable.halt,"Stop",28,s::stop);
        send = icon(R.drawable.send,"Send",24,this::send);
        // The microphone stands in the field, and the wave switches it off and on.
        wave.setContentDescription("Microphone");
        wave.setOnClickListener(v -> s.toggle());
        pill.setOnClickListener(v -> { if (!s.typing) s.type(); });
        pill.setOnLongClickListener(v -> { s.settings(); return true; });
        pill.setOnTouchListener(new View.OnTouchListener() {
            float x,y;
            int origin;
            boolean moved;
            public boolean onTouch(View v, MotionEvent e) {
                float dx = e.getRawX()-x, dy = e.getRawY()-y;
                switch (e.getActionMasked()) {
                    case MotionEvent.ACTION_OUTSIDE:
                        noteOutside();
                        return false;
                    case MotionEvent.ACTION_DOWN:
                        x = e.getRawX(); y = e.getRawY(); origin = pill.layout.x; moved = false;
                        pill.setAlpha(.72f);
                        break;
                    case MotionEvent.ACTION_MOVE:
                        if (Math.max(Math.abs(dx),Math.abs(dy)) > dp(8)) {
                            moved = true;
                            v.cancelLongPress();
                            if (Math.abs(dx)>Math.abs(dy)) {
                                side = origin+Math.round(dx);
                                place(pill.layout.width);
                            }
                        }
                        break;
                    case MotionEvent.ACTION_CANCEL:
                    case MotionEvent.ACTION_UP:
                        pill.setAlpha(1);
                        if (moved) {
                            v.setPressed(false);
                            if (e.getActionMasked()==MotionEvent.ACTION_UP) {
                                if (Math.abs(dy)>Math.abs(dx) && dy < -dp(20)) s.end();
                                else if (Math.abs(dy)>Math.abs(dx) && dy > dp(20)) s.type();
                                else prefs.edit().putFloat("side",2f*pill.layout.x/width).apply();
                            }
                            return true;
                        }
                }
                return false;
            }
        });
        pill.setOnApplyWindowInsetsListener((v,insets) -> {
            pill.post(this::showCurrent);
            return insets;
        });
    }

    private final class Wave extends View {
        final Paint ink = new Paint(Paint.ANTI_ALIAS_FLAG);
        float volume;
        Wave() { super(Island.this.service); }
        @Override protected void onDraw(Canvas c) {
            ink.setStrokeCap(Paint.Cap.ROUND);
            ink.setStrokeWidth(dp(2.5f));
            ink.setColor(live ? 0xff8fe09e : Color.WHITE);
            for (int i=0;i<4;i++) {
                float h = i==1 ? 4 : i==2 ? 3 : 2;
                if (motion()) {
                    if (working) h += 2+2*Math.sin(android.os.SystemClock.uptimeMillis()/180.0-i);
                    else if (live) h += (9-h)*volume;
                }
                c.drawLine(dp(5+i*4.5f),dp(12-h),dp(5+i*4.5f),dp(12+h),ink);
            }
            if (working && motion()) postInvalidateOnAnimation();
        }
    }

    void level(float value) {
        if (!live || dot) return;
        wave.volume = value;
        wave.invalidate();
    }
    private void noteOutside() {
        long now = android.os.SystemClock.uptimeMillis();
        if (bubble.getParent() == null) {
            service.noteOutsideTouch(now);
        } else {
            pill.postDelayed(() -> {
                if (Math.abs(now - lastBubbleTouchMs) >= 50) service.noteOutsideTouch(now);
            }, 25);
        }
    }
    boolean hasFocus() {
        return (pill.getParent() != null && pill.hasWindowFocus())
            || (bubble.getParent() != null && bubble.hasWindowFocus());
    }
    boolean sendOutsideTouchForTest() {
        if ((pill.layout.flags & FLAG_WATCH_OUTSIDE_TOUCH) == 0) return false;
        long now = android.os.SystemClock.uptimeMillis();
        MotionEvent ev = MotionEvent.obtain(now, now, MotionEvent.ACTION_OUTSIDE, 0, 0, 0);
        try { pill.dispatchTouchEvent(ev); }
        finally { ev.recycle(); }
        return true;
    }
    boolean recordingCardShown() { return bubble.isShown() && !shown.isEmpty(); }

    boolean recordingIndicator() { return recording.isShown(); }

    boolean recordingConsentHint() { return label.isShown() && "Allow recording".contentEquals(label.getText()); }

    boolean owns(int id) { return id >= 0 && (pill.id == id || bubble.id == id); }
    boolean overlaps(Rect r) { return Rect.intersects(r,pill.bounds) || Rect.intersects(r,bubble.bounds); }
    void aside() {
        clear();
        aside = true;
        s.ui.postDelayed(restore,1000);
    }
    void clear() {
        s.ui.removeCallbacks(restore);
        aside = false;
        if (size != null) size.cancel();
        goal = 0;
        pill.remove();
        bubble.remove();
        shown = "";
        editing = false;
    }

    private void place(int w) {
        int h = dot ? dp(24) : Math.max(dp(editing ? 52 : 36),label.getLineHeight()+dp(12));
        pill.place(w,h,top,editing,editing);
        if (bubble.getParent()!=null) bubble.place(bubble.layout.width,bubble.layout.height,top+h+dp(8),false,true);
    }

    private void resize(int w) {
        if (goal == w && size != null && size.isRunning()) return;
        goal = w;
        if (size != null) size.cancel();
        if (pill.getParent()==null || pill.layout.width==w || dot || !motion()) { place(w); return; }
        size = ValueAnimator.ofInt(pill.layout.width,w);
        size.setDuration(350);
        size.setInterpolator(t -> (float)((1-(1+8*t)*Math.exp(-8*t))/(1-9*Math.exp(-8))));
        size.addUpdateListener(a -> place((int)a.getAnimatedValue()));
        size.start();
    }

    void show(Session state) {
        if (aside) return;
        boolean demo = !s.preview.isEmpty();
        Recording capture = s.recording;
        boolean recordingNow = capture != null && capture.running();
        boolean askingToRecord = capture != null && capture.waiting();
        if (s.locked() || !demo && !recordingNow && !askingToRecord && (hidden || s.screen != null ||
                !s.active && s.recordingReply == null && (!prefs.getBoolean("ready",false) || !prefs.getBoolean("dot",true)))) {
            clear();
            return;
        }
        WindowMetrics metrics = windows.getCurrentWindowMetrics();
        width = metrics.getBounds().width();
        Insets safe = metrics.getWindowInsets().getInsetsIgnoringVisibility(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
        height = metrics.getBounds().height()-safe.bottom;
        top = safe.top+dp(8);
        boolean focus = !askingToRecord && !hidden && s.typing && (s.turn.pending == 0 || s.job != null && s.job.remote);
        dot = demo ? "dot".equals(s.preview) : !s.active && !recordingNow && !askingToRecord && s.recordingReply == null;
        boolean tick = !live && s.listening;
        live = s.listening && !focus && (demo || s.voice.live());
        working = s.running() || "working".equals(s.preview);
        wave.invalidate();
        side = dot ? (width-dp(40))/2 : Math.round(prefs.getFloat("side",0)*width/2);
        int max = width-dp(32)-2*Math.max(safe.left,safe.right);
        String words = askingToRecord ? "Allow recording" : recordingNow ? "" : s.words.isEmpty() ? s.taskList() : s.words;
        recording.setVisibility(recordingNow ? View.VISIBLE : View.GONE);
        if (recordingNow) {
            String elapsed = capture.seconds() + "s";
            recording.setText("● " + elapsed);
            recording.setContentDescription("Stop recording, " + elapsed);
        }
        int p = dot ? 0 : dp(16);
        pill.setPadding(p,0,dot ? 0 : focus || working ? dp(2) : p,0);
        send.setVisibility(focus ? View.VISIBLE : View.GONE);
        bird.setVisibility(dot ? View.GONE : View.VISIBLE);
        String runMode = prefs.getString("run_mode", "run");
        String modeWord = s.dictating ? "Typing" : "preview".equals(runMode) ? "Preview" : "guide".equals(runMode) ? "Guide" : "";
        boolean showMode = !dot && !modeWord.isEmpty();
        modeTag.setVisibility(showMode ? View.VISIBLE : View.GONE);
        if (showMode) {
            modeTag.setText(modeWord);
            modeTag.setTextColor(s.dictating ? 0xff8fe09e : "preview".equals(runMode) ? 0xffffb53d : 0xff86e09d);
        }
        label.setVisibility(dot || focus ? View.GONE : View.VISIBLE);
        label.setText(words);
        stop.setVisibility(working && !dot ? View.VISIBLE : View.GONE);
        wave.setVisibility(focus ? View.GONE : View.VISIBLE);
        input.setVisibility(focus ? View.VISIBLE : View.GONE);
        boolean open = focus && !editing;
        editing = focus;
        pill.setContentDescription(dot ? "Start Openfall" : focus ? "Close keyboard" :
            (live ? "Pause microphone" : "Listen") + (words.isEmpty() ? "" : ", "+words));
        int modeExtra = showMode ? Math.round(modeTag.getPaint().measureText(modeWord)) + dp(6) : 0;
        int need = Math.round(label.getPaint().measureText(words)) + modeExtra + dp((working ? 132 : 98) + (recordingNow ? 52 : 0));
        resize(dot ? dp(24) : Math.min(max,focus ? dp(380) : Math.max(dp(120),need)));
        if (tick && live) tick();
        if (open) {
            input.setText(s.draft);
            face();
            input.setSelection(input.length());
            input.post(this::keyboard);
        }
        String bubbleText = focus || hidden || askingToRecord ? "" : s.offeringAuto
            ? "Turn on auto mode?\n\nOpenfall will not ask you anything any more. When you say “order it”, “pay the bill”, “send it” or “delete it”, it does that at once, and some of it cannot be undone.\n\nIt still does only what you asked for. It never types passwords, card numbers or codes, and never pays twice for one request."
            : s.turn.pending != 0 || "question".equals(s.preview) ? s.question : s.reply;
        showBubble(bubbleText,max);
    }

    private void keyboard() {
        if (!editing || !input.hasWindowFocus()) return;
        input.requestFocus();
        service.getSystemService(InputMethodManager.class).showSoftInput(input,InputMethodManager.SHOW_IMPLICIT);
    }

    private void tick() { pill.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK); }

    private void showBubble(String message,int max) {
        int n = s.turn.pending;
        Session.Job job = s.job;
        String key = message.isEmpty() ? "" : message+s.expanded+s.action+s.offeringAuto+s.copyable+System.identityHashCode(s.picture);
        if (shown.equals(key) && asked == job && number == n) return;
        shown = key;
        asked = job;
        number = n;
        bubble.animate().cancel();
        if (message.isEmpty()) {
            if (bubble.getParent()!=null) bubble.animate().alpha(0).translationY(motion() ? -dp(12) : 0)
                .setDuration(160).withEndAction(bubble::remove).start();
            return;
        }
        tick();
        bubble.removeAllViews();
        boolean question = n != 0 || s.offeringAuto || "question".equals(s.preview);
        if (s.picture != null) {
            ImageView picture = new ImageView(service);
            picture.setImageBitmap(s.picture);
            picture.setAdjustViewBounds(true);
            Drawing drawing = s.drawing;
            picture.setMaxHeight(dp(drawing == null ? 210 : 420));
            LinearLayout.LayoutParams room = new LinearLayout.LayoutParams(MATCH_PARENT,WRAP_CONTENT);
            if (drawing != null) {
                room.bottomMargin = dp(12);
                picture.setContentDescription(drawing.alt[s.page]);
                // On to the next one, or at its left edge back to the one before.
                if (drawing.pages.length > 1) picture.setOnTouchListener((v,e) -> {
                    if (e.getAction() == android.view.MotionEvent.ACTION_UP) { v.performClick(); s.turn(e.getX() < v.getWidth()/4f ? -1 : 1); }
                    return true;
                });
            }
            bubble.addView(picture,room);
        }
        TextView body = text(message);
        body.setGravity(Gravity.START);
        body.setLineSpacing(dp(3),1);
        body.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        if (!question && !s.expanded) {
            body.setMaxLines(4);
            body.setEllipsize(TextUtils.TruncateAt.END);
        }
        if (!question) body.setOnClickListener(v -> s.expand());
        ScrollView scroll = new ScrollView(service);
        scroll.addView(body);
        bubble.addView(scroll,new LinearLayout.LayoutParams(MATCH_PARENT,WRAP_CONTENT,1));
        if (question || s.recordingReply != null || s.copyable || !s.action.isEmpty() && !"none".equals(s.action)) {
            LinearLayout row = new LinearLayout(service);
            row.setPadding(0,dp(16),0,0);
            if (s.offeringAuto) {
                TextView on = button("Turn On",() -> s.setAuto(true));
                TextView cancel = button("Cancel",s::cancelAutoOffer);
                LinearLayout.LayoutParams a = new LinearLayout.LayoutParams(0,WRAP_CONTENT,1);
                LinearLayout.LayoutParams b = new LinearLayout.LayoutParams(0,WRAP_CONTENT,1);
                b.leftMargin = dp(8);
                row.addView(on,a);
                row.addView(cancel,b);
            } else if (question) {
                for (String value : new String[]{"Yes","No"}) {
                    TextView b = button(value,() -> { if (job != null && s.job == job) s.answer(n,value); });
                    LinearLayout.LayoutParams item = new LinearLayout.LayoutParams(0,WRAP_CONTENT,1);
                    if (row.getChildCount()>0) item.leftMargin = dp(8);
                    row.addView(b,item);
                }
            } else if (s.recordingReply != null) {
                android.net.Uri file = s.recordingReply;
                row.addView(button("Show",() -> Recording.file(s,file,false)),new LinearLayout.LayoutParams(0,WRAP_CONTENT,1));
                LinearLayout.LayoutParams share = new LinearLayout.LayoutParams(0,WRAP_CONTENT,1);
                share.leftMargin = dp(8);
                row.addView(button("Share",() -> Recording.file(s,file,true)),share);
            } else if (s.copyable) {
                row.addView(button("Copy",s::copyReply),MATCH_PARENT,WRAP_CONTENT);
            } else row.addView(button("key".equals(s.action) ? "AI settings" : "Try again",s::recover),MATCH_PARENT,WRAP_CONTENT);
            bubble.addView(row,MATCH_PARENT,WRAP_CONTENT);
        }
        int w = Math.min(dp(360),max);
        int y = top+pill.layout.height+dp(8);
        bubble.measure(View.MeasureSpec.makeMeasureSpec(w,View.MeasureSpec.EXACTLY),
            View.MeasureSpec.makeMeasureSpec(Math.max(1,height-y-dp(16)),View.MeasureSpec.AT_MOST));
        bubble.place(w,bubble.getMeasuredHeight(),y,false,true);
        bubble.setAlpha(0);
        bubble.setTranslationY(motion() ? -dp(16) : 0);
        bubble.animate().alpha(1).translationY(0).setDuration(310)
            .setInterpolator(new android.view.animation.DecelerateInterpolator(2)).start();
    }
}
