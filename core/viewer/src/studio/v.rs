//! Cars of GTA V as FiveM uses them: a YFT with its YTDs. Pictures are changed in the files; paints, which the game keeps
//! per car and not in the model, become a script.

use torqsmith_formats::{games::{self, drive::{Drive, Lights}}, gtav::auto};
use super::{Area, Car, Design, Game, Part, Surface, patterns::{Finish, tinted}};
use crate::kit;
use torqsmith_formats::{
    gtav::{fivem::{self, PaintKind}, model::{Model, Shader}, rsc::Resource, textures},
    texture::Image,
};
use std::{collections::{BTreeMap, BTreeSet}, path::{Path, PathBuf}, sync::Arc};

pub struct FiveM;

const SLOTS: [(u8, &str, Area, [u8; 3]); 5] = [
    (1, "Color 1", Area::Body, [190, 24, 30]),
    (2, "Color 2", Area::Body, [40, 44, 52]),
    (4, "Rim color", Area::Rims, [190, 192, 198]),
    (6, "Trim color", Area::Interior, [60, 56, 54]),
    (7, "Dashboard color", Area::Interior, [90, 90, 96]),
];

/// Written next to the car; the FiveM page takes it into a resource.
pub const SCRIPT: &str = "paintjob.lua";

fn resource(path: &Path) -> Result<Resource, String> {
    let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Resource::read(&data).map_err(|e| format!("{}: {e}", kit::file_name(path)))
}

pub(super) fn stem(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase()
}

/// Files with textures of a model, beside it
fn beside(path: &Path) -> Vec<PathBuf> {
    let own = stem(path);
    let own = own.strip_suffix("_hi").unwrap_or(&own).to_owned();
    let all = path.parent().and_then(|f| std::fs::read_dir(f).ok()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| kit::has_extension(p, "ytd"));
    // Clothes: jbib_000_u.ydd wears jbib_diff_000_a_uni.ytd
    let clothes = own.rsplit_once('^').map_or(own.as_str(), |s| s.1).split_once('_').map(|(kind, rest)| (kind.to_owned(), rest.split('_').next().unwrap_or("").to_owned()));
    let mut found: Vec<PathBuf> = all
        .filter(|p| {
            let s = stem(p);
            s == own || s == format!("{own}+hi") || s.contains("vehshare") || kit::has_extension(path, "ydd") && clothes.as_ref().is_some_and(|(kind, number)| s.contains(&format!("{kind}_diff_{number}_")))
        })
        .collect();
    found.sort_by_key(|p| (stem(p).contains("vehshare"), !stem(p).ends_with("+hi"), p.clone()));
    found
}

pub(super) fn area(shader: &Shader, part: &str, wheel: bool) -> Area {
    let part = part.to_lowercase();
    let text = shader.diffuse.as_deref().unwrap_or("");
    let is = |words: &[&str]| words.iter().any(|w| shader.name.contains(w));
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    if let Some(slot) = shader.slot.and_then(|s| SLOTS.iter().find(|x| x.0 == s)) {
        slot.2
    } else if is(&["licenseplate"]) || has(&["plate"]) && !has(&["badplate"]) {
        Area::Plate
    } else if is(&["tire"]) && has(&["tire", "tyre"]) {
        Area::Tires
    } else if wheel {
        Area::Rims
    } else if is(&["lightsemissive"]) || part.contains("light") && !part.contains("interior") || has(&["light", "lamp"]) {
        Area::Lamps
    } else if is(&["vehglass", "glass"]) {
        Area::Glass
    } else if is(&["interior", "dash"]) || has(&["interior", "leather", "seat", "alcantara", "carpet", "dash", "gauge"]) || part.contains("steering") || part.contains("seat") {
        Area::Interior
    } else if is(&["paint"]) {
        Area::Body
    } else {
        Area::Other
    }
}

/// The finer model beside the one that was opened, as the game draws it up close
fn finest(path: &Path) -> PathBuf {
    let fine = path.with_file_name(format!("{}_hi.yft", path.file_stem().unwrap_or_default().to_string_lossy()));
    if kit::has_extension(path, "yft") && fine.is_file() { fine } else { path.into() }
}

