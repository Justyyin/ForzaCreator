//! Collisions (COL): what cars and people bump into. Versions 1 to 3 are read, version 3 is written.

use super::Cursor;
use crate::{Error, Result, err, geometry::Geometry};
use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    pub material: u8,
    pub flag: u8,
    pub brightness: u8,
    pub light: u8,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Collision {
    pub name: String,
    pub id: u16,
    /// 1, 2 or 3
    pub version: u8,
    pub min: Vec3,
    pub max: Vec3,
    pub center: Vec3,
    pub radius: f32,
    pub spheres: Vec<(Vec3, f32, Surface)>,
    pub boxes: Vec<(Vec3, Vec3, Surface)>,
    pub vertices: Vec<Vec3>,
    /// Corners, material and light
    pub faces: Vec<([u32; 3], u8, u8)>,
}

fn surface(c: &mut Cursor) -> Result<Surface> {
    let [material, flag, brightness, light] = c.take(4)?.try_into().unwrap();
    Ok(Surface { material, flag, brightness, light })
}

fn point(c: &mut Cursor) -> Result<Vec3> {
    Ok(Vec3::from(c.floats::<3>()?))
}

fn count(c: &mut Cursor) -> Result<usize> {
    let n = c.u32()? as usize;
    if n > c.0.len() { err("The collision is damaged") } else { Ok(n) }
}

/// All collisions of a file
pub fn read(data: &[u8]) -> Result<Vec<Collision>> {
    let (mut rest, mut out) = (data, Vec::new());
    while rest.len() >= 8 && rest[..3] == *b"COL" {
        let version = match rest[3] {
            b'L' => 1,
            b'2' => 2,
            b'3' => 3,
            _ => return err("This version of collisions is not known"),
        };
        let size = u32::from_le_bytes(rest[4..8].try_into().unwrap()) as usize;
        let body = rest.get(4..size.saturating_add(8)).ok_or_else(|| Error("The collision is cut off".into()))?;
        out.push(one(body, version)?);
        rest = &rest[size + 8..];
    }
    if out.is_empty() { err("The file holds no collision") } else { Ok(out) }
}

/// `body` starts after the four letters; places in the file are counted from there.
fn one(body: &[u8], version: u8) -> Result<Collision> {
    let mut c = Cursor(&body[4..]);
    let mut out = Collision { name: super::latin(c.take(22)?), id: c.u16()?, version, ..Collision::default() };
    if version == 1 {
        out.radius = c.f32()?;
        out.center = point(&mut c)?;
    }
    (out.min, out.max) = (point(&mut c)?, point(&mut c)?);
    if version == 1 {
        for _ in 0..count(&mut c)? {
            let radius = c.f32()?;
            out.spheres.push((point(&mut c)?, radius, surface(&mut c)?));
        }
        c.u32()?;
        for _ in 0..count(&mut c)? {
            out.boxes.push((point(&mut c)?, point(&mut c)?, surface(&mut c)?));
        }
        for _ in 0..count(&mut c)? {
            out.vertices.push(point(&mut c)?);
        }
        for _ in 0..count(&mut c)? {
            let corners = [c.u32()?, c.u32()?, c.u32()?];
            let s = surface(&mut c)?;
            out.faces.push((corners, s.material, s.light));
        }
    } else {
        out.center = point(&mut c)?;
        out.radius = c.f32()?;
        let (spheres, boxes, faces) = (c.u16()?, c.u16()?, c.u16()?);
        c.u16()?;
        c.u32()?;
        let (at_spheres, at_boxes, _cones, at_vertices, at_faces) = (c.u32()?, c.u32()?, c.u32()?, c.u32()?, c.u32()?);
        let from = |at: u32| body.get(at as usize..).map(Cursor).ok_or_else(|| Error("The collision is damaged".into()));
        let mut c = from(at_spheres)?;
        for _ in 0..spheres {
            out.spheres.push((point(&mut c)?, c.f32()?, surface(&mut c)?));
        }
        let mut c = from(at_boxes)?;
        for _ in 0..boxes {
            out.boxes.push((point(&mut c)?, point(&mut c)?, surface(&mut c)?));
        }
        let mut c = from(at_faces)?;
        for _ in 0..faces {
            let corners = [c.u16()?, c.u16()?, c.u16()?].map(u32::from);
            let [material, light] = c.take(2)?.try_into().unwrap();
            out.faces.push((corners, material, light));
        }
        // How many corners there are is not stored.
        let most = out.faces.iter().flat_map(|f| f.0).max().map_or(0, |m| m + 1);
        let mut c = from(at_vertices)?;
        for _ in 0..most {
            let mut value = || Ok::<_, Error>(c.u16()? as i16 as f32 / 128.0);
            out.vertices.push(Vec3::new(value()?, value()?, value()?));
        }
    }
    let most = out.vertices.len() as u32;
    if out.faces.iter().any(|f| f.0.iter().any(|v| *v >= most)) {
        return err("The collision is damaged");
    }
    Ok(out)
}

