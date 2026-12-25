//! LZX as XMemCompress writes it: frames of 32 KB with a big-endian size, window of 128 KB.

pub const FRAME: usize = 32_768;
const WINDOW: usize = 131_072;
const SLOTS: usize = 34;
const MAIN: usize = 256 + 8 * SLOTS;
const LENGTHS: usize = 249;
const LONGEST: usize = 257;
/// Most earlier places that are compared
const CHAIN: usize = 48;

#[derive(Default)]
struct Bits {
    out: Vec<u8>,
    held: u64,
    count: u32,
}

impl Bits {
    fn put(&mut self, value: u32, count: u32) {
        self.held = self.held << count | u64::from(value);
        self.count += count;
        while self.count >= 16 {
            self.count -= 16;
            self.out.extend(((self.held >> self.count) as u16).to_le_bytes());
        }
        self.held &= (1 << self.count) - 1;
    }
    /// Every frame ends at a full word.
    fn finish(&mut self) -> Vec<u8> {
        if self.count > 0 {
            self.put(0, 16 - self.count);
        }
        std::mem::take(&mut self.out)
    }
}

/// Lengths of a Huffman code with at most `most` bits
fn code_lengths(uses: &[u32], most: u8) -> Vec<u8> {
    let mut uses = uses.to_vec();
    // A code with a single word would not be complete.
    let used = uses.iter().filter(|u| **u > 0).count();
    if used == 0 {
        return vec![0; uses.len()];
    }
    if used == 1 {
        let other = usize::from(uses[0] > 0);
        uses[other] = 1;
    }
    loop {
        let mut heap: std::collections::BinaryHeap<_> =
            uses.iter().enumerate().filter(|u| *u.1 > 0).map(|(i, u)| std::cmp::Reverse((u64::from(*u), i))).collect();
        let mut parents = vec![0; uses.len()];
        while let (Some(a), Some(b)) = (heap.pop(), heap.pop()) {
            parents.push(0);
            let node = parents.len() - 1;
            (parents[a.0.1], parents[b.0.1]) = (node, node);
            heap.push(std::cmp::Reverse((a.0.0 + b.0.0, node)));
            if heap.len() == 1 {
                break;
            }
        }
        let mut depth = vec![0u32; parents.len()];
        for i in (0..parents.len()).rev().filter(|i| parents[*i] != 0) {
            depth[i] = depth[parents[i]] + 1;
        }
        if depth.iter().all(|d| *d <= u32::from(most)) {
            return depth[..uses.len()].iter().map(|d| *d as u8).collect();
        }
        uses.iter_mut().filter(|u| **u > 0).for_each(|u| *u = *u / 2 + 1);
    }
}

fn codes(lengths: &[u8]) -> Vec<u32> {
    let mut codes = vec![0; lengths.len()];
    let mut next = 0;
    for length in 1..=16 {
        for (code, _) in codes.iter_mut().zip(lengths).filter(|c| *c.1 == length) {
            *code = next;
            next += 1;
        }
        next <<= 1;
    }
    codes
}

/// Writes the lengths of a code as differences to those of the last frame.
fn put_lengths(bits: &mut Bits, old: &[u8], new: &[u8]) {
    let mut list: Vec<(usize, u32, u32)> = Vec::new();
    let mut i = 0;
    while i < new.len() {
        let zeros = new[i..].iter().take_while(|l| **l == 0).count().min(51);
        match zeros {
            20.. => list.push((18, zeros as u32 - 20, 5)),
            4.. => list.push((17, zeros as u32 - 4, 4)),
            _ => {
                list.push((usize::from((17 + old[i] - new[i]) % 17), 0, 0));
                i += 1;
                continue;
            }
        }
        i += zeros;
    }
    let mut uses = [0; 20];
    list.iter().for_each(|l| uses[l.0] += 1);
    let lengths = code_lengths(&uses, 15);
    let codes = codes(&lengths);
    lengths.iter().for_each(|l| bits.put(u32::from(*l), 4));
    for (symbol, extra, count) in list {
        bits.put(codes[symbol], lengths[symbol].into());
        bits.put(extra, count);
    }
}

fn extra_bits(slot: usize) -> u32 {
    if slot < 4 { 0 } else { slot as u32 / 2 - 1 }
}

enum Token {
    Byte(u8),
    /// Length, slot of the distance and its lower bits
    Copy(usize, usize, u32),
}

struct Finder<'a> {
    data: &'a [u8],
    last: Vec<u32>,
    before: Vec<u32>,
    base: [usize; SLOTS + 1],
}

impl Finder<'_> {
    fn hash(&self, at: usize) -> Option<usize> {
        let b = self.data.get(at..at + 3)?;
        Some((u32::from_le_bytes([b[0], b[1], b[2], 0]).wrapping_mul(0x9E37_79B1) >> 16) as usize)
    }
    fn add(&mut self, at: usize) {
        if let Some(hash) = self.hash(at) {
            self.before[at] = self.last[hash];
            self.last[hash] = at as u32 + 1;
        }
    }
    fn same(&self, at: usize, distance: usize, end: usize) -> usize {
        let most = (end - at).min(LONGEST);
        (0..most).take_while(|i| self.data[at + i] == self.data[at + i - distance]).count()
    }
    /// Length and distance of the best earlier copy
    fn find(&self, at: usize, end: usize, recent: &[usize; 3]) -> (usize, usize) {
        let mut best = (0, 0);
        for distance in recent.iter().filter(|d| **d <= at) {
            let length = self.same(at, *distance, end);
            if length >= 2 && length > best.0 {
                best = (length, *distance);
            }
        }
        let mut place = self.hash(at).map_or(0, |h| self.last[h]);
        for _ in 0..CHAIN {
            let Some(earlier) = (place as usize).checked_sub(1) else { break };
            let distance = at - earlier;
            if distance > WINDOW - 3 || best.0 >= end - at {
                break;
            }
            let length = self.same(at, distance, end);
            // A far copy of three bytes costs more than it saves; a recent distance is cheaper.
            let margin = usize::from(recent.contains(&best.1));
            if length > best.0 + margin && (length > 3 || length == 3 && distance < 4096) {
                best = (length, distance);
            }
            place = self.before[earlier];
        }
        best
    }
}

