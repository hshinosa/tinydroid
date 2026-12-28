//! What is done to the bytes of a stream before they are in the file, undone: the key first, then one filter after the other. What is damaged gives as much as there is.
use super::*;
use crate::crypto::{Aes, Hash, MD5, SHA256, SHA384, SHA512};

/// No stream becomes longer than this.
const MOST: usize = 256 << 20;

// ---- the key ----
#[derive(Clone, Copy, PartialEq, Debug)]
enum How { Not, Rc4, Aes, Aes256 }
pub struct Lock { key: Vec<u8>, texts: How, streams: How, /* are the notes about the document locked, too? */ notes: bool }
const PAD: [u8; 32] = [0x28, 0xbf, 0x4e, 0x5e, 0x4e, 0x75, 0x8a, 0x41, 0x64, 0, 0x4e, 0x56, 0xff, 0xfa, 1, 8, 0x2e, 0x2e, 0, 0xb6, 0xd0, 0x68, 0x3e, 0x80, 0x2f, 0xc, 0xa9, 0xfe, 0x64, 0x53, 0x69, 0x7a];
fn hash(kind: u8, parts: &[&[u8]]) -> Vec<u8> { let mut h = Hash::new(kind); for p in parts { h.update(p); } h.finish() }
fn rc4(key: &[u8], d: &mut [u8]) {
    let mut s: [u8; 256] = std::array::from_fn(|i| i as u8);
    let mut j = 0u8;
    for i in 0..256 { j = j.wrapping_add(s[i]).wrapping_add(key[i % key.len()]); s.swap(i, j as usize); }
    let (mut i, mut j) = (0u8, 0u8);
    for b in d { i = i.wrapping_add(1); j = j.wrapping_add(s[i as usize]); s.swap(i as usize, j as usize); *b ^= s[s[i as usize].wrapping_add(s[j as usize]) as usize]; }
}
/// Blocks that hang on each other. `pad`: the last byte says how many do not belong to it
fn chained(key: &[u8], mut iv: [u8; 16], d: &[u8], pad: bool) -> Vec<u8> {
    let a = Aes::new(key);
    let mut o = Vec::with_capacity(d.len());
    for c in d.chunks_exact(16) { let c: [u8; 16] = c.try_into().unwrap(); let mut b = c; a.dec(&mut b); for i in 0..16 { b[i] ^= iv[i]; } iv = c; o.extend(b); }
    if pad { if let Some(n) = o.last().map(|n| *n as usize).filter(|n| (1..=16).contains(n)) { o.truncate(o.len() - n); } }
    o
}
/// The digest of PDF 2.0 (algorithm 2.B), here without a word and without what belongs to the owner; `old`: as Acrobat 9 did it
fn hard(salt: &[u8], old: bool) -> Vec<u8> {
    let mut k = hash(SHA256, &[salt]);
    if old { return k; }
    for i in 0.. {
        let mut e = k.repeat(64);
        let (a, mut iv) = (Aes::new(&k[..16]), <[u8; 16]>::try_from(&k[16..32]).unwrap());
        for c in e.chunks_exact_mut(16) { for j in 0..16 { iv[j] ^= c[j]; } a.enc(&mut iv); c.copy_from_slice(&iv); }
        k = hash([SHA256, SHA384, SHA512][e[..16].iter().map(|b| *b as usize).sum::<usize>() % 3], &[&e]);
        if i >= 63 && *e.last().unwrap() as i32 <= i - 31 { break; }
    }
    k.truncate(32);
    k
}
impl Lock {
    /// `e`: the dictionary Encrypt; `id`: of the file
    pub fn new(doc: &Doc, e: &Dict, id: &[u8]) -> Result<Lock, Bad> {
        let (v, r) = (e.raw("V").int().unwrap_or(0), e.raw("R").int().unwrap_or(0));
        if e.raw("Filter").name() != "Standard" || !matches!(v, 1 | 2 | 4 | 5) || !(2..=6).contains(&r) { return Err(Bad::Strange); }
        let notes = !matches!(e.raw("EncryptMetadata"), Obj::Bool(false));
        let mut n = if v == 1 { 5 } else { (e.raw("Length").int().unwrap_or(40) / 8).clamp(5, 16) as usize };
        let (mut texts, mut streams) = (How::Rc4, How::Rc4);
        if v >= 4 {
            let cf = e.raw("CF").clone();
            let mut of = |k: &str| {
                let f = e.raw(k).name().to_string();
                let c = cf.dict().map_or(Obj::Null, |d| doc.at(d, &f));
                let Some(c) = c.dict() else { return How::Not };
                match doc.at(c, "CFM").name() { "V2" => { if let Some(l) = doc.at(c, "Length").int() { n = (if l > 32 { l / 8 } else { l }).clamp(5, 16) as usize; } How::Rc4 } "AESV2" => { n = 16; How::Aes } "AESV3" => How::Aes256, _ => How::Not }
            };
            (texts, streams) = (of("StrF"), of("StmF"));
        }
        let (o, u) = (e.raw("O").str(), e.raw("U").str());
        if v == 5 {
            if u.len() < 48 { return Err(Bad::Strange); }
            if hard(&u[32..40], r == 5) != u[..32] { return Err(Bad::Locked); }
            let ue = e.raw("UE").str();
            if ue.len() < 32 { return Err(Bad::Strange); }
            return Ok(Lock { key: chained(&hard(&u[40..48], r == 5), [0; 16], &ue[..32], false), texts, streams, notes });
        }
        if o.len() < 32 || u.len() < 16 { return Err(Bad::Strange); }
        let p = (e.raw("P").int().unwrap_or(0) as i32).to_le_bytes();
        let mut key = hash(MD5, &[&PAD, &o[..32], &p, id, if r >= 4 && !notes { &[255; 4] } else { &[] }]);
        if r >= 3 { for _ in 0..50 { key = hash(MD5, &[&key[..n]]); } }
        key.truncate(n);
        let mut t = if r == 2 { PAD.to_vec() } else { hash(MD5, &[&PAD, id]) };
        for i in 0..if r == 2 { 1 } else { 20 } { rc4(&key.iter().map(|k| k ^ i).collect::<Vec<_>>(), &mut t); }
        if t[..16] != u[..16] { return Err(Bad::Locked); }
        Ok(Lock { key, texts, streams, notes })
    }
    fn open(&self, how: How, id: (u32, u32), d: &[u8]) -> Vec<u8> {
        let own = |salt: &[u8]| { let mut k = hash(MD5, &[&self.key, &id.0.to_le_bytes()[..3], &id.1.to_le_bytes()[..2], salt]); k.truncate((self.key.len() + 5).min(16)); k };
        match how {
            How::Not => d.to_vec(),
            How::Rc4 => { let mut d = d.to_vec(); rc4(&own(&[]), &mut d); d }
            _ if d.len() < 32 => vec![],
            How::Aes => chained(&own(b"sAlT"), d[..16].try_into().unwrap(), &d[16..], true),
            How::Aes256 => chained(&self.key, d[..16].try_into().unwrap(), &d[16..], true),
        }
    }
    pub fn texts(&self, o: &Obj, id: (u32, u32), depth: u32) -> Obj {
        if self.texts == How::Not || depth > 64 { return o.clone(); }
        let all = |d: &Dict| Dict(d.0.iter().map(|(k, v)| (k.clone(), self.texts(v, id, depth + 1))).collect());
        match o {
            Obj::Str(s) => Obj::Str(self.open(self.texts, id, s).into()),
            Obj::Arr(a) => Obj::Arr(Rc::new(a.iter().map(|v| self.texts(v, id, depth + 1)).collect())),
            Obj::Dict(d) => Obj::Dict(Rc::new(all(d))),
            Obj::Stream(s) => Obj::Stream(Rc::new(Stream { d: all(&s.d), ..(**s).clone() })),
            o => o.clone(),
        }
    }
    pub fn stream(&self, doc: &Doc, s: &Stream, d: &[u8]) -> Vec<u8> {
        if s.d.raw("Type").name() == "Metadata" && !self.notes { return d.to_vec(); }
        // a stream can say that it is locked in another way: only that it is not comes up
        let f = doc.either(&s.d, "Filter", "F");
        if doc.get(f.arr().first().unwrap_or(&f)).name() == "Crypt" { let p = doc.either(&s.d, "DecodeParms", "DP"); let p = doc.get(p.arr().first().unwrap_or(&p)); if p.dict().is_none_or(|p| matches!(p.raw("Name").name(), "" | "Identity")) { return d.to_vec(); } }
        self.open(self.streams, s.id, d)
    }
}

