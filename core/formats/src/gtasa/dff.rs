//! Models of San Andreas (DFF): reading them, changing their materials, and building new ones.

use super::{ATOMIC, BIN_MESH, Body, CLUMP, Chunk, Cursor, EXTENSION, FRAME_LIST, FRAME_NAME, GEOMETRY, GEOMETRY_LIST, MATERIAL, MATERIAL_LIST, STRING, STRUCT, TEXTURE, latin, to_game};
use crate::{Error, Result, err, geometry::Geometry};
use glam::{Mat3, Mat4, Vec2, Vec3, Vec4};

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub name: String,
    pub parent: Option<usize>,
    pub local: Mat4,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub color: [u8; 4],
    pub texture: Option<String>,
    pub mask: Option<String>,
    /// Ambient, specular and diffuse
    pub light: [f32; 3],
    /// Strength of the reflection from the plugin of the game, 0 when there is none
    pub reflection: f32,
    pub specular: f32,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Mesh {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Vec<Vec<Vec2>>,
    pub colors: Option<Vec<[u8; 4]>>,
    /// Corners and the number of the material
    pub triangles: Vec<([u16; 3], u16)>,
    pub materials: Vec<Material>,
    pub skinned: bool,
}

/// A mesh on a frame
#[derive(Clone, Debug, PartialEq)]
pub struct Atomic {
    pub frame: usize,
    pub mesh: usize,
}

pub struct Dff {
    pub chunks: Vec<Chunk>,
    pub frames: Vec<Frame>,
    pub meshes: Vec<Mesh>,
    pub atomics: Vec<Atomic>,
}

/// Paints the game puts in the place of these colors
pub const PAINT: [([u8; 3], &str); 4] = [([60, 255, 0], "Color 1"), ([255, 0, 175], "Color 2"), ([0, 255, 255], "Color 3"), ([255, 0, 255], "Color 4")];
/// Lamps the game switches by these colors
pub const LAMPS: [([u8; 3], &str); 4] = [([255, 175, 0], "Headlight left"), ([0, 255, 200], "Headlight right"), ([185, 255, 0], "Taillight left"), ([255, 60, 0], "Taillight right")];

/// What a marked color stands for
pub fn role(color: [u8; 4]) -> Option<&'static str> {
    PAINT.iter().chain(&LAMPS).find(|p| p.0 == color[..3]).map(|p| p.1)
}

fn frames(list: &Chunk) -> Result<Vec<Frame>> {
    let mut c = Cursor(list.head());
    let count = c.u32()? as usize;
    let mut out: Vec<Frame> = Vec::new();
    for i in 0..count {
        let r: [f32; 9] = c.floats()?;
        let p: [f32; 3] = c.floats()?;
        let parent = c.u32()? as i32;
        c.u32()?;
        let turn = Mat3::from_cols_array(&r);
        let mut local = Mat4::from_mat3(turn);
        local.w_axis = Vec3::from(p).extend(1.0);
        out.push(Frame { name: String::new(), parent: usize::try_from(parent).ok().filter(|p| *p < i), local });
    }
    // The names follow in the same order, one extension for each frame.
    for (frame, extension) in out.iter_mut().zip(list.all(EXTENSION)) {
        frame.name = extension.child(FRAME_NAME).map(|n| latin(n.bytes())).unwrap_or_default();
    }
    Ok(out)
}

fn material(chunk: &Chunk) -> Result<Material> {
    let mut c = Cursor(chunk.head());
    c.u32()?;
    let color: [u8; 4] = c.take(4)?.try_into().unwrap();
    c.u32()?;
    let textured = c.u32()? != 0;
    let light = if chunk.library() > 0x30400 { c.floats().unwrap_or([1.0; 3]) } else { [1.0; 3] };
    let texture = chunk.child(TEXTURE).filter(|_| textured);
    let mut names = texture.into_iter().flat_map(|t| t.all(STRING)).map(Chunk::string);
    let float = |id: u32, at: usize| chunk.plugin(id).and_then(|p| Some(f32::from_le_bytes(p.get(at..at + 4)?.try_into().ok()?)));
    Ok(Material {
        color,
        texture: names.next().filter(|n| !n.is_empty()),
        mask: names.next().filter(|n| !n.is_empty()),
        light,
        reflection: float(0x0253_F2FC, 16).unwrap_or(0.0),
        specular: float(0x0253_F2F6, 0).unwrap_or(0.0),
    })
}

