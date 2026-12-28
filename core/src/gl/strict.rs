//! A driver that has only the "core profile" of the big OpenGL, 4.1 or later, and nothing of OpenGL ES: that is macOS. What is missing there is made up for
//! here, before the functions of host.rs take over:
//! - pointers to vertices and indices in the memory of the application: each draw call copies what it looks at into a buffer (`feed`)
//! - the vertex array object 0, which is one of ours
//! - formats for brightness and alpha: one or two channels, and the texture says where they belong (`Look`)
//! - ETC2, small formats to draw into, a restart index that needs no number, lines wider than one, and other small things
//! - shaders in the language of OpenGL ES (glsl.rs)
use super::super::glsl;
use super::*;

/// A buffer that is written from front to back; when it is full there is a new one of the same name
#[derive(Default)]
struct Stream { buf: u32, size: usize, at: usize }
impl Stream {
    /// `n` bytes, not before `least`: `fill` writes them. Where they are. The buffer stays bound to `t`.
    fn put(&mut self, d: &Card, t: u32, n: usize, least: usize, fill: impl Fn(*mut u8)) -> usize {
        if self.buf == 0 { d.glGenBuffers(1, &mut self.buf); }
        d.glBindBuffer(t, self.buf);
        let up = |v: usize| (v + 15) & !15;
        let mut at = up(self.at.max(least));
        if at + n > self.size { at = up(least); self.size = self.size.max(1 << 20).max((at + n).next_power_of_two()); d.glBufferData(t, self.size as isize, std::ptr::null(), 0x88e0); }
        self.at = at + n;
        // written, nobody needs what was there, and nobody looks at it yet
        let p = d.glMapBufferRange(t, at as isize, n as isize, 0x26);
        if p.is_null() { let mut v = vec![0u8; n]; fill(v.as_mut_ptr()); d.glBufferSubData(t, at as isize, n as isize, v.as_ptr()); } else { fill(p); d.glUnmapBuffer(t); }
        at
    }
}
/// What is at places of a framebuffer object: colours there are, where drawing goes and what is read as the application has said it
struct Places { there: u8, to: Vec<u32>, from: u32 }
impl Default for Places { fn default() -> Places { Places { there: 0, to: vec![0x8ce0], from: 0x8ce0 } } }
/// What a context has besides what the driver knows of it
#[derive(Default)]
pub struct Strict { /* the vertex array object that stands for 0 */ zero: u32, /* as the application calls the one that is bound, and its contents */ vao: u32, cur: Box<Vao>, rest: HashMap<u32, Box<Vao>>, /* attributes that are on and point into memory */ far: u16, arr: u32, restart: bool, line: f32, vs: Stream, is: Stream, fbs: HashMap<u32, Places> }
impl Strict {
    /// The context is the current one.
    pub fn new(d: &Card) -> Strict { let mut s = Strict { line: 1., ..Default::default() }; d.glGenVertexArrays(1, &mut s.zero); d.glBindVertexArray(s.zero); s }
    fn seen(&mut self) { self.far = self.cur.at.iter().enumerate().filter(|(_, a)| a.on && a.buf == 0).fold(0, |m, (k, _)| m | 1 << k); }
}
fn st(c: &mut Context) -> &mut Strict { c.gpu.as_mut().unwrap().strict.as_mut().unwrap() }
/// How a texture looks at its channels: whether it is brightness (1), alpha (2) or both (3), and what the application has said about it
#[derive(Clone, Copy)]
pub struct Look { kind: u8, own: [u32; 4] }
const PLAIN_LOOK: Look = Look { kind: 0, own: [0x1903, 0x1904, 0x1905, 0x1906] };
impl Look {
    fn real(&self, k: usize) -> u32 { let e = self.own[k]; if self.kind == 0 || !(0x1903..=0x1906).contains(&e) { return e; } [[0x1903, 0x1903, 0x1903, 1], [0, 0, 0, 0x1903], [0x1903, 0x1903, 0x1903, 0x1904]][self.kind as usize - 1][(e - 0x1903) as usize] }
    fn all(&self) -> [u32; 4] { std::array::from_fn(|k| self.real(k)) }
}

