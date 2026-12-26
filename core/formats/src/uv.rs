//! Texture layouts and materials of single meshes, written into the vertex data of a modelbin.

use crate::{
    Error, Result,
    bundle::{OwnedBundle, tag},
    err,
    mesh::{Buffer, Layout, Mesh, dxgi},
    model,
};
use glam::{Vec2, Vec4};
use std::ops::Range;

const RG32_FLOAT: i32 = 16;

fn size_of(format: i32) -> Option<usize> {
    Some(match format {
        2 => 16,
        6 => 12,
        dxgi::RGBA16_FLOAT | 11 | dxgi::RGBA16_SNORM | RG32_FLOAT => 8,
        24 | dxgi::RGBA8_UNORM | 29 | 31 | dxgi::RG16_UNORM | dxgi::RG16_SNORM | 87 => 4,
        _ => return None,
    })
}

fn mesh_blob(bundle: &OwnedBundle, number: usize) -> Result<usize> {
    let mut meshes = (0..bundle.blobs.len()).filter(|i| bundle.blobs[*i].tag == tag::MESH);
    meshes.nth(number).ok_or_else(|| Error("The file has fewer meshes than expected".into()))
}

/// Replaces a channel of a mesh. (0,0) is at the top left, as in [`model::Mesh::uvs`].
pub fn write(bundle: &mut OwnedBundle, number: usize, channel: usize, uvs: &[Vec2]) -> Result<()> {
    let blob = mesh_blob(bundle, number)?;
    let mut mesh = Mesh::read(&bundle.blobs[blob])?;
    let find = |kind: u32, id: i32| bundle.blobs.iter().position(|b| b.tag == kind && b.id() == Some(id as u32));
    let layout = find(tag::VERTEX_LAYOUT, mesh.layout).ok_or_else(|| Error("The vertex layout of the mesh is missing".into()))?;
    let layout = Layout::read(&bundle.blobs[layout])?;
    let element = layout.elements.iter().position(|e| layout.name_of(e) == "TEXCOORD" && e.index == channel as i16);
    let Some(element) = element else { return err(format!("The mesh has no channel UV{channel}")) };
    let (slot, format) = (layout.elements[element].slot, layout.elements[element].format);
    if ![dxgi::RG16_UNORM, RG32_FLOAT].contains(&format) {
        return err(format!("UV{channel} is stored in the format {format}, which cannot be written yet"));
    }
    let mut offset = 0;
    for e in layout.elements[..element].iter().filter(|e| e.slot == slot) {
        offset += size_of(e.format).ok_or_else(|| Error(format!("The vertex layout has the unknown format {}", e.format)))?;
    }
    let explicit = layout.elements[element].offset;
    if explicit >= 0 {
        offset = explicit as usize;
    }
    let stream = mesh.streams.iter().find(|s| s.slot == slot as u32).cloned();
    let stream = stream.ok_or_else(|| Error("The vertex buffer of the mesh is missing".into()))?;
    let buffer = find(tag::VERTEX_BUFFER, stream.buffer).ok_or_else(|| Error("The vertex buffer of the mesh is missing".into()))?;
    let mut content = Buffer::read(&bundle.blobs[buffer])?;
    let place = |vertex: usize| -> Range<usize> {
        let start = stream.offset as usize + (mesh.base_vertex.max(0) as usize + vertex) * stream.stride as usize + offset;
        start..start + if format == RG32_FLOAT { 8 } else { 4 }
    };
    if uvs.is_empty() || uvs.iter().any(|v| !v.is_finite()) || content.data.get(place(uvs.len() - 1)).is_none() {
        return err("The new texture layout does not fit the mesh");
    }
    // Small numbers are stretched over the range of the layout; the mesh keeps where that is.
    let min = uvs.iter().copied().reduce(Vec2::min).unwrap_or_default();
    let max = uvs.iter().copied().reduce(Vec2::max).unwrap_or_default();
    let size = (max - min).max(Vec2::splat(1e-3));
    let range = match format {
        dxgi::RG16_UNORM => Vec4::new(min.x, size.x, min.y, size.y),
        _ => Vec4::new(0.0, 1.0, 0.0, 1.0),
    };
    let Some(slot) = mesh.uv_transforms.get_mut(channel) else { return err(format!("UV{channel} cannot be changed")) };
    *slot = range;
    for (i, uv) in uvs.iter().enumerate() {
        let v = Vec2::new((uv.x - range.x) / range.y, (uv.y - range.z) / range.w);
        let target = &mut content.data[place(i)];
        let [x, y] = v.to_array();
        match format {
            dxgi::RG16_UNORM => {
                target[..2].copy_from_slice(&((x * 65535.0).round() as u16).to_le_bytes());
                target[2..].copy_from_slice(&((y * 65535.0).round() as u16).to_le_bytes());
            }
            _ => {
                target[..4].copy_from_slice(&x.to_le_bytes());
                target[4..].copy_from_slice(&y.to_le_bytes());
            }
        }
    }
    content.write(&mut bundle.blobs[buffer])?;
    mesh.write(&mut bundle.blobs[blob])
}

