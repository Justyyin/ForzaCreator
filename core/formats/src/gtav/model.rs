//! Models of GTA V: vehicles and other things that move (YFT), objects (YDR) and clothes (YDD).

use super::{joaat, rsc::{ROOT, Resource}};
use crate::{Error, Result, err, geometry::Geometry, gtasa::to_view};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use std::collections::HashMap;

const MOST_TRIANGLES: usize = 10_000_000;

#[derive(Clone, Debug)]
pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    tag: u16,
    pub world: Mat4,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shader {
    /// `vehicle_paint3`, or its hash when it is not known
    pub name: String,
    pub blended: bool,
    pub diffuse: Option<String>,
    pub bump: Option<String>,
    pub specular: Option<String>,
    /// Which color of the car it takes: 1 body, 2 second, 4 rims, 6 trim, 7 dashboard
    pub slot: Option<u8>,
    pub color: Option<[f32; 3]>,
}

pub struct Part {
    pub name: String,
    pub shader: usize,
    /// Around its place, in the axes of this app
    pub geometry: Geometry,
    pub place: Mat4,
    pub wheel: bool,
}

pub struct Model {
    pub bones: Vec<Bone>,
    pub shaders: Vec<Shader>,
    pub parts: Vec<Part>,
}

const SHADERS: &[&str] = &[
    "vehicle_paint1", "vehicle_paint1_enveff", "vehicle_paint2", "vehicle_paint2_enveff", "vehicle_paint3", "vehicle_paint3_enveff", "vehicle_paint3_lvr", "vehicle_paint4", "vehicle_paint4_enveff", "vehicle_paint4_emissive", "vehicle_paint5_enveff", "vehicle_paint6",
    "vehicle_paint6_enveff", "vehicle_paint7", "vehicle_paint7_enveff", "vehicle_paint8", "vehicle_paint9", "vehicle_mesh", "vehicle_mesh_enveff", "vehicle_mesh2_enveff", "vehicle_vehglass", "vehicle_vehglass_inner", "vehicle_vehglass_crack", "vehicle_tire", "vehicle_tire_emissive",
    "vehicle_interior", "vehicle_interior2", "vehicle_dash_emissive", "vehicle_dash_emissive_opaque", "vehicle_lightsemissive", "vehicle_lightsemissive_siren", "vehicle_licenseplate", "vehicle_badges", "vehicle_decal", "vehicle_decal2", "vehicle_shuts", "vehicle_cutout", "vehicle_blurredrotor",
    "vehicle_blurredrotor_emissive", "vehicle_track", "vehicle_track2", "vehicle_track_ammo", "vehicle_track_emissive", "vehicle_track_siren", "vehicle_cloth", "vehicle_cloth2", "vehicle_generic", "vehicle_basic", "vehicle_apply_damage", "default", "default_spec", "normal", "normal_spec", "normal_spec_alpha", "spec", "emissive", "emissivenight", "glass", "glass_pv", "decal", "decal_normal_only", "cutout", "alpha", "ped", "ped_default", "ped_decal", "ped_hair_cutout_alpha", "ped_hair_spiked", "ped_cloth", "ped_wrinkle", "weapon_normal_spec_palette", "weapon_normal_spec_detail_palette", "trees", "grass",
];

/// The drawables of a file, first the main one
pub fn drawables(r: &Resource) -> Result<Vec<u64>> {
    match r.version {
        162 => Ok(r.pointer(ROOT + 0x30)?.into_iter().collect()),
        // Objects and clothes have the same version; only the list of clothes stands where an object has none.
        165 => {
            let clothes = r.list(ROOT + 0x30).ok().filter(|l| !l.is_empty() && l.iter().all(|d| r.pointer(d + 0x10).is_ok() && r.pointer(d + 0x50).is_ok_and(|m| m.is_some_and(|m| r.list(m).is_ok()))));
            let object = r.pointer(ROOT + 0x50).is_ok_and(|m| m.is_some_and(|m| r.list(m).is_ok_and(|l| !l.is_empty())));
            Ok(if object { vec![ROOT] } else { clothes.unwrap_or_default() })
        }
        13 => err("This file holds only textures. Open it as textures"),
        v => err(format!("Files of version {v} cannot be read. GTA V Enhanced has others than the older game FiveM uses")),
    }
}

