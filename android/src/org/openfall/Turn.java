package org.openfall;

import java.nio.charset.StandardCharsets;

final class Turn {
    private int generation;
    int pending;

    int listen() { return ++generation; }
    void typing() { ++generation; }
    boolean accept(int id) { return id == generation; }

    static boolean external(String self, String owner) { return owner != null && !self.equals(owner); }
    static boolean stop(String s) { return s.trim().matches("(?i)stop[.!?]?"); }

    static boolean send(String s, boolean down) { return down && valid(s); }

    static boolean picture(String s) {
        return s.trim().matches("(?i)(show me( the window)?|show (the )?window|let me see)[.!?]?");
    }

    static String computer(String s) {
        String text = s.trim();
        String device = "(?i)on my (?:mac|computer|pc|desktop|laptop)";
        String request = text.replaceFirst("^" + device + "[, ]+","")
            .replaceFirst("[, ]+" + device + "[.!?]?$","").trim();
        return request.equals(text) || !valid(request) ? null : request;
    }

    static boolean valid(String s) {
        return !s.trim().isEmpty() && s.chars().noneMatch(Character::isISOControl)
            && s.getBytes(StandardCharsets.UTF_8).length < 8180;
    }

    static String more(String s, boolean ambient) {
        return valid(s) ? (ambient ? "\001perhaps " : "\001more ") + s.trim() : null;
    }

    void ask(int number) { typing(); pending = number; }

    String answer(int number, String words, boolean locked) {
        if (locked || number <= 0 || pending != number) return null;
        String s = words.trim();
        if (!s.matches("(?i)(yes|no)[.!?]?")) return null;
        ask(0);
        return (s.matches("(?i)yes[.!?]?") ? "\001yes " : "\001no ") + number;
    }
}
