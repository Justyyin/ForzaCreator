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
    /// Color of what it is made of, for surfaces that name none and whose texture is missing
    pub fallback: Option<Vec3>,
    pub finish: Finish,
    /// A logo, emblem or sticker
    pub badge: bool,
    pub maps: Maps,
}

/// The other textures of a surface, and how the game lays them on it
#[derive(Debug, Clone, PartialEq)]
pub struct Maps {
    pub normal: Option<String>,
    /// Roughness, metal and occlusion in red, green and blue
    pub surface: Option<String>,
    /// Where the surface has holes
    pub alpha: Option<String>,
    /// Only for gauges and screens, which are lit while the car stands
    pub emissive: Option<String>,
    pub tiling: [f32; 2],
    pub normal_strength: f32,
    pub roughness: Option<f32>,
    pub roughness_shift: f32,
}
impl Default for Maps {
    fn default() -> Self {
        Self { normal: None, surface: None, alpha: None, emissive: None, tiling: [1.0; 2], normal_strength: 1.0, roughness: None, roughness_shift: 0.0 }
    }
}

impl Maps {
    pub fn textures(&self) -> [Option<&String>; 4] {
        [self.normal.as_ref(), self.surface.as_ref(), self.alpha.as_ref(), self.emissive.as_ref()]
    }

    fn of<'a>(values: impl Iterator<Item = &'a Parameter>, screen: bool) -> Self {
        let mut found: [Option<String>; 4] = Default::default();
        let mut numbers = [None; 5];
        for parameter in values {
            match (&parameter.value, names::lookup(parameter.hash).unwrap_or("")) {
                (Value::Texture(path), name) if !path.trim().is_empty() => {
                    let slot = match name {
                        "Normal" | "WeaveNormal" => 0,
                        "RoughMetalAO" | "WeaveMask" => 1,
                        "Alpha" => 2,
                        "EmissiveCH1" if screen => 3,
                        _ => continue,
                    };
                    found[slot].get_or_insert_with(|| path.clone());
                }
                (Value::Float(v), name) if v.is_finite() => {
                    let slot = match name {
                        "U_Tiling" => 0,
                        "V_Tiling" => 1,
                        "Normal_Intensity" | "WeaveNormal_Intensity" => 2,
                        "Roughness" => 3,
                        "Roughness_Shift" => 4,
                        _ => continue,
                    };
                    numbers[slot].get_or_insert(*v);
                }
                _ => {}
            }
        }
        let [normal, surface, alpha, emissive] = found;
        let [u, v, strength, roughness, shift] = numbers;
        let tiling = [u, v].map(|t| t.filter(|t| *t != 0.0).unwrap_or(1.0));
        Self { normal, surface, alpha, emissive, tiling, normal_strength: strength.unwrap_or(1.0), roughness, roughness_shift: shift.unwrap_or(0.0) }
    }
}

/// What a surface is made of, so that it can be shown without the textures all cars share
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Finish {
    #[default]
    Plain,
    Carbon,
    Leather,
    Fabric,
    Brushed,
    Metal,
    Chrome,
    Rubber,
    Tire,
    Rotor,
    Forged,
    /// Colored lacquer with a clear shine, as on calipers and rims
    Painted,
    /// A flat picture of a screw head
    Screw,
    /// Metal turned on a lathe, as the faces of rims
    Machined,
}