/// Compresses data so that the game's method 21 can read it.
pub fn compress(data: &[u8]) -> Vec<u8> {
    let mut base = [0; SLOTS + 1];
    for slot in 0..SLOTS {
        base[slot + 1] = base[slot] + (1 << extra_bits(slot));
    }
    let mut finder = Finder { data, last: vec![0; 1 << 16], before: vec![0; data.len()], base };
    let (mut old_main, mut old_length) = (vec![0; MAIN], vec![0; LENGTHS]);
    let mut recent = [1usize; 3];
    let mut out = Vec::new();
    let mut bits = Bits::default();
    for (number, frame) in data.chunks(FRAME).enumerate() {
        let (mut at, end) = (number * FRAME, number * FRAME + frame.len());
        let mut tokens = Vec::new();
        let (mut main_uses, mut length_uses) = (vec![0; MAIN], vec![0; LENGTHS]);
        let mut found = finder.find(at, end, &recent);
        while at < end {
            finder.add(at);
            let (length, distance) = found;
            let next = if at + 1 < end { finder.find(at + 1, end, &recent) } else { (0, 0) };
            if length < 2 || next.0 > length + 1 {
                tokens.push(Token::Byte(data[at]));
                main_uses[usize::from(data[at])] += 1;
                at += 1;
                found = next;
                continue;
            }
            let (slot, rest) = match recent.iter().position(|r| *r == distance) {
                Some(i) => {
                    recent.swap(0, i);
                    (i, 0)
                }
                None => {
                    recent = [distance, recent[0], recent[1]];
                    let slot = finder.base.partition_point(|b| *b <= distance + 2) - 1;
                    (slot, distance + 2 - finder.base[slot])
                }
            };
            tokens.push(Token::Copy(length, slot, rest as u32));
            main_uses[256 + slot * 8 + (length - 2).min(7)] += 1;
            if length >= 9 {
                length_uses[length - 9] += 1;
            }
            (at + 1..at + length).for_each(|i| finder.add(i));
            at += length;
            found = if at < end { finder.find(at, end, &recent) } else { (0, 0) };
        }

        if number == 0 {
            bits.put(0, 1); // no translation of program code
        }
        bits.put(1, 3); // block with its own codes
        bits.put(frame.len() as u32, 24);
        let (main, length) = (code_lengths(&main_uses, 16), code_lengths(&length_uses, 16));
        put_lengths(&mut bits, &old_main[..256], &main[..256]);
        put_lengths(&mut bits, &old_main[256..], &main[256..]);
        put_lengths(&mut bits, &old_length, &length);
        let (main_codes, length_codes) = (codes(&main), codes(&length));
        for token in tokens {
            match token {
                Token::Byte(b) => bits.put(main_codes[usize::from(b)], main[usize::from(b)].into()),
                Token::Copy(size, slot, rest) => {
                    let symbol = 256 + slot * 8 + (size - 2).min(7);
                    bits.put(main_codes[symbol], main[symbol].into());
                    if size >= 9 {
                        bits.put(length_codes[size - 9], length[size - 9].into());
                    }
                    bits.put(rest, extra_bits(slot));
                }
            }
        }
        (old_main, old_length) = (main, length);
        let packed = bits.finish();
        if frame.len() < FRAME {
            out.push(0xFF);
            out.extend((frame.len() as u16).to_be_bytes());
        }
        out.extend((packed.len() as u16).to_be_bytes());
        out.extend(packed);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zip::decompress_xmem_lzx;

    #[test]
    fn everything_comes_back() {
        let mut seed = 7u32;
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        let noise: Vec<u8> = (0..100_000).map(|_| random() as u8).collect();
        let text: Vec<u8> = (0..60_000).flat_map(|i| format!("part {} of {};", i * 7 % 1000, random() % 50).into_bytes()).collect();
        // Copies from the far end of the window and one behind it
        let far = [&noise[..], &noise[..], &vec![9; 40_000], &noise[..50_000]].concat();
        let vertices: Vec<u8> = (0..30_000u32).flat_map(|i| [(i as f32 * 0.01).sin(), i as f32]).flat_map(f32::to_le_bytes).collect();
        let few: Vec<u8> = (0..90_000).map(|_| if random() % 9 == 0 { 1 } else { 0 }).collect();
        let samples = [vec![], vec![5], b"ab".to_vec(), vec![0; FRAME], vec![3; FRAME + 1], noise, text, far, vertices, few];
        for (i, data) in samples.iter().enumerate() {
            let packed = compress(data);
            assert_eq!(decompress_xmem_lzx(&packed, data.len()).map(|d| d == *data), Ok(true), "sample {i}");
            assert!(packed.len() <= data.len() + data.len() / 32 + 400);
        }
        let deflated = {
            use std::io::Write;
            let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            e.write_all(&samples[6]).unwrap();
            e.finish().unwrap().len()
        };
        assert!(compress(&samples[6]).len() < deflated * 11 / 10);
    }
}
