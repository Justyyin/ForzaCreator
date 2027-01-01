//! Single sounds of a game louder, quieter or off: sounds in FMOD banks, WAV and Ogg files. Nothing moves in the
//! files, so every length and place stays as the game expects it.

use crate::{Result, err, vorbis::{Setup, Setups}};
use std::{fs::File, io::{Read, Seek, SeekFrom}, path::Path};

/// What a sound belongs to
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Kind {
    Transmission,
    Turbo,
    Backfire,
    Engine,
    Tires,
    Wind,
    Weather,
    Crash,
    Horn,
    Traffic,
    Steps,
    Weapons,
    Voice,
    Crowd,
    Nature,
    Radio,
    Menu,
    Other,
}

/// Kind, name, what it is, and the words in names that tell it. The first match counts.
pub const KINDS: [(Kind, &str, &str, &[&str]); 18] = [
    (Kind::Transmission, "Transmission and gears", "Whine of the gearbox, shifting and the differential", &["gear", "gears", "gearbox", "transmission", "trans", "whine", "shift", "shifter", "differential", "drivetrain", "driveline", "clutch", "straightcut"]),
    (Kind::Turbo, "Turbo and supercharger", "Spooling, blow-off valve and flutter", &["turbo", "turbos", "supercharger", "blowoff", "bov", "wastegate", "flutter", "spool", "boost"]),
    (Kind::Backfire, "Backfire", "Pops and bangs from the exhaust", &["backfire", "backfires", "pop", "pops", "crackle", "crackles", "bang", "antilag"]),
    (Kind::Tires, "Tires and road", "Squealing, rolling and gravel", &["tire", "tires", "tyre", "tyres", "skid", "squeal", "screech", "roll", "rolling", "road", "gravel", "surface", "surfaces"]),
    (Kind::Crash, "Crashes", "Impacts, scratching and things that break", &["impact", "impacts", "collision", "collisions", "crash", "crashes", "scrape", "debris", "smash", "smashable", "breakable", "breakables", "glass"]),
    (Kind::Horn, "Horns and sirens", "Horns, sirens and alarms", &["horn", "horns", "siren", "sirens", "alarm"]),
    (Kind::Voice, "Voices", "Everything that is spoken", &["voice", "voices", "vo", "dialogue", "dialog", "speech", "navigator", "satnav", "pacenotes", "anna"]),
    (Kind::Crowd, "Crowds and festivals", "Cheering and audience", &["crowd", "crowds", "cheer", "audience", "festival"]),
    (Kind::Radio, "Radio and music", "Songs and jingles", &["radio", "music", "song", "songs", "stinger", "jingle", "soundtrack"]),
    (Kind::Menu, "Menus", "Clicks, messages and prizes", &["ui", "menu", "menus", "frontend", "hud", "notification", "button", "click", "reward"]),
    (Kind::Traffic, "Traffic", "Other cars, trains and aircraft", &["traffic", "train", "aircraft", "helicopter", "plane", "drone"]),
    (Kind::Weapons, "Weapons", "Shots, reloading and explosions", &["weapon", "weapons", "gun", "shot", "shots", "reload", "explosion", "explosions", "fire"]),
    (Kind::Steps, "Steps", "Footsteps and clothes", &["foot", "footstep", "footsteps", "step", "steps", "cloth"]),
    (Kind::Weather, "Rain and thunder", "Rain on the roof, thunder and storms", &["rain", "thunder", "storm", "weather", "snow"]),
    (Kind::Wind, "Wind", "Wind at speed and in the trees", &["wind", "aero", "gust"]),
    (Kind::Engine, "Engine and exhaust", "The engine itself. Without it cars are silent", &["engine", "engines", "eng", "exhaust", "intake", "induction", "idle", "ignition", "starter", "rev", "onload", "offload", "ramp"]),
    (Kind::Nature, "Surroundings", "Birds, water and the city", &["amb", "ambience", "ambient", "ambiences", "bird", "birds", "forest", "river", "ocean", "water", "wildlife", "animal", "city", "environment"]),
    (Kind::Other, "Other sounds", "Sounds whose names do not say what they are", &[]),
];

