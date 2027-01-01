//! Another volume for Vorbis without coding it again. Every packet starts with a curve for how loud each tone is, in
//! steps of about half a decibel. Moving that curve changes the volume and nothing else, and the packet keeps its size.

use crate::{Result, err};
use std::collections::{BTreeMap, BTreeSet};

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn take(&mut self, count: u32) -> Option<u32> {
        let mut out = 0;
        for i in 0..count {
            out |= u32::from(self.data.get(self.at >> 3)? >> (self.at & 7) & 1) << i;
            self.at += 1;
        }
        Some(out)
    }
    fn flag(&mut self) -> Option<bool> {
        self.take(1).map(|b| b == 1)
    }
}

#[derive(Default)]
struct Out {
    data: Vec<u8>,
    bits: usize,
}

impl Out {
    fn put(&mut self, value: u32, count: u32) {
        for i in 0..count {
            if self.bits & 7 == 0 {
                self.data.push(0);
            }
            if let Some(last) = self.data.last_mut() {
                *last |= ((value >> i & 1) as u8) << (self.bits & 7);
            }
            self.bits += 1;
        }
    }
}

/// Number of bits a value needs
fn ilog(v: u32) -> u32 {
    32 - v.leading_zeros()
}

/// Words of a code: for reading a tree, for writing their bits
#[derive(Clone, Debug)]
struct Book {
    /// Two branches each: 0 is none, more than 0 another knot, less than 0 the entry -1 - n
    tree: Vec<[i32; 2]>,
    /// Bits in the order they are written, and how many; none for entries that are not used
    words: Vec<(u32, u32)>,
}

impl Book {
    fn new(lengths: &[u32]) -> Option<Self> {
        let mut marker = [0u32; 33];
        let mut words = vec![(0, 0); lengths.len()];
        let used = lengths.iter().filter(|l| **l > 0).count();
        for (i, l) in lengths.iter().enumerate().filter(|l| *l.1 > 0) {
            let l = *l as usize;
            let word = marker[l];
            if l < 32 && word >> l != 0 {
                return None;
            }
            words[i] = (word.reverse_bits() >> (32 - l), l as u32);
            // The next free word for this length and for the longer ones
            for j in (1..=l).rev() {
                if marker[j] & 1 == 1 {
                    marker[j] = if j == 1 { marker[1] + 1 } else { marker[j - 1] << 1 };
                    break;
                }
                marker[j] += 1;
            }
            let mut before = word;
            for j in l + 1..33 {
                if marker[j] >> 1 != before {
                    break;
                }
                before = marker[j];
                marker[j] = marker[j - 1] << 1;
            }
        }
        let mut tree = vec![[0; 2]];
        for (i, (bits, length)) in words.iter().enumerate().filter(|w| w.1.1 > 0) {
            let mut knot = 0;
            for b in 0..*length {
                let side = (bits >> b & 1) as usize;
                if b + 1 == *length {
                    tree[knot][side] = -1 - i as i32;
                    if used == 1 {
                        tree[knot][1 - side] = -1 - i as i32;
                    }
                } else {
                    if tree[knot][side] <= 0 {
                        tree.push([0; 2]);
                        tree[knot][side] = tree.len() as i32 - 1;
                    }
                    knot = tree[knot][side] as usize;
                }
            }
        }
        Some(Self { tree, words })
    }

    fn read(&self, b: &mut Bits) -> Option<usize> {
        let mut knot = 0;
        loop {
            match self.tree[knot][b.take(1)? as usize] {
                0 => return None,
                n if n < 0 => return Some((-1 - n) as usize),
                n => knot = n as usize,
            }
        }
    }
}

#[derive(Clone, Debug)]
struct Class {
    size: usize,
    bits: u32,
    master: usize,
    books: Vec<Option<usize>>,
}

#[derive(Clone, Debug)]
struct Floor {
    parts: Vec<usize>,
    classes: Vec<Class>,
    step: u32,
    x: Vec<i32>,
    /// The nearest posts before, to the left and right
    near: Vec<(usize, usize)>,
}

