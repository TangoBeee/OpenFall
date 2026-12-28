package org.openfall.fixture;

import android.app.Activity;
import android.os.Bundle;
import android.text.InputType;
import android.view.WindowManager;
import android.widget.*;

public class Page extends Activity {
    private int sends;
    private LinearLayout column;

    private Button button(String title) {
        Button b = new Button(this);
        b.setText(title);
        column.addView(b);
        return b;
    }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        column = new LinearLayout(this);
        column.setOrientation(LinearLayout.VERTICAL);
        ScrollView page = new ScrollView(this);
        page.addView(column);
        setContentView(page);
        String screen = getIntent().getStringExtra("screen");
        if ("form".equals(screen)) {
            EditText field = new EditText(this);
            field.setHint("Topic");
            field.setSingleLine();
            column.addView(field);
            Switch star = new Switch(this);
            star.setText("Star");
            column.addView(star);
            Button send = button("Send");
            send.setOnClickListener(v -> send.setText("Count "+ ++sends));
        } else if ("password".equals(screen)) {
            button("Public");
            EditText field = new EditText(this);
            field.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
            field.setHint("Hidden");
            field.setText("Dummy");
            column.addView(field);
        } else {
            Button first = button("Hold");
            first.setOnLongClickListener(v -> { first.setText("Held"); return true; });
            for (int i = 1; i <= 80; i++) button("Row "+i);
        }
    }

    public static final class Locked extends Page {
        @Override public void onCreate(Bundle state) {
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
            super.onCreate(state);
        }
    }
}
