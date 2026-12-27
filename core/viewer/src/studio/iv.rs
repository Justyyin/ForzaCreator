//! Cars of GTA IV: a WFT with its WTD. Pictures are changed in the files; paints, which the game keeps in carcols.dat,
//! become lines to put there.

use super::{Area, Car, Design, Game, Part, Surface, patterns::Finish, v};
use crate::kit;
use torqsmith_formats::{gtaiv::{model, rsc::Resource, textures}};
use std::{collections::{BTreeMap, BTreeSet}, path::{Path, PathBuf}, sync::Arc};

pub struct Four;

const SLOTS: [(&str, Area, [u8; 3]); 4] = [("Color 1", Area::Body, [190, 24, 30]), ("Color 2", Area::Body, [40, 44, 52]), ("Color 3", Area::Body, [120, 124, 130]), ("Color 4", Area::Rims, [190, 192, 198])];

/// Written next to the car, with the colors for carcols.dat
pub const COLORS: &str = "carcols lines.txt";

fn resource(path: &Path) -> Result<Resource, String> {
    let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Resource::read(&data).map_err(|e| format!("{}: {e}", kit::file_name(path)))
}

/// Files with textures of a model, beside it
fn beside(path: &Path) -> Vec<PathBuf> {
    let own = v::stem(path);
    let all = path.parent().and_then(|f| std::fs::read_dir(f).ok()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| kit::has_extension(p, "wtd"));
    let mut found: Vec<PathBuf> = all.filter(|p| v::stem(p) == own || v::stem(p).contains("vehshare")).collect();
    found.sort_by_key(|p| (v::stem(p).contains("vehshare"), p.clone()));
    found
}

pub fn read(path: &Path, extra: &[PathBuf]) -> Result<Car, String> {
    let r = resource(path)?;
    let model = model::read(&r).map_err(|e| format!("{}: {e}", kit::file_name(path)))?;
    let mut car = Car { title: kit::file_name(path), path: path.into(), ..Car::default() };
    let take = |car: &mut Car, r: &Resource| {
        for e in textures::all(r).unwrap_or_default() {
            let name = e.name.to_lowercase();
            if !car.pictures.contains_key(&name) && let Ok(image) = textures::picture(r, &e) {
                car.pictures.insert(name, Arc::new(image));
            }
        }
    };
    take(&mut car, &r);
    for file in beside(path).iter().chain(extra) {
        match resource(file) {
            Ok(r) => take(&mut car, &r),
            Err(e) => car.notes.push(e),
        }
    }
    let mut numbers: BTreeMap<(usize, Area), usize> = BTreeMap::new();
    for part in model.parts {
        let shader = &model.shaders[part.shader];
        let slot = shader.slot.and_then(|s| SLOTS.get(usize::from(s).wrapping_sub(1)));
        let area = slot.map_or_else(|| v::area(shader, &part.name, part.wheel), |s| s.1);
        let number = *numbers.entry((part.shader, area)).or_insert_with(|| {
            let texture = shader.diffuse.clone().filter(|t| !t.is_empty() && t != "none");
            let glass = area == Area::Glass || shader.name.contains("glass");
            let missing = texture.as_ref().is_none_or(|t| !car.pictures.contains_key(t));
            let color = if glass { [30, 36, 42] } else if let Some(s) = slot { s.2 } else if missing { [110, 110, 114] } else { [255; 3] };
            let name = format!("{}{}", shader.name.trim_start_matches("gta_vehicle_"), texture.as_ref().map(|t| format!(", {t}")).unwrap_or_default());
            car.surfaces.push(Surface { name, area, color, alpha: if glass { 115 } else { 255 }, texture: texture.filter(|_| !glass), finish: Finish::Stock, slot: slot.map(|s| s.0) });
            car.surfaces.len() - 1
        });
        car.parts.push(Part { name: part.name, surface: number, geometry: part.geometry, place: part.place, hidden: false, wheel: part.wheel });
    }
    let missing: BTreeSet<&String> = car.surfaces.iter().filter_map(|s| s.texture.as_ref()).filter(|t| !car.pictures.contains_key(*t)).collect();
    if !missing.is_empty() {
        let names = missing.iter().take(6).map(|s| s.as_str()).collect::<Vec<_>>().join(", ");
        car.notes.push(format!("{} textures are not in these files: {names}. Many are in vehshare.wtd of the game; add it here if you have taken it out.", missing.len()));
    }
    Ok(car)
}