pub fn read(path: &Path, extra: &[PathBuf]) -> Result<Car, String> {
    let r = resource(&finest(path))?;
    let model = Model::read(&r).map_err(|e| format!("{}: {e}", kit::file_name(path)))?;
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
        let area = area(shader, &part.name, part.wheel);
        let number = *numbers.entry((part.shader, area)).or_insert_with(|| {
            let slot = shader.slot.and_then(|s| SLOTS.iter().find(|x| x.0 == s));
            let texture = shader.diffuse.clone().filter(|t| !t.is_empty() && t != "none" && t != "givemechecker");
            let color = slot.map_or_else(|| shader.color.map_or([255; 3], |c| c.map(|v| (v * 255.0) as u8)), |s| s.3);
            let name = format!("{}{}", shader.name.trim_start_matches("vehicle_"), texture.as_ref().map(|t| format!(", {t}")).unwrap_or_default());
            let glass = area == Area::Glass || shader.name.contains("vehglass");
            let missing = texture.is_none() || texture.as_ref().is_some_and(|t| !car.pictures.contains_key(t));
            let color = if glass { [30, 36, 42] } else if slot.is_none() && missing { [110, 110, 114] } else { color };
            car.surfaces.push(Surface { name, area, color, alpha: if glass { 115 } else { 255 }, texture: texture.filter(|_| !glass), finish: Finish::Stock, slot: slot.map(|s| s.1) });
            car.surfaces.len() - 1
        });
        car.parts.push(Part { name: part.name, surface: number, geometry: part.geometry, place: part.place, hidden: false, wheel: part.wheel });
    }
    let missing: BTreeSet<&String> = car.surfaces.iter().filter_map(|s| s.texture.as_ref()).filter(|t| !car.pictures.contains_key(*t)).collect();
    if !missing.is_empty() {
        let names = missing.iter().take(6).map(|s| s.as_str()).collect::<Vec<_>>().join(", ");
        car.notes.push(format!("{} textures are not in these files: {names}. Many are in vehshare.ytd of the game; add it here if you have taken it out.", missing.len()));
    }
    Ok(car)
}

/// Pictures that change, by the name of the texture
pub(super) fn pictures(car: &Car, design: &Design) -> (BTreeMap<String, Image>, Vec<String>) {
    let mut out: BTreeMap<String, Image> = design.pictures.iter().filter(|p| car.pictures.contains_key(p.0)).map(|(n, p)| (n.clone(), Image { width: p.width, height: p.height, rgba: p.rgba.clone() })).collect();
    let mut left = Vec::new();
    for (was, now) in car.surfaces.iter().zip(&design.surfaces).filter(|s| s.0 != s.1 && s.0.slot.is_none() && s.0.area != Area::Glass) {
        let Some(texture) = was.texture.as_ref().filter(|t| car.pictures.contains_key(*t)) else {
            left.push(was.name.clone());
            continue;
        };
        let new = now.texture.as_ref().filter(|t| *t != texture).and_then(|t| design.pictures.get(t));
        let base = match (new, now.finish.picture()) {
            (Some(p), _) => Image { width: p.width, height: p.height, rgba: p.rgba.clone() },
            (None, Some(p)) => p,
            _ => {
                let p = design.picture(car, texture).expect("checked");
                Image { width: p.width, height: p.height, rgba: p.rgba.clone() }
            }
        };
        out.insert(texture.clone(), tinted(&base, now.color));
    }
    (out, left)
}

fn kind(finish: Finish) -> PaintKind {
    match finish {
        Finish::Matte | Finish::Rubber | Finish::Alcantara | Finish::Camouflage(_) => PaintKind::Matte,
        Finish::Metallic => PaintKind::Metallic,
        Finish::Pearl => PaintKind::Pearl,
        Finish::Chrome => PaintKind::Chrome,
        Finish::Brushed => PaintKind::Metal,
        _ => PaintKind::Normal,
    }
}