fn skeleton(r: &Resource, at: u64) -> Result<Vec<Bone>> {
    let (Some(bones), count) = (r.pointer(at + 0x20)?, u64::from(r.u16(at + 0x5E)?)) else { return Ok(Vec::new()) };
    let mut out: Vec<Bone> = Vec::new();
    for b in (0..count).map(|i| bones + 0x50 * i) {
        let own = Mat4::from_scale_rotation_translation(Vec3::from(r.floats::<3>(b + 0x20)?), Quat::from_array(r.floats(b)?).normalize(), Vec3::from(r.floats::<3>(b + 0x10)?));
        let parent = usize::try_from(r.u16(b + 0x32)? as i16).ok().filter(|p| *p < out.len());
        let name = r.pointer(b + 0x38)?.map(|p| r.text(p)).transpose()?.unwrap_or_default();
        out.push(Bone { name, tag: r.u16(b + 0x44)?, parent, world: parent.map_or(own, |p| out[p].world * own) });
    }
    Ok(out)
}

fn shaders(r: &Resource, group: u64) -> Result<Vec<Shader>> {
    let mut out = Vec::new();
    for s in r.list(group + 0x10)? {
        let (values, count, bucket) = (r.need(s)?, u64::from(r.u8(s + 0x10)?), r.u8(s + 0x11)?);
        let list = (0..count).map(|i| Ok((r.u8(values + 16 * i)?, r.pointer(values + 16 * i + 8)?))).collect::<Result<Vec<_>>>()?;
        // The numbers follow the list, and the hashes of the names follow the numbers.
        let names = values + 16 * count + 16 * list.iter().map(|v| u64::from(v.0)).sum::<u64>();
        let hash = r.u32(s + 0x18)?;
        let known = SHADERS.iter().find(|n| joaat(&format!("{n}.sps")) == hash);
        let mut shader = Shader { name: known.map_or_else(|| format!("{hash:08X}"), |n| (*n).into()), blended: bucket == 1, ..Shader::default() };
        for (i, (kind, at)) in list.iter().enumerate() {
            let Some(at) = at else { continue };
            let name = r.u32(names + 4 * i as u64)?;
            if *kind == 0 {
                let slot = [("DiffuseSampler", &mut shader.diffuse), ("BumpSampler", &mut shader.bump), ("SpecSampler", &mut shader.specular)].into_iter().find(|n| joaat(n.0) == name);
                if let Some((_, slot)) = slot && let Some(text) = r.pointer(at + 0x28)? {
                    *slot = Some(r.text(text)?.to_lowercase());
                }
            } else if name == joaat("matDiffuseColor") {
                let c = r.floats::<3>(*at)?;
                // A color of (2, n, n) means the color number n of the car.
                shader.slot = (c[0] == 2.0 && c[1] == c[2] && (1.0..=7.0).contains(&c[1])).then_some(c[1] as u8);
                shader.color = Some(c).filter(|c| shader.slot.is_none() && c.iter().all(|v| (0.0..=1.0).contains(v)));
            }
        }
        out.push(shader);
    }
    Ok(out)
}

struct Raw {
    shader: usize,
    bone: usize,
    skinned: bool,
    geometry: Geometry,
}

fn half(b: [u8; 2]) -> f32 {
    let h = u16::from_le_bytes(b);
    let (sign, e, m) = (if h >> 15 == 1 { -1.0 } else { 1.0 }, i32::from(h >> 10 & 31), f32::from(h & 1023));
    sign * if e == 0 { m * 2f32.powi(-24) } else { (1.0 + m / 1024.0) * 2f32.powi(e - 15) }
}

