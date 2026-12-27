//! Models of the other games for the 3D viewer, with the pictures that lie around them.

use super::{Area, Car, Part, Surface, patterns::Finish};
use crate::kit;
use torqsmith_formats::{games::read::{self, Look, Shown}, glam::Mat4, texture::Image};
use std::{collections::BTreeMap, path::{Path, PathBuf}, sync::Arc};

pub const ENDS: [&str; 5] = ["dae", "pim", "p3d", "smd", "json"];

/// Files of the mod around a model, not too many
fn around(path: &Path) -> Vec<PathBuf> {
    // The folder of the mod: a few steps up, but never a whole home or drive.
    let known = ["materials", "vehicles", "addons", "textures", "models", "data", "manifest.json", "manifest.sii"];
    let near = path.parent().unwrap_or(path);
    let top = near.ancestors().take(5).filter(|a| known.iter().any(|k| a.join(k).exists())).last().unwrap_or(near);
    let (mut out, mut folders) = (Vec::new(), vec![(near.to_owned(), 0), (top.to_owned(), 0)]);
    while let Some((folder, depth)) = folders.pop() {
        for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() && depth < 6 => folders.push((e.path(), depth + 1)),
                Ok(t) if t.is_file() => out.push(e.path()),
                _ => {}
            }
            if out.len() > 20_000 {
                return out;
            }
        }
    }
    out
}

fn stem(text: &str) -> String {
    let name = text.rsplit(['/', '\\']).next().unwrap_or(text);
    name.rsplit_once('.').map_or(name, |n| n.0).to_lowercase()
}

pub fn open_picture(path: &Path) -> Option<Image> {
    let data = std::fs::read(path).ok()?;
    match path.extension()?.to_string_lossy().to_lowercase().as_str() {
        "paa" => read::paa(&data).ok(),
        "vtf" => read::vtf(&data).ok(),
        "png" | "dds" | "tga" | "jpg" | "jpeg" | "bmp" => super::ac::picture(&kit::file_name(path), &data),
        _ => None,
    }
}

pub fn read(path: &Path) -> Result<Car, String> {
    let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let fail = |e: torqsmith_formats::Error| format!("{}: {e}", kit::file_name(path));
    let text = || String::from_utf8_lossy(&data).into_owned();
    let is = |e: &str| kit::has_extension(path, e);
    let files = around(path);
    let mut shown: Shown = if is("dae") {
        read::dae(&data).map_err(fail)?
    } else if is("pim") {
        let pit = std::fs::read(path.with_extension("pit")).ok().map(|d| String::from_utf8_lossy(&d).into_owned());
        read::pim(&text(), pit.as_deref()).map_err(fail)?
    } else if is("p3d") {
        read::p3d(&data).map_err(fail)?
    } else if is("smd") {
        read::smd(&text()).map_err(fail)?
    } else {
        read::bedrock(&text()).map_err(fail)?
    };
    if is("dae") {
        for file in files.iter().filter(|f| kit::file_name(f).to_lowercase().ends_with("materials.json")) {
            shown.looks.extend(read::beam_materials(&std::fs::read_to_string(file).unwrap_or_default()));
        }
        // The first color of a configuration
        let paint = files.iter().filter(|f| kit::has_extension(f, "pc")).find_map(|f| {
            let v: serde_json::Value = serde_json::from_slice(&std::fs::read(f).ok()?).ok()?;
            let c = v["paints"][0]["baseColor"].as_array()?.iter().map(|c| c.as_f64().unwrap_or(1.0) as f32).collect::<Vec<_>>();
            (c.len() >= 3).then(|| [c[0], c[1], c[2], 1.0])
        });
        shown.looks.values_mut().filter(|l| l.paint).for_each(|l| l.color = paint.or(l.color));
    }
    let mut car = Car { title: kit::file_name(path), path: path.into(), notes: std::mem::take(&mut shown.notes), ..Car::default() };
    let mut numbers: BTreeMap<String, usize> = BTreeMap::new();
    let mut missing = 0;
    for (name, material, geometry) in shown.parts {
        let number = *numbers.entry(material.clone()).or_insert_with(|| {
            let look = shown.looks.get(&material).cloned().unwrap_or_else(|| Look { color: None, texture: Some(material.clone()), paint: false });
            let texture = look.texture.as_ref().map(|t| stem(t)).and_then(|want| {
                if car.pictures.contains_key(&want) {
                    return Some(want);
                }
                let found = files.iter().filter(|f| stem(&kit::file_name(f)) == want).find_map(|f| open_picture(f))?;
                car.pictures.insert(want.clone(), Arc::new(found));
                Some(want)
            });
            missing += usize::from(texture.is_none() && look.color.is_none());
            let color = look.color.map_or(if texture.is_some() { [1.0; 4] } else { [0.45, 0.45, 0.47, 1.0] }, |c| c);
            let glass = color[3] < 0.95 || material.to_lowercase().contains("glass");
            let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u8;
            car.surfaces.push(Surface { name: material.clone(), area: if glass { Area::Glass } else { Area::Other }, color: [byte(color[0]), byte(color[1]), byte(color[2])], alpha: if glass { byte(color[3].min(0.6)) } else { 255 }, texture: texture.filter(|_| !glass), finish: Finish::Stock, slot: None });
            car.surfaces.len() - 1
        });
        car.parts.push(Part { wheel: name.to_lowercase().contains("wheel"), name, surface: number, geometry, place: Mat4::IDENTITY, hidden: false });
    }
    if missing > 0 {
        car.notes.push(format!("{missing} materials have no color or picture beside the model"));
    }
    Ok(car)
}

pub fn load(path: &Path) -> Result<crate::loader::Loaded, String> {
    let car = read(path)?;
    let mut loaded = car.design().preview(&car, None);
    loaded.warnings = car.notes;
    Ok(loaded)
}
