//! The studio for every game a car can be made for: open any car, paint it, put pictures, wheels and lights on it,
//! set how it drives, and get the finished mod.

use super::{Area, Car, Design, Extra, Game, Part, Surface, livery, patterns::{Finish, tinted}, wheel};
use crate::{auto_car::{self, Target}, car_source::{self, Order}, kit, loader};
use torqsmith_formats::{
    car::{self as plain, Kind, Paint, Piece, WHEELS, bounds},
    games::{self, Game as Goal, Info, drive::Drive},
    geometry::Geometry,
    glam::{Mat3, Mat4, Vec3},
    gtav::textures::scaled,
    texture::Image,
};
use std::{collections::BTreeMap, path::{Path, PathBuf}, sync::Arc};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Any {
    Game(Goal),
    Gta(Target),
}

const CARS: &[&str] = &["zip", "carbin", "modelbin", "glb", "gltf", "fbx", "obj", "dff", "yft", "wft", "kn5", "dae", "pim", "p3d", "smd"];
const PARTS: [&str; 13] = ["chassis", "door_lf", "door_rf", "door_lr", "door_rr", "bonnet", "boot", "bump_front", "bump_rear", "windscreen", "wing_lf", "wing_rf", "steer"];

fn area(kind: Kind, name: &str, wheel: bool) -> Area {
    let name = name.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| name.contains(w));
    match kind {
        Kind::Paint | Kind::Coat => Area::Body,
        Kind::Glass => Area::Glass,
        Kind::Lamp => Area::Lamps,
        Kind::Rubber if wheel || has(&["tire", "tyre"]) => Area::Tires,
        _ if wheel => Area::Rims,
        _ if has(&["plate"]) => Area::Plate,
        _ if has(&["interior", "seat", "leather", "dash", "steer", "alcantara", "carpet", "cockpit", "cabin", "gauge", "suede"]) => Area::Interior,
        _ => Area::Other,
    }
}

/// A converted car as the studio shows it
pub fn from(car: &plain::Car, path: &Path) -> Car {
    let mut out = Car { title: kit::file_name(path), path: path.into(), notes: car.notes.clone(), ..Car::default() };
    out.pictures = car.pictures.iter().map(|(n, p)| (n.clone(), Arc::new(Image { width: p.width, height: p.height, rgba: p.rgba.clone() }))).collect();
    let mut numbers: BTreeMap<(usize, bool), usize> = BTreeMap::new();
    for ((part, paint), mut geometry) in car.meshes() {
        let number = WHEELS.iter().position(|w| *w == part);
        let wheel = number.is_some();
        // A wheel lies around its place, and its face points away from the car.
        let place = number.map_or(Mat4::IDENTITY, |w| Mat4::from_translation(car.places[w]) * if w % 2 == 0 { Mat4::from_rotation_y(std::f32::consts::PI) } else { Mat4::IDENTITY });
        if wheel {
            let (back, turn) = (place.inverse(), Mat3::from_mat4(place).transpose());
            geometry.positions.iter_mut().for_each(|p| *p = back.transform_point3(*p));
            geometry.normals.iter_mut().for_each(|n| *n = turn * *n);
        }
        let number = *numbers.entry((paint, wheel)).or_insert_with(|| {
            let p = &car.paints[paint];
            out.surfaces.push(Surface { name: p.name.clone(), area: area(p.kind, &p.name, wheel), color: if p.picture.is_some() && p.kind != Kind::Paint { [255; 3] } else { p.color }, alpha: p.alpha, texture: p.picture.clone().filter(|_| !matches!(p.kind, Kind::Paint | Kind::Glass)), finish: Finish::Stock, slot: None });
            out.kinds.push(p.kind);
            out.surfaces.len() - 1
        });
        out.parts.push(Part { name: part.to_owned(), surface: number, geometry, place, hidden: false, wheel });
    }
    out
}

fn copy(p: &Image) -> Image {
    Image { width: p.width, height: p.height, rgba: p.rgba.clone() }
}

/// Games need sides of 4, 8, 16 and so on.
fn even(p: Image) -> Image {
    let side = |v: u32| v.max(4).next_power_of_two().min(4096);
    let (w, h) = (side(p.width), side(p.height));
    if (w, h) == (p.width, p.height) { p } else { scaled(&p, w, h) }
}

