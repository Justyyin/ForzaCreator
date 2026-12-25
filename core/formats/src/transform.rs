//! Moves, turns and scales meshes inside a modelbin.

use crate::{
    Result,
    bundle::{OwnedBlob, OwnedBundle, tag},
    convert::{decode, encode, offsets},
    err,
    mesh::{Buffer, Layout, Mesh, Skeleton, dxgi},
    model::{bounds, normal_matrix},
};
use glam::{Mat3, Mat4, Vec3, Vec4, Vec4Swizzles};
use std::collections::HashMap;

/// Offset, turn (degrees around X, Y, Z) and size, around a point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edit {
    pub pivot: Vec3,
    pub position: Vec3,
    pub rotation: Vec3,
    pub scale: Vec3,
}

impl Edit {
    pub fn at(pivot: Vec3) -> Self {
        Self { pivot, position: Vec3::ZERO, rotation: Vec3::ZERO, scale: Vec3::ONE }
    }
    pub fn is_empty(&self) -> bool {
        *self == Self::at(self.pivot)
    }
    pub fn matrix(&self) -> Mat4 {
        let [x, y, z] = self.rotation.to_array().map(f32::to_radians);
        Mat4::from_translation(self.pivot + self.position)
            * Mat4::from_euler(glam::EulerRot::ZYX, z, y, x)
            * Mat4::from_scale(self.scale)
            * Mat4::from_translation(-self.pivot)
    }
}

fn find(bundle: &OwnedBundle, kinds: &[u32], id: i32) -> Option<usize> {
    let mut all = bundle.blobs.iter().enumerate().filter(|(_, b)| kinds.contains(&b.tag));
    all.clone().find(|(_, b)| b.id() == Some(id as u32)).or_else(|| all.nth(usize::try_from(id).ok()?)).map(|(i, _)| i)
}

/// Placement of every bone in the model.
fn bone_worlds(bundle: &OwnedBundle) -> Result<Vec<Mat4>> {
    let Some(blob) = bundle.first(tag::SKELETON) else { return Ok(Vec::new()) };
    let mut worlds: Vec<Mat4> = Vec::new();
    for bone in &Skeleton::read(blob)?.bones {
        let parent = usize::try_from(bone.parent).ok().and_then(|p| worlds.get(p)).copied();
        worlds.push(parent.unwrap_or(Mat4::IDENTITY) * bone.matrix);
    }
    Ok(worlds)
}

/// Applies the change to the meshes with these names and positions in the file.
/// The matrices are in the space of the model. Sizes and offsets are lossless; turning rewrites the vertices.
pub fn apply(bundle: &mut OwnedBundle, edits: &HashMap<usize, Mat4>) -> Result<()> {
    let worlds = bone_worlds(bundle)?;
    let blobs: Vec<usize> = (0..bundle.blobs.len()).filter(|i| bundle.blobs[*i].tag == tag::MESH).collect();
    let mut all = Vec::new();
    for &i in &blobs {
        all.push(Mesh::read(&bundle.blobs[i])?);
    }
    let mut done = std::collections::HashSet::new();
    let mut numbers: Vec<usize> = edits.keys().copied().collect();
    numbers.sort_unstable();
    for number in numbers {
        if !done.insert(number) {
            continue;
        }
        let change = &edits[&number];
        let Some(mesh) = all.get(number).cloned() else { return err("The mesh is no longer in the file") };
        let blob = blobs[number];
        let name = bundle.blobs[blob].name().unwrap_or_default();
        let world = usize::try_from(mesh.bone).ok().and_then(|b| worlds.get(b)).copied().unwrap_or(Mat4::IDENTITY);
        let local = world.inverse() * *change * world;
        if !local.is_finite() || local.determinant().abs() < 1e-12 {
            return err(format!("{name} cannot be changed like this: its size would be zero"));
        }
        let size = Vec3::new(local.x_axis.x, local.y_axis.y, local.z_axis.z);
        let straight = Mat3::from_mat4(local).abs_diff_eq(Mat3::from_diagonal(size), 1e-6);
        if !bundle.blobs[blob].at_least(1, 8) {
            return err(format!("{name}: modelbins of this game do not store a position; convert the file first"));
        }
        let mut changed = mesh.clone();
        if mesh.scale.xyz() == Vec3::ZERO {
            (changed.scale, changed.translate) = (Vec4::ONE, Vec4::ZERO);
        }
        if straight && size.min_element() > 0.0 {
            let translate = local.transform_point3(changed.translate.xyz());
            changed.scale = (changed.scale.xyz() * size).extend(changed.scale.w);
            changed.translate = translate.extend(changed.translate.w);
        } else {
            // Levels of detail often use the same vertices. They turn together, or this mesh gets its own copy.
            let shared = sharing(bundle, &all, number)?;
            let together = shared.iter().all(|&(i, _)| {
                let same = all[i].bone == mesh.bone && all[i].scale == mesh.scale && all[i].translate == mesh.translate;
                same && edits.get(&i) == Some(change) && !done.contains(&i)
            });
            let mut range = vertex_range(bundle, &changed)?;
            if together {
                for (_, other) in &shared {
                    range = (range.0.min(other.0), range.1.max(other.1));
                }
            } else {
                own_vertices(bundle, &mut changed, range, &name)?;
                range = vertex_range(bundle, &changed)?;
            }
            let mut users = vec![changed.clone()];
            if together {
                users.extend(shared.iter().map(|(i, _)| all[*i].clone()));
            }
            turn(bundle, &mut changed, &users, range, local, &name)?;
            if together {
                for (i, _) in shared {
                    done.insert(i);
                    (all[i].scale, all[i].translate) = (changed.scale, changed.translate);
                    all[i].write(&mut bundle.blobs[blobs[i]])?;
                    grow_box(&mut bundle.blobs[blobs[i]], *change);
                }
            }
        }
        changed.write(&mut bundle.blobs[blob])?;
        all[number] = changed;
        grow_box(&mut bundle.blobs[blob], *change);
    }
    Ok(())
}

