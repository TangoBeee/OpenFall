package org.openfall;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.os.Build;
import org.json.JSONArray;
import org.json.JSONObject;

// Compiled only into the emulator package. No caller-supplied targets or text.
public final class Check extends BroadcastReceiver {
    private static final String FIXTURE = "org.openfall.fixture";
    private JSONObject tree;
    private int window;

    @Override public void onReceive(Context context, Intent intent) {
        PendingResult result = goAsync();
        new Thread(() -> {
            try {
                run(intent.getStringExtra("screen"));
                result.setResultCode(71);
            } catch (Exception failed) { result.setResultCode(72); }
            finally { result.finish(); }
        }).start();
    }

    private static void need(boolean yes) { if (!yes) throw new IllegalStateException(); }
    private static JSONObject call(JSONObject q) throws Exception { return Hands.handle(q,() -> false); }
    private JSONObject request(String op) throws Exception {
        JSONObject q = new JSONObject().put("op",op).put("package",FIXTURE).put("window",window);
        return tree == null ? q : q.put("ticket",tree.getLong("ticket"));
    }
    private void read() throws Exception { tree = call(request("tree")).getJSONObject("data"); }
    private JSONObject find(String name) throws Exception {
        JSONArray nodes = tree.getJSONArray("nodes");
        for (int i = 0; i < nodes.length(); ++i) {
            JSONObject n = nodes.getJSONObject(i);
            if (name.equals(n.getString("name")) || name.equals("scroll") && n.getBoolean("scroll")) return n;
        }
        throw new IllegalStateException();
    }
    private JSONObject action(String op,String name) throws Exception {
        return request(op).put("id",find(name).getString("id"));
    }
    private void run(String screen) throws Exception {
        JSONObject front = call(new JSONObject().put("op","front")).getJSONObject("data");
        need(FIXTURE.equals(front.getString("package")));
        window = front.getInt("window");
        if ("secure".equals(screen)) {
            need("secure".equals(call(request("tree")).optString("error")));
            return;
        }
        read();
        switch (screen) {
            case "password":
                find("Public");
                need(!tree.toString().contains("Hidden") && !tree.toString().contains("Dummy"));
                need(!call(request("picture")).optBoolean("ok"));
                break;
            case "form":
                call(request("values")).getJSONObject("data");
                need(call(action("fill","Topic").put("text","Sky")).getBoolean("ok"));
                read();
                need("Sky".equals(call(request("values")).getJSONObject("data").getString(find("Topic").getString("id"))));
                JSONObject old = action("click","Send");
                need(call(action("click","Star")).getBoolean("ok"));
                read();
                need("on".equals(find("Star").getString("value")));
                need(!call(old).optBoolean("ok"));
                find("Send");
                break;
            case "list":
                if (Build.VERSION.SDK_INT >= 34)
                    need(call(request("picture")).getJSONObject("data").getString("jpeg").length() > 0);
                JSONArray r = find("Hold").getJSONArray("bounds");
                need(call(action("long","Hold").put("x",r.getInt(0)+1).put("y",r.getInt(1)+1)).getBoolean("ok"));
                read();
                find("Held");
                need(call(action("scroll","scroll").put("down",true)).getBoolean("data"));
                break;
            default: throw new IllegalStateException();
        }
    }
}
