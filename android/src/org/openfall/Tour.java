package org.openfall;

import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.*;
import android.os.SystemClock;
import android.view.View;
import android.view.animation.PathInterpolator;

// The first page: a small phone on which three requests are carried out, painted with the island and the
// pointer as they really look.
final class Tour extends View {
    private static final long SCENE = 4600;
    private static final String[] SAID = {"Set an alarm for 7:30","Find a cafe near me","Turn on dark mode"},
        DONE = {"Your alarm is set ⏰","Three are open now ☕","It’s dark now 🌙"};
    private final boolean night, moves = ValueAnimator.areAnimatorsEnabled() && !Endpoint.preview();
    private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG), line = new Paint(Paint.ANTI_ALIAS_FLAG), words = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final PathInterpolator out = new PathInterpolator(.23f,1,.32f,1), both = new PathInterpolator(.77f,0,.175f,1);
    private final Typeface medium = Typeface.create("sans-serif-medium",Typeface.NORMAL);
    private final Bitmap bird;
    private final int pointer;
    private long began;
    private float u;

    Tour(Context c, boolean night) {
        super(c);
        this.night = night;
        pointer = Look.load(c.getSharedPreferences("setup",0)).colorArgb();
        setContentDescription("A phone on which Openfall sets an alarm, finds a cafe and turns on dark mode.");
        android.graphics.drawable.Drawable d = c.getDrawable(R.drawable.mark);
        bird = Bitmap.createBitmap(64,64,Bitmap.Config.ARGB_8888);
        d.setBounds(0,0,64,64);
        d.draw(new Canvas(bird));
        line.setStyle(Paint.Style.STROKE);
    }

    private static float part(float t, float from, float to) { return Math.max(0,Math.min(1,(t-from)/(to-from))); }
    private static int mix(int a, int b, float t) {
        int all = 0;
        for (int s=0;s<32;s+=8) all |= Math.round((a>>>s&255)+((b>>>s&255)-(a>>>s&255))*t)<<s;
        return all;
    }
    private static int fade(int color, float a) { return color & 0xffffff | Math.round((color>>>24)*a)<<24; }
    private void box(Canvas c, float x, float y, float w, float h, float r, int color) {
        fill.setColor(color);
        c.drawRoundRect(x*u,y*u,(x+w)*u,(y+h)*u,r*u,r*u,fill);
    }
    private void say(Canvas c, String s, float x, float y, float size, int color, boolean strong) {
        words.setTextSize(size*u);
        words.setColor(color);
        words.setTypeface(strong ? medium : Typeface.DEFAULT);
        c.drawText(s,x*u,y*u,words);
    }
    private float wide(String s, float size) {
        words.setTextSize(size*u);
        words.setTypeface(medium);
        return words.measureText(s)/u;
    }

    @Override protected void onDraw(Canvas c) {
        // The phone is 200 wide in its own measure, and goes on below the edge.
        u = Math.min(getWidth()/232f,getHeight()/268f);
        long now = SystemClock.uptimeMillis();
        if (began == 0) began = now;
        long run = moves ? now-began : SCENE*3/4;
        int n = (int)(run/SCENE%3);
        float t = run%SCENE/(float)SCENE;
        float end = moves ? 1-part(t,.94f,1) : 1, start = moves ? out.getInterpolation(part(t,0,.07f)) : 1, there = Math.min(start,end);
        float acted = out.getInterpolation(part(t,.47f,.57f));
        // Night comes over the phone in the last scene, and goes with it.
        float dark = night ? 1 : n == 2 ? Math.min(acted,end) : 0;
        int back = mix(0xffffffff,0xff1b1b1b,dark), ink = mix(0xff141414,0xfff4f4f4,dark), dim = mix(0xff767676,0xff9a9a9a,dark), tile = mix(0xfff1f1ef,0xff2b2b2b,dark);
        int edge = night ? 0xff3c3c3c : 0xffd9d9d6;
        c.save();
        c.clipRect(0,0,getWidth(),getHeight());
        c.translate((getWidth()-200*u)/2,2*u);
        box(c,0,0,200,420,30,edge);
        box(c,1.5f,1.5f,197,417,28.5f,back);
        float[] goal;
        c.save();
        c.translate(0,12*u);
        if (n == 0) {
            say(c,"Alarms",18,84,17,fade(ink,there),true);
            String[] at = {"6:45","7:30","9:00"}, when = {"Weekdays","Tomorrow","Sunday"};
            for (int i=0;i<3;i++) {
                float y = 98+i*52;
                box(c,14,y,172,46,13,fade(tile,there));
                say(c,at[i],26,y+24,16,fade(ink,there),true);
                say(c,when[i],26,y+38,9.5f,fade(dim,there),false);
                float on = i == 1 ? acted : i == 0 ? 1 : 0;
                box(c,146,y+14,30,18,9,fade(mix(mix(0xffc9c9c6,0xff4a4a4a,dark),0xff2f9e5b,on),there));
                box(c,148+12*on,y+16,14,14,7,fade(0xffffffff,there));
            }
            goal = new float[]{161,173};
        } else if (n == 1) {
            box(c,14,66,172,84,13,fade(mix(0xffe3ecdf,0xff2a332b,dark),there));
            line.setColor(fade(mix(0xffffffff,0xff3d493e,dark),there));
            line.setStrokeWidth(6*u);
            c.drawLine(14*u,118*u,186*u,92*u,line);
            c.drawLine(74*u,66*u,96*u,150*u,line);
            float[][] pins = {{60,98},{118,88},{150,126}};
            for (int i=0;i<3;i++) {
                float drop = moves ? out.getInterpolation(part(t,.12f+i*.04f,.24f+i*.04f)) : 1;
                float r = (i == 1 ? 5+2.5f*acted : 5);
                box(c,pins[i][0]-r,pins[i][1]-r-8*(1-drop),2*r,2*r,r,fade(0xffe0523e,Math.min(drop,there)));
                box(c,pins[i][0]-2,pins[i][1]-2-8*(1-drop),4,4,2,fade(0xffffffff,Math.min(drop,there)));
            }
            String[] name = {"Blue Kettle","Corner Roast","Nine Cups"}, far = {"Open · 4 min walk","Open · 6 min walk","Open · 9 min walk"};
            for (int i=0;i<3;i++) {
                float y = 158+i*44;
                box(c,14,y,172,38,12,fade(mix(tile,mix(0xffdff0e4,0xff29402f,dark),i == 0 ? acted : 0),there));
                say(c,name[i],26,y+17,12.5f,fade(ink,there),true);
                say(c,far[i],26,y+30,9.5f,fade(dim,there),false);
            }
            goal = new float[]{150,178};
        } else {
            String[] name = {"Wi-Fi","Bluetooth","Dark mode","Flashlight"};
            for (int i=0;i<4;i++) {
                float x = 14+i%2*89, y = 72+i/2*56, on = i == 2 ? acted : i == 0 ? 1 : 0;
                box(c,x,y,83,48,15,fade(mix(tile,mix(0xff141414,0xfff4f4f4,dark),on),there));
                say(c,name[i],x+12,y+22,11.5f,fade(mix(ink,mix(0xffffffff,0xff141414,dark),on),there),true);
                say(c,on > .5f ? "On" : "Off",x+12,y+36,9.5f,fade(mix(dim,mix(0xffd0d0d0,0xff555555,dark),on),there),false);
            }
            box(c,14,188,172,20,10,fade(tile,there));
            box(c,14,188,112,20,10,fade(dim,there*.5f));
            goal = new float[]{76,158};
        }
        c.restore();
        goal[1] += 12;
        // The island: first asleep, then what was said.
        float open = moves ? both.getInterpolation(part(t,.03f,.15f))*(1-both.getInterpolation(part(t,.94f,1))) : 1;
        float full = Math.min(176,wide(SAID[n],11.5f)+48), w = 62+(full-62)*open, x = 100-w/2;
        box(c,x,11,w,28,14,0xff000000);
        fill.setColor(0xffffffff);
        c.drawBitmap(bird,null,new RectF((x+9)*u,18*u,(x+23)*u,32*u),fill);
        c.save();
        c.clipRect((x+26)*u,0,(x+w-16)*u,50*u);
        say(c,SAID[n],x+29,29,11.5f,fade(0xffffffff,part(open,.5f,1)),true);
        c.restore();
        line.setColor(0xffffffff);
        line.setStrokeCap(Paint.Cap.ROUND);
        line.setStrokeWidth(1.6f*u);
        boolean works = t > .17f && t < .6f;
        for (int i=0;i<3;i++) {
            float h = moves ? works ? 2.5f+1.8f*(float)Math.sin(run/150.0-i) : 1.6f : 2.5f;
            c.drawLine((x+w-15+i*3.4f)*u,(25-h)*u,(x+w-15+i*3.4f)*u,(25+h)*u,line);
        }
        float told = moves ? out.getInterpolation(part(t,.6f,.68f))*end : 1;
        if (told > 0) {
            float bw = wide(DONE[n],11.5f)+24;
            box(c,100-bw/2,43-5*(1-told),bw,27,13.5f,fade(0xff000000,told));
            say(c,DONE[n],100-bw/2+12,60.5f-5*(1-told),11.5f,fade(0xffffffff,told),true);
        }
        float go = moves ? both.getInterpolation(part(t,.2f,.44f)) : 1, seen = moves ? Math.min(part(t,.17f,.22f),1-part(t,.72f,.78f)) : 1;
        float px = 176+(goal[0]-176)*go, py = 236+(goal[1]-236)*go-22*(float)Math.sin(Math.PI*go);
        float ring = part(t,.455f,.56f);
        if (moves && ring > 0 && ring < 1) {
            line.setColor(fade(pointer,(1-ring)*.9f));
            line.setStrokeWidth(2*u);
            c.drawCircle(goal[0]*u,goal[1]*u,(5+17*ring)*u,line);
        }
        if (seen > 0) pointer(c,px,py,seen);
        c.restore();
        // The lower end goes out into the page.
        int page = night ? 0xff101010 : 0xfffafafa;
        fill.setShader(new LinearGradient(0,getHeight()-44*u,0,getHeight(),page & 0xffffff,page,Shader.TileMode.CLAMP));
        c.drawRect(0,getHeight()-44*u,getWidth(),getHeight(),fill);
        fill.setShader(null);
        if (moves && isShown()) postInvalidateOnAnimation();
    }

    // The same arrow as in Overlay.
    private void pointer(Canvas c, float x, float y, float a) {
        Path p = new Path();
        float[][] at = {{0,0},{0,17},{4.5f,13},{7.5f,20},{10,19},{7,12},{13,12}};
        for (int i=0;i<at.length;i++) {
            float tx = (x+at[i][0]*.95f)*u, ty = (y+at[i][1]*.95f)*u;
            if (i == 0) p.moveTo(tx,ty); else p.lineTo(tx,ty);
        }
        p.close();
        fill.setColor(fade(pointer,a));
        c.drawPath(p,fill);
        line.setColor(fade(0xffffffff,a));
        line.setStrokeWidth(1.4f*u);
        c.drawPath(p,line);
    }
}
