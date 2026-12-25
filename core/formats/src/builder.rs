//! Builds modelbins from plain geometry.

use crate::{
    Result,
    bundle::{OwnedBlob, OwnedBundle, OwnedMetadata, tag},
    codec, err,
    geometry::{Geometry, any_perpendicular, orthonormal_tangent, source_channel},
    mesh::{Bone, Buffer, Element, Layout, Mesh, ModelInfo, PLAIN_UV, Skeleton, Stream, bucket, dxgi},
    params::{Parameter, Parameters, Value},
};
use glam::{Vec2, Vec3, Vec4};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Game {
    Fm5,
    Fh2,
    Fm6,
    Fh3,
    Fm7,
    Fh4,
    Fh5,
    Fm2023,
    Fh6,
}

impl Game {
    pub const ALL: [(Game, &str, &str); 9] = [
        (Game::Fh6, "FH6", "Forza Horizon 6"),
        (Game::Fh5, "FH5", "Forza Horizon 5"),
        (Game::Fm2023, "FM2023", "Forza Motorsport (2023)"),
        (Game::Fh4, "FH4", "Forza Horizon 4"),
        (Game::Fm7, "FM7", "Forza Motorsport 7"),
        (Game::Fh3, "FH3", "Forza Horizon 3"),
        (Game::Fm6, "FM6", "Forza Motorsport 6"),
        (Game::Fh2, "FH2", "Forza Horizon 2"),
        (Game::Fm5, "FM5", "Forza Motorsport 5"),
    ];
    pub fn id(self) -> &'static str {
        Self::ALL.iter().find(|g| g.0 == self).map_or("", |g| g.1)
    }
    pub fn title(self) -> &'static str {
        Self::ALL.iter().find(|g| g.0 == self).map_or("", |g| g.2)
    }
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.iter().find(|g| g.1 == id).map(|g| g.0)
    }
    /// Versions of the bundle, the model and the mesh blobs.
    pub fn versions(self) -> ((u8, u8), (u8, u8), (u8, u8)) {
        match self {
            Game::Fm5 | Game::Fh2 => ((1, 0), (1, 1), (1, 7)),
            Game::Fm6 | Game::Fm7 => ((1, 1), (1, 2), (1, 7)),
            Game::Fh3 | Game::Fm2023 => ((1, 1), (1, 2), (1, 8)),
            Game::Fh4 | Game::Fh5 => ((1, 1), (1, 2), (1, 9)),
            Game::Fh6 => ((1, 1), (1, 4), (1, 12)),
        }
    }
    pub fn vertex(self) -> VertexFormat {
        let (uvs, tangents, color, half, flags) = match self {
            Game::Fm5 | Game::Fh2 => (4, 2, false, true, 0x6F),
            Game::Fm6 | Game::Fm7 => (4, 2, false, false, 0x6F),
            Game::Fh3 | Game::Fh4 => (5, 2, true, false, 0x4FF),
            Game::Fh5 | Game::Fh6 => (5, 3, true, false, 0x4FF),
            Game::Fm2023 => (5, 3, false, false, 0xFF),
        };
        VertexFormat { uvs, tangents, color, half, flags }
    }
}

/// What the second vertex buffer holds besides the normal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VertexFormat {
    pub uvs: usize,
    pub tangents: usize,
    pub color: bool,
    /// Normals and tangents as half floats, in the oldest games
    pub half: bool,
    pub flags: u32,
}