fn mesh(chunk: &Chunk) -> Result<Mesh> {
    let mut c = Cursor(chunk.head());
    let format = c.u32()?;
    let (triangles, vertices, shapes) = (c.u32()? as usize, c.u32()? as usize, c.u32()?);
    if chunk.library() < 0x34000 {
        c.floats::<3>()?;
    }
    if format & 0x0100_0000 != 0 {
        return err("The model is stored for a console and cannot be read");
    }
    if vertices > 65536 || triangles > 1_000_000 {
        return err("The model has impossible sizes. It may be locked");
    }
    let sets = match format >> 16 & 0xFF {
        0 if format & 0x80 != 0 => 2,
        0 if format & 0x04 != 0 => 1,
        n => n as usize,
    };
    let mut out = Mesh { skinned: chunk.plugin(0x116).is_some(), ..Mesh::default() };
    if format & 0x08 != 0 {
        out.colors = Some(c.take(vertices * 4)?.as_chunks::<4>().0.to_vec());
    }
    for _ in 0..sets {
        let mut set = Vec::with_capacity(vertices);
        for _ in 0..vertices {
            set.push(Vec2::from(c.floats::<2>()?));
        }
        out.uvs.push(set);
    }
    for _ in 0..triangles {
        let [b, a, material, third] = [c.u16()?, c.u16()?, c.u16()?, c.u16()?];
        if [a, b, third].iter().all(|v| (*v as usize) < vertices) {
            out.triangles.push(([a, b, third], material));
        }
    }
    if shapes > 0 {
        c.floats::<4>()?;
        let (points, normals) = (c.u32()? != 0, c.u32()? != 0);
        for (list, there) in [(&mut out.positions, points), (&mut out.normals, normals)] {
            for _ in 0..if there { vertices } else { 0 } {
                list.push(Vec3::from(c.floats::<3>()?));
            }
        }
    }
    if out.positions.len() != vertices {
        return err("The model has no positions. It may be locked");
    }
    if let Some(list) = chunk.child(MATERIAL_LIST) {
        let mut c = Cursor(list.head());
        let mut own = list.all(MATERIAL);
        for _ in 0..c.u32()? {
            let same = c.u32()? as i32;
            let next = match usize::try_from(same) {
                Ok(i) => out.materials.get(i).cloned().ok_or_else(|| Error("A material points nowhere".into()))?,
                Err(_) => material(own.next().ok_or_else(|| Error("A material is missing".into()))?)?,
            };
            out.materials.push(next);
        }
    }
    // Some exporters leave the list of triangles empty and only fill the one the graphics card gets.
    if out.triangles.is_empty() && let Some(data) = chunk.plugin(BIN_MESH) {
        out.triangles = bin_mesh(data, vertices)?;
    }
    Ok(out)
}

fn bin_mesh(data: &[u8], vertices: usize) -> Result<Vec<([u16; 3], u16)>> {
    let mut c = Cursor(data);
    let (strip, groups) = (c.u32()? == 1, c.u32()?);
    c.u32()?;
    let mut out = Vec::new();
    for _ in 0..groups {
        let (count, material) = (c.u32()? as usize, c.u32()? as u16);
        let corners: Vec<u32> = c.take(count.checked_mul(4).ok_or_else(|| Error("Damaged list of triangles".into()))?)?.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect();
        let mut add = |t: [u32; 3]| {
            if t.iter().all(|v| (*v as usize) < vertices) && t[0] != t[1] && t[1] != t[2] && t[0] != t[2] {
                out.push((t.map(|v| v as u16), material));
            }
        };
        if strip {
            corners.windows(3).enumerate().for_each(|(i, w)| add(if i % 2 == 0 { [w[0], w[1], w[2]] } else { [w[1], w[0], w[2]] }));
        } else {
            corners.as_chunks::<3>().0.iter().for_each(|t| add(*t));
        }
    }
    Ok(out)
}