impl Kind {
    pub fn name(self) -> &'static str {
        KINDS.iter().find(|k| k.0 == self).map_or("", |k| k.1)
    }
    pub fn about(self) -> &'static str {
        KINDS.iter().find(|k| k.0 == self).map_or("", |k| k.2)
    }
}

/// What a sound is, by its own name or that of its bank
pub fn kind_of(name: &str, bank: &str) -> Kind {
    let find = |text: &str| {
        let words = crate::tune::words(text);
        KINDS.iter().find(|k| words.iter().any(|w| k.3.contains(&w.as_str()))).map(|k| k.0)
    };
    find(name).or_else(|| find(bank.rsplit(['/', '\\']).next().unwrap_or(bank))).unwrap_or(Kind::Other)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    pub name: String,
    pub rate: u32,
    pub channels: u32,
    /// Length in samples
    pub samples: u32,
    /// Number of the Vorbis setup it was made with, or 0
    pub setup: u32,
    /// Where its data is in the file
    start: u64,
    size: u64,
}

impl Sound {
    pub fn seconds(&self) -> f32 {
        self.samples as f32 / self.rate.max(1) as f32
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bank {
    codec: u32,
    pub sounds: Vec<Sound>,
}

const RATES: [u32; 11] = [4000, 8000, 11000, 11025, 16000, 22050, 24000, 32000, 44100, 48000, 96000];

fn u32_at(d: &[u8], at: usize) -> Result<u32> {
    match d.get(at..at + 4) {
        Some(b) => Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        None => err("The bank ends too soon"),
    }
}

/// Where the sounds start in a bank: behind the head of a RIFF file, or at once
fn find(file: &mut (impl Read + Seek), length: u64) -> Result<u64> {
    let mut head = vec![0; length.min(4 << 20) as usize];
    file.seek(SeekFrom::Start(0))?;
    file.read_exact(&mut head)?;
    if let Some(at) = head.windows(4).position(|w| w == b"FSB5") {
        return Ok(at as u64);
    }
    // Further back: along the pieces of the RIFF file
    if head.starts_with(b"RIFF") {
        let mut at = 12;
        while at + 8 < length {
            let mut piece = [0; 8];
            file.seek(SeekFrom::Start(at))?;
            file.read_exact(&mut piece)?;
            let size = u64::from(u32::from_le_bytes([piece[4], piece[5], piece[6], piece[7]]));
            if &piece[..4] == b"SND " {
                let mut start = vec![0; size.min(4096) as usize];
                file.read_exact(&mut start)?;
                if let Some(i) = start.windows(4).position(|w| w == b"FSB5") {
                    return Ok(at + 8 + i as u64);
                }
            }
            at += 8 + size + (size & 1);
        }
    }
    err("There are no recordings in this bank. They are in the one that ends in .assets.bank or .streams.bank")
}

impl Bank {
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path)?;
        let length = file.metadata()?.len();
        Self::read(&mut file, length)
    }

