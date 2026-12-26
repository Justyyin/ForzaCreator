//! modelbin: meshes, vertex data and skeleton.

use crate::{
    Error, Result,
    bundle::{Blob, Bundle, tag},
    err,
    material::Material,
    reader::Reader,
};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3, Vec4};

// DXGI_FORMAT values used in vertex layouts
const R32G32B32A32_FLOAT: i32 = 2;
const R32G32B32_FLOAT: i32 = 6;
const R16G16B16A16_FLOAT: i32 = 10;
const R16G16B16A16_SNORM: i32 = 13;
const R32G32_FLOAT: i32 = 16;
const R10G10B10A2_UNORM: i32 = 24;
const R16G16_UNORM: i32 = 35;
const R16G16_SNORM: i32 = 37;

#[derive(Debug, Clone)]
pub struct Bone {
    pub name: String,
    pub parent: i16,
    /// Placement in model space.
    pub world: Mat4,
}

#[derive(Debug, Clone)]
pub struct Mesh {
    /// Position among the meshes of the file
    pub number: usize,
    pub name: String,
    pub material_name: String,
    /// Index into [`Model::materials`].
    pub material: Option<usize>,
    pub lod_flags: u16,
    pub transparent: bool,
    pub shadow: bool,
    pub bone_name: String,
    /// Positions in model space, bone applied.
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    /// Positions and normals of the fully damaged part, if the file has them
    pub damaged: Option<(Vec<Vec3>, Vec<Vec3>)>,
    /// UV channels with (0,0) at the top left, mesh transform applied.
    pub uvs: Vec<Vec<Vec2>>,
    pub colors: Option<Vec<Vec4>>,
    pub indices: Vec<u32>,
    pub min: Vec3,
    pub max: Vec3,
}

impl Mesh {
    /// LOD filter as in the original viewer: LOD0 uses bits 0-1, LOD1..5 use bits 2..6.
    pub fn in_lod(&self, lod: u8) -> bool {
        let mask = if lod == 0 { 0b11 } else { 0b10 << lod };
        if self.lod_flags & 0x7F != 0 {
            return self.lod_flags & mask != 0;
        }
        let name = self.name.to_ascii_uppercase();
        name.contains(&format!("LOD{lod}")) || (lod == 0 && !name.contains("LOD"))
    }
    /// A disc with the blurred spokes, which the game shows only while the wheel turns
    pub fn is_blur(&self) -> bool {
        [&self.name, &self.material_name].iter().any(|n| n.to_ascii_lowercase().starts_with("blur"))
    }
    pub fn is_proxy(&self) -> bool {
        self.name.to_ascii_lowercase().contains("proxy")
    }
}

#[derive(Debug, Clone, Default)]
pub struct Model {
    pub meshes: Vec<Mesh>,
    pub materials: Vec<Material>,
    pub bones: Vec<Bone>,
    pub warnings: Vec<String>,
}

struct MeshInfo {
    material: i16,
    bone: i16,
    lod_flags: u16,
    transparent: bool,
    wide_indices: bool,
    topology: u16,
    index_buffer_offset: i64,
    first_index: i64,
    base_vertex: i64,
    index_count: usize,
    layout: i32,
    buffers: Vec<BufferUse>,
    uv_transforms: Vec<Vec4>,
    scale: Vec3,
    translate: Vec3,
    /// Buffer with the damage and the number of its targets
    damage: Option<(i32, usize)>,
}

struct BufferUse {
    id: i32,
    slot: u32,
    stride: u32,
    offset: u32,
}

struct Element {
    semantic: String,
    index: i16,
    slot: u32,
    format: i32,
    offset: usize,
}

struct Buffer<'a> {
    stride: usize,
    /// Values for each vertex, and how they are stored
    elements: usize,
    format: i32,
    data: &'a [u8],
}