/// The designed car in the form all converters start from
pub fn to(car: &Car, design: &Design) -> plain::Car {
    let mut out = plain::Car { title: design.info.title.clone(), notes: car.notes.clone(), drive: Some(design.drive.clone()), ..plain::Car::default() };
    let of = |out: &mut plain::Car, s: &Surface, kind: Kind, pictures: &dyn Fn(&str) -> Option<Arc<Image>>| {
        let kind = match s.finish {
            Finish::Chrome => Kind::Chrome,
            Finish::Metallic | Finish::Brushed if s.area != Area::Body => Kind::Metal,
            Finish::Rubber => Kind::Rubber,
            _ => kind,
        };
        let picture = s.finish.picture().map(Arc::new).or_else(|| s.texture.as_ref().and_then(|t| pictures(t)));
        // A pattern on the body is a picture under lacquer; the plain color stays the one the game can change.
        let kind = if kind == Kind::Paint && picture.is_some() { Kind::Coat } else { kind };
        let name = picture.filter(|_| kind != Kind::Glass).map(|p| {
            let source = s.finish.picture_name().or_else(|| s.texture.clone()).unwrap_or_default();
            let name = if s.color == [255; 3] { source } else { format!("{source}_{:02x}{:02x}{:02x}", s.color[0], s.color[1], s.color[2]) };
            out.pictures.entry(name.clone()).or_insert_with(|| even(if s.color == [255; 3] { copy(&p) } else { tinted(&p, s.color) }));
            name
        });
        let base: String = s.name.clone();
        let free = (0..).map(|n| if n == 0 { base.clone() } else { format!("{base}_{n}") }).find(|n| !out.paints.iter().any(|p| p.name == *n)).expect("endless");
        out.paints.push(Paint { name: free, color: if name.is_some() { [255; 3] } else { s.color }, alpha: s.alpha, picture: name, kind });
        out.paints.len() - 1
    };
    let own = |name: &str| design.picture(car, name).cloned();
    let paints: Vec<usize> = design.surfaces.iter().enumerate().map(|(i, s)| of(&mut out, s, car.kinds.get(i).copied().unwrap_or_default(), &own)).collect();
    let box_ = car.bounds();
    let coat = design.livery(car, 1).map(|p| {
        out.pictures.insert(livery::PICTURE.into(), p);
        out.paints.push(Paint { name: "livery".into(), color: [255; 3], alpha: 255, picture: Some(livery::PICTURE.into()), kind: Kind::Coat });
        out.paints.len() - 1
    });
    let mut wheels = Vec::new();
    for part in car.parts.iter().filter(|p| !p.hidden && !(p.wheel && design.wheel.is_some())) {
        let laid = coat.filter(|_| car.wears_livery(part));
        let mut g = if laid.is_some() { livery::unwrap(&part.geometry, part.place, box_) } else { part.geometry.clone() };
        let turn = Mat3::from_mat4(part.place).inverse().transpose();
        g.positions.iter_mut().for_each(|p| *p = part.place.transform_point3(*p));
        g.normals.iter_mut().for_each(|n| *n = (turn * *n).normalize_or_zero());
        if part.wheel {
            wheels.push(bounds(g.positions.iter()));
        }
        let name = PARTS.iter().find(|n| **n == part.name).copied().unwrap_or("chassis");
        out.pieces.push(Piece { part: if part.wheel { "wheel" } else { name }, wheel: 0, geometry: g, paint: laid.unwrap_or(paints[part.surface]) });
    }
    if let Some(new) = &design.wheel {
        let find = |name: &str| new.pictures.get(name).cloned();
        let paints: Vec<usize> = new.surfaces.iter().map(|s| of(&mut out, s, if s.area == Area::Tires { Kind::Rubber } else { Kind::Metal }, &find)).collect();
        for (place, size) in wheel::places(car) {
            let turn = Mat3::from_mat4(place).inverse().transpose();
            let mut all = (Vec3::MAX, Vec3::MIN);
            for (mut g, number) in new.fitted(size) {
                g.positions.iter_mut().for_each(|p| *p = place.transform_point3(*p));
                g.normals.iter_mut().for_each(|n| *n = (turn * *n).normalize_or_zero());
                let b = bounds(g.positions.iter());
                all = (all.0.min(b.0), all.1.max(b.1));
                out.pieces.push(Piece { part: "wheel", wheel: 0, geometry: Geometry { name: String::new(), material: String::new(), ..g }, paint: paints[number] });
            }
            wheels.push(all);
        }
    }
    car_source::settle(&mut out, wheels);
    out
}

impl Any {
    fn most(self) -> usize {
        match self {
            Self::Game(g) => car_source::most(g),
            Self::Gta(Target::Five) => 150_000,
            Self::Gta(Target::Four) => 60_000,
        }
    }
}

/// The model among the files of a mod, to look at
fn first(files: &mut [PathBuf]) {
    for end in [".kn5", ".dae", ".pim", ".smd", ".p3d", ".yft", ".wft", ".geo.json", ".glb"] {
        if let Some(i) = files.iter().position(|f| { let n = kit::file_name(f).to_lowercase(); n.ends_with(end) && n != "collider.kn5" && !n.ends_with("_hi.yft") }) {
            return files.swap(0, i);
        }
    }
}

