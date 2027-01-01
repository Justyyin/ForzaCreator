//! Compiled particle effects of the game (`.pkfx`): rain, snow, smoke, sparks and flames. The number of particles, curves
//! over their life and values for each effect can be changed without the editor the effects were made with.

use crate::{Result, err};
use std::ops::Range;

const MAGIC: u32 = 0xCA00_0B11;
/// Gets a number from the game, and multiplies two numbers
const LOAD: u8 = 0x69;
const MULTIPLY: u8 = 0x74;
/// The games lower this number when the computer is too slow. It is part of every formula for how many particles appear.
const RATE: &str = "__a_GameAutoperfEmissionRate";

fn word(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}
fn float(data: &[u8], at: usize) -> f32 {
    word(data, at).map_or(0.0, f32::from_bits)
}
fn put(data: &mut [u8], at: usize, value: f32) {
    data[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

/// Values over the life of a particle, such as its size or how solid it is
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    record: usize,
    times: usize,
    values: usize,
    tangents: Option<usize>,
    pub count: usize,
    /// Numbers at each point
    pub width: usize,
    pub points: Vec<(f32, Vec<f32>)>,
}

/// A value an effect starts with, if the game does not give another one
#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    record: usize,
    at: usize,
    pub name: String,
    pub value: [f32; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    head: Vec<u8>,
    records: Vec<Vec<u8>>,
    /// Names, as the file has them
    tail: Vec<u8>,
    names: Vec<String>,
    pub curves: Vec<Curve>,
    pub settings: Vec<Setting>,
}

/// Fields of a record: number, and where its content is
fn fields(kind: &str, record: &[u8]) -> Option<Vec<(u16, Range<usize>)>> {
    let count = u16::from_le_bytes([*record.get(5)?, *record.get(6)?]);
    let (mut at, mut out) = (7, Vec::new());
    for _ in 0..count {
        let key = u16::from_le_bytes([*record.get(at)?, *record.get(at + 1)?]);
        at += 2;
        let list = |at: usize, each: usize| Some(4 + word(record, at)? as usize * each);
        let size = match (kind, key) {
            ("CCompilerBlobCache", 0 | 1) => 4,
            ("CCompilerBlobCache", _) => list(at, 4)?,
            ("CResourceDescriptor_Curve", 9..=11) => list(at, 4)?,
            ("CResourceDescriptor_Curve", 1..=8) => 4,
            _ => return None,
        };
        (at + size <= record.len()).then_some(())?;
        out.push((key, at..at + size));
        at += size;
    }
    (at == record.len()).then_some(out)
}

impl Effect {
    pub fn read(data: &[u8]) -> Result<Self> {
        Self::parse(data).ok_or_else(|| crate::Error("This is no compiled particle effect, or a version this app does not know".into()))
    }

    fn parse(data: &[u8]) -> Option<Self> {
        if word(data, 0)? != MAGIC {
            return None;
        }
        let (count, kinds, names_at) = (word(data, 12)? as usize, word(data, 16)? as usize, word(data, 20)? as usize);
        if count > data.len() / 4 || kinds > data.len() / 8 {
            return None;
        }
        let mut at = names_at + 4;
        let mut names = Vec::new();
        for _ in 0..word(data, names_at)? {
            let mut size = usize::from(*data.get(at)?);
            at += 1;
            if size & 0x80 != 0 {
                size = (size & 0x7F) << 8 | usize::from(*data.get(at)?);
                at += 1;
            }
            names.push(String::from_utf8_lossy(data.get(at..at + size)?).into_owned());
            at += size;
        }
        let start = 28 + 8 * kinds;
        let (mut at, mut records) = (start, Vec::new());
        for _ in 0..count {
            let size = word(data, at)? as usize;
            records.push(data.get(at + 4..at + 4 + size).filter(|r| r.len() >= 7)?.to_vec());
            at += 4 + size;
        }
        if at != names_at {
            return None;
        }
        let mut out = Self { head: data[..start].to_vec(), records, tail: data[names_at..].to_vec(), names, curves: Vec::new(), settings: Vec::new() };
        out.look();
        Some(out)
    }

    fn kind(&self, record: usize) -> &str {
        word(&self.records[record], 1).and_then(|i| self.names.get(i as usize)).map_or("", String::as_str)
    }

    fn look(&mut self) {
        for i in 0..self.records.len() {
            let r = &self.records[i];
            match self.kind(i) {
                "CResourceDescriptor_Curve" => {
                    let Some(list) = fields("CResourceDescriptor_Curve", r) else { continue };
                    let of = |key: u16| list.iter().find(|f| f.0 == key).map(|f| (f.1.start + 4, (f.1.len() - 4) / 4));
                    let (Some((times, count)), Some((values, all))) = (of(9), of(10)) else { continue };
                    if count == 0 || all % count != 0 {
                        continue;
                    }
                    let width = all / count;
                    let points = (0..count).map(|p| (float(r, times + p * 4), (0..width).map(|w| float(r, values + (p * width + w) * 4)).collect())).collect();
                    self.curves.push(Curve { record: i, times, values, tangents: of(11).filter(|t| t.1 == all * 2).map(|t| t.0), count, width, points });
                }
                "CParticleAttributeDeclaration" => {
                    // Name, then fields of many kinds. The value to start with has number 17 and stands before the limits (35 and 47).
                    let Some(name) = word(r, 9).and_then(|n| self.names.get(n as usize)).cloned() else { continue };
                    let mark = |at: usize, key: u8| r.get(at..at + 2) == Some(&[key, 0]);
                    let found = (13..r.len().saturating_sub(17)).find(|a| mark(*a, 17) && (a + 18 == r.len() || mark(a + 18, 35) || mark(a + 18, 47) || mark(a + 18, 55)));
                    if let Some(at) = found {
                        let value = [0, 1, 2, 3].map(|n| float(r, at + 2 + n * 4));
                        if value.iter().all(|v| v.is_finite()) {
                            self.settings.push(Setting { record: i, at: at + 2, name, value });
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Pictures the effect draws its particles with
    pub fn pictures(&self) -> Vec<&str> {
        self.names.iter().map(String::as_str).filter(|n| [".tif", ".dds", ".png", ".tga"].iter().any(|e| n.to_lowercase().ends_with(e))).collect()
    }

    /// Programs that decide how many particles appear: record, place in its code, and the register with the number
    fn sources(&self) -> Vec<(usize, Vec<(usize, [u8; 4])>)> {
        let mut out = Vec::new();
        for i in 0..self.records.len() {
            let Some(p) = Program::read(self, i) else { continue };
            let wanted: Vec<u16> = p.inputs.iter().enumerate().filter(|n| self.names.get(*n.1 as usize).is_some_and(|n| n == RATE)).map(|n| n.0 as u16).collect();
            let places: Vec<(usize, [u8; 4])> = (0..p.code.len().saturating_sub(6)).filter_map(|a| {
                let dst = [p.code[a + 1], p.code[a + 2], p.code[a + 3], p.code[a + 4]];
                // A number with a fraction (32) in a register for all particles at once (64)
                (p.code[a] == LOAD && dst[2] == 0x40 && dst[3] == 0x20 && wanted.contains(&u16::from_le_bytes([p.code[a + 5], p.code[a + 6]]))).then_some((a + 7, dst))
            }).collect();
            if !places.is_empty() {
                out.push((i, places));
            }
        }
        out
    }

    /// Whether the number of particles can be changed
    pub fn has_amount(&self) -> bool {
        !self.sources().is_empty()
    }

    /// More or fewer particles. Returns how many programs were changed.
    pub fn amount(&mut self, factor: f32) -> Result<usize> {
        let sources = self.sources();
        for (record, places) in &sources {
            let mut p = Program::read(self, *record).ok_or_else(|| crate::Error("A program of the effect could not be read again".into()))?;
            // The factor becomes one more constant. Each one is eight times the same number.
            let number = u16::try_from(p.constants.len() / 32).map_err(|e| crate::Error(e.to_string()))?;
            p.constants.extend(factor.to_le_bytes().repeat(8));
            let constant = [number.to_le_bytes()[0], number.to_le_bytes()[1], 0, 0x20];
            for (at, register) in places.iter().rev() {
                let mut line = vec![MULTIPLY];
                line.extend(register);
                line.extend(register);
                line.extend(constant);
                p.code.splice(at..at, line);
                p.head[0] += 1;
            }
            self.records[*record] = p.write(&self.records[*record])?;
        }
        Ok(sources.len())
    }

    /// Makes the values of a curve larger or smaller.
    pub fn scale_curve(&mut self, curve: usize, factor: f32) {
        let Some(c) = self.curves.get_mut(curve) else { return };
        let r = &mut self.records[c.record];
        let all = c.count * c.width;
        let places = (0..all).map(|i| c.values + i * 4).chain(c.tangents.into_iter().flat_map(|t| (0..all * 2).map(move |i| t + i * 4)));
        for at in places {
            let v = float(r, at) * factor;
            put(r, at, v);
        }
        c.points.iter_mut().flat_map(|p| &mut p.1).for_each(|v| *v *= factor);
    }

    pub fn set(&mut self, setting: usize, value: [f32; 4]) {
        let Some(s) = self.settings.get_mut(setting) else { return };
        s.value = value;
        for (i, v) in value.iter().enumerate() {
            put(&mut self.records[s.record], s.at + i * 4, *v);
        }
    }

    /// The file. It is read back before it is returned.
    pub fn write(&self) -> Result<Vec<u8>> {
        let mut out = self.head.clone();
        for r in &self.records {
            out.extend(u32::try_from(r.len()).map_err(|e| crate::Error(e.to_string()))?.to_le_bytes());
            out.extend(r);
        }
        let names = u32::try_from(out.len()).map_err(|e| crate::Error(e.to_string()))?;
        out[20..24].copy_from_slice(&names.to_le_bytes());
        out.extend(&self.tail);
        if Self::parse(&out).is_none_or(|n| n.records != self.records) {
            return err("The changed effect could not be read back");
        }
        Ok(out)
    }
}

/// One program of an effect
struct Program {
    /// Instructions, bytes of code, 0, bytes of constants, 0, constants, and registers
    head: [u32; 9],
    code: Vec<u8>,
    constants: Vec<u8>,
    /// Names of what it gets from the game
    inputs: Vec<u32>,
    fields: Vec<(u16, Range<usize>)>,
}

impl Program {
    fn read(effect: &Effect, record: usize) -> Option<Self> {
        let r = &effect.records[record];
        if effect.kind(record) != "CCompilerBlobCache" {
            return None;
        }
        let list = fields("CCompilerBlobCache", r)?;
        let of = |key: u16| list.iter().find(|f| f.0 == key).map(|f| &r[f.1.start + 4..f.1.end]);
        let name = list.iter().find(|f| f.0 == 0).and_then(|f| word(r, f.1.start))?;
        if effect.names.get(name as usize)? != "CPU/CPU_VM" {
            return None;
        }
        let data = of(2)?;
        let mut head = [0; 9];
        for (i, h) in head.iter_mut().enumerate() {
            *h = word(data, i * 4)?;
        }
        let (code, constants) = (head[1] as usize, head[3] as usize);
        if head[2] != 0 || head[4] != 0 || head[3] != head[5].checked_mul(32)? {
            return None;
        }
        let end = 36usize.checked_add(code)?.checked_add(constants)?;
        // Only filling may follow.
        if data.len() < end || data.len() - end > 3 || data[end..].iter().any(|b| *b != 0) {
            return None;
        }
        let inputs = of(5).map(|d| d.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()).unwrap_or_default();
        Some(Self { head, code: data[36..36 + code].to_vec(), constants: data[36 + code..end].to_vec(), inputs, fields: list })
    }

    fn write(mut self, old: &[u8]) -> Result<Vec<u8>> {
        let size = |n: usize| u32::try_from(n).map_err(|e| crate::Error(e.to_string()));
        self.head[1] = size(self.code.len())?;
        self.head[3] = size(self.constants.len())?;
        self.head[5] = self.head[3] / 32;
        let mut data: Vec<u8> = self.head.iter().flat_map(|h| h.to_le_bytes()).collect();
        data.extend(&self.code);
        data.extend(&self.constants);
        data.resize(data.len().next_multiple_of(4), 0);
        let mut out = old[..7].to_vec();
        for (key, range) in &self.fields {
            out.extend(key.to_le_bytes());
            if *key == 2 {
                out.extend(size(data.len() / 4)?.to_le_bytes());
                out.extend(&data);
            } else {
                out.extend(&old[range.clone()]);
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A small effect with one program, one curve and one value
    pub(crate) fn sample() -> Vec<u8> {
        let names = ["CCompilerBlobCache", "CResourceDescriptor_Curve", "CParticleAttributeDeclaration", "CPU/CPU_VM", RATE, "PG_Size", "a/smoke.tif"];
        let list = |key: u16, data: &[u8]| [key.to_le_bytes().to_vec(), ((data.len() / 4) as u32).to_le_bytes().to_vec(), data.to_vec()].concat();
        let record = |kind: u32, fields: u16, body: Vec<u8>| [vec![0x20], kind.to_le_bytes().to_vec(), fields.to_le_bytes().to_vec(), body].concat();
        let floats = |v: &[f32]| v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();
        let code = [&[LOAD, 3, 0, 0x40, 0x20, 1, 0][..], &[0x7A, 9]].concat();
        let mut vm: Vec<u8> = [2u32, code.len() as u32, 0, 32, 0, 1, 0, 1, 0].iter().flat_map(|h| h.to_le_bytes()).collect();
        vm.extend(&code);
        vm.extend(floats(&[2.0; 8]));
        vm.resize(vm.len().next_multiple_of(4), 0);
        let program = [[0u16.to_le_bytes().to_vec(), 3u32.to_le_bytes().to_vec()].concat(), list(2, &vm), list(5, &[5u32.to_le_bytes(), 4u32.to_le_bytes()].concat())].concat();
        let curve = [list(9, &floats(&[0.0, 1.0])), list(10, &floats(&[0.5, 1.0])), list(11, &floats(&[0.0, 0.5, 0.5, 0.0]))].concat();
        let value = [vec![0, 0], 5u32.to_le_bytes().to_vec(), vec![17, 0], floats(&[3.0, 0.0, 0.0, 0.0])].concat();
        let records = [record(0, 3, program), record(1, 3, curve), record(2, 2, value)];
        let mut out: Vec<u8> = [MAGIC, 0x0103_1302, 0x5276, 3, 3, 0, 0].iter().flat_map(|h| h.to_le_bytes()).collect();
        for k in 0..3u32 {
            out.extend([k.to_le_bytes(), 1u32.to_le_bytes()].concat());
        }
        for r in &records {
            out.extend((r.len() as u32).to_le_bytes());
            out.extend(r);
        }
        let at = out.len() as u32;
        out[20..24].copy_from_slice(&at.to_le_bytes());
        out.extend((names.len() as u32).to_le_bytes());
        for n in names {
            out.push(n.len() as u8);
            out.extend(n.as_bytes());
        }
        out
    }

    fn check(data: &[u8]) -> (usize, usize, usize) {
        let mut e = Effect::read(data).unwrap();
        assert_eq!(e.write().unwrap(), data, "an unchanged file stays the same");
        let programs = e.amount(2.5).unwrap();
        for c in 0..e.curves.len() {
            e.scale_curve(c, 2.0);
        }
        let new = Effect::read(&e.write().unwrap()).unwrap();
        assert_eq!(new.curves, e.curves);
        // The factor stands right behind the number it changes, once at each place.
        for (record, places) in new.sources() {
            let p = Program::read(&new, record).unwrap();
            let constant = (p.head[5] - 1) as u8;
            assert_eq!(&p.constants[p.constants.len() - 32..][..4], 2.5f32.to_le_bytes());
            for (at, r) in places {
                assert_eq!(p.code[at..at + 13], [&[MULTIPLY][..], &r, &r, &[constant, 0, 0, 0x20]].concat()[..]);
            }
        }
        (programs, e.curves.len(), e.settings.len())
    }

    #[test]
    fn a_small_effect() {
        let data = sample();
        assert_eq!(check(&data), (1, 1, 1));
        let mut e = Effect::read(&data).unwrap();
        assert!(e.has_amount() && e.pictures() == ["a/smoke.tif"] && e.settings[0].name == "PG_Size" && e.settings[0].value[0] == 3.0);
        e.set(0, [4.0, 0.0, 0.0, 0.0]);
        assert_eq!(Effect::read(&e.write().unwrap()).unwrap().settings[0].value[0], 4.0);
        assert!(Effect::read(b"nothing").is_err() && Effect::read(&data[..data.len() - 9]).is_err());
    }

    /// With real effects in TORQSMITH_PKFX, separated by `|`
    #[test]
    fn real_effects() {
        let Ok(list) = std::env::var("TORQSMITH_PKFX") else { return };
        for path in list.split('|') {
            let data = std::fs::read(path).unwrap();
            println!("{path}: {:?} {:?}", check(&data), Effect::read(&data).unwrap().pictures());
        }
    }
}