/// Names that no driver gives to anybody else: applications for OpenGL ES 2 may use numbers that they have made up, and those are small. `own`: only what contexts do not share
pub fn reserve(d: &Card, own: bool) { let mut n = [0u32; 1024]; let n = n.as_mut_ptr(); if own { d.glGenFramebuffers(1024, n); } else { d.glGenTextures(1024, n); d.glGenBuffers(1024, n); d.glGenRenderbuffers(1024, n); } }
/// Is a framebuffer object without colours an error until somebody says that there are none?
pub fn lone(d: &Card) -> bool {
    if std::env::var("TINYDROID_GL").is_ok_and(|v| v.split(',').any(|x| x == "lone")) { return true; }
    let (mut f, mut r) = (0, 0);
    d.glGenFramebuffers(1, &mut f); d.glBindFramebuffer(0x8d40, f);
    d.glGenRenderbuffers(1, &mut r); d.glBindRenderbuffer(0x8d41, r); d.glRenderbufferStorage(0x8d41, 0x81a6, 16, 16);
    d.glFramebufferRenderbuffer(0x8d40, 0x8d00, 0x8d41, r);
    let bad = d.glCheckFramebufferStatus(0x8d40) != 0x8cd5;
    d.glBindFramebuffer(0x8d40, 0); d.glDeleteFramebuffers(1, &f); d.glDeleteRenderbuffers(1, &r);
    bad
}
/// Functions that came after 4.1, and the extension that has them all the same. A driver may have an address for a name and nothing behind it.
const LATER: &[(&str, &str)] = &[("glTexStorage2D", "GL_ARB_texture_storage"), ("glTexStorage3D", "GL_ARB_texture_storage"), ("glInvalidateFramebuffer", ""), ("glInvalidateSubFramebuffer", ""), ("glGetInternalformativ", "GL_ARB_internalformat_query"), ("glDispatchCompute", ""), ("glDispatchComputeIndirect", ""), ("glFramebufferParameteri", ""), ("glGetFramebufferParameteriv", ""), ("glGetProgramInterfaceiv", ""), ("glGetProgramResourceIndex", ""), ("glGetProgramResourceName", ""), ("glGetProgramResourceiv", ""), ("glGetProgramResourceLocation", ""), ("glBindImageTexture", ""), ("glMemoryBarrier", ""), ("glMemoryBarrierByRegion", ""), ("glTexStorage2DMultisample", ""), ("glTexStorage3DMultisample", ""), ("glBindVertexBuffer", ""), ("glVertexAttribFormat", ""), ("glVertexAttribIFormat", ""), ("glVertexAttribBinding", ""), ("glVertexBindingDivisor", ""), ("glCopyImageSubData", ""), ("glTexBufferRange", ""), ("glReadnPixels", ""), ("glGetnUniformfv", ""), ("glGetnUniformiv", ""), ("glGetnUniformuiv", ""), ("glPrimitiveBoundingBox", ""), ("glBlendBarrier", ""), ("glBufferStorageEXT", ""), ("glDrawArraysInstancedBaseInstanceEXT", ""), ("glDrawElementsInstancedBaseInstanceEXT", ""), ("glDrawElementsInstancedBaseVertexBaseInstanceEXT", ""), ("glGetGraphicsResetStatus", ""), ("glFramebufferTexture2DMultisampleEXT", ""), ("glRenderbufferStorageMultisampleEXT", "")];
pub fn missing(n: &str, has: &dyn Fn(&str) -> bool) -> bool { LATER.iter().any(|l| l.0 == n && (l.1.is_empty() || !has(l.1))) }
/// The function as host.rs has it
fn next(c: &mut Context, a: &A) -> u64 { let d = card(); match d.f[d.k].then { Some(f) => f(c, a), None => pass(c, a) } }
fn copy(a: &A) -> A { A { i: a.i, f: a.f } }

