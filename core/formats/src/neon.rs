//! Neon: extra lights on a car. They are placed freely and written into the light files of the car.

use crate::{
    Result, err,
    codec::Guid,
    lights::{Light, Lights, Placement, Presets},
};
use glam::{Quat, Vec3};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Single,
    Strip,
    /// Four strips around the underside
    Underglow,
    /// Line through any number of points
    Path,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colors {
    One,
    Gradient,
    Alternating,
}

/// The place in this list is the number in layout files.
pub const SHAPES: [(Shape, &str); 4] =
    [(Shape::Single, "Single light"), (Shape::Strip, "Strip"), (Shape::Underglow, "Underglow kit"), (Shape::Path, "Curved strip")];
/// Most lights in one entry
const MOST: usize = 64;
pub const COLORS: [(Colors, &str); 3] = [(Colors::One, "One color"), (Colors::Gradient, "Gradient"), (Colors::Alternating, "Alternating")];

#[derive(Debug, Clone, PartialEq)]
pub struct Neon {
    pub name: String,
    pub on: bool,
    pub shape: Shape,
    pub center: Vec3,
    /// Length of a strip, or length and width of the kit in metres
    pub length: f32,
    pub width: f32,
    /// Direction of a strip on the ground plane and upwards, in degrees
    pub turn: f32,
    pub tilt: f32,
    /// Where it shines
    pub shine: Vec3,
    /// 0 shines everywhere, 1 is a narrow beam
    pub bundle: f32,
    pub colors: Colors,
    pub color: [Vec3; 2],
    pub brightness: f32,
    pub reach: f32,
    /// Number of lights in it
    pub count: usize,
    /// Points of a curved strip, seen from the center
    pub path: Vec<Vec3>,
    /// Each light shows as a small glowing dot.
    pub dots: bool,
    /// Also seen by the cockpit camera
    pub cockpit: bool,
}

impl Neon {
    pub fn new(shape: Shape, name: String) -> Self {
        Self {
            name,
            on: true,
            shape,
            center: Vec3::ZERO,
            length: if shape == Shape::Underglow { 2.6 } else { 1.0 },
            width: 1.4,
            turn: 0.0,
            tilt: 0.0,
            shine: Vec3::NEG_Y,
            bundle: 0.0,
            colors: Colors::One,
            color: [Vec3::new(0.10, 0.45, 1.0), Vec3::new(0.85, 0.10, 1.0)],
            brightness: 1.0,
            reach: if shape == Shape::Single { 1.5 } else { 0.9 },
            count: match shape {
                Shape::Single => 1,
                Shape::Strip | Shape::Path => 5,
                Shape::Underglow => 14,
            },
            path: Vec::new(),
            dots: false,
            cockpit: false,
        }
    }

    /// Lines the lights lie on
    pub fn lines(&self) -> Vec<(Vec3, Vec3)> {
        let turn = Quat::from_rotation_y(self.turn.to_radians());
        match self.shape {
            Shape::Single => vec![(self.center, self.center)],
            Shape::Path if self.path.len() < 2 => vec![(self.center, self.center)],
            Shape::Path => self.path.windows(2).map(|p| (self.center + p[0], self.center + p[1])).collect(),
            Shape::Strip => {
                let half = turn * Quat::from_rotation_x(-self.tilt.to_radians()) * Vec3::Z * self.length * 0.5;
                vec![(self.center - half, self.center + half)]
            }
            Shape::Underglow => {
                let corner = |x: f32, z: f32| self.center + turn * Vec3::new(x * self.width * 0.5, 0.0, z * self.length * 0.5);
                let c = [corner(1.0, 1.0), corner(1.0, -1.0), corner(-1.0, -1.0), corner(-1.0, 1.0)];
                (0..4).map(|i| (c[i], c[(i + 1) % 4])).collect()
            }
        }
    }

    /// Length of all lines in metres
    pub fn total(&self) -> f32 {
        self.lines().iter().map(|l| l.0.distance(l.1)).sum()
    }

