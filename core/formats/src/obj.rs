//! Export as Wavefront OBJ with MTL and PNG textures.

use crate::{Error, Result, geometry::Geometry, model::normal_matrix, scene::Scene};
use glam::Mat4;
use std::{
    collections::{HashMap, HashSet},
    fmt::Write as _,
    fs,
    io::{BufWriter, Write as _},
    path::Path,
};

/// One mesh to export: model index, mesh index and placement.
#[derive(Debug, Clone, Copy)]
pub struct Item {
    pub model: usize,
    pub mesh: usize,
    pub transform: Mat4,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub meshes: usize,
    pub vertices: usize,
    pub triangles: usize,
    pub textures: usize,
    pub warnings: Vec<String>,
}

/// Writes `path`, the MTL next to it and textures into `<name>_textures`.
pub fn export(scene: &Scene, items: &[Item], path: &Path, car_paint: [f32; 3]) -> Result<Summary> {
    if items.is_empty() {
        return crate::err("Nothing to export: no mesh is visible");
    }
    let stem = path.file_stem().map(|s| clean(&s.to_string_lossy())).unwrap_or_else(|| "model".into());
    let folder = path.parent().unwrap_or(Path::new("."));
    let mut summary = Summary::default();
    let mut mtl = String::from("# Exported by ForzaCreator\n");
    // Two materials can share a name but look different, so the name is made unique per look.
    let mut materials: HashMap<String, String> = HashMap::new();
    let mut used_names = HashSet::new();
    let mut textures: HashMap<String, Option<String>> = HashMap::new();

    let mut out = BufWriter::new(fs::File::create(path).map_err(|e| Error(format!("{}: {e}", path.display())))?);
    writeln!(out, "# Exported by ForzaCreator\nmtllib {stem}.mtl\n")?;
    let (mut v_base, mut vt_base) = (1, 1);
    for (number, item) in items.iter().enumerate() {
        let source = &scene.models[item.model];
        let mesh = &source.model.meshes[item.mesh];
        let look = scene.look(item.model, mesh);

        let key = format!("{}|{look:?}", mesh.material_name);
        let material = match materials.get(&key) {
            Some(name) => name.clone(),
            None => {
                let name = unique(&mut used_names, material_base_name(&mesh.material_name));
                let [r, g, b] = if look.car_paint { car_paint } else { look.color.map_or([0.8; 3], |c| c.to_array()) };
                let _ = write!(mtl, "\nnewmtl {name}\nKd {r:.6} {g:.6} {b:.6}\nKs 0.180000 0.180000 0.180000\nNs 32\nd {}\nillum 2\n", look.alpha);
                if let Some(texture) = &look.diffuse_texture {
                    let file = textures
                        .entry(texture.to_ascii_lowercase())
                        .or_insert_with(|| match export_texture(scene, texture, folder, &stem, &mut used_names) {
                            Ok(file) => {
                                summary.textures += 1;
                                Some(file)
                            }
                            Err(e) => {
                                summary.warnings.push(e.to_string());
                                None
                            }
                        });
                    if let Some(file) = file {
                        let _ = writeln!(mtl, "map_Kd {file}");
                    }
                }
                materials.insert(key, name.clone());
                name
            }
        };

        let object = clean(crate::scene::file_name(&source.path).trim_end_matches(".modelbin"));
        writeln!(out, "o {object}_{}_{number}\nusemtl {material}", clean(&mesh.name))?;
        for p in &mesh.positions {
            let p = item.transform.transform_point3(*p);
            writeln!(out, "v {:.6} {:.6} {:.6}", p.x, p.y, p.z)?;
        }
        let uvs = mesh.uvs.first().filter(|uv| uv.len() == mesh.positions.len());
        for uv in uvs.into_iter().flatten() {
            writeln!(out, "vt {:.6} {:.6}", uv.x, 1.0 - uv.y)?;
        }
        let normals = normal_matrix(item.transform);
        for n in &mesh.normals {
            let n = (normals * *n).normalize_or_zero();
            writeln!(out, "vn {:.6} {:.6} {:.6}", n.x, n.y, n.z)?;
        }
        // A mirrored placement turns the triangles inside out.
        let flip = item.transform.determinant() < 0.0;
        for t in mesh.indices.as_chunks::<3>().0 {
            let t = if flip { [t[0], t[2], t[1]] } else { *t };
            write!(out, "f")?;
            for i in t {
                let v = i as usize + v_base;
                match uvs {
                    Some(_) => write!(out, " {v}/{}/{v}", i as usize + vt_base)?,
                    None => write!(out, " {v}//{v}")?,
                }
            }
            writeln!(out)?;
        }
        v_base += mesh.positions.len();
        vt_base += uvs.map_or(0, Vec::len);
        summary.meshes += 1;
        summary.vertices += mesh.positions.len();
        summary.triangles += mesh.indices.len() / 3;
    }
    out.flush()?;
    fs::write(folder.join(format!("{stem}.mtl")), mtl)?;
    Ok(summary)
}