/// Box around the changed mesh, so the game does not hide it too early.
fn grow_box(blob: &mut OwnedBlob, change: Mat4) {
    let Some(meta) = blob.metadata.iter_mut().find(|m| m.tag == tag::META_BOX) else { return };
    let (values, rest) = meta.data.as_chunks::<4>();
    if values.len() < 6 || !rest.is_empty() {
        return;
    }
    let v: Vec<f32> = values.iter().map(|b| f32::from_le_bytes(*b)).collect();
    // Two points with three or four numbers each
    let width = if v.len() >= 8 { 4 } else { 3 };
    let point = |i: usize| Vec3::new(v[i * width], v[i * width + 1], v[i * width + 2]);
    let ends = [point(0), point(1)];
    let corners: Vec<Vec3> = (0..8)
        .map(|c| change.transform_point3(Vec3::new(ends[c & 1].x, ends[c >> 1 & 1].y, ends[c >> 2 & 1].z)))
        .collect();
    let (min, max) = bounds(&corners);
    for (i, value) in [min, max].iter().enumerate() {
        for axis in 0..3 {
            let at = (i * width + axis) * 4;
            meta.data[at..at + 4].copy_from_slice(&value[axis].to_le_bytes());
        }
    }
}

/// Vertices a mesh uses in one of its buffers: buffer, first byte, stride and range of indices.
fn vertex_range(bundle: &OwnedBundle, mesh: &Mesh) -> Result<(i64, i64)> {
    let Some(blob) = bundle.first(tag::INDEX_BUFFER) else { return err("No index buffer") };
    let indices = Buffer::read(blob)?;
    let width = if mesh.wide_indices { 4 } else { 2 };
    let start = i64::from(mesh.index_buffer_offset) + i64::from(mesh.first_index) * width;
    let range = usize::try_from(start).ok().and_then(|s| indices.data.get(s..s + mesh.index_count as usize * width as usize));
    let Some(raw) = range else { return err("The index buffer is too short") };
    let value = |b: &[u8]| if width == 4 { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u16::from_le_bytes([b[0], b[1]]).into() };
    let all = raw.chunks_exact(width as usize).map(|b| i64::from(value(b)));
    let (first, last) = all.fold((i64::MAX, i64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    if first > last {
        return err("The mesh has no triangles");
    }
    Ok((first + i64::from(mesh.base_vertex), last + i64::from(mesh.base_vertex)))
}

fn buffer_of(mesh: &Mesh, slot: u32) -> Option<(i32, u32, u32)> {
    mesh.streams.iter().find(|s| s.slot == slot).map(|s| (s.buffer, s.offset, s.stride))
}

/// Other meshes that use some of the same vertices, with their range. Follows the chain of overlaps.
fn sharing(bundle: &OwnedBundle, all: &[Mesh], number: usize) -> Result<Vec<(usize, (i64, i64))>> {
    let place = |m: &Mesh| buffer_of(m, 0).map(|b| (b.0, b.1));
    let mut range = vertex_range(bundle, &all[number])?;
    let mut found: Vec<(usize, (i64, i64))> = Vec::new();
    loop {
        let next = all.iter().enumerate().find_map(|(i, other)| {
            if i == number || found.iter().any(|f| f.0 == i) || place(other) != place(&all[number]) {
                return None;
            }
            let own = vertex_range(bundle, other).ok()?;
            (own.0 <= range.1 && own.1 >= range.0).then_some((i, own))
        });
        let Some((i, own)) = next else { return Ok(found) };
        range = (range.0.min(own.0), range.1.max(own.1));
        found.push((i, own));
    }
}

/// Copies the vertices of a mesh to the end of its buffers.
fn own_vertices(bundle: &mut OwnedBundle, mesh: &mut Mesh, (first, last): (i64, i64), name: &str) -> Result<()> {
    if mesh.morph_buffer >= 0 || mesh.skin_buffer >= 0 {
        return err(format!(
            "{name} shares its vertices with other levels of detail. Turn the whole model instead: switch to \
             selecting whole modelbins at the top left of the 3D view"
        ));
    }
    for stream in &mut mesh.streams {
        let Some(blob) = find(bundle, &[tag::VERTEX_BUFFER], stream.buffer) else {
            return err(format!("{name}: a vertex buffer is missing"));
        };
        let mut buffer = Buffer::read(&bundle.blobs[blob])?;
        let stride = stream.stride as usize;
        let start = stream.offset as usize + first as usize * stride;
        let Some(copy) = buffer.data.get(start..start + (last - first + 1) as usize * stride).map(<[u8]>::to_vec) else {
            return err(format!("{name}: the vertex buffers do not fit the mesh"));
        };
        // Offsets are counted from the first vertex of the buffer, so the old numbers stay valid.
        let end = buffer.data.len().next_multiple_of(stride.max(1));
        buffer.data.resize(end, 0);
        buffer.data.extend(copy);
        buffer.write(&mut bundle.blobs[blob])?;
        stream.offset = u32::try_from(end).map_err(|_| crate::Error("The vertex buffer is too large".into()))?;
    }
    // The first used vertex now lies at the start of the copy.
    mesh.base_vertex -= first as i32;
    Ok(())
}

/// Normals and tangents of a mesh: buffer, position of the normal and of the tangents.
struct Details {
    blob: usize,
    stream: (i32, u32, u32),
    normal: (i32, usize),
    tangents: Vec<(i32, usize)>,
}

fn layout_of(bundle: &OwnedBundle, mesh: &Mesh) -> Result<Layout> {
    match find(bundle, &[tag::VERTEX_LAYOUT, tag::INSTANCED_VERTEX_LAYOUT], mesh.layout) {
        Some(i) => Layout::read(&bundle.blobs[i]),
        None => err("The vertex layout is missing"),
    }
}

/// Nothing for meshes that only have positions, such as shadows.
fn details(bundle: &OwnedBundle, mesh: &Mesh) -> Result<Option<Details>> {
    let Some(stream) = buffer_of(mesh, 1) else { return Ok(None) };
    let layout = layout_of(bundle, mesh)?;
    let (places, _) = offsets(&layout, 1)?;
    let all = |name: &str| -> Vec<(i32, usize)> {
        let elements = places.iter().filter(|(i, _)| layout.name_of(&layout.elements[*i]) == name);
        elements.map(|(i, at)| (layout.elements[*i].format, *at)).collect()
    };
    let (Some(normal), Some(blob)) = (all("NORMAL").first().copied(), find(bundle, &[tag::VERTEX_BUFFER], stream.0)) else {
        return Ok(None);
    };
    Ok(Some(Details { blob, stream, normal, tangents: all("TANGENT") }))
}

/// Rewrites the vertices from `first` to `last`. `users` are all meshes that draw them.
fn turn(bundle: &mut OwnedBundle, mesh: &mut Mesh, users: &[Mesh], (first, last): (i64, i64), local: Mat4, name: &str) -> Result<()> {
    let Some(points) = buffer_of(mesh, 0) else { return err(format!("{name} has no vertex buffers")) };
    let layout = layout_of(bundle, mesh)?;
    let position = offsets(&layout, 0)?.0.into_iter().find(|(i, _)| {
        let e = &layout.elements[*i];
        layout.name_of(e) == "POSITION" && e.format == dxgi::RGBA16_SNORM
    });
    let Some((_, position)) = position else { return err(format!("{name} stores positions in an unknown form")) };
    let mut all: Vec<Details> = Vec::new();
    for user in users {
        if let Some(d) = details(bundle, user)?
            && !all.iter().any(|o| (o.blob, o.stream) == (d.blob, d.stream))
        {
            all.push(d);
        }
    }
    let Some(blob) = find(bundle, &[tag::VERTEX_BUFFER], points.0) else {
        return err(format!("{name}: a vertex buffer is missing"));
    };
    let place = |vertex: i64, (_, offset, stride): (i32, u32, u32), at: usize| -> usize {
        offset as usize + vertex as usize * stride as usize + at
    };
    let too_short = |buffer: &Buffer, s: (i32, u32, u32)| place(last, s, s.2 as usize) > buffer.data.len();
    let mut buffer = Buffer::read(&bundle.blobs[blob])?;
    if first < 0 || too_short(&buffer, points) || all.iter().any(|d| d.blob == blob) {
        return err(format!("{name}: the vertex buffers do not fit the mesh"));
    }
    let snorm = |b: &[u8]| (f32::from(i16::from_le_bytes([b[0], b[1]])) / 32767.0).max(-1.0);
    let (scale, translate) = (mesh.scale.xyz(), mesh.translate.xyz());
    // The fourth number next to a position is the X of the normal.
    let (mut turned, mut normal_x) = (Vec::new(), Vec::new());
    for v in first..=last {
        let raw = &buffer.data[place(v, points, position)..];
        turned.push(local.transform_point3(Vec3::new(snorm(raw), snorm(&raw[2..]), snorm(&raw[4..])) * scale + translate));
        normal_x.push(snorm(&raw[6..]));
    }
    let mut new_x = normal_x.clone();
    let normals = normal_matrix(local);
    let straight = Mat3::from_mat4(local);
    for d in &all {
        let mut content = Buffer::read(&bundle.blobs[d.blob])?;
        if too_short(&content, d.stream) {
            return err(format!("{name}: the vertex buffers do not fit the mesh"));
        }
        for (i, v) in (first..=last).enumerate() {
            let at = place(v, d.stream, d.normal.1);
            let Some(yz) = decode(&content.data[at..], d.normal.0) else {
                return err(format!("{name} stores normals in an unknown form"));
            };
            let n = (normals * Vec3::new(normal_x[i], yz[0], yz[1])).normalize_or(Vec3::Y);
            new_x[i] = n.x;
            let bytes = encode([n.y, n.z, yz[2], yz[3]], d.normal.0);
            content.data[at..at + bytes.len()].copy_from_slice(&bytes);
            for (format, at) in &d.tangents {
                let at = place(v, d.stream, *at);
                if let Some(t) = decode(&content.data[at..], *format) {
                    let turned = (straight * Vec3::new(t[0], t[1], t[2])).normalize_or(Vec3::X);
                    let bytes = encode([turned.x, turned.y, turned.z, t[3]], *format);
                    content.data[at..at + bytes.len()].copy_from_slice(&bytes);
                }
            }
        }
        content.write(&mut bundle.blobs[d.blob])?;
    }
    let (min, max) = bounds(&turned);
    let center = (min + max) / 2.0;
    // One size for all axes, so the grid of positions stays even.
    let radius = ((max - min).max_element() / 2.0 * 1.0001).max(1e-6);
    for (i, v) in (first..=last).enumerate() {
        let at = place(v, points, position);
        let raw = (turned[i] - center) / radius;
        for (k, value) in [raw.x, raw.y, raw.z, new_x[i]].into_iter().enumerate() {
            let bytes = ((value.clamp(-1.0, 1.0) * 32767.0).round_ties_even() as i16).to_le_bytes();
            buffer.data[at + k * 2..at + k * 2 + 2].copy_from_slice(&bytes);
        }
    }
    mesh.scale = Vec3::splat(radius).extend(mesh.scale.w);
    mesh.translate = center.extend(mesh.translate.w);
    buffer.write(&mut bundle.blobs[blob])
}