impl Finish {
    pub fn label(self) -> &'static str {
        match self {
            Finish::Plain => "Smooth",
            Finish::Carbon => "Carbon fiber (woven)",
            Finish::Leather => "Leather",
            Finish::Fabric => "Fabric or Alcantara",
            Finish::Brushed => "Brushed metal",
            Finish::Metal => "Metal",
            Finish::Painted => "Painted",
            Finish::Screw => "Screw",
            Finish::Machined => "Machined metal",
            Finish::Chrome => "Chrome or mirror",
            Finish::Rubber => "Rubber",
            Finish::Tire => "Tire",
            Finish::Rotor => "Brake disc",
            Finish::Forged => "Forged carbon",
        }
    }
    pub fn is_carbon(self) -> bool {
        matches!(self, Finish::Carbon | Finish::Forged)
    }

    /// The material of the game decides, then the name the author gave it.
    fn of(base: &str, name: &str) -> Self {
        const WORDS: &[(&str, Finish)] = &[
            ("wheelpaint", Finish::Painted), ("paintedmetal", Finish::Painted), ("screw", Finish::Screw),
            ("forged_carbon", Finish::Forged), ("forgedcarbon", Finish::Forged), ("carbon", Finish::Carbon), ("leather", Finish::Leather), ("quilt", Finish::Leather), ("alcantara", Finish::Fabric),
            ("suede", Finish::Fabric), ("fabric", Finish::Fabric), ("carpet", Finish::Fabric), ("cloth", Finish::Fabric),
            ("seatbelt", Finish::Fabric), ("tire", Finish::Tire), ("rotor", Finish::Rotor), ("rubber", Finish::Rubber), ("chrome", Finish::Chrome),
            ("mirror", Finish::Chrome), ("badge", Finish::Metal), ("reflector", Finish::Chrome), ("brushed", Finish::Brushed), ("aluminum", Finish::Metal),
            ("titanium", Finish::Metal), ("steel", Finish::Metal), ("metal", Finish::Metal),
        ];
        let find = |text: &str| WORDS.iter().find(|(word, _)| text.contains(word)).map(|(_, finish)| *finish);
        let file = base.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase();
        let name = name.to_ascii_lowercase();
        match (find(&file), find(&name)) {
            (Some(Finish::Metal), Some(finer @ (Finish::Brushed | Finish::Chrome))) => finer,
            (Some(finish), _) | (None, Some(finish)) => finish,
            _ => Finish::Plain,
        }
    }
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
            fallback: plain_color(self.base.as_deref().unwrap_or(&self.name)),
            badge: ["badge", "emblem", "sticker"].iter().any(|w| text.contains(w)),
            finish: Finish::of(self.base.as_deref().unwrap_or(""), &self.name),
            maps: Maps::of(
                self.parameters.iter().chain(parent.iter().flat_map(|p| &p.parameters)),
                ["gauge", "screen", "needle"].iter().any(|w| text.contains(w)),
            ),
        };
        // Only the flat ones are drawn; a modelled screw is plain metal.
        if look.finish == Finish::Screw && look.maps.alpha.is_none() {
            look.finish = Finish::Metal;
        }
        // One material of the game serves both kinds of carbon; only its texture tells which one it is.
        // The game's own file is misspelled as "froged".
        if look.finish == Finish::Carbon {
            let forged = |text: &str| ["forged", "froged"].iter().any(|w| text.contains(w));
            if forged(&text) || look.maps.textures().into_iter().flatten().any(|t| forged(&t.to_ascii_lowercase())) {
                look.finish = Finish::Forged;
            }
        }
        if car_paint {
            // The paint of the car covers what the shared material would show.
            look.maps = Maps { roughness: look.maps.roughness, ..Maps::default() };
        }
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
            // Clear glass, as over headlights, hides less than tinted windows.
            let clear = look.color.is_some_and(|c| c.min_element() > 0.8);
            look.alpha = if clear { 0.12 } else { 0.45 };
        }
        look
    }
}

/// Color of a surface that names none, by the shared material it is made from
fn plain_color(base: &str) -> Option<Vec3> {
    const COLORS: &[(&str, f32)] = &[
        ("blackhole", 0.002), ("blackframe", 0.01), ("digitalscreen", 0.01), ("undercarriage", 0.03), ("tire", 0.012), ("rubber", 0.02),
        ("carbonfiber", 0.015), ("plastic", 0.03), ("leather", 0.03), ("rotor", 0.22), ("titanium", 0.18), ("steel", 0.3),
        ("aluminum", 0.4), ("screw", 0.3), ("chrome", 0.55), ("mirror", 0.55), ("reflector", 0.6),
    ];
    let file = base.rsplit(['\\', '/']).next()?.to_ascii_lowercase();
    COLORS.iter().find(|(name, _)| file.contains(name)).map(|(_, value)| Vec3::splat(*value))
}

fn is_glass(hash: u32, name: &str) -> bool {
    GLASS_COLORS.contains(&hash) || name.contains("glasscolor") || name.contains("transmissivecolor")
}

fn is_diffuse_color(hash: u32, name: &str) -> bool {
    const NOT: &[&str] = &[
        "emissive", "illumination", "radcolour", "radcolor", "headlight", "taillight", "brakelight", "reverselight",
        "markerlight", "normal", "rough", "metal", "gloss", "specular", "opacity", "alpha", "mask", "ao",
    ];
    const YES: &[&str] = &["basecolor", "diffuse", "difftint", "tintcolor", "customcolor", "carbonfibercolor", "weavecolortint", "colorparam"];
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_kinds_of_carbon_are_told_apart() {
        let hash = |name: &str| names::find(name).unwrap();
        let of = |texture: &str| {
            let parameters = vec![
                Parameter { hash: hash("WeaveMask"), value: Value::Texture(texture.into()) },
                Parameter { hash: hash("U_Tiling"), value: Value::Float(3.0) },
                Parameter { hash: hash("WeaveColorTintA"), value: Value::Vector(Vec4::splat(0.0137)) },
            ];
            Material { name: "part".into(), base: Some("Game:\\Media\\carbonfiber.materialbin".into()), parameters }.look("part", false, None)
        };
        let forged = of("Game:\\swatches\\froged_carbonfiber_rmao_1.swatchbin");
        assert_eq!((forged.finish, forged.maps.tiling, forged.color), (Finish::Forged, [3.0, 1.0], Some(Vec3::splat(0.0137))));
        assert_eq!(of("Game:\\swatches\\twill_rmao_1.swatchbin").finish, Finish::Carbon);
    }
}
