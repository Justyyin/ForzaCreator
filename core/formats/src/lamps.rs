//! Lights for a new headlight or taillight model: copies of the car's own lights, attached to that model.

use crate::{
    Result,
    codec::Guid,
    err,
    lights::{Attachment, Light, Lights, Placement, Preset, Presets},
    scene::file_name,
};
use glam::{Quat, Vec3, Vec4};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Low,
    High,
    Glow,
    OtherFront,
    Tail,
    Brake,
    Reverse,
    Indicator,
    OtherRear,
}

pub const FRONT: [(Kind, &str); 4] =
    [(Kind::Low, "Low beam"), (Kind::High, "High beam"), (Kind::Glow, "Lamp glow"), (Kind::OtherFront, "Other headlight lights")];
pub const REAR: [(Kind, &str); 5] = [
    (Kind::Tail, "Taillight"),
    (Kind::Brake, "Brake light"),
    (Kind::Reverse, "Reverse light"),
    (Kind::Indicator, "Rear indicator"),
    (Kind::OtherRear, "Other rear lights"),
];

/// A lamp of the car that lights can be copied from
#[derive(Debug, Clone, PartialEq)]
pub struct Donor {
    /// Number of its attachment
    pub attachment: u32,
    pub path: String,
    pub rear: bool,
    /// Middle of its lights
    pub anchor: Vec3,
    /// Number of the light and what it does
    pub lights: Vec<(usize, Kind)>,
}

impl Donor {
    pub fn name(&self) -> &str {
        let name = file_name(&self.path);
        name.strip_suffix(".modelbin").unwrap_or(name)
    }
    pub fn count(&self, kind: Kind) -> usize {
        self.lights.iter().filter(|l| l.1 == kind).count()
    }
    /// -1 left, 0 middle, 1 right
    pub fn side(&self) -> i32 {
        side(self.anchor.x)
    }
}

fn side(x: f32) -> i32 {
    if x < -0.05 { -1 } else { i32::from(x > 0.05) }
}

/// Lights the user adds to one model
#[derive(Debug, Clone, PartialEq)]
pub struct Set {
    pub rear: bool,
    /// Path of the donor, or nothing for the one on the same side
    pub donor: Option<String>,
    pub receiver: String,
    pub bone: u16,
    pub kinds: Vec<Kind>,
    /// Middle of the new lights
    pub at: Vec3,
    /// Degrees to the right and upwards
    pub aim: [f32; 2],
    /// As shown on the screen; nothing keeps the color of the car
    pub color: Option<Vec3>,
    pub strength: f32,
}

impl Set {
    pub fn new(rear: bool, receiver: &str, bone: u16, at: Vec3) -> Self {
        let kinds = if rear { vec![Kind::Tail, Kind::Brake, Kind::Reverse, Kind::Indicator] } else { vec![Kind::Low, Kind::High] };
        Self { rear, donor: None, receiver: receiver.into(), bone, kinds, at, aim: [0.0; 2], color: None, strength: 1.0 }
    }

    pub fn donor<'a>(&self, donors: &'a [Donor]) -> Option<&'a Donor> {
        match &self.donor {
            Some(path) => donors.iter().find(|d| d.path == *path),
            None => {
                let useful = |d: &&Donor| d.rear == self.rear;
                let own = side(self.at.x);
                donors.iter().filter(useful).min_by_key(|d| (d.side() != own, usize::MAX - self.kinds.iter().filter(|k| d.count(**k) > 0).count()))
            }
        }
    }

    /// The same on the other side of the car
    pub fn mirrored(&self, models: &[String]) -> Self {
        let other = |path: &str| {
            let (folder, leaf) = path.split_at(path.len() - file_name(path).len());
            let swapped = swap_side(leaf)?;
            let wanted = format!("{folder}{swapped}");
            models.iter().find(|m| m.eq_ignore_ascii_case(&wanted)).cloned()
        };
        let mut new = self.clone();
        new.at.x = -new.at.x;
        new.aim[0] = -new.aim[0];
        new.receiver = other(&self.receiver).unwrap_or_else(|| self.receiver.clone());
        new.donor = self.donor.as_deref().and_then(other);
        new
    }
}

