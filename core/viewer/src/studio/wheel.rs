//! Another wheel for a car: any model, turned and sized to fit.

use super::{Area, Car, Surface, patterns::Finish};
use crate::loader::{self, Loaded};
use torqsmith_formats::{
    geometry::Geometry,
    glam::{Mat4, Quat, Vec3},
    simplify,
    texture::Image,
};
use std::{collections::BTreeMap, path::Path, sync::Arc};

/// Most corners a wheel gets; the games draw it four times.
const MOST: usize = 24_000;
const LARGEST: u32 = 1024;

#[derive(Debug, Default)]
pub struct Wheel {
    pub name: String,
    /// The axle along x with the face at +x, around the middle, with a diameter of 1 and the width as it is
    pub pieces: Vec<(Geometry, usize)>,
    pub surfaces: Vec<Surface>,
    pub pictures: BTreeMap<String, Arc<Image>>,
    pub simplified: bool,
}

/// Where the wheels of a car are and how large: diameter and width
pub fn places(car: &Car) -> Vec<(Mat4, [f32; 2])> {
    let mut all: Vec<(Mat4, Vec3, Vec3)> = Vec::new();
    for part in car.parts.iter().filter(|p| p.wheel && !p.hidden) {
        let slot = match all.iter().position(|a| a.0.abs_diff_eq(part.place, 1e-4)) {
            Some(i) => i,
            None => {
                all.push((part.place, Vec3::MAX, Vec3::MIN));
                all.len() - 1
            }
        };
        for p in &part.geometry.positions {
            all[slot].1 = all[slot].1.min(*p);
            all[slot].2 = all[slot].2.max(*p);
        }
    }
    all.into_iter().filter(|a| a.1.x <= a.2.x).map(|(place, low, high)| (place, [(high.y - low.y).max(high.z - low.z), high.x - low.x])).collect()
}

impl Wheel {
    pub fn open(path: &Path) -> Result<Self, String> {
        let loaded = loader::load(path, &|_| {}).map_err(|e| e.to_string())?;
        Self::from_loaded(&loaded, &crate::kit::file_name(path))
    }

