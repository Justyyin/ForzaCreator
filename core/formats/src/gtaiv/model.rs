//! Models of GTA IV: vehicles (WFT), objects (WDR) and people (WDD).

use super::rsc::{Resource, TEXTURES, VEHICLE};
use crate::{
    Result, err,
    gtav::model::{Bone, Model, Part, Shader, moved, place_view},
    rage::{Memory, Places, ROOT, read_geometry},
};
use glam::{Mat4, Quat, Vec3};

pub static PLACES: Places = Places {
    drawable: [0x08, 0x0C, 0x10, 0x20, 0x30, 0x40, 0x50],
    model: [0x04, 0x0C, 0x10, 0x14],
    bounds: 16,
    geometry: [0x0C, 0x1C, 0x2C, 0x30, 0x34, 0x38, 0x3C],
    corners: [0x04, 0x0C, 0x10, 0x08, 0x18],
    triangles: [0x04, 0x08],
    second: true,
};

pub(crate) const DIFFUSE: u32 = 0x2B51_70FD;
pub(crate) const SPECULAR: u32 = 0x6087_99C6;
pub(crate) const BUMP: u32 = 0x46B7_C64F;

pub fn drawables(r: &Resource) -> Result<Vec<u64>> {
    match r.kind {
        VEHICLE => Ok(r.pointer(ROOT + 0xB4)?.into_iter().collect()),
        TEXTURES => err("This file holds only textures. Open it as textures"),
        // Objects and people have the same number. A dictionary counts its users where an object has its skeleton.
        _ => {
            let people = r.list(ROOT + 0x18).ok().filter(|l| !l.is_empty() && l.iter().all(|d| r.pointer(d + 0x40).is_ok_and(|m| m.is_some_and(|m| r.list(m).is_ok()))));
            let object = r.pointer(ROOT + 0x40).is_ok_and(|m| m.is_some_and(|m| r.list(m).is_ok_and(|l| !l.is_empty())));
            Ok(if object { vec![ROOT] } else { people.unwrap_or_default() })
        }
    }
}

pub fn skeleton(r: &Resource, at: u64) -> Result<Vec<Bone>> {
    let (Some(bones), count) = (r.pointer(at)?, u64::from(r.u16(at + 0x14)?)) else { return Ok(Vec::new()) };
    let mut out: Vec<Bone> = Vec::new();
    for b in (0..count).map(|i| bones + 0xE0 * i) {
        let turn = Quat::from_array(r.floats(b + 0x40)?);
        let own = Mat4::from_rotation_translation(if turn.length_squared() > 0.5 { turn.normalize() } else { Quat::IDENTITY }, Vec3::from(r.floats::<3>(b + 0x20)?));
        let parent = r.pointer(b + 0x10)?.filter(|p| *p >= bones).map(|p| ((p - bones) / 0xE0) as usize).filter(|p| *p < out.len());
        let name = r.pointer(b)?.map(|p| r.text(p)).transpose()?.unwrap_or_default();
        out.push(Bone { name, tag: r.u16(b + 0x16)?, parent, world: parent.map_or(own, |p| out[p].world * own) });
    }
    Ok(out)
}

/// Where the values of a shader stand: hash of the name, place of the pointer, whether it is a texture
pub fn values(r: &Resource, shader: u64) -> Result<Vec<(u32, u64, bool)>> {
    let count = u64::from(r.u32(shader + 0x1C)?.min(256));
    let (places, kinds, names) = (r.need(shader + 0x14)?, r.need(shader + 0x24)?, r.need(shader + 0x34)?);
    (0..count).map(|i| Ok((r.u32(names + 4 * i)?, places + 4 * i, r.u8(kinds + i)? == 0))).collect()
}

