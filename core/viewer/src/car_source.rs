//! Turns an opened model into a [`Car`], the form all converters start from.

use crate::{loader::Loaded, studio::patterns::{Finish as Pattern, tinted}};
use torqsmith_formats::{
    car::{Car, Kind, Paint, Piece, bounds},
    geometry::Geometry,
    glam::{Quat, Vec2, Vec3},
    material::Finish,
    simplify,
    texture::Image,
};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    pub scale: f32,
    /// Quarter turns around the upright axis
    pub turn: u8,
    /// Most triangles of the whole car
    pub most: usize,
    /// Largest side of a texture
    pub texture: u32,
}

impl Default for Order {
    fn default() -> Self {
        Self { scale: 1.0, turn: 0, most: 150_000, texture: 1024 }
    }
}

/// What a part of a car is, from its name
pub fn role(name: &str) -> Option<&'static str> {
    let n = name.to_lowercase().replace([' ', '-', '.'], "_");
    let has = |w: &str| n.contains(w);
    let exact = [
        "door_lf", "door_rf", "door_lr", "door_rr", "bonnet", "boot", "bump_front", "bump_rear", "windscreen", "wing_lf", "wing_rf", "wheel",
    ];
    if let Some(found) = exact.iter().find(|e| n.starts_with(*e) && !(**e == "wheel" && ["wheelwell", "wheel_well", "wheelarch"].iter().any(|w| n.contains(w)))) {
        return Some(found);
    }
    let left = ["left", "_l_", "doorl", "_lf", "_lr", "lf_", "lr_"].iter().any(|w| has(w)) || n.ends_with("_l") || n.ends_with("lf") || n.ends_with("lr");
    let rear = ["rear", "back", "_lr", "_rr"].iter().any(|w| has(w)) || n.ends_with("lr") || n.ends_with("rr");
    if has("door") && !has("handle") && !has("indoor") {
        return Some(match (left, rear) { (true, false) => "door_lf", (false, false) => "door_rf", (true, true) => "door_lr", _ => "door_rr" });
    }
    if has("hood") && !has("hoodie") || has("bonnet") {
        return Some("bonnet");
    }
    if has("trunk") || has("tailgate") {
        return Some("boot");
    }
    if has("bumper") {
        return Some(if rear || has("bumperr") { "bump_rear" } else { "bump_front" });
    }
    if has("windshield") && !rear {
        return Some("windscreen");
    }
    None
}

/// Middle points of the wheels: right front, left front, right rear, left rear
pub fn wheel_places(wheels: &[(Vec3, Vec3)], body: (Vec3, Vec3)) -> Option<[Vec3; 4]> {
    let middle = |w: &(Vec3, Vec3)| (w.0 + w.1) / 2.0;
    let center = (body.0 + body.1) / 2.0;
    let find = |left: bool, front: bool| {
        let all: Vec<Vec3> = wheels.iter().map(middle).filter(|m| (m.x > center.x) == left && (m.z > center.z) == front).collect();
        (!all.is_empty()).then(|| all.iter().sum::<Vec3>() / all.len() as f32)
    };
    Some([find(false, true)?, find(true, true)?, find(false, false)?, find(true, false)?])
}

/// A plain name that is not taken yet
fn name_of(path: &str, fallback: &str, taken: &dyn Fn(&str) -> bool) -> String {
    let stem = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let stem = stem.rsplit_once('.').map_or(stem, |s| s.0).split(':').next().unwrap_or(stem);
    let clean: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).take(40).collect();
    let clean = if clean.trim_matches('_').is_empty() { fallback.to_owned() } else { clean };
    (0..).map(|n| if n == 0 { clean.clone() } else { format!("{clean}_{n}") }).find(|n| !taken(n)).expect("endless")
}

fn power(v: u32) -> u32 {
    if v.is_power_of_two() { v } else { (v.next_power_of_two()).min(4096) }
}

