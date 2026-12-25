//! The second of Granny's own compressions ("Oodle1"): an arithmetic coder with models that learn, and copies of
//! earlier data. Written after the public description in nwn2mdk and opengr2.

use crate::{Error, Result, err};

const WHOLE: u32 = 0x4000;

struct Decoder<'a> {
    data: &'a [u8],
    at: usize,
    code: u32,
    range: u32,
    step: u32,
}

impl Decoder<'_> {
    fn byte(&self, at: usize) -> u32 {
        self.data.get(at).copied().unwrap_or(0).into()
    }

    fn look(&mut self, most: u32) -> Result<u32> {
        // The data is long over: the file is damaged.
        if most == 0 || self.at > self.data.len() + 8 {
            return err("The compressed animation is damaged");
        }
        while self.range <= 0x80_0000 {
            self.code = self.code << 8 | self.byte(self.at) << 7 & 0x80 | self.byte(self.at + 1) >> 1;
            self.at += 1;
            self.range <<= 8;
        }
        self.step = self.range / most;
        Ok((self.code / self.step).min(most - 1))
    }

    fn take(&mut self, most: u32, value: u32, width: u32) {
        self.code = self.code.wrapping_sub(self.step * value);
        self.range = if value + width < most { self.step * width } else { self.range - self.step * value };
    }

    fn number(&mut self, most: u32) -> Result<u32> {
        let value = self.look(most)?;
        self.take(most, value, 1);
        Ok(value)
    }
}

/// Values seen so far with how often they came. The first one stands for a new value.
struct Model {
    most_values: usize,
    starts: Vec<u32>,
    values: Vec<u32>,
    weights: Vec<u32>,
    total: u32,
    growth: u32,
    most_growth: u32,
    next_ranges: u32,
    next_weights: u32,
}

impl Model {
    fn new(highest: u32, most_values: u32) -> Self {
        let next_weights = (32 * highest).clamp(256, 15_160);
        Self {
            most_values: most_values as usize + 1,
            starts: vec![0, WHOLE],
            values: vec![0],
            weights: vec![4],
            total: 4,
            growth: 4,
            most_growth: if highest > 64 { (2 * highest).min(next_weights / 2 - 32) } else { 128 },
            next_ranges: 8,
            next_weights,
        }
    }

    fn halve(&mut self) {
        self.weights.iter_mut().for_each(|w| *w /= 2);
        self.total = self.weights.iter().sum();
        let mut i = 1;
        while i < self.weights.len() {
            if self.weights[i] == 0 {
                self.weights.swap_remove(i);
                self.values.swap_remove(i);
            } else {
                i += 1;
            }
        }
        // The first of the most frequent values goes to the end.
        let mut best = 1;
        for i in 2..self.weights.len() {
            if self.weights[i] > self.weights[best] {
                best = i;
            }
        }
        if let Some(last) = self.weights.len().checked_sub(1).filter(|l| *l >= 1) {
            self.weights.swap(best, last);
            self.values.swap(best, last);
        }
        if self.weights.len() < self.most_values && self.weights[0] == 0 {
            self.weights[0] = 1;
            self.total += 1;
        }
    }

    fn spread(&mut self) {
        let unit = 8 * WHOLE / self.total.max(1);
        let mut start = 0;
        self.starts.clear();
        for weight in &self.weights {
            self.starts.push(start);
            start += weight * unit / 8;
        }
        self.starts.push(WHOLE);
        if self.growth > self.most_growth / 2 {
            self.next_ranges = self.total + self.most_growth;
        } else {
            self.growth *= 2;
            self.next_ranges = self.total + self.growth;
        }
    }

    fn refresh(&mut self) {
        if self.total >= self.next_ranges {
            if self.next_ranges >= self.next_weights {
                self.halve();
            }
            self.spread();
        }
    }

    /// Adds a new value; the highest one possible now is `most` - 1.
    fn learn(&mut self, value: u32) {
        self.values.push(value);
        self.weights.push(2);
        self.total += 2;
        if self.weights.len() == self.most_values {
            self.total -= self.weights[0];
            self.weights[0] = 0;
        }
    }