pub fn shaders(r: &Resource, group: u64) -> Result<Vec<Shader>> {
    let mut out = Vec::new();
    for s in r.list(group + 8)? {
        let name = r.pointer(s + 0x44)?.map(|p| r.text(p)).transpose()?.unwrap_or_default();
        let sps = r.pointer(s + 0x48)?.map(|p| r.text(p)).transpose()?.unwrap_or_default().to_lowercase();
        let name = if name.is_empty() { sps.trim_end_matches(".sps").to_owned() } else { name.to_lowercase() };
        let mut shader = Shader { blended: ["glass", "alpha", "decal"].iter().any(|w| name.contains(w) || sps.contains(w)), name, ..Shader::default() };
        for (hash, at, _) in values(r, s)?.into_iter().filter(|v| v.2) {
            let slot = match hash {
                DIFFUSE => &mut shader.diffuse,
                BUMP => &mut shader.bump,
                SPECULAR => &mut shader.specular,
                _ => continue,
            };
            if let Some(texture) = r.pointer(at)? && let Some(text) = r.pointer(texture + 0x14)? {
                let text = r.text(text)?.to_lowercase();
                let text = text.rsplit(['/', ':']).next().unwrap_or(&text);
                *slot = Some(text.trim_end_matches(".dds").to_owned());
            }
        }
        // The paints of the game are shaders of their own and not values.
        shader.slot = ["paint1", "paint2", "paint3"].iter().position(|p| shader.name.contains(p)).map(|i| i as u8 + 1);
        out.push(shader);
    }
    Ok(out)
}

struct Raw {
    shader: usize,
    bone: usize,
    skinned: bool,
    geometry: crate::geometry::Geometry,
}

fn meshes(r: &Resource, drawable: u64) -> Result<Vec<Raw>> {
    let mut out = Vec::new();
    let Some(models) = (0..4).find_map(|i| r.pointer(drawable + 0x40 + 4 * i).ok().flatten()) else { return Ok(out) };
    for model in r.list(models)? {
        let (shader, binding) = (r.pointer(model + 0x10)?, r.u32(model + 0x14)?);
        let (skinned, own) = (binding >> 8 & 0xFF != 0, (binding >> 24) as usize);
        for (i, at) in r.list(model + 4)?.into_iter().enumerate() {
            let shader = shader.map_or(Ok(0), |s| r.u16(s + 2 * i as u64))? as usize;
            out.extend(read_geometry(r, &PLACES, at, own, skinned)?.into_iter().map(|(bone, geometry)| Raw { shader, bone, skinned, geometry }));
        }
    }
    Ok(out)
}

/// Models of the parts a vehicle can lose, wheels too
pub fn children(r: &Resource) -> Result<Vec<u64>> {
    if r.kind != VEHICLE {
        return Ok(Vec::new());
    }
    let (list, count) = (r.pointer(ROOT + 0xD4)?, u64::from(r.u8(ROOT + 0x1F3)?));
    let Some(list) = list else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    for i in 0..count {
        if let Some(child) = r.pointer(list + 4 * i)? && let Some(d) = r.pointer(child + 0x90)? {
            out.push(d);
        }
    }
    Ok(out)
}

fn wheel(shader: &Shader) -> bool {
    ["tire", "tyre", "rims"].iter().any(|w| shader.name.contains(w))
}

pub fn read(r: &Resource) -> Result<Model> {
    let mut out = Model { bones: Vec::new(), shaders: Vec::new(), parts: Vec::new() };
    for drawable in drawables(r)? {
        let bones = r.pointer(drawable + 0x0C)?.map(|s| skeleton(r, s)).transpose()?.unwrap_or_default();
        let first = out.shaders.len();
        if let Some(group) = r.pointer(drawable + 8)? {
            out.shaders.extend(shaders(r, group)?);
        }
        if out.shaders.len() == first {
            out.shaders.push(Shader::default());
        }
        for raw in meshes(r, drawable)? {
            let bone = bones.get(raw.bone);
            let place = bone.filter(|_| !raw.skinned).map_or(Mat4::IDENTITY, |b| b.world);
            let name = bone.map_or_else(|| "model".into(), |b| b.name.clone());
            out.parts.push(Part { name, shader: (first + raw.shader).min(out.shaders.len() - 1), geometry: moved(raw.geometry, place), place: Mat4::IDENTITY, wheel: false });
        }
        out.bones.extend(bones);
    }
    if out.parts.is_empty() {
        return err("There is no model in this file");
    }
    wheels(&mut out, r)?;
    Ok(out)
}

