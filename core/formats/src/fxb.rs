//! Particle effects (.fxb). Values are changed in place, so the file keeps its layout.

use crate::{Result, err, reader::Reader};

const MAGIC: u32 = u32::from_le_bytes(*b"FxBk");
const VERSION: u32 = 21000;
const HEADER: usize = 96;

#[derive(Debug, Clone, PartialEq)]
pub struct Bank {
    pub name: String,
    pub version: u32,
    pub effects: Vec<Effect>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Effect {
    pub name: String,
    pub id: u32,
    /// Places in the file, for reading and changing the value
    pub duration: usize,
    pub lod_category: u32,
    pub phases: Vec<Phase>,
    pub components: Vec<Component>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Phase {
    pub name: String,
    pub duration: usize,
    pub play_count: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Component {
    pub kind: String,
    pub start: usize,
    pub end: usize,
    pub properties: Vec<Property>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    pub name: String,
    pub value: Value,
}

/// Kind of a value and where it lies in the file.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Integer(usize),
    Float(usize),
    IntegerRange(usize),
    FloatRange(usize),
    /// Offset and number of components
    Vector(usize, usize),
    Text(String),
    /// Offset of the first frame and count: time and value
    Linear(usize, usize),
    /// End time and four factors
    Cubic(usize, usize),
    /// Time and colour as B, G, R, A
    Colors(usize, usize),
    Other(u32),
}

pub fn f32_at(data: &[u8], at: usize) -> f32 {
    data.get(at..at + 4).map_or(0.0, |b| f32::from_le_bytes(b.try_into().expect("four bytes")))
}
pub fn i32_at(data: &[u8], at: usize) -> i32 {
    f32_at(data, at).to_bits() as i32
}
pub fn set(data: &mut [u8], at: usize, value: [u8; 4]) {
    if let Some(place) = data.get_mut(at..at + 4) {
        place.copy_from_slice(&value);
    }
}

pub fn parse(data: &[u8]) -> Result<Bank> {
    let mut r = Reader::new(data);
    let mut head = [0u32; 24];
    for value in &mut head {
        *value = r.u32()?;
    }
    if head[0] != MAGIC {
        return err(format!("Not an FXB file (0x{:08X})", head[0]));
    }
    if head[1] != VERSION {
        return err(format!("Unsupported version {}; expected {VERSION}", head[1]));
    }
    if head[3] as usize > data.len() {
        return err("The file is shorter than it states");
    }
    let (definitions, names, count) = (head[16] as usize, head[20] as usize, head[22] as usize);
    let text = |at: u32| -> String {
        let at = at as usize;
        if at < HEADER || at >= definitions {
            return String::new();
        }
        let bytes = data.get(at..).unwrap_or(&[]);
        String::from_utf8_lossy(bytes.split(|b| *b == 0).next().unwrap_or(&[])).into_owned()
    };
    let mut bank = Bank { name: text(head[4]), version: head[1], effects: Vec::new() };
    let mut table = Reader::at(data, names);
    if count.saturating_mul(8) > table.remaining() {
        return err("Damaged effect list");
    }
    let mut seen = std::collections::HashSet::new();
    for _ in 0..count {
        table.skip(4)?;
        let offset = table.u32()? as usize;
        if seen.insert(offset) {
            bank.effects.push(effect(data, offset, &text)?);
        }
    }
    Ok(bank)
}

fn effect(data: &[u8], offset: usize, text: &dyn Fn(u32) -> String) -> Result<Effect> {
    let mut r = Reader::at(data, offset);
    let (name, id) = (text(r.u32()?), r.u32()?);
    r.skip(4)?;
    let lod_category = r.u32()?;
    r.skip(12)?;
    let (phase_count, phases, component_count, components) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?);
    let mut effect = Effect { name, id, duration: offset + 8, lod_category, phases: Vec::new(), components: Vec::new() };
    if (phase_count.saturating_add(component_count)) as usize > data.len() / 12 {
        return err("Damaged effect");
    }
    for i in 0..phase_count as usize {
        let at = phases as usize + i * 12;
        effect.phases.push(Phase { name: text(Reader::at(data, at).u32()?), duration: at + 4, play_count: at + 8 });
    }
    let mut at = components as usize;
    for _ in 0..component_count {
        let mut r = Reader::at(data, at);
        let definition = r.u32()?;
        r.skip(12)?;
        let (count, properties) = (r.count(8)?, r.u32()? as usize);
        let (inputs, _, dynamic) = (r.count(0)?, r.u32()?, r.count(0)?);
        let kind = if definition == 0 { String::new() } else { Reader::at(data, definition as usize).u32().map(text).unwrap_or_default() };
        let mut component = Component { kind, start: at + 4, end: at + 8, properties: Vec::new() };
        let first = if properties != 0 { properties } else { at + 40 };
        for i in 0..count {
            component.properties.push(property(data, first + i * 8, text)?);
        }
        effect.components.push(component);
        let step = 40u64 + 8 * count as u64 + 8 * inputs as u64 + 12 * dynamic as u64;
        at = usize::try_from(at as u64 + step).unwrap_or(usize::MAX);
    }
    Ok(effect)
}

fn property(data: &[u8], entry: usize, text: &dyn Fn(u32) -> String) -> Result<Property> {
    let mut r = Reader::at(data, entry);
    let (definition, offset) = (r.u32()? as usize, r.u32()?);
    let mut definition = Reader::at(data, definition);
    let name = definition.u32().map(text).unwrap_or_default();
    let kind = definition.u32().unwrap_or(0) & 0x7FFF_FFFF;
    let at = offset as usize;
    // Lists of key frames start with their length.
    let frames = |at: usize, size: usize| -> Option<usize> {
        let count = Reader::at(data, at).u32().ok()? as usize;
        (count <= 4096 && at + 4 + count * size <= data.len()).then_some(count)
    };
    let value = match kind {
        0 => Value::Integer(entry + 4),
        4 => Value::Float(entry + 4),
        _ if at == 0 => Value::Other(kind),
        1 => Value::IntegerRange(at),
        5 => Value::FloatRange(at),
        8 => Value::Text(text(offset)),
        10 | 11 => Value::Vector(at, 3),
        14 => Value::Vector(at, 4),
        3 => frames(at, 8).map_or(Value::Other(kind), |n| Value::Colors(at + 4, n)),
        7 => {
            let cubic = Reader::at(data, at).u32().unwrap_or(0) & 1 == 1;
            let size = if cubic { 20 } else { 8 };
            match frames(at + 4, size) {
                Some(n) if cubic => Value::Cubic(at + 8, n),
                Some(n) => Value::Linear(at + 8, n),
                None => Value::Other(kind),
            }
        }
        _ => Value::Other(kind),
    };
    Ok(Property { name, value })
}

pub const TYPE_NAMES: [&str; 15] = [
    "Integer", "Integer Range", "Integer Array", "Color Keyframes (ARGB)", "Float", "Float Range", "Float Array",
    "Float Keyframes", "String", "String Array", "Vector3", "Vector3 Range", "Vector3 Array", "Fixed Function", "Vector4",
];

#[cfg(test)]
mod tests {
    use super::*;