/// Writes plain objects with the colors of their materials, one MTL file next to the OBJ.
pub fn write_objects(path: &Path, objects: &[Geometry], color: impl Fn(&str) -> [f32; 3]) -> Result<()> {
    let stem = path.file_stem().map(|s| clean(&s.to_string_lossy())).unwrap_or_else(|| "model".into());
    let mut mtl = String::from("# Exported by ForzaCreator\n");
    let mut known = HashSet::new();
    let mut out = BufWriter::new(fs::File::create(path).map_err(|e| Error(format!("{}: {e}", path.display())))?);
    writeln!(out, "# Exported by ForzaCreator\nmtllib {stem}.mtl\n")?;
    let mut base = 1;
    for g in objects {
        let material = clean(&g.material);
        if known.insert(material.clone()) {
            let [r, g, b] = color(&g.material);
            let _ = write!(mtl, "\nnewmtl {material}\nKd {r:.6} {g:.6} {b:.6}\nd 1\nillum 2\n");
        }
        writeln!(out, "o {}\nusemtl {material}", clean(&g.name))?;
        g.positions.iter().try_for_each(|p| writeln!(out, "v {:.6} {:.6} {:.6}", p.x, p.y, p.z))?;
        let zero = glam::Vec2::ZERO;
        let uv = |i: usize| g.uvs.first().and_then(|uv| uv.get(i)).copied().unwrap_or(zero);
        (0..g.positions.len()).try_for_each(|i| writeln!(out, "vt {:.6} {:.6}", uv(i).x, uv(i).y))?;
        g.normals.iter().try_for_each(|n| writeln!(out, "vn {:.6} {:.6} {:.6}", n.x, n.y, n.z))?;
        for t in g.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| i as usize + base);
            writeln!(out, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}")?;
        }
        base += g.positions.len();
    }
    out.flush()?;
    fs::write(path.with_file_name(format!("{stem}.mtl")), mtl)?;
    Ok(())
}

fn export_texture(scene: &Scene, path: &str, folder: &Path, stem: &str, used: &mut HashSet<String>) -> Result<String> {
    let png = scene.load_texture(path)?.decode()?.to_png()?;
    let directory = format!("{stem}_textures");
    fs::create_dir_all(folder.join(&directory)).map_err(|e| Error(format!("{directory}: {e}")))?;
    let name = crate::scene::file_name(path);
    let name = unique(used, clean(name.rsplit_once('.').map_or(name, |(n, _)| n)));
    let file = format!("{directory}/{name}.png");
    fs::write(folder.join(&file), png)?;
    Ok(file)
}

pub(crate) fn unique(used: &mut HashSet<String>, name: String) -> String {
    let mut candidate = name.clone();
    let mut n = 2;
    while !used.insert(candidate.to_ascii_lowercase()) {
        candidate = format!("{name}_{n}");
        n += 1;
    }
    candidate
}

/// "game:\media\materials\BODYWORK.materialbin" becomes "BODYWORK".
fn material_base_name(name: &str) -> String {
    let leaf = crate::scene::file_name(name);
    clean(leaf.strip_suffix(".materialbin").unwrap_or(leaf))
}

pub(crate) fn clean(name: &str) -> String {
    let name: String =
        name.trim().chars().map(|c| if c.is_whitespace() || "#\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    if name.is_empty() { "unnamed".into() } else { name }
}