    /// Reads only the list, so large banks open at once.
    pub fn read(file: &mut (impl Read + Seek), length: u64) -> Result<Self> {
        let at = find(file, length)?;
        file.seek(SeekFrom::Start(at))?;
        let mut head = [0; 0x3C];
        file.read_exact(&mut head)?;
        let [version, count, heads, names, data, codec] = [4, 8, 12, 16, 20, 24].map(|o| u32_at(&head, o).unwrap_or(0));
        let size = if version == 0 { 0x40 } else { 0x3C };
        let (list, all) = (u64::from(heads) + u64::from(names), u64::from(data));
        if count > 200_000 || at + size + list + all > length + 64 {
            return err("The bank is damaged or encrypted");
        }
        file.seek(SeekFrom::Start(at + size))?;
        let mut d = vec![0; list as usize];
        file.read_exact(&mut d)?;
        let begin = at + size + list;
        let (mut p, mut sounds) = (0, Vec::with_capacity(count as usize));
        for _ in 0..count {
            let v = u64::from(u32_at(&d, p)?) | u64::from(u32_at(&d, p + 4)?) << 32;
            p += 8;
            let mut s = Sound { name: String::new(), rate: RATES.get((v >> 1 & 15) as usize).copied().unwrap_or(0), channels: [1, 2, 6, 8][(v >> 5 & 1) as usize], samples: (v >> 34) as u32, setup: 0, start: (v >> 6 & 0x0FFF_FFFF) * 16, size: 0 };
            let mut more = v & 1 != 0;
            while more {
                let c = u32_at(&d, p)?;
                more = c & 1 != 0;
                match c >> 25 {
                    1 => s.channels = u32::from(*d.get(p + 4).unwrap_or(&1)),
                    2 => s.rate = u32_at(&d, p + 4)?,
                    11 => s.setup = u32_at(&d, p + 4)?,
                    _ => {}
                }
                p += 4 + (c >> 1 & 0x00FF_FFFF) as usize;
            }
            sounds.push(s);
        }
        let mut starts: Vec<u64> = sounds.iter().map(|s| s.start).chain([all]).collect();
        starts.sort_unstable();
        for (i, s) in sounds.iter_mut().enumerate() {
            let end = starts[starts.partition_point(|e| *e <= s.start).min(starts.len() - 1)];
            s.size = end.saturating_sub(s.start);
            s.start += begin;
            s.name = format!("Sound {}", i + 1);
            if names > 0 && let Ok(o) = u32_at(&d, heads as usize + 4 * i) {
                let text = d.get(heads as usize + o as usize..).unwrap_or(&[]);
                let text = &text[..text.iter().position(|b| *b == 0).unwrap_or(0)];
                if !text.is_empty() {
                    s.name = String::from_utf8_lossy(text).into_owned();
                }
            }
        }
        Ok(Self { codec, sounds })
    }

    /// Whether sounds of this kind can be made silent
    pub fn can(&self) -> Result<()> {
        match self.codec {
            1..=5 | 7 | 15 | 16 => Ok(()),
            c => err(format!("Sounds of kind {c} cannot be changed here")),
        }
    }

    /// Makes sounds silent in the bytes of the bank.
    pub fn mute(&self, file: &mut [u8], which: &[usize]) -> Result<()> {
        self.can()?;
        for s in which.iter().filter_map(|i| self.sounds.get(*i)) {
            let Some(data) = file.get_mut(s.start as usize..(s.start + s.size) as usize) else { return err("This is not the bank the list is from") };
            if self.codec != 15 {
                data.fill(0);
                continue;
            }
            packets(data, silence);
        }
        Ok(())
    }

    /// Whether a sound can get louder or quieter, and not only silent
    pub fn can_change(&self, sound: usize, setups: &Setups) -> bool {
        match self.codec {
            1..=5 | 16 => true,
            15 => self.sounds.get(sound).is_some_and(|s| setups.contains_key(&s.setup)),
            _ => false,
        }
    }

    /// Gives sounds another volume: 1 is as before, 0 is silent.
    pub fn volume(&self, file: &mut [u8], which: &[(usize, f32)], setups: &Setups) -> Result<()> {
        for (i, factor) in which {
            let Some(s) = self.sounds.get(*i).filter(|_| *factor != 1.0) else { continue };
            if *factor <= 0.0 {
                self.mute(file, &[*i])?;
                continue;
            }
            if !self.can_change(*i, setups) {
                return err(format!("{} can only be turned off: what its sounds are made with was not found in the programs of the game", s.name));
            }
            let Some(data) = file.get_mut(s.start as usize..(s.start + s.size) as usize) else { return err("This is not the bank the list is from") };
            match self.codec {
                15 => {
                    if let Some(setup) = setups.get(&s.setup) {
                        packets(data, |p| _ = setup.change(p, *factor));
                    }
                }
                16 => adpcm(data, *factor),
                1 => data.iter_mut().for_each(|b| *b = scaled(f32::from(*b as i8), *factor, 127.0) as i8 as u8),
                c => scale(data, [16, 24, 32, 0][c as usize - 2], *factor),
            }
        }
        Ok(())
    }
}

/// Every packet of Vorbis in a bank; each stands behind its size.
fn packets(data: &mut [u8], mut work: impl FnMut(&mut [u8])) {
    let mut p = 0;
    while p + 2 <= data.len() {
        let size = usize::from(u16::from_le_bytes([data[p], data[p + 1]]));
        p += 2;
        if size == 0 || p + size > data.len() {
            break;
        }
        work(&mut data[p..p + size]);
        p += size;
    }
}

