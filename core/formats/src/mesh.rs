//! The parts of a modelbin in full, for reading and writing.

use crate::{
    Result,
    bundle::OwnedBlob,
    codec::{self, Codec},
};
use glam::{Mat4, Vec4};

pub mod dxgi {
    pub const RGBA16_FLOAT: i32 = 10;
    pub const RGBA16_SNORM: i32 = 13;
    pub const RGB10A2_UNORM: i32 = 24;
    pub const RGBA8_UNORM: i32 = 28;
    pub const RG16_UNORM: i32 = 35;
    pub const RG16_SNORM: i32 = 37;
    pub const R32_UINT: i32 = 42;
}

/// Bits of `Mesh::bucket`.
pub mod bucket {
    pub const OPAQUE: u16 = 1;
    pub const DECAL: u16 = 2;
    pub const TRANSPARENT: u16 = 4;
    pub const SHADOW: u16 = 8;
    pub const NOT_SHADOW: u16 = 16;
    pub const ALPHA_TO_COVERAGE: u16 = 32;
}

/// `(offset u, scale u, offset v, scale v)` for coordinates that are not changed.
pub const PLAIN_UV: Vec4 = Vec4::new(0.0, 1.0, 0.0, 1.0);

fn read<T: Default>(blob: &OwnedBlob, format: impl Fn(&mut Codec, &mut T, (u8, u8)) -> Result<()>) -> Result<T> {
    Ok(codec::read(&blob.data, |c, t| format(c, t, blob.version))?.0)
}
fn write<T: Clone>(blob: &mut OwnedBlob, value: &T, format: impl Fn(&mut Codec, &mut T, (u8, u8)) -> Result<()>) -> Result<()> {
    let version = blob.version;
    blob.data = codec::write(&mut value.clone(), |c, t| format(c, t, version))?;
    Ok(())
}

// ---------------------------------------------------------------- mesh

#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    /// Four ids each from version 1.9, the second one is the material that is drawn
    pub materials: Vec<Vec<i16>>,
    pub bone: i16,
    pub lods: u16,
    pub min_lod: u8,
    pub max_lod: u8,
    pub bucket: u16,
    pub bucket_order: u8,
    pub skinning_elements: u8,
    pub morph_targets: u32,
    pub morph_damage: bool,
    pub wide_indices: bool,
    pub topology: u16,
    pub index_buffer: i32,
    pub index_buffer_offset: i32,
    pub first_index: i32,
    pub base_vertex: i32,
    pub index_count: i32,
    pub triangle_count: i32,
    pub acmr: f32,
    pub vertex_count: u32,
    pub referenced_vertices: Vec<u32>,
    pub layout: i32,
    pub streams: Vec<Stream>,
    pub morph_buffer: i32,
    pub skin_buffer: i32,
    pub constant_buffers: Vec<i32>,
    pub source_mesh: u32,
    pub uv_transforms: [Vec4; 5],
    pub scale: Vec4,
    pub translate: Vec4,
    pub trailing: Vec<u8>,
}

/// Use of a vertex buffer.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stream {
    pub buffer: i32,
    pub slot: u32,
    pub stride: u32,
    pub offset: u32,
    pub reserved: u32,
}

impl Default for Mesh {
    fn default() -> Self {
        Self {
            materials: vec![vec![-1, 0, -1, -1]],
            bone: 1,
            lods: 0,
            min_lod: 0,
            max_lod: 255,
            bucket: bucket::OPAQUE | bucket::NOT_SHADOW,
            bucket_order: 0,
            skinning_elements: 0,
            morph_targets: 1,
            morph_damage: true,
            wide_indices: true,
            topology: 4,
            index_buffer: 0,
            index_buffer_offset: 0,
            first_index: 0,
            base_vertex: 0,
            index_count: 0,
            triangle_count: 0,
            acmr: 0.65,
            vertex_count: 0,
            referenced_vertices: Vec::new(),
            layout: 0,
            streams: Vec::new(),
            morph_buffer: -1,
            skin_buffer: -1,
            constant_buffers: Vec::new(),
            source_mesh: 0,
            uv_transforms: [PLAIN_UV; 5],
            scale: Vec4::ONE,
            translate: Vec4::ZERO,
            trailing: Vec::new(),
        }
    }
}

impl Mesh {
    pub fn read(blob: &OwnedBlob) -> Result<Self> {
        read(blob, mesh)
    }
    pub fn write(&self, blob: &mut OwnedBlob) -> Result<()> {
        write(blob, self, mesh)
    }
    /// Id of the material that is drawn.
    pub fn material(&self) -> i16 {
        let first = self.materials.first();
        first.and_then(|m| m.get(1).or(m.first())).copied().unwrap_or(-1)
    }
    pub fn set_material(&mut self, id: i16) {
        for group in self.materials.iter_mut().take(1) {
            let slot = if group.len() > 1 { 1 } else { 0 };
            group[slot] = id;
        }
    }
    pub fn is(&self, bit: u16) -> bool {
        self.bucket & bit != 0
    }
}

