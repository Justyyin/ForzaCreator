//! The first of Granny's own compressions ("Oodle0"): an arithmetic coder with models that learn, and copies of
//! earlier data. Written after the public description in blendergranny and granny-ro-js.

use crate::{Error, Result, err};

/// Counts are halved when they reach this sum.
const FULL: u32 = 0x4000;
const TOP: u32 = 0x4000_0000;
const NEXT: u32 = 0x2000_0000;
const LONG: [usize; 4] = [128, 192, 256, 512];

fn damaged<T>() -> Result<T> {
    err("The compressed animation is damaged")
}

/// The part of the number line the coder is in; 31 bits
struct Span {
    low: u32,
    high: u32,
}

impl Span {
    /// Narrows the span to a part of `whole`. `shift` is called for every bit that is settled, with true if it was
    /// one in the middle.
    fn narrow(&mut self, start: u32, count: u32, whole: u32, mut shift: impl FnMut(bool, u32)) {
        let width = u64::from(self.high - self.low) + 1;
        let part = |v: u32| (width * u64::from(v) / u64::from(whole)) as u32;
        (self.low, self.high) = (self.low + part(start), self.low + part(start + count) - 1);
        loop {
            let middle = if (self.low ^ self.high) & TOP == 0 {
                false
            } else if self.low & NEXT != 0 && self.high & NEXT == 0 {
                true
            } else {
                return;
            };
            shift(middle, self.low);
            let keep = if middle { NEXT - 1 } else { TOP - 1 };
            self.low = (self.low & keep) << 1;
            self.high = (self.high & keep) << 1 | 1 | if middle { TOP } else { 0 };
        }
    }
}

struct Decoder<'a> {
    data: &'a [u8],
    bit: usize,
    code: u32,
    span: Span,
}

fn next_bit(data: &[u8], bit: &mut usize) -> u32 {
    let byte = data.get(*bit / 8).copied().unwrap_or(0);
    let value = byte >> (*bit % 8) & 1;
    *bit += 1;
    value.into()
}

impl<'a> Decoder<'a> {
    fn new(data: &'a [u8]) -> Self {
        let mut bit = 0;
        let code = (0..31).fold(0, |code, _| code << 1 | next_bit(data, &mut bit));
        Self { data, bit, code, span: Span { low: 0, high: 0x7FFF_FFFF } }
    }

    fn look(&self, whole: u32) -> Result<u32> {
        // The data is long over: the file is damaged.
        if whole == 0 || self.bit > self.data.len() * 8 + 128 || !(self.span.low..=self.span.high).contains(&self.code) {
            return damaged();
        }
        let width = u64::from(self.span.high - self.span.low) + 1;
        Ok(((u64::from(self.code - self.span.low + 1) * u64::from(whole) - 1) / width) as u32)
    }

    fn take(&mut self, start: u32, count: u32, whole: u32) {
        let Self { data, bit, code, span } = self;
        span.narrow(start, count, whole, |middle, _| {
            if middle {
                *code ^= NEXT;
            }
            *code = (*code << 1 | next_bit(data, bit)) & 0x7FFF_FFFF;
        });
    }

    fn number(&mut self, whole: u32) -> Result<u32> {
        let value = self.look(whole)?.min(whole - 1);
        self.take(value, 1, whole);
        Ok(value)
    }
}

/// Values seen so far with how often they came. The first one stands for a new value.
struct Model {
    most_values: usize,
    counts: Vec<u32>,
    values: Vec<u32>,
    total: u32,
    /// Size of the groups the counts were sorted into at the last halving
    group: usize,
    last_group: usize,
}

/// Size of a group and the start of the last one, for this many values in at most 16 groups
fn groups(values: usize) -> (usize, usize) {
    if values < 6 {
        return (1 << 15, 0);
    }
    let (mut best, mut least) = (1, usize::MAX);
    for size in (0..16).map(|i| 1usize << i) {
        let used = values.div_ceil(size).min(16);
        let last = (values - size * (used - 1)).max(size);
        if last < least {
            (best, least) = (size, last);
        }
        if size > values {
            break;
        }
    }
    (best, 15 * best)
}

impl Model {
    fn new(most_values: usize) -> Self {
        Self { most_values, counts: vec![3], values: vec![0], total: 3, group: 1, last_group: 0 }
    }

