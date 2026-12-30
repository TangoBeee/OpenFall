package org.openfall;

import java.util.Locale;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

record RecordingRequest(Kind kind, int seconds, boolean mic, String task) {
    enum Kind { START, STOP, SHARE, SHOW }
    private static final String SCREEN = "(?:(?:my|the|this) screen|this|screen)";
    private static final String RECORD = "(?:record " + SCREEN + "|(?:start )?(?:a )?screen recording|start recording " + SCREEN + ")";
    private static final Pattern START = Pattern.compile(RECORD
        + "(?: for (\\p{Nd}+|[a-z]+(?:[ -][a-z]+)?) (seconds?|minutes?))?( with (?:my voice|(?:the |my )?microphone|audio))?",
        Pattern.CASE_INSENSITIVE);
    private static final Pattern WHILE = Pattern.compile("(?:record(?: " + SCREEN + ")?|start (?:a )?screen recording)"
        + " while (?:you )?(.+)", Pattern.CASE_INSENSITIVE);
    private static final Pattern PREFIX = Pattern.compile("^(?:(?:please|(?:could|can|would) you|just)[ ,]+)+", Pattern.CASE_INSENSITIVE);
    private static final Map<String, Integer> NUMBERS = Map.ofEntries(
        Map.entry("one",1), Map.entry("two",2), Map.entry("three",3), Map.entry("four",4), Map.entry("five",5),
        Map.entry("six",6), Map.entry("seven",7), Map.entry("eight",8), Map.entry("nine",9), Map.entry("ten",10),
        Map.entry("eleven",11), Map.entry("twelve",12), Map.entry("thirteen",13), Map.entry("fourteen",14),
        Map.entry("fifteen",15), Map.entry("sixteen",16), Map.entry("seventeen",17), Map.entry("eighteen",18),
        Map.entry("nineteen",19), Map.entry("twenty",20), Map.entry("thirty",30), Map.entry("forty",40),
        Map.entry("fifty",50), Map.entry("sixty",60), Map.entry("seventy",70), Map.entry("eighty",80),
        Map.entry("ninety",90), Map.entry("hundred",100), Map.entry("a",1));

    static RecordingRequest parse(String text, boolean savedCard) {
        String addressed = Turn.addressed(text);
        String words = PREFIX.matcher(addressed == null ? text.trim() : addressed).replaceFirst("")
            .replaceAll("[.!?]+$", "").replaceFirst("(?i)[ ,]+please$", "").trim()
            .replaceAll("\\s+", " ");
        String lower = words.toLowerCase(Locale.ROOT);
        if (lower.matches("(?:stop|end|finish) (?:the |my )?(?:screen )?recording"))
            return new RecordingRequest(Kind.STOP,0,false,"");
        String saved = savedCard ? "(?:it|(?:the|this) recording)" : "(?:the|this) recording";
        if (lower.matches("(?:send|share) " + saved))
            return new RecordingRequest(Kind.SHARE,0,false,"");
        if (lower.matches("(?:show|play|open) " + saved))
            return new RecordingRequest(Kind.SHOW,0,false,"");
        Matcher whileTask = WHILE.matcher(words);
        if (whileTask.matches()) return new RecordingRequest(Kind.START,0,false,whileTask.group(1).trim());
        Matcher start = START.matcher(lower);
        if (!start.matches()) return null;
        int seconds = 0;
        if (start.group(1) != null) {
            int number = number(start.group(1));
            if (number <= 0) return null;
            seconds = Math.min(RecordingState.MAX_SECONDS, number * (start.group(2).startsWith("minute") ? 60 : 1));
        }
        return new RecordingRequest(Kind.START,seconds,start.group(3) != null,"");
    }

    static boolean heardImmediate(String text, boolean recordingRunning) {
        if (!recordingRunning) return false;
        RecordingRequest command = parse(text, false);
        return command != null && command.kind == Kind.STOP;
    }

    private static int number(String words) {
        if (Character.isDigit(words.charAt(0))) {
            try { return Math.min(Integer.parseInt(words),RecordingState.MAX_SECONDS); }
            catch (NumberFormatException huge) { return RecordingState.MAX_SECONDS; }
        }
        Integer single = NUMBERS.get(words);
        if (single != null) return single;
        String[] parts = words.split("[ -]");
        int tens = NUMBERS.getOrDefault(parts[0],0), ones = parts.length == 2 ? NUMBERS.getOrDefault(parts[1],0) : 0;
        if (tens >= 20 && tens <= 90 && ones > 0 && ones < 10) return tens + ones;
        return parts.length == 2 && parts[0].equals("one") && parts[1].equals("hundred") ? 100 : 0;
    }
}