pub fn parse(file: &[u8]) -> Result<Model> {
    let bundle = Bundle::parse(file)?;
    let mut model = Model { warnings: bundle.warnings.clone(), ..Default::default() };

    if let Some(blob) = bundle.all(tag::SKELETON).next() {
        match read_skeleton(blob.data) {
            Ok(bones) => model.bones = bones,
            Err(e) => model.warnings.push(format!("Skeleton skipped: {e}")),
        }
    }

    let materials: Vec<&Blob> = bundle.all(tag::MATERIAL_INSTANCE).collect();
    model.materials = materials.iter().map(|b| Material::from_instance(b)).collect();

    // Like the game, only the first index buffer is used.
    let Some(index_blob) = bundle.all(tag::INDEX_BUFFER).next() else {
        return Ok(model);
    };
    let index_buffer = read_buffer(index_blob)?;

    for (number, blob) in bundle.all(tag::MESH).enumerate() {
        let name = blob.name().unwrap_or_else(|| format!("Mesh {number}"));
        let mesh = read_mesh_info(blob)
            .and_then(|info| build_mesh(&bundle, &materials, &model.bones, &index_buffer, name.clone(), &info));
        match mesh {
            Ok(mesh) => model.meshes.push(Mesh { number, ..mesh }),
            Err(e) => model.warnings.push(format!("Mesh \"{name}\" skipped: {e}")),
        }
    }
    Ok(model)
}

fn read_skeleton(data: &[u8]) -> Result<Vec<Bone>> {
    let mut r = Reader::new(data);
    let count = r.u16()? as usize;
    let mut bones: Vec<Bone> = Vec::with_capacity(count);
    for i in 0..count {
        let name = r.string32()?;
        let parent = r.i16()?;
        r.skip(4)?; // first child, next sibling
        let local = r.matrix()?;
        let world = match usize::try_from(parent) {
            Ok(p) if p < i => bones[p].world * local,
            _ => local,
        };
        bones.push(Bone { name, parent, world });
    }
    Ok(bones)
}

fn read_buffer<'a>(blob: &Blob<'a>) -> Result<Buffer<'a>> {
    let mut r = Reader::new(blob.data);
    let length = r.u32()? as usize;
    let size = r.u32()? as usize;
    let stride = r.u16()? as usize;
    let (elements, format) = if blob.version.0 >= 1 {
        let elements = r.u8()? as usize;
        r.skip(1)?;
        (elements.max(1), r.i32()?)
    } else {
        r.skip(2)?;
        (1, 0)
    };
    let size = if size > 0 { size } else { length.saturating_mul(stride) };
    Ok(Buffer { stride, elements, format, data: r.bytes(size)? })
}

fn read_mesh_info(blob: &Blob) -> Result<MeshInfo> {
    let v = |minor| blob.at_least(1, minor);
    let mut r = Reader::new(blob.data);

    let groups = if v(13) { r.count(8)? } else { 1 };
    let mut material = 0;
    for i in 0..groups {
        let id = if v(9) {
            let ids = [r.i16()?, r.i16()?, r.i16()?, r.i16()?];
            ids[1]
        } else {
            r.i16()?
        };
        if i == 0 {
            material = id;
        }
    }
    let bone = r.i16()?;
    let lod_flags = r.u16()?;
    r.skip(2)?; // min and max LOD
    let bucket = r.u16()?;
    r.skip(1)?; // bucket order
    let mut targets = 1;
    if v(2) {
        r.skip(1)?; // skinning elements
        targets = if v(10) { r.u32()? as usize } else { r.u8()? as usize };
    }
    let damage_morph = v(3) && r.bool()?;
    let wide_indices = r.bool()?;
    let topology = r.u16()?;
    r.skip(4)?; // index buffer id
    let index_buffer_offset = r.i32()? as i64;
    let first_index = r.i32()? as i64;
    let base_vertex = r.i32()? as i64;
    let index_count = r.i32()?;
    let index_count = usize::try_from(index_count).map_err(|_| Error("Negative index count".into()))?;
    r.skip(4)?; // primitive count
    if v(6) {
        r.skip(8)?; // ACMR, referenced vertices
    }
    if v(11) {
        let n = r.count(4)?;
        r.skip(n * 4)?;
    }
    let layout = r.i32()?;
    let mut buffers = Vec::new();
    for _ in 0..r.count(16)? {
        buffers.push(BufferUse { id: r.i32()?, slot: r.u32()?, stride: r.u32()?, offset: r.u32()? });
        if v(12) {
            r.skip(4)?;
        }
    }
    let mut damage = None;
    if v(4) {
        let id = r.i32()?;
        damage = (damage_morph && id >= 0).then_some((id, targets.max(1)));
        r.skip(4)?; // skinning buffer
    }
    let constants = r.i32()?;
    if constants > 0 {
        r.skip((constants as usize).saturating_mul(4))?;
    }
    if v(1) {
        r.skip(4)?; // source mesh
    }
    let mut uv_transforms = Vec::new();
    if v(5) {
        for _ in 0..5 {
            uv_transforms.push(r.vec4()?);
        }
    }
    let (mut scale, mut translate) = (Vec3::ONE, Vec3::ZERO);
    if v(8) {
        scale = r.vec4()?.truncate();
        translate = r.vec4()?.truncate();
        if scale == Vec3::ZERO {
            (scale, translate) = (Vec3::ONE, Vec3::ZERO);
        }
    }
    Ok(MeshInfo {
        material,
        bone,
        lod_flags,
        transparent: bucket & 0x04 != 0,
        wide_indices,
        topology,
        index_buffer_offset,
        first_index,
        base_vertex,
        index_count,
        layout,
        buffers,
        uv_transforms,
        scale,
        translate,
        damage,
    })
}

