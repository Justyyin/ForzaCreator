//! Repairs the vertex data the game uses for dirt and rain, without building a part again.

use crate::{
    Result,
    bundle::{OwnedBundle, tag},
    err,
    geometry::{weather_color, weather_uvs},
    mesh::{Buffer, Layout, Mesh, bucket, dxgi},
    model,
};
use glam::{Vec2, Vec4};

/// What is wrong with a mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Problems {
    /// The same middle value of red on every vertex
    pub flat_height: bool,
    /// The fifth channel repeats another one
    pub copied_uv: bool,
    pub missing_uv: bool,
}

pub fn check(mesh: &model::Mesh) -> Problems {
    let mut p = Problems { missing_uv: mesh.uvs.len() < 5, ..Problems::default() };
    if let Some(colors) = mesh.colors.as_ref().filter(|c| !c.is_empty()) {
        let red = colors[0].x;
        p.flat_height = (0.02..0.98).contains(&red) && colors.iter().all(|c| (c.x - red).abs() < 0.004);
    }
    if let Some(rain) = mesh.uvs.get(4) {
        let moves = rain.iter().any(|uv| (*uv - rain[0]).length() > 1e-3);
        let same = |other: &Vec<Vec2>| other.iter().zip(rain).all(|(a, b)| (*a - *b).abs().max_element() < 2e-4);
        p.copied_uv = moves && mesh.uvs[..4].iter().any(same);
    }
    p
}

/// Writes the height into red and the view from above into the fifth channel. Returns the number of repaired meshes.
pub fn repair(bundle: &mut OwnedBundle) -> Result<usize> {
    let file = bundle.write()?;
    let model = model::parse(&file)?;
    let blobs: Vec<usize> = (0..bundle.blobs.len()).filter(|i| bundle.blobs[*i].tag == tag::MESH).collect();
    if model.meshes.len() != blobs.len() {
        return err("Some meshes of this file cannot be read, so it is not changed");
    }
    let mut repaired = 0;
    for (shape, blob) in model.meshes.iter().zip(blobs) {
        let problems = check(shape);
        let mut mesh = Mesh::read(&bundle.blobs[blob])?;
        if mesh.is(bucket::SHADOW) || !(problems.flat_height || problems.copied_uv) {
            continue;
        }
        let find = |kind: u32, id: i32| bundle.blobs.iter().position(|b| b.tag == kind && b.id() == Some(id as u32));
        let Some(layout) = find(tag::VERTEX_LAYOUT, mesh.layout) else { continue };
        let layout = Layout::read(&bundle.blobs[layout])?;
        let Some(stream) = mesh.streams.iter().find(|s| s.slot == 1).cloned() else { continue };
        let Some(buffer) = find(tag::VERTEX_BUFFER, stream.buffer) else { continue };
        let mut content = Buffer::read(&bundle.blobs[buffer])?;
        let (mut at, mut color, mut rain) = (0, None, None);
        for e in layout.elements.iter().filter(|e| e.slot == 1) {
            match (layout.name_of(e), e.index, e.format) {
                ("COLOR", 0, dxgi::RGBA8_UNORM) => color = Some(at),
                ("TEXCOORD", 4, dxgi::RG16_UNORM) => rain = Some(at),
                _ => {}
            }
            at += if e.format == dxgi::RGBA16_FLOAT { 8 } else { 4 };
        }
        if at != stream.stride as usize {
            continue;
        }
        let place = |vertex: usize, offset: usize| {
            stream.offset as usize + (mesh.base_vertex.max(0) as usize + vertex) * stream.stride as usize + offset
        };
        if let Some(offset) = color.filter(|_| problems.flat_height) {
            for (i, p) in shape.positions.iter().enumerate() {
                if let Some(red) = content.data.get_mut(place(i, offset)) {
                    *red = (weather_color(p.y).x * 255.0).round() as u8;
                }
            }
        }
        if let Some(offset) = rain.filter(|_| problems.copied_uv) {
            let uvs = weather_uvs(&shape.positions);
            let points = || uvs.iter().map(|uv| Vec2::new(uv.x, 1.0 - uv.y));
            let min = points().fold(Vec2::INFINITY, Vec2::min);
            let size = (points().fold(Vec2::NEG_INFINITY, Vec2::max) - min).max(Vec2::splat(1e-3));
            mesh.uv_transforms[4] = Vec4::new(min.x, size.x, min.y, size.y);
            for (i, uv) in points().enumerate() {
                let start = place(i, offset);
                let packed = ((uv - min) / size * 65535.0).round();
                if let Some(target) = content.data.get_mut(start..start + 4) {
                    target[..2].copy_from_slice(&(packed.x as u16).to_le_bytes());
                    target[2..].copy_from_slice(&(packed.y as u16).to_le_bytes());
                }
            }
        }
        content.write(&mut bundle.blobs[buffer])?;
        mesh.write(&mut bundle.blobs[blob])?;
        repaired += 1;
    }
    Ok(repaired)
}
