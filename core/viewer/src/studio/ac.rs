//! Cars of Assetto Corsa: one KN5 with everything in it. New colors and pictures are written into a copy.

use super::{Area, Car, Design, Game, Part, Surface, patterns::{Finish, tinted}};
use crate::kit;
use torqsmith_formats::{games::{dds_of, kn5::{Kn5, Material}}, glam::Mat4, texture::{Image, Texture}};
use std::{collections::BTreeMap, path::{Path, PathBuf}, sync::Arc};

pub struct Corsa;

/// A picture of a model, whatever form it has
pub fn picture(name: &str, data: &[u8]) -> Option<Image> {
    if data.starts_with(b"DDS ") {
        return Texture::parse(data).and_then(|t| t.decode()).ok();
    }
    let kind = image::ImageFormat::from_path(name).ok();
    let image = kind.and_then(|k| image::load_from_memory_with_format(data, k).ok()).or_else(|| image::load_from_memory(data).ok())?.into_rgba8();
    Some(Image { width: image.width(), height: image.height(), rgba: image.into_raw() })
}

/// The color of a picture that has only one, apart from what compression changes
fn one_color(p: &Image) -> Option<[u8; 3]> {
    let first = p.rgba.first_chunk::<4>()?;
    p.rgba.as_chunks::<4>().0.iter().all(|c| (0..4).all(|i| c[i].abs_diff(first[i]) < 6) && c[3] > 249).then_some([first[0], first[1], first[2]])
}

fn diffuse(m: &Material) -> Option<&String> {
    m.textures.iter().find(|t| t.0 == "txDiffuse").map(|t| &t.2).filter(|t| !t.is_empty())
}

fn area(m: &Material, path: &str) -> Area {
    let words = format!("{path} {} {}", m.name, diffuse(m).map_or("", String::as_str)).to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| words.contains(w));
    if has(&["plate"]) {
        Area::Plate
    } else if has(&["tyre", "tire", "gomma"]) {
        Area::Tires
    } else if has(&["wheel_l", "wheel_r", "rim_", "disc"]) {
        Area::Rims
    } else if has(&["light", "lamp", "fanal"]) {
        Area::Lamps
    } else if has(&["glass", "windscreen", "vetri", "window"]) {
        Area::Glass
    } else if has(&["int_", "interior", "cockpit", "seat", "leather", "steer", "dash", "alcantara", "carpet"]) {
        Area::Interior
    } else if has(&["paint", "carroz", "body_", "skin"]) {
        Area::Body
    } else {
        Area::Other
    }
}

fn open(path: &Path) -> Result<Kn5, String> {
    let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Kn5::read(&data).map_err(|e| format!("{}: {e}", kit::file_name(path)))
}

pub fn read(path: &Path, _extra: &[PathBuf]) -> Result<Car, String> {
    let model = open(path)?;
    let mut car = Car { title: kit::file_name(path), path: path.into(), ..Car::default() };
    for (name, data) in &model.textures {
        match picture(name, data) {
            Some(image) => { car.pictures.insert(name.to_lowercase(), Arc::new(image)); }
            None => car.notes.push(format!("The texture {name} cannot be shown")),
        }
    }
    let mut numbers: BTreeMap<(usize, Area), usize> = BTreeMap::new();
    for (path, mesh) in model.meshes() {
        let Some(m) = model.materials.get(mesh.material) else { continue };
        let area = area(m, &path);
        let number = *numbers.entry((mesh.material, area)).or_insert_with(|| {
            let texture = diffuse(m).map(|t| t.to_lowercase());
            let glass = area == Area::Glass && mesh.transparent;
            let missing = texture.as_ref().is_none_or(|t| !car.pictures.contains_key(t));
            // A picture of one color is that color, or a new paint would mix with the old one.
            let one = texture.as_ref().and_then(|t| car.pictures.get(t)).and_then(|p| one_color(p));
            if let Some(color) = one.filter(|_| !glass) {
                car.surfaces.push(Surface { name: m.name.clone(), area, color, alpha: 255, texture: None, finish: Finish::Stock, slot: None });
                return car.surfaces.len() - 1;
            }
            car.surfaces.push(Surface { name: m.name.clone(), area, color: if glass { [30, 36, 42] } else if missing { [110, 110, 114] } else { [255; 3] }, alpha: if glass { 115 } else { 255 }, texture: texture.filter(|_| !glass), finish: Finish::Stock, slot: None });
            car.surfaces.len() - 1
        });
        car.parts.push(Part { name: path.rsplit('/').next().unwrap_or("").to_owned(), surface: number, geometry: mesh.geometry, place: Mat4::IDENTITY, hidden: !mesh.visible, wheel: path.contains("WHEEL_") });
    }
    Ok(car)
}