fn read_layout(blob: &Blob) -> Result<Vec<Element>> {
    let mut r = Reader::new(blob.data);
    let mut names = Vec::new();
    for _ in 0..r.u16()? {
        names.push(r.string32()?);
    }
    let mut next_offset: Vec<(u32, usize)> = Vec::new();
    let mut elements = Vec::new();
    for _ in 0..r.u16()? {
        let name = r.i16()?;
        let index = r.i16()?;
        let slot = r.u16()? as u32;
        r.skip(2)?; // slot class
        let format = r.i32()?;
        r.skip(8)?; // byte offset, step rate
        // The elements of a slot follow each other without gaps.
        let entry = match next_offset.iter().position(|e| e.0 == slot) {
            Some(i) => &mut next_offset[i],
            None => {
                next_offset.push((slot, 0));
                next_offset.last_mut().expect("just pushed")
            }
        };
        let offset = entry.1;
        entry.1 += format_size(format);
        let semantic = usize::try_from(name).ok().and_then(|i| names.get(i)).cloned().unwrap_or_default();
        elements.push(Element { semantic, index, slot, format, offset });
    }
    Ok(elements)
}

fn format_size(format: i32) -> usize {
    match format {
        R32G32B32A32_FLOAT => 16,
        R32G32B32_FLOAT => 12,
        R16G16B16A16_FLOAT..=14 | R32G32_FLOAT => 8,
        _ => 4,
    }
}