impl Dff {
    pub fn read(data: &[u8]) -> Result<Self> {
        let chunks = super::read(data)?;
        let clump = chunks.iter().find(|c| c.id == CLUMP).ok_or_else(|| Error("The file holds no model".into()))?;
        let list = clump.child(FRAME_LIST).ok_or_else(|| Error("The model has no frames".into()))?;
        let frames = frames(list)?;
        let meshes = clump.child(GEOMETRY_LIST).map(|l| l.all(GEOMETRY).map(mesh).collect::<Result<Vec<_>>>()).transpose()?.unwrap_or_default();
        let mut atomics = Vec::new();
        for atomic in clump.all(ATOMIC) {
            let mut c = Cursor(atomic.head());
            let (frame, mesh) = (c.u32()? as usize, c.u32()? as usize);
            if frame < frames.len() && mesh < meshes.len() {
                atomics.push(Atomic { frame, mesh });
            }
        }
        Ok(Self { frames, meshes, atomics, chunks })
    }

    pub fn write(&self) -> Vec<u8> {
        super::write(&self.chunks)
    }

    /// Place of a frame in the model
    pub fn world(&self, mut frame: usize) -> Mat4 {
        let mut out = self.frames[frame].local;
        while let Some(parent) = self.frames[frame].parent {
            out = self.frames[parent].local * out;
            frame = parent;
        }
        out
    }

    /// Whether this is a vehicle: it has places for wheels.
    pub fn is_vehicle(&self) -> bool {
        self.frames.iter().any(|f| f.name.eq_ignore_ascii_case("wheel_rf_dummy") || f.name.eq_ignore_ascii_case("wheel_front"))
    }

    /// Meshes at their places in the axes of this app, one for each material. The number says which material of which mesh it is.
    /// The one wheel of a vehicle is shown at all places for wheels. Damaged parts and the far model are named but told apart by [`Placed::hidden`].
    pub fn placed(&self) -> Vec<Placed> {
        let mut out = Vec::new();
        let wheels: Vec<usize> = (0..self.frames.len()).filter(|i| self.frames[*i].name.to_lowercase().starts_with("wheel_") && self.frames[*i].name.to_lowercase().ends_with("_dummy")).collect();
        for atomic in &self.atomics {
            let name = self.frames[atomic.frame].name.clone();
            let lower = name.to_lowercase();
            let mesh = &self.meshes[atomic.mesh];
            let own = self.world(atomic.frame);
            let mut places = vec![own];
            if lower == "wheel" && wheels.len() > 1 {
                let holder = self.frames[atomic.frame].parent;
                let inside = holder.map_or(Mat4::IDENTITY, |h| self.world(h).inverse() * own);
                places = wheels
                    .iter()
                    .map(|w| {
                        let place = self.world(*w);
                        // The game turns the wheels of the left side around.
                        let left = self.frames[*w].name.to_lowercase().starts_with("wheel_l");
                        let holder_left = holder.is_some_and(|h| self.frames[h].name.to_lowercase().starts_with("wheel_l"));
                        let turn = if left != holder_left { Mat4::from_rotation_z(std::f32::consts::PI) } else { Mat4::IDENTITY };
                        Mat4::from_translation(place.w_axis.truncate()) * turn * inside
                    })
                    .collect();
            }
            let hidden = lower.ends_with("_dam") || lower.ends_with("_vlo");
            for (number, place) in places.iter().enumerate() {
                for material in 0..mesh.materials.len().max(1) {
                    let triangles = mesh.triangles.iter().filter(|t| t.1 as usize == material);
                    let g = part(mesh, triangles.map(|t| t.0), *place);
                    if !g.indices.is_empty() {
                        out.push(Placed { name: name.clone(), mesh: atomic.mesh, material, copy: number, hidden, geometry: g });
                    }
                }
            }
        }
        out
    }

    /// The triangles of a mesh around its frame, one piece for each material
    pub fn pieces(&self, mesh: usize) -> Vec<(Geometry, usize)> {
        let mesh = &self.meshes[mesh];
        let one = |m: usize| (part(mesh, mesh.triangles.iter().filter(|t| t.1 as usize == m).map(|t| t.0), Mat4::IDENTITY), m);
        (0..mesh.materials.len()).map(one).filter(|p| !p.0.indices.is_empty()).collect()
    }

    /// Place of a frame in the axes of this app
    pub fn world_view(&self, frame: usize) -> Mat4 {
        let turn = Mat4::from_cols(-glam::Vec4::X, glam::Vec4::Z, glam::Vec4::Y, glam::Vec4::W);
        turn * self.world(frame) * turn
    }

