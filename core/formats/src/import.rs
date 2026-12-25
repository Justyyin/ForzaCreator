//! Models from 3D programs: OBJ, FBX and glTF.

use crate::{Error, Result, err, fbx, geometry::Geometry};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use std::{collections::HashMap, fs, path::Path};

pub const EXTENSIONS: &[&str] = &["fbx", "obj", "glb", "gltf"];

/// Objects of a file, one per mesh and material.
pub fn load(path: &Path) -> Result<Vec<Geometry>> {
    let data = fs::read(path).map_err(|e| Error(format!("{}: {e}", path.display())))?;
    let extension = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let mut objects = match extension.as_str() {
        "obj" => obj(&String::from_utf8_lossy(&data))?,
        "fbx" => fbx::import(&data)?,
        "glb" | "gltf" => gltf(&data, path.parent().unwrap_or(Path::new(".")))?,
        _ => return err("Only OBJ, FBX, GLB and glTF files can be imported"),
    };
    objects.retain(|o| o.indices.len() >= 3);
    if objects.is_empty() {
        return err("The file has no triangles");
    }
    objects.iter_mut().for_each(Geometry::complete);
    unique_names(&mut objects);
    Ok(objects)
}

fn unique_names(objects: &mut [Geometry]) {
    let mut used: HashMap<String, usize> = HashMap::new();
    for object in objects {
        if object.name.trim().is_empty() {
            object.name = "Object".into();
        }
        let base = object.name.clone();
        loop {
            let count = used.entry(object.name.to_lowercase()).or_default();
            *count += 1;
            if *count == 1 {
                break;
            }
            object.name = format!("{base}_{count}");
        }
    }
}

/// Joins corners that agree in everything into one vertex.
#[derive(Default)]
pub struct Welder {
    known: HashMap<Vec<u32>, u32>,
    pub geometry: Geometry,
}

impl Welder {
    pub fn new(name: &str, material: &str) -> Self {
        let geometry = Geometry { name: name.into(), material: material.into(), ..Geometry::default() };
        Self { known: HashMap::new(), geometry }
    }
    pub fn corner(&mut self, position: Vec3, normal: Option<Vec3>, uvs: &[Vec2], color: Option<Vec4>) {
        let normal = normal.unwrap_or(Vec3::ZERO);
        let values = position.to_array().into_iter().chain(normal.to_array());
        let values = values.chain(uvs.iter().flat_map(|uv| uv.to_array())).chain(color.unwrap_or(Vec4::ONE).to_array());
        // Plus zero turns -0 into 0, which would be a different key otherwise.
        let key: Vec<u32> = values.map(|v| (v + 0.0).to_bits()).collect();
        let g = &mut self.geometry;
        let next = g.positions.len() as u32;
        let index = *self.known.entry(key).or_insert(next);
        if index == next {
            g.positions.push(position);
            g.normals.push(normal);
            while g.uvs.len() < uvs.len() {
                g.uvs.push(vec![Vec2::ZERO; next as usize]);
            }
            for (i, channel) in g.uvs.iter_mut().enumerate() {
                channel.push(uvs.get(i).copied().unwrap_or(Vec2::ZERO));
            }
            if let Some(color) = color {
                g.colors.get_or_insert_with(|| vec![Vec4::ONE; next as usize]).push(color);
            } else if let Some(colors) = &mut g.colors {
                colors.push(Vec4::ONE);
            }
        }
        g.indices.push(index);
    }
}

// ---------------------------------------------------------------- OBJ