/// Triangles by the bone they hang on most
fn geometry(r: &Resource, at: u64, own: usize, skinned: bool) -> Result<Vec<(usize, Geometry)>> {
    let (vb, ib) = (r.need(at + 0x18)?, r.need(at + 0x38)?);
    let (stride, count) = (r.u16(vb + 8)? as usize, r.u32(vb + 0x18)? as usize);
    let layout = r.need(vb + 0x30)?;
    let (flags, kinds) = (r.u32(layout)?, r.u64(layout + 8)?);
    let (mut offset, mut fields) = (0, [None; 16]);
    for (i, field) in fields.iter_mut().enumerate().filter(|f| flags >> f.0 & 1 == 1) {
        let kind = (kinds >> (4 * i) & 15) as u8;
        *field = Some((offset, kind));
        offset += match kind {
            1 | 2 | 8 | 9 | 10 => 4,
            3 | 5 => 8,
            6 => 12,
            7 => 16,
            _ => return err("The corners of the model are stored in an unknown way"),
        };
    }
    let Some((0, 6)) = fields[0] else { return err("The model has no positions") };
    if stride < offset || stride == 0 {
        return err("The model is damaged");
    }
    let data = r.at(r.need(vb + 0x10)?, count.checked_mul(stride).ok_or_else(|| Error("The model is damaged".into()))?)?;
    let corners = r.u32(ib + 8)? as usize / 3 * 3;
    if corners / 3 > MOST_TRIANGLES {
        return err("The model has too many triangles");
    }
    let list: Vec<usize> = r.at(r.need(ib + 0x10)?, corners * 2)?.as_chunks::<2>().0.iter().map(|b| usize::from(u16::from_le_bytes(*b))).collect();
    if list.iter().any(|i| *i >= count) {
        return err("The model is damaged: a triangle has no corner");
    }
    let used: Vec<u16> = match r.pointer(at + 0x68)? {
        Some(p) => (0..u64::from(r.u16(at + 0x72)?)).map(|i| r.u16(p + 2 * i)).collect::<Result<_>>()?,
        None => Vec::new(),
    };
    let float = |v: &[u8], o: usize| f32::from_le_bytes(v[o..o + 4].try_into().unwrap());
    let point = |v: &[u8], o: usize| Vec3::new(float(v, o), float(v, o + 4), float(v, o + 8));
    let corner = |i: usize| &data[i * stride..(i + 1) * stride];
    let bone = |v: &[u8]| {
        let (Some((w, _)), Some((b, _))) = (fields[1], fields[2]) else { return own };
        let most = (0..4).max_by_key(|k| (v[w + k], 4 - k)).expect("four");
        used.get(v[b + most] as usize).map_or(v[b + most] as usize, |b| *b as usize)
    };
    let mut out: Vec<(usize, Geometry, HashMap<usize, u32>)> = Vec::new();
    for t in list.as_chunks::<3>().0 {
        let bone = if skinned { bone(corner(t[0])) } else { own };
        let slot = out.iter().position(|o| o.0 == bone).unwrap_or_else(|| {
            out.push((bone, Geometry { uvs: vec![Vec::new()], ..Geometry::default() }, HashMap::new()));
            out.len() - 1
        });
        let (_, g, known) = &mut out[slot];
        for i in t {
            let index = *known.entry(*i).or_insert_with(|| {
                let v = corner(*i);
                g.positions.push(point(v, 0));
                match fields[3] {
                    Some((o, 6 | 7)) => g.normals.push(point(v, o)),
                    Some((o, 10)) => g.normals.push(Vec3::from(std::array::from_fn(|k| f32::from(v[o + k] as i8) / 127.0)).normalize_or_zero()),
                    _ => {}
                }
                let uv = match fields[6] {
                    Some((o, 5..=7)) => Vec2::new(float(v, o), float(v, o + 4)),
                    Some((o, 1 | 3)) => Vec2::new(half([v[o], v[o + 1]]), half([v[o + 2], v[o + 3]])),
                    _ => Vec2::ZERO,
                };
                g.uvs[0].push(Vec2::new(uv.x, 1.0 - uv.y));
                g.positions.len() as u32 - 1
            });
            g.indices.push(index);
        }
    }
    Ok(out.into_iter().map(|o| (o.0, o.1)).collect())
}

fn meshes(r: &Resource, drawable: u64) -> Result<Vec<Raw>> {
    let mut out = Vec::new();
    // The finest version that is there
    let Some(models) = [0x50, 0x58, 0x60, 0x68].into_iter().find_map(|o| r.pointer(drawable + o).ok().flatten()) else { return Ok(out) };
    for model in r.list(models)? {
        let (shader, binding) = (r.pointer(model + 0x20)?, r.u32(model + 0x28)?);
        let (skinned, own) = (binding >> 8 & 0xFF != 0, (binding >> 24) as usize);
        for (i, at) in r.list(model + 8)?.into_iter().enumerate() {
            let shader = shader.map_or(Ok(0), |s| r.u16(s + 2 * i as u64))? as usize;
            out.extend(geometry(r, at, own, skinned)?.into_iter().map(|(bone, geometry)| Raw { shader, bone, skinned, geometry }));
        }
    }
    Ok(out)
}