#[derive(Clone, Debug)]
struct Mode {
    long: bool,
    /// Floor of each channel
    floors: Vec<usize>,
}

/// What the packets of a sound are made with
#[derive(Clone, Debug)]
pub struct Setup {
    books: Vec<Book>,
    floors: Vec<Floor>,
    modes: Vec<Mode>,
}

pub type Setups = BTreeMap<u32, Setup>;

impl Setup {
    /// Reads a setup header, and how many bytes it has.
    pub fn read(data: &[u8], channels: u32) -> Result<(Self, usize)> {
        Self::parse(data, channels).map_or_else(|| err("This is not a setup of Vorbis"), Ok)
    }

    fn parse(data: &[u8], channels: u32) -> Option<(Self, usize)> {
        let mut b = Bits { data: data.strip_prefix(b"\x05vorbis")?, at: 0 };
        let mut books = Vec::new();
        for _ in 0..=b.take(8)? {
            if b.take(24)? != 0x56_4342 {
                return None;
            }
            let (size, count) = (b.take(16)?, b.take(24)?);
            if count > 1 << 16 || size == 0 {
                return None;
            }
            let mut lengths = Vec::with_capacity(count as usize);
            if b.flag()? {
                let mut length = b.take(5)? + 1;
                while (lengths.len() as u32) < count {
                    let n = b.take(ilog(count - lengths.len() as u32))?;
                    if length > 32 || lengths.len() as u32 + n > count {
                        return None;
                    }
                    lengths.extend(std::iter::repeat_n(length, n as usize));
                    length += 1;
                }
            } else {
                let sparse = b.flag()?;
                for _ in 0..count {
                    lengths.push(if !sparse || b.flag()? { b.take(5)? + 1 } else { 0 });
                }
            }
            let look = b.take(4)?;
            if look > 2 {
                return None;
            }
            if look > 0 {
                b.take(32)?;
                b.take(32)?;
                let bits = b.take(4)? + 1;
                b.take(1)?;
                let values = if look == 2 {
                    u64::from(count) * u64::from(size)
                } else {
                    // The largest number whose power with the size is not more than the count
                    (1..=u64::from(count)).take_while(|v| v.checked_pow(size).is_some_and(|p| p <= u64::from(count))).last()?
                };
                b.at += values as usize * bits as usize;
            }
            books.push(Book::new(&lengths)?);
        }
        for _ in 0..=b.take(6)? {
            b.take(16)?;
        }
        let mut floors = Vec::new();
        for _ in 0..=b.take(6)? {
            if b.take(16)? != 1 {
                return None;
            }
            let parts = (0..b.take(5)?).map(|_| b.take(4).map(|c| c as usize)).collect::<Option<Vec<_>>>()?;
            let mut classes = Vec::new();
            for _ in 0..parts.iter().max().map_or(0, |m| m + 1) {
                let (size, bits) = (b.take(3)? as usize + 1, b.take(2)?);
                let master = if bits > 0 { b.take(8)? as usize } else { 0 };
                let list = (0..1 << bits).map(|_| b.take(8).map(|v| (v as usize).checked_sub(1))).collect::<Option<Vec<_>>>()?;
                if master >= books.len() || list.iter().flatten().any(|v| *v >= books.len()) {
                    return None;
                }
                classes.push(Class { size, bits, master, books: list });
            }
            let step = b.take(2)? + 1;
            let wide = b.take(4)?;
            let mut x = vec![0, 1 << wide];
            for p in &parts {
                for _ in 0..classes[*p].size {
                    x.push(b.take(wide)? as i32);
                }
            }
            let near = (0..x.len()).map(|i| {
                let before = || (0..i.max(2).min(x.len())).filter(|j| *j < i);
                let low = before().filter(|j| x[*j] < x[i]).max_by_key(|j| x[*j]).unwrap_or(0);
                let high = before().filter(|j| x[*j] > x[i]).min_by_key(|j| x[*j]).unwrap_or(1);
                (low, high)
            }).collect();
            floors.push(Floor { parts, classes, step, x, near });
        }
        for _ in 0..=b.take(6)? {
            b.take(16)?;
            b.take(24)?;
            b.take(24)?;
            b.take(24)?;
            let classes = b.take(6)? + 1;
            b.take(8)?;
            let mut count = 0;
            for _ in 0..classes {
                let low = b.take(3)?;
                count += (low | if b.flag()? { b.take(5)? << 3 } else { 0 }).count_ones();
            }
            for _ in 0..count {
                b.take(8)?;
            }
        }
        let mut maps = Vec::new();
        for _ in 0..=b.take(6)? {
            if b.take(16)? != 0 {
                return None;
            }
            let parts = if b.flag()? { b.take(4)? + 1 } else { 1 };
            if b.flag()? {
                for _ in 0..=b.take(8)? {
                    b.take(2 * ilog(channels.saturating_sub(1)))?;
                }
            }
            if b.take(2)? != 0 {
                return None;
            }
            let of: Vec<usize> = (0..channels).map(|_| if parts > 1 { b.take(4).map(|v| v as usize) } else { Some(0) }).collect::<Option<_>>()?;
            let mut list = Vec::new();
            for _ in 0..parts {
                b.take(8)?;
                list.push(b.take(8)? as usize);
                b.take(8)?;
            }
            let own = of.iter().map(|i| list.get(*i).copied().filter(|f| *f < floors.len())).collect::<Option<Vec<_>>>()?;
            maps.push(own);
        }
        let mut modes = Vec::new();
        for _ in 0..=b.take(6)? {
            let long = b.flag()?;
            b.take(32)?;
            modes.push(Mode { long, floors: maps.get(b.take(8)? as usize)?.clone() });
        }
        b.flag()?.then(|| (Self { books, floors, modes }, 7 + b.at.div_ceil(8)))
    }