pub fn obj(text: &str) -> Result<Vec<Geometry>> {
    let (mut positions, mut normals, mut uvs, mut colors) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut object, mut material) = ("Object".to_owned(), "Default".to_owned());
    let mut parts: Vec<Welder> = Vec::new();
    let mut current: Option<usize> = None;
    for (number, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        let (kind, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let numbers = || -> Vec<f32> { rest.split_whitespace().map_while(|v| v.parse().ok()).collect() };
        let vec3 = |v: &[f32]| Vec3::new(v[0], v[1], v[2]);
        match kind {
            "v" | "vn" => {
                let v = numbers();
                if v.len() < 3 {
                    return err(format!("OBJ line {}: three numbers expected", number + 1));
                }
                if kind == "vn" {
                    normals.push(vec3(&v));
                    continue;
                }
                positions.push(vec3(&v));
                // Some programs append a vertex color.
                colors.push((v.len() >= 6).then(|| vec3(&v[3..]).extend(1.0)));
            }
            "vt" => {
                let v = numbers();
                uvs.push(Vec2::new(v.first().copied().unwrap_or(0.0), v.get(1).copied().unwrap_or(0.0)));
            }
            "o" | "g" if !rest.trim().is_empty() => {
                object = rest.trim().to_owned();
                current = None;
            }
            "usemtl" => {
                material = rest.trim().to_owned();
                current = None;
            }
            "f" => {
                let part = *current.get_or_insert_with(|| {
                    let same = |p: &Welder| p.geometry.name == object && p.geometry.material == material;
                    parts.iter().position(same).unwrap_or_else(|| {
                        parts.push(Welder::new(&object, &material));
                        parts.len() - 1
                    })
                });
                // Negative numbers count from the end.
                let resolve = |text: &str, len: usize| -> Option<usize> {
                    let i: i64 = text.parse().ok()?;
                    let i = if i < 0 { len as i64 + i } else { i - 1 };
                    usize::try_from(i).ok().filter(|i| *i < len)
                };
                let corners: Option<Vec<_>> = rest
                    .split_whitespace()
                    .map(|corner| {
                        let mut ids = corner.split('/');
                        let p = resolve(ids.next()?, positions.len())?;
                        let uv = ids.next().and_then(|t| resolve(t, uvs.len()));
                        Some((p, uv, ids.next().and_then(|t| resolve(t, normals.len()))))
                    })
                    .collect();
                let Some(corners) = corners else {
                    return err(format!("OBJ line {}: the face points to a vertex that does not exist", number + 1));
                };
                for i in 1..corners.len().saturating_sub(1) {
                    for (p, uv, n) in [corners[0], corners[i], corners[i + 1]] {
                        let uv: Vec<Vec2> = uv.map(|i| uvs[i]).into_iter().collect();
                        parts[part].corner(positions[p], n.map(|i| normals[i]), &uv, colors[p]);
                    }
                }
            }
            _ => {}
        }
    }
    Ok(parts.into_iter().map(|p| p.geometry).collect())
}

// ---------------------------------------------------------------- glTF

