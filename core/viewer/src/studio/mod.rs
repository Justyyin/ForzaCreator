//! The studio for cars of other games: paint, rims, cabin, glass, lamps, pictures and wheels in one place.
//! What a game can store differs; each game has its own reader and writer.

pub mod any;
pub mod drive_ui;
pub mod livery;
pub mod page;
pub mod patterns;
pub mod sa;
pub mod ac;
pub mod iv;
pub mod other;
pub mod v;
pub mod wheel;

use crate::loader::{Loaded, limited};
use livery::Layer;
use patterns::{Finish, tinted};
use torqsmith_formats::{
    geometry::Geometry,
    glam::{Mat4, Vec3},
    material::{self, Look, Maps},
    games::{Info, drive::Drive},
    scene::Scene,
    texture::Image,
};
use std::{collections::{BTreeMap, HashMap}, path::{Path, PathBuf}, sync::Arc};

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord, Hash)]
pub enum Area {
    Body,
    Rims,
    Tires,
    Interior,
    Glass,
    Lamps,
    Plate,
    Other,
}

pub const AREAS: [(Area, &str); 8] = [
    (Area::Body, "Body"),
    (Area::Rims, "Rims"),
    (Area::Tires, "Tires"),
    (Area::Interior, "Interior"),
    (Area::Glass, "Glass"),
    (Area::Lamps, "Lamps"),
    (Area::Plate, "License plate"),
    (Area::Other, "Other"),
];

/// A material of the car
#[derive(Clone, PartialEq, Debug)]
pub struct Surface {
    pub name: String,
    pub area: Area,
    pub color: [u8; 3],
    pub alpha: u8,
    /// Its picture, by name
    pub texture: Option<String>,
    pub finish: Finish,
    /// The game puts a color of its own here: a paint of the car, or a lamp
    pub slot: Option<&'static str>,
}

/// Some triangles of the car
#[derive(Clone, Debug)]
pub struct Part {
    pub name: String,
    pub surface: usize,
    /// Around the place below
    pub geometry: Geometry,
    pub place: Mat4,
    /// Damaged, or for far away
    pub hidden: bool,
    pub wheel: bool,
}

/// A car as it was opened
#[derive(Default)]
pub struct Car {
    pub title: String,
    pub path: PathBuf,
    pub parts: Vec<Part>,
    pub surfaces: Vec<Surface>,
    pub pictures: BTreeMap<String, Arc<Image>>,
    pub notes: Vec<String>,
    /// What each surface is made of, if another program said so
    pub kinds: Vec<torqsmith_formats::car::Kind>,
}

/// Everything that can be changed, for undo
#[derive(Clone, Debug, Default)]
pub struct Design {
    pub surfaces: Vec<Surface>,
    /// Pictures that take the place of one of the car, or are new
    pub pictures: BTreeMap<String, Arc<Image>>,
    pub layers: Vec<Layer>,
    pub wheel: Option<Arc<wheel::Wheel>>,
    /// Physics, damage, sound and lights
    pub drive: Drive,
    /// Name for files and for players
    pub info: Info,
}

/// Files a studio takes in addition
pub struct Extra {
    pub name: &'static str,
    pub hint: &'static str,
    pub ends: &'static [&'static str],
}

/// Which files a studio reads and writes
pub trait Game {
    fn title(&self) -> &'static str;
    fn hint(&self) -> &'static str;
    fn extensions(&self) -> &'static [&'static str];
    /// Whether pictures can be laid on the body, and other wheels put on
    fn can_reshape(&self) -> bool;
    fn extra(&self) -> Extra {
        let ends: &[&str] = match self.extensions()[0] { "dff" => &["txd"], "yft" => &["ytd"], "wft" => &["wtd"], _ => &[] };
        Extra { name: "Add textures", hint: "Another file with textures, such as the one all cars share", ends }
    }
    /// Makes a whole mod with a name, not only the painted files
    fn makes_mods(&self) -> bool {
        false
    }
    /// What becomes of the values for driving and lights; empty when the game cannot take them here.
    fn drives(&self) -> &'static str {
        ""
    }
    /// The values have a use, not only the text above
    fn moves(&self) -> bool {
        !self.drives().is_empty()
    }
    /// `extra` are files the user added, such as shared textures.
    fn read(&self, path: &Path, extra: &[PathBuf]) -> Result<Car, String>;
    /// Writes the car into a folder and gives the files.
    fn write(&self, car: &Car, design: &Design, extra: &[PathBuf], folder: &Path) -> Result<Vec<PathBuf>, String>;
}

