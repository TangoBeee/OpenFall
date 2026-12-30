package org.openfall;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;

public final class ResumePick extends Activity {
    private boolean settled;

    @Override public void onCreate(Bundle saved) {
        super.onCreate(saved);
        getWindow().setLayout(1, 1);
        if (saved != null) return;
        try {
            startActivityForResult(ResumeFile.pickIntent(), 1);
        } catch (RuntimeException unavailable) {
            settled = true;
            ResumeFile.finishPick(false);
            finish();
        }
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != 1) return;
        settled = true;
        boolean ok = result == RESULT_OK && data != null && data.getData() != null
            && ResumeFile.save(this, data.getData());
        ResumeFile.finishPick(ok);
        finish();
    }

    @Override protected void onDestroy() {
        if (!settled && !isChangingConfigurations()) ResumeFile.finishPick(false);
        super.onDestroy();
    }
}