    /// Puts other triangles and materials in the place of a mesh.
    pub fn replace(&mut self, mesh: usize, pieces: &[(Geometry, usize)], materials: &[Material]) -> Result<()> {
        if self.meshes.get(mesh).is_none_or(|m| m.skinned) {
            return err("A mesh that bends with bones cannot be replaced");
        }
        let missing = || Error("This mesh is not in the model".into());
        let clump = self.chunks.iter_mut().find(|c| c.id == CLUMP).ok_or_else(missing)?;
        let version = clump.version;
        let list = clump.chunks_mut().iter_mut().find(|c| c.id == GEOMETRY_LIST).ok_or_else(missing)?;
        let place = list.chunks_mut().iter_mut().filter(|c| c.id == GEOMETRY).nth(mesh).ok_or_else(missing)?;
        let mut new = geometry("The part", pieces, materials)?;
        stamp(&mut new, version);
        if new.library() < 0x34000 {
            return err("The model is stored for GTA III or Vice City, and its meshes cannot be replaced");
        }
        self.meshes[mesh] = self::mesh(&new)?;
        *place = new;
        Ok(())
    }

    fn material_mut(&mut self, mesh: usize, material: usize) -> Option<&mut Chunk> {
        let clump = self.chunks.iter_mut().find(|c| c.id == CLUMP)?;
        let list = clump.chunks_mut().iter_mut().find(|c| c.id == GEOMETRY_LIST)?;
        let geometry = list.chunks_mut().iter_mut().filter(|c| c.id == GEOMETRY).nth(mesh)?;
        let materials = geometry.chunks_mut().iter_mut().find(|c| c.id == MATERIAL_LIST)?;
        // Entries may point to an earlier material.
        let head = materials.head().to_vec();
        let points = |i: usize| head.get(4 + i * 4..8 + i * 4).map(|b| i32::from_le_bytes(b.try_into().unwrap()));
        let mut at = material;
        while let Some(earlier) = points(at).filter(|p| *p >= 0) {
            if earlier as usize >= at {
                return None;
            }
            at = earlier as usize;
        }
        let place = (0..at).filter(|i| points(*i).is_some_and(|p| p < 0)).count();
        materials.chunks_mut().iter_mut().filter(|c| c.id == MATERIAL).nth(place)
    }

    /// Changes the color of a material and how it takes light. The color of a part without paint is drawn as it is.
    pub fn set_material(&mut self, mesh: usize, material: usize, new: &Material) -> Result<()> {
        let version = self.chunks.iter().find(|c| c.id == CLUMP).map_or(super::VERSION, |c| c.version);
        let chunk = self.material_mut(mesh, material).ok_or_else(|| Error("This material is not in the model".into()))?;
        let library = chunk.library();
        let Body::Chunks(parts) = &mut chunk.body else { return err("The material is damaged") };
        let Some(Body::Data(head)) = parts.iter_mut().find(|c| c.id == STRUCT).map(|c| &mut c.body) else { return err("The material is damaged") };
        if head.len() < 16 {
            return err("The material is damaged");
        }
        head[4..8].copy_from_slice(&new.color);
        head[12..16].copy_from_slice(&u32::from(new.texture.is_some()).to_le_bytes());
        if library > 0x30400 && head.len() >= 28 {
            new.light.iter().enumerate().for_each(|(i, v)| head[16 + i * 4..20 + i * 4].copy_from_slice(&v.to_le_bytes()));
        }
        parts.retain(|c| c.id != TEXTURE);
        if let Some(name) = &new.texture {
            let at = parts.iter().position(|c| c.id == STRUCT).map_or(0, |i| i + 1);
            let mut texture = texture(name, new.mask.as_deref().unwrap_or(""));
            stamp(&mut texture, version);
            parts.insert(at, texture);
        }
        for (id, value, make) in [(0x0253_F2FC_u32, new.reflection, reflection as fn(f32) -> Vec<u8>), (0x0253_F2F6, new.specular, specular)] {
            let extension = match parts.iter().position(|c| c.id == EXTENSION) {
                Some(i) => &mut parts[i],
                None => {
                    parts.push(Chunk { id: EXTENSION, version, body: Body::Chunks(Vec::new()) });
                    parts.last_mut().unwrap()
                }
            };
            let Body::Chunks(plugins) = &mut extension.body else { continue };
            let at = if id == 0x0253_F2FC { 16 } else { 0 };
            match plugins.iter_mut().find(|c| c.id == id).map(|c| &mut c.body) {
                Some(Body::Data(data)) if data.len() >= at + 4 => data[at..at + 4].copy_from_slice(&value.to_le_bytes()),
                _ if value > 0.0 => plugins.push(Chunk { id, version, body: Body::Data(make(value)) }),
                _ => {}
            }
            if id == 0x0253_F2FC && value > 0.0 && !plugins.iter().any(|c| c.id == MATERIAL_EFFECTS) {
                let mut effects = effects();
                stamp(&mut effects, version);
                plugins.insert(0, effects);
            }
        }
        let all = self.meshes.get_mut(mesh).and_then(|m| m.materials.get_mut(material)).ok_or_else(|| Error("This material is not in the model".into()))?;
        *all = new.clone();
        Ok(())
    }
}

