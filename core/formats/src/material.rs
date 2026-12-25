//! Materials: the parameters needed to show a surface.

use crate::{
    Result,
    bundle::{Blob, Bundle, tag},
    names,
    reader::Reader,
};
use glam::{Vec3, Vec4};

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Vector(Vec4),
    Float(f32),
    Int(i32),
    Texture(String),
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub hash: u32,
    pub value: Value,
}

impl Parameter {
    pub fn name(&self) -> String {
        names::lookup(self.hash).map_or_else(|| format!("0x{:08X}", self.hash), str::to_owned)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Material {
    pub name: String,
    /// The .materialbin this instance is based on.
    pub base: Option<String>,
    pub parameters: Vec<Parameter>,
}

/// What the viewer needs to draw a surface.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub color: Option<Vec3>,
    pub alpha: f32,
    pub transparent: bool,
    pub car_paint: bool,
    pub diffuse_texture: Option<String>,
}

const DIFFUSE_COLORS: &[u32] = &[
    0xEA718FBE, 0x53A946B6, 0x6B242133, 0x63040D89, 0xF51639BE, 0x57C321A6, 0x73A9E2DF, 0x1F3EB7A9, 0xEF5CCE09,
    0x76BEA808, 0x1F30F777, 0x1925D9BF, 0xD0F0433A, 0xA76D0485, 0xD9826618, 0x00FC00E4, 0x1F0BBA20, 0x36976C2B,
    0x5D1D0449,
];
const GLASS_COLORS: &[u32] = &[0x1F30F777, 0x1925D9BF, 0x5D1D0449];
const CAR_PAINT: &str = "carpaint";
const TRANSPARENT: &[&str] = &["glass", "window", "windshield", "windscreen", "tint", "lens"];

impl Material {
    /// Reads a material instance blob; its content is a bundle of its own.
    pub fn from_instance(blob: &Blob) -> Self {
        let mut material = Self::parse(blob.data).unwrap_or_default();
        material.name = blob.name().unwrap_or_default();
        material
    }

    /// Reads a .materialbin.
    pub fn parse(file: &[u8]) -> Result<Self> {
        let bundle = Bundle::parse(file)?;
        let base = bundle
            .all(tag::MATERIAL_RESOURCE)
            .next()
            .and_then(|b| Reader::new(b.data).string7().ok())
            .filter(|p| !p.trim().is_empty());
        let mut parameters = Vec::new();
        // The instance's own values come before the shader defaults.
        for wanted in [tag::MATERIAL_PARAMETERS, tag::DEFAULT_PARAMETERS] {
            for blob in bundle.all(wanted) {
                // An unknown parameter type ends the list; what was read so far is kept.
                let _ = read_parameters(blob, &mut parameters);
            }
        }
        Ok(Self { name: String::new(), base, parameters })
    }

    /// `parent` is the .materialbin of [`Material::base`], if available.
    pub fn look(&self, mesh_name: &str, transparent_bucket: bool, parent: Option<&Material>) -> Look {
        let text = format!("{mesh_name} {} {}", self.name, self.base.as_deref().unwrap_or("")).to_ascii_lowercase();
        let car_paint = text.contains(CAR_PAINT);
        let mut look = Look {
            color: None,
            alpha: 1.0,
            transparent: transparent_bucket || TRANSPARENT.iter().any(|t| text.contains(t)),
            car_paint,
            diffuse_texture: None,
        };
        for parameter in self.parameters.iter().chain(parent.iter().flat_map(|p| &p.parameters)) {
            let name = names::lookup(parameter.hash).unwrap_or("").to_ascii_lowercase();
            match &parameter.value {
                Value::Vector(v) if is_diffuse_color(parameter.hash, &name) && look.color.is_none() && !car_paint => {
                    look.color = Some(v.truncate().clamp(Vec3::ZERO, Vec3::ONE));
                    look.transparent |= is_glass(parameter.hash, &name);
                }
                Value::Texture(path) if !path.trim().is_empty() && look.diffuse_texture.is_none()
                    && !car_paint
                    && is_diffuse_texture(parameter.hash, &name, path) =>
                {
                    look.diffuse_texture = Some(path.clone());
                }
                _ => {}
            }
        }
        if look.transparent {
            look.alpha = 0.45;
        }
        look
    }
}

fn is_glass(hash: u32, name: &str) -> bool {
    GLASS_COLORS.contains(&hash) || name.contains("glasscolor") || name.contains("transmissivecolor")
}

fn is_diffuse_color(hash: u32, name: &str) -> bool {
    const NOT: &[&str] = &[
        "emissive", "illumination", "radcolour", "radcolor", "headlight", "taillight", "brakelight", "reverselight",
        "markerlight", "normal", "rough", "metal", "gloss", "specular", "opacity", "alpha", "mask", "ao",
    ];
    const YES: &[&str] = &["basecolor", "diffuse", "difftint", "tintcolor", "customcolor", "carbonfibercolor", "colorparam"];
    if DIFFUSE_COLORS.contains(&hash) || is_glass(hash, name) {
        return true;
    }
    !NOT.iter().any(|t| name.contains(t))
        && (matches!(name, "color" | "tint" | "basecolor") || YES.iter().any(|t| name.contains(t)))
}

/// Deliberately stricter than the original, which treats every unknown texture as diffuse:
/// a mask or AO map on the surface is worse than the plain color.
fn is_diffuse_texture(hash: u32, name: &str, path: &str) -> bool {
    const NOT: &[&str] = &[
        "normal", "nrml", "emissive", "emission", "specular", "rough", "metal", "gloss", "mask", "occlusion", "noise",
        "flake", "dirt", "damage", "scratch", "height", "bump", "lut", "ramp",
    ];
    const YES: &[&str] = &["diffuse", "basecolor", "albedo", "color", "_diff", "main"];
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path).to_ascii_lowercase();
    if DIFFUSE_COLORS.contains(&hash) {
        return true;
    }
    let has = |tokens: &[&str]| tokens.iter().any(|t| name.contains(t) || file.contains(t));
    !has(NOT) && !name.contains("alphatexture") && has(YES)
}

fn read_parameters(blob: &Blob, out: &mut Vec<Parameter>) -> Result<()> {
    let mut r = Reader::new(blob.data);
    let count = if blob.at_least(2, 1) { r.u16()? as usize } else { r.u8()? as usize };
    for _ in 0..count {
        let version = (r.u8()?, r.u8()?);
        let hash = r.u32()?;
        if version >= (3, 1) && r.bool()? {
            r.skip(4)?;
        }
        let kind = r.u8()?;
        if version.0 >= 3 {
            r.skip(16)?; // GUID
        }
        let value = match kind {
            0 | 1 | 5 | 9 => Value::Vector(r.vec4()?),
            2 => Value::Float(r.f32()?),
            3 | 4 => Value::Int(r.i32()?),
            6 => {
                let path = r.string7()?;
                if version.0 >= 2 {
                    r.skip(4)?; // path hash
                }
                Value::Texture(path)
            }
            7 => {
                r.skip(if version.0 >= 1 && version.1 >= 1 { 12 } else { 8 })?;
                Value::Other
            }
            8 => {
                let n = r.count(16)?;
                r.skip(n * 16)?;
                Value::Other
            }
            11 => {
                let (x, y) = (r.f32()?, r.f32()?);
                if version.0 == 1 {
                    r.skip(8)?;
                }
                Value::Vector(Vec4::new(x, y, 0.0, 0.0))
            }
            other => return crate::err(format!("Unknown parameter type {other}")),
        };
        out.push(Parameter { hash, value });
    }
    Ok(())
}
