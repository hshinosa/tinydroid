// Parts follow HarfBuzz (Old MIT licence), see NOTICE
//! Apple's table morx, which has in fonts of macOS the place of GSUB: machines that go through the glyphs of a text and
//! change them. The emoji font of macOS has nothing else, and neither have some of its fonts for other scripts.
//! What Apple's description leaves open (what happens at the end of a text, what follows an insertion) is as HarfBuzz has settled it.
use super::font::{u16b, u32b, Font};
use super::layout::{merge, Glyph, BASE, CHANGED};

/// A glyph that has been taken out. It stays until all is done, because the machines know what to do about it.
const GONE: u16 = 0xffff;

/// One part of the table, from behind its three first numbers up to its end: beyond that there are zeros
struct Part<'a> { d: &'a [u8], at: usize, end: usize, ng: u16, /* a broken font could stand still for ever, or grow */ left: usize, most: usize }
/// What a machine does with a glyph: the state after it, what to do, and two numbers more
struct Step { next: usize, flags: u16, a: u16, b: u16 }
/// How a glyph is replaced, inserted, ... is up to each kind; what they share is this
struct Machine { classes: usize, class: usize, states: usize, steps: usize, size: usize }

impl Part<'_> {
    fn u(&self, o: usize) -> usize { let o = self.at.saturating_add(o); if o >= self.end { 0 } else { u16b(self.d, o) as usize } }
    fn long(&self, o: usize) -> usize { let o = self.at.saturating_add(o); if o >= self.end { 0 } else { u32b(self.d, o) as usize } }
    /// What a table of values has for a glyph
    fn value(&self, o: usize, g: u16) -> Option<u16> {
        if g == GONE { return None; }
        let (kind, a, b) = (self.u(o), self.u(o + 2), self.u(o + 4));
        let k = g as usize;
        let v = match kind {
            0 if g < self.ng => o + 2 + k * 2,
            2 | 4 | 6 => {
                // pieces, or single glyphs, in order: each piece begins with its last glyph
                let (mut lo, mut hi) = (0, b);
                loop {
                    if lo >= hi { return None; }
                    let m = (lo + hi) / 2;
                    let r = o + 12 + m * a;
                    let (last, first) = (self.u(r), if kind == 6 { self.u(r) } else { self.u(r + 2) });
                    if k > last { lo = m + 1; } else if k < first { hi = m; } else { break match kind { 2 => r + 4, 6 => r + 2, _ => o + self.u(r + 4) + (k - first) * 2 }; }
                }
            }
            8 if k >= a && k - a < b => o + 6 + (k - a) * 2,
            10 if k >= b && k - b < self.u(o + 6) => return match a { 1 => Some(self.u(o + 7 + (k - b)) as u16 & 255), 2 => Some(self.u(o + 8 + (k - b) * 2) as u16), 4 => Some(self.long(o + 8 + (k - b) * 4) as u16), _ => None },
            _ => return None,
        };
        (self.at + v + 2 <= self.end).then(|| self.u(v) as u16)
    }
    fn machine(&self, size: usize) -> Option<Machine> { let m = Machine { classes: self.long(0), class: self.long(4), states: self.long(8), steps: self.long(12), size }; let len = self.end - self.at; (m.classes >= 4 && m.classes < 1 << 16 && m.class < len && m.states < len && m.steps < len).then_some(m) }
    fn step(&self, m: &Machine, state: usize, g: Option<u16>) -> Step {
        let c = match g { None => 0, Some(GONE) => 2, Some(g) => self.value(m.class, g).map_or(1, |c| c as usize) };
        let c = if c < m.classes { c } else { 1 };
        let e = m.steps + self.u(m.states.saturating_add((state * 2).saturating_mul(m.classes)).saturating_add(c * 2)) * m.size;
        Step { next: self.u(e), flags: self.u(e + 2) as u16, a: self.u(e + 4) as u16, b: self.u(e + 6) as u16 }
    }
    /// Takes a machine through the text. `act` gets the glyphs, the place, which may be the end, and what is to be done, and says where it goes on.
    fn drive(&mut self, m: &Machine, v: &mut Vec<Glyph>, act: &mut dyn FnMut(&Self, &mut Vec<Glyph>, usize, &Step) -> usize) {
        let (mut i, mut state) = (0, 0);
        loop {
            let s = self.step(m, state, v.get(i).map(|g| g.g));
            i = act(self, v, i, &s);
            state = s.next;
            if i >= v.len() || v.len() > self.most { return; }
            // the place may stay, for some time
            if s.flags & 0x4000 == 0 { i += 1; } else if self.left == 0 { return; } else { self.left -= 1; }
        }
    }
    fn order(&mut self, v: &mut Vec<Glyph>) {
        let Some(m) = self.machine(4) else { return };
        let (mut start, mut end) = (0, 0);
        self.drive(&m, v, &mut |_, v, i, s| {
            if s.flags & 0x8000 != 0 { start = i; }
            if s.flags & 0x2000 != 0 { end = (i + 1).min(v.len()); }
            // how many glyphs of the beginning go to the end and the other way round; 3: two, and they change places
            let (l, r) = match s.flags & 15 { 0 => return i, 1 => (1, 0), 2 => (0, 1), 3 => (1, 1), 4 => (2, 0), 5 => (3, 0), 6 => (0, 2), 7 => (0, 3), 8 => (1, 2), 9 => (1, 3), 10 => (2, 1), 11 => (3, 1), 12 => (2, 2), 13 => (3, 2), 14 => (2, 3), _ => (3, 3) };
            let (a, b) = (l.min(2), r.min(2));
            if start >= end || end - start < a + b || end - start > 64 { return i; }
            let to = end.max((i + 1).min(v.len()));
            merge(v, start, to);
            let old = v[start..end].to_vec();
            let n = old.len();
            let (head, tail) = (&old[..a], &old[n - b..]);
            let mut new = Vec::with_capacity(n);
            if r == 3 { new.extend(tail.iter().rev()); } else { new.extend(tail); }
            new.extend(&old[a..n - b]);
            if l == 3 { new.extend(head.iter().rev()); } else { new.extend(head); }
            v[start..end].copy_from_slice(&new);
            i
        });
    }
    fn context(&mut self, v: &mut Vec<Glyph>) {
        let Some(m) = self.machine(8) else { return };
        let tables = self.long(16);
        let mut mark = None;
        self.drive(&m, v, &mut |p, v, i, s| {
            // at the end nothing happens unless a glyph was marked
            if i == v.len() && mark.is_none() || v.is_empty() { return i; }
            for (k, at) in [(s.a, mark.unwrap_or(0)), (s.b, i)] {
                if k == 0xffff { continue; }
                let at: usize = at.min(v.len() - 1);
                if let Some(g) = p.value(tables.saturating_add(p.long(tables.saturating_add(k as usize * 4))), v[at].g) { put(&mut v[at], g); }
            }
            if s.flags & 0x8000 != 0 { mark = Some(i); }
            i
        });
    }
    fn join(&mut self, v: &mut Vec<Glyph>) {
        let Some(m) = self.machine(6) else { return };
        let (acts, parts, ligs) = (self.long(16), self.long(20), self.long(24));
        let mut on: Vec<usize> = vec![];
        self.drive(&m, v, &mut |p, v, i, s| {
            if s.flags & 0x8000 != 0 { if on.last() != Some(&i) { on.push(i); } if on.len() > 64 { on.remove(0); } }
            if s.flags & 0x2000 == 0 || on.is_empty() || i >= v.len() { return i; }
            let (mut k, mut sum, mut at) = (s.a as usize, 0usize, on.len());
            loop {
                if at == 0 { on.clear(); return i; }
                at -= 1;
                let act = p.long(acts.saturating_add(k * 4)) as u32;
                // a number of 30 bits, with its sign
                let part = v[on[at]].g as i64 + ((act << 2) as i32 >> 2) as i64;
                if part >= 0 { sum += p.u(parts.saturating_add((part as usize).saturating_mul(2))); }
                if act & 0xc000_0000 != 0 {
                    put(&mut v[on[at]], p.u(ligs.saturating_add(sum * 2)) as u16);
                    let last = (*on.last().unwrap()).min(v.len() - 1);
                    for q in on.drain(at + 1..) { put(&mut v[q], GONE); }
                    merge(v, on[at], last + 1);
                }
                if act & 0x8000_0000 != 0 { return i; }
                k += 1;
            }
        });
    }
    fn single(&mut self, v: &mut [Glyph]) { for g in v { if let Some(x) = self.value(0, g.g) { put(g, x); } } }
    fn insert(&mut self, v: &mut Vec<Glyph>) {
        let Some(m) = self.machine(8) else { return };
        let list = self.long(16);
        let mut mark = 0;
        let most = self.most;
        self.drive(&m, v, &mut |p, v, i, s| {
            let add = |v: &mut Vec<Glyph>, at: usize, from: u16, n: usize, before: bool| {
                if v.is_empty() || v.len() + n > most { return 0; }
                let of = v[at.min(v.len() - 1)];
                let to = if before { at } else { at + 1 }.min(v.len());
                v.splice(to..to, (0..n).map(|k| Glyph { g: p.u(list.saturating_add((from as usize + k) * 2)) as u16, kind: BASE | CHANGED, class: 0, ..of }));
                n
            };
            let (was, mut i) = (i, i);
            if s.a != 0xffff || s.b != 0xffff {
                if s.b != 0xffff { i += add(v, mark, s.b, s.flags as usize & 31, s.flags & 0x400 != 0); }
                if s.flags & 0x8000 != 0 { mark = was; }
                if s.a != 0xffff { let n = add(v, i, s.a, s.flags as usize >> 5 & 31, s.flags & 0x800 != 0); if s.flags & 0x4000 == 0 { i += n; } }
            } else if s.flags & 0x8000 != 0 { mark = i; }
            i
        });
    }
}
fn put(g: &mut Glyph, to: u16) { g.g = to; g.kind |= CHANGED; }

