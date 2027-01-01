package org.openfall;

import java.nio.charset.StandardCharsets;

final class Turn {
    private int generation;
    int pending;

    int listen() { return ++generation; }
    void typing() { ++generation; }
    boolean accept(int id) { return id == generation; }

    static boolean external(String self, String owner) { return owner != null && !self.equals(owner); }
    private static java.util.Set<String> set(String words) { return java.util.Set.of(words.split("\\|")); }
    // The plain words of the desktop app for these, only as a whole sentence.
    private static final java.util.Set<String> STOPS = set("stop|stop it|stop now|stop that|stop stop|no stop|wait stop|cancel|cancel it|cancel that|never mind|nevermind|abort"
        + "|ruko|roko|ruk jao|band karo|bas karo|रुको|रोको|रुक जाओ|बंद करो|बस करो|para|parar|basta|arrête|arrêtez|stopp|halt|aufhören|стоп|توقف|停止|停|止めて|멈춰");
    private static final java.util.Set<String> YESES = set("yes|yeah|yep|yup|yes please|go ahead|yes go ahead|go for it|do it|yes do it|of course|please do|confirm|i confirm|approve|proceed|absolutely|definitely"
        + "|haan|haan ji|ji haan|theek hai|thik hai|kar do|bilkul|हाँ|हां|हाँ जी|हां जी|जी हाँ|जी हां|ठीक है|कर दो|sí|claro|oui|ja|sim|да|نعم|はい|是|是的|好的|네|예");
    private static final java.util.Set<String> NOS = set("no|nope|nah|no thanks|no thank you|don't|do not|don't do it|don't do that|not now|not yet|never|leave it|skip|skip it|forget it|no way"
        + "|nahi|nahin|mat karo|rehne do|नहीं|नही|मत करो|रहने दो|non|nein|não|нет|لا|いいえ|不|不要|아니요");
    private static final java.util.Set<String> POLITE = set("um|uh|er|hm|hmm|mm|mhm|ah|oh|okay|ok|yeah|yes|yep|no|nope|well|so|right|hello|hi|hey|thanks|thank|you|i|see|very|much|nice|good|great|cool|wow|haha|it's|that's|is|it|that|fine|sure");
    private static final java.util.Set<String> AUTO_POLITE = set("please|now|the|a|hey|hi|ok|okay|can|could|would|will|you|just|to|into|in|your|my|openfall|openfall's|again|thanks|mode|auto|automode|automatic|i|i'd|want|need|like|have|let's|lets|it|be|put");
    private static final java.util.Set<String> AUTO_ON = set("on|turn|switch|enable|start|activate|use|go|set|begin|chalu|shuru|karo|kar|do|kardo|karna");
    private static final java.util.Set<String> AUTO_OFF = set("off|disable|stop|exit|end|leave|deactivate|quit|no|not|don't|cancel|without|band|bandh|hatao");

    static Boolean autoWish(String s) {
        if (s == null) return null;
        String clean = s.replace('’', '\'').replace('-', ' ').toLowerCase(java.util.Locale.ROOT)
            .replaceAll("[^a-z0-9' ]", " ").trim();
        if (clean.isEmpty()) return null;
        String[] words = clean.split("\\s+");
        if (words.length > 12) return null;
        boolean mentions = false;
        for (int i = 0; i < words.length; i++) {
            if ("automode".equals(words[i]) || i + 1 < words.length
                && ("auto".equals(words[i]) || "automatic".equals(words[i])) && "mode".equals(words[i + 1])) {
                mentions = true;
                break;
            }
        }
        if (!mentions) return null;
        boolean off = false;
        for (String w : words) {
            if (AUTO_POLITE.contains(w)) continue;
            if (AUTO_OFF.contains(w)) off = true;
            else if (!AUTO_ON.contains(w)) return null;
        }
        return !off;
    }

    // The reply without its last part, " · 3 steps verified · 2.5s": that is for the log.
    static String words(String reply) {
        return reply.replaceFirst("( ?· \\d+( steps?)? verified(, \\d+ not)?)?( ?· \\d+(\\.\\d+)?s)?$","");
    }

