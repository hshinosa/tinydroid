//! AAC without a container (`.aac`): each packet has a small header of its own in front (ADTS).
use super::*;

/// How many samples a packet has
const PER: u64 = 1024;
/// So many packets before a place are decoded for nothing: high tones may be told by those of the time before.
const WARM: u64 = 12;
/// Length of the header and of the whole packet, and what a decoder wants to know: the kind, the rate and the channels
fn head(h: &[u8]) -> Option<(usize, usize, [u8; 2])> {
    if h.len() < 7 || h[0] != 0xff || h[1] & 0xf6 != 0xf0 { return None; }
    let (k, n) = (if h[1] & 1 == 0 { 9 } else { 7 }, (h[3] as usize & 3) << 11 | (h[4] as usize) << 3 | h[5] as usize >> 5);
    if n <= k { return None; }
    Some((k, n, crate::fw::media::Aac::adts(h)?))
}
pub struct Adts { i: Info, /* samples that come out of a packet */ per: u64, c: [u8; 2], d: crate::fw::media::Aac, start: u64, end: u64, at: u64, pos: u64, drop: u64, near: Near }
impl Adts {
    pub fn open(s: &mut dyn Src, len: u64) -> Option<Adts> {
        let mut near = Near::default();
        let mut at = 0u64;
        while let Some(h) = near.get(s, at, 10).get(..10) { if &h[..3] != b"ID3" { break; } at += 10 + ((h[6] as u64 & 127) << 21 | (h[7] as u64 & 127) << 14 | (h[8] as u64 & 127) << 7 | h[9] as u64 & 127) + if h[5] & 16 != 0 { 10 } else { 0 }; }
        let (_, _, c) = head(near.get(s, at, 9))?;
        let d = crate::fw::media::Aac::new(&c)?;
        let mut m = Adts { per: PER, i: Info { rate: d.rate, ch: d.ch, frames: 0, bits: 16, mime: "audio/mp4a-latm" }, c, d, start: at, end: len, at, pos: 0, drop: 0, near };
        // two that follow each other are no accident, and neither is one that ends with the file; how many there are only counting tells
        let (a, n) = m.walk(s, if len < 24 << 20 { u64::MAX } else { 256 });
        if n == 0 || n == 1 && a < len { return None; }
        // only the packets themselves say whether there are high tones, and the first ones do
        for _ in 0..4 { if m.d.sure() { break; } let Some((k, n)) = m.at(s, m.at) else { break }; let p = m.near.get(s, m.at, n).to_vec(); m.d.decode(p.get(k..)?, &mut [0; 4096]); m.at += n as u64; }
        m.d.pin();
        m.d.reset();
        m.at = at;
        m.per = m.d.per() as u64;
        (m.i.rate, m.i.ch) = (m.d.rate, m.d.ch);
        m.i.frames = m.per * if n < 256 || a >= len || len < 24 << 20 { n } else { (len - at) / ((a - at) / n).max(1) };
        Some(m)
    }
    fn at(&mut self, s: &mut dyn Src, at: u64) -> Option<(usize, usize)> { let (k, n, c) = head(self.near.get(s, at, 9))?; if c == self.c && at + n as u64 <= self.end { Some((k, n)) } else { None } }
    /// Over as many packets as wanted, from the first one: where that is, and how many there were
    fn walk(&mut self, s: &mut dyn Src, most: u64) -> (u64, u64) { let (mut a, mut k) = (self.start, 0); while k < most { match self.at(s, a) { Some((_, n)) => { a += n as u64; k += 1; } None => break } } (a, k) }
}
impl Decoder for Adts {
    fn info(&self) -> Info { self.i }
    fn place(&self) -> u64 { self.at }
    fn next(&mut self, s: &mut dyn Src, out: &mut Vec<i16>) -> bool {
        let Some((k, n)) = self.at(s, self.at) else { return false };
        let p = self.near.get(s, self.at, n).to_vec();
        if p.len() < n { return false; }
        self.at += n as u64;
        let (n0, ch) = (out.len(), self.i.ch as usize);
        out.resize(n0 + self.per as usize * ch, 0);
        // a broken one is as long as the others, and silent
        self.d.decode(&p[k..], &mut out[n0..]);
        let d = std::mem::take(&mut self.drop).min(self.per) as usize;
        out.drain(n0..n0 + d * ch);
        self.pos += self.per - d as u64;
        true
    }
    fn named(&self) -> (u32, u32) { self.d.plain() }
    fn setup(&self, _: &mut dyn Src) -> Option<Vec<Vec<u8>>> { Some(vec![self.c.to_vec()]) }
    fn packet(&mut self, s: &mut dyn Src, out: &mut Vec<u8>) -> Option<u64> {
        let (k, n) = self.at(s, self.at)?;
        out.clear();
        out.extend_from_slice(self.near.get(s, self.at, n).get(k..n)?);
        self.at += n as u64;
        self.pos -= std::mem::take(&mut self.drop).min(self.pos);
        self.pos += self.per;
        Some(self.pos - self.per)
    }
    fn seek(&mut self, s: &mut dyn Src, frame: u64) -> u64 {
        let t = frame.min(self.i.frames);
        // a little earlier, as each packet needs what the last one left; the sound of those is thrown away at once
        let (at, k) = self.walk(s, (t / self.per).saturating_sub(WARM));
        self.d.reset();
        self.drop = 0;
        (self.at, self.pos) = (at, k * self.per);
        while t >= self.pos + self.per && self.next(s, &mut vec![]) {}
        self.drop = t.saturating_sub(self.pos).min(self.per);
        self.pos += self.drop;
        self.pos
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn file(n: usize) -> Vec<u8> {
        let mut e = aac::Encoder::new(16000, 1, 48000).unwrap();
        let c = e.setup();
        let mut v = b"ID3\x04\0\0\0\0\0\x03abc".to_vec();
        e.push((0..n).map(|i| (i as f32 * 440. * std::f32::consts::TAU / 16000.).sin() * 8000.), true);
        while let Some(p) = e.pop() { let l = p.len() + 7; v.extend([0xff, 0xf1, (c[0] >> 3) - 1 << 6 | (c[0] & 7) << 3 | c[1] >> 7 << 2, (c[1] >> 3 & 3) << 6 | (l >> 11) as u8, (l >> 3) as u8, (l as u8) << 5 | 0x1f, 0xfc]); v.extend(p); }
        v
    }
    #[test]
    fn plain() {
        let v = file(16000);
        let mut s = &v[..];
        let mut d = open(&mut s, v.len() as u64).unwrap();
        let i = d.info();
        assert_eq!((i.rate, i.ch, i.mime, i.frames % 1024, i.frames >= 16000), (16000, 1, "audio/mp4a-latm", 0, true));
        let mut all = vec![];
        while d.next(&mut s, &mut all) {}
        assert_eq!(all.len() as u64, i.frames);
        // from somewhere in the middle it is the same
        for t in [0, 1, 1023, 1024, 5000, 9999] { assert_eq!(d.seek(&mut s, t), t); let mut b = vec![]; d.next(&mut s, &mut b); assert!(!b.is_empty()); for k in 0..b.len() { assert!((b[k] - all[t as usize + k]).abs() <= 1, "{t} {k}"); } }
        d.seek(&mut s, 0);
        let (mut p, mut n) = (vec![], 0);
        while let Some(t) = d.packet(&mut s, &mut p) { assert_eq!(t, n * 1024); n += 1; }
        assert_eq!(n * 1024, i.frames);
    }
    /// Another decoder hears the same as ours, where there is one.
    #[test]
    fn others() {
        let v = file(16000);
        let f = std::env::temp_dir().join(format!("tinydroid-{}.aac", std::process::id()));
        std::fs::write(&f, &v).unwrap();
        let r = std::process::Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(&f).args(["-f", "s16le", "-"]).output();
        let _ = std::fs::remove_file(&f);
        let Ok(r) = r else { return };
        assert!(r.status.success() && r.stderr.is_empty(), "{}", String::from_utf8_lossy(&r.stderr));
        let mut s = &v[..];
        let mut d = open(&mut s, v.len() as u64).unwrap();
        let mut all = vec![];
        while d.next(&mut s, &mut all) {}
        assert_eq!(r.stdout.len(), all.len() * 2);
        for (i, b) in r.stdout.chunks_exact(2).enumerate() { let o = i16::from_le_bytes([b[0], b[1]]); assert!((o - all[i]).abs() <= 1, "{i}: {o} {}", all[i]); }
    }
    /// Broken files end somewhere, and nothing else happens.
    #[test]
    fn broken() {
        let v = file(4000);
        for i in 0..v.len() { let mut w = v.clone(); w[i] ^= 0x55; w.truncate(v.len() - i / 3); let mut s = &w[..]; if let Some(mut d) = open(&mut s, w.len() as u64) { let mut o = vec![]; while d.next(&mut s, &mut o) {} d.seek(&mut s, 3000); d.next(&mut s, &mut o); } }
    }
}
