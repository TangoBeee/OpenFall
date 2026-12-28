package org.openfall;

import java.util.function.BooleanSupplier;

final class WindowRead {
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