impl VertexFormat {
    pub fn elements(&self) -> usize {
        1 + self.uvs + self.tangents + usize::from(self.color)
    }
    pub fn stride(&self) -> usize {
        let normal = if self.half { 8 } else { 4 };
        normal * (1 + self.tangents) + 4 * self.uvs + if self.color { 4 } else { 0 }
    }
    fn normal_format(&self) -> i32 {
        if self.half { dxgi::RGBA16_FLOAT } else { dxgi::RG16_SNORM }
    }
    pub fn layout(&self) -> Layout {
        let mut names: Vec<String> = ["POSITION", "NORMAL", "TEXCOORD", "TANGENT"].map(str::to_owned).into();
        if self.color {
            names.push("COLOR".into());
        }
        let mut layout = Layout { names, flags: self.flags, ..Layout::default() };
        let mut add = |name: i16, index: usize, slot: i16, format: i32, packed: i32| {
            layout.elements.push(Element { name, index: index as i16, slot, format, offset: -1, ..Element::default() });
            layout.packed.push(packed);
        };
        add(0, 0, 0, dxgi::RGBA16_SNORM, 49);
        add(1, 0, 1, self.normal_format(), if self.half { 9 } else { 52 });
        (0..self.uvs).for_each(|i| add(2, i, 1, dxgi::RG16_UNORM, 46));
        let (format, packed) = if self.half { (dxgi::RGBA16_FLOAT, 9) } else { (dxgi::RGB10A2_UNORM, 48) };
        (0..self.tangents).for_each(|i| add(3, i, 1, format, packed));
        if self.color {
            add(4, 0, 1, dxgi::RGBA8_UNORM, 22);
        }
        layout
    }
}

/// One object of the new model.
#[derive(Debug, Clone)]
pub struct Object {
    pub geometry: Geometry,
    /// Finished material; a reference to the library by name otherwise
    pub material: Option<OwnedBlob>,
    /// Path of the library material if it differs from the name
    pub material_path: Option<String>,
    /// Bits of [`bucket`]
    pub bucket: u16,
    /// Levels of detail this object belongs to; all chosen ones if empty
    pub lods: Vec<u8>,
    pub bone: i16,
    pub shadow: bool,
    pub morph_damage: bool,
    /// Own size of a rim part, instead of the one in the options
    pub wheel: Option<Wheel>,
}

impl Object {
    pub fn new(geometry: Geometry) -> Self {
        Self {
            geometry,
            material: None,
            material_path: None,
            bucket: bucket::OPAQUE | bucket::NOT_SHADOW,
            lods: Vec::new(),
            bone: 1,
            shadow: true,
            morph_damage: true,
            wheel: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Options {
    pub game: Game,
    /// Levels of detail, 0 to 5
    pub lods: Vec<u8>,
    /// One mesh for all levels instead of one each
    pub single_mesh: bool,
    pub shadows: bool,
    pub skeleton: Option<Skeleton>,
    /// Same step for all parts, so shared edges stay closed
    pub shared_radius: f32,
    pub wheel: Option<Wheel>,
}

impl Options {
    pub fn new(game: Game) -> Self {
        Self { game, lods: (0..6).collect(), single_mesh: false, shadows: true, skeleton: None, shared_radius: 0.0, wheel: None }
    }
}

/// Size of a rim model. The game stretches rims to the size of the car: width from 0 to 1, radius fixed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wheel {
    pub min_x: f32,
    pub max_x: f32,
    pub center: Vec2,
    pub radius: f32,
    /// Radius it is stored with; the game expects 0.1397 at the lip
    pub canonical: f32,
}

impl Wheel {
    const RADIUS: f32 = 0.1397;
    const WIDTH_MORPH: f32 = -0.899_902_34;
    const RADIUS_MORPH: f32 = 0.02575 / Self::RADIUS;

    pub fn measure<'a>(points: impl Iterator<Item = &'a Vec3> + Clone) -> Result<Self> {
        let (min, max) = points.clone().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        if !min.is_finite() || !max.is_finite() {
            return err("The wheel has no geometry");
        }
        let center = Vec2::new(min.y + max.y, min.z + max.z) * 0.5;
        let mut radius = points.map(|p| (Vec2::new(p.y, p.z) - center).length()).fold(0.0, f32::max);
        if radius <= 1e-6 {
            radius = 1.0;
        }
        let flat = max.x - min.x <= 1e-6;
        let (min_x, max_x) = if flat { (min.x - 0.5, max.x + 0.5) } else { (min.x, max.x) };
        Ok(Self { min_x, max_x, center, radius, canonical: Self::RADIUS })
    }
    fn encode(&self, p: Vec3) -> Vec3 {
        let x = (p.x - self.min_x) / (self.max_x - self.min_x) * 2.0 - 1.0;
        Vec3::new(x, (p.y - self.center.x) / self.radius, (p.z - self.center.y) / self.radius).clamp(Vec3::NEG_ONE, Vec3::ONE)
    }
}

/// Radius that covers all points with the reserve the game's own models have.
pub fn shared_radius<'a>(points: impl Iterator<Item = &'a Vec3>) -> f32 {
    let (min, max) = points
        .filter(|p| p.is_finite())
        .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    if !min.is_finite() {
        return 0.0;
    }
    let size = (max - min).max_element();
    if size <= 0.0 { 0.55 } else { size * 1.1 / 2.0 }
}