fn write(car: &Car, design: &Design, _extra: &[PathBuf], folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut model = open(&car.path)?;
    // Pictures that were exchanged as a whole
    for (name, new) in &design.pictures {
        if let Some(t) = model.textures.iter_mut().find(|t| t.0.eq_ignore_ascii_case(name)) {
            t.1 = dds_of(new).map_err(|e| format!("{name}: {e}"))?;
        }
    }
    // A material gets a texture of its own, so others with the same picture stay as they are.
    for (number, (was, now)) in car.surfaces.iter().zip(&design.surfaces).enumerate().filter(|(_, s)| s.0 != s.1) {
        let Some(m) = model.materials.iter_mut().find(|m| m.name == was.name) else { continue };
        let base = now.finish.picture().or_else(|| now.texture.as_ref().and_then(|t| design.picture(car, t)).map(|p| Image { width: p.width, height: p.height, rgba: p.rgba.clone() })).unwrap_or_else(|| Image { width: 16, height: 16, rgba: vec![255; 1024] });
        let mut image = tinted(&base, now.color);
        if now.area == Area::Glass {
            image.rgba.iter_mut().skip(3).step_by(4).for_each(|a| *a = now.alpha);
        }
        let name = format!("torqsmith_{number}.dds");
        model.textures.retain(|t| t.0 != name);
        model.textures.push((name.clone(), dds_of(&image).map_err(|e| e.to_string())?));
        match m.textures.iter_mut().find(|t| t.0 == "txDiffuse") {
            Some(t) => t.2 = name,
            None => m.textures.push(("txDiffuse".into(), 0, name)),
        }
        if now.finish != was.finish {
            let (metal, rough, coat) = now.finish.shine();
            for (key, value) in [("ksSpecular", (1.0 - rough) * 0.9), ("ksSpecularEXP", 5.0 + (1.0 - rough).powi(2) * 245.0), ("fresnelC", (metal * 0.5 + coat * 0.05).min(0.6)), ("fresnelMaxLevel", (metal * 0.5 + coat * 0.5).min(0.95))] {
                if let Some(p) = m.properties.iter_mut().find(|p| p.name == key) {
                    p.value = value;
                }
            }
        }
    }
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let target = folder.join(kit::file_name(&car.path));
    kit::write_file(&target, &model.write().map_err(|e| e.to_string())?)?;
    Ok(vec![target])
}

impl Game for Corsa {
    fn title(&self) -> &'static str {
        "Assetto Corsa"
    }
    fn hint(&self) -> &'static str {
        "Open the .kn5 of a car. Its textures are inside. Models others protected stay closed."
    }
    fn extensions(&self) -> &'static [&'static str] {
        &["kn5"]
    }
    fn can_reshape(&self) -> bool {
        false
    }
    fn read(&self, path: &Path, extra: &[PathBuf]) -> Result<Car, String> {
        read(path, extra)
    }
    fn write(&self, car: &Car, design: &Design, extra: &[PathBuf], folder: &Path) -> Result<Vec<PathBuf>, String> {
        write(car, design, extra, folder)
    }
}

pub fn load(path: &Path) -> Result<crate::loader::Loaded, String> {
    let car = read(path, &[])?;
    let mut loaded = car.design().preview(&car, None);
    loaded.warnings = car.notes;
    Ok(loaded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use torqsmith_formats::games::{Game as Which, Info};

    #[test]
    fn a_converted_car_can_be_painted() {
        let folder = std::env::temp_dir().join(format!("torqsmith-ac-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let made = Which::AssettoCorsa.car(&crate::car_source::gather(&crate::studio::sa::load(&crate::studio::sa::sample(&folder)).unwrap(), &Default::default()).unwrap(), &Info { id: "box".into(), ..Info::default() }).unwrap();
        let path = folder.join("box.kn5");
        std::fs::write(&path, &made.files.iter().find(|f| f.0.ends_with("/box.kn5")).unwrap().1).unwrap();
        let car = read(&path, &[]).unwrap();
        let list: Vec<_> = car.parts.iter().map(|p| (&p.name, p.wheel)).collect();
        assert!(car.notes.is_empty() && car.parts.iter().filter(|p| p.wheel).count() >= 4, "{:?} {list:?}", car.notes);
        let mut design = car.design();
        let body = car.surfaces.iter().position(|s| s.area == Area::Body).unwrap();
        (design.surfaces[body].color, design.surfaces[body].finish) = ([0, 0, 255], Finish::Matte);
        let out = write(&car, &design, &[], &folder.join("out")).unwrap();
        let again = read(&out[0], &[]).unwrap();
        let c = again.surfaces[body].color;
        assert!(c[2] > 240 && c[0] < 12, "{c:?}");
        assert_eq!(again.parts.len(), car.parts.len());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