/// To the axes of this app, moved by a place in those of the game
fn moved(mut g: Geometry, place: Mat4) -> Geometry {
    let turn = Mat3::from_mat4(place).inverse().transpose();
    g.positions.iter_mut().for_each(|p| *p = to_view(place.transform_point3(*p)));
    g.normals.iter_mut().for_each(|n| *n = to_view(turn * *n).normalize_or_zero());
    if g.normals.len() != g.positions.len() {
        g.normals.clear();
        g.complete();
    }
    g
}

fn place_view(m: Mat4) -> Mat4 {
    let turn = Mat4::from_cols(-glam::Vec4::X, glam::Vec4::Z, glam::Vec4::Y, glam::Vec4::W);
    turn * m * turn
}

impl Model {
    pub fn read(r: &Resource) -> Result<Self> {
        let mut out = Self { bones: Vec::new(), shaders: Vec::new(), parts: Vec::new() };
        for drawable in drawables(r)? {
            let bones = r.pointer(drawable + 0x18)?.map(|s| skeleton(r, s)).transpose()?.unwrap_or_default();
            let first = out.shaders.len();
            if let Some(group) = r.pointer(drawable + 0x10)? {
                out.shaders.extend(shaders(r, group)?);
            }
            if out.shaders.len() == first {
                out.shaders.push(Shader::default());
            }
            for raw in meshes(r, drawable)? {
                let bone = bones.get(raw.bone);
                // A mesh that bends is stored in its place already.
                let place = bone.filter(|_| !raw.skinned).map_or(Mat4::IDENTITY, |b| b.world);
                let name = bone.map_or_else(|| "model".into(), |b| b.name.clone());
                out.parts.push(Part { name, shader: (first + raw.shader).min(out.shaders.len() - 1), geometry: moved(raw.geometry, place), place: Mat4::IDENTITY, wheel: false });
            }
            if r.version == 162 {
                out.wheels(r, &bones)?;
            }
            out.bones.extend(bones);
        }
        if out.parts.is_empty() {
            return err("There is no model in this file");
        }
        Ok(out)
    }

    /// Wheels are models of their own in the part for physics.
    fn wheels(&mut self, r: &Resource, bones: &[Bone]) -> Result<()> {
        let places: Vec<&Bone> = bones.iter().filter(|b| b.name.to_lowercase().starts_with("wheel_")).collect();
        let mut found: Vec<Option<u64>> = vec![None; places.len()];
        let level = r.pointer(ROOT + 0xF0)?.map(|p| r.pointer(p + 0x10)).transpose()?.flatten();
        let Some(level) = level else { return Ok(()) };
        if let Some(children) = r.pointer(level + 0xD0)? {
            for i in 0..u64::from(r.u8(level + 0x11E)?) {
                let child = r.need(children + 8 * i)?;
                let tag = r.u16(child + 0x12)?;
                if let Some(k) = places.iter().position(|b| b.tag == tag)
                    && let Some(d) = r.pointer(child + 0xA0)?
                    && meshes(r, d).is_ok_and(|m| !m.is_empty())
                {
                    found[k] = Some(d);
                }
            }
        }
        let left = |b: &Bone| b.name.to_lowercase().starts_with("wheel_l");
        for (k, bone) in places.iter().enumerate() {
            // Its own model, else one of the same side, else any other
            let same = (0..places.len()).find(|i| found[*i].is_some() && left(places[*i]) == left(bone));
            let Some(from) = found[k].map(|_| k).or(same).or_else(|| found.iter().position(Option::is_some)) else { return Ok(()) };
            let turn = if left(places[from]) == left(bone) { Mat4::IDENTITY } else { Mat4::from_rotation_z(std::f32::consts::PI) };
            for raw in meshes(r, found[from].expect("chosen for it"))? {
                self.parts.push(Part { name: bone.name.clone(), shader: raw.shader.min(self.shaders.len() - 1), geometry: moved(raw.geometry, Mat4::IDENTITY), place: place_view(bone.world * turn), wheel: true });
            }
        }
        Ok(())
    }

    pub fn is_vehicle(&self) -> bool {
        self.bones.iter().any(|b| b.name.to_lowercase().starts_with("wheel_"))
    }
}

