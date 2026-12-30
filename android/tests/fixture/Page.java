package org.openfall.fixture;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.graphics.Insets;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.text.InputType;
import android.view.MotionEvent;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.widget.*;

public class Page extends Activity {
    private int sends;
    private int ticks;
    private LinearLayout column;
    private Handler handler;
    private Runnable ticker;

    private Button button(String title) {
        Button b = new Button(this);
        b.setAllCaps(false);
        b.setText(title);
        column.addView(b);
        return b;
    }

    private TextView label(String text) {
        TextView t = new TextView(this);
        t.setText(text);
        column.addView(t);
        return t;
    }

    private EditText field(String hint, int inputType) {
        EditText f = new EditText(this);
        if (hint != null) f.setHint(hint);
        if (inputType != 0) f.setInputType(inputType);
        f.setSingleLine();
        column.addView(f);
        return f;
    }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        column = new LinearLayout(this);
        column.setOrientation(LinearLayout.VERTICAL);
        ScrollView page = new ScrollView(this);
        page.setClipToPadding(false);
        page.setOnApplyWindowInsetsListener((v, insets) -> {
            Insets bars = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            v.setPadding(bars.left, bars.top, bars.right, bars.bottom);
            return insets;
        });
        page.addView(column);
        setContentView(page);
        if (getIntent().getBooleanExtra("full",false))
            getWindow().getInsetsController().hide(WindowInsets.Type.systemBars());
        String screen = getIntent().getStringExtra("screen");
        if ("form".equals(screen) || "emoji".equals(screen)) {
            getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE);
            EditText topic = field("Topic", 0);
            field("Destination", 0);
            topic.requestFocus();
            Switch star = new Switch(this);
            star.setText("Star");
            column.addView(star);
            Button send = button("Send");
            send.setOnClickListener(v -> send.setText("Count " + ++sends));
        } else if ("touch".equals(screen) || "doubletap".equals(screen)) {
            TextView status = label("Ready for touch");
            View pad = new View(this);
            pad.setMinimumHeight(getResources().getDisplayMetrics().heightPixels);
            column.addView(pad);
            pad.setOnTouchListener(new View.OnTouchListener() {
                float startX, lastDownX, lastDownY;
                long lastDownMs;
                boolean two, doubleTap;
                @Override public boolean onTouch(View v, MotionEvent e) {
                    switch (e.getActionMasked()) {
                        case MotionEvent.ACTION_DOWN:
                            long now = e.getEventTime();
                            doubleTap = lastDownMs > 0 && now - lastDownMs < 400
                                && Math.abs(e.getX() - lastDownX) < 40 && Math.abs(e.getY() - lastDownY) < 40;
                            lastDownMs = now;
                            lastDownX = e.getX();
                            lastDownY = e.getY();
                            startX = e.getX();
                            two = false;
                            break;
                        case MotionEvent.ACTION_POINTER_DOWN: two = true; break;
                        case MotionEvent.ACTION_UP:
                            if (two) status.setText("Two fingers");
                            else if (doubleTap) status.setText("Double tapped");
                            else if (e.getX() < startX - 30) status.setText("Swiped left");
                            break;
                    }
                    return true;
                }
            });
        } else if ("password".equals(screen)) {
            Button pub = button("Public");
            pub.setOnClickListener(v -> pub.setText("Public ok"));
            EditText hidden = field("Hidden", InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
            hidden.setText("Dummy");
        } else if ("dialog".equals(screen)) {
            TextView status = label("Dialog idle");
            Button open = button("Open dialog");
            open.setOnClickListener(v -> {
                AlertDialog dlg = new AlertDialog.Builder(this)
                    .setTitle("App Dialog")
                    .setMessage("Choose one")
                    .setPositiveButton("Accept", (d, w) -> status.setText("Accepted"))
                    .setNegativeButton("Cancel", null)
                    .show();
                Button pos = dlg.getButton(AlertDialog.BUTTON_POSITIVE);
                if (pos != null) pos.setAllCaps(false);
                Button neg = dlg.getButton(AlertDialog.BUTTON_NEGATIVE);
                if (neg != null) neg.setAllCaps(false);
            });
        } else if ("toast".equals(screen)) {
            Button show = button("Show toast");
            show.setOnClickListener(v -> Toast.makeText(this, "Hello toast", Toast.LENGTH_LONG).show());
            Button ready = button("Ready");
            ready.setOnClickListener(v -> ready.setText("Toast ok"));
            Toast.makeText(this, "Hello toast", Toast.LENGTH_LONG).show();
        } else if ("web".equals(screen)) {
            StringBuilder hats = new StringBuilder("<meta name=viewport content='width=device-width'><h1>Hats</h1>");
            for (int i = 1; i <= 400; i++) hats.append("<p><a href='#' onclick=\"document.title=this.textContent;")
                .append("this.textContent='Chosen '+this.textContent;return false\">Straw hat ").append(i).append("</a><br><b>$")
                .append(i == 333 ? 5 : 20 + i).append("</b><br><button>Add to cart</button></p>");
            android.webkit.WebView web = new android.webkit.WebView(this);
            web.getSettings().setJavaScriptEnabled(true);
            web.loadDataWithBaseURL(null, hats.toString(), "text/html", "utf-8", null);
            setContentView(web);
            return;
        } else if ("clock".equals(screen)) {
            TextView clock = label("Tick 0");
            Button ping = button("Ping");
            ping.setOnClickListener(v -> ping.setText("Pong"));
            handler = new Handler(Looper.getMainLooper());
            ticker = new Runnable() {
                @Override public void run() {
                    clock.setText("Tick " + ++ticks);
                    handler.postDelayed(this, 200);
                }
            };
            handler.postDelayed(ticker, 200);
        } else if ("number".equals(screen)) {
            EditText qty = field("Quantity", InputType.TYPE_CLASS_NUMBER);
            EditText card = field("Card number", InputType.TYPE_CLASS_NUMBER);
            card.setText("4111");
            EditText unlabeled = field(null, InputType.TYPE_CLASS_NUMBER);
            unlabeled.setText("9999");
            Button save = button("Save");
            save.setOnClickListener(v -> save.setText("Qty " + qty.getText()));
        } else if ("select_edit".equals(screen)) {
            EditText topic = field("Topic", 0);
            topic.setText("Dear Sam, hello wrld. Best,");
            topic.requestFocus();
            topic.setSelection(10, 20);
            TextView ro = label("Read only sample text");
            ro.setTextIsSelectable(true);
        } else if ("back".equals(screen)) {
            label("First page");
            Button go = button("Open second");
            go.setOnClickListener(v -> startActivity(new Intent(this, Page.class).putExtra("screen", "sub")));
        } else if ("sub".equals(screen)) {
            label("Second page");
            Button done = button("Return");
            done.setOnClickListener(v -> finish());
        } else if ("engine".equals(screen)) {
            TextView sent = label("Sent 0");
            field("Topic", 0);
            field("Quantity", InputType.TYPE_CLASS_NUMBER);
            Switch star = new Switch(this);
            star.setText("Star");
            if (getIntent().getBooleanExtra("verify",false))
                star.setOnCheckedChangeListener((v,on) -> sent.setText(on ? "Star enabled" : "Star disabled"));
            column.addView(star);
            Button more = button("More");
            more.setOnClickListener(v -> startActivity(new Intent(this, Page.class).putExtra("screen", "engine2")));
            Button send = button("Send");
            send.setOnClickListener(v -> {
                sends++;
                send.setText("Count " + sends);
                sent.setText("Sent " + sends);
            });
        } else if ("engine2".equals(screen)) {
            label("Details page");
            field("Note", 0);
            Switch urgent = new Switch(this);
            urgent.setText("Urgent");
            column.addView(urgent);
            Button apply = button("Apply");
            apply.setOnClickListener(v -> apply.setText("Applied"));
            Button back = button("Back");
            back.setOnClickListener(v -> finish());
        } else {
            if ("long".equals(screen)) {
                for (int row = 0; row < 100; row++) {
                    LinearLayout line = new LinearLayout(this);
                    column.addView(line,new LinearLayout.LayoutParams(-1,4));
                    for (int item = 0; item < 30; item++) {
                        TextView link = new TextView(this);
                        link.setText("Link " + (row * 30 + item + 1));
                        link.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_YES);
                        line.addView(link,new LinearLayout.LayoutParams(0,-1,1));
                    }
                }
            }
            Button first = button("Hold");
            first.setOnLongClickListener(v -> { first.setText("Held"); return true; });
            for (int i = 1; i <= 40; i++) button("Row " + i);
            button("End");
        }
    }

    @Override protected void onDestroy() {
        if (handler != null && ticker != null) handler.removeCallbacks(ticker);
        super.onDestroy();
    }

    public static final class Locked extends Page {
        @Override public void onCreate(Bundle state) {
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
            super.onCreate(state);
        }
    }
}