// ---- the filters ----
/// All filters undone. A photo that is compressed as one stays so if `photo` is set: the second is the name of what is left to do, and what belongs to it.
pub fn unpack(doc: &Doc, s: &Stream, photo: bool) -> (Vec<u8>, Option<(&'static str, Obj)>) {
    let (f, p) = (doc.either(&s.d, "Filter", "F"), doc.either(&s.d, "DecodeParms", "DP"));
    let one = [f.clone()];
    let all: &[Obj] = if let Obj::Name(_) = f { &one } else { f.arr() };
    let mut d = doc.packed(s).into_owned();
    for (i, f) in all.iter().take(8).enumerate() {
        let p = doc.get(if p.arr().is_empty() { &p } else { p.arr().get(i).unwrap_or(NONE) });
        let of = |k: &str, e: i64| p.dict().and_then(|p| doc.at(p, k).int()).unwrap_or(e);
        let yes = |k: &str| p.dict().is_some_and(|p| doc.at(p, k).yes());
        match doc.get(f).name() {
            "FlateDecode" | "Fl" => d = back(inflate(&d), &of),
            "LZWDecode" | "LZW" => d = back(lzw(&d, of("EarlyChange", 1) != 0), &of),
            "ASCII85Decode" | "A85" => d = a85(&d),
            "ASCIIHexDecode" | "AHx" => { let mut l = Lex::new(&d, 0); let mut v = vec![b'<']; l.skip(); v.extend_from_slice(&d[l.at..]); d = match Lex::new(&v, 0).next(false) { Some(Obj::Str(s)) => s.to_vec(), _ => vec![] }; }
            "RunLengthDecode" | "RL" => d = runs(&d),
            "CCITTFaxDecode" | "CCF" => {
                let h = doc.either(&s.d, "Height", "H").int().unwrap_or(0).clamp(0, 1 << 16) as usize;
                let rows = of("Rows", 0).clamp(0, 1 << 16) as usize;
                d = ccitt::decode(&d, of("K", 0), of("Columns", 1728).clamp(1, 1 << 16) as usize, if h > 0 { h } else { rows }, yes("EncodedByteAlign"), yes("BlackIs1"));
            }
            "DCTDecode" | "DCT" => return (d, photo.then_some(("DCT", p.clone()))),
            "JPXDecode" => return (d, photo.then_some(("JPX", p.clone()))),
            "JBIG2Decode" => { let all = p.dict().map(|p| doc.at(p, "JBIG2Globals")); let all = if let Some(Obj::Stream(s)) = all { doc.data(&s) } else { vec![] }; let n = |k: &str| doc.at(&s.d, k).int().unwrap_or(0).clamp(0, 1 << 16) as usize; let (w, h) = (n("Width"), n("Height")); if w * h > 1 << 27 { return (vec![], None); } d = jbig2::decode(&d, &all, w, h); }
            _ => {}
        }
    }
    (d, None)
}
/// Deflate, up to where it is damaged
fn inflate(d: &[u8]) -> Vec<u8> {
    use miniz_oxide::inflate::core::{decompress, inflate_flags::*, DecompressorOxide};
    use miniz_oxide::inflate::TINFLStatus::*;
    let go = |d: &[u8], head: u32| {
        let mut r = Box::new(DecompressorOxide::new());
        let (mut o, mut i, mut n) = (vec![0u8; (d.len() * 4).clamp(1024, MOST)], 0, 0);
        loop {
            let (s, a, b) = decompress(&mut r, &d[i..], &mut o, n, TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF | TINFL_FLAG_IGNORE_ADLER32 | head);
            i += a; n += b;
            if s != HasMoreOutput || o.len() >= MOST { break; }
            let l = (o.len() * 2).min(MOST);
            o.resize(l, 0);
        }
        o.truncate(n);
        o.shrink_to_fit();
        o
    };
    // some begin with a line too many
    let at = d.iter().position(|b| !white(*b)).unwrap_or(0);
    let o = go(d, TINFL_FLAG_PARSE_ZLIB_HEADER);
    if !o.is_empty() || d.len() < 3 { return o; }
    let o = if at > 0 { go(&d[at..], TINFL_FLAG_PARSE_ZLIB_HEADER) } else { o };
    if o.is_empty() { go(&d[2..], 0) } else { o }
}
fn lzw(d: &[u8], early: bool) -> Vec<u8> {
    // each string is another one with a letter more: where it lies in what has come out already
    let mut t: Vec<(u32, u32)> = Vec::with_capacity(4096);
    let (mut o, mut bits, mut n, mut w, mut last): (Vec<u8>, u32, u32, u32, Option<(u32, u32)>) = (vec![], 0, 0, 9, None);
    for &b in d {
        bits = bits << 8 | b as u32; n += 8;
        if n < w { continue; }
        n -= w;
        let c = bits >> n & (1 << w) - 1;
        if c == 256 { t.clear(); w = 9; last = None; continue; }
        if c == 257 || o.len() > MOST { break; }
        let at = o.len() as u32;
        if c < 256 { o.push(c as u8); } else {
            let k = c as usize - 258;
            // the one that is only being made: the last one and its own first letter
            let (a, l) = match (t.get(k), last) { (Some(e), _) => *e, (None, Some((a, l))) if k == t.len() => (a, l + 1), _ => break };
            for i in a..a + l { let b = o[i as usize]; o.push(b); }
        }
        if let Some((a, l)) = last { if t.len() < 4096 - 258 { t.push((a, l + 1)); } }
        last = Some((at, o.len() as u32 - at));
        w = match t.len() + 258 + early as usize { 0..=511 => 9, 512..=1023 => 10, 1024..=2047 => 11, _ => 12 };
    }
    o
}
fn a85(d: &[u8]) -> Vec<u8> {
    let (mut o, mut v, mut n) = (vec![], 0u32, 0);
    for &b in d {
        match b {
            b'z' if n == 0 => o.extend([0; 4]),
            b'!'..=b'u' => { v = v.wrapping_mul(85).wrapping_add((b - b'!') as u32); n += 1; if n == 5 { o.extend(v.to_be_bytes()); (v, n) = (0, 0); } }
            b'~' => break,
            _ => {}
        }
    }
    if n > 1 { for _ in n..5 { v = v.wrapping_mul(85).wrapping_add(84); } o.extend(&v.to_be_bytes()[..n - 1]); }
    o
}
fn runs(d: &[u8]) -> Vec<u8> {
    let (mut o, mut i) = (vec![], 0);
    while let Some(&n) = d.get(i) {
        i += 1;
        match n { 128 => break, 0..=127 => { let e = (i + n as usize + 1).min(d.len()); o.extend_from_slice(&d[i..e]); i = e; } _ => { if let Some(&b) = d.get(i) { o.extend(std::iter::repeat_n(b, 257 - n as usize)); } i += 1; } }
        if o.len() > MOST { break; }
    }
    o
}
/// What each byte should be if it is like its neighbours was taken away before it was packed: put it back.
fn back(mut d: Vec<u8>, of: &dyn Fn(&str, i64) -> i64) -> Vec<u8> {
    let kind = of("Predictor", 1);
    if kind < 2 { return d; }
    let (n, bits, w) = (of("Colors", 1).clamp(1, 32) as usize, of("BitsPerComponent", 8).clamp(1, 16) as usize, of("Columns", 1).clamp(1, 1 << 20) as usize);
    let (one, row) = ((n * bits).div_ceil(8), (n * bits * w).div_ceil(8));
    if kind == 2 {
        for r in d.chunks_mut(row) {
            match bits {
                8 => for i in one..r.len() { r[i] = r[i].wrapping_add(r[i - one]); },
                16 => for i in (one..r.len().saturating_sub(1)).step_by(2) { let v = u16::from_be_bytes([r[i], r[i + 1]]).wrapping_add(u16::from_be_bytes([r[i - one], r[i - one + 1]])); r[i..i + 2].copy_from_slice(&v.to_be_bytes()); },
                _ => {
                    let m = (1u8 << bits) - 1;
                    let mut last = vec![0u8; n];
                    for k in 0..(r.len() * 8 / bits).min(w * n) { let (i, s) = (k * bits / 8, 8 - bits - k * bits % 8); let v = (r[i] >> s & m).wrapping_add(last[k % n]) & m; last[k % n] = v; r[i] = r[i] & !(m << s) | v << s; }
                }
            }
        }
        return d;
    }
    let lines = d.len().div_ceil(row + 1);
    let mut o = 0;
    for l in 0..lines {
        let at = l * (row + 1);
        let k = d[at];
        let have = row.min(d.len() - at - 1);
        // (each line ends up in front of where it was, so nothing is written over before it is read)
        d.copy_within(at + 1..at + 1 + have, o);
        let (up, r) = d.split_at_mut(o);
        let r = &mut r[..have];
        let up = if l > 0 { &up[o - row..] } else { &[] };
        let u = |i: usize| up.get(i).copied().unwrap_or(0);
        match k {
            1 => for i in one..have { r[i] = r[i].wrapping_add(r[i - one]); },
            2 => for i in 0..have { r[i] = r[i].wrapping_add(u(i)); },
            3 => for i in 0..have { let a = if i >= one { r[i - one] } else { 0 }; r[i] = r[i].wrapping_add(((a as u16 + u(i) as u16) / 2) as u8); },
            4 => for i in 0..have {
                let (a, b, c) = if i >= one { (r[i - one] as i32, u(i) as i32, u(i - one) as i32) } else { (0, u(i) as i32, 0) };
                let (pa, pb, pc) = ((b - c).abs(), (a - c).abs(), (a + b - 2 * c).abs());
                r[i] = r[i].wrapping_add(if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c } as u8);
            },
            _ => {}
        }
        o += have;
    }
    d.truncate(o);
    d
}
#[cfg(test)]
pub mod tests {
    use super::*;
    #[test]
    fn pdf_filters() {
        assert_eq!(a85(b"<~87cURD]i,\"Ebo80~>".strip_prefix(b"<~").unwrap()), b"Hello World!");
        assert_eq!(a85(b"zz!!~>"), [0; 9]);
        // from the specification
        assert_eq!(lzw(&[0x80, 0x0b, 0x60, 0x50, 0x22, 0x0c, 0x0c, 0x85, 0x01], true), [45, 45, 45, 45, 45, 65, 45, 45, 45, 66]);
        assert_eq!(runs(&[2, 1, 2, 3, 254, 9, 128, 7]), [1, 2, 3, 9, 9, 9]);
        let of = |k: &str, e: i64| match k { "Predictor" => 15, "Columns" => 3, _ => e };
        assert_eq!(back(vec![1, 1, 1, 1, 2, 1, 1, 1, 4, 1, 1, 1], &of), [1, 2, 3, 2, 3, 4, 3, 4, 5]);
        let of = |k: &str, e: i64| match k { "Predictor" => 2, "Columns" => 4, "BitsPerComponent" => 4, _ => e };
        assert_eq!(back(vec![0x11, 0x1f], &of), [0x12, 0x32]);
        let mut d = *b"Plaintext"; rc4(b"Key", &mut d); assert_eq!(d, [0xbb, 0xf3, 0x16, 0xe8, 0xd9, 0x40, 0xaf, 0x0a, 0xd3]);
    }
}