/// A file with collisions of version 3
pub fn write(all: &[Collision]) -> Result<Vec<u8>> {
    let mut file = Vec::new();
    for col in all {
        if col.vertices.iter().any(|v| v.abs().max_element() >= 255.9) {
            return err(format!("{} is too large. Collisions reach 255 m at most in each direction", col.name));
        }
        if col.vertices.len() > 65535 || col.faces.len() > 65535 || col.spheres.len() > 65535 || col.boxes.len() > 65535 {
            return err(format!("{} has too many parts", col.name));
        }
        let mut data = Vec::new();
        let start = 116u32;
        let floats = |data: &mut Vec<u8>, values: &[f32]| values.iter().for_each(|v| data.extend(v.to_le_bytes()));
        let paint = |s: &Surface| [s.material, s.flag, s.brightness, s.light];
        let mut offsets = [0u32; 6];
        if !col.spheres.is_empty() {
            offsets[0] = start;
            for (p, r, s) in &col.spheres {
                floats(&mut data, &[p.x, p.y, p.z, *r]);
                data.extend(paint(s));
            }
        }
        if !col.boxes.is_empty() {
            offsets[1] = start + data.len() as u32;
            for (a, b, s) in &col.boxes {
                floats(&mut data, &[a.x, a.y, a.z, b.x, b.y, b.z]);
                data.extend(paint(s));
            }
        }
        if !col.faces.is_empty() {
            offsets[3] = start + data.len() as u32;
            for v in &col.vertices {
                v.to_array().iter().for_each(|v| data.extend(((v * 128.0).round() as i16).to_le_bytes()));
            }
            data.resize(data.len().next_multiple_of(4), 0);
            offsets[4] = start + data.len() as u32;
            for (corners, material, light) in &col.faces {
                corners.iter().for_each(|v| data.extend((*v as u16).to_le_bytes()));
                data.extend([*material, *light]);
            }
        }
        file.extend(b"COL3");
        file.extend((start - 4 + data.len() as u32).to_le_bytes());
        let mut name = [0u8; 22];
        name.iter_mut().zip(col.name.bytes().take(21)).for_each(|(a, b)| *a = b);
        file.extend(name);
        file.extend(col.id.to_le_bytes());
        for p in [col.min, col.max, col.center] {
            floats(&mut file, &p.to_array());
        }
        floats(&mut file, &[col.radius]);
        for n in [col.spheres.len(), col.boxes.len(), col.faces.len()] {
            file.extend((n as u16).to_le_bytes());
        }
        file.extend([0, 0]);
        // 2: there is more than spheres and boxes alone
        file.extend(2u32.to_le_bytes());
        offsets.iter().for_each(|o| file.extend(o.to_le_bytes()));
        file.extend([0; 12]);
        file.extend(data);
    }
    Ok(file)
}

impl Collision {
    /// A collision from a model in the axes of this app
    pub fn from_geometry(name: &str, parts: &[Geometry]) -> Self {
        let mut out = Self { name: name.into(), version: 3, ..Self::default() };
        for g in parts {
            let start = out.vertices.len() as u32;
            out.vertices.extend(g.positions.iter().map(|p| super::to_game(*p)));
            out.faces.extend(g.indices.as_chunks::<3>().0.iter().map(|t| (t.map(|v| v + start), 0, 255)));
        }
        out.measure();
        out
    }