pub fn gather(loaded: &Loaded, order: &Order) -> Result<Car, String> {
    let mut car = Car { title: loaded.scene.title.clone(), ..Car::default() };
    let mut keys: Vec<(String, Kind, [u8; 4])> = Vec::new();
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut wheels: Vec<(Vec3, Vec3)> = Vec::new();
    let turn = Quat::from_rotation_y(f32::from(order.turn) * std::f32::consts::FRAC_PI_2);
    for instance in loaded.scene.instances.iter().filter(|i| i.stock && !i.helper) {
        let model = &loaded.scene.models[instance.model];
        let normal = torqsmith_formats::model::normal_matrix(instance.transform);
        let mirrored = instance.transform.determinant() < 0.0;
        for (k, mesh) in model.model.meshes.iter().enumerate() {
            if mesh.shadow || !mesh.in_lod(0) || mesh.indices.is_empty() || mesh.is_blur() || mesh.is_proxy() {
                continue;
            }
            let look = &loaded.looks[instance.model][k];
            let words = format!("{} {}", mesh.name, mesh.material_name).to_lowercase();
            let kind = match look.finish {
                _ if look.car_paint => Kind::Paint,
                _ if look.transparent => Kind::Glass,
                _ if ["headlight", "taillight", "brakelight", "emissive", "lightbulb"].iter().any(|w| words.contains(w)) => Kind::Lamp,
                Finish::Chrome => Kind::Chrome,
                Finish::Metal | Finish::Brushed | Finish::Machined | Finish::Rotor | Finish::Screw | Finish::Painted => Kind::Metal,
                Finish::Rubber | Finish::Tire => Kind::Rubber,
                _ => Kind::Plain,
            };
            // Carbon is drawn by the game; other games need it as a picture.
            let carbon = match look.finish { Finish::Carbon => Some(Pattern::Carbon), Finish::Forged => Some(Pattern::ForgedCarbon), _ => None }.filter(|_| !look.car_paint && !look.transparent);
            let texture = look.diffuse_texture.as_ref().map(|t| t.to_lowercase()).filter(|t| loaded.textures.contains_key(t));
            let color = look.color.or(look.fallback).unwrap_or(if texture.is_some() { Vec3::ONE } else { Vec3::splat(0.55) });
            let color = [0, 1, 2].map(|i| (color[i].clamp(0.0, 1.0) * 255.0) as u8);
            let alpha = if look.transparent { (look.alpha.clamp(0.15, 0.9) * 255.0) as u8 } else { 255 };
            let color = if carbon.is_some() { [255; 3] } else { color };
            let texture = if let Some(name) = carbon.and_then(Pattern::picture_name) { Some(name) } else { texture };
            let key = (texture.clone().unwrap_or_default(), kind, [color[0], color[1], color[2], alpha]);
            let paint = keys.iter().position(|x| *x == key).unwrap_or_else(|| {
                keys.push(key);
                let picture = texture.as_ref().map(|t| {
                    names.entry(t.clone()).or_insert_with(|| {
                        let name = name_of(t, "texture", &|n| car.pictures.contains_key(n));
                        if let Some(p) = carbon.and_then(Pattern::picture) {
                            // Not every game multiplies a color with a picture, so it is in the picture.
                            car.pictures.insert(name.clone(), tinted(&p, [72, 72, 76]));
                            return name;
                        }
                        let levels = &loaded.textures[t];
                        let level = levels.iter().find(|l| l.width.max(l.height) <= order.texture).unwrap_or(&levels[levels.len() - 1]);
                        let plain = Image { width: level.width, height: level.height, rgba: level.rgba.clone() };
                        car.pictures.insert(name.clone(), torqsmith_formats::gtav::textures::scaled(&plain, power(level.width).max(4), power(level.height).max(4)));
                        name
                    }).clone()
                });
                let name = name_of(&mesh.material_name, "material", &|n| car.paints.iter().any(|p| p.name == n));
                car.paints.push(Paint { name, color, alpha, picture, kind });
                car.paints.len() - 1
            });
            let mut indices = mesh.indices.clone();
            if mirrored {
                indices.as_chunks_mut::<3>().0.iter_mut().for_each(|t| t.swap(1, 2));
            }
            let mut geometry = Geometry {
                positions: mesh.positions.iter().map(|p| turn * instance.transform.transform_point3(*p) * order.scale).collect(),
                normals: mesh.normals.iter().map(|n| (turn * (normal * *n)).normalize_or_zero()).collect(),
                uvs: mesh.uvs.iter().take(1).map(|uv| uv.iter().map(|p| Vec2::new(p.x, 1.0 - p.y)).collect()).collect(),
                indices,
                ..Geometry::default()
            };
            if carbon.is_some() {
                // The weave has one size on every part: 25 centimeters for one picture, laid on from the side each point faces.
                let at = |i: usize| {
                    let (p, n) = (geometry.positions[i] * 4.0, geometry.normals.get(i).copied().unwrap_or(Vec3::Y).abs());
                    if n.y >= n.x && n.y >= n.z { Vec2::new(p.x, p.z) } else if n.x >= n.z { Vec2::new(p.z, p.y) } else { Vec2::new(p.x, p.y) }
                };
                geometry.uvs = vec![(0..geometry.positions.len()).map(at).collect()];
            }
            let file = model.path.replace('\\', "/");
            let file = file.rsplit('/').next().unwrap_or("");
            let of_wheel = instance.wheel.is_some() || role(file) == Some("wheel") || role(&mesh.name) == Some("wheel");
            let part = if of_wheel { "wheel" } else { role(&mesh.name).or_else(|| role(file)).filter(|r| *r != "wheel").unwrap_or("chassis") };
            if of_wheel {
                wheels.push(bounds(geometry.positions.iter()));
            }
            car.pieces.push(Piece { part, wheel: 0, geometry, paint });
        }
    }
    if car.pieces.is_empty() {
        return Err("The model has no triangles".into());
    }
    lighter(&mut car, order.most);
    settle(&mut car, wheels);
    Ok(car)
}