const STEPS: f32 = 32767.0;

/// Distance of two storable positions. Powers of two, so parts of one car share the same grid.
fn lattice_step(radius: f32) -> f32 {
    let radius = if radius.is_finite() { radius.max(4.0) } else { 4.0 };
    let mut step = 2f32.powi((radius / STEPS).log2().ceil() as i32);
    while step * STEPS < radius {
        step *= 2.0;
    }
    step
}

fn snorm(v: f32) -> [u8; 2] {
    let v = if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
    ((v * STEPS).round_ties_even() as i16).to_le_bytes()
}
fn unorm(v: f32) -> [u8; 2] {
    let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    ((v * 65535.0).round_ties_even() as u16).to_le_bytes()
}
/// 16-bit float, rounded to even as .NET does it.
pub fn half(v: f32) -> [u8; 2] {
    let bits = v.to_bits();
    let sign = (bits >> 16 & 0x8000) as u16;
    let exponent = (bits >> 23 & 0xFF) as i32 - 127 + 15;
    let mantissa = bits & 0x7F_FFFF;
    let value = if v.is_nan() {
        0x7E00
    } else if exponent >= 31 {
        0x7C00
    } else if exponent <= 0 {
        if exponent < -10 {
            0
        } else {
            let full = mantissa | 0x80_0000;
            let shift = (14 - exponent) as u32;
            let (value, rest, middle) = (full >> shift, full & ((1 << shift) - 1), 1 << (shift - 1));
            (value + u32::from(rest > middle || rest == middle && value & 1 == 1)) as u16
        }
    } else {
        let value = (exponent as u32) << 10 | mantissa >> 13;
        let rest = mantissa & 0x1FFF;
        (value + u32::from(rest > 0x1000 || rest == 0x1000 && value & 1 == 1)) as u16
    };
    (sign | value).to_le_bytes()
}
fn pack_tangent(t: Vec4) -> [u8; 4] {
    let part = |v: f32, max: f32| ((v * 0.5 + 0.5).clamp(0.0, 1.0) * max + 0.5) as u32;
    (part(t.x, 1023.0) | part(t.y, 1023.0) << 10 | part(t.z, 1023.0) << 20 | part(t.w, 3.0) << 30).to_le_bytes()
}

/// Geometry in the form the game reads.
struct Packed {
    positions: Vec<u8>,
    vertices: Vec<u8>,
    morphs: Vec<u8>,
    scale: Vec4,
    translate: Vec4,
    uv_transforms: [Vec4; 5],
    min: Vec3,
    max: Vec3,
}

/// Stretches channels that leave the range from 0 to 1; more cannot be stored.
fn uv_transform(uvs: &[Vec2]) -> Vec4 {
    let points = uvs.iter().map(|uv| Vec2::new(uv.x, 1.0 - uv.y)).filter(|p| p.is_finite());
    let (min, max) = points.fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)));
    if min.x > max.x || (min.min_element() >= 0.0 && max.max_element() <= 1.0) {
        return PLAIN_UV;
    }
    let size = |v: f32| if v > 1e-6 { v } else { 1.0 };
    Vec4::new(min.x, size(max.x - min.x), min.y, size(max.y - min.y))
}