fn build_mesh(
    bundle: &Bundle,
    materials: &[&Blob],
    bones: &[Bone],
    index_buffer: &Buffer,
    name: String,
    info: &MeshInfo,
) -> Result<Mesh> {
    if !matches!(info.topology, 0 | 4) {
        return err(format!("Primitive type {} is not supported", info.topology));
    }

    // Indices
    let width = if info.wide_indices { 4 } else { 2 };
    let start = info.index_buffer_offset + info.first_index * width as i64;
    let start = usize::try_from(start).map_err(|_| Error("Negative index offset".into()))?;
    let raw = Reader::at(index_buffer.data, start).bytes(info.index_count.saturating_mul(width))?;
    let mut indices: Vec<u32> = if info.wide_indices {
        raw.as_chunks().0.iter().map(|b| u32::from_le_bytes(*b)).collect()
    } else {
        raw.as_chunks().0.iter().map(|b| u16::from_le_bytes(*b) as u32).collect()
    };
    let (Some(&first), Some(&last)) = (indices.iter().min(), indices.iter().max()) else {
        return err("No indices");
    };
    indices.iter_mut().for_each(|i| *i -= first);
    let count = (last - first) as usize + 1;

    // Vertex layout: by id, else by position in the file
    let layouts = || {
        bundle.blobs.iter().filter(|b| matches!(b.tag, tag::VERTEX_LAYOUT | tag::INSTANCED_VERTEX_LAYOUT))
    };
    let layout = layouts()
        .find(|b| b.id() == Some(info.layout as u32))
        .or_else(|| usize::try_from(info.layout).ok().and_then(|i| layouts().nth(i)))
        .or_else(|| layouts().next());
    let Some(layout) = layout else {
        return err("Vertex layout not found");
    };
    let elements = read_layout(layout)?;

    // Positions first: their W component holds the X of the packed normal.
    let source = |element: &Element| VertexSource::new(bundle, info, element, first);
    let Some(position) = elements.iter().find(|e| e.semantic == "POSITION") else {
        return err("Vertex layout has no positions");
    };
    let Some(src) = source(position)? else {
        return err("Vertex buffer with the positions not found");
    };
    if src.available() < count {
        return err(format!("{count} vertices needed, but only {} in the buffer", src.available()));
    }
    let raw: Vec<Vec4> = (0..count).map(|i| read_position(src.at(i), position.format)).collect::<Result<_>>()?;

    let mut normals = Vec::new();
    let mut uvs: Vec<Vec<Vec2>> = Vec::new();
    let mut colors = None;
    for element in &elements {
        let Some(src) = source(element)? else { continue };
        match element.semantic.as_str() {
            "NORMAL" if normals.is_empty() => {
                normals = (0..count).map(|i| read_normal(src.at(i), element.format, raw[i].w)).collect();
            }
            "TEXCOORD" => {
                let channel = element.index.max(0) as usize;
                if channel >= 16 {
                    continue;
                }
                if uvs.len() <= channel {
                    uvs.resize(channel + 1, Vec::new());
                }
                let t = info.uv_transforms.get(channel).copied().filter(usable_transform);
                let t = t.unwrap_or(Vec4::new(0.0, 1.0, 0.0, 1.0));
                uvs[channel] = (0..count)
                    .map(|i| {
                        let uv = read_uv(src.at(i), element.format);
                        Vec2::new(uv.x * t.y + t.x, uv.y * t.w + t.z)
                    })
                    .collect();
            }
            "COLOR" if element.index == 0 => {
                colors = Some((0..count).map(|i| read_color(src.at(i), element.format)).collect());
            }
            _ => {}
        }
    }
    normals.resize(count, Vec3::Y);

    let bone = usize::try_from(info.bone).ok().and_then(|i| bones.get(i));
    let world = bone.map_or(Mat4::IDENTITY, |b| b.world);
    let placed = |p: Vec3| world.transform_point3(p * info.scale + info.translate);
    let positions: Vec<Vec3> = raw.iter().map(|p| placed(p.truncate())).collect();
    let normal_matrix = normal_matrix(world);
    normals.iter_mut().for_each(|n| *n = (normal_matrix * *n).try_normalize().unwrap_or(Vec3::Y));

    let damaged = info.damage.and_then(|(id, targets)| damage(bundle, id, targets, first as i64 + info.base_vertex, count));
    let damaged = damaged.map(|moves| {
        let positions: Vec<Vec3> = raw.iter().zip(&moves).map(|(p, m)| placed(p.truncate() + *m)).collect();
        positions
    });
    let damaged = damaged.filter(|d| d.iter().all(|p| p.is_finite())).map(|d| {
        let normals = turned_normals(&positions, &d, &normals, &indices);
        (d, normals)
    });
    let (min, max) = bounds(&positions);
    if !min.is_finite() || !max.is_finite() {
        return err("Invalid vertex positions");
    }
    let material = materials.iter().position(|b| b.id().unwrap_or(1) as i16 == info.material);
    let material_name = bundle
        .blobs
        .iter()
        .find(|b| b.id().is_some_and(|id| id as i16 == info.material) && b.name().is_some())
        .and_then(|b| b.name())
        .unwrap_or_else(|| "Unknown".into());
    Ok(Mesh {
        number: 0,
        shadow: name.to_ascii_lowercase().contains("shadow"),
        name,
        material_name,
        material,
        lod_flags: info.lod_flags,
        transparent: info.transparent,
        bone_name: bone.map(|b| b.name.clone()).unwrap_or_default(),
        positions,
        normals,
        damaged,
        uvs,
        colors,
        indices,
        min,
        max,
    })
}