impl Game for Any {
    fn title(&self) -> &'static str {
        match self {
            Self::Game(g) => g.about().title,
            Self::Gta(Target::Five) => "GTA 5 and FiveM",
            Self::Gta(Target::Four) => "GTA 4",
        }
    }
    fn hint(&self) -> &'static str {
        "Open any car: a car ZIP or .carbin of Forza, a .glb, .fbx or .obj, or a model of another game."
    }
    fn extensions(&self) -> &'static [&'static str] {
        CARS
    }
    fn can_reshape(&self) -> bool {
        true
    }
    fn extra(&self) -> Extra {
        match self {
            Self::Gta(t) => Extra { name: "Base car", hint: "A car of the game with its textures beside it. It gives skeleton, collision, doors, lamps and damage", ends: if *t == Target::Five { &["yft"] } else { &["wft"] } },
            Self::Game(_) => Extra { name: "", hint: "", ends: &[] },
        }
    }
    fn makes_mods(&self) -> bool {
        true
    }
    fn moves(&self) -> bool {
        !matches!(self, Self::Game(Goal::Truck | Goal::DayZ | Goal::AcRally))
    }
    fn drives(&self) -> &'static str {
        match self {
            Self::Game(g) => drives(*g),
            Self::Gta(Target::Five) => "Handling with damage, the sound of a fitting engine, headlight color and neon are written into the resource. Skeleton, doors, dents, exhaust and smoke come from the base car.",
            Self::Gta(Target::Four) => "The handling is written as a line for handling.dat; choose that file of your game below. Doors, dents, sound and smoke come from the base car. The game has no neon.",
        }
    }
    fn read(&self, path: &Path, _extra: &[PathBuf]) -> Result<Car, String> {
        let loaded = loader::load(path, &|_| {}).map_err(|e| e.to_string())?;
        Ok(from(&car_source::gather(&loaded, &Order { most: self.most(), ..Order::default() })?, path))
    }
    fn write(&self, car: &Car, design: &Design, extra: &[PathBuf], folder: &Path) -> Result<Vec<PathBuf>, String> {
        let (made, info) = (to(car, design), &design.info);
        info.check().map_err(|e| e.to_string())?;
        let mut files = match self {
            Self::Game(g) => {
                let made = g.car(&made, info).map_err(|e| e.to_string())?;
                let root = folder.join(&info.id);
                let mut out = Vec::new();
                for (name, data) in &made.files {
                    let target = root.join(name);
                    std::fs::create_dir_all(target.parent().unwrap_or(&root)).map_err(|e| e.to_string())?;
                    kit::write_file(&target, data)?;
                    out.push(target);
                }
                let (end, data) = g.pack(&made.files, info).map_err(|e| e.to_string())?;
                kit::write_file(&folder.join(format!("{}.{end}", info.id)), &data)?;
                out
            }
            Self::Gta(t) => {
                let base = extra.iter().find(|e| self.extra().ends.iter().any(|x| kit::has_extension(e, x))).ok_or("Choose a car of the game with Base car first. It gives skeleton, collision and damage")?;
                auto_car::build(*t, made, base, &info.id, &info.title, folder)?
            }
        };
        first(&mut files);
        Ok(files)
    }
}

/// What a game takes over of the values
pub fn drives(g: Goal) -> &'static str {
    match g {
        Goal::AssettoCorsa | Goal::AcEvo => "Engine, gears, suspension, tires, brakes, damage, exhaust flames, headlights and neon are written. The game plays packed sound banks only: take a car of the game below, and its engine sound comes along.",
        Goal::AcRally => "",
        Goal::BeamNg => "Engine, gears, drive, brakes, grip, damage, engine sound, smoke, headlights and neon are written.",
        Goal::Truck => "The model of a car stands still in this game. Engines, gearboxes and their sound for trucks are among the templates.",
        Goal::Minecraft => "For Bedrock: speed, health, engine sound with three ranges and smoke. The game has no gears, neon or dents.",
        Goal::GarrysMod => "Weight, engine, gears, grip, damage, engine sound with a rev counter, smoke, headlights and neon are written.",
        Goal::Arma => "Engine, gears, brakes, grip, damage of every part, engine sound, smoke, headlights and neon are written.",
        Goal::DayZ => "The car is an object that stands still. Paint and livery are written; it has no engine, sound or smoke.",
        Goal::Cyberpunk => "Weight, grip, steering, gears and speed are written as records. Damage, sound, smoke and lights come from the car it is based on.",
    }
}