    /// Makes a packet louder or quieter. Its size stays. `None` if it cannot be read; then it is as before.
    pub fn change(&self, packet: &mut [u8], factor: f32) -> Option<()> {
        let mut b = Bits { data: packet, at: 0 };
        let mut out = Out::default();
        if b.flag()? {
            return Some(());
        }
        out.put(0, 1);
        // All blocks move by the same amount, or the sound would pump: so in steps that each curve can do.
        let common = self.floors.iter().fold(1, |c, f| if c % f.step == 0 { c } else if f.step % c == 0 { f.step } else { c * f.step });
        let common = if common > 4 { 1 } else { common };
        // The table of the format goes over 139.45 decibels in 255 steps.
        let shift = (20.0 * factor.log10() / (0.546_9 * common as f32)).round() * common as f32;
        let bits = ilog(self.modes.len() as u32 - 1);
        let mode = b.take(bits)?;
        out.put(mode, bits);
        let mode = self.modes.get(mode as usize)?;
        if mode.long {
            out.put(b.take(2)?, 2);
        }
        for f in &mode.floors {
            self.floor(&self.floors[*f], &mut b, &mut out, shift)?;
        }
        // The tones themselves stay. If the curve needs more bits, the last ones of the highest tones are cut off.
        let whole = packet.len() * 8;
        let mut rest = Bits { data: packet, at: b.at };
        while rest.at < whole && out.bits < whole {
            let n = (whole - rest.at).min(whole - out.bits).min(32) as u32;
            out.put(rest.take(n)?, n);
        }
        out.data.resize(packet.len(), 0);
        packet.copy_from_slice(&out.data);
        Some(())
    }

