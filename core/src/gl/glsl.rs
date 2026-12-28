//! Shaders for a driver that knows nothing of OpenGL ES (macOS): the words of a shader, after our own preprocessor (lex.rs), are written down
//! again as GLSL 4.10. What is an error in it stays one, and the driver finds it; the lines keep their numbers.
//!
//! Every name of the application gets `_u` in front, so that none of them is a word of the bigger language, or hides one of its functions
//! (`uniform sampler2D texture`, `float sample`). Only what looks like a part of a vector stays, because `.xy` may be one and `struct { float x; }`, too.
//! So a name says by itself what it becomes, and what the application asks by name (`there`) and is told (`back`) needs no table.
use super::lex::{self, Tok, T};
use super::parse::builtin_type;
use std::fmt::Write;

fn part(n: &str) -> bool { n.len() <= 4 && ["xyzw", "rgba", "stpq"].iter().any(|s| n.bytes().all(|c| s.as_bytes().contains(&c))) }
fn name(n: &str) -> String { if n.is_empty() || n.starts_with("gl_") || part(n) { n.into() } else { format!("_u{n}") } }
/// What the driver calls something that the application calls `n`: `a[0].b` has two names
pub fn there(n: &str) -> String { n.split('.').map(name).collect::<Vec<_>>().join(".") }
pub fn back(n: &str) -> String { n.split('.').map(|p| p.strip_prefix("_u").unwrap_or(p)).collect::<Vec<_>>().join(".") }

/// Functions that both versions have, those of 3.00 alone, and what those of 1.00 are called now
const BOTH: &[&str] = &["radians", "degrees", "sin", "cos", "tan", "asin", "acos", "atan", "pow", "exp", "log", "exp2", "log2", "sqrt", "inversesqrt", "abs", "sign", "floor", "ceil", "fract", "mod", "min", "max", "clamp", "mix", "step", "smoothstep", "length", "distance", "dot", "cross", "normalize", "faceforward", "reflect", "refract", "matrixCompMult", "lessThan", "lessThanEqual", "greaterThan", "greaterThanEqual", "equal", "notEqual", "any", "all", "not", "dFdx", "dFdy", "fwidth"];
const NEW: &[&str] = &["sinh", "cosh", "tanh", "asinh", "acosh", "atanh", "trunc", "round", "roundEven", "modf", "isnan", "isinf", "floatBitsToInt", "floatBitsToUint", "intBitsToFloat", "uintBitsToFloat", "packUnorm2x16", "unpackUnorm2x16", "outerProduct", "transpose", "determinant", "inverse", "textureSize", "texture", "textureProj", "textureLod", "textureOffset", "texelFetch", "textureProjOffset", "textureLodOffset", "textureProjLod", "textureProjLodOffset", "textureGrad", "textureGradOffset", "textureProjGrad", "textureProjGradOffset"];
const OLD: &[(&str, &str)] = &[("texture2D", "texture"), ("texture2DProj", "textureProj"), ("texture2DLod", "textureLod"), ("texture2DProjLod", "textureProjLod"), ("textureCube", "texture"), ("textureCubeLod", "textureLod"), ("texture2DLodEXT", "textureLod"), ("texture2DProjLodEXT", "textureProjLod"), ("textureCubeLodEXT", "textureLod"), ("texture2DGradEXT", "textureGrad"), ("texture2DProjGradEXT", "textureProjGrad"), ("textureCubeGradEXT", "textureGrad"), ("texture3D", "texture"), ("texture3DProj", "textureProj"), ("texture3DLod", "textureLod"), ("texture3DProjLod", "textureProjLod"), ("shadow2DEXT", "texture"), ("shadow2DProjEXT", "textureProj")];
/// Functions of 3.00 that came to the bigger language after 4.10, or that a driver does wrong: Intel's for macOS calls a place outside even if the offset brings it back.
/// What they are called here, and how they are made
const OURS: &[(&str, &str)] = &[
    ("packSnorm2x16", "uint o_packSnorm2x16(vec2 v){ivec2 i=ivec2(round(clamp(v,-1.,1.)*32767.));return uint(i.x&0xffff)|uint(i.y)<<16u;}"),
    ("unpackSnorm2x16", "vec2 o_unpackSnorm2x16(uint p){ivec2 i=ivec2(int(p<<16u)>>16,int(p)>>16);return clamp(vec2(i)/32767.,-1.,1.);}"),
    // floats with 16 bits: numbers below the smallest normal one, and those that are too big, have rules of their own
    ("packHalf2x16", "uint o_half(float f){uint u=floatBitsToUint(f),s=u>>16u&0x8000u;float a=abs(f);if((u&0x7fffffffu)>0x7f800000u)return s|0x7e00u;if(a>=65520.)return s|0x7c00u;if(a<6.103515625e-05)return s|uint(roundEven(a*16777216.));uint m=u&0x7fffffffu;uint r=m+0xfffu+(m>>13u&1u);return s|((r-0x38000000u)>>13u);}uint o_packHalf2x16(vec2 v){return o_half(v.x)|o_half(v.y)<<16u;}"),
    ("unpackHalf2x16", "float o_whole(uint h){uint s=(h&0x8000u)<<16u,e=h>>10u&31u,m=h&1023u;if(e==0u)return uintBitsToFloat(s|floatBitsToUint(float(m)/16777216.));return uintBitsToFloat(s|(e==31u?0x7f800000u:(e+112u)<<23u)|m<<13u);}vec2 o_unpackHalf2x16(uint p){return vec2(o_whole(p&0xffffu),o_whole(p>>16u));}"),
    ("texelFetchOffset", ""),
];
/// Words that stay as they are, in both versions and in 3.00
const WORDS: &[&str] = &["const", "uniform", "break", "continue", "do", "for", "while", "if", "else", "in", "out", "inout", "true", "false", "discard", "return", "struct"];
const WORDS3: &[&str] = &["layout", "flat", "switch", "case", "default"];

