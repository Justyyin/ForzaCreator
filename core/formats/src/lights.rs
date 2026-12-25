//! Lights of a car: lights.bin (where they sit) and lightpresets.bin (how they shine).

use crate::{
    Result, err,
    codec::{self, Codec, Guid},
};
use glam::Vec4;

const MAGIC: u32 = 0xDEAD_BEEF;
const PRESETS_MAGIC: u32 = u32::from_le_bytes(*b"LDFB");

/// Bits of `Light::flags`: long name and short name for lists.
pub const FLAGS: [(u32, &str, &str); 8] = [
    (1, "Exterior", "Exterior"),
    (2, "Cockpit", "Cockpit"),
    (4, "Casts Shadows", "Shadows"),
    (8, "Hood", "Hood"),
    (16, "Windshield Reflection", "WShield"),
    (32, "Driverless Cockpit", "Driverless"),
    (64, "Windshield Reflection (Driverless)", ""),
    (128, "Proxy LOD", "ProxyLOD"),
];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lights {
    /// 0 for old files without a header
    pub version: u32,
    pub attachments: Vec<Attachment>,
    pub lights: Vec<Light>,
    pub lod_overrides: Vec<LodOverride>,
    pub trailing: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Attachment {
    pub path: String,
    pub bone: u16,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub position: Vec4,
    pub rotation: Vec4,
    pub damage_position: Vec4,
    pub damage_rotation: Vec4,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Light {
    pub id: u32,
    pub flags: u32,
    pub attachment: u32,
    pub placement: Placement,
    pub preset: String,
    pub guid: Guid,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct LodOverride {
    pub lod: u32,
    pub light: u32,
    pub placement: Placement,
}

impl Default for Placement {
    fn default() -> Self {
        let identity = Vec4::new(0.0, 0.0, 0.0, 1.0);
        Self { position: Vec4::ZERO, rotation: identity, damage_position: Vec4::ZERO, damage_rotation: identity }
    }
}

impl Placement {
    const HEADER: &str = "ForzaTechStudio.LightTransform";

    /// The same place on the other side of the car.
    pub fn mirrored(self) -> Self {
        let turn = |q: Vec4| Vec4::new(q.x, -q.y, -q.z, q.w);
        let side = |p: Vec4| Vec4::new(-p.x, p.y, p.z, p.w);
        Self {
            position: side(self.position),
            rotation: turn(self.rotation),
            damage_position: side(self.damage_position),
            damage_rotation: turn(self.damage_rotation),
        }
    }
    pub fn rows(&mut self) -> [&mut Vec4; 4] {
        [&mut self.position, &mut self.rotation, &mut self.damage_position, &mut self.damage_rotation]
    }
    pub fn to_text(self) -> String {
        let rows = [self.position, self.rotation, self.damage_position, self.damage_rotation];
        let rows = rows.map(|v| format!("{};{};{};{}", v.x, v.y, v.z, v.w));
        format!("{}\n{}", Self::HEADER, rows.join("\n"))
    }
    pub fn from_text(text: &str) -> Option<Self> {
        let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        if lines.len() != 5 || lines[0] != Self::HEADER {
            return None;
        }
        let mut out = Self::default();
        for (row, line) in out.rows().into_iter().zip(&lines[1..]) {
            let values: Vec<f32> = line.split(';').map(|v| v.trim().parse().ok()).collect::<Option<_>>()?;
            *row = Vec4::from_array(values.try_into().ok()?);
        }
        Some(out)
    }
}

impl Lights {
    pub fn parse(data: &[u8]) -> Result<Self> {
        Ok(codec::read(data, format).or_else(|e| err(format!("lights.bin, {}", e.0)))?.0)
    }
    pub fn write(&self) -> Result<Vec<u8>> {
        codec::write(&mut self.clone(), format)
    }
    pub fn model_path(&self, light: &Light) -> &str {
        self.attachments.get(light.attachment as usize).map_or("", |a| a.path.as_str())
    }
}

fn placement(c: &mut Codec, p: &mut Placement) -> Result<()> {
    p.rows().into_iter().try_for_each(|v| c.vec4(v))
}

fn format(c: &mut Codec, s: &mut Lights) -> Result<()> {
    let header = match c {
        Codec::Read(r) => r.clone().u32()? == MAGIC,
        Codec::Write(_) => s.version > 0,
    };
    if header {
        c.u32(&mut { MAGIC })?;
        c.u32(&mut s.version)?;
    }
    let version = s.version;
    c.list(&mut s.attachments, 6, |c, a| {
        c.string32(&mut a.path)?;
        c.u16(&mut a.bone)
    })?;
    c.list(&mut s.lights, 76, |c, l| {
        c.u32(&mut l.id)?;
        c.u32(&mut l.flags)?;
        c.u32(&mut l.attachment)?;
        placement(c, &mut l.placement)?;
        if version >= 2 {
            c.string32(&mut l.preset)?;
        }
        if version >= 3 {
            c.guid(&mut l.guid)?;
        }
        Ok(())
    })?;
    // Some version 1 files end here.
    let more = if let Codec::Read(r) = c { r.remaining() >= 4 } else { true };
    if version >= 1 && more {
        c.list(&mut s.lod_overrides, 72, |c, o| {
            c.u32(&mut o.lod)?;
            c.u32(&mut o.light)?;
            placement(c, &mut o.placement)
        })?;
    }
    c.rest(&mut s.trailing)
}

// ---------------------------------------------------------------- presets

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Presets {
    pub version: u32,
    pub presets: Vec<Preset>,
    pub trailing: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Preset {
    pub id: u32,
    /// Number and raw value of every parameter
    pub parameters: Vec<(u8, Vec<u8>)>,
    /// Bytes after the parameters, inside the stated size of the preset
    pub trailing: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bool,
    Float,
    UInt32,
    Vec3,
    String,
    Raw,
}

pub fn parameter_kind(id: u8) -> Kind {
    match id {
        0x00 | 0x0C | 0x45 | 0x46 | 0x47 => Kind::Bool,
        0x01 | 0x07 | 0x0A | 0x38 => Kind::UInt32,
        0x02 | 0x11 | 0x1D | 0x28 | 0x31 => Kind::Vec3,
        0x0B => Kind::String,
        0x03..=0x48 => Kind::Float,
        _ => Kind::Raw,
    }
}

/// Name and explanation of the parameters, in the order of their numbers.
pub const PARAMETERS: [(&str, &str); 0x49] = [
    ("LightEnabled", "Enable/disable the light"),
    ("Light.Type", "1=Spot | 2=PointAmbient | 3=SpotSimple"),
    ("Light.Colour", "RGB linear float"),
    ("Light.Range", "Attenuation range (world units)"),
    ("Light.Intensity", "Luminous intensity multiplier"),
    ("Light.PenumbraAngle", "Spot penumbra angle (radians)"),
    ("Light.ConeAngle", "Spot cone half-angle (radians); engine clamps to < 675.0"),
    ("Light.AttenuationProfile", "Index into attenuation curve table"),
    ("Light.ActivationThreshold", "Camera distance at which light activates"),
    ("Light.ActivationTransition", "Blend distance for activation fade"),
    ("Light.ShadowType", "3=ShadowOnly | 4=DynamicNoShadow"),
    ("Light.ProjectedTexture", "Null-terminated texture asset path string"),
    ("GlowEnabled", "Enable/disable the lens-glow effect"),
    ("Glow.Size", "Base screen-space size"),
    ("Glow.ZoomCompensation", "FOV zoom compensation factor"),
    ("Glow.PerspectiveCompensation", "Perspective size compensation"),
    ("Glow.Brightness", "Master glow brightness"),
    ("Glow.Colour", "RGB glow tint"),
    ("Glow.PrimaryBrightness", "Primary halo brightness"),
    ("Glow.PrimaryFalloffStart", "Primary halo falloff start distance"),
    ("Glow.PrimaryFalloffEnd", "Primary halo falloff end distance"),
    ("Glow.SecondaryBrightness", "Secondary halo brightness"),
    ("Glow.SecondaryFalloffStart", "Secondary halo falloff start"),
    ("Glow.SecondaryFalloffEnd", "Secondary halo falloff end"),
    ("Glow.OcclusionFalloffPower", "Occlusion power curve exponent"),
    ("Glow.ActivationThreshold", "Camera distance activation threshold"),
    ("Glow.ActivationTransition", "Activation blend distance"),
    ("Glow.Glow.Brightness", "Glow Brightness"),
    ("Glow.Glow.ColourContribution", "How much the light colour tints the glow"),
    ("Glow.Glow.Colour", "RGB override colour"),
    ("Glow.Glow.RelativeSize", "Size relative to parent glow"),
    ("Glow.Glow.Gamma", "Gamma curve"),
    ("Glow.Glow.BrightnessFalloffProfile", "Falloff curve profile index"),
    ("Glow.Glow.BrightnessFalloffStart", "BrightnessFalloffStart"),
    ("Glow.Glow.BrightnessFalloffEnd", "BrightnessFalloffEnd"),
    ("Glow.Glow.PeakBrightness", "Glow-specific: peak brightness cap"),
    ("Glow.Glow.ScreenSizePeakLimit", "Peak brightness screen-size limit"),
    ("Glow.Glow.Threshold", "Visibility threshold"),
    ("Glow.Flare.Brightness", "Flare Brightness"),
    ("Glow.Flare.ColourContribution", "Flare ColourContribution"),
    ("Glow.Flare.Colour", "RGB flare tint"),
    ("Glow.Flare.RelativeSize", "Flare RelativeSize"),
    ("Glow.Flare.Gamma", "Flare Gamma"),
    ("Glow.Flare.BrightnessFalloffProfile", "Flare BrightnessFalloffProfile"),
    ("Glow.Flare.BrightnessFalloffStart", "Flare BrightnessFalloffStart"),
    ("Glow.Flare.BrightnessFalloffEnd", "Flare BrightnessFalloffEnd"),
    ("Glow.Flare.SizeClip", "Size clipping threshold"),
    ("Glow.Streak.Brightness", "Streak Brightness"),
    ("Glow.Streak.ColourContribution", "Streak ColourContribution"),
    ("Glow.Streak.Colour", "RGB streak tint"),
    ("Glow.Streak.RelativeSize", "Streak RelativeSize"),
    ("Glow.Streak.Gamma", "Streak Gamma"),
    ("Glow.Streak.BrightnessFalloffProfile", "Streak BrightnessFalloffProfile"),
    ("Glow.Streak.BrightnessFalloffStart", "Streak BrightnessFalloffStart"),
    ("Glow.Streak.BrightnessFalloffEnd", "Streak BrightnessFalloffEnd"),
    ("Glow.Streak.AspectY", "Streak vertical aspect ratio"),
    ("Glow.Streak.Orientation", "Raw enum (size=4)"),
    ("Glow.Occlusion.ConeAngle", "Ray-cast cone half-angle"),
    ("Glow.Occlusion.Radius", "Occlusion test sphere radius"),
    ("Glow.Occlusion.PushOut", "Push-out distance from surface"),
    ("Glow.Occlusion.DistantPushOut", "Distant push-out distance"),
    ("Glow.DistanceFadeStart", "Start of distance fade range"),
    ("Glow.DistanceFadeEnd", "End of distance fade range"),
    ("Glow.DistanceFadeAmount", "Amount of brightness fade at end"),
    ("Glow.Flare.Spread", "Default: 1.0 (set in constructor)"),
    ("Glow.Flare.MinBrightness", "Flare MinBrightness"),
    ("Glow.Flare.MaxBrightness", "Default: 1.0"),
    ("Glow.Flare.MinLength", "Flare MinLength"),
    ("Glow.Flare.MaxLength", "Default: 1.0"),
    ("Light.CinematicsOnly", "Also sets Glow.CinematicsOnly simultaneously"),
    ("Light.NonCinematics", "Light visible in non-cinematic gameplay"),
    ("Glow.CubeMapOnly", "Glow visible only in cube map reflections"),
    ("Glow.Flare.RotationSpeed", "Lens-flare rotation speed (rad/s)"),
];

pub fn parameter_name(id: u8) -> String {
    PARAMETERS.get(id as usize).map_or_else(|| format!("UNKNOWN_0x{id:02X}"), |p| p.0.to_owned())
}

impl Preset {
    /// Name of the projected texture, if there is one.
    pub fn texture(&self) -> Option<String> {
        let (_, data) = self.parameters.iter().find(|p| p.0 == 0x0B)?;
        let text = String::from_utf8_lossy(data.split(|b| *b == 0).next()?).into_owned();
        let name = text.rsplit(['/', '\\']).next()?;
        let name = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
        (!name.is_empty()).then(|| name.to_owned())
    }
}

impl Presets {
    pub fn parse(data: &[u8]) -> Result<Self> {
        Ok(codec::read(data, presets).or_else(|e| err(format!("lightpresets.bin, {}", e.0)))?.0)
    }
    pub fn write(&self) -> Result<Vec<u8>> {
        for preset in &self.presets {
            if let Some((id, _)) = preset.parameters.iter().find(|p| p.1.len() > 255) {
                return err(format!("The value of {} is longer than 255 bytes", parameter_name(*id)));
            }
        }
        let mut data = codec::write(&mut self.clone(), presets)?;
        let size = data.len() as u32;
        data[4..8].copy_from_slice(&size.to_le_bytes());
        Ok(data)
    }
}

fn presets(c: &mut Codec, s: &mut Presets) -> Result<()> {
    let mut magic = PRESETS_MAGIC;
    c.u32(&mut magic)?;
    if magic != PRESETS_MAGIC {
        return err(format!("Not a light preset file (0x{magic:08X})"));
    }
    c.u32(&mut 0)?; // size, filled in after writing
    c.u32(&mut s.version)?;
    let count = c.count(s.presets.len(), 8)?;
    if c.reading() {
        s.presets = vec![Preset::default(); count];
    }
    if s.version >= 2 {
        s.presets.iter_mut().try_for_each(|p| c.u32(&mut p.id))?;
    }
    for preset in &mut s.presets {
        let parameters: usize = preset.parameters.iter().map(|p| 2 + p.1.len()).sum();
        let mut size = (8 + parameters + preset.trailing.len()) as u32;
        c.u32(&mut size)?;
        c.list(&mut preset.parameters, 2, |c, (id, data)| {
            c.u8(id)?;
            let mut len = data.len() as u8;
            c.u8(&mut len)?;
            c.bytes(data, len.into())
        })?;
        let parameters: usize = preset.parameters.iter().map(|p| 2 + p.1.len()).sum();
        c.bytes(&mut preset.trailing, (size as usize).saturating_sub(8 + parameters))?;
    }
    c.rest(&mut s.trailing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_text_and_mirror() {
        let p = Placement { position: Vec4::new(1.5, 2.0, -0.1, 0.0), ..Default::default() };
        assert_eq!(Placement::from_text(&p.to_text()), Some(p));
        assert_eq!(p.mirrored().position.x, -1.5);
        assert_eq!(p.mirrored().mirrored(), p);
        assert_eq!(Placement::from_text("nothing"), None);
    }
}