    fn next(&mut self, code: &mut Decoder, most: u32) -> Result<u32> {
        self.refresh();
        let look = code.look(WHOLE)?;
        let i = self.starts.partition_point(|s| *s <= look) - 1;
        let Some(end) = self.starts.get(i + 1) else { return err("The compressed animation is damaged") };
        code.take(WHOLE, self.starts[i], end - self.starts[i]);
        self.weights[i] += 1;
        self.total += 1;
        if i > 0 {
            return Ok(self.values[i]);
        }
        let known = self.starts.len();
        // Values that came after the last spreading have no range of their own yet.
        if self.weights.len() >= known && code.number(2)? == 1 {
            let i = known - 1 + code.number((self.weights.len() - known + 1) as u32)? as usize;
            self.weights[i] += 2;
            self.total += 2;
            return Ok(self.values[i]);
        }
        let value = code.number(most)?;
        self.learn(value);
        Ok(value)
    }
}

/// The three settings blocks at the start of the data
struct Settings {
    literal: u32,
    distance: u32,
    literal_values: u32,
    high_values: u32,
    lengths: [u8; 4],
}

impl Settings {
    fn read(b: &[u8]) -> Self {
        let word = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        Self {
            literal: word(0) & 0x1FF,
            distance: word(0) >> 9,
            literal_values: word(4) & 0x1FF,
            high_values: word(4) >> 19,
            lengths: [b[8], b[9], b[10], b[11]],
        }
    }
}

struct Models {
    low: Model,
    middle: Vec<Model>,
    high: Model,
    literal: [Model; 4],
    length: Vec<Model>,
}

impl Models {
    fn new(s: &Settings) -> Self {
        let (low, middle, high) = ((s.distance + 1).min(4), (s.distance / 4 + 1).min(256), s.distance / 1024 + 1);
        let lengths = s.lengths.iter().rev().flat_map(|l| [*l; 16]).chain([s.lengths[0]]);
        Self {
            low: Model::new(low - 1, low),
            middle: (0..high).map(|_| Model::new(middle - 1, middle)).collect(),
            high: Model::new(high - 1, s.high_values + 1),
            literal: std::array::from_fn(|_| Model::new(s.literal.saturating_sub(1), s.literal_values)),
            length: lengths.map(|l| Model::new(64, l.into())).collect(),
        }
    }
}

