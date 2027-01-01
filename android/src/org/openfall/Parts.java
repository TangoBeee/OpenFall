package org.openfall;

import java.util.Locale;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

// A phone has one foreground app. Keep the same assignments and run them in order.
final class Parts {
    final String pool;
    final String[] tasks, labels, answers;
    final JSONArray[] scope;
    final int[] needs;
    int at = -1, failed;

    Parts(JSONObject plan) throws JSONException {
        pool = plan.getString("pool");
        JSONArray parts = plan.getJSONArray("parts");
        int n = parts.length();
        if (n < 2 || n > 4) throw new JSONException("Invalid task count");
        tasks = new String[n];
        labels = new String[n];
        answers = new String[n];
        needs = new int[n];
        scope = new JSONArray[n];
        for (int i = 0; i < n; i++) {
            JSONObject part = parts.getJSONObject(i);
            tasks[i] = part.getString("text");
            labels[i] = part.getString("label");
            scope[i] = part.getJSONArray("scope");
            needs[i] = part.getInt("needs");
            if (!Turn.valid(tasks[i]) || needs[i] < 0 || needs[i] >= (1 << i)) throw new JSONException("Invalid part");
        }
    }

    boolean next() {
        while (++at < tasks.length) {
            if (answers[at] != null) continue;
            if ((failed & needs[at]) == 0) return true;
            record(at,"skipped",false);
        }
        return false;
    }

    void record(int i, String result, boolean ok) {
        if (!ok) failed |= 1 << i;
        answers[i] = result.substring(0,Math.min(300,result.length()));
    }

    String input() {
        StringBuilder earlier = new StringBuilder();
        for (int i = 0; i < at; i++) if ((needs[at] & (1 << i)) != 0)
            earlier.append(labels[i]).append(" — ").append(answers[i]).append('\n');
        return "\001part " + new JSONArray().put(pool).put(earlier.toString()).put(scope[at]);
    }

    int named(String text) {
        String name = text.toLowerCase(Locale.ROOT).replaceFirst("^stop (the )?", "").replaceFirst(" one[.!?]?$","");
        int hit = -1;
        for (int i = at; i < labels.length; i++) {
            if (answers[i] != null || !labels[i].equalsIgnoreCase(name)) continue;
            if (hit >= 0) return -1;
            hit = i;
        }
        return hit;
    }

    String list(boolean done) {
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < labels.length; i++) {
            if (i > 0) out.append(done ? "\n" : "  ");
            if (!done) out.append(i == at ? "› " : answers[i] == null ? "○ " : (failed & (1 << i)) == 0 ? "✓ " : "× ");
            out.append(labels[i]);
            if (done) out.append(" — ").append(answers[i],0,Math.min(120,answers[i].length()));
        }
        return out.toString();
    }
}