impl Car {
    pub fn design(&self) -> Design {
        Design { surfaces: self.surfaces.clone(), ..Design::default() }
    }

    /// Box around the painted body
    pub fn bounds(&self) -> livery::Bounds {
        let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
        for part in self.parts.iter().filter(|p| !p.hidden && self.wears_livery(p)) {
            for p in &part.geometry.positions {
                let p = part.place.transform_point3(*p);
                (low, high) = (low.min(p), high.max(p));
            }
        }
        if low.x > high.x { (Vec3::splat(-1.0), Vec3::ONE) } else { (low, high) }
    }

    /// Pictures go on parts in the first color of the car.
    pub fn wears_livery(&self, part: &Part) -> bool {
        let surface = &self.surfaces[part.surface];
        !part.wheel && surface.area == Area::Body && surface.slot.is_none_or(|s| s == "Color 1")
    }
}

impl Design {
    pub fn picture<'a>(&'a self, car: &'a Car, name: &str) -> Option<&'a Arc<Image>> {
        let find = |all: &'a BTreeMap<String, Arc<Image>>| all.iter().find(|p| p.0.eq_ignore_ascii_case(name)).map(|p| p.1);
        find(&self.pictures).or_else(|| find(&car.pictures))
    }

    /// The color under the pictures on the body
    pub fn body_color(&self, car: &Car) -> [u8; 3] {
        let part = car.parts.iter().find(|p| !p.hidden && car.wears_livery(p));
        part.map_or([200; 3], |p| self.surfaces[p.surface].color)
    }

    /// The picture for the whole body
    pub fn livery(&self, car: &Car, scale: u32) -> Option<Image> {
        if self.layers.is_empty() {
            return None;
        }
        let color = self.body_color(car);
        let finish = car.parts.iter().find(|p| !p.hidden && car.wears_livery(p)).map(|p| self.surfaces[p.surface].finish);
        let pattern = finish.and_then(Finish::picture).map(|p| tinted(&p, color));
        let base = |x: f32, y: f32| match &pattern {
            Some(p) => {
                let at = |v: f32, size: u32| ((v * 6.0).fract() * size as f32) as u32 % size;
                let i = ((at(y, p.height) * p.width + at(x, p.width)) * 4) as usize;
                [p.rgba[i], p.rgba[i + 1], p.rgba[i + 2]]
            }
            None => color,
        };
        Some(livery::paint(&self.layers, &base, car.bounds(), scale))
    }

    /// What the 3D view shows
    pub fn preview(&self, car: &Car, selected: Option<usize>) -> Loaded {
        let mut objects = Vec::new();
        let mut looks = Vec::new();
        let mut textures: HashMap<String, Vec<Image>> = HashMap::new();
        let bounds = car.bounds();
        let livery = self.livery(car, 2);
        if let Some(image) = livery {
            textures.insert(livery::PICTURE.into(), limited(image, 2048));
        }
        let mut add = |name: &str, geometry: Geometry, place: Mat4, surface: &Surface, picture: Option<Arc<Image>>, chosen: bool, key: Option<String>| {
            let mut g = geometry;
            g.name = name.to_owned();
            let turn = torqsmith_formats::glam::Mat3::from_mat4(place).inverse().transpose();
            g.positions.iter_mut().for_each(|p| *p = place.transform_point3(*p));
            g.normals.iter_mut().for_each(|n| *n = (turn * *n).normalize_or_zero());
            g.material = surface.name.clone();
            let diffuse = key.or_else(|| {
                let image = picture?;
                let color = if chosen { [90, 170, 255] } else { surface.color };
                let name = format!("{}:{:02x}{:02x}{:02x}", surface.texture.as_deref().unwrap_or("pattern"), color[0], color[1], color[2]).to_lowercase();
                textures.entry(name.clone()).or_insert_with(|| limited(tinted(&image, color), 1024));
                Some(name)
            });
            looks.push(look(surface, diffuse, chosen));
            objects.push(g);
        };
        for part in car.parts.iter().filter(|p| !p.hidden) {
            if part.wheel && self.wheel.is_some() {
                continue;
            }
            let surface = &self.surfaces[part.surface];
            let chosen = selected == Some(part.surface);
            if !self.layers.is_empty() && car.wears_livery(part) {
                add(&part.name, livery::unwrap(&part.geometry, part.place, bounds), part.place, surface, None, chosen, Some(livery::PICTURE.into()));
                continue;
            }
            let picture = if surface.finish == Finish::Stock || surface.finish.picture_name().is_none() {
                surface.texture.as_ref().and_then(|t| self.picture(car, t)).cloned()
            } else {
                surface.finish.picture().map(Arc::new)
            };
            add(&part.name, part.geometry.clone(), part.place, surface, picture, chosen, None);
        }
        if let Some(wheel) = &self.wheel {
            for (place, size) in wheel::places(car) {
                for (g, number) in wheel.fitted(size) {
                    let own = &wheel.surfaces[number];
                    let picture = own.texture.as_ref().and_then(|t| wheel.pictures.get(t)).cloned();
                    add("wheel", g, place, own, picture, false, None);
                }
            }
        }
        let mut scene = Scene::from_objects(&car.title, objects, &car.path);
        scene.title = car.title.clone();
        Loaded { scene, looks: vec![looks], textures, warnings: Vec::new(), own: Default::default(), shade: Default::default(), damaged: false }
    }
}