fn reflection(strength: f32) -> Vec<u8> {
    [1.0, 1.0, 0.0, 0.0, strength].iter().flat_map(|v: &f32| v.to_le_bytes()).chain([0; 4]).collect()
}

const MATERIAL_EFFECTS: u32 = 0x120;

/// Tells the game to mirror its surroundings, with the picture all its cars share.
fn effects() -> Chunk {
    let mut out: Vec<u8> = [2u32, 2].iter().flat_map(|v| v.to_le_bytes()).collect();
    out.extend(1.0f32.to_le_bytes());
    out.extend([0u32, 1].iter().flat_map(|v| v.to_le_bytes()));
    out.extend(super::write(&[texture("xvehicleenv128", "")]));
    out.extend([0; 4]);
    Chunk::data(MATERIAL_EFFECTS, out)
}

fn specular(level: f32) -> Vec<u8> {
    let mut out = level.to_le_bytes().to_vec();
    out.extend(b"vehiclespecdot64");
    out.resize(28, 0);
    out
}

fn stamp(chunk: &mut Chunk, version: u32) {
    chunk.version = version;
    chunk.chunks_mut().iter_mut().for_each(|c| stamp(c, version));
}

fn texture(name: &str, mask: &str) -> Chunk {
    Chunk::list(TEXTURE, vec![Chunk::data(STRUCT, vec![6, 0x11, 1, 0]), Chunk::text(name), Chunk::text(mask), Chunk::list(EXTENSION, vec![])])
}

pub struct Placed {
    pub name: String,
    pub mesh: usize,
    pub material: usize,
    /// Which of the wheels
    pub copy: usize,
    /// A damaged part, or the model for far away
    pub hidden: bool,
    pub geometry: Geometry,
}

/// Some triangles of a mesh with only the corners they need
fn part(mesh: &Mesh, triangles: impl Iterator<Item = [u16; 3]>, place: Mat4) -> Geometry {
    let mut known = vec![u32::MAX; mesh.positions.len()];
    let mut g = Geometry { uvs: vec![Vec::new(); mesh.uvs.len()], ..Geometry::default() };
    let mut colors = Vec::new();
    let turn = Mat3::from_mat4(place).inverse().transpose();
    for corner in triangles.flatten().map(usize::from) {
        if known[corner] == u32::MAX {
            known[corner] = g.positions.len() as u32;
            g.positions.push(super::to_view(place.transform_point3(mesh.positions[corner])));
            if let Some(n) = mesh.normals.get(corner) {
                g.normals.push(super::to_view(turn * *n).normalize_or_zero());
            }
            // V points up here and down in the game.
            g.uvs.iter_mut().zip(&mesh.uvs).for_each(|(to, from)| to.push(Vec2::new(from[corner].x, 1.0 - from[corner].y)));
            if let Some(c) = mesh.colors.as_ref().map(|c| c[corner]) {
                colors.push(Vec4::from(c.map(|v| v as f32 / 255.0)));
            }
        }
        g.indices.push(known[corner]);
    }
    if mesh.colors.is_some() {
        g.colors = Some(colors);
    }
    // A place that mirrors turns the triangles inside out.
    if place.determinant() < 0.0 {
        g.indices.as_chunks_mut::<3>().0.iter_mut().for_each(|t| t.swap(1, 2));
    }
    g
}