/// What a script has to set for this design
pub fn game_look(car: &Car, design: &Design) -> fivem::Look {
    let changed = |slot: &str| car.surfaces.iter().zip(&design.surfaces).find(|(was, now)| was.slot == Some(slot) && was != now).map(|s| s.1);
    let glass = car.surfaces.iter().zip(&design.surfaces).find(|(was, now)| was.area == Area::Glass && was != now).map(|s| s.1);
    let lamp = car.surfaces.iter().zip(&design.surfaces).find(|(was, now)| was.area == Area::Lamps && was.color != now.color).map(|s| s.1.color);
    fivem::Look {
        first: changed("Color 1").map(|s| (s.color, kind(s.finish))),
        second: changed("Color 2").map(|s| (s.color, kind(s.finish))),
        rims: changed("Rim color").map(|s| s.color),
        trim: changed("Trim color").map(|s| s.color),
        dashboard: changed("Dashboard color").map(|s| s.color),
        headlights: lamp.or_else(|| (design.drive.lights.head != Lights::default().head).then_some(design.drive.lights.head)),
        neon: design.drive.lights.neon.map(|n| (n, design.drive.lights.changing)),
        windows: glass.map(|g| match g.alpha { 0..=130 => 0, 131..=180 => 3, 181..=225 => 2, _ => 1 }),
        plate: None,
    }
}

pub fn write(car: &Car, design: &Design, extra: &[PathBuf], folder: &Path) -> Result<Vec<PathBuf>, String> {
    let (mut wanted, _) = pictures(car, design);
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    let fine = finest(&car.path);
    let mut files = vec![car.path.clone()];
    if fine != car.path {
        files.push(fine);
    }
    let shared = |p: &Path| extra.iter().any(|e| e == p) || stem(p).contains("vehshare");
    files.extend(beside(&car.path));
    files.extend(extra.iter().filter(|e| !files.contains(e)).cloned().collect::<Vec<_>>());
    let mut done = BTreeSet::new();
    for file in files {
        let mut r = resource(&file)?;
        let mut changed = false;
        for e in textures::all(&r).unwrap_or_default() {
            let name = e.name.to_lowercase();
            // Textures all cars share are not written into a copy; that would change every car.
            if let Some(image) = wanted.get(&name).filter(|_| !shared(&file)) {
                textures::replace(&mut r, &e, image).map_err(|x| format!("{name}: {x}"))?;
                changed = true;
                done.insert(name);
            }
        }
        if changed || !shared(&file) {
            let target = folder.join(kit::file_name(&file));
            let data = if changed { r.write().map_err(|e| e.to_string())? } else { std::fs::read(&file).map_err(|e| e.to_string())? };
            kit::write_file(&target, &data)?;
            out.push(target);
        }
    }
    wanted.retain(|n, _| !done.contains(n));
    let look = game_look(car, design);
    if look != fivem::Look::default() {
        let name = stem(&car.path);
        let target = folder.join(SCRIPT);
        kit::write_file(&target, fivem::paint_script(name.strip_suffix("_hi").unwrap_or(&name), &look).as_bytes())?;
        out.push(target);
    }
    if design.drive != Drive::default() {
        let model = stem(&car.path).trim_end_matches("_hi").to_owned();
        let guess = games::Guess { drive: design.drive.clone(), ..games::guess(&torqsmith_formats::car::Car { radius: 0.35, ..Default::default() }) };
        if let Some((name, data)) = auto::metas(&model, &model, &guess).into_iter().find(|f| f.0.ends_with("handling.meta")) {
            let target = folder.join(kit::file_name(Path::new(&name)));
            kit::write_file(&target, &data)?;
            out.push(target);
        }
    }
    if !wanted.is_empty() {
        let names = wanted.keys().take(6).cloned().collect::<Vec<_>>().join(", ");
        return Err(format!("The car was saved, but these textures are shared with other cars and were left as they are: {names}"));
    }
    Ok(out)
}

