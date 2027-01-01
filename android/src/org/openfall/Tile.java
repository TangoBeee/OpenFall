package org.openfall;

import android.app.PendingIntent;
import android.content.Intent;
import android.os.Build;
import android.service.quicksettings.TileService;

public final class Tile extends TileService {
    @Override public void onClick() {
        Intent intent = Main.listen(this);
        try {
            if (Build.VERSION.SDK_INT >= 34)
                startActivityAndCollapse(PendingIntent.getActivity(this, 1, intent, PendingIntent.FLAG_IMMUTABLE));
            else startActivityAndCollapse(intent);
        } catch (RuntimeException denied) { }
    }
}