    /// Place and color of every light, spread evenly.
    pub fn points(&self) -> Vec<(Vec3, Vec3)> {
        let lines = self.lines();
        let count = if self.shape == Shape::Single { 1 } else { self.count.clamp(1, MOST) };
        let total: f32 = lines.iter().map(|l| l.0.distance(l.1)).sum();
        let closed = self.shape == Shape::Underglow;
        let place = |i: usize| {
            let t = if closed { i as f32 / count as f32 } else { (i as f32 + 0.5) / count as f32 };
            let mut left = t * total;
            for (a, b) in &lines {
                let length = a.distance(*b);
                if left <= length {
                    return (*a).lerp(*b, if length > 0.0 { left / length } else { 0.0 });
                }
                left -= length;
            }
            lines.last().map_or(self.center, |l| l.1)
        };
        let color = |i: usize| match self.colors {
            Colors::One => self.color[0],
            Colors::Alternating => self.color[i % 2],
            Colors::Gradient if closed => {
                // Back to the first color, so that the ring has no seam
                let t = i as f32 / count as f32 * 2.0;
                self.color[0].lerp(self.color[1], if t > 1.0 { 2.0 - t } else { t })
            }
            Colors::Gradient => self.color[0].lerp(self.color[1], i as f32 / (count.max(2) - 1) as f32),
        };
        (0..count).map(|i| (place(i), color(i))).collect()
    }

    /// The same on the other side of the car
    pub fn mirrored(&self) -> Self {
        let side = |v: Vec3| Vec3::new(-v.x, v.y, v.z);
        Self { name: format!("{} (mirrored)", self.name), center: side(self.center), shine: side(self.shine), turn: -self.turn, path: self.path.iter().map(|p| side(*p)).collect(), ..self.clone() }
    }
}

// ---------------------------------------------------------------- layout files

fn index<T: PartialEq>(list: &[(T, &str)], value: &T) -> usize {
    list.iter().position(|e| e.0 == *value).unwrap_or(0)
}

pub fn to_json(list: &[Neon]) -> String {
    let entries = list.iter().map(|n| {
        json!({
            "name": n.name, "on": n.on, "shape": index(&SHAPES, &n.shape), "center": n.center.to_array(), "length": n.length,
            "width": n.width, "turn": n.turn, "tilt": n.tilt, "shine": n.shine.to_array(), "bundle": n.bundle,
            "colors": index(&COLORS, &n.colors), "color": [n.color[0].to_array(), n.color[1].to_array()],
            "dots": n.dots, "cockpit": n.cockpit, "brightness": n.brightness, "reach": n.reach, "count": n.count,
            "path": n.path.iter().map(|p| p.to_array()).collect::<Vec<_>>(),
        })
    });
    let all = json!({"format": "ForzaCreator neon", "version": 1, "lights": entries.collect::<Vec<_>>()});
    serde_json::to_string_pretty(&all).unwrap_or_default()
}

pub fn from_json(text: &str) -> Result<Vec<Neon>> {
    let root: Value = serde_json::from_str(text).map_err(|e| crate::Error(format!("Not a light layout: {e}")))?;
    let Some(list) = root["lights"].as_array().filter(|_| root["format"] == "ForzaCreator neon") else {
        return err("Not a light layout");
    };
    let number = |v: &Value, old: f32| v.as_f64().map(|v| v as f32).filter(|v| v.is_finite()).unwrap_or(old);
    let vector = |v: &Value, old: Vec3| Vec3::new(number(&v[0], old.x), number(&v[1], old.y), number(&v[2], old.z));
    let read = |v: &Value| {
        let shape = SHAPES.get(v["shape"].as_u64().unwrap_or(0) as usize).map_or(Shape::Single, |s| s.0);
        let old = Neon::new(shape, v["name"].as_str().unwrap_or("Light").into());
        Neon {
            on: v["on"].as_bool().unwrap_or(true),
            center: vector(&v["center"], old.center),
            length: number(&v["length"], old.length),
            width: number(&v["width"], old.width),
            turn: number(&v["turn"], old.turn),
            tilt: number(&v["tilt"], old.tilt),
            shine: vector(&v["shine"], old.shine),
            bundle: number(&v["bundle"], old.bundle),
            colors: COLORS.get(v["colors"].as_u64().unwrap_or(0) as usize).map_or(Colors::One, |c| c.0),
            color: [vector(&v["color"][0], old.color[0]), vector(&v["color"][1], old.color[1])],
            dots: v["dots"].as_bool().unwrap_or(false),
            cockpit: v["cockpit"].as_bool().unwrap_or(false),
            brightness: number(&v["brightness"], old.brightness),
            reach: number(&v["reach"], old.reach),
            count: v["count"].as_u64().map_or(old.count, |c| c.clamp(1, MOST as u64) as usize),
            path: v["path"].as_array().into_iter().flatten().take(4096).map(|p| vector(p, Vec3::ZERO)).collect(),
            ..old
        }
    };
    Ok(list.iter().map(read).collect())
}