    /// Sets the box and sphere around everything.
    pub fn measure(&mut self) {
        let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
        let spheres = self.spheres.iter().flat_map(|s| [s.0 - s.1, s.0 + s.1]);
        for p in self.vertices.iter().copied().chain(spheres).chain(self.boxes.iter().flat_map(|b| [b.0, b.1])) {
            (low, high) = (low.min(p), high.max(p));
        }
        if low.x <= high.x {
            (self.min, self.max, self.center, self.radius) = (low, high, (low + high) / 2.0, low.distance(high) / 2.0);
        }
    }

    /// Everything as one mesh in the axes of this app
    pub fn geometry(&self) -> Geometry {
        let mut g = Geometry::default();
        // Corners of each triangle on their own, for flat shading
        let mut add = |t: [Vec3; 3]| {
            let t = t.map(super::to_view);
            let normal = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
            let start = g.positions.len() as u32;
            g.positions.extend(t);
            g.normals.extend([normal; 3]);
            g.indices.extend([start, start + 1, start + 2]);
        };
        for (t, ..) in &self.faces {
            add(t.map(|v| self.vertices[v as usize]));
        }
        for (a, b, _) in &self.boxes {
            let corner = |i: usize| Vec3::new([a.x, b.x][i & 1], [a.y, b.y][i >> 1 & 1], [a.z, b.z][i >> 2]);
            for [p, q, r, s] in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] {
                add([corner(p), corner(q), corner(r)]);
                add([corner(p), corner(r), corner(s)]);
            }
        }
        for (center, radius, _) in &self.spheres {
            const N: usize = 12;
            let at = |ring: usize, slice: usize| {
                let (u, v) = (std::f32::consts::PI * ring as f32 / N as f32, std::f32::consts::TAU * slice as f32 / N as f32);
                *center + Vec3::new(u.sin() * v.cos(), u.sin() * v.sin(), u.cos()) * *radius
            };
            for (r, s) in (0..N).flat_map(|r| (0..N).map(move |s| (r, s))) {
                if r > 0 {
                    add([at(r, s), at(r + 1, s), at(r, s + 1)]);
                }
                if r + 1 < N {
                    add([at(r, s + 1), at(r + 1, s), at(r + 1, s + 1)]);
                }
            }
        }
        g
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collisions_are_read_and_written() {
        let s = Surface { material: 5, flag: 1, brightness: 2, light: 3 };
        let mut col = Collision { name: "car".into(), id: 400, version: 3, ..Collision::default() };
        col.spheres.push((Vec3::X, 0.5, s));
        col.boxes.push((Vec3::splat(-1.0), Vec3::ONE, s));
        col.vertices = vec![Vec3::ZERO, Vec3::new(1.5, 0.0, 0.0), Vec3::new(0.0, -2.0, 0.25)];
        col.faces.push(([0, 1, 2], 7, 200));
        col.measure();
        let mut empty = Collision { name: "none".into(), version: 3, ..Collision::default() };
        empty.measure();
        let data = write(&[col.clone(), empty.clone()]).unwrap();
        assert_eq!(read(&data).unwrap(), [col.clone(), empty]);
        assert_eq!(col.geometry().indices.len(), 3 + 36 + 6 * 12 * 11);
        // The faces of boxes and spheres look outwards.
        let g = Collision { boxes: col.boxes.clone(), spheres: vec![(Vec3::ZERO, 1.0, s)], ..Collision::default() }.geometry();
        assert!(g.positions.iter().zip(&g.normals).all(|(p, n)| p.dot(*n) > 0.0));
        for n in 0..data.len() {
            let _ = read(&data[..n]);
        }
        let from = Collision::from_geometry("x", &[col.geometry()]);
        assert_eq!(from.faces.len() * 3, from.vertices.len());
        assert!(write(&[Collision { vertices: vec![Vec3::splat(300.0)], ..Collision::default() }]).is_err());
    }
}