fn pack(g: &Geometry, options: &Options, wheel: Option<&Wheel>) -> Result<Packed> {
    if g.positions.is_empty() {
        return err(format!("{} has no vertices", g.name));
    }
    let format = options.game.vertex();
    let (min, max) = g.bounds();
    let size = (max - min).max_element();
    let own = if size == 0.0 { 1.1 } else { size * 1.1 } / 2.0;
    let step = lattice_step(own.max(options.shared_radius));
    let radius = step * STEPS;
    let center = ((min + max) / 2.0 / step).map(f32::round_ties_even) * step;

    let channel = |slot: usize| source_channel_like_original(slot, g.uvs.len()).map(|c| &g.uvs[c]);
    let mut uv_transforms = [PLAIN_UV; 5];
    for (slot, transform) in uv_transforms.iter_mut().enumerate().take(format.uvs) {
        *transform = channel(slot).map_or(PLAIN_UV, |uvs| uv_transform(uvs));
    }
    let mut p = Packed {
        positions: Vec::with_capacity(g.positions.len() * 8),
        vertices: Vec::with_capacity(g.positions.len() * format.stride()),
        morphs: Vec::new(),
        scale: Vec4::new(radius, radius, radius, 1.0),
        translate: center.extend(0.0),
        uv_transforms,
        min,
        max,
    };
    if let Some(wheel) = wheel {
        let r = wheel.canonical;
        (p.scale, p.translate) = (Vec4::new(0.5, r, r, 0.0), Vec4::new(0.5, 0.0, 0.0, 0.0));
        (p.min, p.max) = (Vec3::new(0.0, -r, -r), Vec3::new(1.0, r, r));
    }
    for i in 0..g.positions.len() {
        let normal = g.normals.get(i).copied().unwrap_or(Vec3::Y);
        let normal = if normal.length_squared() > 1e-12 && normal.x.is_finite() { normal.normalize() } else { Vec3::Y };
        let first = g.tangents.get(i).copied().unwrap_or(any_perpendicular(normal).extend(1.0));
        let tangent = orthonormal_tangent(normal, first);
        let raw = match wheel {
            Some(wheel) => wheel.encode(g.positions[i]),
            None => (g.positions[i] - center) / radius,
        };
        for v in [raw.x, raw.y, raw.z, normal.x] {
            p.positions.extend(snorm(v));
        }
        if wheel.is_some() {
            let width = if raw.x >= 0.9 { Wheel::WIDTH_MORPH } else { 0.0 };
            let radial = [raw.y * Wheel::RADIUS_MORPH, raw.z * Wheel::RADIUS_MORPH];
            for v in [width, 0.0, 0.0, 0.0, 0.0, radial[0], radial[1], 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] {
                p.morphs.extend(half(v));
            }
        }
        let out = &mut p.vertices;
        if format.half {
            [normal.y, normal.z, 0.0, 1.0].iter().for_each(|v| out.extend(half(*v)));
        } else {
            out.extend(snorm(normal.y));
            out.extend(snorm(normal.z));
        }
        for (slot, t) in p.uv_transforms.iter().enumerate().take(format.uvs) {
            let uv = channel(slot).map_or(Vec2::ZERO, |uvs| uvs[i]);
            out.extend(unorm((uv.x - t.x) / t.y));
            out.extend(unorm((1.0 - uv.y - t.z) / t.w));
        }
        for slot in 0..format.tangents {
            let t = g.tangent_sets.get(slot).and_then(|s| s.get(i)).map_or(tangent, |t| orthonormal_tangent(normal, *t));
            if format.half {
                t.to_array().iter().for_each(|v| out.extend(half(*v)));
            } else {
                out.extend(pack_tangent(t));
            }
        }
        if format.color {
            let color = g.colors.as_ref().map_or(Vec4::ONE, |c| c[i]);
            let byte = |v: f32| (if v.is_finite() { v.clamp(0.0, 1.0) } else { 1.0 } * 255.0).round_ties_even() as u8;
            out.extend(color.to_array().map(byte));
        }
    }
    Ok(p)
}

/// The last channel fills all further slots.
fn source_channel_like_original(slot: usize, available: usize) -> Option<usize> {
    source_channel(slot, available).map(|c| if slot >= available { available - 1 } else { c })
}

fn meta(tag: u32, version: u8, data: Vec<u8>) -> OwnedMetadata {
    OwnedMetadata { tag, version, data }
}
pub fn id_meta(id: i32) -> OwnedMetadata {
    meta(tag::META_ID, 0, id.to_le_bytes().to_vec())
}
pub fn name_meta(name: &str) -> OwnedMetadata {
    meta(tag::META_NAME, 0, name.as_bytes().to_vec())
}
pub fn box_meta(min: Vec3, max: Vec3) -> OwnedMetadata {
    let values = [min.to_array(), max.to_array()].concat();
    meta(tag::META_BOX, 0, values.iter().flat_map(|v| v.to_le_bytes()).collect())
}
fn blob(tag: u32, version: (u8, u8), metadata: Vec<OwnedMetadata>) -> OwnedBlob {
    OwnedBlob { tag, version, metadata, data: Vec::new() }
}