#[cfg(test)]
pub mod tests {
    use super::{super::rsc::tests::Maker, *};

    /// A drawable with one triangle for each shader
    pub fn drawable(m: &mut Maker, at: u64, names: &[(&str, &str, Option<u8>)], bones: &[(&str, i16, [f32; 3])], shift: Vec3) {
        let shaders: Vec<u64> = names
            .iter()
            .map(|(file, texture, slot)| {
                let name = m.add(format!("{texture}\0").as_bytes());
                let mut t = [0u8; 0x90];
                t[0x28..0x30].copy_from_slice(&name.to_le_bytes());
                let picture = m.add(&t);
                let color = slot.map_or([1.0f32; 4], |s| [2.0, f32::from(s), f32::from(s), 0.0]);
                let mut values = vec![0u8; 32];
                values[8..16].copy_from_slice(&picture.to_le_bytes());
                values[16] = 1;
                values.extend(color.iter().flat_map(|v| v.to_le_bytes()));
                values.extend(joaat("DiffuseSampler").to_le_bytes());
                values.extend(joaat("matDiffuseColor").to_le_bytes());
                let values = m.add(&values);
                let number = m.data.len();
                let _ = number;
                m.put(values + 24, &(values + 32).to_le_bytes());
                let mut s = [0u8; 0x30];
                s[..8].copy_from_slice(&values.to_le_bytes());
                (s[0x10], s[0x11]) = (2, u8::from(file.contains("glass")));
                s[0x18..0x1C].copy_from_slice(&joaat(&format!("{file}.sps")).to_le_bytes());
                m.add(&s)
            })
            .collect();
        let group = m.add(&[0; 0x40]);
        m.list(group + 0x10, &shaders);
        m.put(at + 0x10, &group.to_le_bytes());
        if !bones.is_empty() {
            let mut list = Vec::new();
            for (i, (name, parent, place)) in bones.iter().enumerate() {
                let name = m.add(format!("{name}\0").as_bytes());
                let mut b = [0u8; 0x50];
                b[12..16].copy_from_slice(&1.0f32.to_le_bytes());
                for k in 0..3 {
                    b[0x10 + k * 4..0x14 + k * 4].copy_from_slice(&place[k].to_le_bytes());
                    b[0x20 + k * 4..0x24 + k * 4].copy_from_slice(&1.0f32.to_le_bytes());
                }
                b[0x32..0x34].copy_from_slice(&parent.to_le_bytes());
                b[0x38..0x40].copy_from_slice(&name.to_le_bytes());
                b[0x44..0x46].copy_from_slice(&(i as u16 + 100).to_le_bytes());
                list.extend(b);
            }
            let list = m.add(&list);
            let s = m.add(&[0; 0x70]);
            m.put(s + 0x20, &list.to_le_bytes());
            m.put(s + 0x5E, &(bones.len() as u16).to_le_bytes());
            m.put(at + 0x18, &s.to_le_bytes());
        }
        let geometries: Vec<u64> = names
            .iter()
            .map(|_| {
                // Position, normal and one texture layout
                let layout = m.add(&[0x49u32.to_le_bytes(), [0; 4], ((6u32) | 6 << 12 | 5 << 24).to_le_bytes(), [0; 4]].concat());
                let points = [Vec3::ZERO, Vec3::Y, Vec3::Z].iter().flat_map(|p| (*p + shift).to_array().into_iter().chain([1.0, 0.0, 0.0, 0.25, 0.75])).flat_map(f32::to_le_bytes).collect::<Vec<u8>>();
                let points = m.add(&points);
                let list = m.add(&[0, 0, 1, 0, 2, 0]);
                let vb = m.add(&[0; 0x40]);
                m.put(vb + 8, &32u16.to_le_bytes());
                m.put(vb + 0x10, &points.to_le_bytes());
                m.put(vb + 0x18, &3u32.to_le_bytes());
                m.put(vb + 0x30, &layout.to_le_bytes());
                let ib = m.add(&[0; 0x40]);
                m.put(ib + 8, &3u32.to_le_bytes());
                m.put(ib + 0x10, &list.to_le_bytes());
                let g = m.add(&[0; 0x98]);
                m.put(g + 0x18, &vb.to_le_bytes());
                m.put(g + 0x38, &ib.to_le_bytes());
                g
            })
            .collect();
        let numbers: Vec<u8> = (0..names.len() as u16).flat_map(u16::to_le_bytes).collect();
        let numbers = m.add(&numbers);
        let model = m.add(&[0; 0x30]);
        m.list(model + 8, &geometries);
        m.put(model + 0x20, &numbers.to_le_bytes());
        let models = m.add(&[0; 0x10]);
        m.list(models, &[model]);
        m.put(at + 0x50, &models.to_le_bytes());
    }