/// "headlightL_a" becomes "headlightR_a".
fn swap_side(leaf: &str) -> Option<String> {
    let b = leaf.as_bytes();
    let at = (1..b.len()).rev().find(|i| {
        let ends = b.get(i + 1).is_none_or(|n| matches!(n, b'_' | b'.' | b'-'));
        let starts = b[i - 1] == b'_' || b[*i].is_ascii_uppercase() || b[i - 1].is_ascii_alphabetic();
        ends && starts && matches!(b[*i], b'L' | b'R' | b'l' | b'r')
    })?;
    let new = match b[at] {
        b'L' => "R",
        b'R' => "L",
        b'l' => "r",
        _ => "l",
    };
    Some(format!("{}{new}{}", &leaf[..at], &leaf[at + 1..]))
}

const TYPE: u8 = 0x01;
const COLOR: u8 = 0x02;
const RANGE: u8 = 0x03;
const INTENSITY: u8 = 0x04;
const GLOW_BRIGHTNESS: u8 = 0x10;
const GLOW_COLOR: u8 = 0x11;

fn value(preset: &Preset, key: u8, part: usize) -> Option<f32> {
    let data = &preset.parameters.iter().find(|p| p.0 == key)?.1;
    Some(f32::from_le_bytes(data.get(part * 4..part * 4 + 4)?.try_into().ok()?))
}

/// What a light does. The files do not say it in words, so names come first, then the color and the reach.
fn kinds(lights: &Lights, presets: &Presets, members: &[usize], rear: bool) -> Vec<(usize, Kind)> {
    let preset = |i: usize| presets.presets.iter().find(|p| p.id == lights.lights[i].id);
    let word = |i: usize, words: &[&str]| {
        let light = &lights.lights[i];
        let (name, leaf) = (light.preset.to_lowercase(), file_name(lights.model_path(light)).to_lowercase());
        words.iter().any(|w| name.contains(w)) || words.iter().any(|w| leaf.contains(w))
    };
    let color = |i: usize| preset(i).and_then(|p| Some(Vec3::new(value(p, COLOR, 0)?, value(p, COLOR, 1)?, value(p, COLOR, 2)?))).unwrap_or(Vec3::ONE);
    let amber = |c: Vec3| c.x > 0.0 && c.y > c.x * 0.08 && c.y < c.x * 0.7 && c.z < c.x * 0.2;
    let red = |c: Vec3| c.x > 0.0 && c.y <= c.x * 0.08 && c.z < c.x * 0.2;
    let power = |i: usize| preset(i).map_or(0.0, |p| value(p, INTENSITY, 0).unwrap_or(0.0).max(value(p, GLOW_BRIGHTNESS, 0).unwrap_or(0.0)));
    let reach = |i: usize| preset(i).and_then(|p| value(p, RANGE, 0)).unwrap_or(0.0);
    let beam = |i: usize| preset(i).and_then(|p| p.parameters.iter().find(|v| v.0 == TYPE)).is_some_and(|v| matches!(v.1.first(), Some(1 | 3))) && reach(i) >= 8.0;
    // Brake lights are the stronger ones of the red settings, high beams reach further than low ones.
    let limit = |all: Vec<f32>| {
        let (low, high) = all.iter().fold((f32::MAX, f32::MIN), |r, v| (r.0.min(*v), r.1.max(*v)));
        if high > low * 1.15 { (low + high) / 2.0 } else { f32::INFINITY }
    };
    let strong = limit(members.iter().filter(|i| red(color(**i))).map(|i| power(*i)).collect());
    let far = limit(members.iter().filter(|i| beam(**i)).map(|i| reach(*i)).collect());
    let kind = |i: usize| {
        let c = color(i);
        if rear {
            if word(i, &["indicator", "turn"]) {
                Kind::Indicator
            } else if word(i, &["reverse"]) {
                Kind::Reverse
            } else if word(i, &["brake", "chmsl"]) {
                Kind::Brake
            } else if amber(c) {
                Kind::Indicator
            } else if red(c) {
                if power(i) > strong { Kind::Brake } else { Kind::Tail }
            } else if c.min_element() > c.max_element() * 0.4 {
                Kind::Reverse
            } else {
                Kind::OtherRear
            }
        } else if word(i, &["highbeam", "high_beam"]) {
            Kind::High
        } else if word(i, &["lowbeam", "low_beam"]) {
            Kind::Low
        } else if amber(c) || red(c) || word(i, &["indicator", "fog", "drl"]) {
            Kind::OtherFront
        } else if beam(i) {
            if reach(i) > far { Kind::High } else { Kind::Low }
        } else {
            Kind::Glow
        }
    };
    members.iter().map(|i| (*i, kind(*i))).collect()
}

