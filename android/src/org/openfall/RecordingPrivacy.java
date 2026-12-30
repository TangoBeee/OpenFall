package org.openfall;

import android.os.SystemClock;
import java.io.File;
import java.nio.file.Files;
import java.util.HashMap;
import java.util.Map;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;
import java.util.function.Supplier;

final class RecordingPrivacy {
    enum App { ALLOWED, BLOCKED, PENDING }
    static final String UNKNOWN = "";
    private static final java.util.concurrent.Executor checks = Executors.newSingleThreadExecutor(r ->
        new Thread(r,"Openfall recording keep-out"));
    private final Session session;
    private final File file;
    private long modified = -1, length = -1, generation;
    private boolean absent, checking, closed;
    private final Map<String,App> apps = new HashMap<>();
    private final Map<String,Long> retryAt = new HashMap<>();

    RecordingPrivacy(Session session) {
        this.session = session;
        file = new File(session.app.getFilesDir(),"keep-out");
    }

    synchronized boolean refresh() {
        long stamp = file.lastModified(), size = file.length();
        boolean missing = stamp == 0 && Files.notExists(file.toPath());
        if (stamp == modified && size == length && missing == absent) return false;
        modified = stamp;
        length = size;
        absent = missing;
        generation++;
        apps.clear();
        return true;
    }

    synchronized App app(String pkg, Supplier<String> label) {
        if (absent) return App.ALLOWED;
        if (length > 65536) return App.BLOCKED;
        App cached = apps.get(pkg);
        if (cached != null) return cached;
        if (!checking && !closed && SystemClock.uptimeMillis() >= retryAt.getOrDefault(pkg,0L)) {
            checking = true;
            long revision = generation;
            checks.execute(() -> {
                synchronized (this) { if (closed) return; }
                App result = check(pkg,label);
                synchronized (this) {
                    if (result == App.PENDING) retryAt.put(pkg,SystemClock.uptimeMillis()+2000);
                    else {
                        retryAt.remove(pkg);
                        if (revision == generation) apps.put(pkg,result);
                    }
                    checking = false;
                }
            });
        }
        return App.PENDING;
    }

    synchronized void close() { closed = true; }

    // Use the same app names and aliases as the engine.
    private App check(String pkg, Supplier<String> label) {
        Process child = null;
        try {
            String app = label.get();
            if (app == null || app.isEmpty()) return App.BLOCKED;
            File sink = new File("/dev/null");
            child = session.engine("phone-record-app",pkg,app).redirectOutput(sink).redirectError(sink).start();
            if (child.waitFor(1500,TimeUnit.MILLISECONDS)) {
                if (child.exitValue() == 0) return App.ALLOWED;
                if (child.exitValue() == 2) return App.BLOCKED;
            }
        } catch (Exception unavailable) { }
        finally {
            if (child != null && child.isAlive()) {
                child.destroyForcibly();
                try { child.waitFor(); } catch (InterruptedException interrupted) { Thread.currentThread().interrupt(); }
            }
        }
        return App.PENDING;
    }
}