/// How it goes on after the word at `i`: just behind the bracket that closes the one at `i`
fn close(v: &[Tok], i: usize) -> usize { let (mut k, mut d) = (i, 0); while k < v.len() { match v[k].t { T::P("(" | "{" | "[") => d += 1, T::P(")" | "}" | "]") => { d -= 1; if d == 0 { return k + 1; } } _ => {} } k += 1; } k }
/// The shader for the driver, and which of its uniforms look at videos. `most`: how many pictures may be drawn at once
pub fn write(s: &str, frag: bool, most: usize) -> (String, Vec<String>) {
    let src = match lex::read(s) { Ok(s) if s.version <= 300 => s, Ok(s) => return wrong(1, &format!("version '{}' is not supported", s.version)), Err((l, m)) => return wrong(l, &m) };
    let (v, es3) = (src.toks, src.version == 300);
    let id = |k: usize| match v.get(k) { Some(Tok { t: T::Id(n), .. }) => &**n, _ => "" };
    let is = |k: usize, p: &str| matches!(v.get(k), Some(Tok { t: T::P(q), .. }) if *q == p);
    let mut o = String::with_capacity(s.len() * 2);
    let (mut line, mut video, mut ours) = (1, vec![], vec![]);
    let (mut colour, mut data) = (false, false);
    // what comes before a word because of something further ahead
    let mut before: Vec<(usize, &str)> = vec![];
    // what a vertex shader hands on without ever setting it is an error for some drivers when the program is linked
    let mut unset = String::new();
    let (mut i, mut deep) = (0, 0);
    if !frag { unwritten(&v, es3, &mut unset); }
    while i < v.len() {
        let t = &v[i];
        while line < t.line { o.push('\n'); line += 1; }
        while let Some(k) = before.iter().position(|b| b.0 == i) { o.push_str(before.remove(k).1); }
        let call = is(i + 1, "(");
        match &t.t {
            T::End => break,
            T::P(p) => { match *p { "{" => deep += 1, "}" => deep -= 1, _ => {} } o.push_str(p); }
            // (what is too big for a float is infinite in OpenGL ES; there is no word for that)
            T::F(f) => { if f.is_finite() { let _ = write!(o, "{f:?}"); } else { o.push_str("(1.0/0.0)"); } }
            T::I(n) => { let _ = if *n < 0 { write!(o, "{n:#x}") } else { write!(o, "{n}") }; }
            T::U(n) => { let _ = write!(o, "{n}u"); }
            T::Id(n) => match &**n {
                "precision" => { while i < v.len() && !is(i, ";") { i += 1; } i += 1; continue; }
                "highp" | "mediump" | "lowp" => {}
                // both shaders of a program would have to say the same here, which OpenGL ES does not ask for
                "centroid" | "smooth" if es3 => {}
                "invariant" => if deep == 0 && !is(i + 1, "(") {
                    // `invariant a, b;` or a word before a declaration
                    let (mut k, mut own) = (i + 1, false);
                    while matches!(v.get(k), Some(Tok { t: T::Id(_), .. })) && (is(k + 1, ",") || is(k + 1, ";")) { own |= id(k) == "gl_Position"; k += 2; if is(k - 1, ";") { break; } }
                    if k > i + 1 && is(k - 1, ";") { if own && !frag { o.push_str("invariant gl_Position;"); } i = k; continue; }
                },
                "attribute" if !es3 => o.push_str("in"),
                "varying" if !es3 => o.push_str(if frag { "in" } else { "out" }),
                "samplerExternalOES" => {
                    // `uniform samplerExternalOES a, b;`
                    if deep == 0 { let mut k = i + 1; while matches!(v.get(k), Some(Tok { t: T::Id(_), .. })) { let n = id(k); k += 1; if is(k, "[") { k = close(&v, k); } if is(k, ",") || is(k, ";") { video.push(n.to_string()); } k += 1; } }
                    o.push_str("sampler2D");
                }
                "layout" if es3 => { let e = close(&v, i + 1); o.push_str("layout"); for t in &v[i + 1..e] { o.push(' '); match &t.t { T::Id(n) => o.push_str(n), T::P(p) => o.push_str(p), T::I(n) => { let _ = write!(o, "{n}"); } T::U(n) => { let _ = write!(o, "{n}"); } _ => {} } } i = e; o.push(' '); continue; }
                // Intel's driver for macOS leaves some loops too early or too late, unless their condition is more than a comparison
                w @ ("for" | "while") if call => {
                    o.push_str(w);
                    let e = close(&v, i + 1) - 1;
                    let (a, e) = if w == "while" { (i + 2, e) } else { let mut d = 0; let p: Vec<usize> = (i + 2..e).filter(|k| { match v[*k].t { T::P("(" | "{" | "[") => d += 1, T::P(")" | "}" | "]") => d -= 1, _ => {} } d == 0 && is(*k, ";") }).collect(); if p.len() == 2 { (p[0] + 1, p[1]) } else { (0, 0) } };
                    if a > 0 && a == e { before.push((e, "true")); } else if a > 0 && builtin_type(id(a)).is_none() { before.push((a, "(")); before.push((e, ")&&true ")); }
                }
                "gl_FragColor" if !es3 && frag => { colour = true; o.push_str("o_colour"); }
                "gl_FragData" if !es3 && frag => { data = true; o.push_str("o_data"); }
                "gl_FragDepthEXT" => o.push_str("gl_FragDepth"),
                "gl_MaxVertexOutputVectors" => o.push_str("16"),
                "gl_MaxFragmentInputVectors" => o.push_str("15"),
                n if n.starts_with("gl_") => o.push_str(n),
                // the length of an array
                "length" if call && i > 0 && is(i - 1, ".") => o.push_str("length"),
                n if call && BOTH.contains(&n) || call && es3 && NEW.contains(&n) || WORDS.contains(&n) || es3 && WORDS3.contains(&n) || builtin_type(n).is_some() => o.push_str(n),
                n if call && !es3 && OLD.iter().any(|x| x.0 == n) => o.push_str(OLD.iter().find(|x| x.0 == n).unwrap().1),
                n if call && es3 && OURS.iter().any(|x| x.0 == n) => { o.push_str("o_"); o.push_str(n); if !ours.contains(&n) { ours.push(n); } }
                "main" => { o.push_str("main"); if deep == 0 && call && !unset.is_empty() { let e = close(&v, i + 1); if is(e, "{") { before.push((e + 1, "o_unset();")); } } }
                n => o.push_str(&name(n)),
            },
        }
        o.push(' ');
        i += 1;
    }
    let mut h = String::from("#version 410 core\n");
    if colour { h.push_str("layout(location=0) out vec4 o_colour;\n"); }
    if data { let _ = writeln!(h, "layout(location=0) out vec4 o_data[{}];", if src.ext.iter().any(|e| e == "GL_EXT_draw_buffers") { most.max(1) } else { 1 }); }
    for n in ours {
        if n == "texelFetchOffset" { for k in ["", "i", "u"] { for (s, p, f) in [("2D", "ivec2", "ivec2"), ("3D", "ivec3", "ivec3"), ("2DArray", "ivec3", "ivec2")] { let add = if s == "2DArray" { "ivec3(o,0)" } else { "o" }; let _ = writeln!(h, "{k}vec4 o_texelFetchOffset({k}sampler{s} s,{p} p,int l,{f} o){{return texelFetch(s,p+{add},l);}}"); } } }
        else { h.push_str(OURS.iter().find(|x| x.0 == n).unwrap().1); h.push('\n'); }
    }
    if !unset.is_empty() { h.push_str("void o_unset();\n"); }
    h.push_str("#line 1\n");
    h.push_str(&o);
    if !unset.is_empty() { let _ = write!(h, "\nvoid o_unset(){{{unset}}}\n"); }
    (h, video)
}
/// The driver says it in its own words, so that whoever asks finds it where it always is.
fn wrong(l: u32, m: &str) -> (String, Vec<String>) { (format!("#version 410 core\n#line {l}\n#error {}\n", m.replace('\n', " ")), vec![]) }
/// Statements for what goes to the other shader but is named only where it is declared
fn unwritten(v: &[Tok], es3: bool, o: &mut String) {
    let (mut deep, mut i) = (0, 0);
    while i < v.len() {
        match &v[i].t {
            T::P("{" | "(") => deep += 1,
            T::P("}" | ")") => deep -= 1,
            T::Id(n) if deep == 0 && (!es3 && &**n == "varying" || es3 && &**n == "out") => {
                let mut k = i + 1;
                while matches!(&v[k].t, T::Id(n) if builtin_type(n).is_none()) && k + 1 < v.len() { k += 1; }
                if let T::Id(ty) = &v[k].t { loop {
                    k += 1;
                    let Some(T::Id(n)) = v.get(k).map(|t| &t.t) else { break };
                    k += 1;
                    if v[k].t == T::P("[") { k = close(v, k); } else if v.iter().filter(|t| matches!(&t.t, T::Id(m) if m == n)).count() == 1 { let _ = write!(o, "{}={ty}(0);", name(n)); }
                    if v.get(k).map(|t| &t.t) != Some(&T::P(",")) { break; }
                } }
                i = k;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
}

#[cfg(test)]
mod test {
    use super::*;
    fn body(s: &str, frag: bool) -> String { let t = write(s, frag, 4).0; t.split_once("#line 1\n").unwrap().1.split("\nvoid o_unset(){").next().unwrap().split_whitespace().collect::<Vec<_>>().join(" ") }
    #[test]
    fn names() {
        for n in ["a", "texture", "u[0].sample", "s.xy", "gl_Position", "m_u[2]", "_u", "xyzwx"] { assert_eq!(back(&there(n)), n); }
        assert_eq!(there("light[1].colour"), "_ulight[1]._ucolour");
    }
    #[test]
    fn old() {
        assert_eq!(body("precision mediump float; varying highp vec2 uv; uniform sampler2D texture; void main() { gl_FragColor = texture2D(texture, uv.st) * 2.; }", true), "in vec2 _uuv ; uniform sampler2D _utexture ; void main ( ) { o_colour = texture ( _utexture , _uuv . st ) * 2.0 ; }");
        // names that only later versions have, and functions of the same name
        assert_eq!(body("float round(float sample) { return floor(sample + .5); }", true), "float _uround ( float _usample ) { return floor ( _usample + 0.5 ) ; }");
        assert_eq!(body("invariant gl_Position; invariant varying vec4 k; attribute vec4 p;", false), "invariant gl_Position; out vec4 _uk ; in vec4 p ;");
        assert_eq!(write("uniform samplerExternalOES a, tex;", true, 1).1, ["a", "tex"]);
        // nobody sets `b`
        assert!(write("varying vec2 one, two; void main() { one = vec2(1.); }", false, 1).0.contains("void o_unset(){_utwo=vec2(0);}"));
    }
    #[test]
    fn new() {
        assert_eq!(body("#version 300 es\nlayout(std140) uniform Block { highp vec4 step; }; void main() { for (int i = 0; i < 3; i++) step(0., 1.); while (true) {} }", false), "layout ( std140 ) uniform _uBlock { vec4 _ustep ; } ; void main ( ) { for ( int _ui = 0 ; (_ui < 3 )&&true ; _ui ++ ) step ( 0.0 , 1.0 ) ; while ( (true )&&true ) { } }");
        assert!(write("#version 300 es\nvoid main() { x(\n#error no\n); }", true, 1).0.contains("#line 3\n#error #error no"));
    }
}
