//! Export as GLB, the binary form of glTF.

use crate::{Result, fbx::Surface, geometry::Geometry, model::{Bone, bounds}};
use serde_json::{Value, json};

/// The last row of a placement has to be exact.
fn affine(m: glam::Mat4) -> [f32; 16] {
    let mut all = m.to_cols_array();
    (all[3], all[7], all[11], all[15]) = (0.0, 0.0, 0.0, 1.0);
    all
}

/// `pictures` belong to the surfaces with a texture: PNG data by their path.
pub fn export(objects: &[Geometry], surfaces: &[Surface], bones: &[Bone], pictures: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Vec<u8>> {
    let mut data: Vec<u8> = Vec::new();
    let (mut views, mut accessors): (Vec<Value>, Vec<Value>) = (Vec::new(), Vec::new());
    let mut view = |data: &mut Vec<u8>, bytes: &[u8]| {
        data.resize(data.len().next_multiple_of(4), 0);
        views.push(json!({"buffer": 0, "byteOffset": data.len(), "byteLength": bytes.len()}));
        data.extend(bytes);
        views.len() - 1
    };
    let mut accessor = |view: usize, count: usize, kind: &str, component: u32, range: Option<Value>| {
        let mut a = json!({"bufferView": view, "componentType": component, "count": count, "type": kind});
        if let Some(range) = range {
            (a["min"], a["max"]) = (range[0].clone(), range[1].clone());
        }
        accessors.push(a);
        accessors.len() - 1
    };
    let bytes = |values: &mut dyn Iterator<Item = f32>| -> Vec<u8> { values.flat_map(|v| v.to_le_bytes()).collect() };
    let (mut meshes, mut nodes) = (Vec::new(), Vec::new());
    for g in objects {
        let n = g.positions.len();
        let (min, max) = bounds(&g.positions);
        let points = view(&mut data, &bytes(&mut g.positions.iter().flat_map(|p| p.to_array())));
        let range = json!([min.to_array(), max.to_array()]);
        let mut attributes = json!({"POSITION": accessor(points, n, "VEC3", 5126, Some(range))});
        if g.normals.len() == n {
            let v = view(&mut data, &bytes(&mut g.normals.iter().flat_map(|p| p.normalize_or(glam::Vec3::Y).to_array())));
            attributes["NORMAL"] = accessor(v, n, "VEC3", 5126, None).into();
        }
        for (i, uvs) in g.uvs.iter().enumerate() {
            let v = view(&mut data, &bytes(&mut uvs.iter().flat_map(|uv| [uv.x, 1.0 - uv.y])));
            attributes[format!("TEXCOORD_{i}")] = accessor(v, n, "VEC2", 5126, None).into();
        }
        if let Some(colors) = &g.colors {
            let v = view(&mut data, &bytes(&mut colors.iter().flat_map(|c| c.to_array())));
            attributes["COLOR_0"] = accessor(v, n, "VEC4", 5126, None).into();
        }
        if let Some(bone) = g.bone {
            let joints: Vec<u8> = (0..n).flat_map(|_| [bone as u16, 0, 0, 0]).flat_map(u16::to_le_bytes).collect();
            let v = view(&mut data, &joints);
            attributes["JOINTS_0"] = accessor(v, n, "VEC4", 5123, None).into();
            let v = view(&mut data, &bytes(&mut (0..n).flat_map(|_| [1.0, 0.0, 0.0, 0.0])));
            attributes["WEIGHTS_0"] = accessor(v, n, "VEC4", 5126, None).into();
        }
        let indices: Vec<u8> = g.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let v = view(&mut data, &indices);
        let mut primitive = json!({"attributes": attributes, "indices": accessor(v, g.indices.len(), "SCALAR", 5125, None)});
        if let Some(m) = surfaces.iter().position(|s| s.name == g.material) {
            primitive["material"] = m.into();
        }
        let mut node = json!({"name": g.name, "mesh": meshes.len()});
        if g.bone.is_some() {
            node["skin"] = 0.into();
        }
        nodes.push(node);
        meshes.push(json!({"name": g.name, "primitives": [primitive]}));
    }
    let mut roots: Vec<usize> = (0..nodes.len()).collect();
    let mut skins = Vec::new();
    if !bones.is_empty() {
        let first = nodes.len();
        let parent = |b: &Bone| usize::try_from(b.parent).ok();
        for (i, bone) in bones.iter().enumerate() {
            let local = parent(bone).map_or(bone.world, |p| bones[p].world.inverse() * bone.world);
            let mut node = json!({"name": bone.name, "matrix": affine(local).to_vec()});
            let children: Vec<usize> = (0..bones.len()).filter(|c| parent(&bones[*c]) == Some(i)).map(|c| first + c).collect();
            if children.is_empty() {
                // Empty lists are not allowed.
            } else {
                node["children"] = children.into();
            }
            if parent(bone).is_none() {
                roots.push(first + i);
            }
            nodes.push(node);
        }
        let v = view(&mut data, &bytes(&mut bones.iter().flat_map(|b| affine(b.world.inverse()))));
        let inverse = accessor(v, bones.len(), "MAT4", 5126, None);
        let joints: Vec<usize> = (first..first + bones.len()).collect();
        skins.push(json!({"joints": joints, "skeleton": first, "inverseBindMatrices": inverse}));
    }
    let (mut images, mut textures, mut materials) = (Vec::new(), Vec::new(), Vec::new());
    for s in surfaces {
        let mut pbr = json!({"baseColorFactor": [s.color.x, s.color.y, s.color.z, s.opacity], "metallicFactor": 0.0, "roughnessFactor": 0.6});
        if let Some(png) = s.texture.as_deref().and_then(pictures) {
            let v = view(&mut data, &png);
            pbr["baseColorTexture"] = json!({"index": textures.len()});
            pbr["baseColorFactor"] = json!([1, 1, 1, s.opacity]);
            textures.push(json!({"source": images.len()}));
            images.push(json!({"bufferView": v, "mimeType": "image/png"}));
        }
        let mode = if s.opacity < 1.0 { "BLEND" } else { "OPAQUE" };
        materials.push(json!({"name": s.name, "pbrMetallicRoughness": pbr, "alphaMode": mode, "doubleSided": true}));
    }
    data.resize(data.len().next_multiple_of(4), 0);
    let mut root = json!({
        "asset": {"version": "2.0", "generator": "ForzaCreator"},
        "scene": 0,
        "scenes": [{"nodes": roots}],
        "nodes": nodes, "meshes": meshes, "bufferViews": views, "accessors": accessors,
        "buffers": [{"byteLength": data.len()}],
    });
    // Empty lists are not allowed.
    for (name, list) in [("materials", materials), ("textures", textures), ("images", images), ("skins", skins)] {
        if !list.is_empty() {
            root[name] = list.into();
        }
    }
    let mut json = root.to_string().into_bytes();
    json.resize(json.len().next_multiple_of(4), b' ');
    let mut out = b"glTF".to_vec();
    for v in [2, 12 + 8 + json.len() + 8 + data.len(), json.len()] {
        out.extend((v as u32).to_le_bytes());
    }
    out.extend(b"JSON");
    out.extend(json);
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(b"BIN\0");
    out.extend(data);
    Ok(out)
}