// ---------------------------------------------------------------- building

/// A part of a new model
pub struct NewPart {
    /// Name of its frame, such as `chassis` or `door_lf_ok`
    pub name: String,
    /// Name of the frame it hangs on
    pub parent: Option<String>,
    /// Where the frame is, in the axes of this app
    pub place: Vec3,
    /// Meshes with the number of their material, around the frame
    pub pieces: Vec<(Geometry, usize)>,
}

fn floats(values: impl IntoIterator<Item = f32>) -> impl Iterator<Item = u8> {
    values.into_iter().flat_map(f32::to_le_bytes)
}

/// Most corners a mesh of the game may have
pub const MOST: usize = 65535;

/// Builds a model. The first frame carries the name of the model and holds everything without a parent.
pub fn build(name: &str, parts: &[NewPart], materials: &[Material]) -> Result<Vec<u8>> {
    let mut frames: Vec<(String, i32, Vec3)> = vec![(name.into(), -1, Vec3::ZERO)];
    let mut geometries = Vec::new();
    let mut atomics = Vec::new();
    for part in parts {
        let parent = match &part.parent {
            Some(p) => frames.iter().position(|f| f.0 == *p).ok_or_else(|| Error(format!("{} hangs on {p}, which comes later or does not exist", part.name)))?,
            None => 0,
        };
        frames.push((part.name.clone(), parent as i32, to_game(part.place)));
        if part.pieces.iter().all(|p| p.0.indices.is_empty()) {
            continue;
        }
        atomics.push((frames.len() - 1, geometries.len()));
        geometries.push(geometry(&part.name, &part.pieces, materials)?);
    }
    if geometries.is_empty() {
        return err("There is nothing to build a model from");
    }
    let mut head = (frames.len() as u32).to_le_bytes().to_vec();
    for (_, parent, place) in &frames {
        head.extend(floats(Mat3::IDENTITY.to_cols_array().into_iter().chain(place.to_array())));
        head.extend(parent.to_le_bytes());
        head.extend(3u32.to_le_bytes());
    }
    let names = frames.iter().map(|f| Chunk::list(EXTENSION, vec![Chunk::data(FRAME_NAME, f.0.bytes().take(23).collect())]));
    let count = geometries.len() as u32;
    let mut clump = vec![
        Chunk::data(STRUCT, [count, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect()),
        Chunk::list(FRAME_LIST, std::iter::once(Chunk::data(STRUCT, head)).chain(names).collect()),
        Chunk::list(GEOMETRY_LIST, std::iter::once(Chunk::data(STRUCT, count.to_le_bytes().to_vec())).chain(geometries).collect()),
    ];
    for (frame, geometry) in atomics {
        let head = [frame as u32, geometry as u32, 5, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
        clump.push(Chunk::list(ATOMIC, vec![Chunk::data(STRUCT, head), Chunk::list(EXTENSION, vec![])]));
    }
    clump.push(Chunk::list(EXTENSION, vec![]));
    Ok(super::write(&[Chunk::list(CLUMP, clump)]))
}

fn geometry(name: &str, pieces: &[(Geometry, usize)], materials: &[Material]) -> Result<Chunk> {
    let vertices: usize = pieces.iter().map(|p| p.0.positions.len()).sum();
    if vertices > MOST {
        return err(format!("{name} has {vertices} corners. The game takes at most {MOST} for one part; simplify the model first"));
    }
    let mut used: Vec<usize> = pieces.iter().map(|p| p.1).collect();
    used.sort_unstable();
    used.dedup();
    let of = |m: usize| used.binary_search(&m).expect("listed");
    let (mut uvs, mut points, mut normals, mut triangles) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut groups: Vec<Vec<u32>> = vec![Vec::new(); used.len()];
    let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
    for (g, material) in pieces {
        let start = points.len() as u32;
        for (i, p) in g.positions.iter().enumerate() {
            let p = to_game(*p);
            (low, high) = (low.min(p), high.max(p));
            points.push(p);
            normals.push(to_game(g.normals.get(i).copied().unwrap_or(Vec3::Y)));
            let uv = g.uvs.first().and_then(|u| u.get(i)).copied().unwrap_or(Vec2::ZERO);
            uvs.push([uv.x, 1.0 - uv.y]);
        }
        for t in g.indices.as_chunks::<3>().0 {
            if t.iter().any(|v| *v as usize >= g.positions.len()) {
                return err(format!("{name} is damaged"));
            }
            let t = t.map(|v| v + start);
            let m = of(*material);
            for v in [t[1] as u16, t[0] as u16, m as u16, t[2] as u16] {
                triangles.extend(v.to_le_bytes());
            }
            groups[m].extend(t);
        }
    }
    let count = triangles.len() / 8;
    // Triangle list with positions, normals, one texture layout, light and material color
    let format: u32 = 0x0001_0000 | 0x02 | 0x04 | 0x10 | 0x20 | 0x40;
    let mut head: Vec<u8> = [format, count as u32, vertices as u32, 1].iter().flat_map(|v| v.to_le_bytes()).collect();
    head.extend(floats(uvs.into_iter().flatten()));
    head.extend(triangles);
    let middle = (low + high) / 2.0;
    let radius = points.iter().map(|p| p.distance(middle)).fold(0.0, f32::max);
    head.extend(floats(middle.to_array().into_iter().chain([radius])));
    head.extend([1u32, 1].iter().flat_map(|v| v.to_le_bytes()));
    head.extend(floats(points.iter().chain(&normals).flat_map(|p| p.to_array())));
    let mut list: Vec<u8> = (used.len() as u32).to_le_bytes().to_vec();
    used.iter().for_each(|_| list.extend((-1i32).to_le_bytes()));
    let mut all = vec![Chunk::data(STRUCT, list)];
    for m in &used {
        all.push(material_chunk(materials.get(*m).ok_or_else(|| Error("A part has no material".into()))?));
    }
    let mut bin: Vec<u8> = [0u32, used.len() as u32, count as u32 * 3].iter().flat_map(|v| v.to_le_bytes()).collect();
    for (i, group) in groups.iter().enumerate() {
        bin.extend([group.len() as u32, i as u32].iter().chain(group).flat_map(|v| v.to_le_bytes()));
    }
    Ok(Chunk::list(GEOMETRY, vec![Chunk::data(STRUCT, head), Chunk::list(MATERIAL_LIST, all), Chunk::list(EXTENSION, vec![Chunk::data(BIN_MESH, bin)])]))
}

fn material_chunk(m: &Material) -> Chunk {
    let mut head = 0u32.to_le_bytes().to_vec();
    head.extend(m.color);
    head.extend([0u32, u32::from(m.texture.is_some())].iter().flat_map(|v| v.to_le_bytes()));
    head.extend(floats(m.light));
    let mut all = vec![Chunk::data(STRUCT, head)];
    all.extend(m.texture.as_ref().map(|t| texture(t, m.mask.as_deref().unwrap_or(""))));
    let mut plugins = Vec::new();
    if m.reflection > 0.0 {
        plugins.extend([effects(), Chunk::data(0x0253_F2FC, reflection(m.reflection))]);
    }
    if m.specular > 0.0 {
        plugins.push(Chunk::data(0x0253_F2F6, specular(m.specular)));
    }
    all.push(Chunk::list(EXTENSION, plugins));
    Chunk::list(MATERIAL, all)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn plain(color: [u8; 4], texture: Option<&str>) -> Material {
        Material { color, texture: texture.map(str::to_owned), mask: None, light: [1.0; 3], reflection: 0.0, specular: 0.0 }
    }

    pub fn triangle() -> Geometry {
        Geometry { positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y], normals: vec![Vec3::Z; 3], uvs: vec![vec![Vec2::ZERO, Vec2::X, Vec2::Y]], indices: vec![0, 1, 2], ..Geometry::default() }
    }

    pub fn car() -> Vec<u8> {
        let part = |name: &str, parent: Option<&str>, place, pieces| NewPart { name: name.into(), parent: parent.map(str::to_owned), place, pieces };
        let wheel = |name: &str, x: f32, z: f32| part(name, None, Vec3::new(x, 0.3, z), vec![]);
        let mut parts = vec![part("chassis", None, Vec3::ZERO, vec![(triangle(), 0), (triangle(), 1)]), part("door_lf_dam", Some("chassis"), Vec3::X, vec![(triangle(), 1)])];
        // The right side of the car is at -x in this app.
        parts.extend([wheel("wheel_rf_dummy", -0.8, 1.2), wheel("wheel_lf_dummy", 0.8, 1.2), wheel("wheel_rb_dummy", -0.8, -1.2), wheel("wheel_lb_dummy", 0.8, -1.2)]);
        parts.push(part("wheel", Some("wheel_rf_dummy"), Vec3::ZERO, vec![(triangle(), 1)]));
        build("mycar", &parts, &[plain([60, 255, 0, 255], None), plain([255; 4], Some("tire"))]).unwrap()
    }

    #[test]
    fn a_built_car_can_be_read_and_painted() {
        let data = car();
        let mut dff = Dff::read(&data).unwrap();
        assert_eq!(dff.write(), data);
        assert!(dff.is_vehicle());
        assert_eq!((dff.frames[0].name.as_str(), dff.frames.len(), dff.atomics.len()), ("mycar", 8, 3));
        let placed = dff.placed();
        assert_eq!(placed.iter().filter(|p| p.name == "wheel").count(), 4);
        assert!(placed.iter().any(|p| p.name == "door_lf_dam" && p.hidden));
        let body = placed.iter().find(|p| p.name == "chassis" && p.material == 0).unwrap();
        let g = &body.geometry;
        let near = |a: Vec3, b: Vec3| a.distance(b) < 1e-5;
        assert!(near(g.positions[1], Vec3::X) && near(g.positions[2], Vec3::Y) && near(g.normals[0], Vec3::Z) && g.uvs[0][2] == Vec2::Y);
        // All four wheels stand at their places, and those of one side are turned around.
        let wheels: Vec<_> = placed.iter().filter(|p| p.name == "wheel").collect();
        assert!(near(wheels[0].geometry.positions[0], Vec3::new(-0.8, 0.3, 1.2)) && near(wheels[1].geometry.positions[1], Vec3::new(-0.2, 0.3, 1.2)), "{:?}", wheels[1].geometry.positions);

        assert_eq!(role(dff.meshes[0].materials[0].color), Some("Color 1"));
        let new = Material { color: [1, 2, 3, 255], texture: Some("paint".into()), mask: None, light: [0.5, 0.2, 1.0], reflection: 0.4, specular: 0.3 };
        dff.set_material(0, 0, &new).unwrap();
        let again = Dff::read(&dff.write()).unwrap();
        assert_eq!(again.meshes[0].materials[0], new);
        assert_eq!(again.meshes[0].materials[1].texture.as_deref(), Some("tire"));
        let pieces = dff.pieces(0);
        assert_eq!(pieces.len(), 2);
        let bigger: Vec<_> = pieces.into_iter().map(|(mut g, m)| { g.positions.iter_mut().for_each(|p| *p *= 2.0); (g, m) }).collect();
        let materials = dff.meshes[0].materials.clone();
        dff.replace(0, &bigger, &materials).unwrap();
        let again = Dff::read(&dff.write()).unwrap();
        assert_eq!((again.meshes[0].materials[0].clone(), again.placed()[0].geometry.positions[1]), (new, Vec3::X * 2.0));
        assert!(dff.world_view(2).w_axis.truncate().distance(Vec3::X) < 1e-5);
        dff.set_material(0, 0, &plain([9, 9, 9, 255], None)).unwrap();
        assert_eq!(Dff::read(&dff.write()).unwrap().meshes[0].materials[0].texture, None);
    }

    #[test]
    fn damaged_models_are_refused() {
        let data = car();
        for i in (0..data.len()).step_by(7) {
            let _ = Dff::read(&data[..i]);
            let mut bent = data.clone();
            bent[i] ^= 0xFF;
            if let Ok(dff) = Dff::read(&bent) {
                dff.placed();
            }
        }
        let much = Geometry { positions: vec![Vec3::ZERO; 70000], indices: vec![0, 1, 2], ..Geometry::default() };
        let part = NewPart { name: "a".into(), parent: None, place: Vec3::ZERO, pieces: vec![(much, 0)] };
        assert!(build("a", &[part], &[plain([0; 4], None)]).unwrap_err().0.contains("at most"));
    }
}
