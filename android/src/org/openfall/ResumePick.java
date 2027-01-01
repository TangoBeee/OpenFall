package org.openfall;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;

public final class ResumePick extends Activity {
    private boolean settled;
    private long id;

    @Override public void onCreate(Bundle saved) {
        super.onCreate(saved);
        id = getIntent().getLongExtra("pick",-1);
        getWindow().setLayout(1, 1);
        if (saved != null) return;
        try {
            startActivityForResult(ResumeFile.pickIntent(), 1);
        } catch (RuntimeException unavailable) {
            settled = true;
            ResumeFile.finishPick(id,null);
            finish();
        }
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != 1) return;
        settled = true;
        ResumeFile.finishPick(id,result == RESULT_OK && data != null ? data.getData() : null);
        finish();
    }

    @Override protected void onDestroy() {
        if (!settled && !isChangingConfigurations()) ResumeFile.finishPick(id,null);
        super.onDestroy();
    }
}
