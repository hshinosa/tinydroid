//! What only OpenGL ES 3 has: formats, layers, several targets, copies between framebuffers, feedback.
use crate::both::Gl;
use crate::{ppm, Rng};

const N: i32 = 64;
const V: &str = "#version 300 es\nin vec2 a_pos; out vec2 v; void main() { v = a_pos * .5 + .5; gl_Position = vec4(a_pos, 0., 1.); }";
const Q: [f32; 8] = [-1., -1., 1., -1., -1., 1., 1., 1.];
fn quad(g: &mut Gl) { g.i("glBindBuffer", &[0x8892, 0]); g.i("glEnableVertexAttribArray", &[0]); g.i("glVertexAttribPointer", &[0, 2, 0x1406, 0, 0, Q.as_ptr() as i64]); g.i("glDrawArrays", &[5, 0, 4]); }
fn prog(g: &mut Gl, f: &str) -> i64 { let p = g.program(V, &format!("#version 300 es\nprecision highp float; precision highp int; precision highp sampler3D; precision highp sampler2DArray; precision highp usampler2D; precision highp isampler2D; precision highp sampler2DShadow; in vec2 v; {f}")).unwrap_or_else(|e| panic!("{}: {e}", g.name())); g.i("glUseProgram", &[p]); p }
fn tex(g: &mut Gl, kind: i64, filter: i64) -> i64 { let t = g.gen("glGenTextures"); g.i("glBindTexture", &[kind, t]); for (k, v) in [(0x2801, filter), (0x2800, filter), (0x2802, 0x812f), (0x2803, 0x812f)] { g.i("glTexParameteri", &[kind, k, v]); } t }
fn show(g: &mut Gl) { prog(g, "uniform sampler2D s; out vec4 o; void main() { o = texture(s, v); }"); quad(g); }

/// Blocks at random, as every compressed format
fn packed(g: &mut Gl, r: &mut Rng, f: i64, big: bool) {
    let n = if big { 16 } else { 8 };
    let d: Vec<u8> = (0..16 * 16 * n).map(|_| r.next() as u8).collect();
    tex(g, 0x0de1, 0x2600);
    g.i("glCompressedTexImage2D", &[0x0de1, 0, f, 64, 64, 0, d.len() as i64, d.as_ptr() as i64]);
    show(g);
}
/// Numbers at random in one of the formats, stretched a little
fn plain(g: &mut Gl, r: &mut Rng, inner: i64, f: i64, ty: i64, size: usize, filter: i64) {
    let d: Vec<u8> = match ty {
        0x1406 => (0..16 * 16 * size / 4).flat_map(|_| r.f(-0.3, 1.4).to_le_bytes()).collect(),
        0x140b => (0..16 * 16 * size / 2).flat_map(|_| ((r.next() % 0x3c00) as u16).to_le_bytes()).collect(),
        _ => (0..16 * 16 * size).map(|_| r.next() as u8).collect(),
    };
    tex(g, 0x0de1, filter);
    g.i("glPixelStorei", &[0x0cf5, 1]);
    g.i("glTexImage2D", &[0x0de1, 0, inner, 16, 16, 0, f, ty, d.as_ptr() as i64]);
    g.i("glPixelStorei", &[0x0cf5, 4]);
    show(g);
}
fn target(g: &mut Gl, inner: i64, f: i64, ty: i64) -> (i64, i64) { let t = tex(g, 0x0de1, 0x2600); g.i("glTexImage2D", &[0x0de1, 0, inner, N as i64, N as i64, 0, f, ty, 0]); let b = g.gen("glGenFramebuffers"); g.i("glBindFramebuffer", &[0x8d40, b]); g.i("glFramebufferTexture2D", &[0x8d40, 0x8ce0, 0x0de1, t, 0]); (b, t) }
fn back(g: &mut Gl) { g.i("glBindFramebuffer", &[0x8d40, 0]); }
const SMOOTH: &str = "out vec4 o; void main() { o = vec4(v, .3 + .5 * v.x * v.y, .4 + .6 * v.y); }";

