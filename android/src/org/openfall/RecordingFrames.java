package org.openfall;

import android.graphics.SurfaceTexture;
import android.opengl.*;
import android.view.Surface;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.FloatBuffer;
import java.util.ArrayDeque;
import static android.opengl.EGL14.*;
import static android.opengl.GLES20.*;

final class RecordingFrames implements AutoCloseable {
    static final int FPS = 24;
    private static final int SLOTS = 8;
    private static final long DELAY_MS = 240;
    private static final int EXTERNAL = GLES11Ext.GL_TEXTURE_EXTERNAL_OES;
    private static final String VERTEX = "attribute vec2 a; uniform mat4 matrix; varying vec2 uv;"
        + "void main(){ gl_Position=vec4(a,0.,1.); uv=(matrix*vec4(a*.5+.5,0.,1.)).xy; }";
    private static final String PIXEL = "precision mediump float; varying vec2 uv; uniform %s image;"
        + "void main(){ gl_FragColor=texture2D(image,uv); }";
    private final FloatBuffer square = ByteBuffer.allocateDirect(32).order(ByteOrder.nativeOrder()).asFloatBuffer();
    private final float[] inputMatrix = new float[16], identity = new float[16];
    private final int[] textures = new int[SLOTS], framebuffer = new int[1], external = new int[1];
    private final long[] queuedAt = new long[SLOTS];
    private final ArrayDeque<Integer> waiting = new ArrayDeque<>();
    private final int width, height;
    private int held = -1, cursor, inputProgram, outputProgram;
    private EGLDisplay display = EGL_NO_DISPLAY;
    private EGLContext context = EGL_NO_CONTEXT;
    private EGLSurface output = EGL_NO_SURFACE;
    SurfaceTexture input;
    Surface surface;
    boolean dirty;

    RecordingFrames(int width, int height) {
        this.width = width;
        this.height = height;
        square.put(new float[]{-1,-1,1,-1,-1,1,1,1}).position(0);
        Matrix.setIdentityM(identity,0);
    }

    void create(Surface encoder) {
        display = eglGetDisplay(EGL_DEFAULT_DISPLAY);
        require(eglInitialize(display,new int[1],0,new int[1],0));
        EGLConfig[] configs = new EGLConfig[1];
        int[] count = new int[1];
        require(eglChooseConfig(display,new int[]{ EGL_RED_SIZE,8,EGL_GREEN_SIZE,8,EGL_BLUE_SIZE,8,
            EGL_RENDERABLE_TYPE,EGL_OPENGL_ES2_BIT,EGL_SURFACE_TYPE,EGL_WINDOW_BIT,0x3142,1,EGL_NONE },
            0,configs,0,1,count,0) && count[0] == 1);
        context = eglCreateContext(display,configs[0],EGL_NO_CONTEXT,new int[]{EGL_CONTEXT_CLIENT_VERSION,2,EGL_NONE},0);
        output = eglCreateWindowSurface(display,configs[0],encoder,new int[]{EGL_NONE},0);
        require(eglMakeCurrent(display,output,output,context));
        inputProgram = program("#extension GL_OES_EGL_image_external : require\n" + String.format(PIXEL,"samplerExternalOES"));
        outputProgram = program(String.format(PIXEL,"sampler2D"));
        glClearColor(0,0,0,1);
        glGenFramebuffers(1,framebuffer,0);
        glGenTextures(1,external,0);
        bind(EXTERNAL,external[0]);
        glGenTextures(SLOTS,textures,0);
        for (int id : textures) {
            bind(GL_TEXTURE_2D,id);
            glTexImage2D(GL_TEXTURE_2D,0,GL_RGBA,width,height,0,GL_RGBA,GL_UNSIGNED_BYTE,null);
        }
        require(glGetError() == GL_NO_ERROR);
        input = new SurfaceTexture(external[0]);
        surface = new Surface(input);
    }

    void discard() { waiting.clear(); }