/// Triangles a game can take
pub fn most(game: torqsmith_formats::games::Game) -> usize {
    use torqsmith_formats::games::Game;
    match game { Game::Minecraft => 40_000, Game::DayZ | Game::Arma => 90_000, Game::GarrysMod => 100_000, _ => 150_000 }
}

/// Height of the body without an antenna: hardly any of its surface lies above.
fn roof(car: &Car) -> f32 {
    let mut faces: Vec<(f32, f32)> = Vec::new();
    for g in car.pieces.iter().map(|p| &p.geometry) {
        faces.extend(g.indices.as_chunks::<3>().0.iter().map(|t| {
            let [a, b, c] = t.map(|i| g.positions[i as usize]);
            (a.y.max(b.y).max(c.y), (b - a).cross(c - a).length())
        }));
    }
    faces.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut left = faces.iter().map(|f| f.1).sum::<f32>() * 0.002;
    faces.iter().find(|f| { left -= f.1; left <= 0.0 }).map_or(1.0, |f| f.0)
}

/// Puts the car on the ground, finds the places of its wheels and gives each part of a wheel its number.
pub fn settle(car: &mut Car, mut wheels: Vec<(Vec3, Vec3)>) {
    let all = bounds(car.pieces.iter().flat_map(|p| &p.geometry.positions));
    let shift = Vec3::new(-(all.0.x + all.1.x) / 2.0, -all.0.y, -(all.0.z + all.1.z) / 2.0);
    car.pieces.iter_mut().for_each(|p| p.geometry.positions.iter_mut().for_each(|v| *v += shift));
    wheels.iter_mut().for_each(|w| *w = (w.0 + shift, w.1 + shift));
    (car.low, car.high) = (all.0 + shift, all.1 + shift);
    car.high.y = roof(car).min(car.high.y);
    let size = car.high - car.low;
    let found = wheel_places(&wheels, (car.low, car.high));
    car.has_wheels = found.is_some();
    car.places = found.unwrap_or_else(|| {
        car.notes.push("Four wheels were not found by their names, so their places are estimated. Name the meshes of the wheels \"wheel\" in your 3D program for the right places.".into());
        let (x, y, z) = (size.x * 0.42, size.y * 0.24, size.z * 0.3);
        [Vec3::new(-x, y, z), Vec3::new(x, y, z), Vec3::new(-x, y, -z), Vec3::new(x, y, -z)]
    });
    car.radius = wheels.iter().map(|w| (w.1.y - w.0.y) / 2.0).fold(0.0, f32::max);
    if car.radius < 0.05 {
        car.radius = size.y * 0.24;
    }
    for p in car.pieces.iter_mut().filter(|p| p.part == "wheel") {
        let (low, high) = bounds(p.geometry.positions.iter());
        let middle = (low + high) / 2.0;
        p.wheel = (0..4).min_by(|a, b| car.places[*a].distance(middle).total_cmp(&car.places[*b].distance(middle))).unwrap_or(0);
    }
}