type S = (String, Box<dyn Fn(&mut Gl, &mut Rng)>);
fn list() -> Vec<S> {
    let mut l: Vec<S> = vec![];
    macro_rules! s { ($n:expr, $f:expr) => { l.push(($n.into(), Box::new($f))) } }
    for (n, f, big) in [("etc2 rgb", 0x9274, false), ("etc2 srgb", 0x9275, false), ("etc2 a1", 0x9276, false), ("etc2 srgb a1", 0x9277, false), ("etc2 rgba", 0x9278, true), ("etc2 srgb rgba", 0x9279, true), ("eac r", 0x9270, false), ("eac r signed", 0x9271, false), ("eac rg", 0x9272, true), ("eac rg signed", 0x9273, true)] { s!(n, move |g, r| packed(g, r, f, big)); }
    // Godot keeps its picture on the last of them
    if std::env::var("WAY").is_ok_and(|v| v == "card") { s!("unit 63", |g, r| { g.i("glActiveTexture", &[0x84ff]); let d: Vec<u8> = (0..256).map(|_| r.next() as u8).collect(); tex(g, 0x0de1, 0x2600); g.i("glTexImage2D", &[0x0de1, 0, 0x1908, 8, 8, 0, 0x1908, 0x1401, d.as_ptr() as i64]); let p = prog(g, "uniform sampler2D s; out vec4 o; void main() { o = texture(s, v); }"); let l = g.loc(p, "s"); g.i("glUniform1i", &[l, 63]); quad(g); g.i("glActiveTexture", &[0x84c0]); }); }
    // cards without ASTC get what we have unpacked, too: WAY=card TINYDROID_GL=noastc
    for k in 0..56u32 { let f = 0x93b0 + k % 14 + k / 14 % 2 * 32; let (w, h, s) = gl::astc::shape(f).unwrap(); s!(format!("astc {w}x{h}{} {}", if s { " srgb" } else { "" }, k / 28), move |g, r| { for _ in 0..k { r.next(); } let mut d = vec![]; let mut px = [[0u8; 4]; 144]; while d.len() < gl::astc::size(f, 64, 64) { let b: [u8; 16] = std::array::from_fn(|_| (r.next() >> 9) as u8); gl::astc::block(&b, w, h, s, &mut px); if px[..w * h] != vec![[255, 0, 255, 255]; w * h][..] || r.next() % 16 == 0 { d.extend(b); } } tex(g, 0x0de1, 0x2600); g.i("glCompressedTexImage2D", &[0x0de1, 0, f as i64, 64, 64, 0, d.len() as i64, d.as_ptr() as i64]); show(g); }); }
    for (n, i, f, t, z) in [("r8", 0x8229, 0x1903, 0x1401, 1), ("rg8", 0x822b, 0x8227, 0x1401, 2), ("rgb8", 0x8051, 0x1907, 0x1401, 3), ("rgba8", 0x8058, 0x1908, 0x1401, 4), ("srgb8", 0x8c41, 0x1907, 0x1401, 3), ("srgb8a8", 0x8c43, 0x1908, 0x1401, 4), ("rgb565", 0x8d62, 0x1907, 0x8363, 2), ("rgba4", 0x8056, 0x1908, 0x8033, 2), ("rgb5a1", 0x8057, 0x1908, 0x8034, 2),
        ("rgb10a2", 0x8059, 0x1908, 0x8368, 4), ("r11g11b10", 0x8c3a, 0x1907, 0x8c3b, 4), ("rgb9e5", 0x8c3d, 0x1907, 0x8c3e, 4), ("r16f", 0x822d, 0x1903, 0x140b, 2), ("rg16f", 0x822f, 0x8227, 0x140b, 4), ("rgba16f", 0x881a, 0x1908, 0x140b, 8), ("rgba16f from floats", 0x881a, 0x1908, 0x1406, 16), ("r8 signed", 0x8f94, 0x1903, 0x1400, 1), ("rgba8 signed", 0x8f97, 0x1908, 0x1400, 4), ("l8", 0x1909, 0x1909, 0x1401, 1), ("la8", 0x190a, 0x190a, 0x1401, 2), ("a8", 0x1906, 0x1906, 0x1401, 1)] {
        s!(format!("{n} nearest"), move |g, r| plain(g, r, i, f, t, z, 0x2600));
        s!(format!("{n} linear"), move |g, r| plain(g, r, i, f, t, z, 0x2601));
    }
    for (n, i, z, c) in [("r32f", 0x822e, 4, 0x1903), ("rgba32f", 0x8814, 16, 0x1908)] { s!(n, move |g, r| plain(g, r, i, c, 0x1406, z, 0x2600)); }
    s!("srgb target", |g, _| { let (_, _) = target(g, 0x8c43, 0x1908, 0x1401); prog(g, SMOOTH); g.i("glEnable", &[0x0be2]); g.i("glBlendFunc", &[0x302, 0x303]); g.f("glClearColor", &[], &[0.2, 0.7, 0.4, 1.]); g.i("glClear", &[0x4000]); quad(g); g.i("glDisable", &[0x0be2]); back(g); g.i("glDisable", &[0x0be2]); show(g); });
    s!("float target", |g, _| { let (_, _) = target(g, 0x881a, 0x1908, 0x140b); prog(g, "out vec4 o; void main() { o = vec4(v * 3. - 1., 1.7, 1.); }"); quad(g); back(g); prog(g, "uniform sampler2D s; out vec4 o; void main() { vec4 t = texture(s, v); o = vec4(t.rg * .3 + .3, t.b * .5, 1.); }"); quad(g); });
    s!("3d", |g, r| { let d: Vec<u8> = (0..8 * 8 * 8 * 4).map(|_| r.next() as u8).collect(); tex(g, 0x806f, 0x2601); g.i("glTexParameteri", &[0x806f, 0x8072, 0x2901]); g.i("glTexImage3D", &[0x806f, 0, 0x8058, 8, 8, 8, 0, 0x1908, 0x1401, d.as_ptr() as i64]); prog(g, "uniform sampler3D s; out vec4 o; void main() { o = texture(s, vec3(v, v.x * 1.7)); }"); quad(g); });
    s!("layers", |g, r| { let d: Vec<u8> = (0..8 * 8 * 5 * 4).map(|_| r.next() as u8).collect(); tex(g, 0x8c1a, 0x2601); g.i("glTexImage3D", &[0x8c1a, 0, 0x8058, 8, 8, 5, 0, 0x1908, 0x1401, d.as_ptr() as i64]); prog(g, "uniform sampler2DArray s; out vec4 o; void main() { o = texture(s, vec3(v, v.x * 6. - 1.)) * .5 + texelFetch(s, ivec3(ivec2(v * 7.9), 3), 0) * .5; }"); quad(g); });
    s!("integers", |g, r| { let d: Vec<i32> = (0..64).map(|_| (r.next() % 1000) as i32 - 500).collect(); tex(g, 0x0de1, 0x2600); g.i("glTexImage2D", &[0x0de1, 0, 0x8d82, 4, 4, 0, 0x8d99, 0x1404, d.as_ptr() as i64]); prog(g, "uniform isampler2D s; out vec4 o; void main() { ivec4 t = texture(s, v); o = vec4(t & 255) / 255.; }"); quad(g); });
    s!("integer target", |g, _| { let t = tex(g, 0x0de1, 0x2600); g.i("glTexImage2D", &[0x0de1, 0, 0x8d7c, 64, 64, 0, 0x8d99, 0x1401, 0]); let b = g.gen("glGenFramebuffers"); g.i("glBindFramebuffer", &[0x8d40, b]); g.i("glFramebufferTexture2D", &[0x8d40, 0x8ce0, 0x0de1, t, 0]); prog(g, "out uvec4 o; void main() { o = uvec4(gl_FragCoord.xy, 77, 200); }"); quad(g); back(g); prog(g, "uniform usampler2D s; out vec4 o; void main() { o = vec4(texture(s, v)) / 255.; }"); quad(g); });
    s!("two targets", |g, _| {
        let (a, b) = (tex(g, 0x0de1, 0x2600), tex(g, 0x0de1, 0x2600));
        for t in [a, b] { g.i("glBindTexture", &[0x0de1, t]); g.i("glTexImage2D", &[0x0de1, 0, 0x8058, 64, 64, 0, 0x1908, 0x1401, 0]); }
        let f = g.gen("glGenFramebuffers"); g.i("glBindFramebuffer", &[0x8d40, f]);
        for (k, t) in [a, b].iter().enumerate() { g.i("glFramebufferTexture2D", &[0x8d40, 0x8ce0 + k as i64, 0x0de1, *t, 0]); }
        let d = [0x8ce0u32, 0x8ce1]; g.i("glDrawBuffers", &[2, d.as_ptr() as i64]);
        let c = [0.9f32, 0.1, 0.2, 1.]; g.i("glClearBufferfv", &[0x1800, 1, c.as_ptr() as i64]);
        prog(g, "layout(location = 0) out vec4 o; layout(location = 1) out vec4 q; void main() { if (v.x + v.y > 1.5) discard; o = vec4(v, 0., 1.); q = vec4(0., v.yx, 1.); }"); quad(g); back(g);
        let p = prog(g, "uniform sampler2D s, t; out vec4 o; void main() { o = v.x < .5 ? texture(s, v) : texture(t, v); }");
        let l = g.loc(p, "t"); g.i("glUniform1i", &[l, 1]); g.i("glActiveTexture", &[0x84c0]); g.i("glBindTexture", &[0x0de1, a]); g.i("glActiveTexture", &[0x84c1]); g.i("glBindTexture", &[0x0de1, b]); g.i("glActiveTexture", &[0x84c0]); quad(g);
    });
    for (n, f) in [("blit nearest", 0x2600), ("blit linear", 0x2601)] { s!(n, move |g, _| { let (b, _) = target(g, 0x8058, 0x1908, 0x1401); prog(g, SMOOTH); quad(g); back(g); g.f("glClearColor", &[], &[0., 0., 0., 1.]); g.i("glClear", &[0x4000]); g.i("glBindFramebuffer", &[0x8ca8, b]); g.i("glBlitFramebuffer", &[3, 5, 50, 60, 60, 2, 7, 43, 0x4000, f]); back(g); }); }
    s!("shadow", |g, _| {
        let t = tex(g, 0x0de1, 0x2601); g.i("glTexImage2D", &[0x0de1, 0, 0x81a6, 64, 64, 0, 0x1902, 0x1405, 0]); g.i("glTexParameteri", &[0x0de1, 0x884d, 0x203]); g.i("glTexParameteri", &[0x0de1, 0x884c, 0x884e]);
        let b = g.gen("glGenFramebuffers"); g.i("glBindFramebuffer", &[0x8d40, b]); g.i("glFramebufferTexture2D", &[0x8d40, 0x8d00, 0x0de1, t, 0]); let d = [0u32]; g.i("glDrawBuffers", &[1, d.as_ptr() as i64]); g.i("glClear", &[0x100]); g.i("glEnable", &[0x0b71]);
        prog(g, "out vec4 o; void main() { gl_FragDepth = v.x * .5 + v.y * .4; o = vec4(1.); }"); quad(g); g.i("glDisable", &[0x0b71]); back(g);
        prog(g, "uniform sampler2DShadow s; out vec4 o; void main() { o = vec4(texture(s, vec3(v, .45)), textureLod(s, vec3(v.yx, .3), 0.), 0., 1.); }"); quad(g);
    });
    s!("sampler", |g, r| { let d: Vec<u8> = (0..256).map(|_| r.next() as u8).collect(); tex(g, 0x0de1, 0x2600); g.i("glTexImage2D", &[0x0de1, 0, 0x1908, 8, 8, 0, 0x1908, 0x1401, d.as_ptr() as i64]); let s = g.gen("glGenSamplers"); for (k, v) in [(0x2801, 0x2601), (0x2800, 0x2601), (0x2802, 0x8370), (0x2803, 0x2901)] { g.i("glSamplerParameteri", &[s, k, v]); } g.i("glBindSampler", &[0, s]); prog(g, "uniform sampler2D s; out vec4 o; void main() { o = texture(s, v * 3. - 1.); }"); quad(g); g.i("glBindSampler", &[0, 0]); });
    s!("swizzle", |g, r| { let d: Vec<u8> = (0..256).map(|_| r.next() as u8).collect(); tex(g, 0x0de1, 0x2601); g.i("glTexImage2D", &[0x0de1, 0, 0x1908, 8, 8, 0, 0x1908, 0x1401, d.as_ptr() as i64]); for (k, v) in [(0x8e42, 0x1905), (0x8e43, 0x1906), (0x8e44, 1), (0x8e45, 0x1903)] { g.i("glTexParameteri", &[0x0de1, k, v]); } show(g); });
    s!("feedback", |g, _| {
        let vs = g.shader(0x8b31, "#version 300 es\nin vec2 a_pos; out vec2 w; void main() { w = a_pos.yx * .5 + .1; gl_Position = vec4(0.); gl_PointSize = 1.; }").unwrap();
        let fs = g.shader(0x8b30, "#version 300 es\nprecision highp float; out vec4 o; void main() { o = vec4(1.); }").unwrap();
        let p = g.i("glCreateProgram", &[]) as u32 as i64; for s in [vs, fs] { g.i("glAttachShader", &[p, s]); } g.i("glBindAttribLocation", &[p, 0, c"a_pos".as_ptr() as i64]);
        let n = [c"w".as_ptr()]; g.i("glTransformFeedbackVaryings", &[p, 1, n.as_ptr() as i64, 0x8c8c]); g.i("glLinkProgram", &[p]); g.i("glUseProgram", &[p]);
        let b = g.gen("glGenBuffers"); g.i("glBindBufferBase", &[0x8c8e, 0, b]); g.i("glBufferData", &[0x8c8e, 32, 0, 0x88e8]);
        g.i("glEnable", &[0x8c89]); g.i("glBindBuffer", &[0x8892, 0]); g.i("glEnableVertexAttribArray", &[0]); g.i("glVertexAttribPointer", &[0, 2, 0x1406, 0, 0, Q.as_ptr() as i64]);
        g.i("glBeginTransformFeedback", &[0]); g.i("glDrawArrays", &[0, 0, 4]); g.i("glEndTransformFeedback", &[]); g.i("glDisable", &[0x8c89]); g.i("glBindBufferBase", &[0x8c8e, 0, 0]);
        g.f("glClearColor", &[], &[0., 0., 0., 1.]); g.i("glClear", &[0x4000]); prog(g, SMOOTH); g.i("glBindBuffer", &[0x8892, b]); g.i("glVertexAttribPointer", &[0, 2, 0x1406, 0, 0, 0]); g.i("glDrawArrays", &[5, 0, 4]); g.i("glBindBuffer", &[0x8892, 0]);
    });
    s!("divisor", |g, _| {
        let vs = g.shader(0x8b31, "#version 300 es\nlayout(location = 0) in vec2 a; layout(location = 1) in vec4 c; layout(location = 2) in vec2 o; flat out vec4 v; void main() { v = c; gl_Position = vec4(a * .2 + o, 0., 1.); }").unwrap();
        let fs = g.shader(0x8b30, "#version 300 es\nprecision highp float; flat in vec4 v; out vec4 o; void main() { o = v; }").unwrap();
        let p = g.i("glCreateProgram", &[]) as u32 as i64; for s in [vs, fs] { g.i("glAttachShader", &[p, s]); } g.i("glLinkProgram", &[p]); g.i("glUseProgram", &[p]);
        g.f("glClearColor", &[], &[0.1, 0., 0., 1.]); g.i("glClear", &[0x4000]);
        let c: [u8; 12] = [255, 0, 0, 255, 0, 255, 0, 255, 40, 80, 255, 255]; let o: [f32; 12] = [-0.7, -0.7, -0.2, 0.5, 0.4, -0.1, 0.7, 0.7, -0.6, 0.2, 0.1, -0.6];
        for k in 0..3 { g.i("glEnableVertexAttribArray", &[k]); }
        g.i("glVertexAttribPointer", &[0, 2, 0x1406, 0, 0, Q.as_ptr() as i64]); g.i("glVertexAttribPointer", &[1, 4, 0x1401, 1, 0, c.as_ptr() as i64]); g.i("glVertexAttribPointer", &[2, 2, 0x1406, 0, 0, o.as_ptr() as i64]);
        g.i("glVertexAttribDivisor", &[1, 2]); g.i("glVertexAttribDivisor", &[2, 1]);
        let e = [0u16, 1, 2, 3, 0xffff, 2, 3, 1]; g.i("glEnable", &[0x8d69]); g.i("glDrawElementsInstanced", &[5, 8, 0x1403, e.as_ptr() as i64, 6]); g.i("glDisable", &[0x8d69]);
        for k in 1..3 { g.i("glVertexAttribDivisor", &[k, 0]); g.i("glDisableVertexAttribArray", &[k]); }
    });
    // ---- what a driver without anything old and without OpenGL ES makes hard (core/src/gl/strict.rs) ----
    // brightness and alpha, with channels that the application moves, and then colours again in the same texture
    s!("older formats moved", |g, r| {
        g.i("glEnable", &[0x0c11]);
        for (k, f) in [0x1909i64, 0x1906, 0x190a, 0x1908].into_iter().enumerate() {
            let d: Vec<u8> = (0..256).map(|_| r.next() as u8).collect();
            g.i("glScissor", &[k as i64 * 16, 0, 16, 64]);
            if k == 0 { tex(g, 0x0de1, 0x2600); }
            g.i("glTexImage2D", &[0x0de1, 0, f, 8, 8, 0, f, 0x1401, d.as_ptr() as i64]);
            g.i("glPixelStorei", &[0x0cf5, 1]); g.i("glTexSubImage2D", &[0x0de1, 0, 2, 2, 3, 3, f, 0x1401, d.as_ptr() as i64 + 99]); g.i("glPixelStorei", &[0x0cf5, 4]);
            show(g);
            for (e, v) in [(0x8e42, 0x1906), (0x8e45, 0x1903)] { g.i("glTexParameteri", &[0x0de1, e, v]); }
            let mut v = 0i32; g.i("glGetTexParameteriv", &[0x0de1, 0x8e42, &mut v as *mut _ as i64]); assert_eq!(v, 0x1906);
            g.i("glScissor", &[k as i64 * 16 + 4, 9, 8, 30]); show(g);
            for (e, v) in [(0x8e42, 0x1903), (0x8e45, 0x1906)] { g.i("glTexParameteri", &[0x0de1, e, v]); }
        }
        g.i("glDisable", &[0x0c11]);
    });
    for (n, f) in [("brightness", 0x1909i64), ("alpha", 0x1906), ("both", 0x190a)] { s!(format!("copied {n}"), move |g, _| { prog(g, SMOOTH); quad(g); tex(g, 0x0de1, 0x2600); g.i("glCopyTexImage2D", &[0x0de1, 0, f, 8, 4, 32, 32, 0]); g.i("glCopyTexSubImage2D", &[0x0de1, 0, 5, 6, 30, 30, 20, 20]); show(g); }); }
    s!("layers of brightness", |g, r| { let d: Vec<u8> = (0..128).map(|_| r.next() as u8).collect(); tex(g, 0x806f, 0x2600); g.i("glTexImage3D", &[0x806f, 0, 0x1909, 4, 4, 4, 0, 0x1909, 0x1401, d.as_ptr() as i64]); g.i("glTexSubImage3D", &[0x806f, 0, 0, 1, 2, 4, 2, 1, 0x1909, 0x1401, d.as_ptr() as i64 + 64]); prog(g, "uniform sampler3D s; out vec4 o; void main() { o = texture(s, vec3(v, v.x)); }"); quad(g); });
    s!("faces of alpha", |g, r| { let t = g.gen("glGenTextures"); g.i("glBindTexture", &[0x8513, t]); for f in 0..6 { let d: Vec<u8> = (0..64).map(|_| r.next() as u8).collect(); g.i("glTexImage2D", &[0x8515 + f, 0, 0x190a, 4, 4, 0, 0x190a, 0x1401, d.as_ptr() as i64]); } for (k, v) in [(0x2801, 0x2600), (0x2800, 0x2600)] { g.i("glTexParameteri", &[0x8513, k, v]); } prog(g, "uniform samplerCube s; out vec4 o; void main() { o = texture(s, vec3(v * 2. - 1., .4)); }"); quad(g); });
    // blocks that go into a picture that is there already, and one whose sides are no whole blocks
    for (n, f, big) in [("rgb", 0x9274i64, 8usize), ("rgba", 0x9278, 16), ("r signed", 0x9271, 8), ("rg", 0x9272, 16)] { s!(format!("etc2 part {n}"), move |g, r| {
        let d: Vec<u8> = (0..16 * 16 * 16).map(|_| r.next() as u8).collect();
        tex(g, 0x0de1, 0x2600);
        g.i("glTexStorage2D", &[0x0de1, 2, f, 30, 18]);
        g.i("glTexParameteri", &[0x0de1, 0x813d, 1]);
        g.i("glCompressedTexSubImage2D", &[0x0de1, 0, 0, 0, 30, 18, f, 40 * big as i64, d.as_ptr() as i64]);
        g.i("glCompressedTexSubImage2D", &[0x0de1, 0, 4, 8, 8, 4, f, 2 * big as i64, d.as_ptr() as i64 + 999]);
        let b = g.gen("glGenBuffers"); g.i("glBindBuffer", &[0x88ec, b]); g.i("glBufferData", &[0x88ec, d.len() as i64, d.as_ptr() as i64, 0x88e4]);
        g.i("glCompressedTexSubImage2D", &[0x0de1, 0, 16, 12, 4, 4, f, big as i64, 64]); g.i("glBindBuffer", &[0x88ec, 0]);
        show(g);
    }); }
    s!("small targets", |g, _| { g.i("glEnable", &[0x0c11]); for (k, f) in [0x8d62i64, 0x8056, 0x8057].into_iter().enumerate() { let r = g.gen("glGenRenderbuffers"); g.i("glBindRenderbuffer", &[0x8d41, r]); g.i("glRenderbufferStorage", &[0x8d41, f, 64, 64]); let b = g.gen("glGenFramebuffers"); g.i("glBindFramebuffer", &[0x8d40, b]); g.i("glFramebufferRenderbuffer", &[0x8d40, 0x8ce0, 0x8d41, r]); assert_eq!(g.i("glCheckFramebufferStatus", &[0x8d40]) as u32, 0x8cd5); g.i("glScissor", &[0, 0, 64, 64]); g.f("glClearColor", &[], &[1., (k & 1) as f32, 0., 1.]); g.i("glClear", &[0x4000]); g.i("glBindFramebuffer", &[0x8ca9, 0]); g.i("glScissor", &[k as i64 * 20, 0, 20, 64]); g.i("glBlitFramebuffer", &[0, 0, 64, 64, 0, 0, 64, 64, 0x4000, 0x2600]); back(g); } g.i("glDisable", &[0x0c11]); });
    // indices in a buffer and vertices in memory, the other way round, and both in memory; some of them far behind the start
    s!("buffers and memory", |g, r| {
        prog(g, SMOOTH);
        let v: Vec<[f32; 5]> = (0..400).map(|_| [r.f(-1., 1.), r.f(-1., 1.), 0., 0., 0.]).collect();
        let ix: Vec<u16> = (0..24).map(|_| 300 + r.n(100) as u16).collect();
        let e = g.gen("glGenBuffers"); g.i("glBindBuffer", &[0x8893, e]); g.i("glBufferData", &[0x8893, 48, ix.as_ptr() as i64, 0x88e4]);
        g.i("glEnableVertexAttribArray", &[0]); g.i("glVertexAttribPointer", &[0, 2, 0x1406, 0, 20, v.as_ptr() as i64]);
        g.i("glDrawElements", &[4, 6, 0x1403, 4]);
        g.i("glBindBuffer", &[0x8893, 0]); g.i("glDrawElements", &[4, 6, 0x1403, ix.as_ptr() as i64 + 24]); g.i("glDrawRangeElements", &[5, 0, 65535, 4, 0x1403, ix.as_ptr() as i64 + 36]);
        let small = [0u8, 1, 2, 3, 4, 5]; g.i("glDrawElements", &[4, 6, 0x1401, small.as_ptr() as i64]);
        g.i("glDrawArrays", &[4, 390, 6]);
        let b = g.gen("glGenBuffers"); g.i("glBindBuffer", &[0x8892, b]); g.i("glBufferData", &[0x8892, 8000, v.as_ptr() as i64, 0x88e4]); g.i("glVertexAttribPointer", &[0, 2, 0x1406, 0, 20, 0]); g.i("glDrawElements", &[4, 6, 0x1403, ix.as_ptr() as i64 + 12]);
        let mut n = [0i32; 3]; for (k, e) in [0x8894i64, 0x8895, 0x85b5].into_iter().enumerate() { g.i("glGetIntegerv", &[e, &mut n[k] as *mut _ as i64]); } assert_eq!(n, [b as i32, 0, 0]);
        g.i("glBindBuffer", &[0x8892, 0]);
        let mut p = 1u64; g.i("glGetVertexAttribPointerv", &[0, 0x8645, &mut p as *mut _ as i64]); assert_eq!(p, 0);
    });
    s!("vertex arrays", |g, _| {
        prog(g, SMOOTH);
        let mut a = [0u32; 2]; g.i("glGenVertexArrays", &[2, a.as_mut_ptr() as i64]);
        for (k, a) in a.iter().enumerate() { g.i("glBindVertexArray", &[*a as i64]); let b = g.gen("glGenBuffers"); let v: Vec<f32> = Q.iter().enumerate().map(|(i, q)| q * 0.4 + if i & 1 == 0 { k as f32 - 0.5 } else { 0. }).collect(); g.i("glBindBuffer", &[0x8892, b]); g.i("glBufferData", &[0x8892, 32, v.as_ptr() as i64, 0x88e4]); g.i("glEnableVertexAttribArray", &[0]); g.i("glVertexAttribPointer", &[0, 2, 0x1406, 0, 0, 0]); let e = g.gen("glGenBuffers"); g.i("glBindBuffer", &[0x8893, e]); g.i("glBufferData", &[0x8893, 4, [0u8, 1, 2, 3].as_ptr() as i64, 0x88e4]); g.i("glBindBuffer", &[0x8892, 0]); }
        g.i("glBindVertexArray", &[0]); let v = [-0.1f32, 0.5, 0.1, 0.5, 0., 0.9]; g.i("glEnableVertexAttribArray", &[0]); g.i("glVertexAttribPointer", &[0, 2, 0x1406, 0, 0, v.as_ptr() as i64]); g.i("glDrawArrays", &[4, 0, 3]);
        for a in &a { g.i("glBindVertexArray", &[*a as i64]); g.i("glDrawElements", &[5, 4, 0x1401, 0]); }
        // whoever deletes the one that is bound has 0 again
        g.i("glDeleteVertexArrays", &[2, a.as_ptr() as i64]); g.i("glDrawArrays", &[4, 0, 3]);
    });
    s!("start anew", |g, _| { g.i("glEnable", &[0x8d69]); assert_eq!(g.i("glIsEnabled", &[0x8d69]) as u8, 1); prog(g, SMOOTH); g.i("glEnableVertexAttribArray", &[0]); g.i("glVertexAttribPointer", &[0, 2, 0x1406, 0, 0, Q.as_ptr() as i64]); g.i("glDrawElements", &[5, 7, 0x1405, [0u32, 1, 2, u32::MAX, 1, 0, 3].as_ptr() as i64]); g.i("glDrawElements", &[3, 6, 0x1401, [0u8, 3, 255, 1, 2, 0].as_ptr() as i64]); g.i("glDisable", &[0x8d69]); });
    s!("only depth", |g, _| {
        let t = tex(g, 0x0de1, 0x2600); g.i("glTexImage2D", &[0x0de1, 0, 0x81a5, 64, 64, 0, 0x1902, 0x1403, 0]);
        let b = g.gen("glGenFramebuffers"); g.i("glBindFramebuffer", &[0x8d40, b]); g.i("glFramebufferTexture2D", &[0x8d40, 0x8d00, 0x0de1, t, 0]); assert_eq!(g.i("glCheckFramebufferStatus", &[0x8d40]) as u32, 0x8cd5);
        g.i("glClear", &[0x100]); g.i("glEnable", &[0x0b71]); prog(g, "out vec4 o; void main() { gl_FragDepth = v.x * v.y; o = vec4(1.); }"); quad(g); g.i("glDisable", &[0x0b71]);
        // and with colours after all
        let c = tex(g, 0x0de1, 0x2600); g.i("glTexImage2D", &[0x0de1, 0, 0x8058, 64, 64, 0, 0x1908, 0x1401, 0]); g.i("glFramebufferTexture2D", &[0x8d40, 0x8ce0, 0x0de1, c, 0]); g.i("glBindTexture", &[0x0de1, t]); prog(g, SMOOTH); quad(g); back(g);
        let p = prog(g, "uniform sampler2D s, t; out vec4 o; void main() { o = vec4(texture(s, v).r, texture(t, v).gb, 1.); }"); let l = g.loc(p, "t"); g.i("glUniform1i", &[l, 1]); g.i("glActiveTexture", &[0x84c1]); g.i("glBindTexture", &[0x0de1, c]); g.i("glActiveTexture", &[0x84c0]); quad(g);
    });
    s!("names", |g, _| {
        let vs = "#version 300 es\nin vec2 a_pos; uniform Block { vec4 noise1; mat2 buffer[2]; } fma; struct Ldexp { float frexp; vec2 xy; }; uniform Ldexp ldexp[2]; out vec2 findMSB; flat out int bitCount; void main() { findMSB = a_pos * .5 + .5 + fma.noise1.xy * fma.buffer[1] + ldexp[1].xy; bitCount = gl_VertexID; gl_Position = vec4(a_pos, 0., 1.); }";
        let p = g.program(vs, "#version 300 es\nprecision highp float; in vec2 findMSB; flat in int bitCount; uniform float bitfieldReverse; out vec4 o; float round2(float memoryBarrier) { return floor(memoryBarrier + .5); } void main() { o = vec4(findMSB, round2(bitfieldReverse), float(bitCount) / 4.); }").unwrap();
        g.i("glUseProgram", &[p]);
        let l = g.loc(p, "bitfieldReverse"); g.f("glUniform1f", &[l], &[0.7]); let l = g.loc(p, "ldexp[1].xy"); g.f("glUniform2f", &[l], &[0.25, -0.25]); assert!(l >= 0);
        let k = g.i("glGetUniformBlockIndex", &[p, c"Block".as_ptr() as i64]) as u32; assert_eq!(k, 0);
        let b = g.gen("glGenBuffers"); g.i("glBindBufferBase", &[0x8a11, 0, b]); g.i("glUniformBlockBinding", &[p, 0, 0]);
        let mut z = 0i32; g.i("glGetActiveUniformBlockiv", &[p, 0, 0x8a40, &mut z as *mut _ as i64]); let mut d = vec![0f32; z as usize / 4]; d[0] = 0.1; g.i("glBufferData", &[0x8a11, z as i64, d.as_ptr() as i64, 0x88e4]);
        let mut n = 0i32; g.i("glGetProgramiv", &[p, 0x8b86, &mut n as *mut _ as i64]);
        let mut l: Vec<String> = (0..n as i64).map(|k| { let mut v = [0u8; 64]; let (mut n, mut z, mut t) = (0i32, 0i32, 0u32); g.i("glGetActiveUniform", &[p, k, 64, &mut n as *mut _ as i64, &mut z as *mut _ as i64, &mut t as *mut _ as i64, v.as_mut_ptr() as i64]); String::from_utf8_lossy(&v[..n as usize]).into() }).collect(); l.sort();
        assert_eq!(l, ["Block.buffer[0]", "Block.noise1", "bitfieldReverse", "ldexp[1].xy"].map(String::from).into_iter().chain(l.iter().filter(|x| ["ldexp[0].frexp", "ldexp[0].xy", "ldexp[1].frexp"].contains(&x.as_str())).cloned()).collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>());
        let want = [c"Block.noise1".as_ptr(), c"bitfieldReverse".as_ptr(), c"nobody".as_ptr()]; let mut at = [0u32; 3]; g.i("glGetUniformIndices", &[p, 3, want.as_ptr() as i64, at.as_mut_ptr() as i64]); assert!(at[0] < n as u32 && at[1] < n as u32 && at[2] == u32::MAX);
        let mut v = [0u8; 64]; g.i("glGetActiveAttrib", &[p, 0, 64, 0, &mut z as *mut _ as i64, &mut n as *mut _ as i64, v.as_mut_ptr() as i64]); assert!(v.starts_with(b"a_pos\0") || v.starts_with(b"gl_"));
        quad(g);
    });
    // words that only OpenGL ES 2 leaves to applications, a shape of its own for each program
    s!("old names", |g, r| { let d: Vec<u8> = (0..256).map(|_| r.next() as u8).collect(); tex(g, 0x0de1, 0x2601); g.i("glTexImage2D", &[0x0de1, 0, 0x1908, 8, 8, 0, 0x1908, 0x1401, d.as_ptr() as i64]); let p = g.program("attribute vec2 a_pos; varying mediump vec2 sample, unused; void main() { sample = a_pos * .5 + .5; gl_Position = vec4(a_pos, 0., 1.); }", "#extension GL_EXT_shader_texture_lod : enable\nprecision mediump float; varying vec2 sample; uniform sampler2D texture; struct common { float round; }; float round(float smooth) { return floor(smooth * 9. + .5) / 9.; } mat2 transpose(mat2 m) { return mat2(m[0][0], m[1][0], m[0][1], m[1][1]); } void main() { common trunc = common(sample.x); vec4 inverse = texture2D(texture, sample); gl_FragColor = vec4(inverse.r, round(trunc.round), (transpose(mat2(0., 1., .5, 0.)) * sample).x, 1.) * texture2D(texture, sample.yx, .5); }").unwrap(); g.i("glUseProgram", &[p]); assert!(g.loc(p, "texture") >= 0); quad(g); });
    // functions that this driver has not got, over all of their numbers
    s!("halves", |g, _| { prog(g, "out vec4 o; vec4 b(uint u) { return vec4(u & 255u, u >> 8u & 255u, u >> 16u & 255u, u >> 24u) / 255.; } void main() { uvec2 p = uvec2(gl_FragCoord.xy); uint h = p.x << 10u | p.y << 4u | (p.x ^ p.y) & 15u; vec2 f = unpackHalf2x16(h | h << 17u); bool nan = isnan(f.x) || isnan(f.y); if (p.y % 2u == 0u) { o = nan ? vec4(1.) : b(packHalf2x16(f * 1.0003)); } else { float e = exp2(float(int(p.x) - 32)); o = b(packHalf2x16(vec2(e * (1. + float(p.y) / 63.), -e * float(p.y)))); } }"); quad(g); });
    s!("sixteen bits with a sign", |g, _| { prog(g, "out vec4 o; void main() { vec2 a = v * 2.4 - 1.2; uint u = packSnorm2x16(a.yx); vec2 b = unpackSnorm2x16(u ^ uint(gl_FragCoord.x) * 0x01030107u); o = vec4(u & 255u, u >> 24u, 0, 255) / 255. + vec4(0., 0., b.x * .5 + .5, b.y * .5 - .5); }"); quad(g); });
    s!("near by", |g, r| { let d: Vec<u8> = (0..256).map(|_| r.next() as u8).collect(); tex(g, 0x0de1, 0x2600); g.i("glTexImage2D", &[0x0de1, 0, 0x8058, 8, 8, 0, 0x1908, 0x1401, d.as_ptr() as i64]); prog(g, "uniform sampler2D s; out vec4 o; void main() { o = texelFetchOffset(s, ivec2(v * 6.) - ivec2(1, 2), 0, ivec2(2, 3)); }"); quad(g); });
    // nobody sets the second one, and loops of every kind
    s!("loops", |g, _| { let p = g.program("#version 300 es\nin vec2 a_pos; out vec2 v, w; void main() { v = a_pos * .5 + .5; gl_Position = vec4(a_pos, 0., 1.); }", "#version 300 es\nprecision highp float; in vec2 v, w; out vec4 o; void main() { float s = w.x * 0.; for (int i = 0, j = 3; i < 5 && j > 0; i++, j--) s += v.x * .1; int k = 0; while (k < 4) { k++; if (k == 2) continue; s += .05; } do { s += .02; } while (--k > 0); for (;;) { if (s > .5) break; s += .13; } o = vec4(s, v, 1.); }").unwrap(); g.i("glUseProgram", &[p]); quad(g); });
    s!("questions", |g, _| { let mut n = [0i32; 8]; for (k, e) in [0x0d55i64, 0x0d56, 0x0d57, 0x846d, 0x8192, 0x8d69].into_iter().enumerate() { let mut v = [0i32; 2]; g.i("glGetIntegerv", &[e, v.as_mut_ptr() as i64]); n[k] = v[0]; } assert_eq!((n[0], n[1], n[2], n[4], n[5]), (8, 24, 8, 0x1100, 0), "{}", g.name()); g.f("glLineWidth", &[], &[3.]); let mut w = 0f32; g.i("glGetFloatv", &[0x0b21, &mut w as *mut _ as i64]); assert_eq!(w, 3.); g.f("glLineWidth", &[], &[1.]); g.i("glHint", &[0x8192, 0x1102]); g.i("glHint", &[0x8192, 0x1100]); let q = g.gen("glGenQueries"); g.i("glBeginQuery", &[0x8d6a, q]); prog(g, SMOOTH); quad(g); g.i("glEndQuery", &[0x8d6a]); let mut v = 0u32; g.i("glGetQueryObjectuiv", &[q, 0x8866, &mut v as *mut _ as i64]); assert_eq!(v, 1); });
    l
}
/// Single blocks of ASTC at random, as Mesa unpacks them and as we do
pub fn blocks() {
    let mut g = Gl::mesa(3, N, N);
    let mut r = Rng(0x1234_5678_9abc_def1);
    let (mut n, mut bad) = (0, 0);
    for k in 0..6000u32 {
        let f = 0x93b0 + k % 14 + k / 14 % 2 * 32;
        let (w, h, srgb) = gl::astc::shape(f).unwrap();
        let b: [u8; 16] = std::array::from_fn(|_| (r.next() >> 9) as u8);
        let mut px = [[0u8; 4]; 144];
        gl::astc::block(&b, w, h, srgb, &mut px);
        if px[..w * h].iter().all(|p| *p == [255, 0, 255, 255]) && k % 8 != 0 { continue; }
        n += 1;
        tex(&mut g, 0x0de1, 0x2600);
        g.i("glCompressedTexImage2D", &[0x0de1, 0, f as i64, w as i64, h as i64, 0, 16, b.as_ptr() as i64]);
        g.i("glViewport", &[0, 0, w as i64, h as i64]);
        show(&mut g);
        let o = g.read(w as i32, h as i32);
        // sRGB comes back as light: only alpha and the two ends can be compared
        let off = (0..w * h).filter(|i| (0..4).any(|c| { let (a, b) = (o[i * 4 + c] as i32, px[*i][c] as i32); if srgb && c < 3 { (a == 0 || a == 255) && (b - a).abs() > 60 } else { (a - b).abs() > 1 } })).count();
        if off > 0 { bad += 1; if bad < 25 { let d = u128::from_le_bytes(b); let m = |a: u32, n: u32| (d >> a) as u32 & ((1 << n) - 1); let i = (0..w * h).find(|i| (0..4).any(|c| (o[i * 4 + c] as i32 - px[*i][c] as i32).abs() > 1)).unwrap_or(0); println!("{w}x{h} srgb {srgb}: {off} pixels; mode {:#x}, parts {}, colours {:#x}, first at {i}: mesa {:?} mine {:?}", m(0, 11), m(11, 2) + 1, if m(11, 2) == 0 { m(13, 4) } else { m(23, 6) }, &o[i * 4..i * 4 + 4], px[i]); } }
    }
    println!("{bad} of {n} blocks differ");
}
pub fn run(a: &[String]) {
    let mut gs = [Gl::mesa(3, N, N), Gl::other(3, N, N)];
    let (mut bad, mut n) = (0, 0);
    for (name, f) in list() {
        if !a.is_empty() && !a.iter().any(|x| name.contains(x.as_str())) { continue; }
        n += 1;
        let p: Vec<(Vec<u8>, u32)> = gs.iter_mut().map(|g| { let mut r = Rng(0x1234_5678_9abc_def1); g.f("glClearColor", &[], &[0.; 4]); g.i("glClear", &[0x4100]); f(g, &mut r); let p = g.read(N, N); (p, g.err()) }).collect();
        let (mut n2, mut most) = (0, 0);
        for (a, b) in p[0].0.chunks(4).zip(p[1].0.chunks(4)) { let d = (0..4).map(|k| (a[k] as i32 - b[k] as i32).abs()).max().unwrap(); n2 += (d > 2) as i32; most = most.max(d); }
        if n2 > 8 || p[0].1 != p[1].1 { bad += 1; println!("FAIL {name}: {n2} of 4096 pixels off by more than 2, at most {most}; errors {:x} {:x}", p[0].1, p[1].1); for (k, q) in ["mesa", "mine"].iter().zip(&p) { ppm(&format!("/tmp/gl/es3-{}-{k}.ppm", name.replace(' ', "_")), N, N, &q.0); } }
        else if std::env::var("V").is_ok() { println!("ok {name}: {n2}, at most {most}"); }
    }
    println!("{bad} of {n} pictures differ");
}