pub const MATERIAL_LIBRARY: &str = "Game:\\Media\\cars\\_library\\materials\\";

/// Full path of a library material from its name or a shorter path.
pub fn material_path(name: &str, path: Option<&str>) -> String {
    let path = path.map(str::trim).filter(|p| !p.is_empty()).unwrap_or(name.trim());
    let path = if path.is_empty() { "error" } else { path }.replace('/', "\\");
    let mut path = path.trim_start_matches('\\');
    let lower = path.to_lowercase();
    let library = MATERIAL_LIBRARY.to_lowercase();
    if lower.starts_with(&library) {
        path = &path[library.len()..];
    } else if lower.starts_with(&library[6..]) {
        path = &path[library.len() - 6..];
    } else if lower.starts_with("game:\\") {
        return with_extension(path);
    }
    with_extension(&format!("{MATERIAL_LIBRARY}{}", path.trim_start_matches('\\')))
}
fn with_extension(path: &str) -> String {
    if path.to_lowercase().ends_with(".materialbin") { path.into() } else { format!("{path}.materialbin") }
}

/// Material that only points to a file of the game's library.
pub fn library_material(name: &str, path: Option<&str>) -> Result<OwnedBlob> {
    let mut resource = blob(tag::MATERIAL_RESOURCE, (1, 0), vec![name_meta(name), meta(tag::META_ATLAS, 2, vec![0, 0])]);
    resource.data = codec::write(&mut material_path(name, path), |c, s| c.string7(s))?;
    let inner = OwnedBundle { version: (1, 1), blobs: vec![resource, Parameters::empty_blob()] };
    let mut material = blob(tag::MATERIAL_INSTANCE, (1, 0), vec![name_meta(name)]);
    material.data = inner.write()?;
    Ok(material)
}

const FLAKE_TILING: u32 = 0x9EFB_EA4A;

/// The builder writes the finished texture scale, so the paint must not scale it again.
fn fix_car_paint(material: &mut OwnedBlob, name: &str) -> Result<()> {
    if !name.to_lowercase().contains("carpaint") {
        return Ok(());
    }
    let mut inner = OwnedBundle::parse(&material.data)?;
    if inner.first(tag::MATERIAL_PARAMETERS).is_none() {
        inner.blobs.push(Parameters::empty_blob());
    }
    let list = inner.first_mut(tag::MATERIAL_PARAMETERS).expect("just added");
    let mut parameters = Parameters::read(list)?;
    let tiling = Parameter { version: (2, 0), hash: FLAKE_TILING, value: Value::Vector2(Vec2::ONE), ..Parameter::default() };
    match parameters.list.iter_mut().find(|p| p.hash == FLAKE_TILING) {
        Some(p) => *p = tiling,
        None => parameters.list.push(tiling),
    }
    parameters.write(list)?;
    material.data = inner.write()?;
    Ok(())
}