    fn halve(&mut self) {
        (self.group, self.last_group) = groups(self.counts.len());
        self.counts[0] /= 2;
        let mut i = 1;
        while i < self.counts.len() {
            if self.counts[i] <= 1 {
                self.counts.swap_remove(i);
                self.values.swap_remove(i);
            } else {
                self.counts[i] /= 2;
                i += 1;
            }
        }
        // The first of the most frequent values goes to the start of the last group in use.
        let mut best = 0;
        for i in 1..self.counts.len() {
            if best == 0 || self.counts[i] > self.counts[best] {
                best = i;
            }
        }
        if best != 0 {
            let last = self.counts.len() - 1;
            let to = if last < self.last_group { last / self.group * self.group } else { self.last_group }.max(1);
            self.counts.swap(best, to);
            self.values.swap(best, to);
        }
        if self.counts.len() - 1 != self.most_values && self.counts[0] == 0 {
            self.counts[0] = 2;
        }
        self.total = self.counts.iter().sum();
    }

    fn ready(&mut self) {
        if self.total >= FULL {
            self.halve();
        }
    }

    /// Notes that a value came; true if it is a new one, which then has to be put into `values`.
    fn count(&mut self, i: usize) -> bool {
        self.counts[i] += 1;
        self.total += 1;
        if i > 0 {
            return false;
        }
        self.counts.push(2);
        self.values.push(0);
        self.total += 2;
        if self.counts.len() - 1 == self.most_values {
            self.total -= self.counts[0];
            self.counts[0] = 0;
        }
        true
    }

    fn next(&mut self, code: &mut Decoder, most: u32) -> Result<u32> {
        self.ready();
        let look = code.look(self.total)?;
        let mut start = 0;
        let found = self.counts.iter().position(|c| {
            let here = look < start + c;
            if !here {
                start += c;
            }
            here
        });
        let Some(i) = found else { return damaged() };
        code.take(start, self.counts[i], self.total);
        if self.count(i) {
            if self.counts.len() > (self.most_values + 5) & !3 {
                return damaged();
            }
            let value = code.number(most)?;
            *self.values.last_mut().expect("just added") = value;
            return Ok(value);
        }
        Ok(self.values[i])
    }
}

/// The settings of one of the three parts
struct Settings {
    literal: u32,
    distance: u32,
    literal_values: usize,
    high_values: usize,
    lengths: [u8; 4],
}

impl Settings {
    fn read(b: &[u8; 12]) -> Self {
        let word = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        Self {
            literal: word(0) & 0x1FF,
            distance: word(0) >> 9,
            literal_values: (word(4) & 0x1FF) as usize,
            high_values: (word(4) >> 9) as usize,
            lengths: [b[11], b[10], b[9], b[8]],
        }
    }
}

struct Models {
    literal: Model,
    length: Vec<Model>,
    low: Model,
    high: Model,
}

impl Models {
    fn new(s: &Settings) -> Self {
        Self {
            literal: Model::new(s.literal_values),
            length: (0..65).map(|i| Model::new(s.lengths[(i / 16).min(3)].into())).collect(),
            low: Model::new(s.distance.min(4) as usize),
            high: Model::new(s.high_values),
        }
    }
}