fn scaled(v: f32, factor: f32, most: f32) -> i32 {
    (v * factor).clamp(-most - 1.0, most).round() as i32
}

/// Samples with these bits; 0 bits are floats.
fn scale(sound: &mut [u8], bits: u16, factor: f32) {
    match bits {
        8 => sound.iter_mut().for_each(|b| *b = (scaled(f32::from(*b) - 128.0, factor, 127.0) + 128) as u8),
        16 => sound.as_chunks_mut::<2>().0.iter_mut().for_each(|b| *b = (scaled(f32::from(i16::from_le_bytes(*b)), factor, 32767.0) as i16).to_le_bytes()),
        24 => sound.as_chunks_mut::<3>().0.iter_mut().for_each(|b| {
            let v = i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8;
            b.copy_from_slice(&scaled(v as f32, factor, 8_388_607.0).to_le_bytes()[..3]);
        }),
        32 => sound.as_chunks_mut::<4>().0.iter_mut().for_each(|b| *b = ((f64::from(i32::from_le_bytes(*b)) * f64::from(factor)) as i32).to_le_bytes()),
        _ => sound.as_chunks_mut::<4>().0.iter_mut().for_each(|b| *b = (f32::from_le_bytes(*b) * factor).clamp(-1.0, 1.0).to_le_bytes()),
    }
}

const STEPS: [[i32; 2]; 7] = [[0, 0], [60, 0], [122, 60], [115, 52], [98, 55], [0, 0], [0, 0]];

/// One number of the small format after the other: 256 samples of a channel in 140 bytes
fn unpack(frame: &[u8; 140]) -> [i32; 256] {
    let word = |at: usize| u32::from_le_bytes([frame[at], frame[at + 1], frame[at + 2], frame[at + 3]]);
    let half = |at: usize| i32::from(i16::from_le_bytes([frame[at], frame[at + 1]]));
    let (kinds, shifts, mut one, mut two) = (word(0), word(4), half(8), half(10));
    let mut out = [0; 256];
    for (i, o) in out.iter_mut().enumerate() {
        let part = i / 32;
        let [a, b] = STEPS[(kinds >> (part * 4) & 15) as usize % 7];
        let nibble = (word(12 + i / 8 * 4) >> (i % 8 * 4) & 15) << 28;
        let v = (((nibble as i32) >> (22 - (shifts >> (part * 4) & 15))) - two * b + one * a) >> 6;
        *o = v.clamp(-32768, 32767);
        (two, one) = (one, *o);
    }
    out
}

/// Another volume for that format. The way each part is foretold stays, only its distances are made anew.
fn adpcm(data: &mut [u8], factor: f32) {
    for frame in data.as_chunks_mut::<140>().0 {
        let want = unpack(frame).map(|v| scaled(v as f32, factor, 32767.0));
        let half = |at: usize| scaled(f32::from(i16::from_le_bytes([frame[at], frame[at + 1]])), factor, 32767.0);
        let (mut one, mut two) = (half(8), half(10));
        frame[8..10].copy_from_slice(&(one as i16).to_le_bytes());
        frame[10..12].copy_from_slice(&(two as i16).to_le_bytes());
        let kinds = u32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]);
        let mut shifts = 0u32;
        for (part, list) in want.chunks(32).enumerate() {
            let [a, b] = STEPS[(kinds >> (part * 4) & 15) as usize % 7];
            let mut best = (i64::MAX, 0, [0u8; 32], one, two);
            for shift in 0..16u32 {
                let (mut p, mut q, mut wrong, mut codes) = (one, two, 0i64, [0u8; 32]);
                for (c, w) in codes.iter_mut().zip(list) {
                    let expected = p * a - q * b;
                    // A step is 2^(6 + shift) in units of 1/64.
                    let step = 64i32 << shift;
                    let n = ((w * 64 - expected + step / 2).div_euclid(step)).clamp(-8, 7);
                    let v = ((n * step + expected) >> 6).clamp(-32768, 32767);
                    wrong += i64::from(v - w).pow(2);
                    *c = (n & 15) as u8;
                    (q, p) = (p, v);
                }
                if wrong < best.0 {
                    best = (wrong, shift, codes, p, q);
                }
            }
            shifts |= best.1 << (part * 4);
            (one, two) = (best.3, best.4);
            for (i, pair) in best.2.chunks(2).enumerate() {
                frame[12 + part * 16 + i] = pair[0] | pair[1] << 4;
            }
        }
        frame[4..8].copy_from_slice(&shifts.to_le_bytes());
    }
}

