//! Normals, tangents and texture coordinates for imported models.

use glam::{Vec2, Vec3, Vec4};
use std::collections::HashMap;

/// One object of an imported file. All lists have one entry per vertex.
#[derive(Debug, Clone, Default)]
pub struct Geometry {
    pub name: String,
    pub material: String,
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    /// V points up, as in 3D programs
    pub uvs: Vec<Vec<Vec2>>,
    pub tangents: Vec<Vec4>,
    /// Tangents for each texture channel, where they differ
    pub tangent_sets: Vec<Vec<Vec4>>,
    pub colors: Option<Vec<Vec4>>,
    pub indices: Vec<u32>,
    /// Number of the bone it hangs on, in exported files
    pub bone: Option<usize>,
}

/// Hard edges start at this angle.
pub const CREASE_ANGLE: f32 = 60.0;

fn key(p: Vec3) -> (i64, i64, i64) {
    let r = |v: f32| (v * 100_000.0).round_ties_even() as i64;
    (r(p.x), r(p.y), r(p.z))
}

pub fn any_perpendicular(normal: Vec3) -> Vec3 {
    let axis = if normal.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
    normal.cross(axis).try_normalize().unwrap_or(Vec3::Z)
}

/// Tangent at a right angle to the normal; `w` holds the direction of the second one.
pub fn orthonormal_tangent(normal: Vec3, tangent: Vec4) -> Vec4 {
    let side = if tangent.w < 0.0 { -1.0 } else { 1.0 };
    if normal.length_squared() < 1e-12 || !normal.x.is_finite() {
        return Vec3::X.extend(side);
    }
    let normal = normal.normalize();
    let mut t = tangent.truncate();
    if !t.is_finite() {
        t = Vec3::ZERO;
    }
    t -= normal * normal.dot(t);
    let t = if t.length_squared() > 1e-8 { t.normalize() } else { any_perpendicular(normal) };
    t.extend(side)
}

/// Normals from the faces, smooth up to the crease angle.
pub fn smooth_normals(positions: &[Vec3], indices: &[u32], crease_degrees: f32) -> Vec<Vec3> {
    let mut faces = Vec::new();
    let mut corners: Vec<(usize, usize, f32)> = Vec::new();
    for t in indices.as_chunks::<3>().0 {
        let t = t.map(|i| i as usize);
        if t.iter().any(|&i| i >= positions.len()) {
            continue;
        }
        let p = t.map(|i| positions[i]);
        let cross = (p[1] - p[0]).cross(p[2] - p[0]);
        if cross.length_squared() < 1e-20 {
            continue;
        }
        for k in 0..3 {
            let (a, b) = (p[(k + 1) % 3] - p[k], p[(k + 2) % 3] - p[k]);
            let lengths = a.length() * b.length();
            let angle = if lengths < 1e-20 { 0.0 } else { (a.dot(b) / lengths).clamp(-1.0, 1.0).acos() };
            corners.push((t[k], faces.len(), angle));
        }
        faces.push(cross.normalize());
    }
    let mut at: HashMap<_, Vec<usize>> = HashMap::new();
    for (i, corner) in corners.iter().enumerate() {
        at.entry(key(positions[corner.0])).or_default().push(i);
    }
    let limit = crease_degrees.to_radians().cos();
    let mut normals = vec![None; positions.len()];
    for group in at.values() {
        for &i in group {
            let (vertex, face, _) = corners[i];
            if normals[vertex].is_some() {
                continue;
            }
            let own: Vec3 = group.iter().map(|&o| corners[o]).filter(|o| o.0 == vertex).map(|o| faces[o.1] * o.2).sum();
            let reference = own.try_normalize().unwrap_or(faces[face]);
            let mut used = std::collections::HashSet::new();
            let near = group.iter().map(|&o| corners[o]).filter(|o| used.insert(o.1) && faces[o.1].dot(reference) >= limit);
            let sum: Vec3 = near.map(|o| faces[o.1] * o.2).sum();
            normals[vertex] = Some(sum.try_normalize().unwrap_or(reference));
        }
    }
    normals.into_iter().map(|n| n.unwrap_or(Vec3::Y)).collect()
}

