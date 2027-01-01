package org.openfall;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;

// Stay visible until the microphone foreground service has been promoted.
public final class Launch extends Activity {
    private static Launch waiting;
    private boolean started;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        getWindow().addFlags(android.view.WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL);
        getWindow().setLayout(1,1);
    }

    @Override protected void onResume() {
        super.onResume();
        if (started) return;
        started = true;
        Session s = Session.get(this);
        if (!getSharedPreferences("setup",0).getBoolean("ready",false) || !Hands.connected()) {
            startActivity(new Intent(this,Main.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            finish();
        } else if (s.locked()) finish();
        else {
            waiting = this;
            s.start(getIntent().getBooleanExtra("type",false));
            if (!s.active) ready();
        }
    }

    static void ready() {
        if (waiting != null) waiting.finish();
        waiting = null;
    }

    @Override protected void onDestroy() {
        if (waiting == this) waiting = null;
        super.onDestroy();
    }
}
