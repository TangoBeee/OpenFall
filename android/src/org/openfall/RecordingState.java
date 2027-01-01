package org.openfall;

final class RecordingState {
    static final int MAX_SECONDS = 600;
    static final long MAX_BYTES = 1_000_000_000L;
    enum Phase { CONSENT, STARTING, RUNNING, STOPPING, DONE }
    volatile Phase phase = Phase.CONSENT;
    volatile long started;
    private long taskLimit = Long.MAX_VALUE;
    private final long duration;

    RecordingState(int seconds) {
        duration = 1000L * (seconds <= 0 ? MAX_SECONDS : Math.min(seconds,MAX_SECONDS));
    }

    boolean approve() {
        if (phase != Phase.CONSENT) return false;
        phase = Phase.STARTING;
        return true;
    }

    boolean run(long now) {
        if (phase != Phase.STARTING) return false;
        started = now;
        phase = Phase.RUNNING;
        return true;
    }

    void taskEnded(long now) { taskLimit = Math.min(taskLimit, now + 1000); }

    long remaining(long now) { return Math.min(started + duration,taskLimit) - now; }

    boolean timeLimitReached(long now) {
        return duration == 1000L * MAX_SECONDS && now >= started + duration && taskLimit >= started + duration;
    }

    boolean expired(long now, long bytes, boolean locked) {
        return locked || phase == Phase.RUNNING && (remaining(now) <= 0 || bytes >= MAX_BYTES);
    }

    boolean stop() {
        if (phase == Phase.DONE || phase == Phase.STOPPING) return false;
        phase = Phase.STOPPING;
        return true;
    }

    void finish() { phase = Phase.DONE; }

    static int[] size(int width, int height) {
        double scale = Math.min(1,1920.0 / Math.max(width,height));
        return new int[]{ Math.max(2,((int)(width * scale)) & ~1), Math.max(2,((int)(height * scale)) & ~1) };
    }
}