/// Tangents along the texture coordinates.
pub fn tangents(positions: &[Vec3], normals: &[Vec3], uvs: &[Vec2], indices: &[u32]) -> Vec<Vec4> {
    let n = positions.len();
    let (mut along, mut up) = (vec![Vec3::ZERO; n], vec![Vec3::ZERO; n]);
    for t in indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| i as usize);
        if a.max(b).max(c) >= n.min(uvs.len()) {
            continue;
        }
        let (e1, e2) = (positions[b] - positions[a], positions[c] - positions[a]);
        let (d1, d2) = (uvs[b] - uvs[a], uvs[c] - uvs[a]);
        let area = d1.x * d2.y - d2.x * d1.y;
        if area.abs() < 1e-12 || !area.is_finite() {
            continue;
        }
        let tangent = ((e1 * d2.y - e2 * d1.y) / area).try_normalize();
        let second = ((e2 * d1.x - e1 * d2.x) / area).try_normalize();
        let (Some(tangent), Some(second)) = (tangent, second) else { continue };
        for i in [a, b, c] {
            along[i] += tangent;
            up[i] += second;
        }
    }
    (0..n)
        .map(|i| {
            let normal = normals.get(i).and_then(|n| n.try_normalize()).unwrap_or(Vec3::Y);
            let t = orthonormal_tangent(normal, along[i].extend(1.0)).truncate();
            t.extend(if normal.cross(t).dot(up[i]) < 0.0 { 1.0 } else { -1.0 })
        })
        .collect()
}

/// Which imported channel fills a slot the file has no channel for.
pub fn source_channel(slot: usize, available: usize) -> Option<usize> {
    match (slot, available) {
        (_, 0) => None,
        (slot, n) if slot < n => Some(slot),
        (2, n) if n > 1 => Some(1),
        (4, n) if n > 3 => Some(3),
        _ => Some(0),
    }
}

/// Channel for rain: seen from above, 20 repeats a metre.
pub fn weather_uvs(positions: &[Vec3]) -> Vec<Vec2> {
    positions.iter().map(|p| Vec2::new(p.x, p.z) * 20.0).collect()
}

/// Red holds the height above the ground, which the game uses for dirt.
pub fn weather_color(height: f32) -> Vec4 {
    Vec4::new(if height.is_finite() { (height * 0.5).clamp(0.0, 1.0) } else { 0.0 }, 0.0, 0.0, 1.0)
}

impl Geometry {
    /// Fills in what the file did not contain and drops broken triangles.
    pub fn complete(&mut self) {
        let n = self.positions.len();
        self.indices = self
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|t| t.iter().all(|&i| (i as usize) < n) && t[0] != t[1] && t[1] != t[2] && t[2] != t[0])
            .flatten()
            .copied()
            .collect();
        if self.normals.len() != n || self.normals.iter().all(|v| v.length_squared() < 1e-12) {
            self.normals = smooth_normals(&self.positions, &self.indices, CREASE_ANGLE);
        }
        self.uvs.retain(|uv| uv.len() == n);
        if self.uvs.is_empty() {
            self.uvs.push(vec![Vec2::ZERO; n]);
        }
        if self.tangents.len() != n {
            self.tangents = tangents(&self.positions, &self.normals, &self.uvs[0], &self.indices);
        }
        if self.colors.as_ref().is_some_and(|c| c.len() != n) {
            self.colors = None;
        }
    }

    pub fn bounds(&self) -> (Vec3, Vec3) {
        crate::model::bounds(&self.positions)
    }

    /// Mirrors, scales and turns the object. `m` may turn the inside out; the faces are corrected.
    pub fn transform(&mut self, m: glam::Mat4) {
        let normal = crate::model::normal_matrix(m);
        self.positions.iter_mut().for_each(|p| *p = m.transform_point3(*p));
        self.normals.iter_mut().for_each(|n| *n = (normal * *n).normalize_or(Vec3::Y));
        let mirrored = m.determinant() < 0.0;
        let sets = std::iter::once(&mut self.tangents).chain(&mut self.tangent_sets);
        sets.flatten().for_each(|t| {
            let side = if mirrored { -t.w } else { t.w };
            *t = m.transform_vector3(t.truncate()).normalize_or(Vec3::X).extend(side);
        });
        if mirrored {
            self.indices.as_chunks_mut::<3>().0.iter_mut().for_each(|t| t.swap(1, 2));
        }
    }
}