    /// A car of a few triangles with one wheel for all four places
    pub fn yft() -> Vec<u8> {
        let mut m = Maker::new(0x130);
        let body = m.add(&[0; 0xD0]);
        let bones = [("chassis", -1, [0.0; 3]), ("wheel_lf", 0, [-0.8, 1.4, 0.3]), ("wheel_rf", 0, [0.8, 1.4, 0.3]), ("wheel_lr", 0, [-0.8, -1.4, 0.3]), ("wheel_rr", 0, [0.8, -1.4, 0.3])];
        drawable(&mut m, body, &[("vehicle_paint3", "body", Some(1)), ("vehicle_vehglass", "glass", None), ("vehicle_mesh", "seat_leather", None), ("vehicle_tire", "tire", None)], &bones, Vec3::ZERO);
        m.put(ROOT + 0x30, &body.to_le_bytes());
        let wheel = m.add(&[0; 0xD0]);
        drawable(&mut m, wheel, &[("vehicle_mesh", "rim", Some(4))], &[], Vec3::ZERO);
        let child = m.add(&[0; 0x100]);
        m.put(child + 0x12, &101u16.to_le_bytes());
        m.put(child + 0xA0, &wheel.to_le_bytes());
        let children = m.add(&child.to_le_bytes());
        let level = m.add(&[0; 0x130]);
        m.put(level + 0xD0, &children.to_le_bytes());
        m.put(level + 0x11E, &[1]);
        let physics = m.add(&[0; 0x20]);
        m.put(physics + 0x10, &level.to_le_bytes());
        m.put(ROOT + 0xF0, &physics.to_le_bytes());
        m.finish(162)
    }

    #[test]
    fn a_car_is_read_with_its_wheels() {
        let r = Resource::read(&yft()).unwrap();
        let model = Model::read(&r).unwrap();
        assert!(model.is_vehicle());
        assert_eq!(model.shaders[0], Shader { name: "vehicle_paint3".into(), diffuse: Some("body".into()), slot: Some(1), ..Shader::default() });
        assert!(model.shaders[1].blended);
        let wheels: Vec<&Part> = model.parts.iter().filter(|p| p.wheel).collect();
        assert_eq!((wheels.len(), model.parts.len()), (4, 8));
        // The left side of the car is at +x here.
        assert!(wheels[0].name == "wheel_lf" && wheels[0].place.w_axis.truncate().distance(Vec3::new(0.8, 0.3, 1.4)) < 1e-5);
        let across = |p: &Part| p.place.transform_vector3(Vec3::X).x;
        assert!(across(wheels[0]) > 0.9 && across(wheels[1]) < -0.9);
        let g = &model.parts[0].geometry;
        assert_eq!((g.uvs[0][0], g.normals[0]), (Vec2::new(0.25, 0.25), Vec3::NEG_X));

        let mut object = Maker::new(0xD0);
        drawable(&mut object, ROOT, &[("default", "wall", None)], &[], Vec3::ZERO);
        assert_eq!(Model::read(&Resource::read(&object.finish(165)).unwrap()).unwrap().parts.len(), 1);
        let mut clothes = Maker::new(0x40);
        let one = clothes.add(&[0; 0xD0]);
        drawable(&mut clothes, one, &[("ped", "shirt", None)], &[], Vec3::ZERO);
        clothes.list(ROOT + 0x30, &[one]);
        assert_eq!(Model::read(&Resource::read(&clothes.finish(165)).unwrap()).unwrap().shaders[0].name, "ped");
    }

    #[test]
    fn damaged_files_are_refused() {
        let good = Resource::read(&yft()).unwrap();
        for i in (0..4000).step_by(3) {
            let mut bad = good.clone();
            bad.data[i] ^= 0x5F;
            let _ = Model::read(&bad);
        }
    }
}