// ---- vertices ----
/// How many bytes an attribute takes
fn bytes(a: &Attrib) -> usize { let n = a.n as usize; match a.ty { 0x1400 | 0x1401 => n, 0x1402 | 0x1403 | 0x140b => n * 2, 0x8368 | 0x8d9f => 4, _ => n * 4 } }
fn point(c: &mut Context, a: &A, int: bool) -> u64 {
    let (k, n, ty, norm, stride, p) = if int { (a.u(0), a.n(1), a.u(2), false, a.n(3), a.p(4)) } else { (a.u(0), a.n(1), a.u(2), a.z(3), a.n(4), a.p(5)) };
    if k as usize >= ATTRS || !(1..=4).contains(&n) || stride < 0 { return c.fail(INVALID_VALUE); }
    let ty = if ty == 0x8d61 { 0x140b } else { ty };
    let s = st(c);
    let at = &mut s.cur.at[k as usize];
    *at = Attrib { n: n as u8, ty, norm, int, stride: stride as u32, ptr: p, buf: s.arr, ..*at };
    let far = s.arr == 0;
    s.seen();
    // where it is in the end is said when somebody draws
    if far { return 0; }
    let mut b = copy(a);
    b.i[2] = ty as u64;
    pass(c, &b)
}
fn on(c: &mut Context, a: &A, on: bool) -> u64 { if a.u(0) as usize >= ATTRS { return c.fail(INVALID_VALUE); } let s = st(c); s.cur.at[a.u(0) as usize].on = on; s.seen(); pass(c, a) }
/// Copy the vertices from `lo` to `hi`, and of attributes that count instances as many as there are, to where the card can see them. Attributes that point nowhere are off
/// until the draw call is done: which ones.
fn feed(c: &mut Context, lo: i64, hi: i64, many: i64) -> u16 {
    let (s, d) = (st(c), card());
    if s.far == 0 { return 0; }
    // from, to, which attribute, how far it is to the first vertex that is used
    let mut l: Vec<(usize, usize, usize, usize)> = Vec::with_capacity(4);
    let mut off = 0u16;
    for k in (0..ATTRS).filter(|k| s.far >> k & 1 != 0) {
        let a = &s.cur.at[k];
        let z = bytes(a);
        let step = if a.stride > 0 { a.stride as usize } else { z };
        let (f, t) = if a.div > 0 { (0, (many - 1).max(0) / a.div as i64) } else { (lo, hi) };
        if a.ptr < 4096 || f < 0 || t < f { off |= 1 << k; d.glDisableVertexAttribArray(k as u32); continue; }
        let p = a.ptr as usize;
        l.push((p + f as usize * step, p + t as usize * step + z, k, f as usize * step));
    }
    if l.is_empty() { return off; }
    l.sort_unstable();
    // attributes that lie among each other are one piece. Its place in the buffer: as the original lies, by 16
    let mut pieces: Vec<(usize, usize, usize)> = Vec::with_capacity(4);
    let mut n = 0;
    for (a, e, ..) in &l { match pieces.last_mut() { Some(p) if *a <= p.1 => { let more = e.saturating_sub(p.1); p.1 += more; n += more; } _ => { n = (n + 15) & !15 | a & 15; pieces.push((*a, *e, n)); n += e - a; } } }
    let least = l.iter().map(|x| x.3).max().unwrap_or(0);
    let at = s.vs.put(d, 0x8892, n, least, |o| for (a, e, t) in &pieces { unsafe { std::ptr::copy_nonoverlapping(*a as *const u8, o.add(*t), e - a); } });
    for (a, _, k, skip) in l {
        let p = pieces.iter().rev().find(|p| p.0 <= a).unwrap();
        let (v, o) = (&s.cur.at[k], (at + p.2 + a - p.0 - skip) as *const u8);
        if v.int { d.glVertexAttribIPointer(k as u32, v.n as i32, v.ty, v.stride as i32, o); } else { d.glVertexAttribPointer(k as u32, v.n as i32, v.ty, v.norm as u8, v.stride as i32, o); }
    }
    d.glBindBuffer(0x8892, s.arr);
    off
}
fn back_on(off: u16) { for k in (0..ATTRS).filter(|k| off >> k & 1 != 0) { card().glEnableVertexAttribArray(k as u32); } }
fn arrays(c: &mut Context, a: &A, many: i64) -> u64 {
    let (first, n) = (a.n(1) as i64, a.n(2) as i64);
    let off = if n > 0 && many > 0 { feed(c, first, first + n - 1, many) } else { 0 };
    let r = drawn(c, a);
    back_on(off);
    r
}
/// The smallest and the largest index
fn span(p: *const u8, z: usize, n: usize, skip: bool) -> (i64, i64) {
    fn go<X: Copy + Into<u32>>(p: *const X, n: usize, no: Option<u32>) -> (i64, i64) { let (mut lo, mut hi) = (u32::MAX, 0); for k in 0..n { let v: u32 = unsafe { p.add(k).read_unaligned() }.into(); if Some(v) == no { continue; } lo = lo.min(v); hi = hi.max(v); } if lo > hi { (0, -1) } else { (lo as i64, hi as i64) } }
    match z { 1 => go(p, n, skip.then_some(255)), 2 => go(p as *const u16, n, skip.then_some(0xffff)), _ => go(p as *const u32, n, skip.then_some(u32::MAX)) }
}
/// Where the arguments are: how many, what kind of numbers and where, then instances and what is added to each index; 0: there is none
fn elements(c: &mut Context, a: &A, n: usize, many: usize, base: usize) -> u64 {
    let (count, p) = (a.n(n), a.p(n + 2));
    let z = match a.u(n + 1) { 0x1401 => 1, 0x1403 => 2, 0x1405 => 4, _ => return c.fail(INVALID_ENUM) };
    if count <= 0 { return drawn(c, a); }
    let (d, mut b, mut off) = (card(), copy(a), 0);
    let size = count as usize * z;
    let s = st(c);
    let (near, again) = (s.cur.elem == 0, s.restart);
    if near && p < 4096 { return c.fail(INVALID_OPERATION); }
    if s.far != 0 {
        let q = if near { p as usize as *const u8 } else { d.glMapBufferRange(0x8893, p as isize, size as isize, 1) as *const u8 };
        if q.is_null() { return c.fail(INVALID_OPERATION); }
        let (lo, hi) = span(q, z, count as usize, again);
        if !near { d.glUnmapBuffer(0x8893); }
        let add = if base > 0 { a.n(base) as i64 } else { 0 };
        off = feed(c, lo + add, hi + add, if many > 0 { a.n(many) as i64 } else { 1 });
    }
    // it stays bound: while the application has nothing there, nobody can tell
    if near { b.i[n + 2] = st(c).is.put(d, 0x8893, size, 0, |o| unsafe { std::ptr::copy_nonoverlapping(p as usize as *const u8, o, size) }) as u64; }
    // only for this moment: Intel's driver restarts at vertices of that number, too, when there are no indices
    if again { d.glEnable(0x8f9d); d.restart_at(if z == 4 { u32::MAX } else { (1 << (z * 8)) - 1 }); }
    let r = drawn(c, &b);
    if again { d.glDisable(0x8f9d); }
    back_on(off);
    r
}
/// Several draw calls in one. What one takes: the function, and its arguments for the call `k`
fn several(c: &mut Context, n: i32, f: &str, one: &dyn Fn(usize) -> [u64; 4]) -> u64 { let Some(k) = api::find(f) else { return 0 }; for i in 0..n.max(0) as usize { let mut a = A::default(); a.i[..4].copy_from_slice(&one(i)); call(c, k, &a); } 0 }
fn vertex(c: &mut Context, a: &A, how: u8) -> u64 {
    let k = a.u(0) as usize;
    if k >= ATTRS { return c.fail(INVALID_VALUE); }
    let v = &st(c).cur.at[k];
    let n = match a.u(1) { 0x8622 => v.on as u32, 0x8623 => v.n as u32, 0x8624 => v.stride, 0x8625 => v.ty, 0x886a => v.norm as u32, 0x889f => v.buf, 0x88fd => v.int as u32, 0x88fe => v.div, _ => return pass(c, a) };
    w32(a.p(2), 0, if how == b'f' { (n as f32).to_bits() } else { n });
    0
}
fn bind(c: &mut Context, n: u32) {
    let s = st(c);
    if n != s.vao { let new = s.rest.remove(&n).unwrap_or_default(); let old = std::mem::replace(&mut s.cur, new); s.rest.insert(s.vao, old); s.vao = n; s.seen(); }
    card().glBindVertexArray(if n == 0 { s.zero } else { n });
}

