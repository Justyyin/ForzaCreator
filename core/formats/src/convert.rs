//! Turns modelbins of one game into those of another. Everything the target knows is kept.

use crate::{
    Result,
    builder::{Game, half},
    bundle::{OwnedBundle, tag},
    err,
    geometry::source_channel,
    mesh::{Buffer, Element, Layout, Mesh, ModelInfo, dxgi},
};
use std::collections::HashMap;

/// Games that store the size of a part in the mesh. Older ones pack positions in a way that is not known.
pub const TARGETS: [Game; 5] = [Game::Fh6, Game::Fh5, Game::Fm2023, Game::Fh4, Game::Fh3];

fn format_size(format: i32) -> Option<usize> {
    Some(match format {
        2..=4 => 16,
        6..=8 => 12,
        9..=14 | 16..=18 => 8,
        24 | 25 | 26 | 28..=32 | 34..=38 | 41..=43 | 87 => 4,
        49..=52 | 54 | 56..=59 => 2,
        61..=64 => 1,
        _ => return None,
    })
}

fn read_half(b: &[u8]) -> f32 {
    let v = u16::from_le_bytes([b[0], b[1]]);
    let sign = if v & 0x8000 != 0 { -1.0 } else { 1.0 };
    let (exponent, mantissa) = ((v >> 10 & 31) as i32, f32::from(v & 0x3FF));
    sign * match exponent {
        0 => mantissa * 2f32.powi(-24),
        31 => f32::INFINITY,
        e => (1.0 + mantissa / 1024.0) * 2f32.powi(e - 15),
    }
}

pub(crate) fn decode(b: &[u8], format: i32) -> Option<[f32; 4]> {
    let snorm = |i: usize| (f32::from(i16::from_le_bytes([b[i], b[i + 1]])) / 32767.0).max(-1.0);
    Some(match format {
        dxgi::RGBA16_FLOAT => [0, 2, 4, 6].map(|i| read_half(&b[i..])),
        dxgi::RG16_SNORM => [snorm(0), snorm(2), 0.0, 1.0],
        dxgi::RGB10A2_UNORM => {
            let v = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            let part = |shift: u32| (v >> shift & 0x3FF) as f32 / 1023.0 * 2.0 - 1.0;
            [part(0), part(10), part(20), (v >> 30) as f32 / 3.0 * 2.0 - 1.0]
        }
        _ => return None,
    })
}