    static boolean stop(String s) { String rest = addressed(s);
        return STOPS.contains(shortcut(rest == null ? s : rest).replaceFirst("^please ","").replaceFirst(" please$","").replaceAll("[.,!]","")); }

    static Boolean reply(String s) {
        String rest = addressed(s), said = shortcut(rest == null ? s : rest).replace('’','\'').replaceAll("[.,!]","").replaceAll("^(yes|no)(?: \\1)+$","$1");
        return YESES.contains(said) ? Boolean.TRUE : NOS.contains(said) ? Boolean.FALSE : null;
    }

    // Nothing but these asks for nothing.
    static boolean polite(String s) {
        for (String word : shortcut(s).replaceAll("[.,!?]","").split(" ")) if (!POLITE.contains(word)) return false;
        return true;
    }

    // "Open maps": there is nothing to guess.
    static boolean certain(String s) {
        return s.trim().matches("(?i)(?:(?:can|could) you |please |just )*(?:open|launch|start|close|go to|switch to) \\S+(?: \\S+){0,2}");
    }

    static final int PAUSE = 45;
    private static final java.util.regex.Pattern OPEN_END = java.util.regex.Pattern.compile(
        "(?iu).*(?:^|[\\s,])(?:and|or|but|then|because|if|when|which|to|for|from|with|of|in|on|at|by|about|into|the|a|an|my|your|his|her|their|our|um|uh|aur|ya|ki|ke|ko|ka|और|या|कि|को|का|के|की|y|o|de|et|ou|und|oder)[,…]?\\s*$");
    // How long a silence ends what is being said, in pieces of 20 ms: soon after something whole, later where more has to come.
    static int pause(String said, boolean asked) {
        String s = said.trim();
        if (s.isEmpty()) return PAUSE;
        if (stop(s) || asked && reply(s) != null) return 15;
        String rest = addressed(s);
        // "Turn the light on" and "zoom in" are whole.
        boolean whole = s.matches("(?iu).*\\b(?:turn|switch|put|log|sign|zoom|play|keep|go|carry|move)\\b.*\\b(?:on|in)[.!]?");
        if (!whole && OPEN_END.matcher(s).matches()) return 80;
        return certain(bare(rest == null ? s : rest)) || autoWish(s) != null ? 25 : PAUSE;
    }

    static String bare(String s) {
        String rest = s.trim().replaceFirst("(?i)^(?:(?:hey|hi|ok|okay|so|well|um|uh|now|and|then|please|also)\\b[\\s,]*)+(?=\\S)","");
        return rest.isEmpty() ? s.trim() : rest;
    }

    // How much a sentence has to sound like a request, as on the desktop. since: seconds after the last exchange.
    static double limit(String text, boolean running, double since) {
        return running ? correction(text) ? 0.3 : 0.5 : since < 45 ? Math.min(0.75,0.5+Math.max(0,since-15)/120) : 0.75;
    }

    static String addressed(String text) {
        String rest = text.trim().replaceFirst("(?i)^(?:(?:hey|ok|okay)[, ]+)?openfall(?:[, ]+|[.!?]*$)","");
        return rest.equals(text.trim()) ? null : rest.trim();
    }

    static boolean correction(String text) {
        return text.matches("(?is)^(?:actually|no|not|don.t|wait|hold on|why|wrong|instead|rather|make it|use the other)\\b.*");
    }

    static String shortcut(String text) {
        String punctuation = "[\\p{Punct}\\p{javaWhitespace}“”‘’«»„‟。！？،؛؟।]";
        return text.replaceAll("^"+punctuation+"+|"+punctuation+"+$","")
            .replaceAll("\\p{javaWhitespace}+"," ").toLowerCase(java.util.Locale.ROOT);
    }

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
        Boolean yes = reply(words);
        if (yes == null) return null;
        ask(0);
        return (yes ? "\001yes " : "\001no ") + number;
    }
}