/// Applies what the font wants always. The glyphs are in the order of the text; `back`: they are seen from right to left.
pub fn run(f: &Font, v: &mut Vec<Glyph>, back: bool) {
    let (d, t, n) = (f.d, f.morx, v.len());
    if t == 0 || u16b(d, t) < 2 { return; }
    let mut o = t + 8;
    let mut left = n * 64 + 1024;
    for _ in 0..u32b(d, t + 4).min(64) {
        let (on, len, features, parts) = (u32b(d, o), u32b(d, o + 4) as usize, u32b(d, o + 8) as usize, u32b(d, o + 12));
        let end = o.saturating_add(len).min(d.len());
        if len < 16 { break; }
        let mut q = features.saturating_mul(12).saturating_add(o + 16);
        for _ in 0..parts.min(1024) {
            if q >= end { break; }
            let (len, what, which) = (u32b(d, q) as usize, u32b(d, q + 4), u32b(d, q + 8));
            if len < 12 { break; }
            let next = q.saturating_add(len);
            // (one for lines from top to bottom is not meant)
            if which & on != 0 && (what & 0x2000_0000 != 0 || what & 0x8000_0000 == 0) {
                let mut p = Part { d, at: q + 12, end: next.min(end), ng: f.ng, left, most: n * 8 + 64 };
                if p.at < p.end {
                    // from its first glyph on or from the last, in the order of the letters or in that of the eye
                    let turn = (what & 0x4000_0000 != 0) != (what & 0x1000_0000 == 0 && back);
                    if turn { v.reverse(); }
                    match what & 255 { 0 => p.order(v), 1 => p.context(v), 2 => p.join(v), 4 => p.single(v), 5 => p.insert(v), _ => {} }
                    if turn { v.reverse(); }
                    left = p.left;
                }
            }
            q = next;
        }
        o = end;
    }
    v.retain(|g| g.g != GONE);
}