/// The lamps of a car that have lights
pub fn donors(lights: &Lights, presets: &Presets) -> Vec<Donor> {
    const REAR_NAMES: [&str; 6] = ["taillight", "chmsl", "reverse", "indicatorr", "bumperr", "indicator_r"];
    let lamp = ["headlight", "taillight", "chmsl", "reverse", "indicator", "foglight", "sidemarker"];
    let mut all = Vec::new();
    for (number, attachment) in lights.attachments.iter().enumerate() {
        let leaf = file_name(&attachment.path).to_lowercase();
        if !lamp.iter().any(|l| leaf.contains(l)) {
            continue;
        }
        let members: Vec<usize> = (0..lights.lights.len()).filter(|i| lights.lights[*i].attachment as usize == number).collect();
        if members.is_empty() {
            continue;
        }
        let anchor = members.iter().map(|i| lights.lights[*i].placement.position.truncate()).sum::<Vec3>() / members.len() as f32;
        let rear = REAR_NAMES.iter().any(|r| leaf.contains(r)) || !leaf.contains("headlight") && anchor.z < 0.0;
        all.push(Donor { attachment: number as u32, path: attachment.path.clone(), rear, anchor, lights: kinds(lights, presets, &members, rear) });
    }
    all
}

/// Place of the new lights: number of the copied one, position and rotation
pub fn placed(set: &Set, donor: &Donor, lights: &[Placement]) -> Vec<(usize, Kind, Placement)> {
    // Left and right are mirrored, so that a lamp for the other side shines outwards again.
    let other = donor.side() != 0 && side(set.at.x) == -donor.side();
    let [right, up] = if donor.rear { [-set.aim[0], set.aim[1]] } else { [set.aim[0], -set.aim[1]] };
    let turn = Quat::from_rotation_y(right.to_radians()) * Quat::from_rotation_x(up.to_radians());
    let anchor = if other { Vec3::new(-donor.anchor.x, donor.anchor.y, donor.anchor.z) } else { donor.anchor };
    let wanted = donor.lights.iter().filter(|l| set.kinds.contains(&l.1));
    let each = wanted.filter_map(|(i, kind)| {
        let old = *lights.get(*i)?;
        let old = if other { old.mirrored() } else { old };
        let place = |p: Vec4| (set.at + turn * (p.truncate() - anchor)).extend(p.w);
        let rotate = |r: Vec4| {
            let q = if r.length_squared() > 1e-6 { Quat::from_vec4(r).normalize() } else { Quat::IDENTITY };
            Vec4::from((turn * q).normalize())
        };
        let new = Placement {
            position: place(old.position),
            rotation: rotate(old.rotation),
            damage_position: place(old.damage_position),
            damage_rotation: rotate(old.damage_rotation),
        };
        Some((*i, *kind, new))
    });
    each.collect()
}