/// Gives a mesh another material of the same file, by its place in [`model::Model::materials`].
pub fn set_material(bundle: &mut OwnedBundle, number: usize, material: usize) -> Result<()> {
    let id = bundle.blobs.iter().filter(|b| b.tag == tag::MATERIAL_INSTANCE).nth(material).map(|b| b.id().unwrap_or(1));
    let id = id.ok_or_else(|| Error("The material is no longer in the file".into()))?;
    let blob = mesh_blob(bundle, number)?;
    let mut mesh = Mesh::read(&bundle.blobs[blob])?;
    mesh.set_material(id as i16);
    mesh.write(&mut bundle.blobs[blob])
}

/// How the view from above (the fifth channel) fits, which the game needs for rain, dirt and snow
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FromAbove {
    Good,
    /// There, but another layout
    Wrong,
    Missing,
}

pub fn from_above(mesh: &model::Mesh) -> FromAbove {
    let Some(uvs) = mesh.uvs.get(4).filter(|u| u.len() == mesh.positions.len() && !u.is_empty()) else { return FromAbove::Missing };
    // In a view from above both directions follow x and z of the car, whatever the scale.
    let fits = |value: &dyn Fn(usize) -> f32, along: &dyn Fn(usize) -> f32| {
        let count = uvs.len() as f32;
        let mean = |f: &dyn Fn(usize) -> f32| (0..uvs.len()).map(f).sum::<f32>() / count;
        let (a, b) = (mean(value), mean(along));
        let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
        for i in 0..uvs.len() {
            let (x, y) = (value(i) - a, along(i) - b);
            (ab, aa, bb) = (ab + x * y, aa + x * x, bb + y * y);
        }
        bb / count < 1e-6 || (aa / count > 1e-10 && ab * ab / (aa * bb) > 0.98)
    };
    let p = &mesh.positions;
    let straight = fits(&|i| uvs[i].x, &|i| p[i].x) && fits(&|i| uvs[i].y, &|i| p[i].z);
    let turned = fits(&|i| uvs[i].x, &|i| p[i].z) && fits(&|i| uvs[i].y, &|i| p[i].x);
    if straight || turned { FromAbove::Good } else { FromAbove::Wrong }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_and_materials_are_changed_in_all_games() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data");
        let mut checked = 0;
        for game in ["fh4", "fh5", "fh6", "fm2023", "fm7"] {
            let file = std::fs::read(format!("{folder}/ref_{game}.modelbin")).unwrap();
            let before = model::parse(&file).unwrap();
            let mesh = &before.meshes[0];
            for channel in 0..mesh.uvs.len().min(5) {
                let new: Vec<Vec2> = mesh.uvs[channel].iter().map(|v| *v * Vec2::new(2.0, 0.5) + Vec2::new(-1.0, 0.25)).collect();
                let mut bundle = OwnedBundle::parse(&file).unwrap();
                write(&mut bundle, mesh.number, channel, &new).unwrap();
                let after = model::parse(&bundle.write().unwrap()).unwrap();
                for (a, b) in after.meshes[0].uvs[channel].iter().zip(&new) {
                    assert!((*a - *b).abs().max_element() < 1e-3, "{game} UV{channel}: {a} {b}");
                }
                assert_eq!((&after.meshes[0].positions, &after.meshes[0].normals), (&mesh.positions, &mesh.normals));
                assert!((0..mesh.uvs.len()).filter(|c| *c != channel).all(|c| after.meshes[0].uvs[c] == mesh.uvs[c]));
                checked += 1;
            }
            let last = before.materials.len() - 1;
            let mut bundle = OwnedBundle::parse(&file).unwrap();
            set_material(&mut bundle, mesh.number, last).unwrap();
            assert_eq!(model::parse(&bundle.write().unwrap()).unwrap().meshes[0].material, Some(last), "{game}");
            assert!(write(&mut bundle, mesh.number, 9, &[Vec2::ZERO]).is_err() && set_material(&mut bundle, 0, 99).is_err());
        }
        assert!(checked >= 10, "{checked}");
    }
}