/// Takes triangles away until the car has `most` of them. Small meshes stay as they are.
fn lighter(car: &mut Car, most: usize) {
    let before = car.triangles();
    if before <= most {
        return;
    }
    let list: Vec<(usize, f32)> = car.pieces.iter().map(|p| (p.geometry.indices.len() / 3, torqsmith_formats::car::weight(car.paints[p.paint].kind, p.part == "wheel"))).collect();
    let share = torqsmith_formats::car::shares(&list, most);
    let mut large: Vec<(&mut Geometry, f32)> = car.pieces.iter_mut().zip(share).map(|(p, s)| (&mut p.geometry, s)).filter(|g| g.0.indices.len() > 300).collect();
    large.sort_by_key(|g| std::cmp::Reverse(g.0.indices.len()));
    let threads = std::thread::available_parallelism().map_or(4, usize::from).min(8);
    let mut work: Vec<Vec<(&mut Geometry, f32)>> = (0..threads).map(|_| Vec::new()).collect();
    large.into_iter().enumerate().for_each(|(i, g)| work[i % threads].push(g));
    std::thread::scope(|scope| {
        for list in work {
            scope.spawn(move || list.into_iter().for_each(|(g, s)| *g = simplify::simplify(g, s)));
        }
    });
    car.pieces.retain(|p| !p.geometry.indices.is_empty());
    car.notes.push(format!("Simplified from {before} to {} triangles", car.triangles()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_are_known_by_their_names() {
        for (name, wanted) in [("Door_LF", Some("door_lf")), ("door_left_rear", Some("door_lr")), ("Hood", Some("bonnet")), ("bumperR_a", Some("bump_rear")), ("wheel_FL", Some("wheel")), ("wheelwell", None), ("body", None), ("trunk_lid", Some("boot"))] {
            assert_eq!(role(name), wanted, "{name}");
        }
    }

    #[test]
    fn a_model_becomes_a_car() {
        let folder = std::env::temp_dir().join(format!("torqsmith-source-{}", std::process::id()));
        let path = crate::studio::sa::sample(&folder);
        let loaded = crate::studio::sa::load(&path).unwrap();
        let car = gather(&loaded, &Order::default()).unwrap();
        assert!(car.has_wheels && car.wheelbase() > 1.0 && car.low.y.abs() < 1e-4, "{:?} {:?}", car.places, car.notes);
        assert!((0..4).all(|w| car.pieces.iter().any(|p| p.part == "wheel" && p.wheel == w)));
        assert!(car.places[1].x > 0.0 && car.places[1].z > car.places[3].z);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