/// `stops` are the ends of the three parts in the unpacked data.
pub fn unpack(data: &[u8], stops: [usize; 3]) -> Result<Vec<u8>> {
    let size = stops[2];
    if size == 0 {
        return Ok(Vec::new());
    }
    if size > 256 << 20 || stops[0] > stops[1] || stops[1] > size {
        return err("The compressed animation is damaged");
    }
    let settings = data.get(..36).ok_or(Error("The compressed animation is damaged".into()))?;
    let data = &data[36..];
    let mut code = Decoder { data, at: 0, code: u32::from(data.first().copied().unwrap_or(0)) >> 1, range: 0x80, step: 0 };
    let mut out: Vec<u8> = Vec::new();
    for (settings, stop) in settings.as_chunks::<12>().0.iter().zip(stops) {
        if out.len() >= stop {
            continue;
        }
        let s = Settings::read(settings);
        let mut models = Models::new(&s);
        let (mut length, mut done) = (0, 0u32);
        while out.len() < stop {
            length = models.length[length as usize].next(&mut code, 65)?;
            if length == 0 {
                let byte = models.literal[out.len() % 4].next(&mut code, s.literal)?;
                out.push(byte as u8);
                done += 1;
                continue;
            }
            let count = if length < 61 { length + 1 } else { [128, 192, 256, 512][length as usize - 61] };
            let most = s.distance.min(done);
            let low = models.low.next(&mut code, (s.distance + 1).min(4))?;
            let high = models.high.next(&mut code, most / 1024 + 1)?;
            let middle = models.middle[high as usize].next(&mut code, (most / 4 + 1).min(256))?;
            let distance = ((high << 10) + (middle << 2) + low + 1) as usize;
            if distance > out.len() {
                return err("The compressed animation is damaged");
            }
            for _ in 0..count {
                out.push(out[out.len() - distance]);
            }
            done += count;
        }
    }
    out.truncate(size);
    Ok(out)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// The opposite direction, only to test with. Numbers are added with their carry.
    struct Encoder {
        out: Vec<u8>,
        low: u64,
        range: u32,
    }

    impl Encoder {
        fn put(&mut self, most: u32, value: u32, width: u32) {
            while self.range <= 0x80_0000 {
                self.out.push((self.low >> 24) as u8);
                self.low = (self.low & 0xFF_FFFF) << 8;
                self.range <<= 8;
            }
            let step = self.range / most;
            self.low += u64::from(step * value);
            self.range = if value + width < most { step * width } else { self.range - step * value };
            if self.low >> 32 != 0 {
                self.low &= 0xFFFF_FFFF;
                for b in self.out.iter_mut().rev() {
                    *b = b.wrapping_add(1);
                    if *b != 0 {
                        break;
                    }
                }
            }
        }
    }

    impl Model {
        fn put(&mut self, code: &mut Encoder, most: u32, value: u32) {
            self.refresh();
            let known = self.starts.len();
            let found = (1..self.values.len()).find(|i| self.values[*i] == value && self.weights[*i] > 0);
            let i = found.filter(|i| *i < known - 1).unwrap_or(0);
            assert!(self.starts[i + 1] > self.starts[i]);
            code.put(WHOLE, self.starts[i], self.starts[i + 1] - self.starts[i]);
            self.weights[i] += 1;
            self.total += 1;
            if i > 0 {
                return;
            }
            if self.weights.len() >= known {
                code.put(2, u32::from(found.is_some()), 1);
            }
            match found {
                Some(i) => {
                    code.put((self.weights.len() - known + 1) as u32, (i + 1 - known) as u32, 1);
                    self.weights[i] += 2;
                    self.total += 2;
                }
                None => {
                    code.put(most, value, 1);
                    self.learn(value);
                }
            }
        }
    }

    /// Packs data with every kind of block.
    pub fn pack(data: &[u8], stops: [usize; 3]) -> Vec<u8> {
        let distance = 5000u32;
        let block = [&(256 | distance << 9).to_le_bytes()[..], &(256u32 | 6 << 19).to_le_bytes(), &[65; 4]].concat();
        let s = Settings::read(&block);
        let mut code = Encoder { out: Vec::new(), low: 0, range: 0x80 };
        let mut at = 0;
        for stop in stops {
            let mut models = Models::new(&s);
            let (mut length, mut done) = (0u32, 0u32);
            while at < stop {
                let most = distance.min(done) as usize;
                let same = |d: usize| (0..512.min(stop - at)).take_while(|i| data[at + i] == data[at + i - d]).count();
                let best = (1..=most).map(|d| (same(d), d)).max_by_key(|m| (m.0, usize::MAX - m.1)).filter(|m| m.0 >= 3);
                let last = length as usize;
                let Some((room, d)) = best else {
                    length = 0;
                    models.length[last].put(&mut code, 65, 0);
                    models.literal[at % 4].put(&mut code, 256, data[at].into());
                    (at, done) = (at + 1, done + 1);
                    continue;
                };
                let (index, count) = [(64, 512), (63, 256), (62, 192), (61, 128)].into_iter().find(|c| c.1 <= room).unwrap_or_else(|| {
                    let count = room.min(61);
                    (count as u32 - 1, count)
                });
                length = index;
                models.length[last].put(&mut code, 65, index);
                let (d, most) = (d as u32 - 1, most as u32);
                models.low.put(&mut code, 4, d & 3);
                models.high.put(&mut code, most / 1024 + 1, d >> 10);
                models.middle[(d >> 10) as usize].put(&mut code, (most / 4 + 1).min(256), d >> 2 & 255);
                (at, done) = (at + count, done + count as u32);
            }
        }
        for _ in 0..4 {
            code.out.push((code.low >> 24) as u8);
            code.low = (code.low & 0xFF_FFFF) << 8;
        }
        // The decoder leaves out the first bit of the number.
        let bits = |i: usize| code.out.get(i).copied().unwrap_or(0);
        let lead = code.out.len() - (code.out.len() - 3).min(code.out.len());
        let moved = (lead..code.out.len()).map(|i| bits(i) << 1 | bits(i + 1) >> 7);
        [block.clone(), block.clone(), block, moved.collect()].concat()
    }

    #[test]
    fn packed_data_comes_back() {
        let mut seed = 3u32;
        let mut data: Vec<u8> = Vec::new();
        for i in 0..9000u32 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            match seed >> 16 & 7 {
                0 => data.push((seed >> 24) as u8),
                1 if data.len() > 40 => data.extend_from_within(data.len() - 40..data.len() - 10),
                _ => data.extend((i / 50).to_le_bytes()),
            }
        }
        data.extend([0; 1500]);
        let stops = [data.len() / 12 * 4, data.len() / 8 * 4, data.len()];
        let packed = pack(&data, stops);
        assert!(packed.len() < data.len() / 2);
        assert!(unpack(&packed, stops).unwrap() == data);
        for at in (0..packed.len()).step_by(97) {
            let mut broken = packed.clone();
            broken[at] ^= 0x5A;
            let _ = unpack(&broken, stops);
            let _ = unpack(&packed[..at], stops);
        }
    }
}