// ---- pictures ----
fn older(f: u32) -> u8 { match f { 0x1909 | 0x8040 | 0x881e | 0x8818 => 1, 0x1906 | 0x803c | 0x881c | 0x8816 => 2, 0x190a | 0x8045 | 0x881f | 0x8819 => 3, _ => 0 } }
/// Formats for a driver that has no brightness, no alpha alone, and draws into few of the small ones
fn modern(i: u32, t: u32) -> u32 {
    let two = older(i) == 3;
    match (older(i) > 0, i, t) {
        (true, 0x881c..=0x881f, _) | (true, _, 0x140b | 0x8d61) => if two { 0x822f } else { 0x822d },
        (true, 0x8816..=0x8819, _) | (true, _, 0x1406) => if two { 0x8230 } else { 0x822e },
        (true, ..) => if two { 0x822b } else { 0x8229 },
        (_, 0x8d62, _) => 0x8051, (_, 0x8056 | 0x8057, _) => 0x8058, _ => i,
    }
}
fn comes(f: u32) -> u32 { match older(f) { 0 => f, 3 => 0x8227, _ => 0x1903 } }
/// As `formats` in host.rs
fn image(c: &mut Context, a: &A, i: usize, f: usize, t: usize) -> u64 {
    let mut b = copy(a);
    let ty = if t < 16 { a.u(t) } else { 0 };
    if i < 16 { b.i[i] = modern(a.u(i), ty) as u64; }
    if f < 16 { b.i[f] = comes(a.u(f)) as u64; }
    let r = formats(c, &b, i, f, t);
    if i < 16 { wear(c, a.u(0), older(a.u(i))); }
    r
}
/// The texture of the driver that is bound for this kind
fn which(c: &mut Context, t: u32) -> (u32, u32) {
    let u = c.unit;
    let n = |t: u32, e: u32| { let mut v = 0; card().glGetIntegerv(e, &mut v); (t, v as u32) };
    match t { 0x0de1 => { let n = unit(c, u)[0]; (t, truth(c, n)) } 0x8d65 => { let n = unit(c, u)[1]; (t, truth(c, n)) } 0x8513 | 0x8515..=0x851a => n(0x8513, 0x8514), 0x806f => n(t, 0x806a), _ => n(t, 0x8c1d) }
}
/// The texture that is bound has got contents of this kind.
fn wear(c: &mut Context, t: u32, kind: u8) {
    if kind == 0 && c.gpu.as_ref().unwrap().g.looks.borrow().is_empty() { return; }
    let (t, n) = which(c, t);
    let l = { let g = c.gpu.as_ref().unwrap(); let mut m = g.g.looks.borrow_mut(); let l = m.entry(n).or_insert(PLAIN_LOOK); if l.kind == kind { return; } l.kind = kind; *l };
    turn(c, t, &l);
}
fn turn(c: &mut Context, t: u32, l: &Look) { let v = l.all(); let set = |t: u32| for (k, v) in v.iter().enumerate() { card().glTexParameteri(t, 0x8e42 + k as u32, *v as i32); }; if t == 0x8d65 { aside(c, |_| { set(0x0de1); 0 }); } else { set(t); } }
/// The application says which channel is which.
fn swizzle(c: &mut Context, t: u32, e: u32, v: u32) -> u64 {
    if !matches!(v, 0 | 1 | 0x1903..=0x1906) { return c.fail(INVALID_ENUM); }
    let (t, n) = which(c, t);
    let l = { let g = c.gpu.as_ref().unwrap(); let mut m = g.g.looks.borrow_mut(); let l = m.entry(n).or_insert(PLAIN_LOOK); l.own[(e - 0x8e42) as usize] = v; *l };
    turn(c, t, &l);
    0
}
fn parameter(c: &mut Context, a: &A, how: u8) -> u64 {
    if !(0x8e42..=0x8e45).contains(&a.u(1)) { return next(c, a); }
    swizzle(c, a.u(0), a.u(1), match how { b'f' => a.f[0] as i32 as u32, b'i' => a.u(2), b'F' => f32::from_bits(r32(a.p(2), 0)) as i32 as u32, _ => r32(a.p(2), 0) })
}
fn parameter_of(c: &mut Context, a: &A, float: bool) -> u64 {
    if !(0x8e42..=0x8e45).contains(&a.u(1)) { return next(c, a); }
    let n = which(c, a.u(0)).1;
    let v = c.gpu.as_ref().unwrap().g.looks.borrow().get(&n).unwrap_or(&PLAIN_LOOK).own[(a.u(1) - 0x8e42) as usize];
    w32(a.p(2), 0, if float { (v as f32).to_bits() } else { v });
    0
}
/// Alpha out of what was drawn: a card copies only red into a texture with one channel.
fn grab(c: &mut Context, x: i32, y: i32, w: i32, h: i32, both: bool) -> Vec<u8> {
    let d = card();
    let mut v = vec![0u8; w.max(0) as usize * h.max(0) as usize * 4];
    d.plain(true, &c.pack, c.packb, false);
    d.glReadPixels(x, y, w, h, 0x1908, 0x1401, v.as_mut_ptr());
    d.plain(true, &c.pack, c.packb, true);
    v.chunks_exact(4).flat_map(|p| [p[0], p[3]].into_iter().skip(!both as usize)).collect()
}
fn grabbed(c: &mut Context, a: &A) -> u64 {
    let k = older(a.u(2));
    if k < 2 { return image(c, a, 2, 99, 99); }
    let (w, h) = (a.n(5), a.n(6));
    if w < 0 || h < 0 { return c.fail(INVALID_VALUE); }
    let px = grab(c, a.n(3), a.n(4), w, h, k == 3);
    upload(c, |_| card().glTexImage2D(a.u(0), a.n(1), modern(a.u(2), 0) as i32, w, h, 0, comes(a.u(2)), 0x1401, px.as_ptr()));
    wear(c, a.u(0), k);
    0
}
fn grabbed_part(c: &mut Context, a: &A) -> u64 {
    if c.gpu.as_ref().unwrap().g.looks.borrow().is_empty() { return next(c, a); }
    let n = which(c, a.u(0)).1;
    let k = c.gpu.as_ref().unwrap().g.looks.borrow().get(&n).map_or(0, |l| l.kind);
    if k < 2 || a.n(6) < 0 || a.n(7) < 0 { return next(c, a); }
    let px = grab(c, a.n(4), a.n(5), a.n(6), a.n(7), k == 3);
    upload(c, |_| card().glTexSubImage2D(a.u(0), a.n(1), a.n(2), a.n(3), a.n(6), a.n(7), if k == 3 { 0x8227 } else { 0x1903 }, 0x1401, px.as_ptr()));
    0
}