pub fn build(objects: &[Object], options: &Options) -> Result<OwnedBundle> {
    let mut lods: Vec<u8> = options.lods.iter().copied().filter(|l| *l <= 5).collect();
    lods.sort_unstable();
    lods.dedup();
    if objects.is_empty() || lods.is_empty() {
        return err("Choose at least one object and one level of detail");
    }
    let game = options.game;
    let (bundle_version, model_version, mesh_version) = game.versions();
    let format = game.vertex();
    let wheel = options.wheel.is_some();
    // Rims number their buffers from zero, other models from one.
    let position_buffer = if !wheel { 1 } else if game == Game::Fh5 { -1 } else { 0 };
    let first_vertex_buffer = position_buffer + 1;
    let buffer_minor = if wheel && game == Game::Fh5 { 0 } else { u8::from(bundle_version >= (1, 1)) };

    let mut bundle = OwnedBundle { version: bundle_version, blobs: Vec::new() };
    let mut skeleton = blob(tag::SKELETON, (1, 0), Vec::new());
    options.skeleton.clone().filter(|s| !s.bones.is_empty()).unwrap_or_else(Skeleton::single).write(&mut skeleton)?;
    bundle.blobs.push(skeleton);
    let mut morph = blob(tag::MORPH, (0, 0), Vec::new());
    let mut names: Vec<String> = vec!["weight[0]".into()];
    if wheel {
        names.push("weight[1]".into());
    }
    morph.data = codec::write(&mut names, |c, names| {
        c.u16(&mut (names.len() as u16))?;
        names.iter_mut().try_for_each(|n| c.string32(n))
    })?;
    bundle.blobs.push(morph);

    let mut materials: Vec<&str> = Vec::new();
    for object in objects {
        let name = object.geometry.material.as_str();
        if materials.contains(&name) {
            continue;
        }
        let mut material = match &object.material {
            Some(material) => material.clone(),
            None => library_material(name, object.material_path.as_deref())?,
        };
        fix_car_paint(&mut material, name)?;
        (material.tag, material.version) = (tag::MATERIAL_INSTANCE, (1, 0));
        material.metadata.retain(|m| m.tag != tag::META_ID);
        material.metadata.push(id_meta(materials.len() as i32));
        bundle.blobs.push(material);
        materials.push(name);
    }

    let (mut indices, mut positions) = (Vec::new(), Vec::new());
    let (mut vertex_buffers, mut morph_buffers) = (Vec::new(), Vec::new());
    let (mut min, mut max) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    let mut meshes = 0u16;
    for (i, object) in objects.iter().enumerate() {
        let g = &object.geometry;
        let packed = pack(g, options, object.wheel.as_ref().or(options.wheel.as_ref()))?;
        (min, max) = (min.min(packed.min), max.max(packed.max));
        let vertex_buffer = first_vertex_buffer + i as i32;
        let mut mesh = Mesh {
            bone: if wheel { 0 } else { object.bone },
            index_count: g.indices.len() as i32,
            triangle_count: g.indices.len() as i32 / 3,
            first_index: (indices.len() / 4) as i32,
            vertex_count: g.positions.len() as u32,
            morph_targets: if wheel { 2 } else { 1 },
            morph_buffer: if wheel { i as i32 } else { -1 },
            uv_transforms: packed.uv_transforms,
            scale: packed.scale,
            translate: packed.translate,
            ..Mesh::default()
        };
        let material = materials.iter().position(|m| *m == g.material).unwrap_or(0) as i16;
        let position = Stream { buffer: position_buffer, slot: 0, stride: 8, offset: positions.len() as u32, reserved: 0 };
        let vertices = Stream { buffer: vertex_buffer, slot: 1, stride: format.stride() as u32, offset: 0, reserved: 0 };
        let chosen: Vec<Option<u8>> = if options.single_mesh {
            vec![None]
        } else {
            lods.iter().filter(|l| object.lods.is_empty() || object.lods.contains(l)).map(|l| Some(*l)).collect()
        };
        for lod in chosen {
            for shadow in [false, true] {
                if shadow && !(options.shadows && (object.shadow || lod.is_none())) {
                    continue;
                }
                mesh.materials = vec![vec![-1, if shadow { -1 } else { material }, -1, -1]];
                mesh.layout = shadow.into();
                mesh.bucket = if shadow { bucket::OPAQUE | bucket::SHADOW } else { object.bucket };
                mesh.morph_damage = !wheel && object.morph_damage && lod.is_none_or(|l| l <= 4);
                mesh.lods = match lod {
                    None => 0x7F,
                    Some(0) => 3,
                    Some(l) => 1 << (l + 1),
                };
                mesh.streams = if shadow { vec![position.clone()] } else { vec![position.clone(), vertices.clone()] };
                let name = match lod {
                    _ if shadow => "Shadow".to_owned(),
                    None => format!("{}_LODAll", g.name),
                    Some(l) => format!("{}_LOD{l}", g.name),
                };
                let mut b = blob(tag::MESH, mesh_version, vec![name_meta(&name), box_meta(packed.min, packed.max)]);
                mesh.write(&mut b)?;
                bundle.blobs.push(b);
                meshes += 1;
            }
        }
        indices.extend(g.indices.iter().flat_map(|i| i.to_le_bytes()));
        positions.extend(packed.positions);
        let buffer = Buffer {
            stride: format.stride() as u16,
            elements: format.elements() as u8,
            format: format.normal_format(),
            data: packed.vertices,
        };
        let mut b = blob(tag::VERTEX_BUFFER, (1, buffer_minor), vec![id_meta(vertex_buffer)]);
        buffer.write(&mut b)?;
        vertex_buffers.push(b);
        if wheel {
            let mut b = blob(tag::MORPH_BUFFER, (1, buffer_minor), vec![id_meta(i as i32)]);
            Buffer { stride: 32, elements: 4, format: dxgi::RGBA16_FLOAT, data: packed.morphs }.write(&mut b)?;
            morph_buffers.push(b);
        }
    }

    let mut b = blob(tag::INDEX_BUFFER, (1, 0), vec![id_meta(0)]);
    Buffer { stride: 4, elements: 1, format: dxgi::R32_UINT, data: indices }.write(&mut b)?;
    bundle.blobs.push(b);
    let mut b = blob(tag::VERTEX_LAYOUT, (1, 1), vec![id_meta(0)]);
    format.layout().write(&mut b)?;
    bundle.blobs.push(b);
    let mut b = blob(tag::VERTEX_LAYOUT, (1, 1), vec![id_meta(1)]);
    let mut only_position = format.layout();
    only_position.names.truncate(1);
    only_position.elements.truncate(1);
    only_position.packed.truncate(1);
    only_position.flags = 0;
    only_position.write(&mut b)?;
    bundle.blobs.push(b);
    let mut b = blob(tag::VERTEX_BUFFER, (1, buffer_minor), vec![id_meta(position_buffer)]);
    Buffer { stride: 8, elements: 1, format: dxgi::RGBA16_SNORM, data: positions }.write(&mut b)?;
    bundle.blobs.push(b);
    let buffers = 2 + vertex_buffers.len() + morph_buffers.len();
    bundle.blobs.extend(vertex_buffers);
    bundle.blobs.extend(morph_buffers);

    let mut trailing = Vec::new();
    if model_version >= (1, 3) {
        trailing.push(0);
    }
    trailing.push(u8::from(model_version >= (1, 4)));
    let info = ModelInfo {
        meshes,
        buffers: buffers as u16,
        layouts: 2,
        materials: materials.len() as u16,
        has_lod: true,
        min_lod: *lods.last().expect("not empty") as i8,
        max_lod: -1,
        lods: if options.single_mesh { 0x7F } else { lods.iter().fold(1, |f, l| f | 1 << (l + 1)) },
        decompress: u8::from(model_version >= (1, 2)),
        trailing,
    };
    let mut b = blob(tag::MODEL, model_version, vec![box_meta(min, max)]);
    info.write(&mut b)?;
    bundle.blobs.push(b);
    Ok(bundle)
}

