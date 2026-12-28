package org.openfall;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.os.Bundle;
import android.provider.Settings;
import android.view.WindowManager;
import android.widget.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.Map;
import org.json.JSONObject;

public final class Main extends Activity {
    private Button run;
    private TextView reply;
    private volatile Process child;
    private volatile boolean stopped;
    private AlertDialog approval;
    private int pending;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        LinearLayout column = new LinearLayout(this);
        column.setOrientation(LinearLayout.VERTICAL);
        int p = (int)(20 * getResources().getDisplayMetrics().density);
        column.setPadding(p, p, p, p);
        TextView title = new TextView(this);
        title.setText("Openfall");
        title.setTextSize(26);
        column.addView(title);
        Button enable = new Button(this);
        enable.setText("Accessibility settings");
        enable.setOnClickListener(v -> startActivity(new Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)));
        column.addView(enable);
        EditText input = new EditText(this);
        input.setHint("Open an app or page");
        input.setSingleLine(true);
        input.setSaveEnabled(false);
        input.setImportantForAutofill(android.view.View.IMPORTANT_FOR_AUTOFILL_NO);
        column.addView(input);
        run = new Button(this);
        run.setText("Run");
        column.addView(run);
        Button cancel = new Button(this);
        cancel.setText("Stop");
        cancel.setOnClickListener(v -> stopRequest());
        column.addView(cancel);
        ScrollView scroll = new ScrollView(this);
        reply = new TextView(this);
        reply.setSaveEnabled(false);
        scroll.addView(reply);
        column.addView(scroll);
        setContentView(column);
        run.setOnClickListener(v -> {
            String text = input.getText().toString().trim();
            if (text.isEmpty() || text.chars().anyMatch(Character::isISOControl)
                    || text.getBytes(StandardCharsets.UTF_8).length >= 8192) {
                reply.setText("Enter one short request.");
                return;
            }
            stopped = false;
            run.setEnabled(false);
            reply.setText("");
            new Thread(() -> request(text)).start();
        });
    }

    private void stopRequest() {
        stopped = true;
        Process process = child;
        if (process != null) process.destroyForcibly();
        clearApproval();
    }

    @Override protected void onDestroy() { stopRequest(); super.onDestroy(); }

    private void clearApproval() {
        pending = 0;
        if (approval != null) approval.dismiss();
        approval = null;
    }

    private void answer(Process process, int n, boolean yes) {
        if (process != child || pending != n || stopped) return;
        clearApproval();
        try { send(process, (yes ? "\001yes " : "\001no ") + n); }
        catch (IOException lost) { stopRequest(); }
    }

    private void event(Process process, String line) {
        if (process != child || stopped) return;
        try {
            if (line.startsWith("\001confirm ")) {
                JSONObject q = new JSONObject(line.substring(9));
                int n = q.getInt("n");
                clearApproval();
                pending = n;
                approval = new AlertDialog.Builder(this).setTitle(q.getString("question"))
                    .setMessage(q.getString("about"))
                    .setNegativeButton("Deny", (d,i) -> answer(process,n,false))
                    .setPositiveButton("Allow once", (d,i) -> answer(process,n,true))
                    .setOnCancelListener(d -> answer(process,n,false)).create();
                approval.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
                approval.show();
            } else if (line.equals("\001settled " + pending)) clearApproval();
            else if (line.startsWith("\001status ")) reply.append(line.substring(8) + "\n");
            else if (!line.startsWith("\001")) reply.append(line + "\n");
        } catch (Exception invalid) { stopRequest(); }
    }

    private static void send(Process process, String line) throws IOException {
        OutputStream out = process.getOutputStream();
        out.write((line + "\n").getBytes(StandardCharsets.UTF_8));
        out.flush();
    }

    private void request(String text) {
        try (Bridge bridge = new Bridge()) {
            File home = getFilesDir();
            ProcessBuilder builder = new ProcessBuilder(getApplicationInfo().nativeLibraryDir + "/libopenfall.so",
                    "run", "--provider", "local").directory(home);
            Map<String,String> env = builder.environment();
            env.put("OPENFALL_SOCKET",bridge.name);
            env.put("OPENFALL_WORD",bridge.word);
            env.put("OPENFALL_ASKS","voice");
            env.put("OPENFALL_BAR_STATUS","1");
            env.put("OPENFALL_OVERLAY","0");
            env.put("HOME",home.getPath());
            env.put("OPENFALL_HOME",home.getPath());
            env.put("TMPDIR",getCacheDir().getPath());
            Process process = builder.start();
            child = process;
            if (stopped) return;
            new Thread(bridge::serve).start();
            send(process,text);
            Thread events = new Thread(() -> {
                try (BufferedReader err = new BufferedReader(new InputStreamReader(process.getErrorStream(), StandardCharsets.UTF_8))) {
                    String line;
                    while ((line = err.readLine()) != null) {
                        String message = line;
                        runOnUiThread(() -> event(process,message));
                    }
                } catch (IOException lost) { process.destroyForcibly(); }
            });
            events.start();
            try (BufferedReader out = new BufferedReader(new InputStreamReader(process.getInputStream(), StandardCharsets.UTF_8))) {
                String line;
                while ((line = out.readLine()) != null) {
                    String message = line;
                    runOnUiThread(() -> reply.append(message + "\n"));
                }
            }
            process.waitFor();
            events.join();
        } catch (Exception failed) {
            runOnUiThread(() -> reply.setText("Could not run the Android engine."));
        } finally {
            Process process = child;
            if (process != null && process.isAlive()) process.destroyForcibly();
            runOnUiThread(() -> {
                child = null;
                clearApproval();
                if (stopped) reply.setText("Stopped.");
                run.setEnabled(true);
            });
        }
    }
}