    fn floor(&self, f: &Floor, b: &mut Bits, out: &mut Out, shift: f32) -> Option<()> {
        let sound = b.flag()?;
        out.put(u32::from(sound), 1);
        if !sound {
            return Some(());
        }
        let range = [256, 128, 86, 64][f.step as usize - 1];
        let shift = (shift / f.step as f32).round() as i32;
        let bits = ilog(range as u32 - 1);
        let (mut old, mut new) = (Vec::with_capacity(f.x.len()), Vec::with_capacity(f.x.len()));
        for _ in 0..2 {
            let v = b.take(bits)? as i32;
            old.push(v);
            new.push((v + shift).clamp(0, range - 1));
            out.put(new[new.len() - 1] as u32, bits);
        }
        for p in &f.parts {
            let c = &f.classes[*p];
            let mut which = 0;
            if c.bits > 0 {
                which = self.books[c.master].read(b)?;
                let (word, length) = self.books[c.master].words[which];
                out.put(word, length);
            }
            for _ in 0..c.size {
                let i = old.len();
                let (low, high) = f.near[i];
                let between = |y: &[i32]| {
                    let wide = (f.x[high] - f.x[low]).max(1);
                    let (rise, far) = (y[high] - y[low], f.x[i] - f.x[low]);
                    y[low] + rise.signum() * (rise.abs() * far / wide)
                };
                let (was, is) = (between(&old), between(&new));
                let Some(book) = c.books[which & ((1 << c.bits) - 1)] else {
                    old.push(was);
                    new.push(is);
                    which >>= c.bits;
                    continue;
                };
                which >>= c.bits;
                let book = &self.books[book];
                let value = book.read(b)?;
                let y = post(value as i32, was, range);
                let mut best = value;
                let mut result = post(value as i32, is, range);
                let wanted = (y + shift).clamp(0, range - 1);
                if value != 0 && result != wanted {
                    // Near the ends of the range the same number means something else, so another one is taken.
                    let found = (0..book.words.len()).filter(|e| book.words[*e].1 > 0).map(|e| (e, post(e as i32, is, range))).filter(|e| (0..range).contains(&e.1)).min_by_key(|e| ((e.1 - wanted).abs(), book.words[e.0].1))?;
                    (best, result) = found;
                }
                let (word, length) = book.words[best];
                out.put(word, length);
                old.push(y);
                new.push(result);
            }
        }
        Some(())
    }
}

/// Height of a post: what was written is the distance to where it was expected.
fn post(value: i32, expected: i32, range: i32) -> i32 {
    let (above, below) = (range - expected, expected);
    if value == 0 {
        expected
    } else if value >= 2 * above.min(below) {
        if above > below { value } else { expected - value + above - 1 }
    } else if value & 1 == 1 {
        expected - (value + 1) / 2
    } else {
        expected + value / 2
    }
}

/// CRC-32 as it is used for the numbers of the setups
pub fn sum(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |c, b| (0..8).fold(c ^ u32::from(*b), |c, _| if c & 1 == 1 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 }))
}

/// Looks for setups in a program of a game. Banks only hold their numbers.
pub fn find(program: &[u8], wanted: &BTreeSet<u32>, to: &mut Setups) {
    let mut at = 0;
    while to.len() < wanted.len() {
        let Some(next) = program[at..].windows(7).position(|w| w == b"\x05vorbis") else { return };
        at += next;
        for channels in [1, 2, 6, 8] {
            if let Ok((setup, size)) = Setup::read(&program[at..program.len().min(at + 65_536)], channels)
                && let Some(d) = program.get(at..at + size)
            {
                let number = sum(d);
                if wanted.contains(&number) {
                    to.insert(number, setup);
                    break;
                }
            }
        }
        at += 7;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_of_a_code() {
        // The example of the format: lengths 2 4 4 4 4 2 3 3 give 00 0100 0101 0110 0111 10 110 111.
        let b = Book::new(&[2, 4, 4, 4, 4, 2, 3, 3]).unwrap();
        let text: Vec<String> = b.words.iter().map(|(w, l)| (0..*l).map(|i| if w >> i & 1 == 1 { '1' } else { '0' }).collect()).collect();
        assert_eq!(text, ["00", "0100", "0101", "0110", "0111", "10", "110", "111"]);
        for (i, (word, length)) in b.words.iter().enumerate() {
            let mut out = Out::default();
            out.put(*word, *length);
            assert_eq!(b.read(&mut Bits { data: &out.data, at: 0 }), Some(i));
        }
        assert_eq!(sum(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn posts_reach_every_height() {
        for range in [64, 86, 128, 256] {
            for expected in 0..range {
                let all: BTreeSet<i32> = (0..range).map(|v| post(v, expected, range)).collect();
                assert_eq!(all.len(), range as usize, "{range} {expected}");
            }
        }
    }
}