/// A packet of Vorbis without sound: no channel has a curve, so all of them are silent. Which block it is stays, and
/// with that its length.
fn silence(packet: &mut [u8]) {
    if let [first, rest @ ..] = packet {
        // Bit 0: sound. Bit 1: short or long block. Bits 2 and 3: the blocks around a long one.
        *first &= if *first & 2 != 0 { 0x0F } else { 0 };
        rest.fill(0);
    }
}

/// Makes a whole file silent; its length stays.
pub fn mute_file(name: &str, data: &[u8]) -> Result<Vec<u8>> {
    let mut out = data.to_vec();
    if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WAVE") {
        let (mut at, mut bits) = (12, 16);
        while at + 8 <= data.len() {
            let size = u32_at(data, at + 4)? as usize;
            match &data[at..at + 4] {
                b"fmt " => bits = data.get(at + 22).copied().unwrap_or(16),
                b"data" => {
                    let end = (at + 8 + size).min(data.len());
                    out[at + 8..end].fill(if bits == 8 { 0x80 } else { 0 });
                    return Ok(out);
                }
                _ => {}
            }
            at += 8 + size + (size & 1);
        }
        return err(format!("{name} has no sound in it"));
    }
    if data.starts_with(b"OggS") {
        // Heads of the stream have bit 0 set.
        edit_ogg(name, &mut out, |p| {
            if p.first().is_some_and(|b| b & 1 == 0) {
                silence(p);
            }
        })?;
        return Ok(out);
    }
    let bank = Bank::read(&mut std::io::Cursor::new(data), data.len() as u64).map_err(|_| crate::Error(format!("{name}: only WAV, Ogg Vorbis and FMOD banks can be made silent")))?;
    bank.mute(&mut out, &(0..bank.sounds.len()).collect::<Vec<_>>())?;
    Ok(out)
}

/// Makes a WAV or Ogg Vorbis louder or quieter.
pub fn louder(name: &str, data: &[u8], factor: f32) -> Result<Vec<u8>> {
    if factor <= 0.0 {
        return mute_file(name, data);
    }
    let fail = || crate::Error(format!("{name}: only WAV with 8, 16, 24 or 32 bits and Ogg Vorbis can get another volume. Other sounds can be turned off"));
    let mut out = data.to_vec();
    if data.starts_with(b"OggS") {
        // The head of the stream tells the channels, the third packet how the others are read.
        let (mut setup, mut channels) = (None, 1);
        edit_ogg(name, &mut out, |p| {
            if p.starts_with(b"\x01vorbis") {
                channels = u32::from(p.get(11).copied().unwrap_or(1));
            } else if p.starts_with(b"\x05vorbis") {
                setup = Setup::read(p, channels).ok().map(|s| s.0);
            } else if let Some(s) = &setup {
                s.change(p, factor);
            }
        })?;
        return if setup.is_some() { Ok(out) } else { Err(fail()) };
    }
    if !data.starts_with(b"RIFF") || data.get(8..12) != Some(b"WAVE") {
        return Err(fail());
    }
    let (mut at, mut form) = (12, (0u16, 0u16));
    while at + 8 <= data.len() {
        let size = u32_at(data, at + 4)? as usize;
        if &data[at..at + 4] == b"fmt " && data.len() >= at + 24 {
            form = (u16::from_le_bytes([data[at + 8], data[at + 9]]), u16::from_le_bytes([data[at + 22], data[at + 23]]));
            if form.0 == 0xFFFE && data.len() >= at + 34 {
                form.0 = u16::from_le_bytes([data[at + 32], data[at + 33]]);
            }
        } else if &data[at..at + 4] == b"data" {
            let sound = &mut out[at + 8..(at + 8 + size).min(data.len())];
            match form {
                (1, bits @ (8 | 16 | 24 | 32)) => scale(sound, bits, factor),
                (3, 32) => scale(sound, 0, factor),
                _ => return Err(fail()),
            }
            return Ok(out);
        }
        at += 8 + size + (size & 1);
    }
    Err(fail())
}