fn look(surface: &Surface, diffuse: Option<String>, chosen: bool) -> Look {
    let glass = surface.alpha < 250;
    let color = if chosen { [90, 170, 255] } else { surface.color };
    let (_, _, roughness) = surface.finish.shine();
    let finish = match surface.finish {
        Finish::Stock if surface.area == Area::Tires => material::Finish::Tire,
        Finish::Stock | Finish::Matte | Finish::Wood | Finish::Camouflage(_) => material::Finish::Plain,
        Finish::Gloss | Finish::Satin => material::Finish::Painted,
        Finish::Metallic | Finish::Pearl => material::Finish::Metal,
        Finish::Chrome => material::Finish::Chrome,
        Finish::Brushed => material::Finish::Brushed,
        Finish::Carbon => material::Finish::Carbon,
        Finish::ForgedCarbon => material::Finish::Forged,
        Finish::Leather => material::Finish::Leather,
        Finish::Alcantara => material::Finish::Fabric,
        Finish::Rubber => material::Finish::Rubber,
    };
    Look {
        color: Some(Vec3::from(color.map(|c| f32::from(c) / 255.0))),
        alpha: if glass { f32::from(surface.alpha) / 255.0 } else { 1.0 },
        transparent: glass,
        car_paint: false,
        badge: false,
        diffuse_texture: diffuse,
        fallback: None,
        finish,
        maps: Maps { roughness: (surface.finish != Finish::Stock).then_some(roughness), ..Maps::default() },
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn a_design_is_shown_with_its_pictures() {
        let surface = |name: &str, area, slot| Surface { name: name.into(), area, color: [255, 0, 0], alpha: 255, texture: Some("skin".into()), finish: Finish::Stock, slot };
        let triangle = Geometry { positions: vec![Vec3::ZERO, Vec3::Y, Vec3::Z], normals: vec![Vec3::X; 3], uvs: vec![vec![Default::default(); 3]], indices: vec![0, 1, 2], ..Geometry::default() };
        let part = |surface| Part { name: "body".into(), surface, geometry: triangle.clone(), place: Mat4::IDENTITY, hidden: false, wheel: false };
        let white = Arc::new(Image { width: 1, height: 1, rgba: vec![255; 4] });
        let car = Car { surfaces: vec![surface("paint", Area::Body, Some("Color 1")), surface("seat", Area::Interior, None)], parts: vec![part(0), part(1)], pictures: BTreeMap::from([("SKIN".into(), white.clone())]), ..Car::default() };
        let mut design = car.design();
        let shown = design.preview(&car, None);
        assert_eq!(shown.textures["skin:ff0000"][0].rgba, [255, 0, 0, 255]);
        design.layers.push(Layer { name: "x".into(), picture: white, side: 0, at: [0.5; 2], size: 1.0, turn: 0.0, mirror: false, strength: 1.0 });
        design.surfaces[1].finish = Finish::Leather;
        let shown = design.preview(&car, Some(1));
        assert_eq!(shown.looks[0][0].diffuse_texture.as_deref(), Some(livery::PICTURE));
        assert_eq!((shown.looks[0][1].finish, shown.textures.len()), (material::Finish::Leather, 2));
    }
}