    /// One effect with a phase and a component with three properties.
    pub fn sample() -> Vec<u8> {
        let mut d = vec![0u8; 0x200];
        let mut put = |at: usize, v: u32| d[at..at + 4].copy_from_slice(&v.to_le_bytes());
        put(0, MAGIC);
        put(4, VERSION);
        put(12, 0x200);
        put(16, 0x60); // bank name
        put(64, 0x80); // definitions
        put(80, 0xA0); // effect names
        put(88, 1);
        put(0x80, 0x68); // component definition: name
        put(0x88, 0x70); // property definitions: name and type
        put(0x8C, 5);
        put(0x90, 0x70);
        put(0x94, 0x8000_0000);
        put(0x98, 0x70);
        put(0x9C, 3);
        put(0xA0, 0x60);
        put(0xA4, 0xB0);
        put(0xB0, 0x60);
        put(0xB4, 42);
        put(0xB8, 2.5f32.to_bits());
        put(0xCC, 1);
        put(0xD0, 0x100);
        put(0xD4, 1);
        put(0xD8, 0x120);
        put(0x100, 0x68);
        put(0x104, 1f32.to_bits());
        put(0x108, u32::MAX);
        put(0x120, 0x80);
        put(0x130, 3);
        for (i, (definition, value)) in [(0x88, 0x180), (0x90, 7), (0x98, 0x190)].into_iter().enumerate() {
            put(0x148 + i * 8, definition);
            put(0x14C + i * 8, value);
        }
        put(0x180, 1f32.to_bits());
        put(0x184, 2f32.to_bits());
        put(0x190, 1);
        put(0x198, 0xFF00_80FF);
        d[0x60..0x64].copy_from_slice(b"rain");
        d[0x68..0x6C].copy_from_slice(b"emit");
        d[0x70..0x74].copy_from_slice(b"size");
        d
    }

    #[test]
    fn effects_are_read_and_changed_in_place() {
        let mut data = sample();
        let bank = parse(&data).unwrap();
        let effect = &bank.effects[0];
        assert_eq!((bank.name.as_str(), effect.name.as_str(), effect.id), ("rain", "rain", 42));
        assert_eq!((f32_at(&data, effect.duration), i32_at(&data, effect.phases[0].play_count)), (2.5, -1));
        let values: Vec<_> = effect.components[0].properties.iter().map(|p| p.value.clone()).collect();
        assert_eq!(values, [Value::FloatRange(0x180), Value::Integer(0x154), Value::Colors(0x194, 1)]);
        set(&mut data, 0x180, 9f32.to_le_bytes());
        assert_eq!(f32_at(&data, 0x180), 9.0);
        assert_eq!(parse(&data).unwrap(), bank);
        assert!(parse(&data[..200]).is_err());
    }
}
