package id.tinydroid.putaran;

import android.app.Activity;
import android.opengl.*;
import android.os.*;
import android.util.Log;
import java.nio.*;
import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.opengles.GL10;
import static android.opengl.GLES20.*;

/** What a simple game asks of a graphics card: a background that is different everywhere, and boxes with a texture that turn in front of each other. How often in a second is in the log. */
public class Putaran extends Activity implements GLSurfaceView.Renderer {
    static final String V = "uniform mat4 m; attribute vec4 p; attribute vec2 t; varying vec2 u; void main() { gl_Position = m * p; u = t; }";
    static final String BOX = "precision mediump float; varying vec2 u; uniform sampler2D texture; uniform vec4 c; void main() { gl_FragColor = texture2D(texture, u) * c; }";
    static final String BACK = "precision highp float; varying vec2 u; uniform vec4 c; void main() { vec2 p = u * 3.; float s = 0.; for (int i = 0; i < 8; i++) { p = abs(p) / dot(p, p) - .75 - .05 * c.x; s += exp(-3. * length(p)); } gl_FragColor = vec4(s * .1, s * .06, .1 + s * .12, 1.); }";
    int box, back, n = 300;
    FloatBuffer cube, quad;
    final float[] eye = new float[16], one = new float[16], all = new float[16];
    long from, start;
    int count, times;

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        try { n = Integer.parseInt(getIntent().getStringExtra("n")); } catch (Exception e) { }
        GLSurfaceView v = new GLSurfaceView(this);
        v.setEGLContextClientVersion(2);
        v.setRenderer(this);
        setContentView(v);
    }
    static FloatBuffer floats(float... f) { FloatBuffer b = ByteBuffer.allocateDirect(f.length * 4).order(ByteOrder.nativeOrder()).asFloatBuffer(); b.put(f).position(0); return b; }
    static int program(String f) {
        int p = glCreateProgram();
        for (int k = 0; k < 2; k++) {
            int s = glCreateShader(k == 0 ? GL_VERTEX_SHADER : GL_FRAGMENT_SHADER);
            glShaderSource(s, k == 0 ? V : f); glCompileShader(s); glAttachShader(p, s);
            int[] ok = new int[1]; glGetShaderiv(s, GL_COMPILE_STATUS, ok, 0);
            if (ok[0] == 0) Log.e("putaran", "shader: " + glGetShaderInfoLog(s));
        }
        glBindAttribLocation(p, 0, "p"); glBindAttribLocation(p, 1, "t"); glLinkProgram(p);
        return p;
    }
    @Override public void onSurfaceCreated(GL10 g, EGLConfig c) {
        Log.i("putaran", "drawn by " + glGetString(GL_RENDERER) + ", " + glGetString(GL_VERSION));
        box = program(BOX); back = program(BACK);
        float[] v = new float[36 * 5];
        int o = 0;
        int[][] face = { { 0, 0 }, { 1, 0 }, { 0, 1 }, { 1, 0 }, { 1, 1 }, { 0, 1 } };
        for (int k = 0; k < 6; k++) for (int[] q : face) { float s = k % 2 * 2 - 1; float[] p = new float[3]; p[k / 2] = s; p[(k / 2 + 1) % 3] = q[0] * 2 - 1; p[(k / 2 + 2) % 3] = (q[1] * 2 - 1) * s; for (float x : p) v[o++] = x; v[o++] = q[0]; v[o++] = q[1]; }
        cube = floats(v);
        quad = floats(-1, -1, 0, -1, -1, 1, -1, 0, 1, -1, -1, 1, 0, -1, 1, 1, 1, 0, 1, 1);
        int[] t = new int[1];
        glGenTextures(1, t, 0); glBindTexture(GL_TEXTURE_2D, t[0]);
        IntBuffer px = IntBuffer.allocate(128 * 128);
        for (int i = 0; i < 128 * 128; i++) { int x = i % 128, y = i / 128; px.put(i, x < 6 || y < 6 || x > 121 || y > 121 ? 0xff202020 : 0xff000000 | (x ^ y) + 100 << 16 & 0xff0000 | 200 << 8 | 255 - x); }
        glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, 128, 128, 0, GL_RGBA, GL_UNSIGNED_BYTE, px);
        glGenerateMipmap(GL_TEXTURE_2D);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR_MIPMAP_LINEAR);
        start = from = SystemClock.elapsedRealtime();
    }
    @Override public void onSurfaceChanged(GL10 g, int w, int h) { glViewport(0, 0, w, h); Matrix.perspectiveM(eye, 0, 50, (float) w / h, 1, 60); }
    void draw(FloatBuffer b, int n) { for (int k = 0; k < 2; k++) { b.position(k * 3); glVertexAttribPointer(k, 3 - k, GL_FLOAT, false, 20, b); glEnableVertexAttribArray(k); } glDrawArrays(n == 4 ? GL_TRIANGLE_STRIP : GL_TRIANGLES, 0, n); }
    @Override public void onDrawFrame(GL10 g) {
        float t = (SystemClock.elapsedRealtime() - start) / 1000f;
        glClear(GL_DEPTH_BUFFER_BIT | GL_COLOR_BUFFER_BIT);
        glDisable(GL_DEPTH_TEST); glUseProgram(back);
        Matrix.setIdentityM(one, 0);
        glUniformMatrix4fv(glGetUniformLocation(back, "m"), 1, false, one, 0); glUniform4f(glGetUniformLocation(back, "c"), (float) Math.sin(t * .4), 0, 0, 0);
        draw(quad, 4);
        glEnable(GL_DEPTH_TEST); glUseProgram(box);
        int m = glGetUniformLocation(box, "m"), c = glGetUniformLocation(box, "c");
        for (int i = 0; i < n; i++) {
            Matrix.setIdentityM(one, 0);
            float a = i * 2.4f + t * .3f, r = 1 + i * 7f / n;
            Matrix.translateM(one, 0, (float) Math.cos(a) * r * .7f, (float) Math.sin(a) * r * 1.2f, -16 - i % 7);
            Matrix.rotateM(one, 0, t * 50 + i * 31, 1, .6f, i % 3);
            Matrix.scaleM(one, 0, .45f, .45f, .45f);
            Matrix.multiplyMM(all, 0, eye, 0, one, 0);
            glUniformMatrix4fv(m, 1, false, all, 0);
            glUniform4f(c, .5f + i % 5 * .12f, .5f + i % 3 * .2f, 1, 1);
            draw(cube, 36);
        }
        int e = glGetError();
        if (e != 0) Log.e("putaran", "error " + Integer.toHexString(e));
        count++;
        long now = SystemClock.elapsedRealtime();
        if (now - from >= 5000) { Log.i("putaran", String.format(java.util.Locale.US, "%.1f frames per second", count * 1000. / (now - from))); from = now; count = 0; if (++times == 5) Log.i("putaran", "selesai"); }
    }
}
