package org.openfall;

import android.app.Activity;
import android.content.Intent;
import android.media.projection.MediaProjectionConfig;
import android.media.projection.MediaProjectionManager;
import android.os.Build;
import android.os.Bundle;

// Only holds Android's own question.
public final class PlayConsent extends Activity {
    private static PlayConsent open;
    private long id;

    @Override public void onCreate(Bundle saved) {
        super.onCreate(saved);
        id = getIntent().getLongExtra("request",-1);
        getWindow().setLayout(1,1);
        if (id != PlayScreen.request || PlayScreen.question == null || PlayScreen.question.isDone()) { finish(); return; }
        open = this;
        if (saved != null) return;
        MediaProjectionManager manager = getSystemService(MediaProjectionManager.class);
        try {
            startActivityForResult(Build.VERSION.SDK_INT >= 34
                ? manager.createScreenCaptureIntent(MediaProjectionConfig.createConfigForDefaultDisplay())
                : manager.createScreenCaptureIntent(),1);
        } catch (RuntimeException unavailable) { no(); }
    }

    private void no() {
        if (id == PlayScreen.request && PlayScreen.question != null) PlayScreen.question.complete(false);
        finish();
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request,result,data);
        if (result != RESULT_OK || data == null || id != PlayScreen.request || PlayScreen.question == null || PlayScreen.question.isDone()) { no(); return; }
        try { startForegroundService(new Intent(this,PlayScreen.class).putExtra("request",id).putExtra("consent",data)); }
        catch (RuntimeException denied) { no(); return; }
        finish();
    }

    static void cancel(long id) {
        PlayConsent now = open;
        if (now == null || now.id != id) return;
        now.finishActivity(1);
        now.finish();
    }

    @Override protected void onDestroy() {
        if (open == this) open = null;
        super.onDestroy();
    }
}