/// Changes the packets of an Ogg file; each keeps its size.
fn edit_ogg(name: &str, data: &mut [u8], mut work: impl FnMut(&mut [u8])) -> Result<()> {
    if !data.windows(7).take(256).any(|w| w == b"\x01vorbis") {
        return err(format!("{name} is not Vorbis"));
    }
    let mut at = 0;
    // Bytes of the packet that goes on from the page before
    let mut packet: Vec<usize> = Vec::new();
    while data.get(at..at + 4) == Some(b"OggS") {
        let count = usize::from(*data.get(at + 26).unwrap_or(&0));
        let Some(sizes) = data.get(at + 27..at + 27 + count).map(<[u8]>::to_vec) else { return err(format!("{name} ends too soon")) };
        let body = at + 27 + count;
        let end = body + sizes.iter().map(|s| usize::from(*s)).sum::<usize>();
        if end > data.len() {
            return err(format!("{name} ends too soon"));
        }
        let mut p = body;
        for s in sizes {
            packet.extend(p..p + usize::from(s));
            p += usize::from(s);
            if s < 255 {
                let mut bytes: Vec<u8> = packet.iter().map(|i| data[*i]).collect();
                work(&mut bytes);
                packet.iter().zip(bytes).for_each(|(i, b)| data[*i] = b);
                packet.clear();
            }
        }
        // A packet that goes on in the next page is changed there; the sum is made for both at the end.
        at = end;
    }
    let mut at = 0;
    while data.get(at..at + 4) == Some(b"OggS") {
        let count = usize::from(data[at + 26]);
        let end = at + 27 + count + data[at + 27..at + 27 + count].iter().map(|s| usize::from(*s)).sum::<usize>();
        data[at + 22..at + 26].fill(0);
        let sum = data[at..end].iter().fold(0u32, |c, b| (0..8).fold(c ^ u32::from(*b) << 24, |c, _| if c >> 31 == 1 { c << 1 ^ 0x04C1_1DB7 } else { c << 1 }));
        data[at + 22..at + 26].copy_from_slice(&sum.to_le_bytes());
        at = end;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bank with sounds: name and packets or bytes
    fn bank(codec: u32, sounds: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let (mut heads, mut data, mut texts) = (Vec::new(), Vec::new(), Vec::new());
        for (name, d) in sounds {
            let v = 9u64 << 1 | (data.len() as u64 / 16) << 6 | 480u64 << 34;
            heads.extend(v.to_le_bytes());
            data.extend(d);
            data.resize(data.len().next_multiple_of(32), 0);
            texts.extend(((sounds.len() * 4 + texts.len()) as u32).to_le_bytes());
            let _ = name;
        }
        // Names behind their places
        let mut names = Vec::new();
        let mut at = sounds.len() * 4;
        for (name, _) in sounds {
            names.extend((at as u32).to_le_bytes());
            at += name.len() + 1;
        }
        for (name, _) in sounds {
            names.extend(name.as_bytes());
            names.push(0);
        }
        let mut out = b"RIFF\0\0\0\0FEV SND \0\0\0\0".to_vec();
        out.extend(b"FSB5");
        for v in [1, sounds.len() as u32, heads.len() as u32, names.len() as u32, data.len() as u32, codec] {
            out.extend(v.to_le_bytes());
        }
        out.resize(20 + 0x3C, 0);
        out.extend(heads);
        out.extend(names);
        out.extend(data);
        out
    }

    #[test]
    fn single_sounds_go_silent() {
        let packets = [5u16.to_le_bytes().to_vec(), vec![0xFE, 1, 2, 3, 4], 3u16.to_le_bytes().to_vec(), vec![0xFC, 9, 9]].concat();
        let data = bank(15, &[("Gearbox_Whine_01", packets.clone()), ("Engine_OnLoad", packets.clone())]);
        let list = Bank::read(&mut std::io::Cursor::new(&data), data.len() as u64).unwrap();
        assert_eq!(list.sounds.iter().map(|s| (s.name.as_str(), s.rate, s.samples)).collect::<Vec<_>>(), [("Gearbox_Whine_01", 48000, 480), ("Engine_OnLoad", 48000, 480)]);
        assert_eq!(kind_of(&list.sounds[0].name, ""), Kind::Transmission);
        assert_eq!(kind_of(&list.sounds[1].name, "GLB_Transmission.bank"), Kind::Engine);
        assert_eq!(kind_of("Sound 3", "audio/GLB_RadioPressStart.assets.bank"), Kind::Radio);
        let mut new = data.clone();
        list.mute(&mut new, &[0]).unwrap();
        let at = list.sounds[0].start as usize;
        assert_eq!(new[at..at + 12], [5, 0, 0x0E, 0, 0, 0, 0, 3, 0, 0, 0, 0]);
        assert_eq!((new.len(), &new[list.sounds[1].start as usize..]), (data.len(), &data[list.sounds[1].start as usize..]));
        let plain = bank(2, &[("a", vec![7; 64])]);
        assert!(mute_file("a.bank", &plain).unwrap().ends_with(&[0; 64]));
        assert!(mute_file("a.bank", &bank(11, &[("a", vec![7; 64])])).is_err());
        for cut in 0..data.len() {
            let _ = Bank::read(&mut std::io::Cursor::new(&data[..cut]), cut as u64);
        }
    }

    #[test]
    fn sounds_get_another_volume() {
        let none = Setups::new();
        let plain = bank(2, &[("a", [1000i16.to_le_bytes(), (-400i16).to_le_bytes()].concat())]);
        let list = Bank::read(&mut std::io::Cursor::new(&plain), plain.len() as u64).unwrap();
        let mut new = plain.clone();
        list.volume(&mut new, &[(0, 0.5)], &none).unwrap();
        let at = list.sounds[0].start as usize;
        assert_eq!(new[at..at + 4], [500i16.to_le_bytes(), (-200i16).to_le_bytes()].concat());
        // Without its setup a Vorbis sound can only be turned off.
        let v = bank(15, &[("a", vec![5, 0, 0xFE, 1, 2, 3, 4])]);
        let list = Bank::read(&mut std::io::Cursor::new(&v), v.len() as u64).unwrap();
        assert!(!list.can_change(0, &none) && list.volume(&mut v.clone(), &[(0, 0.5)], &none).is_err());
        assert!(list.volume(&mut v.clone(), &[(0, 0.0)], &none).is_ok());
        // A tone in the small format: foretold from the two samples before
        let mut frame = [0u8; 140];
        frame[..4].copy_from_slice(&0x2222_2222u32.to_le_bytes());
        frame[4..8].copy_from_slice(&0x7777_7777u32.to_le_bytes());
        (12..140).for_each(|i| frame[i] = [0x12, 0x31, 0x0F, 0xED, 0xCE, 0xF1][i % 6]);
        let before = unpack(&frame);
        let loud = before.iter().map(|v| v.abs()).max().unwrap();
        assert!(loud > 500, "{loud}");
        for factor in [0.3, 0.5, 2.0] {
            let mut new = frame;
            adpcm(&mut new, factor);
            let wrong = unpack(&new).iter().zip(before).map(|(n, b)| (*n as f32 - b as f32 * factor).abs()).fold(0.0, f32::max);
            assert!(wrong < loud as f32 * factor * 0.1, "{factor}: {wrong} of {loud}");
        }
    }

    #[test]
    fn files_go_silent() {
        let wav = [&b"RIFF\x2C\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xBB\0\0\0\x77\x01\0\x02\0\x10\0data\x04\0\0\0"[..], &[1, 2, 3, 4]].concat();
        let new = mute_file("a.wav", &wav).unwrap();
        assert!(new.len() == wav.len() && new.ends_with(&[0; 4]) && new[..44] == wav[..44]);
        assert_eq!(louder("a.wav", &wav, 2.0).unwrap()[44..], [2, 4, 6, 8]);
        assert!(mute_file("a.mp3", b"ID3aaaaaaaaaaaaaaaaaaaaa").is_err());
    }
}
