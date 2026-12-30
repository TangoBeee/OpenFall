package org.openfall;

import android.graphics.*;
import android.text.*;
import org.json.*;

/** Paints the pictures that come with an answer. The engine lays them out (agent/picture.rs). */
final class Drawing {
    final Bitmap[] pages;
    final String[] alt;
    final long[] time;

    private Drawing(int n) { pages = new Bitmap[n]; alt = new String[n]; time = new long[n]; }

    /** Null where there is nothing to show. */
    static Drawing of(String json, float scale) {
        try {
            JSONObject scene = new JSONObject(json);
            JSONArray all = scene.getJSONArray("pages");
            int wide = scene.getInt("w");
            if (all.length() == 0 || all.length() > 6 || wide <= 0 || wide > 600) return null;
            Drawing d = new Drawing(all.length());
            for (int i = 0; i < all.length(); i++) {
                JSONObject page = all.getJSONObject(i);
                double high = page.getDouble("h");
                if (!(high > 0 && high <= 600)) return null;
                d.pages[i] = Bitmap.createBitmap(Math.round(wide*scale),(int)Math.ceil(high*scale),Bitmap.Config.ARGB_8888);
                Canvas c = new Canvas(d.pages[i]);
                c.scale(scale,scale);
                JSONArray items = page.getJSONArray("items");
                int words = 0;
                for (int k = 0; k < items.length(); k++) {
                    JSONArray item = items.getJSONArray(k);
                    paint(c,item);
                    if ("t".equals(item.optString(0))) words += item.optString(9).split(" ").length;
                }
                d.alt[i] = page.optString("alt");
                d.time[i] = Math.min(16000,3000+300L*words);
            }
            return d;
        } catch (JSONException | RuntimeException broken) { return null; }
    }

    private static Integer color(JSONArray i, int at) {
        String hex = i.optString(at);
        if (hex.length() != 9 || hex.charAt(0) != '#') return null;
        long v = Long.parseLong(hex.substring(1),16);
        return (int)(v >> 8 | (v & 255) << 24);
    }
    private static float n(JSONArray i, int at) { return (float)i.optDouble(at,0); }

    private static void paint(Canvas c, JSONArray i) {
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        String kind = i.optString(0);
        if (kind.equals("r") || kind.equals("c")) {
            boolean round = kind.equals("c");
            RectF r = round ? new RectF(n(i,1)-n(i,3),n(i,2)-n(i,3),n(i,1)+n(i,3),n(i,2)+n(i,3)) : new RectF(n(i,1),n(i,2),n(i,1)+n(i,3),n(i,2)+n(i,4));
            int at = round ? 4 : 6;
            for (int k = 0; k < 2; k++) {
                Integer color = color(i,at+k);
                if (color == null) continue;
                p.setStyle(k == 0 ? Paint.Style.FILL : Paint.Style.STROKE);
                p.setStrokeWidth(1.5f);
                p.setColor(color);
                if (round) c.drawOval(r,p); else c.drawRoundRect(r,n(i,5),n(i,5),p);
            }
        } else if (kind.equals("l") || kind.equals("a")) {
            Integer color = color(i,6);
            float ax = n(i,1), ay = n(i,2), bx = n(i,3), by = n(i,4), w = n(i,5), far = (float)Math.hypot(bx-ax,by-ay);
            if (color == null || far < 0.5f) return;
            float ux = (bx-ax)/far, uy = (by-ay)/far, tip = kind.equals("a") ? Math.min(far,w*2+4) : 0;
            p.setColor(color);
            p.setStrokeWidth(w);
            p.setStrokeCap(Paint.Cap.ROUND);
            c.drawLine(ax,ay,bx-ux*tip*0.8f,by-uy*tip*0.8f,p);
            if (tip == 0) return;
            float side = tip*0.55f, x = bx-ux*tip, y = by-uy*tip;
            Path head = new Path();
            head.moveTo(bx,by);
            head.lineTo(x-uy*side,y+ux*side);
            head.lineTo(x+uy*side,y-ux*side);
            head.close();
            p.setStyle(Paint.Style.FILL);
            c.drawPath(head,p);
        } else if (kind.equals("t")) {
            Integer color = color(i,8);
            String text = i.optString(9);
            float x = n(i,1), y = n(i,2), w = n(i,3), h = n(i,4), size = n(i,5);
            int side = i.optInt(6);
            if (color == null || text.isEmpty() || w < 1) return;
            TextPaint t = new TextPaint(Paint.ANTI_ALIAS_FLAG);
            t.setColor(color);
            if (i.optBoolean(7)) t.setTypeface(Typeface.create(Typeface.DEFAULT,Typeface.BOLD));
            Layout.Alignment align = side == 1 ? Layout.Alignment.ALIGN_CENTER : side == 2 ? Layout.Alignment.ALIGN_OPPOSITE : Layout.Alignment.ALIGN_NORMAL;
            // The place was only estimated: a little smaller rather than cut.
            StaticLayout words;
            while (true) {
                t.setTextSize(size);
                float widest = 0;
                for (String word : text.split(" ")) widest = Math.max(widest,t.measureText(word));
                words = StaticLayout.Builder.obtain(text,0,text.length(),t,(int)Math.ceil(w)).setAlignment(align).setIncludePad(false)
                    .setTextDirection(TextDirectionHeuristics.LTR).setMaxLines(size <= 9 ? Math.max(1,(int)((h+3)/(size*1.17f))) : Integer.MAX_VALUE).setEllipsize(TextUtils.TruncateAt.END).build();
                if (words.getHeight() <= h+3 && widest <= w || size <= 9) break;
                size -= 0.5f;
            }
            c.save();
            c.translate(x,side == 3 ? y : y+(h-words.getHeight())/2);
            words.draw(c);
            c.restore();
        }
    }
}