fn mesh(c: &mut Codec, m: &mut Mesh, v: (u8, u8)) -> Result<()> {
    let groups = if v >= (1, 13) { c.count(m.materials.len(), 8)? } else { 1 };
    if !c.reading() && v < (1, 13) {
        m.materials.truncate(1);
    }
    let ids = if v >= (1, 9) { 4 } else { 1 };
    if !c.reading() {
        // Between versions the number of ids differs; the drawn one is kept.
        for group in &mut m.materials {
            if group.len() != ids {
                let id = group.get(1).or(group.first()).copied().unwrap_or(-1);
                *group = if ids == 4 { vec![-1, id, -1, -1] } else { vec![id] };
            }
        }
    }
    c.entries(&mut m.materials, groups, |c, group| c.entries(group, ids, |c, id| c.i16(id)))?;
    c.i16(&mut m.bone)?;
    c.u16(&mut m.lods)?;
    c.u8(&mut m.min_lod)?;
    c.u8(&mut m.max_lod)?;
    c.u16(&mut m.bucket)?;
    c.u8(&mut m.bucket_order)?;
    if v >= (1, 2) {
        c.u8(&mut m.skinning_elements)?;
    }
    if v >= (1, 10) {
        c.u32(&mut m.morph_targets)?;
    } else {
        let mut short = m.morph_targets as u8;
        c.u8(&mut short)?;
        m.morph_targets = short.into();
    }
    if v >= (1, 3) {
        c.bool(&mut m.morph_damage)?;
    }
    c.bool(&mut m.wide_indices)?;
    c.u16(&mut m.topology)?;
    for value in [
        &mut m.index_buffer,
        &mut m.index_buffer_offset,
        &mut m.first_index,
        &mut m.base_vertex,
        &mut m.index_count,
        &mut m.triangle_count,
    ] {
        c.i32(value)?;
    }
    if v >= (1, 6) {
        c.f32(&mut m.acmr)?;
        c.u32(&mut m.vertex_count)?;
    }
    if v >= (1, 11) {
        c.list(&mut m.referenced_vertices, 4, |c, i| c.u32(i))?;
    }
    c.i32(&mut m.layout)?;
    c.list(&mut m.streams, 16, |c, s| {
        c.i32(&mut s.buffer)?;
        c.u32(&mut s.slot)?;
        c.u32(&mut s.stride)?;
        c.u32(&mut s.offset)?;
        if v >= (1, 12) { c.u32(&mut s.reserved) } else { Ok(()) }
    })?;
    if v >= (1, 4) {
        c.i32(&mut m.morph_buffer)?;
        c.i32(&mut m.skin_buffer)?;
    }
    c.list(&mut m.constant_buffers, 4, |c, i| c.i32(i))?;
    if v >= (1, 1) {
        c.u32(&mut m.source_mesh)?;
    }
    if v >= (1, 5) {
        m.uv_transforms.iter_mut().try_for_each(|t| c.vec4(t))?;
    }
    if v >= (1, 8) {
        c.vec4(&mut m.scale)?;
        c.vec4(&mut m.translate)?;
    }
    c.rest(&mut m.trailing)
}

// ---------------------------------------------------------------- buffers

/// Vertex, index, morph and skin buffers all look like this.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Buffer {
    pub stride: u16,
    pub elements: u8,
    pub format: i32,
    pub data: Vec<u8>,
}

impl Buffer {
    pub fn read(blob: &OwnedBlob) -> Result<Self> {
        read(blob, buffer)
    }
    pub fn write(&self, blob: &mut OwnedBlob) -> Result<()> {
        write(blob, self, buffer)
    }
    pub fn count(&self) -> usize {
        self.data.len().checked_div(self.stride.into()).unwrap_or(0)
    }
}

fn buffer(c: &mut Codec, b: &mut Buffer, v: (u8, u8)) -> Result<()> {
    let mut count = b.count() as u32;
    c.u32(&mut count)?;
    let mut size = b.data.len() as u32;
    c.u32(&mut size)?;
    c.u16(&mut b.stride)?;
    if v.0 >= 1 {
        c.u8(&mut b.elements)?;
        c.u8(&mut 0)?;
        c.i32(&mut b.format)?;
    } else {
        c.u16(&mut 0)?;
        b.elements = 1;
    }
    let size = if size > 0 { size as usize } else { count as usize * b.stride as usize };
    c.bytes(&mut b.data, size)
}