// ---- framebuffer objects ----
/// Something is at a place now, or nothing any more.
fn attached(c: &mut Context, a: &A, name: usize) -> u64 {
    let r = next(c, a);
    let n = if a.u(0) == 0x8ca8 { c.fr } else { c.fd };
    if !card().lone || n == 0 { return r; }
    if let k @ 0..=7 = a.u(1).wrapping_sub(0x8ce0) { let p = st(c).fbs.entry(n).or_default(); if a.u(name) != 0 { p.there |= 1 << k; } else { p.there &= !(1 << k); } }
    fit(c, n);
    r
}
/// Tell the driver of the places that are used only those where something is.
fn fit(c: &mut Context, n: u32) {
    let (d, fd, fr) = (card(), c.fd, c.fr);
    let p = st(c).fbs.entry(n).or_default();
    let there = |e: u32| if e >= 0x8ce0 && p.there >> (e - 0x8ce0 & 7) & 1 != 0 { e } else { 0 };
    if fd == n { let l: Vec<u32> = p.to.iter().map(|e| there(*e)).collect(); d.glDrawBuffers(l.len() as i32, l.as_ptr()); }
    if fr == n { d.glReadBuffer(there(p.from)); }
}

// ---- questions ----
/// Numbers that this kind of driver does not know, or knows only otherwise. None: ask it
pub fn number(c: &mut Context, e: u32) -> Option<Vec<i64>> {
    let d = card();
    if !d.core { return None; }
    let s = st(c);
    Some(match e {
        0x85b5 => vec![s.vao as i64], 0x8894 => vec![s.arr as i64], 0x8895 => vec![s.cur.elem as i64], 0x8d69 => vec![s.restart as i64], 0x0b21 => vec![s.line as i64], 0x8192 => vec![0x1100], 0x8d6b => vec![0xffff_ffff],
        // sizes of points
        0x846d => { let mut v = [0i32; 2]; d.glGetIntegerv(0x0b12, v.as_mut_ptr()); v.iter().map(|v| *v as i64).collect() }
        // how many bits there are for red, green, blue, alpha, depth, stencil
        0x0d52..=0x0d57 if c.fd == 0 => { let q = surf(c.draw.as_ref()?); vec![match e { 0x0d55 => q.f.alpha() as i64 * 8, 0x0d56 => q.z as i64 * 24, 0x0d57 => q.st as i64 * 8, _ => 8 }] }
        0x0d52..=0x0d57 => { let at = [0x8ce0, 0x8ce0, 0x8ce0, 0x8ce0, 0x8d00, 0x8d20][(e - 0x0d52) as usize]; let (mut k, mut v) = (0, 0); d.glGetFramebufferAttachmentParameteriv(0x8ca9, at, 0x8cd0, &mut k); if k != 0 { d.glGetFramebufferAttachmentParameteriv(0x8ca9, at, 0x8212 + e - 0x0d52, &mut v); } vec![v as i64] }
        _ => return None,
    })
}