/// Adds the lights of a set to the files of the car. Returns how many were added.
pub fn add(lights: &mut Lights, presets: &mut Presets, donors: &[Donor], set: &Set) -> Result<usize> {
    let name = file_name(&set.receiver);
    let Some(donor) = set.donor(donors) else { return err(format!("There is no lamp to copy for {name}")) };
    let places: Vec<Placement> = lights.lights.iter().map(|l| l.placement).collect();
    let new = placed(set, donor, &places);
    if new.is_empty() {
        return err(format!("{} has none of the lights chosen for {name}", donor.name()));
    }
    let known = lights.attachments.iter().position(|a| a.path.eq_ignore_ascii_case(&set.receiver));
    let attachment = known.unwrap_or_else(|| {
        lights.attachments.push(Attachment { path: set.receiver.clone(), bone: set.bone });
        lights.attachments.len() - 1
    }) as u32;
    let mut copies: Vec<(u32, u32)> = Vec::new();
    for (i, _, placement) in &new {
        let old = lights.lights[*i].clone();
        let mut id = old.id;
        if set.color.is_some() || (set.strength - 1.0).abs() > 0.005 {
            id = match copies.iter().find(|c| c.0 == old.id) {
                Some(c) => c.1,
                None => {
                    let Some(preset) = presets.presets.iter().find(|p| p.id == old.id) else {
                        return err(format!("{} has a light without a setting, so its color and strength cannot be changed", donor.name()));
                    };
                    let preset = changed(preset, set, presets);
                    copies.push((old.id, preset.id));
                    presets.presets.push(preset);
                    copies[copies.len() - 1].1
                }
            };
        }
        lights.lights.push(Light { id, attachment, placement: *placement, guid: Guid::random(), ..old });
    }
    Ok(new.len())
}