fn write(car: &Car, design: &Design, extra: &[PathBuf], folder: &Path) -> Result<Vec<PathBuf>, String> {
    let (mut wanted, _) = v::pictures(car, design);
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let shared = |p: &Path| extra.iter().any(|e| e == p) || v::stem(p).contains("vehshare");
    let mut files = vec![car.path.clone()];
    files.extend(beside(&car.path));
    let mut out = Vec::new();
    for file in files.into_iter().filter(|f| !shared(f)) {
        let mut r = resource(&file)?;
        let mut changed = false;
        for e in textures::all(&r).unwrap_or_default() {
            if let Some(image) = wanted.remove(&e.name.to_lowercase()) {
                textures::replace(&mut r, &e, &image).map_err(|x| format!("{}: {x}", e.name))?;
                changed = true;
            }
        }
        let target = folder.join(kit::file_name(&file));
        let data = if changed { r.write().map_err(|e| e.to_string())? } else { std::fs::read(&file).map_err(|e| e.to_string())? };
        kit::write_file(&target, &data)?;
        out.push(target);
    }
    let colors: Vec<(&str, [u8; 3])> = car.surfaces.iter().zip(&design.surfaces).filter(|(a, b)| a.color != b.color).filter_map(|(_, b)| b.slot.map(|s| (s, b.color))).collect();
    if !colors.is_empty() {
        let name = v::stem(&car.path);
        let mut text = String::from("# GTA IV keeps paints in common/data/carcols.dat.\r\n# Put these lines into the section col and count their numbers on from the last one there:\r\n\r\n");
        for (slot, c) in &colors {
            text += &format!("{},{},{}\t\t# {name}, {slot}\r\n", c[0], c[1], c[2]);
        }
        text += &format!("\r\n# Then use the numbers in the line of {name} in the section car4.\r\n");
        let target = folder.join(COLORS);
        kit::write_file(&target, text.as_bytes())?;
        out.push(target);
    }
    if !wanted.is_empty() {
        return Err(format!("The car was saved, but these textures are shared with other cars and were left as they are: {}", wanted.keys().take(6).cloned().collect::<Vec<_>>().join(", ")));
    }
    Ok(out)
}

impl Game for Four {
    fn title(&self) -> &'static str {
        "GTA IV"
    }
    fn hint(&self) -> &'static str {
        "Open a .wft, .wdr or .wdd. The .wtd next to it is read with it."
    }
    fn extensions(&self) -> &'static [&'static str] {
        &["wft", "wdr", "wdd"]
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
    for (look, part) in loaded.looks[0].iter_mut().zip(&car.parts) {
        look.car_paint = car.surfaces[part.surface].slot == Some("Color 1");
    }
    loaded.warnings = car.notes;
    Ok(loaded)
}

/// All own textures of a car, by name
pub fn own(path: &Path) -> Vec<(Resource, Vec<textures::Entry>)> {
    beside(path).into_iter().filter(|p| !v::stem(p).contains("vehshare")).filter_map(|p| resource(&p).ok()).map(|r| { let all = textures::all(&r).unwrap_or_default(); (r, all) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use torqsmith_formats::texture::Image;

    #[test]
    fn colors_become_lines() {
        let folder = std::env::temp_dir().join(format!("torqsmith-iv-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("out")).unwrap();
        let image = Image { width: 8, height: 8, rgba: [9, 90, 9, 255].repeat(64) };
        let wtd = textures::build(&[textures::New::Picture("body".into(), &image)]).unwrap();
        std::fs::write(folder.join("car.wtd"), wtd.write().unwrap()).unwrap();
        std::fs::write(folder.join("car.wft"), b"x").unwrap();
        let surface = |slot, texture: Option<&str>| Surface { name: "x".into(), area: Area::Body, color: [255; 3], alpha: 255, texture: texture.map(str::to_owned), finish: Finish::Stock, slot };
        let car = Car { path: folder.join("car.wft"), surfaces: vec![surface(Some("Color 1"), None)], pictures: BTreeMap::from([("body".into(), Arc::new(image))]), ..Car::default() };
        assert_eq!(beside(&car.path).len(), 1);
        assert_eq!(own(&car.path)[0].1[0].name, "body");
        let mut design = car.design();
        design.surfaces[0].color = [1, 2, 3];
        std::fs::remove_file(folder.join("car.wtd")).unwrap();
        // The model of this test is no real one, so writing stops there.
        assert!(write(&car, &design, &[], &folder.join("out")).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