    void draw(long now, int sourceWidth, int sourceHeight, boolean allowed) {
        if (!allowed) discard();
        if (dirty) {
            dirty = false;
            input.updateTexImage();
            if (allowed) {
                int slot = freeSlot();
                if (slot >= 0) {
                    input.getTransformMatrix(inputMatrix);
                    glBindFramebuffer(GL_FRAMEBUFFER,framebuffer[0]);
                    glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,textures[slot],0);
                    require(glCheckFramebufferStatus(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE);
                    glClear(GL_COLOR_BUFFER_BIT);
                    double scale = Math.min((double)width/sourceWidth,(double)height/sourceHeight);
                    int w = (int)(sourceWidth*scale), h = (int)(sourceHeight*scale);
                    glViewport((width-w)/2,(height-h)/2,w,h);
                    paint(inputProgram,EXTERNAL,external[0],inputMatrix);
                    queuedAt[slot] = now;
                    waiting.add(slot);
                }
            }
        }
        while (allowed && !waiting.isEmpty() && now-queuedAt[waiting.peek()] >= DELAY_MS) held = waiting.remove();
        glBindFramebuffer(GL_FRAMEBUFFER,0);
        glViewport(0,0,width,height);
        if (held < 0) glClear(GL_COLOR_BUFFER_BIT);
        else paint(outputProgram,GL_TEXTURE_2D,textures[held],identity);
        require(EGLExt.eglPresentationTimeANDROID(display,output,System.nanoTime()));
        require(eglSwapBuffers(display,output));
    }

    private int freeSlot() {
        for (int i=0; i<SLOTS; i++) {
            cursor = (cursor+1)%SLOTS;
            if (cursor != held && !waiting.contains(cursor)) return cursor;
        }
        return -1;
    }

    private static void bind(int target, int id) {
        glBindTexture(target,id);
        glTexParameteri(target,GL_TEXTURE_MIN_FILTER,GL_LINEAR);
        glTexParameteri(target,GL_TEXTURE_MAG_FILTER,GL_LINEAR);
        glTexParameteri(target,GL_TEXTURE_WRAP_S,GL_CLAMP_TO_EDGE);
        glTexParameteri(target,GL_TEXTURE_WRAP_T,GL_CLAMP_TO_EDGE);
    }

    private void paint(int program, int target, int texture, float[] matrix) {
        glUseProgram(program);
        glBindTexture(target,texture);
        int a = glGetAttribLocation(program,"a");
        glVertexAttribPointer(a,2,GL_FLOAT,false,0,square);
        glEnableVertexAttribArray(a);
        glUniformMatrix4fv(glGetUniformLocation(program,"matrix"),1,false,matrix,0);
        glDrawArrays(GL_TRIANGLE_STRIP,0,4);
        glDisableVertexAttribArray(a);
    }

    private static int program(String pixel) {
        int program = glCreateProgram();
        int vs = shader(GL_VERTEX_SHADER,VERTEX), fs = shader(GL_FRAGMENT_SHADER,pixel);
        glAttachShader(program,vs);
        glAttachShader(program,fs);
        glLinkProgram(program);
        int[] status = new int[1];
        glGetProgramiv(program,GL_LINK_STATUS,status,0);
        glDeleteShader(vs);
        glDeleteShader(fs);
        require(status[0] == GL_TRUE);
        return program;
    }

    private static int shader(int type, String source) {
        int shader = glCreateShader(type);
        glShaderSource(shader,source);
        glCompileShader(shader);
        int[] status = new int[1];
        glGetShaderiv(shader,GL_COMPILE_STATUS,status,0);
        require(status[0] == GL_TRUE);
        return shader;
    }

    private static void require(boolean ok) { if (!ok) throw new IllegalStateException("Recording surface unavailable"); }

    @Override public void close() {
        if (surface != null) surface.release();
        if (input != null) input.release();
        if (display == EGL_NO_DISPLAY) return;
        eglMakeCurrent(display,EGL_NO_SURFACE,EGL_NO_SURFACE,EGL_NO_CONTEXT);
        if (output != EGL_NO_SURFACE) eglDestroySurface(display,output);
        if (context != EGL_NO_CONTEXT) eglDestroyContext(display,context);
        eglReleaseThread();
        eglTerminate(display);
    }
}