impl Game for FiveM {
    fn title(&self) -> &'static str {
        "GTA V and FiveM"
    }
    fn hint(&self) -> &'static str {
        "Open a .yft, .ydr or .ydd. The .ytd files next to it are read with it."
    }
    fn extensions(&self) -> &'static [&'static str] {
        &["yft", "ydr", "ydd"]
    }
    fn can_reshape(&self) -> bool {
        false
    }
    fn drives(&self) -> &'static str {
        "Headlights and neon are set by the script beside the car, and handling.meta gets the values. The sound of the engine is chosen in vehicles.meta."
    }
    fn read(&self, path: &Path, extra: &[PathBuf]) -> Result<Car, String> {
        read(path, extra)
    }
    fn write(&self, car: &Car, design: &Design, extra: &[PathBuf], folder: &Path) -> Result<Vec<PathBuf>, String> {
        write(car, design, extra, folder)
    }
}

/// A model for the 3D viewer
pub fn load(path: &Path) -> Result<crate::loader::Loaded, String> {
    let car = read(path, &[])?;
    let mut loaded = car.design().preview(&car, None);
    for (look, part) in loaded.looks[0].iter_mut().zip(&car.parts) {
        look.car_paint = car.surfaces[part.surface].slot == Some("Color 1");
    }
    loaded.warnings = car.notes;
    Ok(loaded)
}

/// Textures a car brings, without those all cars share
pub fn own(path: &Path) -> Vec<(Resource, Vec<textures::Entry>)> {
    let mut seen = BTreeSet::new();
    beside(path).into_iter().filter(|p| !stem(p).contains("vehshare")).filter_map(|p| resource(&p).ok()).map(|r| { let mut all = textures::all(&r).unwrap_or_default(); all.retain(|e| seen.insert(e.name.to_lowercase())); (r, all) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_and_finishes_become_a_script() {
        let surface = |slot, area, texture: Option<&str>| Surface { name: "x".into(), area, color: [255; 3], alpha: 255, texture: texture.map(str::to_owned), finish: Finish::Stock, slot };
        let white = Arc::new(Image { width: 4, height: 4, rgba: vec![255; 64] });
        let car = Car { surfaces: vec![surface(Some("Color 1"), Area::Body, None), surface(None, Area::Interior, Some("seat")), surface(None, Area::Other, None)], pictures: BTreeMap::from([("seat".into(), white)]), ..Car::default() };
        let mut design = car.design();
        assert_eq!(game_look(&car, &design), fivem::Look::default());
        (design.surfaces[0].color, design.surfaces[0].finish) = ([1, 2, 3], Finish::Matte);
        design.surfaces[1].color = [255, 0, 0];
        design.surfaces[2].color = [9; 3];
        assert_eq!(game_look(&car, &design).first, Some(([1, 2, 3], PaintKind::Matte)));
        let (made, left) = pictures(&car, &design);
        assert_eq!((made["seat"].rgba[..4].to_vec(), left.len()), (vec![255, 0, 0, 255], 1));
    }

    #[test]
    fn shaders_tell_the_area() {
        let of = |name: &str, texture: &str, slot, part: &str, wheel| area(&Shader { name: name.into(), diffuse: Some(texture.into()), slot, ..Shader::default() }, part, wheel);
        assert_eq!(of("vehicle_paint3", "body", Some(1), "bodyshell", false), Area::Body);
        assert_eq!(of("vehicle_vehglass", "glass", None, "windscreen", false), Area::Glass);
        assert_eq!(of("vehicle_lightsemissive", "x", None, "headlight_l", false), Area::Lamps);
        assert_eq!(of("vehicle_tire", "tire_wall", None, "wheel_lf", true), Area::Tires);
        assert_eq!(of("vehicle_mesh", "spokes", None, "wheel_lf", true), Area::Rims);
        assert_eq!(of("vehicle_licenseplate", "", None, "bodyshell", false), Area::Plate);
        assert_eq!(of("vehicle_interior", "", None, "bodyshell", false), Area::Interior);
    }
}
