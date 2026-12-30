package org.openfall;

import android.app.Activity;
import android.content.Intent;
import android.media.projection.MediaProjectionConfig;
import android.media.projection.MediaProjectionManager;
import android.os.Build;
import android.os.Bundle;

public final class RecordingConsent extends Activity {
    private Recording recording;

    @Override public void onCreate(Bundle saved) {
        super.onCreate(saved);
        getWindow().setLayout(1,1);
        Recording next = Session.get(this).recording;
        if (next == null || next.id != getIntent().getLongExtra("id",0)) { finish(); return; }
        recording = next;
        next.consent = this;
        if (!next.waiting()) { finish(); return; }
        if (saved != null) return;
        MediaProjectionManager manager = getSystemService(MediaProjectionManager.class);
        try {
            Intent prompt = Build.VERSION.SDK_INT >= 34
                ? manager.createScreenCaptureIntent(MediaProjectionConfig.createConfigForDefaultDisplay())
                : manager.createScreenCaptureIntent();
            startActivityForResult(prompt,1);
            next.promptOpened = true;
        } catch (RuntimeException unavailable) {
            next.complete(null,"Could not open recording permission.");
            finish();
        }
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request,result,data);
        if (request != 1 || recording == null || !recording.waiting()) return;
        if (result != RESULT_OK || data == null) {
            recording.complete(null,"Recording declined.");
            finish();
        } else recording.approve(this,data);
    }

    void cancel() {
        finishActivity(1);
        finish();
    }

    @Override protected void onDestroy() {
        if (recording != null && recording.consent == this) {
            recording.consent = null;
            if (!isChangingConfigurations()) {
                recording.consentClosed();
                if (recording.waiting()) recording.complete(null,"Recording declined.");
            }
        }
        super.onDestroy();
    }
}