#[cfg(test)]
mod tests {
    use super::super::{canvas::{Ren, Target}, font::*, geom::*, image::*, paint::*};
    use super::*;
    use std::rc::Rc;
    /// Made by tests/emoji.py, which also says what is in it. HarfBuzz gives the same glyphs for these texts.
    static FILE: &[u8] = include_bytes!("../../../tests/suite/res/raw/emoji.ttc");
    fn font() -> Font { Font::open(FILE, 1, "emoji", 7).unwrap() }
    fn all(f: &Font, t: &str) -> Vec<u16> {
        let mut v: Vec<Glyph> = t.chars().enumerate().map(|(i, c)| Glyph { c: c as u32, cl: i as u32, g: f.glyph(c as u32), ..Default::default() }).collect();
        run(f, &mut v, false);
        v.iter().map(|g| g.g).collect()
    }
    fn face(f: Font) -> Face { Face { fams: vec![Rc::new(Family { fonts: vec![Rc::new(f)] })], weight: 400, italic: false } }
    fn shape(f: &Face, t: &str) -> (Run, Vec<f32>) {
        let (t, mut v) = (t.encode_utf16().collect::<Vec<_>>(), vec![]);
        let r = Shaper::default().shape(&t, 0..t.len(), &Paint { size: 40., ..Default::default() }, f, Some(&mut v), Way::One(false));
        (r, v)
    }
    #[test]
    fn machines() {
        let f = font();
        for (t, g) in [("😀", &[51][..]), ("1️⃣", &[62]), ("1⃣", &[62]), ("#️⃣", &[63]), ("👍🏻", &[56]), ("👍🏿", &[57]), ("👨‍👩‍👧", &[58]), ("🇮🇩", &[59]), ("🇲🇾", &[60]), ("🇮🇲", &[18, 22]), ("🏴󠁧󠁢󠁥󠁮󠁧󠁿", &[61]),
            ("❤‍🔥", &[64]), ("❤️‍🔥", &[42, 50]), ("👩‍🤝‍👨", &[65, 67]), ("🫱‍🫲", &[66, 69]), ("👯👍", &[48, 68, 49]), ("👍‍😀", &[49, 51]), ("אב", &[9]), ("❤️", &[42]), ("", &[])] { assert_eq!(all(&f, t), g, "{t}"); }
        // the ways to write a table that the font does not use
        let p = |d: &'static [u8]| Part { d, at: 0, end: d.len(), ng: 3, left: 0, most: 0 };
        assert_eq!([4, 5, 6, 7].map(|g| p(&[0, 10, 0, 1, 0, 5, 0, 2, 7, 9]).value(0, g)), [None, Some(7), Some(9), None]);
        assert_eq!([5, 6, 7].map(|g| p(&[0, 10, 0, 4, 0, 5, 0, 2, 0, 0, 0, 7, 0, 0, 1, 9]).value(0, g)), [Some(7), Some(265), None]);
        assert_eq!([4, 5, 9, 10].map(|g| p(&[0, 2, 0, 6, 0, 1, 0, 0, 0, 0, 0, 0, 0, 9, 0, 5, 0, 3]).value(0, g)), [None, Some(3), Some(3), None]);
    }
    #[test]
    fn texts() {
        let f = face(font());
        // each of them is one, also with letters around it, and its first unit has all of the width
        for t in ["😀", "👍🏿", "👨‍👩‍👧", "🇮🇩", "🏴󠁧󠁢󠁥󠁮󠁧󠁿", "1️⃣", "1⃣", "#⃣", "❤️‍🔥", "❤‍🔥", "❤️"] {
            let (r, w) = shape(&f, t);
            assert_eq!((r.gs.len(), r.width, w[0], w[1..].iter().sum::<f32>()), (1, 40., 40., 0.), "{t}");
            assert_eq!(shape(&f, &format!("{t}{t} {t}")).0.gs.len(), 3, "{t}");
        }
        // two halves that stand on each other, because the first or the second one is a sign; and two pictures beside each other
        let mut own = font();
        own.emoji();
        let own = face(own);
        for (t, g, wide) in [("👩‍🤝‍👨", [65, 67], 1.), ("🫱‍🫲", [66, 69], 1.), ("👯", [48, 68], 2.)] {
            for (f, one) in [(&f, 40.), (&own, 2550. / 2048. * 40.)] {
                let (r, w) = shape(f, t);
                assert_eq!(r.gs.iter().map(|g| g.g).collect::<Vec<_>>(), g);
                for (a, b) in [(r.gs[0].x, 0.), (r.gs[1].x, one * (wide - 1.)), (r.width, one * wide), (w[0], r.width)] { assert!((a - b).abs() < 0.1, "{t} {a} {b}"); }
                let r = shape(f, &format!("{t}👍{t}")).0;
                assert!((r.gs[2].x - one * wide).abs() < 0.1 && (r.width - one * (wide * 2. + 1.)).abs() < 0.2, "{t}");
            }
        }
        // a digit is no picture, not even if somebody asks
        assert_eq!(shape(&f, "1\u{fe0f}").0.gs[0].g, 3);
    }
    #[test]
    fn pictures() {
        let mut f = font();
        let size = |f: &Font, c: char, px: f32| f.color(f.glyph(c as u32), px, 0).map(|p| (p.ppem, p.w));
        assert_eq!([10., 20., 21., 40., 41., 500.].map(|p| size(&f, '👍', p).unwrap().0), [20., 20., 40., 40., 96., 96.]);
        // one that is not there in this size, or in a way that nobody knows
        assert_eq!([size(&f, '🏴', 90.), size(&f, '❤', 90.), size(&f, '1', 90.)], [Some((40., 40.)), Some((40., 40.)), None]);
        // the picture of another glyph, as it is and mirrored
        let (a, b) = (f.color(65, 20., 0).unwrap(), f.color(67, 20., 0).unwrap());
        assert_eq!((a.d.as_ptr(), a.flip, b.flip), (b.d.as_ptr(), false, true));
        assert_eq!(f.color(62, 40., 0).unwrap().d.as_ptr(), f.color(63, 40., 0).unwrap().d.as_ptr());
        assert_eq!((f.color(51, 40., 0).unwrap().ppem, f.color(51, 40., 1).unwrap().ppem), (40., 96.));
        assert_eq!((regular(FILE), regular(&FILE[..50]), regular(&[])), (1, 0, 0));
        assert!(f.outline(51).p.is_empty() && !f.outline(3).p.is_empty());
        // as the font of the system it takes as much room as the one of Android
        assert_eq!(f.advance(51), 1.);
        assert!(f.emoji());
        let r = f.frame(51).unwrap();
        for (a, b) in [(f.advance(51), 1.2451), (f.advance(4), 0.), (r.l + r.r, 1.2451), (r.t, -0.908), (r.b, 0.2428), (r.w(), 1.1508)] { assert!((a - b).abs() < 0.002, "{a} {b}"); }
        assert_eq!((size(&f, '👍', 35.).unwrap().0, size(&f, '👍', 34.).unwrap().0), (96., 40.));
    }
    #[test]
    fn drawn() {
        let f = face(font());
        let mut left = vec![];
        // (40 has a damaged picture of the third one: the next size is taken)
        for t in ["👯", "😀", "👩‍🤝‍👨"] {
            let mut px = vec![0u32; 100 * 60];
            Ren::new(Target { p: px.as_mut_ptr() as *mut u8, w: 100, h: 60, stride: 400, fmt: Fmt::Rgba }, IRect::new(0, 0, 100, 60)).text(&shape(&f, t).0, 5., 50., &Paint { color: 0xff00_0000, ..Default::default() });
            let at = |x: usize, y: usize| px[y * 100 + x];
            // a part of each picture is on the left only
            assert!(at(15, 22) != at(35, 22) && at(25, 5) == 0 && at(25, 53) == 0, "{t} {:x?}", [at(15, 22), at(35, 22), at(25, 5), at(25, 53)]);
            if t == "👩‍🤝‍👨" { assert!((45..100).all(|x| at(x, 22) == 0)); }
            if t == "👯" { let (a, b): (Vec<u32>, Vec<u32>) = (0..40).map(|x| (at(5 + x, 22), at(84 - x, 22))).unzip(); assert_eq!(a, b, "{t}"); }
            left.push(at(15, 22));
        }
        assert_ne!(left[0], left[1]);
    }
    /// What is wrong in a font takes no more than some time.
    #[test]
    fn damaged() {
        let mut x = 1u32;
        let mut next = |n: usize| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x as usize % n };
        let t = ["1️⃣👍🏻👨‍👩‍👧🇮🇩❤‍🔥👩‍🤝‍👨👯👍😀", "🏴󠁧󠁢󠁥󠁮󠁧󠁿❤️‍🔥#️⃣"];
        let f = font();
        let (morx, sbix) = (f.table(b"morx"), f.table(b"sbix"));
        for i in 0..3000 {
            let mut d = FILE.to_vec();
            for _ in 0..1 + next(6) { let o = match next(8) { 0 => next(400), 1 => sbix + next(1000), 2 => next(FILE.len() - 1), _ => morx + next(3000) }; d[o] = [0, 1, 0xff, 0x80, next(256) as u8][next(5)]; }
            if i % 10 == 0 { d.truncate(next(FILE.len())); }
            // (nobody keeps the font beyond this turn)
            if let Some(mut f) = Font::open(unsafe { std::slice::from_raw_parts(d.as_ptr(), d.len()) }, 0, "", 7) {
                if i % 2 == 0 { f.emoji(); }
                let f = face(f);
                for t in t { let r = shape(&f, t).0; for g in &r.gs { r.fonts[g.f()].0.frame(g.g); } }
            }
        }
    }
}