/// `stops` are the ends of the three parts in the unpacked data.
pub fn unpack(data: &[u8], stops: [usize; 3]) -> Result<Vec<u8>> {
    let size = stops[2];
    if size == 0 {
        return Ok(Vec::new());
    }
    let Some((settings, data)) = data.split_at_checked(36).filter(|_| size <= 256 << 20) else {
        return Err(Error("The compressed animation is damaged".into()));
    };
    let mut code = Decoder::new(data);
    let mut out: Vec<u8> = Vec::new();
    for (settings, stop) in settings.as_chunks::<12>().0.iter().zip(stops) {
        let s = Settings::read(settings);
        let mut models = Models::new(&s);
        let (mut length, mut done) = (0, 0u32);
        while out.len() < stop.min(size) {
            length = models.length[length as usize].next(&mut code, 65)?;
            if length == 0 {
                out.push(models.literal.next(&mut code, s.literal)? as u8);
                done += 1;
                continue;
            }
            let count = if length < 61 { length as usize + 1 } else { LONG[length as usize - 61] };
            let low = models.low.next(&mut code, s.distance.min(4))?;
            let high = models.high.next(&mut code, s.distance.min(done) / 4 + 1)?;
            let distance = (high as usize) * 4 + low as usize + 1;
            if distance > out.len() || out.len() + count > size {
                return damaged();
            }
            for _ in 0..count {
                out.push(out[out.len() - distance]);
            }
            done += count as u32;
        }
    }
    Ok(out)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// The other direction, to have files for the tests
    struct Encoder {
        out: Vec<u8>,
        bit: usize,
        waiting: usize,
        span: Span,
    }

    impl Encoder {
        fn bit(&mut self, value: bool) {
            if self.bit.is_multiple_of(8) {
                self.out.push(0);
            }
            *self.out.last_mut().unwrap() |= u8::from(value) << (self.bit % 8);
            self.bit += 1;
        }
        fn settle(&mut self, value: bool) {
            self.bit(value);
            for _ in 0..std::mem::take(&mut self.waiting) {
                self.bit(!value);
            }
        }
        fn put(&mut self, start: u32, count: u32, whole: u32) {
            let mut shifts = Vec::new();
            self.span.narrow(start, count, whole, |middle, low| shifts.push((middle, low & TOP != 0)));
            for (middle, one) in shifts {
                if middle { self.waiting += 1 } else { self.settle(one) }
            }
        }
        fn value(&mut self, model: &mut Model, value: u32, most: u32) {
            model.ready();
            let i = (1..model.values.len()).find(|i| model.values[*i] == value).unwrap_or(0);
            self.put(model.counts[..i].iter().sum(), model.counts[i], model.total);
            if model.count(i) {
                assert!(value < most);
                self.put(value, 1, most);
                *model.values.last_mut().unwrap() = value;
            }
        }
    }

    pub fn pack(data: &[u8], stops: [usize; 3]) -> Vec<u8> {
        const DISTANCE: u32 = 4000;
        let head: Vec<u8> = [256 | DISTANCE << 9, 256 | (DISTANCE / 4 + 1) << 9, 0x4141_4141u32].iter().flat_map(|v| v.to_le_bytes()).collect();
        let mut e = Encoder { out: Vec::new(), bit: 0, waiting: 0, span: Span { low: 0, high: 0x7FFF_FFFF } };
        let mut at = 0;
        for stop in stops {
            let s = Settings::read(head[..].try_into().unwrap());
            let mut models = Models::new(&s);
            let (mut last, mut done) = (0usize, 0u32);
            while at < stop {
                let same = |d: usize| (0..61.min(stop - at)).take_while(|i| data[at + i] == data[at + i - d]).count();
                let farthest = at.min((s.distance.min(done) / 4 * 4) as usize);
                let (length, distance) = (1..=farthest).map(|d| (same(d), d)).max_by_key(|m| (m.0, std::cmp::Reverse(m.1))).unwrap_or((0, 0));
                let symbol = if length >= 3 { length as u32 - 1 } else { 0 };
                e.value(&mut models.length[last], symbol, 65);
                last = symbol as usize;
                if symbol == 0 {
                    e.value(&mut models.literal, data[at].into(), s.literal);
                    (at, done) = (at + 1, done + 1);
                } else {
                    e.value(&mut models.low, (distance as u32 - 1) % 4, 4);
                    e.value(&mut models.high, (distance as u32 - 1) / 4, s.distance.min(done) / 4 + 1);
                    (at, done) = (at + length, done + length as u32);
                }
            }
        }
        e.waiting += 1;
        let one = e.span.low & NEXT != 0;
        e.settle(one);
        [head.repeat(3), e.out].concat()
    }

    #[test]
    fn packed_data_comes_back() {
        let mut seed = 5u32;
        let mut random = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed >> 24
        };
        let text: Vec<u8> = (0..30_000usize).map(|i| if i % 700 < 400 { (i % 90) as u8 } else { (random() % 7 * (i as u32 / 5000 + 1)) as u8 }).collect();
        let noise: Vec<u8> = (0..20_000).map(|_| random() as u8).collect();
        for data in [&text[..], &noise, b"a", &[0; 5000]] {
            let stops = [data.len() / 3, data.len() / 2, data.len()];
            let packed = pack(data, stops);
            assert!(unpack(&packed, stops).unwrap() == data);
            for cut in [0, 20, 36, packed.len() / 2] {
                let _ = unpack(&packed[..cut], stops);
            }
            let mut broken = packed.clone();
            broken[36] ^= 0x5A;
            let _ = unpack(&broken, stops);
        }
        assert!(pack(&text, [0, 0, text.len()]).len() < text.len() / 2);
    }
}
