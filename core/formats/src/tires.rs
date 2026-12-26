//! Tires around the rims of a car. The game fits one shared model onto every rim; without the game's files
//! a plain tire of the same proportions takes its place.

use crate::{
    Result, err,
    geometry::{Geometry, smooth_normals},
    model::{self, Model},
    zip::Archive,
};
use glam::Vec3;
use std::path::{Path, PathBuf};

pub const INCH: f32 = 0.0254;
/// Rims and the shared tire are stored for an 11 inch wheel, 1 m wide.
pub const NORMALIZED_RIM: f32 = 0.1397;
const NORMALIZED_TIRE: f32 = 0.2248;

/// Real size of a wheel in meters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WheelSize {
    pub rim_radius: f32,
    pub rim_width: f32,
}

impl WheelSize {
    /// Estimated from the brake rotor behind the rim, as in the original viewer.
    pub fn estimate(rotor_radius: Option<f32>, face_to_rotor: Option<f32>) -> Self {
        let rotor = rotor_radius.filter(|r| (0.05..0.4).contains(r)).unwrap_or(0.16);
        let offset = face_to_rotor.filter(|o| (0.02..0.3).contains(o)).unwrap_or(0.11);
        let inches = ((rotor + 0.045) * 2.0 / INCH).round().clamp(14.0, 24.0);
        Self { rim_radius: inches * INCH / 2.0, rim_width: (offset * 2.0).clamp(0.15, 0.40) }
    }
    pub fn tire_width(self) -> f32 {
        self.rim_width * 1.12
    }
    pub fn tire_radius(self) -> f32 {
        self.rim_radius + self.tire_width() * 0.40
    }
    /// Turns a normal of the shared tire along with [`Self::fit`].
    pub fn fit_normal(self, n: Vec3) -> Vec3 {
        let radial = (self.tire_radius() - self.rim_radius) / (NORMALIZED_TIRE - NORMALIZED_RIM);
        Vec3::new(n.x / self.tire_width(), n.y / radial, n.z / radial).normalize_or(n)
    }
    /// Moves a point of the shared tire to its place around this wheel.
    pub fn fit(self, p: Vec3) -> Vec3 {
        let radius = p.y.hypot(p.z);
        let t = (radius - NORMALIZED_RIM) / (NORMALIZED_TIRE - NORMALIZED_RIM);
        let k = if radius > 1e-6 { (self.rim_radius + t * (self.tire_radius() - self.rim_radius)) / radius } else { 0.0 };
        Vec3::new(p.x * self.tire_width() + (self.rim_width - self.tire_width()) / 2.0, p.y * k, p.z * k)
    }
}

/// The shared tire below a game folder.
pub fn find(game: &Path) -> Option<PathBuf> {
    ["media/cars", "cars"].iter().map(|f| game.join(f).join("_library/scene/tires/tire_a.zip")).find(|p| p.is_file())
}

pub fn load(path: &Path) -> Result<Model> {
    let archive = Archive::open(path)?;
    let Some(entry) = archive.entries.iter().find(|e| e.name.to_ascii_lowercase().ends_with(".modelbin")) else {
        return err("The game's tire file holds no model");
    };
    let mut model = model::parse(&archive.extract(entry)?)?;
    model.meshes.retain(|m| m.in_lod(0) && !m.shadow && !m.indices.is_empty());
    if model.meshes.is_empty() { err("The game's tire file holds no visible model") } else { Ok(model) }
}

/// A plain tire with grooves, stored like the shared one.
pub fn plain() -> Geometry {
    const STEPS: usize = 128;
    let mut half = vec![
        (0.075, 0.1397), (0.045, 0.1450), (0.022, 0.1530), (0.007, 0.1630), (0.0, 0.1750), (0.002, 0.1870), (0.010, 0.1980),
        (0.026, 0.2080), (0.050, 0.2155), (0.082, 0.2202), (0.12, 0.2228),
    ];
    for groove in [0.24, 0.40] {
        half.extend([(groove - 0.022, 0.2246), (groove - 0.018, 0.2175), (groove + 0.018, 0.2175), (groove + 0.022, 0.2246)]);
    }
    let other: Vec<(f32, f32)> = half.iter().rev().map(|&(x, r)| (1.0 - x, r)).collect();
    half.extend(other);
    let mut positions = Vec::new();
    for step in 0..STEPS {
        let (sin, cos) = (step as f32 / STEPS as f32 * std::f32::consts::TAU).sin_cos();
        positions.extend(half.iter().map(|&(x, r)| Vec3::new(x, r * cos, r * sin)));
    }
    let row = half.len();
    let mut corners = Vec::new();
    for step in 0..STEPS {
        for i in 0..row - 1 {
            let (a, b) = (step * row + i, (step + 1) % STEPS * row + i);
            corners.extend([a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    // Own vertices for every corner keep the edges of the grooves sharp.
    let positions: Vec<Vec3> = corners.into_iter().map(|i| positions[i]).collect();
    let indices: Vec<u32> = (0..positions.len() as u32).collect();
    let normals = smooth_normals(&positions, &indices, 40.0);
    Geometry { name: "tire".into(), material: "tire_rubber".into(), positions, normals, indices, ..Geometry::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tire_sits_on_its_rim() {
        let size = WheelSize::estimate(Some(0.18), Some(0.12));
        assert_eq!((size.rim_radius / INCH * 2.0).round(), 18.0);
        let tire = plain();
        let placed: Vec<Vec3> = tire.positions.iter().map(|p| size.fit(*p)).collect();
        let radius = |p: &Vec3| p.y.hypot(p.z);
        let (low, high) = placed.iter().map(radius).fold((f32::MAX, 0.0f32), |a, r| (a.0.min(r), a.1.max(r)));
        assert!((low - size.rim_radius).abs() < 1e-4 && (high - size.tire_radius()).abs() < 1e-3);
        let middle = placed.iter().map(|p| p.x).fold((f32::MAX, f32::MIN), |a, x| (a.0.min(x), a.1.max(x)));
        assert!(((middle.0 + middle.1) / 2.0 - size.rim_width / 2.0).abs() < 1e-4);
        // Faces look outwards.
        let out = tire.positions.iter().zip(&tire.normals).filter(|(p, _)| radius(p) > 0.224);
        assert!(out.clone().count() > 100 && out.into_iter().all(|(p, n)| n.y * p.y + n.z * p.z > 0.0));
    }
}
