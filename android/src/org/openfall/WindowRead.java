package org.openfall;

import java.util.function.BooleanSupplier;

final class WindowRead {
    // Work queued under one window layout cannot be used under another.
    static boolean current(long queued, long checked, long now) {
        return queued == checked && checked == now;
    }

    static boolean needsStableTree(boolean afterScroll, boolean firstRead, long sinceWindowChange) {
        return afterScroll || firstRead || sinceWindowChange < 150;
    }

    static boolean stableScan(long before, long after, boolean settling, long previous, boolean matches) {
        return before == after && (!settling || (previous == before && matches));
    }

    static boolean readyForPicture(boolean model, Runnable check) {
        try {
            check.run();
            return true;
        } catch (IllegalStateException moved) {
            // Only a tree probe can start over with new bounds.
            if (model) throw moved;
            return false;
        }
    }

    static final class Changed extends Exception {
        private static final long serialVersionUID = 1L;
    }

    static void check(Object screen, Object front) throws Changed {
        if (screen != front) throw new Changed();
    }

    interface Attempt<T> { T read() throws Exception; }

    static <T> T run(String op, BooleanSupplier stopped, Attempt<T> attempt) throws Exception {
        try { return attempt.read(); }
        catch (Changed changed) {
            if (!"tree".equals(op) || stopped.getAsBoolean()) throw changed;
            return attempt.read();
        }
    }
}