/// Weight from the size, before the user sets one
pub fn usual(car: &Car) -> Drive {
    let (mut a, mut b) = (Vec3::MAX, Vec3::MIN);
    for part in car.parts.iter().filter(|p| !p.hidden) {
        for p in &part.geometry.positions {
            let p = part.place.transform_point3(*p);
            (a, b) = (a.min(p), b.max(p));
        }
    }
    Drive { mass: games::weight(&plain::Car { low: a, high: b, ..plain::Car::default() }), ..Drive::default() }
}

/// Name for folders and files, and one for players
pub fn names(path: &Path) -> Info {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let id: String = stem.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let id = id.trim_matches('_').trim_start_matches(|c: char| !c.is_ascii_lowercase()).chars().take(24).collect::<String>();
    Info { id: if id.is_empty() { "my_car".into() } else { id }, title: stem.replace('_', " ").replace(['"', '\\', '{', '}'], ""), ..Info::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use livery::Layer;

    #[test]
    fn every_game_gets_the_design() {
        let folder = std::env::temp_dir().join(format!("torqsmith-any-{}", std::process::id()));
        let path = super::super::sa::sample(&folder);
        let picture = Arc::new(Image { width: 2, height: 2, rgba: [255, 0, 0, 255].repeat(4) });
        for goal in Goal::ALL.into_iter().filter(|g| *g != Goal::AcRally) {
            let game = Any::Game(goal);
            let car = game.read(&path, &[]).unwrap();
            let mut design = car.design();
            (design.info, design.drive) = (names(&path), usual(&car));
            assert!(car.surfaces.iter().any(|s| s.area == Area::Body), "{goal:?}");
            design.layers.push(Layer { name: "a".into(), picture: picture.clone(), side: 0, at: [0.5; 2], size: 0.8, turn: 0.0, mirror: false, strength: 1.0 });
            design.drive.lights.neon = Some([0, 80, 255]);
            let whole = to(&car, &design);
            assert_eq!(whole.triangles(), car.parts.iter().map(|p| p.geometry.indices.len() / 3).sum::<usize>());
            assert!(whole.pieces.iter().any(|p| whole.paints[p.paint].picture.as_deref() == Some(livery::PICTURE)));
            let files = game.write(&car, &design, &[], &folder.join(format!("{goal:?}"))).unwrap_or_else(|e| panic!("{goal:?}: {e}"));
            assert!(files[0].is_file() && files.len() > 4, "{goal:?}");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn gta_gets_lights_and_values() {
        let folder = std::env::temp_dir().join(format!("torqsmith-any-gta-{}", std::process::id()));
        let path = super::super::sa::sample(&folder);
        std::fs::write(folder.join("base.yft"), include_bytes!("../../../formats/tests/data/base.yft")).unwrap();
        std::fs::write(folder.join("base.wft"), include_bytes!("../../../formats/tests/data/base.wft")).unwrap();
        let text = |p: PathBuf| String::from_utf8(std::fs::read(&p).unwrap_or_else(|e| panic!("{p:?} {e}"))).unwrap();
        for (target, base) in [(Target::Five, "base.yft"), (Target::Four, "base.wft")] {
            let game = Any::Gta(target);
            let car = game.read(&path, &[]).unwrap();
            let mut design = car.design();
            (design.info, design.drive) = (Info { id: "newcar".into(), title: "New".into(), ..Info::default() }, Drive { mass: 1717.0, ..usual(&car) });
            design.drive.lights.neon = Some([1, 2, 3]);
            assert!(game.write(&car, &design, &[], &folder).is_err());
            let files = game.write(&car, &design, &[folder.join(base)], &folder.join(base.replace('.', "_"))).unwrap();
            assert!(files[0].is_file());
        }
        let made = folder.join("base_yft/newcar");
        assert!(text(made.join("lights.lua")).contains("NeonLightsColour(vehicle, 1, 2, 3)"));
        assert!(text(made.join("data/handling.meta")).contains("1717"));
        // San Andreas and MTA
        let game = super::super::sa::SanAndreas;
        let car = game.read(&path, &[]).unwrap();
        let mut design = car.design();
        design.drive = Drive { mass: 1717.0, ..Drive::default() };
        design.drive.lights.neon = Some([1, 2, 3]);
        let out = game.write(&car, &design, &[], &folder.join("sa")).unwrap();
        let find = |end: &str| out.iter().find(|p| p.to_string_lossy().ends_with(end)).unwrap().clone();
        assert!(text(find("_handling.txt")).contains("1717.0") && text(find("client.lua")).contains("{1, 2, 3}") && text(find("server.lua")).contains("1717"));
        assert!(std::fs::read(find("engine.wav")).unwrap().starts_with(b"RIFF"));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
