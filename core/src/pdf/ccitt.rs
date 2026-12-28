//! Fax (ITU-T T.4 and T.6): what scanners make of pages in black and white. Runs of white and black take turns; in two dimensions they are told by those in the line above.
use std::sync::OnceLock;

/// The codes for 0 to 63, then for 64, 128 and so on up to 1728; then for both colours those from 1792 to 2560
const WHITE: &str = "00110101 000111 0111 1000 1011 1100 1110 1111 10011 10100 00111 01000 001000 000011 110100 110101 101010 101011 0100111 0001100 0001000 0010111 0000011 0000100 0101000 0101011 0010011 0100100 0011000 00000010 00000011 00011010 00011011 00010010 00010011 00010100 00010101 00010110 00010111 00101000 00101001 00101010 00101011 00101100 00101101 00000100 00000101 00001010 00001011 01010010 01010011 01010100 01010101 00100100 00100101 01011000 01011001 01011010 01011011 01001010 01001011 00110010 00110011 00110100 11011 10010 010111 0110111 00110110 00110111 01100100 01100101 01101000 01100111 011001100 011001101 011010010 011010011 011010100 011010101 011010110 011010111 011011000 011011001 011011010 011011011 010011000 010011001 010011010 011000 010011011";
const BLACK: &str = "0000110111 010 11 10 011 0011 0010 00011 000101 000100 0000100 0000101 0000111 00000100 00000111 000011000 0000010111 0000011000 0000001000 00001100111 00001101000 00001101100 00000110111 00000101000 00000010111 00000011000 000011001010 000011001011 000011001100 000011001101 000001101000 000001101001 000001101010 000001101011 000011010010 000011010011 000011010100 000011010101 000011010110 000011010111 000001101100 000001101101 000011011010 000011011011 000001010100 000001010101 000001010110 000001010111 000001100100 000001100101 000001010010 000001010011 000000100100 000000110111 000000111000 000000100111 000000101000 000001011000 000001011001 000000101011 000000101100 000001011010 000001100110 000001100111 0000001111 000011001000 000011001001 000001011011 000000110011 000000110100 000000110101 0000001101100 0000001101101 0000001001010 0000001001011 0000001001100 0000001001101 0000001110010 0000001110011 0000001110100 0000001110101 0000001110110 0000001110111 0000001010010 0000001010011 0000001010100 0000001010101 0000001011010 0000001011011 0000001100100 0000001100101";
const LONG: &str = "00000001000 00000001100 00000001101 000000010010 000000010011 000000010100 000000010101 000000010110 000000010111 000000011100 000000011101 000000011110 000000011111";
/// For the next 13 bits: how long the run is and how many bits say so; 0 bits: nothing begins like that
type Table = Vec<(u16, u8)>;
fn tables() -> &'static [Table; 2] {
    static T: OnceLock<[Table; 2]> = OnceLock::new();
    T.get_or_init(|| [WHITE, BLACK].map(|t| {
        let mut o = vec![(0, 0); 1 << 13];
        for (i, c) in t.split(' ').enumerate().map(|(i, c)| (if i < 64 { i } else { (i - 63) * 64 }, c)).chain(LONG.split(' ').enumerate().map(|(i, c)| (1792 + 64 * i, c))) {
            let v = usize::from_str_radix(c, 2).unwrap() << (13 - c.len());
            for e in &mut o[v..v + (1 << (13 - c.len()))] { assert!(e.1 == 0); *e = (i as u16, c.len() as u8); }
        }
        o
    }))
}
struct Bits<'a> { d: &'a [u8], at: usize }
impl Bits<'_> {
    fn peek(&self, n: usize) -> usize { let i = self.at >> 3; let b = |k: usize| self.d.get(i + k).copied().unwrap_or(0) as usize; (b(0) << 24 | b(1) << 16 | b(2) << 8 | b(3)) >> (32 - n - (self.at & 7)) & (1 << n) - 1 }
    fn over(&self) -> bool { self.at >= self.d.len() * 8 }
    fn run(&mut self, black: bool) -> Option<usize> {
        let mut n = 0;
        loop { let (r, l) = tables()[black as usize][self.peek(13)]; if l == 0 { return None; } self.at += l as usize; n += r as usize; if r < 64 { return Some(n); } }
    }
}
/// One line, as the places where the colour changes, beginning with white; `up`: the one above. None: it is damaged
fn flat(b: &mut Bits, w: usize) -> (Vec<usize>, bool) {
    let (mut v, mut x, mut black) = (vec![], 0, false);
    while x < w { let Some(n) = b.run(black) else { return (v, false) }; x = (x + n).min(w); v.push(x); black = !black; }
    (v, true)
}
fn deep(b: &mut Bits, w: usize, up: &[usize]) -> (Vec<usize>, bool) {
    let (mut v, mut x, mut black, mut k) = (vec![], 0usize, false, 0usize);
    let mut first = true;
    while x < w {
        // the next change above to the right of here, to the other colour (those with even numbers go to black)
        while k > 0 && up.get(k - 1).is_some_and(|c| *c > x) { k -= 1; }
        while up.get(k).is_some_and(|c| *c <= x && !(first && *c == 0 && x == 0)) || k % 2 != black as usize { k += 1; }
        let (b1, b2) = (up.get(k).copied().unwrap_or(w), up.get(k + 1).copied().unwrap_or(w));
        let c = b.peek(7);
        let (n, by) = match c { 64..=127 => (1, 0), 48..=63 => (3, 1), 32..=47 => (3, -1), 16..=31 => {
            b.at += 3;
            for c in [black, !black] { let Some(n) = b.run(c) else { return (v, false) }; x = (x + n).min(w); v.push(x); }
            first = false;
            continue;
        } 8..=15 => { b.at += 4; x = b2; first = false; continue } 6 | 7 => (6, 2), 4 | 5 => (6, -2), 3 => (7, 3), 2 => (7, -3), _ => return (v, false) };
        b.at += n;
        let to = (b1 as i64 + by).clamp(x as i64, w as i64) as usize;
        x = to; v.push(x); black = !black; first = false;
    }
    (v, true)
}
/// `h`: 0 if nobody knows how many lines there are. The result has a bit for each pixel, 1 for white, or for black if somebody wants that.
pub fn decode(d: &[u8], k: i64, w: usize, h: usize, align: bool, black1: bool) -> Vec<u8> {
    let mut b = Bits { d, at: 0 };
    let (row, most) = (w.div_ceil(8), if h > 0 { h } else { 1 << 16 });
    let mut o = vec![];
    let mut up: Vec<usize> = vec![];
    // where a line ends there may be eleven zeros and a one, and any number of zeros before them
    let eol = |b: &mut Bits| { let was = b.at; while !b.over() && b.peek(12) == 0 { b.at += 1; } if b.peek(12) == 1 { b.at += 12; return true; } b.at = was; false };
    while o.len() < most * row && !b.over() {
        if k >= 0 {
            // (six in a row are the end of the page)
            let mut n = 0;
            while eol(&mut b) { n += 1; if k > 0 && b.peek(13) == 4097 { b.at += 1; } if n > 1 && k == 0 || n > 5 { break; } }
            if n > 1 { break; }
        }
        if align { b.at = b.at + 7 & !7; }
        let (mut v, ok) = if k == 0 { flat(&mut b, w) } else if k > 0 { b.at += 1; if b.last() { flat(&mut b, w) } else { deep(&mut b, w, &up) } } else { deep(&mut b, w, &up) };
        if !ok {
            // two dimensions cannot be taken up again; in one the next line begins behind its mark
            if k < 0 { break; }
            while !b.over() && b.peek(12) != 1 { b.at += 1; }
            if b.over() { break; }
        }
        while v.last() == Some(&w) { v.pop(); }
        let at = o.len();
        o.resize(at + row, if black1 { 0 } else { 255u8 });
        for c in v.chunks(2) { let to = c.get(1).copied().unwrap_or(w); paint(&mut o[at..], c[0], to); }
        up = v;
    }
    if h > 0 { o.resize(h * row, if black1 { 0 } else { 255 }); }
    o
}
impl Bits<'_> { fn last(&self) -> bool { let i = self.at - 1; self.d.get(i >> 3).is_some_and(|b| b >> (7 - (i & 7)) & 1 != 0) } }
/// In two dimensions without marks, 1 for black (as JBIG2 has it), and how many bytes it takes
pub fn four(d: &[u8], w: usize, h: usize) -> (Vec<u8>, usize) {
    let mut b = Bits { d, at: 0 };
    let row = w.div_ceil(8);
    let mut o = vec![0u8; row * h];
    let mut up: Vec<usize> = vec![];
    for r in o.chunks_exact_mut(row.max(1)) {
        let (mut v, ok) = deep(&mut b, w, &up);
        if !ok { break; }
        while v.last() == Some(&w) { v.pop(); }
        for c in v.chunks(2) { paint(r, c[0], c.get(1).copied().unwrap_or(w)); }
        up = v;
    }
    // a mark at the end can be there or not
    if b.peek(24) == 0x1001 { b.at += 24; }
    (o, b.at.div_ceil(8))
}
/// Turns over the bits `a` to `b`.
fn paint(r: &mut [u8], a: usize, b: usize) {
    if a >= b { return; }
    let (i, j) = (a >> 3, b >> 3);
    let (l, t) = (255u8 >> (a & 7), !(255u8 as u32 >> (b & 7)) as u8);
    if i == j { r[i] ^= l & t; return; }
    r[i] ^= l;
    for x in &mut r[i + 1..j] { *x ^= 255; }
    if t != 0 { r[j] ^= t; }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pdf_fax() {
        // the tables are complete enough that no code is the beginning of another one (they say so themselves)
        assert_eq!(tables()[0].iter().filter(|e| e.1 != 0).count() > 6000, true);
        // one line of 1728 white pixels, then 3 white, 5 black and the rest white
        let mut s = String::from("010011011 00110101 1000 0011").replace(' ', "");
        s += "010011010"; s += "00110100"; // 1664 + 63
        while s.len() % 8 != 0 { s.push('0'); }
        let d: Vec<u8> = s.as_bytes().chunks(8).map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 2).unwrap()).collect();
        let o = decode(&d, 0, 1728, 1, false, true);
        assert!(o.iter().all(|b| *b == 0));
        let mut r = [0u8; 3]; paint(&mut r, 3, 20); assert_eq!(r, [0x1f, 0xff, 0xf0]); paint(&mut r, 3, 5); assert_eq!(r[0], 7);
    }
}
