//! Physics definition (physicsdefinition.bin): mass, inertia and collision shapes.

use crate::{
    Result, err,
    codec::{self, Codec},
};
use glam::{Vec3, Vec4};

pub const TYPES: [&str; 3] = ["CollidableObject", "Vehicle", "Cloth"];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Physics {
    pub definitions: Vec<Definition>,
    pub max_global_index: u64,
    pub trailing: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tensor {
    pub min: Vec4,
    pub max: Vec4,
    pub radius: f32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Definition {
    pub version: u32,
    /// Index into `TYPES`
    pub kind: i32,
    pub mass: f32,
    pub inertia: Tensor,
    pub inverse_inertia: Tensor,
    pub half_extents: Vec3,
    pub radius: f32,
    pub graphics_offset: Vec3,
    pub centre: Vec3,
    pub shapes: Vec<Shape>,
    pub children: Vec<Definition>,
    pub unknown: Vec<(i32, Vec<u8>)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Sphere(f32),
    Box(Vec3),
    ConvexHull(Vec<Vec3>),
    /// Points with their margin, which the game's own files carry as a fourth value
    PointCloud(Vec<Vec4>),
}
impl Default for Shape {
    fn default() -> Self {
        Shape::Sphere(0.0)
    }
}

impl Physics {
    pub fn parse(data: &[u8]) -> Result<Self> {
        Ok(codec::read(data, format).or_else(|e| err(format!("Physics definition, {}", e.0)))?.0)
    }
    pub fn write(&self) -> Result<Vec<u8>> {
        codec::write(&mut self.clone(), format)
    }
}

fn format(c: &mut Codec, s: &mut Physics) -> Result<()> {
    let count = c.count(s.definitions.len(), 100)?;
    let mut high = 0;
    c.u32(&mut high)?;
    if high != 0 {
        return err("Not a physics definition");
    }
    c.entries(&mut s.definitions, count, |c, d| {
        definition(c, d, 0)?;
        if d.version >= 24 {
            c.list(&mut d.unknown, 8, |c, (number, data)| {
                c.i32(number)?;
                let len = c.count(data.len(), 1)?;
                c.bytes(data, len)
            })?;
        }
        Ok(())
    })?;
    if s.definitions.first().is_some_and(|d| d.version >= 11) {
        c.u64(&mut s.max_global_index)?;
    }
    c.rest(&mut s.trailing)
}

fn tensor(c: &mut Codec, t: &mut Tensor) -> Result<()> {
    c.vec4(&mut t.min)?;
    c.vec4(&mut t.max)?;
    c.f32(&mut t.radius)
}

fn definition(c: &mut Codec, d: &mut Definition, depth: usize) -> Result<()> {
    if depth > 32 {
        return err("Definitions are nested too deeply");
    }
    c.u32(&mut d.version)?;
    if d.version >= 8 {
        c.i32(&mut d.kind)?;
    }
    c.f32(&mut d.mass)?;
    tensor(c, &mut d.inertia)?;
    tensor(c, &mut d.inverse_inertia)?;
    c.vec3(&mut d.half_extents)?;
    c.f32(&mut d.radius)?;
    c.vec3(&mut d.graphics_offset)?;
    let children = c.count(d.children.len(), 100)?;
    if d.version >= 12 {
        c.vec3(&mut d.centre)?;
    }
    c.list(&mut d.shapes, 8, shape)?;
    c.entries(&mut d.children, children, |c, child| definition(c, child, depth + 1))
}

fn shape(c: &mut Codec, shape: &mut Shape) -> Result<()> {
    let mut kind = match shape {
        Shape::Sphere(_) => 0,
        Shape::Box(_) => 1,
        Shape::ConvexHull(_) => 2,
        Shape::PointCloud(_) => 5,
    };
    c.i32(&mut kind)?;
    if c.reading() {
        *shape = match kind {
            0 => Shape::Sphere(0.0),
            1 => Shape::Box(Vec3::ZERO),
            2 => Shape::ConvexHull(Vec::new()),
            5 => Shape::PointCloud(Vec::new()),
            _ => return err(format!("Unknown collision shape {kind}")),
        };
    }
    match shape {
        Shape::Sphere(radius) => c.f32(radius),
        Shape::Box(extents) => c.vec3(extents),
        Shape::ConvexHull(points) => c.list(points, 12, |c, p| c.vec3(p)),
        Shape::PointCloud(points) => {
            // Written with four values a point; old files may have three.
            let bytes = c.count(points.len() * 16, 1)?;
            let four = bytes % 16 == 0;
            if !four && bytes % 12 != 0 {
                return err(format!("A point cloud cannot have {bytes} bytes"));
            }
            c.entries(points, bytes / if four { 16 } else { 12 }, |c, p| {
                if four {
                    return c.vec4(p);
                }
                let mut place = p.truncate();
                c.vec3(&mut place)?;
                *p = place.extend(MARGIN);
                Ok(())
            })
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    PointCloud,
    Box,
    ConvexHull,
}

/// What most points of the game's own files have
const MARGIN: f32 = 0.0001;
/// Smallest size and inertia; zero would make the game divide by it.
const MINIMUM: f32 = 0.001;

/// Physics for a set of vertices. `points` is the size of the sample for point cloud and hull.
pub fn generate(vertices: &[Vec3], version: u32, kind: i32, mode: Mode, points: usize) -> Result<Definition> {
    if vertices.is_empty() {
        return err("No vertices found in selected models.");
    }
    let min = vertices.iter().copied().fold(Vec3::INFINITY, Vec3::min);
    let max = vertices.iter().copied().fold(Vec3::NEG_INFINITY, Vec3::max);
    let limit = |v: Vec3| v.abs().max(Vec3::splat(MINIMUM));
    let half_extents = limit((max - min) / 2.0);
    let radius = half_extents.length().max(MINIMUM);
    let mass = 1500.0;
    let square = half_extents * half_extents;
    let inertia = limit(mass / 3.0 * Vec3::new(square.y + square.z, square.x + square.z, square.x + square.y));
    let block = |diagonal: Vec3, radius: f32| {
        let row = limit(diagonal).extend(1.0);
        Tensor { min: row, max: row, radius: radius.max(MINIMUM) }
    };
    let shape = match mode {
        Mode::Box => Shape::Box(half_extents),
        Mode::PointCloud => Shape::PointCloud(sample(vertices, points).into_iter().map(|p| p.extend(MARGIN)).collect()),
        Mode::ConvexHull => Shape::ConvexHull(sample(vertices, points)),
    };
    Ok(Definition {
        version,
        kind,
        mass,
        inertia: block(inertia, radius),
        inverse_inertia: block(inertia.recip(), radius.recip()),
        half_extents,
        radius,
        centre: (min + max) / 2.0,
        shapes: vec![shape],
        ..Definition::default()
    })
}

/// Random choice without repeats. The same input always gives the same points.
fn sample(vertices: &[Vec3], count: usize) -> Vec<Vec3> {
    let mut pool = vertices.to_vec();
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let count = count.min(pool.len());
    for i in 0..count {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let j = i + (state % (pool.len() - i) as u64) as usize;
        pool.swap(i, j);
    }
    pool.truncate(count);
    pool
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_physics_survives_a_round_trip() {
        let corners: Vec<Vec3> = (0..8).map(|i| Vec3::new((i & 1) as f32 * 2.0, (i >> 1 & 1) as f32, (i >> 2) as f32 * 4.0)).collect();
        for mode in [Mode::PointCloud, Mode::Box, Mode::ConvexHull] {
            let d = generate(&corners, 30, 1, mode, 5).unwrap();
            assert_eq!((d.centre, d.half_extents), (Vec3::new(1.0, 0.5, 2.0), Vec3::new(1.0, 0.5, 2.0)));
            assert_eq!(d.inertia.min.x, 500.0 * 4.25);
            let file = Physics { definitions: vec![d], ..Default::default() };
            assert_eq!(Physics::parse(&file.write().unwrap()).unwrap(), file);
        }
        assert!(generate(&[], 30, 1, Mode::Box, 5).is_err());
    }
}