// ---- names ----
unsafe fn text(p: u64) -> Option<String> { if p < 4096 { None } else { Some(CStr::from_ptr(p as usize as *const c_char).to_string_lossy().into_owned()) } }
/// A name among the arguments, as the driver knows it
fn named(c: &mut Context, a: &A, k: usize) -> u64 {
    let Some(n) = (unsafe { text(a.p(k)) }).and_then(|n| CString::new(glsl::there(&n)).ok()) else { return pass(c, a) };
    let mut b = copy(a);
    b.i[k] = n.as_ptr() as usize as u64;
    pass(c, &b)
}
/// The same for several: how many, and where they are
fn names_(c: &mut Context, a: &A, n: usize, k: usize) -> u64 {
    let l: Vec<CString> = (0..a.n(n).max(0) as usize).map(|i| { let p = r32(a.p(k), i * 2) as u64 | (r32(a.p(k), i * 2 + 1) as u64) << 32; CString::new(glsl::there(&unsafe { text(p) }.unwrap_or_default())).unwrap_or_default() }).collect();
    let p: Vec<*const c_char> = l.iter().map(|n| n.as_ptr()).collect();
    let mut b = copy(a);
    b.i[k] = p.as_ptr() as usize as u64;
    pass(c, &b)
}
/// The driver writes a name: how much room there is, where its length and where the name goes
fn told_name(c: &mut Context, a: &A, max: usize, len: usize, to: usize) -> u64 {
    let (mut v, mut n) = (vec![0u8; 1024], 0i32);
    let mut b = copy(a);
    (b.i[max], b.i[len], b.i[to]) = (1024, &mut n as *mut i32 as usize as u64, v.as_mut_ptr() as usize as u64);
    let r = pass(c, &b);
    let n = v.iter().position(|c| *c == 0).unwrap_or(0);
    if n > 0 { api::give(&glsl::back(&String::from_utf8_lossy(&v[..n])), a.n(max), a.p(len), a.p(to)); }
    r
}
fn conservative(c: &mut Context, a: &A) -> u64 { let mut b = copy(a); if a.u(0) == 0x8d6a { b.i[0] = 0x8c2f; } pass(c, &b) }
fn enable(c: &mut Context, a: &A, on: bool) -> u64 { if a.u(0) == 0x8d69 { st(c).restart = on; return 0; } pass(c, a) }