// ---------------------------------------------------------------- lamps of the car

const GLOW_COLOR: u8 = 0x11;

/// Lamps of a car that change together, because they share their settings
#[derive(Debug, Clone, PartialEq)]
pub struct Own {
    pub name: String,
    pub front: bool,
    pub count: usize,
    /// Identifiers of the settings
    pub presets: Vec<u32>,
    /// As shown on the screen
    pub color: Vec3,
    /// A lamp of the group, for copying its behaviour
    pub example: usize,
    /// All lamps of the group, by their place in the file
    pub members: Vec<usize>,
}

const NAMES: [(&str, &str); 14] = [
    ("headlight", "Headlights"),
    ("foglight", "Fog lights"),
    ("taillightchmsl", "Third brake light"),
    ("chmsl", "Third brake light"),
    ("taillight", "Taillights"),
    ("reverse", "Reverse lights"),
    ("platelight", "Plate light"),
    ("indicator", "Indicators"),
    ("sidemarker", "Side markers"),
    ("lightbar", "Light bar"),
    ("bumperf", "Front bumper lights"),
    ("bumperr", "Rear bumper lights"),
    ("steering", "Cockpit lights"),
    ("interior", "Cockpit lights"),
];

fn preset_color(presets: &Presets, id: u32) -> Option<Vec3> {
    let preset = presets.presets.iter().find(|p| p.id == id)?;
    let data = &preset.parameters.iter().find(|p| p.0 == COLOR)?.1;
    let number = |i: usize| Some(f32::from_le_bytes(data.get(i * 4..i * 4 + 4)?.try_into().ok()?));
    Some(Vec3::new(number(0)?, number(1)?, number(2)?).clamp(Vec3::ZERO, Vec3::ONE).powf(1.0 / 2.2))
}

/// The lamps of a car by the part they sit on
pub fn own_lamps(lights: &Lights, presets: &Presets) -> Vec<Own> {
    let mut groups: Vec<Own> = Vec::new();
    for (i, light) in lights.lights.iter().enumerate() {
        let Some(color) = preset_color(presets, light.id) else { continue };
        let path = lights.model_path(light).to_lowercase();
        let leaf = path.rsplit(['/', '\\']).next().unwrap_or_default().trim_end_matches(".modelbin");
        let name = NAMES.iter().find(|n| leaf.contains(n.0)).map_or(if leaf.is_empty() { "Other lights" } else { leaf }, |n| n.1);
        let shared = groups.iter().position(|g| g.presets.contains(&light.id)).or_else(|| groups.iter().position(|g| g.name == name));
        match shared {
            Some(g) => {
                let g = &mut groups[g];
                g.count += 1;
                g.members.push(i);
                if !g.name.split(" + ").any(|n| n == name) {
                    g.name = format!("{} + {name}", g.name);
                }
                if !g.presets.contains(&light.id) {
                    g.presets.push(light.id);
                }
            }
            None => {
                let front = light.placement.position.z >= 0.0;
                groups.push(Own { name: name.into(), front, count: 1, presets: vec![light.id], color, example: i, members: vec![i] });
            }
        }
    }
    groups.sort_by_key(|g| !g.front);
    groups
}