fn gltf(data: &[u8], folder: &Path) -> Result<Vec<Geometry>> {
    let bad = |what: &str| Error(format!("glTF: {what}"));
    let (json, binary) = if data.starts_with(b"glTF") {
        let chunk = |start: usize| -> Option<(&[u8], usize)> {
            let len = u32::from_le_bytes(data.get(start..start + 4)?.try_into().ok()?) as usize;
            Some((data.get(start + 8..start + 8 + len)?, start + 8 + len))
        };
        let (json, next) = chunk(12).ok_or_else(|| bad("damaged file"))?;
        (json, chunk(next).map(|c| c.0))
    } else {
        (data, None)
    };
    let root: serde_json::Value = serde_json::from_slice(json).map_err(|e| bad(&e.to_string()))?;
    let list = |name: &str| root[name].as_array().cloned().unwrap_or_default();
    let number = |v: &serde_json::Value| v.as_u64().map(|v| v as usize);

    let mut buffers = Vec::new();
    for buffer in list("buffers") {
        buffers.push(match buffer["uri"].as_str() {
            None => binary.ok_or_else(|| bad("the binary part is missing"))?.to_vec(),
            Some(uri) if uri.starts_with("data:") => {
                base64(uri.split_once(',').map_or("", |u| u.1)).ok_or_else(|| bad("damaged data"))?
            }
            Some(uri) => {
                let name = uri.replace("%20", " ");
                if Path::new(&name).components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
                    return Err(bad("a buffer lies outside the folder of the file"));
                }
                fs::read(folder.join(&name)).map_err(|e| bad(&format!("{name}: {e}")))?
            }
        });
    }
    let (views, accessors) = (list("bufferViews"), list("accessors"));
    // Values of an accessor as floats, `size` for every element.
    let read = |index: usize| -> Option<(Vec<f32>, usize)> {
        let accessor = accessors.get(index)?;
        let view = views.get(number(&accessor["bufferView"])?)?;
        let buffer = buffers.get(number(&view["buffer"])?)?;
        let size = match accessor["type"].as_str()? {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            _ => return None,
        };
        let kind = accessor["componentType"].as_u64()?;
        let width = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return None,
        };
        let normalized = accessor["normalized"].as_bool().unwrap_or(false);
        let start = number(&view["byteOffset"]).unwrap_or(0) + number(&accessor["byteOffset"]).unwrap_or(0);
        let stride = number(&view["byteStride"]).unwrap_or(size * width);
        let count = number(&accessor["count"])?;
        let mut out = Vec::new();
        for i in 0..count {
            let element = buffer.get(start.checked_add(i.checked_mul(stride)?)?..)?.get(..size * width)?;
            for b in element.chunks(width) {
                let (value, max) = match kind {
                    5120 => (b[0] as i8 as f32, 127.0),
                    5121 => (b[0] as f32, 255.0),
                    5122 => (i16::from_le_bytes([b[0], b[1]]) as f32, 32767.0),
                    5123 => (u16::from_le_bytes([b[0], b[1]]) as f32, 65535.0),
                    // Exact up to 16 million vertices, more than any part has.
                    5125 => (u32::from_le_bytes(b.try_into().ok()?) as f32, 1.0),
                    _ => (f32::from_le_bytes(b.try_into().ok()?), 1.0),
                };
                out.push(if normalized { value / max } else { value });
            }
        }
        Some((out, size))
    };

    let (nodes, meshes, materials) = (list("nodes"), list("meshes"), list("materials"));
    let floats = |v: &serde_json::Value| -> Option<Vec<f32>> { v.as_array()?.iter().map(|v| Some(v.as_f64()? as f32)).collect() };
    let mut children = std::collections::HashSet::new();
    nodes.iter().filter_map(|n| n["children"].as_array()).flatten().filter_map(number).for_each(|c| {
        children.insert(c);
    });
    let mut open: Vec<(usize, Mat4, usize)> =
        (0..nodes.len()).filter(|i| !children.contains(i)).map(|i| (i, Mat4::IDENTITY, 0)).collect();
    let mut out = Vec::new();
    while let Some((index, parent, depth)) = open.pop() {
        let Some(node) = nodes.get(index).filter(|_| depth < 256) else { continue };
        let local = match floats(&node["matrix"]).and_then(|m| <[f32; 16]>::try_from(m).ok()) {
            Some(m) => Mat4::from_cols_array(&m),
            None => {
                let part = |name: &str, or: &[f32]| floats(&node[name]).filter(|v| v.len() == or.len()).unwrap_or(or.to_vec());
                let (t, r, s) = (part("translation", &[0.0; 3]), part("rotation", &[0.0, 0.0, 0.0, 1.0]), part("scale", &[1.0; 3]));
                Mat4::from_scale_rotation_translation(Vec3::from_slice(&s), Quat::from_slice(&r).normalize(), Vec3::from_slice(&t))
            }
        };
        let world = parent * local;
        let below = node["children"].as_array().into_iter().flatten().filter_map(number);
        open.extend(below.map(|c| (c, world, depth + 1)));
        let Some(mesh) = number(&node["mesh"]).and_then(|m| meshes.get(m)) else { continue };
        let name = node["name"].as_str().or(mesh["name"].as_str()).unwrap_or("Object");
        for primitive in mesh["primitives"].as_array().into_iter().flatten() {
            if primitive["mode"].as_u64().unwrap_or(4) != 4 {
                continue;
            }
            let attribute = |name: &str| number(&primitive["attributes"][name]).and_then(read);
            let Some((points, 3)) = attribute("POSITION") else { return Err(bad("a mesh has no positions, or they are compressed")) };
            let vec3 = |v: Vec<f32>| -> Vec<Vec3> { v.as_chunks::<3>().0.iter().map(|v| Vec3::from_array(*v)).collect() };
            let mut g = Geometry { name: name.into(), positions: vec3(points), ..Geometry::default() };
            g.normals = attribute("NORMAL").filter(|a| a.1 == 3).map(|a| vec3(a.0)).unwrap_or_default();
            // V points down in glTF.
            let channels = (0..5).map_while(|i| attribute(&format!("TEXCOORD_{i}")).filter(|a| a.1 == 2));
            g.uvs = channels.map(|a| a.0.as_chunks::<2>().0.iter().map(|v| Vec2::new(v[0], 1.0 - v[1])).collect()).collect();
            g.colors = attribute("COLOR_0").map(|(v, n)| {
                v.chunks(n).map(|c| Vec4::new(c[0], c[1 % n], c[2 % n], if n == 4 { c[3] } else { 1.0 })).collect()
            });
            g.indices = match number(&primitive["indices"]) {
                Some(i) => read(i).ok_or_else(|| bad("the indices cannot be read"))?.0.iter().map(|v| *v as u32).collect(),
                None => (0..g.positions.len() as u32).collect(),
            };
            let material = number(&primitive["material"]).and_then(|m| materials.get(m));
            g.material = material.and_then(|m| m["name"].as_str()).unwrap_or("Default").into();
            g.transform(world);
            out.push(g);
        }
    }
    Ok(out)
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let (mut out, mut bits, mut count) = (Vec::with_capacity(text.len() * 3 / 4), 0u32, 0);
    for b in text.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'=') {
        let value = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obj_faces_and_negative_numbers() {
        let text = "o a\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nusemtl m\nf 1/1 2/2 3/3 4/4\nusemtl n\nf -4/-4 -3/-3 -2/-2\n";
        let mut parts = obj(text).unwrap();
        assert_eq!(parts.len(), 2);
        parts.iter_mut().for_each(Geometry::complete);
        assert_eq!((parts[0].positions.len(), parts[0].indices.len()), (4, 6));
        assert_eq!(parts[0].normals[0], Vec3::Z);
        assert_eq!(parts[1].material, "n");
        assert!(obj("v 0 0 0\nf 1 2 3").is_err());
    }

    #[test]
    fn base64_text() {
        assert_eq!(base64("SGFsbG8=").unwrap(), b"Hallo");
        assert!(base64("*").is_none());
    }
}

#[cfg(test)]
mod round_trip {
    use super::*;

    #[test]
    fn exported_glb_can_be_imported() {
        let g = Geometry {
            name: "part".into(),
            material: "m".into(),
            positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
            normals: vec![Vec3::Z; 3],
            uvs: vec![vec![Vec2::new(0.25, 0.75); 3]],
            indices: vec![0, 1, 2],
            ..Geometry::default()
        };
        let surface = crate::fbx::Surface { name: "m".into(), color: Vec3::ONE, opacity: 1.0, texture: None };
        let file = crate::gltf::export(std::slice::from_ref(&g), &[surface], &|_| None).unwrap();
        let back = gltf(&file, Path::new(".")).unwrap();
        assert_eq!((&back[0].positions, &back[0].normals, &back[0].uvs, &back[0].indices), (&g.positions, &g.normals, &g.uvs, &g.indices));
        assert_eq!((back[0].name.as_str(), back[0].material.as_str()), ("part", "m"));
    }
}