pub(crate) fn encode(v: [f32; 4], format: i32) -> Vec<u8> {
    let snorm = |v: f32| ((v.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes();
    match format {
        dxgi::RGBA16_FLOAT => v.iter().flat_map(|v| half(*v)).collect(),
        dxgi::RG16_SNORM => [snorm(v[0]), snorm(v[1])].concat(),
        _ => {
            let part = |v: f32, max: f32| ((v * 0.5 + 0.5).clamp(0.0, 1.0) * max + 0.5) as u32;
            let bits = part(v[0], 1023.0) | part(v[1], 1023.0) << 10 | part(v[2], 1023.0) << 20 | part(v[3], 3.0) << 30;
            bits.to_le_bytes().to_vec()
        }
    }
}

/// Position of every element in the vertex.
pub(crate) fn offsets(layout: &Layout, slot: i16) -> Result<(Vec<(usize, usize)>, usize)> {
    let mut at = 0;
    let mut list = Vec::new();
    for (i, e) in layout.elements.iter().enumerate().filter(|(_, e)| e.slot == slot) {
        let Some(size) = format_size(e.format) else {
            return err(format!("Vertex element {}{} has the unknown format {}", layout.name_of(e), e.index, e.format));
        };
        if e.offset >= 0 {
            at = e.offset as usize;
        }
        list.push((i, at));
        at += size;
    }
    Ok((list, at))
}

/// Where the data of a new element comes from.
enum Origin {
    Copy(usize, usize),
    /// Offset and both formats
    Recode(usize, i32, i32),
    Fixed(Vec<u8>),
}

struct Plan {
    layout: Layout,
    old_stride: usize,
    new_stride: usize,
    origins: Vec<Origin>,
}

/// Bits of the vertex data every layout must have, as the shaders of the game name them
pub type Requirements = HashMap<i32, u32>;

fn bit(name: &str, index: i16) -> u32 {
    match name {
        "TEXCOORD" => 1 << index,
        "TANGENT" => 1 << (index + 5),
        "COLOR" => 0x400,
        _ => 0,
    }
}

fn plan(old: &Layout, game: Game, needed: u32) -> Result<Option<Plan>> {
    let (places, old_stride) = offsets(old, 1)?;
    if places.is_empty() {
        return Ok(None);
    }
    let source = |name: &str, index: i16| {
        places.iter().find(|(i, _)| old.name_of(&old.elements[*i]) == name && old.elements[*i].index == index)
    };
    let full = game.vertex().layout();
    let has = |name: &str| places.iter().any(|(i, _)| old.name_of(&old.elements[*i]) == name);
    let complete_uvs = (0..4).all(|i| source("TEXCOORD", i).is_some());
    let mut plan = Plan { layout: Layout::default(), old_stride, new_stride: 0, origins: Vec::new() };
    let position = old.elements.iter().position(|e| e.slot == 0);
    if let Some(i) = position {
        plan.layout.names.push(old.name_of(&old.elements[i]).to_owned());
        plan.layout.elements.push(Element { name: 0, ..old.elements[i].clone() });
        plan.layout.packed.push(old.packed.get(i).copied().filter(|p| *p != 0).unwrap_or(49));
    }
    for (i, element) in full.elements.iter().enumerate().filter(|(_, e)| e.slot == 1) {
        let name = full.name_of(element);
        // Parts with fewer channels, such as calipers, keep fewer: only what the target always has is added.
        let wanted = source(name, element.index).is_some()
            || needed & bit(name, element.index) != 0
            || match (name, element.index) {
                ("TEXCOORD", 4) => complete_uvs,
                ("TANGENT", 2) | ("COLOR", 0) => has("TANGENT"),
                _ => false,
            };
        if !wanted {
            continue;
        }
        let size = format_size(element.format).unwrap_or(4);
        let same = |found: Option<&(usize, usize)>| {
            found.map(|(i, at)| {
                let format = old.elements[*i].format;
                if format == element.format { Origin::Copy(*at, size) } else { Origin::Recode(*at, format, element.format) }
            })
        };
        let near = match name {
            "TEXCOORD" => source_channel(element.index as usize, 4).and_then(|c| source("TEXCOORD", c as i16)),
            "TANGENT" => source("TANGENT", 0).or(source("TANGENT", 1)),
            _ => None,
        };
        let origin = same(source(name, element.index)).or(same(near)).unwrap_or(Origin::Fixed(vec![255; size]));
        if let Origin::Recode(_, from, _) = origin
            && decode(&[0; 16], from).is_none()
        {
            return err(format!("{name}{} cannot be converted from format {from}", element.index));
        }
        let name_index = plan.layout.names.iter().position(|n| n == name).unwrap_or_else(|| {
            plan.layout.names.push(name.to_owned());
            plan.layout.names.len() - 1
        });
        plan.layout.elements.push(Element { name: name_index as i16, ..element.clone() });
        plan.layout.packed.push(full.packed[i]);
        plan.layout.flags |= bit(name, element.index);
        plan.new_stride += size;
        plan.origins.push(origin);
    }
    Ok(Some(plan))
}

fn apply(plan: &Plan, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() / plan.old_stride * plan.new_stride);
    for vertex in data.chunks_exact(plan.old_stride) {
        for origin in &plan.origins {
            match origin {
                Origin::Copy(at, size) => out.extend(&vertex[*at..at + size]),
                Origin::Recode(at, from, to) => {
                    out.extend(encode(decode(&vertex[*at..], *from).unwrap_or([0.0, 0.0, 0.0, 1.0]), *to));
                }
                Origin::Fixed(bytes) => out.extend(bytes),
            }
        }
    }
    out
}

/// Which game a modelbin was made for; games with the same versions cannot be told apart.
pub fn detect(bundle: &OwnedBundle) -> Option<Game> {
    let mesh = bundle.first(tag::MESH)?.version;
    let model = bundle.first(tag::MODEL).map_or((1, 0), |b| b.version);
    let color = bundle.blobs.iter().filter(|b| b.tag == tag::VERTEX_LAYOUT).filter_map(|b| Layout::read(b).ok());
    let (mut has_color, mut tangents) = (false, 0);
    for layout in color {
        has_color |= layout.names.iter().any(|n| n == "COLOR");
        tangents = tangents.max(layout.elements.iter().filter(|e| layout.name_of(e) == "TANGENT").count());
    }
    Some(match mesh {
        (1, m) if m >= 10 => Game::Fh6,
        (1, 9) if tangents >= 3 => Game::Fh5,
        (1, 9) => Game::Fh4,
        (1, 8) if has_color => Game::Fh3,
        (1, 8) => Game::Fm2023,
        _ if model >= (1, 2) => Game::Fm7,
        _ => Game::Fh2,
    })
}

/// Changes the bundle in place and reports what was done.
pub fn modelbin(bundle: &mut OwnedBundle, game: Game) -> Result<Vec<String>> {
    modelbin_with(bundle, game, &Requirements::new())
}

/// The same, with vertex data added that the shaders need.
pub fn modelbin_with(bundle: &mut OwnedBundle, game: Game, needed: &Requirements) -> Result<Vec<String>> {
    if !TARGETS.contains(&game) {
        return err(format!("Modelbins for {} cannot be written", game.title()));
    }
    let (bundle_version, model_version, mesh_version) = game.versions();
    let mut log = Vec::new();
    let find = |bundle: &OwnedBundle, kind: u32, id: i32| {
        let mut all = bundle.blobs.iter().enumerate().filter(|(_, b)| b.tag == kind);
        all.clone().find(|(_, b)| b.id() == Some(id as u32)).or_else(|| all.nth(usize::try_from(id).ok()?)).map(|(i, _)| i)
    };

    // All vertex layouts and the buffers that use them.
    let mut plans: HashMap<usize, Option<Plan>> = HashMap::new();
    let mut buffers: HashMap<usize, usize> = HashMap::new();
    let mut meshes = Vec::new();
    for (i, blob) in bundle.blobs.iter().enumerate().filter(|(_, b)| b.tag == tag::MESH) {
        let mut mesh = Mesh::read(blob)?;
        let Some(layout) = find(bundle, tag::VERTEX_LAYOUT, mesh.layout) else {
            return err(format!("The vertex layout of {} is missing", blob.name().unwrap_or_default()));
        };
        if let std::collections::hash_map::Entry::Vacant(entry) = plans.entry(layout) {
            let needed = needed.get(&mesh.layout).copied().unwrap_or(0);
            let plan = plan(&Layout::read(&bundle.blobs[layout])?, game, needed)?;
            if let Some(missing) = plan.as_ref().map(|p| needed & !p.layout.flags).filter(|m| *m != 0) {
                log.push(format!("Warning: the shader wants vertex data that {} models do not have (0x{missing:X})", game.title()));
            }
            entry.insert(plan);
        }
        if let Some(plan) = &plans[&layout] {
            for stream in mesh.streams.iter_mut().filter(|s| s.slot == 1) {
                if stream.stride as usize != plan.old_stride {
                    return err(format!("Unexpected vertex size: {} instead of {}", stream.stride, plan.old_stride));
                }
                let Some(buffer) = find(bundle, tag::VERTEX_BUFFER, stream.buffer) else {
                    return err("A vertex buffer is missing");
                };
                let user = *buffers.entry(buffer).or_insert(layout);
                let other = plans[&user].as_ref().map(|p| &p.layout);
                if other != Some(&plan.layout) {
                    return err("Two vertex layouts share one buffer; this cannot be converted");
                }
                stream.offset = stream.offset / plan.old_stride as u32 * plan.new_stride as u32;
                stream.stride = plan.new_stride as u32;
            }
        }
        if blob.version < (1, 11) && mesh_version >= (1, 11) {
            mesh.referenced_vertices = (0..mesh.vertex_count).collect();
        }
        if blob.version < (1, 8) {
            log.push(format!("Warning: {} comes from a game without position scale; check its size.", blob.name().unwrap_or_default()));
        }
        meshes.push((i, mesh));
    }
    for (buffer, layout) in &buffers {
        let Some(plan) = &plans[layout] else { continue };
        let blob = &mut bundle.blobs[*buffer];
        let mut content = Buffer::read(blob)?;
        if content.stride as usize != plan.old_stride {
            return err(format!("Unexpected vertex size: {} instead of {}", content.stride, plan.old_stride));
        }
        content.data = apply(plan, &content.data);
        content.stride = plan.new_stride as u16;
        content.elements = plan.origins.len() as u8;
        content.format = plan.layout.elements.iter().find(|e| e.slot == 1).map_or(content.format, |e| e.format);
        content.write(blob)?;
    }
    for (layout, plan) in &plans {
        let Some(plan) = plan else { continue };
        let blob = &mut bundle.blobs[*layout];
        blob.version = (1, 1);
        plan.layout.write(blob)?;
        if plan.old_stride != plan.new_stride {
            log.push(format!("Vertex layout {}: {} to {} bytes", blob.id().unwrap_or(0), plan.old_stride, plan.new_stride));
        }
    }
    let count = meshes.len();
    for (i, mesh) in meshes {
        bundle.blobs[i].version = mesh_version;
        mesh.write(&mut bundle.blobs[i])?;
    }
    for blob in bundle.blobs.iter_mut().filter(|b| b.tag == tag::MODEL) {
        let mut info = ModelInfo::read(blob)?;
        if blob.version != model_version {
            let visible = if blob.version >= (1, 4) { info.trailing.last().copied().unwrap_or(1) } else { 1 };
            info.trailing = match model_version {
                (1, 4) => vec![0, visible],
                _ => vec![0],
            };
            info.decompress = u8::from(model_version >= (1, 2));
            blob.version = model_version;
            info.write(blob)?;
        }
    }
    bundle.version = bundle_version;
    log.insert(0, format!("{count} meshes for {}", game.title()));
    Ok(log)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_directions_survive() {
        for v in [-1.0, -0.5, 0.0, 0.25, 1.0] {
            let packed = encode([v, -v, 0.0, 1.0], dxgi::RGB10A2_UNORM);
            let back = decode(&packed, dxgi::RGB10A2_UNORM).unwrap();
            assert!((back[0] - v).abs() < 0.002 && (back[1] + v).abs() < 0.002, "{back:?}");
            let back = decode(&encode([v, 0.0, 0.0, 1.0], dxgi::RGBA16_FLOAT), dxgi::RGBA16_FLOAT).unwrap();
            assert!((back[0] - v).abs() < 1e-3);
        }
    }
}