    fn from_loaded(loaded: &Loaded, name: &str) -> Result<Self, String> {
        let mut wheel = Self { name: name.into(), ..Self::default() };
        let mut keys: Vec<(String, String)> = Vec::new();
        for instance in loaded.scene.instances.iter().filter(|i| !i.helper) {
            for (k, mesh) in loaded.scene.models[instance.model].model.meshes.iter().enumerate() {
                if mesh.shadow || !mesh.in_lod(0) || mesh.indices.is_empty() {
                    continue;
                }
                let look = &loaded.looks[instance.model][k];
                let texture = look.diffuse_texture.as_ref().map(|t| t.to_lowercase()).filter(|t| loaded.textures.contains_key(t));
                let key = (mesh.material_name.clone(), texture.clone().unwrap_or_default());
                let number = keys.iter().position(|x| *x == key).unwrap_or_else(|| {
                    keys.push(key.clone());
                    let picture = texture.as_ref().map(|t| {
                        let name = format!("tq_wheel{}", wheel.pictures.len());
                        let levels = &loaded.textures[t];
                        let level = levels.iter().find(|l| l.width.max(l.height) <= LARGEST).unwrap_or(&levels[0]);
                        wheel.pictures.insert(name.clone(), Arc::new(Image { width: level.width, height: level.height, rgba: level.rgba.clone() }));
                        name
                    });
                    let color = look.color.or(look.fallback).filter(|_| picture.is_none()).unwrap_or(if picture.is_some() { Vec3::ONE } else { Vec3::splat(0.6) });
                    let lower = mesh.material_name.to_lowercase();
                    let tire = ["tire", "tyre", "rubber"].iter().any(|w| lower.contains(w));
                    wheel.surfaces.push(Surface {
                        name: mesh.material_name.clone(),
                        area: if tire { Area::Tires } else { Area::Rims },
                        color: if tire && picture.is_none() { [22; 3] } else { color.to_array().map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8) },
                        alpha: 255,
                        texture: picture,
                        finish: if tire { Finish::Rubber } else { Finish::Metallic },
                        slot: None,
                    });
                    keys.len() - 1
                });
                let turn = torqsmith_formats::model::normal_matrix(instance.transform);
                wheel.pieces.push((
                    Geometry {
                        positions: mesh.positions.iter().map(|p| instance.transform.transform_point3(*p)).collect(),
                        normals: mesh.normals.iter().map(|n| (turn * *n).normalize_or_zero()).collect(),
                        uvs: mesh.uvs.iter().take(1).map(|uv| uv.iter().map(|p| torqsmith_formats::glam::Vec2::new(p.x, 1.0 - p.y)).collect()).collect(),
                        indices: mesh.indices.clone(),
                        ..Geometry::default()
                    },
                    number,
                ));
            }
        }
        if wheel.pieces.is_empty() {
            return Err("The file has no model of a wheel".into());
        }
        wheel.lighten();
        wheel.straighten()?;
        Ok(wheel)
    }

    fn corners(&self) -> usize {
        self.pieces.iter().map(|p| p.0.positions.len()).sum()
    }

    fn lighten(&mut self) {
        for _ in 0..4 {
            let now = self.corners();
            if now <= MOST {
                return;
            }
            self.simplified = true;
            let share = (MOST as f32 / now as f32 * 0.9).max(0.02);
            self.pieces.iter_mut().for_each(|p| p.0 = simplify::simplify(&p.0, share));
        }
    }

    /// The axle is where the model is thinnest.
    fn straighten(&mut self) -> Result<(), String> {
        let bounds = |pieces: &[(Geometry, usize)]| {
            let all = pieces.iter().flat_map(|p| &p.0.positions);
            all.fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)))
        };
        let (low, high) = bounds(&self.pieces);
        let size = high - low;
        let turn = if size.x <= size.y && size.x <= size.z {
            Quat::IDENTITY
        } else if size.z <= size.y {
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)
        } else {
            Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2)
        };
        let middle = (low + high) / 2.0;
        let around = turn * size;
        let diameter = around.y.abs().max(around.z.abs());
        if diameter < 1e-6 {
            return Err("The model is flat".into());
        }
        for (g, _) in &mut self.pieces {
            g.positions.iter_mut().for_each(|p| *p = turn * (*p - middle) / diameter);
            g.normals.iter_mut().for_each(|n| *n = turn * *n);
        }
        Ok(())
    }

    /// Turns the face to the other side.
    pub fn flipped(&self) -> Self {
        let turn = Quat::from_rotation_y(std::f32::consts::PI);
        let pieces = self.pieces.iter().map(|(g, n)| {
            let mut g = g.clone();
            g.positions.iter_mut().for_each(|p| *p = turn * *p);
            g.normals.iter_mut().for_each(|p| *p = turn * *p);
            (g, *n)
        });
        Self { name: self.name.clone(), pieces: pieces.collect(), surfaces: self.surfaces.clone(), pictures: self.pictures.clone(), simplified: self.simplified }
    }

    /// In the size of the wheel it takes the place of
    pub fn fitted(&self, [diameter, width]: [f32; 2]) -> Vec<(Geometry, usize)> {
        let own = self.pieces.iter().flat_map(|p| &p.0.positions).fold(0.0f32, |a, p| a.max(p.x.abs())) * 2.0;
        // A width that fits, without pressing a rim flat
        let across = (width / own.max(1e-4)).clamp(diameter * 0.6, diameter * 1.4);
        let size = Vec3::new(across, diameter, diameter);
        self.pieces
            .iter()
            .map(|(g, n)| {
                let mut g = g.clone();
                g.positions.iter_mut().for_each(|p| *p *= size);
                g.normals.iter_mut().for_each(|n| *n = (*n / size).normalize_or_zero());
                (g, *n)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wheel_is_turned_and_sized() {
        // A flat ring with its axle along z
        let points: Vec<Vec3> = (0..24).flat_map(|i| [-0.1f32, 0.1].map(|z| { let a = i as f32 / 24.0 * std::f32::consts::TAU; Vec3::new(a.cos() * 3.0 + 5.0, a.sin() * 3.0, z * 10.0) })).collect();
        let g = Geometry { normals: vec![Vec3::Z; points.len()], uvs: vec![vec![Default::default(); points.len()]], indices: (0..46).flat_map(|i| [i, i + 1, i + 2]).map(|i| i % 48).collect(), positions: points, material: "rim".into(), ..Geometry::default() };
        let scene = torqsmith_formats::scene::Scene::from_objects("w", vec![g], Path::new(""));
        let looks = vec![vec![scene.look(0, &scene.models[0].model.meshes[0])]];
        let loaded = Loaded { scene, looks, textures: Default::default(), warnings: vec![], own: Default::default(), shade: Default::default(), damaged: false };
        let wheel = Wheel::from_loaded(&loaded, "w").unwrap();
        let fitted = wheel.fitted([0.7, 0.25]);
        let (low, high) = fitted[0].0.positions.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
        assert!((high.y - low.y - 0.7).abs() < 0.01 && (high.x - low.x - 0.25).abs() < 0.01, "{low} {high}");
        assert!(low.x + high.x < 1e-4 && wheel.flipped().pieces[0].0.normals[0].x * wheel.pieces[0].0.normals[0].x < 0.0);
    }
}