/// The wheel is a model of its own among the parts that come off; it stands on every bone for a wheel.
fn wheels(out: &mut Model, r: &Resource) -> Result<()> {
    let places: Vec<Bone> = out.bones.iter().filter(|b| b.name.to_lowercase().starts_with("wheel_")).cloned().collect();
    if places.is_empty() || out.parts.iter().any(|p| p.name.to_lowercase().starts_with("wheel_")) {
        return Ok(());
    }
    for child in children(r)? {
        let Ok(found) = meshes(r, child) else { continue };
        if !found.iter().any(|m| out.shaders.get(m.shader).is_some_and(wheel)) {
            continue;
        }
        for bone in &places {
            let right = bone.name.to_lowercase().starts_with("wheel_r");
            let turn = if right { Mat4::from_rotation_z(std::f32::consts::PI) } else { Mat4::IDENTITY };
            for raw in &found {
                let shader = raw.shader.min(out.shaders.len() - 1);
                out.parts.push(Part { name: bone.name.clone(), shader, geometry: moved(raw.geometry.clone(), Mat4::IDENTITY), place: place_view(bone.world * turn), wheel: true });
            }
        }
        break;
    }
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use super::{super::rsc::{DRAWABLE, Maker}, *};

    pub fn drawable(m: &mut Maker, graphics: &mut Vec<u8>, at: u32, names: &[(&str, &str)], numbers: &[u16], bones: &[(&str, i32, [f32; 3])]) {
        if !names.is_empty() {
            let shaders: Vec<u32> = names
                .iter()
                .map(|(shader, texture)| {
                    let name = m.add(format!("{shader}\0").as_bytes());
                    let text = m.add(format!("{texture}\0").as_bytes());
                    let mut t = [0u8; 0x1C];
                    t[0x14..0x18].copy_from_slice(&text.to_le_bytes());
                    let t = m.add(&t);
                    let (places, kinds, hashes) = (m.add(&t.to_le_bytes()), m.add(&[0]), m.add(&DIFFUSE.to_le_bytes()));
                    let mut s = [0u8; 0x60];
                    for (o, v) in [(0x14, places), (0x1C, 1), (0x24, kinds), (0x34, hashes), (0x44, name)] {
                        s[o..o + 4].copy_from_slice(&u32::to_le_bytes(v));
                    }
                    m.add(&s)
                })
                .collect();
            let group = m.add(&[0; 0x50]);
            m.list(group + 8, &shaders);
            m.put(at + 8, &group.to_le_bytes());
        }
        if !bones.is_empty() {
            let texts: Vec<u32> = bones.iter().map(|b| m.add(format!("{}\0", b.0).as_bytes())).collect();
            let list = m.add(&vec![0; 0xE0 * bones.len()]);
            for (i, (_, parent, place)) in bones.iter().enumerate() {
                let b = list + 0xE0 * i as u32;
                m.put(b, &texts[i].to_le_bytes());
                if *parent >= 0 {
                    m.put(b + 0x10, &(list + 0xE0 * *parent as u32).to_le_bytes());
                }
                m.put(b + 0x20, &place.map(f32::to_le_bytes).concat());
                m.put(b + 0x4C, &1f32.to_le_bytes());
            }
            let s = m.add(&[0; 0x40]);
            m.put(s, &list.to_le_bytes());
            m.put(s + 0x14, &(bones.len() as u16).to_le_bytes());
            m.put(at + 0x0C, &s.to_le_bytes());
        }
        let geometries: Vec<u32> = numbers
            .iter()
            .map(|_| {
                // Position, normal, color and one place on the texture: 36 bytes
                let layout = m.add(&[0x59u32.to_le_bytes(), 36u32.to_le_bytes(), (6u32 | 6 << 12 | 9 << 16 | 5 << 24).to_le_bytes(), [0; 4]].concat());
                graphics.resize(graphics.len().next_multiple_of(16), 0);
                let points = 0x6000_0000 | graphics.len() as u32;
                for p in [Vec3::ZERO, Vec3::Y, Vec3::Z] {
                    graphics.extend(p.to_array().into_iter().chain([1.0, 0.0, 0.0]).flat_map(f32::to_le_bytes));
                    graphics.extend([255; 4]);
                    graphics.extend([0.25f32, 0.75].map(f32::to_le_bytes).concat());
                }
                graphics.resize(graphics.len().next_multiple_of(16), 0);
                let list = 0x6000_0000 | graphics.len() as u32;
                graphics.extend([0, 0, 1, 0, 2, 0]);
                let vb = m.add(&[0; 0x40]);
                for (o, v) in [(4, 3), (8, points), (0x0C, 36), (0x10, layout), (0x18, points)] {
                    m.put(vb + o, &u32::to_le_bytes(v));
                }
                let ib = m.add(&[0; 0x30]);
                m.put(ib + 4, &3u32.to_le_bytes());
                m.put(ib + 8, &list.to_le_bytes());
                let g = m.add(&[0; 0x50]);
                m.put(g + 0x0C, &vb.to_le_bytes());
                m.put(g + 0x1C, &ib.to_le_bytes());
                g
            })
            .collect();
        let numbers = m.add(&numbers.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<_>>());
        let spheres = m.add(&vec![0; 16 * (geometries.len() + 1)]);
        let model = m.add(&[0; 0x20]);
        m.list(model + 4, &geometries);
        m.put(model + 0x0C, &spheres.to_le_bytes());
        m.put(model + 0x10, &numbers.to_le_bytes());
        let models = m.add(&[0; 0x10]);
        m.list(models, &[model]);
        m.put(at + 0x40, &models.to_le_bytes());
    }

    /// A car of a few triangles
    pub fn wft() -> Vec<u8> {
        let (mut m, mut graphics) = (Maker::new(0x200), Vec::new());
        let body = m.add(&[0; 0x90]);
        let bones = [("chassis", -1, [0.0; 3]), ("wheel_lf", 0, [-0.8, 1.4, 0.3]), ("wheel_rf", 0, [0.8, 1.4, 0.3]), ("wheel_lr", 0, [-0.8, -1.4, 0.3]), ("wheel_rr", 0, [0.8, -1.4, 0.3])];
        let names = [("gta_vehicle_paint1", "body"), ("gta_vehicle_vehglass", "glass"), ("gta_vehicle_mesh", "detail"), ("gta_vehicle_tire", "tire")];
        drawable(&mut m, &mut graphics, body, &names, &[0, 1, 2, 2], &bones);
        m.put(0x5000_00B4, &body.to_le_bytes());
        let wheel = m.add(&[0; 0x90]);
        drawable(&mut m, &mut graphics, wheel, &[], &[2, 3], &[]);
        let child = m.add(&[0; 0xA0]);
        m.put(child + 0x90, &wheel.to_le_bytes());
        let list = m.add(&child.to_le_bytes());
        m.put(0x5000_00D4, &list.to_le_bytes());
        m.put(0x5000_01F3, &[1]);
        Resource::new(VEHICLE, m.data, &graphics).write().unwrap()
    }

    #[test]
    fn a_car_is_read_with_its_wheels() {
        let r = Resource::read(&wft()).unwrap();
        let model = read(&r).unwrap();
        assert_eq!((model.is_vehicle(), model.shaders[0].slot, model.shaders[1].blended, model.shaders[2].diffuse.as_deref()), (true, Some(1), true, Some("detail")));
        let wheels: Vec<&Part> = model.parts.iter().filter(|p| p.wheel).collect();
        assert_eq!((wheels.len(), model.parts.len()), (8, 12));
        assert!(wheels[0].name == "wheel_lf" && wheels[0].place.w_axis.truncate().distance(Vec3::new(0.8, 0.3, 1.4)) < 1e-5);
        assert_eq!((model.parts[0].geometry.uvs[0][0], model.parts[0].geometry.normals[0]), (glam::Vec2::new(0.25, 0.25), Vec3::NEG_X));
        let (mut m, mut graphics) = (Maker::new(0x90), Vec::new());
        drawable(&mut m, &mut graphics, 0x5000_0000, &[("gta_default", "wall")], &[0], &[]);
        assert_eq!(read(&Resource::new(DRAWABLE, m.data, &graphics)).unwrap().parts.len(), 1);
        for i in (0..r.data.len().min(6000)).step_by(3) {
            let mut bad = r.clone();
            bad.data[i] ^= 0x5F;
            let _ = read(&bad);
        }
    }
}