/// What comes before the functions of host.rs
pub static ALL: &[Named] = &[
    ("glVertexAttribPointer", |c, a| point(c, a, false)), ("glVertexAttribIPointer", |c, a| point(c, a, true)), ("glEnableVertexAttribArray", |c, a| on(c, a, true)), ("glDisableVertexAttribArray", |c, a| on(c, a, false)),
    ("glVertexAttribDivisor", |c, a| { if let Some(v) = st(c).cur.at.get_mut(a.u(0) as usize) { v.div = a.u(1); } pass(c, a) }),
    ("glGetVertexAttribiv", |c, a| vertex(c, a, b'i')), ("glGetVertexAttribIiv", |c, a| vertex(c, a, b'i')), ("glGetVertexAttribIuiv", |c, a| vertex(c, a, b'i')), ("glGetVertexAttribfv", |c, a| vertex(c, a, b'f')),
    ("glGetVertexAttribPointerv", |c, a| { let p = st(c).cur.at.get(a.u(0) as usize).map_or(0, |v| v.ptr); w32(a.p(2), 0, p as u32); w32(a.p(2), 1, (p >> 32) as u32); 0 }),
    ("glBindVertexArray", |c, a| { bind(c, a.u(0)); 0 }), ("glDeleteVertexArrays", |c, a| { for n in names(a.p(1), a.n(0)) { if n == 0 { continue; } if st(c).vao == n { bind(c, 0); } st(c).rest.remove(&n); } pass(c, a) }),
    ("glBindBuffer", |c, a| { let s = st(c); match a.u(0) { 0x8892 => s.arr = a.u(1), 0x8893 => s.cur.elem = a.u(1), _ => {} } next(c, a) }),
    ("glDeleteBuffers", |c, a| { let s = st(c); for n in names(a.p(1), a.n(0)) { if n == 0 { continue; } if s.arr == n { s.arr = 0; } if s.cur.elem == n { s.cur.elem = 0; } for v in s.cur.at.iter_mut().filter(|v| v.buf == n) { v.buf = 0; v.ptr = 0; } } s.seen(); next(c, a) }),
    ("glDrawArrays", |c, a| arrays(c, a, 1)), ("glDrawArraysInstanced", |c, a| arrays(c, a, a.n(3) as i64)),
    ("glDrawElements", |c, a| elements(c, a, 1, 0, 0)), ("glDrawRangeElements", |c, a| elements(c, a, 3, 0, 0)), ("glDrawElementsInstanced", |c, a| elements(c, a, 1, 4, 0)), ("glDrawElementsBaseVertex", |c, a| elements(c, a, 1, 0, 4)), ("glDrawRangeElementsBaseVertex", |c, a| elements(c, a, 3, 0, 6)), ("glDrawElementsInstancedBaseVertex", |c, a| elements(c, a, 1, 4, 5)),
    ("glMultiDrawArraysEXT", |c, a| several(c, a.n(3), "glDrawArrays", &|k| [a.i[0], r32(a.p(1), k) as u64, r32(a.p(2), k) as u64, 0])), ("glMultiDrawElementsEXT", |c, a| several(c, a.n(4), "glDrawElements", &|k| [a.i[0], r32(a.p(1), k) as u64, a.i[2], r32(a.p(3), k * 2) as u64 | (r32(a.p(3), k * 2 + 1) as u64) << 32])),
    ("glEnable", |c, a| enable(c, a, true)), ("glDisable", |c, a| enable(c, a, false)), ("glIsEnabled", |c, a| if a.u(0) == 0x8d69 { st(c).restart as u64 } else { pass(c, a) }),
    // there are no wider ones, and asking for them is an error
    ("glLineWidth", |c, a| { if !(a.f[0] > 0.) { return c.fail(INVALID_VALUE); } st(c).line = a.f[0]; 0 }), ("glHint", |c, a| if a.u(0) == 0x8192 { 0 } else { pass(c, a) }),
    ("glBeginQuery", conservative), ("glEndQuery", conservative), ("glGetQueryiv", conservative),
    ("glTexImage2D", |c, a| image(c, a, 2, 6, 7)), ("glTexImage3D", |c, a| image(c, a, 2, 7, 8)), ("glTexSubImage2D", |c, a| image(c, a, 99, 6, 7)), ("glTexSubImage3D", |c, a| image(c, a, 99, 8, 9)), ("glTexStorage2D", |c, a| image(c, a, 2, 99, 99)), ("glTexStorage3D", |c, a| image(c, a, 2, 99, 99)),
    ("glCompressedTexImage2D", |c, a| { let r = next(c, a); wear(c, a.u(0), 0); r }), ("glCopyTexImage2D", grabbed), ("glCopyTexSubImage2D", grabbed_part),
    ("glRenderbufferStorage", |c, a| { let mut b = copy(a); b.i[1] = modern(a.u(1), 0) as u64; pass(c, &b) }), ("glRenderbufferStorageMultisample", |c, a| { let mut b = copy(a); b.i[2] = modern(a.u(2), 0) as u64; pass(c, &b) }),
    ("glTexParameteri", |c, a| parameter(c, a, b'i')), ("glTexParameterf", |c, a| parameter(c, a, b'f')), ("glTexParameteriv", |c, a| parameter(c, a, b'I')), ("glTexParameterfv", |c, a| parameter(c, a, b'F')), ("glGetTexParameteriv", |c, a| parameter_of(c, a, false)), ("glGetTexParameterfv", |c, a| parameter_of(c, a, true)),
    ("glDeleteTextures", |c, a| { for n in names(a.p(1), a.n(0)) { c.gpu.as_ref().unwrap().g.looks.borrow_mut().remove(&n); } next(c, a) }),
    ("glFramebufferTexture2D", |c, a| attached(c, a, 3)), ("glFramebufferRenderbuffer", |c, a| attached(c, a, 3)), ("glFramebufferTextureLayer", |c, a| attached(c, a, 2)),
    ("glDeleteFramebuffers", |c, a| { for n in names(a.p(1), a.n(0)) { st(c).fbs.remove(&n); } next(c, a) }),
    ("glDrawBuffers", |c, a| { if c.fd == 0 || !card().lone { return next(c, a); } let (n, l) = (c.fd, names(a.p(1), a.n(0))); st(c).fbs.entry(n).or_default().to = l; fit(c, n); 0 }),
    ("glReadBuffer", |c, a| { if c.fr == 0 || !card().lone { return next(c, a); } let n = c.fr; st(c).fbs.entry(n).or_default().from = a.u(0); fit(c, n); 0 }),
    ("glInvalidateFramebuffer", |_, _| 0), ("glInvalidateSubFramebuffer", |_, _| 0), ("glGetGraphicsResetStatus", |_, _| 0),
    ("glGetInternalformativ", |c, a| { let d = card(); if d.f[d.k].at != 0 { let mut b = copy(a); b.i[1] = modern(a.u(1), 0) as u64; return pass(c, &b); } w32(a.p(4), 0, match a.u(2) { 0x9380 => 1, 0x80a9 => 4, _ => return 0 }); 0 }),
    ("glBindAttribLocation", |c, a| named(c, a, 2)), ("glGetAttribLocation", |c, a| named(c, a, 1)), ("glGetUniformLocation", |c, a| named(c, a, 1)), ("glGetFragDataLocation", |c, a| named(c, a, 1)), ("glGetUniformBlockIndex", |c, a| named(c, a, 1)),
    ("glGetUniformIndices", |c, a| names_(c, a, 1, 2)), ("glTransformFeedbackVaryings", |c, a| names_(c, a, 1, 2)),
    ("glGetActiveAttrib", |c, a| told_name(c, a, 2, 3, 6)), ("glGetTransformFeedbackVarying", |c, a| told_name(c, a, 2, 3, 6)), ("glGetActiveUniformBlockName", |c, a| told_name(c, a, 2, 3, 4)),
    ("glGetActiveUniform", |c, a| { let r = told_name(c, a, 2, 3, 6); video_name(c, a); r }),
    ("glDeleteShader", |c, a| { { let mut s = c.gpu.as_ref().unwrap().g.sh.borrow_mut(); if s.get(&a.u(0)).is_some_and(|s| s.1.is_empty()) { s.remove(&a.u(0)); } } pass(c, a) }),
];