fn changed(old: &Preset, set: &Set, presets: &Presets) -> Preset {
    let mut new = old.clone();
    new.id = u32::from_le_bytes(Guid::random().0[..4].try_into().expect("four bytes"));
    while presets.presets.iter().any(|p| p.id == new.id) {
        new.id = new.id.wrapping_add(1);
    }
    for (key, data) in &mut new.parameters {
        match *key {
            COLOR | GLOW_COLOR if data.len() == 12 => {
                if let Some(color) = set.color {
                    let linear = color.clamp(Vec3::ZERO, Vec3::ONE).powf(2.2);
                    *data = linear.to_array().iter().flat_map(|v| v.to_le_bytes()).collect();
                }
            }
            INTENSITY | GLOW_BRIGHTNESS if data.len() == 4 => {
                let v = f32::from_le_bytes(data[..].try_into().expect("four bytes"));
                *data = (v * set.strength).to_le_bytes().to_vec();
            }
            _ => {}
        }
    }
    new
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preset(id: u32, kind: u32, color: [f32; 3], range: f32, power: f32) -> Preset {
        let color = color.iter().flat_map(|v| v.to_le_bytes()).collect();
        let parameters = vec![(TYPE, kind.to_le_bytes().to_vec()), (COLOR, color), (RANGE, range.to_le_bytes().to_vec()), (INTENSITY, power.to_le_bytes().to_vec())];
        Preset { id, parameters, trailing: Vec::new() }
    }

    fn car() -> (Lights, Presets) {
        let red = [1.0, 0.01, 0.0];
        let list = vec![
            preset(1, 1, [1.0; 3], 40.0, 5.0),
            preset(2, 1, [1.0; 3], 90.0, 9.0),
            preset(3, 2, [1.0; 3], 0.5, 1.0),
            preset(4, 2, red, 2.0, 1.0),
            preset(5, 2, red, 2.0, 4.0),
            preset(6, 2, [1.0, 0.9, 0.8], 3.0, 2.0),
            preset(7, 2, [1.0, 0.3, 0.0], 3.0, 2.0),
        ];
        let light = |id: u32, attachment: u32, x: f32, z: f32| {
            let position = Vec4::new(x, 0.7, z, 1.0);
            let placement = Placement { position, damage_position: position, ..Placement::default() };
            Light { id, flags: 1, attachment, placement, preset: "p".into(), ..Light::default() }
        };
        let paths = ["scene/headlightL_a.modelbin", "scene/taillightR_a.modelbin", "scene/body.modelbin"];
        let lights = Lights {
            version: 3,
            attachments: paths.map(|p| Attachment { path: p.into(), bone: 4 }).to_vec(),
            lights: vec![
                light(1, 0, -0.8, 2.0),
                light(2, 0, -0.6, 2.0),
                light(3, 0, -0.7, 2.0),
                light(4, 1, 0.7, -2.0),
                light(5, 1, 0.7, -2.0),
                light(6, 1, 0.6, -2.0),
                light(7, 1, 0.8, -2.0),
            ],
            ..Lights::default()
        };
        (lights, Presets { version: 2, presets: list, trailing: Vec::new() })
    }

    #[test]
    fn functions_are_told_apart() {
        let (lights, presets) = car();
        let all = donors(&lights, &presets);
        assert_eq!(all.len(), 2);
        assert!(!all[0].rear && all[1].rear);
        assert_eq!(all[0].lights, [(0, Kind::Low), (1, Kind::High), (2, Kind::Glow)]);
        assert_eq!(all[1].lights, [(3, Kind::Tail), (4, Kind::Brake), (5, Kind::Reverse), (6, Kind::Indicator)]);
        assert_eq!((all[0].side(), all[1].side(), all[1].name()), (-1, 1, "taillightR_a"));
    }

    #[test]
    fn sets_are_copied_onto_the_new_model() {
        let (mut lights, mut presets) = car();
        let all = donors(&lights, &presets);
        let mut set = Set::new(false, "scene/new_headlightL.modelbin", 9, Vec3::new(-0.7, 0.9, 1.5));
        assert_eq!(add(&mut lights, &mut presets, &all, &set).unwrap(), 2);
        // Unchanged lights keep their setting, so they switch with the original.
        assert_eq!((lights.lights[7].id, lights.lights[8].id, presets.presets.len()), (1, 2, 7));
        assert_eq!(lights.attachments[3], Attachment { path: set.receiver.clone(), bone: 9 });
        assert!(lights.lights[7].placement.position.truncate().distance(Vec3::new(-0.8, 0.9, 1.5)) < 1e-5);

        // On the other side with another color
        let models = ["scene/new_headlightL.modelbin", "scene/new_headlightR.modelbin"].map(String::from);
        set.aim = [10.0, 0.0];
        set.color = Some(Vec3::new(1.0, 0.0, 0.0));
        set.strength = 0.5;
        let set = set.mirrored(&models);
        assert_eq!((set.receiver.as_str(), set.aim[0]), (models[1].as_str(), -10.0));
        assert_eq!(add(&mut lights, &mut presets, &all, &set).unwrap(), 2);
        assert_eq!((lights.attachments.len(), presets.presets.len()), (5, 9));
        let new = &lights.lights[9];
        assert!(new.placement.position.x > 0.75 && new.attachment == 4, "{new:?}");
        let own = presets.presets.iter().find(|p| p.id == new.id).unwrap();
        assert_eq!((value(own, COLOR, 1), value(own, INTENSITY, 0), value(own, RANGE, 0)), (Some(0.0), Some(2.5), Some(40.0)));
        let forward = Quat::from_vec4(new.placement.rotation) * Vec3::Z;
        assert!(forward.x < -0.15 && forward.z > 0.9, "{forward}");
        // Both files can be read again.
        assert_eq!(Lights::parse(&lights.write().unwrap()).unwrap(), lights);
        let none = Set { kinds: vec![Kind::OtherFront], ..set };
        assert!(add(&mut lights, &mut presets, &all, &none).is_err());
    }

    #[test]
    fn sides_are_swapped_in_names() {
        assert_eq!(swap_side("headlightL_a.modelbin").as_deref(), Some("headlightR_a.modelbin"));
        assert_eq!(swap_side("lamp_r.modelbin").as_deref(), Some("lamp_l.modelbin"));
        assert_eq!(swap_side("body_a.modelbin"), None);
    }
}