/// How far each vertex moves when the part is fully damaged
fn damage(bundle: &Bundle, id: i32, targets: usize, first: i64, count: usize) -> Option<Vec<Vec3>> {
    let by_id = bundle.all(tag::MORPH_BUFFER).find(|b| b.id() == Some(id as u32));
    let blob = by_id.or_else(|| bundle.all(tag::MORPH_BUFFER).nth(id as usize))?;
    let buffer = read_buffer(blob).ok()?;
    let stride = if buffer.stride > 0 { buffer.stride } else { 8 };
    let read = |b: &[u8], i: usize| match buffer.format {
        R16G16B16A16_FLOAT => half(u16_at(b, i)),
        _ => snorm_at(b, i),
    };
    let moves: Vec<Vec3> = (0..count as i64)
        .map(|i| {
            let start = usize::try_from((first + i) * stride as i64).ok();
            // Vertices outside of the buffer stay where they are.
            let Some(row) = start.and_then(|s| buffer.data.get(s..s + stride)) else { return Vec3::ZERO };
            let parts = row.chunks(8).take(targets.min(buffer.elements)).filter(|t| t.len() >= 6);
            parts.map(|t| Vec3::new(read(t, 0), read(t, 1), read(t, 2))).sum()
        })
        .collect();
    moves.iter().any(|m| *m != Vec3::ZERO).then_some(moves)
}

/// Turns the normals as much as the triangles around them have turned.
fn turned_normals(before: &[Vec3], after: &[Vec3], normals: &[Vec3], indices: &[u32]) -> Vec<Vec3> {
    let mut faces = vec![[Vec3::ZERO; 2]; normals.len()];
    for t in indices.as_chunks::<3>().0 {
        let t = t.map(|i| i as usize);
        let area = |p: &[Vec3]| (p[t[1]] - p[t[0]]).cross(p[t[2]] - p[t[0]]);
        let add = [area(before), area(after)];
        for i in t {
            faces[i][0] += add[0];
            faces[i][1] += add[1];
        }
    }
    let turn = |(n, [a, b]): (&Vec3, &[Vec3; 2])| match (a.try_normalize(), b.try_normalize()) {
        (Some(a), Some(b)) => (Quat::from_rotation_arc(a, b) * *n).normalize_or(*n),
        _ => *n,
    };
    normals.iter().zip(&faces).map(turn).collect()
}

pub fn bounds(points: &[Vec3]) -> (Vec3, Vec3) {
    points.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
}

/// Inverse transpose, so normals stay right under uneven scaling.
pub fn normal_matrix(m: Mat4) -> Mat3 {
    let m = Mat3::from_mat4(m);
    if m.determinant().abs() > 1e-12 { m.inverse().transpose() } else { m }
}

/// The bytes of one vertex element, starting at the first vertex of the mesh.
struct VertexSource<'a> {
    data: &'a [u8],
    stride: usize,
    size: usize,
}

impl<'a> VertexSource<'a> {
    fn new(bundle: &Bundle<'a>, info: &MeshInfo, element: &Element, first: u32) -> Result<Option<Self>> {
        let Some(usage) = info.buffers.iter().find(|b| b.slot == element.slot) else {
            return Ok(None);
        };
        let blob = bundle.all(tag::VERTEX_BUFFER).find(|b| b.id() == Some(usage.id as u32)).or_else(|| {
            let blob = bundle.blobs.get(usize::try_from(usage.id).ok()?)?;
            (blob.tag == tag::VERTEX_BUFFER).then_some(blob)
        });
        let Some(blob) = blob else { return Ok(None) };
        let buffer = read_buffer(blob)?;
        let stride = match (buffer.stride, usage.stride as usize) {
            (0, 0) => 28,
            (0, s) | (s, _) => s,
        };
        let start = usage.offset as i64 + (first as i64 + info.base_vertex) * stride as i64 + element.offset as i64;
        let start = usize::try_from(start).map_err(|_| Error("Negative vertex offset".into()))?;
        let data = buffer.data.get(start..).unwrap_or(&[]);
        Ok(Some(Self { data, stride, size: format_size(element.format) }))
    }
    fn available(&self) -> usize {
        if self.data.len() < self.size { 0 } else { (self.data.len() - self.size) / self.stride + 1 }
    }
    /// Empty when the buffer is too short; the element then gets its default value.
    fn at(&self, i: usize) -> &'a [u8] {
        self.data.get(i * self.stride..).and_then(|d| d.get(..self.size)).unwrap_or(&[])
    }
}