/// Gives the settings of lamps another color, for the beam and its glow.
pub fn recolor(presets: &mut Presets, ids: &[u32], color: Vec3) {
    let linear = color.clamp(Vec3::ZERO, Vec3::ONE).powf(2.2);
    let bytes: Vec<u8> = linear.to_array().iter().flat_map(|v| v.to_le_bytes()).collect();
    for preset in presets.presets.iter_mut().filter(|p| ids.contains(&p.id)) {
        for (key, value) in &mut preset.parameters {
            if [COLOR, GLOW_COLOR].contains(key) && value.len() == 12 {
                value.clone_from(&bytes);
            }
        }
    }
}

// ---------------------------------------------------------------- the car

const TYPE: u8 = 0x01;
const COLOR: u8 = 0x02;
const RANGE: u8 = 0x03;
const INTENSITY: u8 = 0x04;
const PENUMBRA: u8 = 0x05;
const CONE: u8 = 0x06;
const GLOW: u8 = 0x0C;
const GLOW_SIZE: u8 = 0x0D;
const GLOW_BRIGHTNESS: u8 = 0x10;
const COCKPIT: u32 = 2;

/// Adds the lights to the files of a car. Each is a copy of the chosen light, so it turns on with it, and has a
/// setting of its own for color and brightness. Returns how many were added.
pub fn add(lights: &mut Lights, presets: &mut Presets, model: usize, neon: &[Neon]) -> Result<usize> {
    let Some(pattern) = lights.lights.get(model).cloned() else { return err("Choose a light of the car to copy from") };
    let Some(preset) = presets.presets.iter().find(|p| p.id == pattern.id).cloned() else {
        return err("The chosen light has no setting in the preset file; choose another one");
    };
    let before = lights.lights.len();
    for n in neon.iter().filter(|n| n.on) {
        let direction = n.shine.normalize_or(Vec3::NEG_Y);
        let turn = Quat::from_rotation_arc(Vec3::Z, direction);
        let mut known: Vec<(Vec3, u32)> = Vec::new();
        for (place, color) in n.points() {
            let id = match known.iter().find(|k| k.0 == color) {
                Some(k) => k.1,
                None => {
                    let mut id = u32::from_le_bytes(Guid::random().0[..4].try_into().expect("four bytes"));
                    while presets.presets.iter().any(|p| p.id == id) {
                        id = id.wrapping_add(1);
                    }
                    let mut own = preset.clone();
                    own.id = id;
                    let mut set = |key: u8, value: Vec<u8>| match own.parameters.iter_mut().find(|p| p.0 == key) {
                        Some(p) => p.1 = value,
                        None => own.parameters.push((key, value)),
                    };
                    let bytes = |v: f32| v.to_le_bytes().to_vec();
                    // The files hold linear colors.
                    let linear = color.max(Vec3::ZERO).powf(2.2);
                    set(COLOR, linear.to_array().iter().flat_map(|v| v.to_le_bytes()).collect());
                    set(RANGE, bytes(n.reach));
                    let old = preset.parameters.iter().find(|p| p.0 == INTENSITY).and_then(|p| Some(f32::from_le_bytes(p.1[..].try_into().ok()?)));
                    set(INTENSITY, bytes(old.filter(|v| *v > 0.0).unwrap_or(1.0) * n.brightness));
                    let old = |key: u8| preset.parameters.iter().find(|p| p.0 == key).map(|p| p.1.clone());
                    if n.dots || old(GLOW).is_some() {
                        let mut on = vec![0; old(GLOW).map_or(1, |v| v.len().max(1))];
                        on[0] = u8::from(n.dots);
                        set(GLOW, on);
                    }
                    if n.dots {
                        set(GLOW_COLOR, linear.to_array().iter().flat_map(|v| v.to_le_bytes()).collect());
                        set(GLOW_SIZE, old(GLOW_SIZE).unwrap_or_else(|| bytes(0.05)));
                        set(GLOW_BRIGHTNESS, old(GLOW_BRIGHTNESS).unwrap_or_else(|| bytes(1.0)));
                    }
                    // 1: beam, 2: in all directions
                    set(TYPE, if n.bundle > 0.05 { 1u32 } else { 2 }.to_le_bytes().to_vec());
                    if n.bundle > 0.05 {
                        let cone = (80.0 - 65.0 * n.bundle.min(1.0)).to_radians();
                        set(CONE, bytes(cone));
                        set(PENUMBRA, bytes(cone * 0.6));
                    }
                    presets.presets.push(own);
                    known.push((color, id));
                    id
                }
            };
            let (position, rotation) = (place.extend(pattern.placement.position.w), glam::Vec4::from(turn));
            let placement = Placement { position, rotation, damage_position: position, damage_rotation: rotation };
            let flags = if n.cockpit { pattern.flags | COCKPIT } else { pattern.flags };
            lights.lights.push(Light { id, flags, placement, guid: Guid::random(), ..pattern.clone() });
        }
    }
    Ok(lights.lights.len() - before)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lights::Preset;

    #[test]
    fn layouts_survive_and_lights_get_their_own_colors() {
        let kit = Neon { colors: Colors::Alternating, center: Vec3::new(0.0, 0.1, 0.2), ..Neon::new(Shape::Underglow, "Kit".into()) };
        let strip = Neon { colors: Colors::Gradient, bundle: 0.5, turn: 90.0, dots: true, cockpit: true, ..Neon::new(Shape::Strip, "Strip".into()) };
        let list = vec![kit, strip.mirrored(), Neon { on: false, ..strip }];
        assert_eq!(from_json(&to_json(&list)).unwrap(), list);
        assert!(from_json("{}").is_err());

        let preset = Preset { id: 7, parameters: vec![(INTENSITY, 3f32.to_le_bytes().to_vec())], trailing: Vec::new() };
        let mut presets = Presets { version: 2, presets: vec![preset], trailing: Vec::new() };
        let light = Light { id: 7, flags: 5, attachment: 1, ..Light::default() };
        let mut lights = Lights { version: 3, lights: vec![light], ..Lights::default() };
        assert_eq!(add(&mut lights, &mut presets, 0, &list).unwrap(), 14 + 5);
        // Two colors in the kit, five steps in the gradient
        assert_eq!((lights.lights.len(), presets.presets.len()), (20, 1 + 2 + 5));
        assert!(lights.lights[1..15].iter().all(|l| l.flags == 5) && lights.lights[15..].iter().all(|l| l.flags == 7));
        assert_eq!(presets.presets.iter().filter(|p| p.parameters.iter().any(|v| v.0 == GLOW && v.1 == [1])).count(), 5);
        assert!(lights.lights[1..].iter().all(|l| l.attachment == 1 && presets.presets.iter().any(|p| p.id == l.id)));
        let again = Presets::parse(&presets.write().unwrap()).unwrap();
        assert_eq!(again.presets, presets.presets);
        assert!(add(&mut lights, &mut Presets::default(), 0, &list).is_err());
        // The car's own lamp takes another color.
        presets.presets[0].parameters.push((COLOR, [1f32; 3].iter().flat_map(|v| v.to_le_bytes()).collect()));
        let own = own_lamps(&lights, &presets);
        assert!(own.iter().any(|g| g.presets.contains(&7) && g.color == Vec3::ONE), "{own:?}");
        recolor(&mut presets, &[7], Vec3::new(1.0, 0.0, 0.5));
        assert!(preset_color(&presets, 7).unwrap().distance(Vec3::new(1.0, 0.0, 0.5)) < 1e-3);
        // All lights of the kit lie on its edge.
        for (p, _) in list[0].points() {
            assert!((p.x.abs() - 0.7).abs() < 1e-4 || ((p.z - 0.2).abs() - 1.3).abs() < 1e-4, "{p}");
        }
    }
}
