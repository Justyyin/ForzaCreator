//! Shader parameters of a material, in full, for reading and writing.

use crate::{
    Result, err,
    bundle::{OwnedBlob, tag},
    codec::{self, Codec, Guid},
};
use glam::{Vec2, Vec4};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Parameters {
    pub list: Vec<Parameter>,
    /// Three numbers of unknown meaning and whatever follows
    pub trailing: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Parameter {
    pub version: (u8, u8),
    /// Hash of the name
    pub hash: u32,
    pub extra: u32,
    pub guid: Guid,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Vector(Vec4),
    Color(Vec4),
    Float(f32),
    Bool(bool),
    Int(i32),
    Swizzle(Vec4),
    Texture { path: String, hash: u32 },
    Sampler { u: i32, v: i32, kind: i32 },
    Gradient(Vec<Vec4>),
    Range(Vec4),
    Vector2(Vec2),
}
impl Default for Value {
    fn default() -> Self {
        Value::Float(0.0)
    }
}

/// Type numbers and names; the position is not the number.
pub const TYPES: [(u8, &str); 11] = [
    (0, "Vector"),
    (1, "Color"),
    (2, "Float"),
    (3, "Bool"),
    (4, "Int"),
    (5, "Swizzle"),
    (6, "Texture2D"),
    (7, "Sampler"),
    (8, "ColorGradient"),
    (9, "FunctionRange"),
    (11, "Vector2"),
];

impl Value {
    pub fn kind(&self) -> u8 {
        match self {
            Value::Vector(_) => 0,
            Value::Color(_) => 1,
            Value::Float(_) => 2,
            Value::Bool(_) => 3,
            Value::Int(_) => 4,
            Value::Swizzle(_) => 5,
            Value::Texture { .. } => 6,
            Value::Sampler { .. } => 7,
            Value::Gradient(_) => 8,
            Value::Range(_) => 9,
            Value::Vector2(_) => 11,
        }
    }
    pub fn type_name(&self) -> &'static str {
        TYPES.iter().find(|t| t.0 == self.kind()).map_or("", |t| t.1)
    }
    pub fn new(kind: u8) -> Option<Self> {
        Some(match kind {
            0 => Value::Vector(Vec4::ZERO),
            1 => Value::Color(Vec4::ONE),
            2 => Value::Float(0.0),
            3 => Value::Bool(false),
            4 => Value::Int(0),
            5 => Value::Swizzle(Vec4::ZERO),
            6 => Value::Texture { path: String::new(), hash: 0 },
            7 => Value::Sampler { u: 0, v: 0, kind: 1 },
            8 => Value::Gradient(Vec::new()),
            9 => Value::Range(Vec4::ZERO),
            11 => Value::Vector2(Vec2::ZERO),
            _ => return None,
        })
    }
}

impl Parameters {
    pub fn read(blob: &OwnedBlob) -> Result<Self> {
        Ok(codec::read(&blob.data, |c, p| format(c, p, blob.version))?.0)
    }
    pub fn write(&self, blob: &mut OwnedBlob) -> Result<()> {
        if blob.version < (2, 1) && self.list.len() > 255 {
            return err("This material version can hold 255 parameters");
        }
        let version = blob.version;
        blob.data = codec::write(&mut self.clone(), |c, p| format(c, p, version))?;
        Ok(())
    }
    /// New, empty list as the last part of a material.
    pub fn empty_blob() -> OwnedBlob {
        let mut data = vec![0; 1];
        data.extend([0; 12]);
        OwnedBlob { tag: tag::MATERIAL_PARAMETERS, version: (2, 0), metadata: Vec::new(), data }
    }
}

fn format(c: &mut Codec, p: &mut Parameters, version: (u8, u8)) -> Result<()> {
    let count = if version >= (2, 1) {
        let mut count = p.list.len() as u16;
        c.u16(&mut count)?;
        count.into()
    } else {
        let mut count = p.list.len() as u8;
        c.u8(&mut count)?;
        count.into()
    };
    c.entries(&mut p.list, count, parameter)?;
    c.rest(&mut p.trailing)
}

fn parameter(c: &mut Codec, p: &mut Parameter) -> Result<()> {
    c.u8(&mut p.version.0)?;
    c.u8(&mut p.version.1)?;
    c.u32(&mut p.hash)?;
    if p.version >= (3, 1) {
        let mut has = p.extra != 0;
        c.bool(&mut has)?;
        if has {
            c.u32(&mut p.extra)?;
        }
    }
    let mut kind = p.value.kind();
    c.u8(&mut kind)?;
    if p.version.0 >= 3 {
        c.guid(&mut p.guid)?;
    }
    if c.reading() {
        let Some(value) = Value::new(kind) else { return err(format!("Unknown shader parameter type {kind}")) };
        p.value = value;
    }
    match &mut p.value {
        Value::Vector(v) | Value::Color(v) | Value::Swizzle(v) | Value::Range(v) => c.vec4(v),
        Value::Float(v) => c.f32(v),
        Value::Bool(v) => c.bool32(v),
        Value::Int(v) => c.i32(v),
        Value::Texture { path, hash } => {
            c.string7(path)?;
            if p.version.0 >= 2 { c.u32(hash) } else { Ok(()) }
        }
        Value::Sampler { u, v, kind } => {
            c.i32(u)?;
            c.i32(v)?;
            if p.version.0 >= 1 && p.version.1 >= 1 { c.i32(kind) } else { Ok(()) }
        }
        Value::Gradient(list) => c.list(list, 16, |c, v| c.vec4(v)),
        Value::Vector2(v) => {
            c.f32(&mut v.x)?;
            c.f32(&mut v.y)?;
            if p.version.0 == 1 { c.u64(&mut 0) } else { Ok(()) }
        }
    }
}
