//! Placed meshes of a scene as objects for FBX and GLB files.

use crate::{
    Error, Result, err,
    fbx::{self, Surface},
    geometry::Geometry,
    gltf,
    model::{Bone, normal_matrix},
    obj::{Item, Summary, clean, unique},
    scene::{Scene, file_name},
};
use glam::{Mat4, Vec2, Vec3};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Fbx,
    Glb,
}

/// What goes into an exported file
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// UV channels that are written
    pub channels: [bool; 5],
    pub colors: bool,
    pub textures: bool,
    /// Writes the skeleton too; the matrix is the one all placements already contain
    pub bones: Option<Mat4>,
}

impl Default for Choice {
    fn default() -> Self {
        Self { channels: [true; 5], colors: true, textures: true, bones: None }
    }
}

/// One skeleton for all exported models: the largest one, with the bones only other models have added by name.
/// The first bone is a parent for everything without one of its own.
fn skeleton(scene: &Scene, items: &[Item], base: Mat4) -> Vec<Bone> {
    let mut order: Vec<&Item> = Vec::new();
    for item in items {
        if order.iter().all(|o| o.model != item.model) {
            order.push(item);
        }
    }
    order.sort_by_key(|i| std::cmp::Reverse(scene.models[i.model].model.bones.len()));
    let mut all = vec![Bone { name: "ForzaCreator".into(), parent: -1, world: base }];
    for item in order {
        let own = &scene.models[item.model].model.bones;
        for bone in own {
            if all.iter().any(|b| b.name == bone.name) {
                continue;
            }
            let parent = usize::try_from(bone.parent).ok().and_then(|p| own.get(p));
            let parent = parent.and_then(|p| all.iter().position(|b| b.name == p.name)).unwrap_or(0);
            all.push(Bone { name: bone.name.clone(), parent: parent as i16, world: item.transform * bone.world });
        }
    }
    // A bone without a size cannot be turned back.
    all.iter_mut().filter(|b| b.world.determinant().abs() < 1e-12).for_each(|b| b.world = base);
    all
}

/// Writes the file; an FBX gets its textures as PNG files in a folder next to it, a GLB contains them.
pub fn export(scene: &Scene, items: &[Item], path: &Path, kind: Kind, car_paint: [f32; 3], choice: &Choice) -> Result<Summary> {
    if items.is_empty() {
        return err("Nothing to export: no mesh is visible");
    }
    let mut summary = Summary::default();
    let (mut objects, mut surfaces): (Vec<Geometry>, Vec<Surface>) = (Vec::new(), Vec::new());
    let mut known: HashMap<String, String> = HashMap::new();
    let mut names = HashSet::new();
    let mut object_names = HashSet::new();
    let bones = choice.bones.map_or_else(Vec::new, |base| skeleton(scene, items, base));
    for item in items {
        let source = &scene.models[item.model];
        let mesh = &source.model.meshes[item.mesh];
        let look = scene.look(item.model, mesh);
        let key = format!("{}|{look:?}", mesh.material_name);
        let material = match known.get(&key) {
            Some(name) => name.clone(),
            None => {
                let leaf = file_name(&mesh.material_name);
                let name = unique(&mut names, clean(leaf.strip_suffix(".materialbin").unwrap_or(leaf)));
                let color = if look.car_paint { Vec3::from(car_paint) } else { look.color.or(look.fallback.filter(|_| look.diffuse_texture.is_none())).unwrap_or(Vec3::splat(0.8)) };
                surfaces.push(Surface { name: name.clone(), color, opacity: look.alpha, texture: look.diffuse_texture.clone().filter(|_| choice.textures) });
                known.insert(key, name.clone());
                name
            }
        };
        let normals = normal_matrix(item.transform);
        let mut indices = mesh.indices.clone();
        // A mirrored placement turns the triangles inside out.
        if item.transform.determinant() < 0.0 {
            indices.as_chunks_mut::<3>().0.iter_mut().for_each(|t| t.swap(1, 2));
        }
        let model = clean(file_name(&source.path).trim_end_matches(".modelbin"));
        summary.meshes += 1;
        summary.vertices += mesh.positions.len();
        summary.triangles += indices.len() / 3;
        objects.push(Geometry {
            name: unique(&mut object_names, format!("{model}_{}", clean(&mesh.name))),
            material,
            positions: mesh.positions.iter().map(|p| item.transform.transform_point3(*p)).collect(),
            normals: mesh.normals.iter().map(|n| (normals * *n).normalize_or(Vec3::Y)).collect(),
            uvs: mesh
                .uvs
                .iter()
                .enumerate()
                .filter(|(i, uv)| uv.len() == mesh.positions.len() && choice.channels.get(*i) != Some(&false))
                .map(|(_, uv)| uv)
                .map(|uv| uv.iter().map(|p| Vec2::new(p.x, 1.0 - p.y)).collect())
                .collect(),
            colors: mesh.colors.clone().filter(|_| choice.colors),
            indices,
            bone: bones.iter().position(|b| b.name == mesh.bone_name).or(Some(0)).filter(|_| !bones.is_empty()),
            ..Geometry::default()
        });
    }
    let mut pictures: HashMap<String, Option<Vec<u8>>> = HashMap::new();
    for surface in &surfaces {
        if let Some(texture) = &surface.texture {
            pictures.entry(texture.to_ascii_lowercase()).or_insert_with(|| {
                let png = scene.load_texture(texture).and_then(|t| t.decode()).and_then(|i| i.to_png());
                png.map_err(|e| summary.warnings.push(e.to_string())).ok()
            });
        }
    }
    summary.textures = pictures.values().flatten().count();
    let data = match kind {
        Kind::Glb => {
            let picture = |path: &str| pictures.get(&path.to_ascii_lowercase()).cloned().flatten();
            gltf::export(&objects, &surfaces, &bones, &picture)?
        }
        Kind::Fbx => {
            let stem = path.file_stem().map_or("model".into(), |s| clean(&s.to_string_lossy()));
            let directory = format!("{stem}_textures");
            let folder = path.parent().unwrap_or(Path::new("."));
            let (mut files, mut used) = (HashMap::new(), HashSet::new());
            for (texture, png) in &pictures {
                let Some(png) = png else { continue };
                fs::create_dir_all(folder.join(&directory)).map_err(|e| Error(format!("{directory}: {e}")))?;
                let leaf = file_name(texture);
                let file = format!("{directory}/{}.png", unique(&mut used, clean(leaf.rsplit_once('.').map_or(leaf, |n| n.0))));
                fs::write(folder.join(&file), png)?;
                files.insert(texture.clone(), file);
            }
            for surface in &mut surfaces {
                surface.texture = surface.texture.as_ref().and_then(|t| files.get(&t.to_ascii_lowercase()).cloned());
            }
            fbx::export(&objects, &surfaces, &bones)?
        }
    };
    fs::write(path, data).map_err(|e| Error(format!("{}: {e}", path.display())))?;
    Ok(summary)
}