// ---------------------------------------------------------------- vertex layout

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Layout {
    pub names: Vec<String>,
    pub elements: Vec<Element>,
    /// Second format list of the game, one number per element
    pub packed: Vec<i32>,
    pub flags: u32,
    pub trailing: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Element {
    pub name: i16,
    pub index: i16,
    pub slot: i16,
    pub slot_class: i16,
    pub format: i32,
    pub offset: i32,
    pub step: i32,
}

impl Layout {
    pub fn read(blob: &OwnedBlob) -> Result<Self> {
        read(blob, layout)
    }
    pub fn write(&self, blob: &mut OwnedBlob) -> Result<()> {
        write(blob, self, layout)
    }
    pub fn name_of(&self, element: &Element) -> &str {
        self.names.get(element.name as usize).map_or("", String::as_str)
    }
}

fn layout(c: &mut Codec, l: &mut Layout, v: (u8, u8)) -> Result<()> {
    let mut count = l.names.len() as u16;
    c.u16(&mut count)?;
    c.entries(&mut l.names, count.into(), |c, n| c.string32(n))?;
    let mut count = l.elements.len() as u16;
    c.u16(&mut count)?;
    c.entries(&mut l.elements, count.into(), |c, e| {
        c.i16(&mut e.name)?;
        c.i16(&mut e.index)?;
        c.i16(&mut e.slot)?;
        c.i16(&mut e.slot_class)?;
        c.i32(&mut e.format)?;
        c.i32(&mut e.offset)?;
        c.i32(&mut e.step)
    })?;
    if v.0 >= 1 {
        c.entries(&mut l.packed, count.into(), |c, p| c.i32(p))?;
    }
    if v >= (1, 1) {
        c.u32(&mut l.flags)?;
    }
    c.rest(&mut l.trailing)
}

// ---------------------------------------------------------------- skeleton and model

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Skeleton {
    pub bones: Vec<Bone>,
    pub trailing: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bone {
    pub name: String,
    pub parent: i16,
    pub first_child: i16,
    pub next: i16,
    /// Relative to the parent
    pub matrix: Mat4,
}
impl Default for Bone {
    fn default() -> Self {
        Self { name: String::new(), parent: -1, first_child: -1, next: -1, matrix: Mat4::IDENTITY }
    }
}

impl Skeleton {
    pub fn read(blob: &OwnedBlob) -> Result<Self> {
        read(blob, skeleton)
    }
    pub fn write(&self, blob: &mut OwnedBlob) -> Result<()> {
        write(blob, self, skeleton)
    }
    /// One root bone, for parts that do not move.
    pub fn single() -> Self {
        Self { bones: vec![Bone { name: "root".into(), ..Bone::default() }], trailing: vec![0; 4] }
    }
}

fn skeleton(c: &mut Codec, s: &mut Skeleton, _: (u8, u8)) -> Result<()> {
    let mut count = s.bones.len() as u16;
    c.u16(&mut count)?;
    c.entries(&mut s.bones, count.into(), |c, b| {
        c.string32(&mut b.name)?;
        c.i16(&mut b.parent)?;
        c.i16(&mut b.first_child)?;
        c.i16(&mut b.next)?;
        c.matrix(&mut b.matrix)
    })?;
    c.rest(&mut s.trailing)
}

/// Summary of a modelbin.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModelInfo {
    pub meshes: u16,
    pub buffers: u16,
    pub layouts: u16,
    pub materials: u16,
    pub has_lod: bool,
    pub min_lod: i8,
    pub max_lod: i8,
    pub lods: u16,
    pub decompress: u8,
    pub trailing: Vec<u8>,
}

impl ModelInfo {
    pub fn read(blob: &OwnedBlob) -> Result<Self> {
        read(blob, model)
    }
    pub fn write(&self, blob: &mut OwnedBlob) -> Result<()> {
        write(blob, self, model)
    }
}

fn model(c: &mut Codec, m: &mut ModelInfo, v: (u8, u8)) -> Result<()> {
    c.u16(&mut m.meshes)?;
    c.u16(&mut m.buffers)?;
    c.u16(&mut m.layouts)?;
    c.u16(&mut m.materials)?;
    c.bool(&mut m.has_lod)?;
    c.i8(&mut m.min_lod)?;
    c.i8(&mut m.max_lod)?;
    c.u8(&mut 0)?;
    c.u16(&mut m.lods)?;
    if v >= (1, 2) {
        c.u8(&mut m.decompress)?;
        c.u8(&mut 0)?;
    }
    c.rest(&mut m.trailing)
}