fn usable_transform(t: &Vec4) -> bool {
    *t != Vec4::ZERO && t.is_finite() && t.abs().max_element() < 1e6
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    b.get(i * 2..i * 2 + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}
fn snorm_at(b: &[u8], i: usize) -> f32 {
    (u16_at(b, i) as i16 as f32 / 32767.0).max(-1.0)
}
fn f32_at(b: &[u8], i: usize) -> f32 {
    b.get(i * 4..i * 4 + 4).map_or(0.0, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

pub(crate) fn half(h: u16) -> f32 {
    let sign = if h >> 15 == 1 { -1.0 } else { 1.0 };
    let mantissa = (h & 0x3FF) as f32;
    match (h >> 10) & 0x1F {
        0 => sign * mantissa * 2f32.powi(-24),
        31 if mantissa == 0.0 => sign * f32::INFINITY,
        31 => f32::NAN,
        e => sign * (mantissa + 1024.0) * 2f32.powi(e as i32 - 25),
    }
}

fn read_position(b: &[u8], format: i32) -> Result<Vec4> {
    Ok(match format {
        R16G16B16A16_SNORM => Vec4::new(snorm_at(b, 0), snorm_at(b, 1), snorm_at(b, 2), snorm_at(b, 3)),
        R32G32B32_FLOAT | R32G32B32A32_FLOAT => Vec4::new(f32_at(b, 0), f32_at(b, 1), f32_at(b, 2), 1.0),
        _ => return err(format!("Unknown position format {format}")),
    })
}

fn read_normal(b: &[u8], format: i32, x: f32) -> Vec3 {
    let n = match format {
        R16G16_SNORM => Vec3::new(x, snorm_at(b, 0), snorm_at(b, 1)),
        R32G32B32_FLOAT => Vec3::new(f32_at(b, 0), f32_at(b, 1), f32_at(b, 2)),
        R16G16B16A16_FLOAT => Vec3::new(half(u16_at(b, 0)), half(u16_at(b, 1)), half(u16_at(b, 2))),
        R10G10B10A2_UNORM => {
            let v = u16_at(b, 0) as u32 | (u16_at(b, 1) as u32) << 16;
            let part = |shift: u32| ((v >> shift) & 0x3FF) as f32 / 1023.0 * 2.0 - 1.0;
            Vec3::new(part(0), part(10), part(20))
        }
        _ => Vec3::Y,
    };
    n.try_normalize().unwrap_or(Vec3::Y)
}

fn read_uv(b: &[u8], format: i32) -> Vec2 {
    match format {
        R16G16_UNORM => Vec2::new(u16_at(b, 0) as f32 / 65535.0, u16_at(b, 1) as f32 / 65535.0),
        R32G32_FLOAT => Vec2::new(f32_at(b, 0), f32_at(b, 1)),
        _ => Vec2::ZERO,
    }
}

fn read_color(b: &[u8], format: i32) -> Vec4 {
    if format == R32G32B32A32_FLOAT {
        Vec4::new(f32_at(b, 0), f32_at(b, 1), f32_at(b, 2), f32_at(b, 3))
    } else if let [r, g, b, a, ..] = *b {
        Vec4::new(r as f32, g as f32, b as f32, a as f32) / 255.0
    } else {
        Vec4::ONE
    }
}