/// Skeleton with the given bone names, all at the origin.
pub fn named_skeleton(names: &[&str]) -> Skeleton {
    let bones = names.iter().enumerate();
    let bones = bones.map(|(i, n)| Bone { name: (*n).into(), parent: if i == 0 { -1 } else { 0 }, ..Bone::default() });
    Skeleton { bones: bones.collect(), trailing: vec![0; 4] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_floats() {
        for (value, bits) in [(0.0, 0u16), (1.0, 0x3C00), (-2.0, 0xC000), (65504.0, 0x7BFF), (1e9, 0x7C00), (5.96e-8, 1), (0.1, 0x2E66)] {
            assert_eq!(half(value), bits.to_le_bytes(), "{value}");
        }
    }

    #[test]
    fn library_paths() {
        let full = "Game:\\Media\\cars\\_library\\materials\\metal\\chrome.materialbin";
        for path in ["metal/chrome", "\\metal\\chrome.materialbin", full, "media\\cars\\_library\\materials\\metal\\chrome"] {
            assert_eq!(material_path("x", Some(path)), full);
        }
        assert_eq!(material_path("Game:\\Media\\a.materialbin", None), "Game:\\Media\\a.materialbin");
        assert!(material_path(" ", None).ends_with("materials\\error.materialbin"));
    }
}
