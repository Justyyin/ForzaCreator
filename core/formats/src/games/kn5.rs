//! Models of Assetto Corsa (KN5): textures, materials and a tree of nodes in one file.

use super::Read;
use crate::{Result, err, geometry::Geometry};
use glam::{Mat4, Vec2, Vec3};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Property {
    pub name: String,
    pub value: f32,
    /// Two, three and four more numbers
    pub more: [f32; 9],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Material {
    pub name: String,
    pub shader: String,
    /// 0 opaque, 1 see-through, 2 alpha to coverage
    pub blend: u8,
    pub alpha_test: bool,
    pub depth: u32,
    pub properties: Vec<Property>,
    /// Name of the slot, its number, name of the texture
    pub textures: Vec<(String, u32, String)>,
}

#[derive(Clone, Debug)]
pub struct Mesh {
    pub geometry: Geometry,
    pub material: usize,
    pub transparent: bool,
    pub visible: bool,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub name: String,
    pub place: Mat4,
    pub mesh: Option<Mesh>,
    pub children: Vec<Node>,
}

#[derive(Clone, Default)]
pub struct Kn5 {
    pub version: u32,
    pub textures: Vec<(String, Vec<u8>)>,
    pub materials: Vec<Material>,
    pub root: Option<Node>,
}

const HEAD: &[u8] = b"sc6969";

impl Node {
    pub fn group(name: impl Into<String>, place: Vec3, children: Vec<Node>) -> Self {
        Self { name: name.into(), place: Mat4::from_translation(place), mesh: None, children }
    }
    pub fn mesh(name: impl Into<String>, geometry: Geometry, material: usize, transparent: bool) -> Self {
        Self { name: name.into(), place: Mat4::IDENTITY, mesh: Some(Mesh { geometry, material, transparent, visible: true }), children: Vec::new() }
    }
}

impl Kn5 {
    pub fn read(data: &[u8]) -> Result<Self> {
        if !data.starts_with(HEAD) {
            return err("This is not a model of Assetto Corsa, or its maker protected it");
        }
        let mut r = Read::new(data);
        r.at = 6;
        let mut out = Self { version: r.u32()?, ..Self::default() };
        if !(3..=6).contains(&out.version) {
            return err(format!("Models of version {} are not known", out.version));
        }
        if out.version > 5 {
            r.u32()?;
        }
        for _ in 0..r.u32()? {
            if r.u32()? == 0 {
                continue;
            }
            let name = r.text()?;
            let size = r.u32()? as usize;
            out.textures.push((name, r.take(size)?.to_vec()));
        }
        for _ in 0..r.u32()? {
            let mut m = Material { name: r.text()?, shader: r.text()?, blend: r.u8()?, alpha_test: r.u8()? != 0, ..Material::default() };
            if out.version > 4 {
                m.depth = r.u32()?;
            }
            for _ in 0..r.u32()? {
                let (name, value) = (r.text()?, r.f32()?);
                let mut more = [0.0; 9];
                for v in &mut more {
                    *v = r.f32()?;
                }
                m.properties.push(Property { name, value, more });
            }
            for _ in 0..r.u32()? {
                m.textures.push((r.text()?, r.u32()?, r.text()?));
            }
            out.materials.push(m);
        }
        out.root = Some(node(&mut r, 0)?);
        Ok(out)
    }

    pub fn write(&self) -> Result<Vec<u8>> {
        let Some(root) = &self.root else { return err("The model has no content") };
        let mut out = HEAD.to_vec();
        out.extend(5u32.to_le_bytes());
        out.extend((self.textures.len() as u32).to_le_bytes());
        for (name, data) in &self.textures {
            out.extend(1u32.to_le_bytes());
            text(&mut out, name);
            out.extend((data.len() as u32).to_le_bytes());
            out.extend(data);
        }
        out.extend((self.materials.len() as u32).to_le_bytes());
        for m in &self.materials {
            text(&mut out, &m.name);
            text(&mut out, &m.shader);
            out.extend([m.blend, u8::from(m.alpha_test)]);
            out.extend(m.depth.to_le_bytes());
            out.extend((m.properties.len() as u32).to_le_bytes());
            for p in &m.properties {
                text(&mut out, &p.name);
                out.extend(p.value.to_le_bytes());
                p.more.iter().for_each(|v| out.extend(v.to_le_bytes()));
            }
            out.extend((m.textures.len() as u32).to_le_bytes());
            for (slot, number, name) in &m.textures {
                text(&mut out, slot);
                out.extend(number.to_le_bytes());
                text(&mut out, name);
            }
        }
        put(&mut out, root)?;
        Ok(out)
    }

    /// All meshes in their places, with the names of the nodes above them
    pub fn meshes(&self) -> Vec<(String, Mesh)> {
        fn walk(n: &Node, above: Mat4, path: &str, out: &mut Vec<(String, Mesh)>) {
            let place = above * n.place;
            let path = if path.is_empty() { n.name.clone() } else { format!("{path}/{}", n.name) };
            if let Some(m) = &n.mesh {
                let mut m = m.clone();
                let turn = glam::Mat3::from_mat4(place).inverse().transpose();
                m.geometry.positions.iter_mut().for_each(|p| *p = place.transform_point3(*p));
                m.geometry.normals.iter_mut().for_each(|p| *p = (turn * *p).normalize_or_zero());
                out.push((path.clone(), m));
            }
            n.children.iter().for_each(|c| walk(c, place, &path, out));
        }
        let mut out = Vec::new();
        if let Some(root) = &self.root {
            walk(root, Mat4::IDENTITY, "", &mut out);
        }
        out
    }
}

fn node(r: &mut Read, depth: usize) -> Result<Node> {
    if depth > 64 {
        return err("The model is nested too deeply. It is damaged");
    }
    let (kind, name, count, active) = (r.u32()?, r.text()?, r.u32()?, r.u8()? != 0);
    let mut out = Node { name: name.clone(), place: Mat4::IDENTITY, mesh: None, children: Vec::new() };
    match kind {
        1 => {
            let mut m = [0.0; 16];
            for v in &mut m {
                *v = r.f32()?;
            }
            out.place = Mat4::from_cols_array(&m);
        }
        2 | 3 => {
            let flags = r.take(3)?;
            let (visible, transparent) = (flags[1] != 0 && active, flags[2] != 0);
            if kind == 3 {
                for _ in 0..r.u32()? {
                    r.text()?;
                    r.take(64)?;
                }
            }
            let corners = r.u32()? as usize;
            let stride = if kind == 3 { 76 } else { 44 };
            let data = r.take(corners.saturating_mul(stride))?;
            let mut g = Geometry { name, uvs: vec![Vec::new()], ..Geometry::default() };
            for v in data.chunks_exact(stride) {
                let f = |i: usize| f32::from_le_bytes(v[i * 4..i * 4 + 4].try_into().unwrap());
                g.positions.push(Vec3::new(f(0), f(1), f(2)));
                g.normals.push(Vec3::new(f(3), f(4), f(5)));
                g.uvs[0].push(Vec2::new(f(6), 1.0 - f(7)));
            }
            let indices = r.u32()? as usize;
            g.indices = r.take(indices.saturating_mul(2))?.as_chunks::<2>().0.iter().map(|b| u32::from(u16::from_le_bytes(*b))).collect();
            g.indices.truncate(g.indices.len() / 3 * 3);
            if g.indices.iter().any(|i| *i as usize >= corners) {
                return err("The model is damaged: a triangle has no corner");
            }
            let material = r.u32()? as usize;
            // Layer and distances; plain meshes have a sphere around them and one more switch.
            r.take(if kind == 3 { 12 } else { 29 })?;
            out.mesh = Some(Mesh { geometry: g, material, transparent, visible });
        }
        k => return err(format!("The model has a part of the unknown kind {k}")),
    }
    for _ in 0..count {
        out.children.push(node(r, depth + 1)?);
    }
    Ok(out)
}

fn text(out: &mut Vec<u8>, t: &str) {
    out.extend((t.len() as u32).to_le_bytes());
    out.extend(t.as_bytes());
}

fn put(out: &mut Vec<u8>, n: &Node) -> Result<()> {
    let floats = |out: &mut Vec<u8>, all: &[f32]| all.iter().for_each(|v| out.extend(v.to_le_bytes()));
    out.extend(if n.mesh.is_some() { 2u32 } else { 1 }.to_le_bytes());
    text(out, &n.name);
    out.extend(if n.mesh.is_some() { 0 } else { n.children.len() as u32 }.to_le_bytes());
    out.push(1);
    let Some(m) = &n.mesh else {
        floats(out, &n.place.to_cols_array());
        return n.children.iter().try_for_each(|c| put(out, c));
    };
    let g = &m.geometry;
    if g.positions.len() > 65_535 {
        return err(format!("{} has more than 65535 corners", n.name));
    }
    out.extend([1, u8::from(m.visible), u8::from(m.transparent)]);
    out.extend((g.positions.len() as u32).to_le_bytes());
    let tangents = crate::rage::tangents(g);
    for (i, p) in g.positions.iter().enumerate() {
        let (normal, uv) = (g.normals.get(i).copied().unwrap_or(Vec3::Y), g.uvs.first().and_then(|u| u.get(i)).copied().unwrap_or(Vec2::ZERO));
        floats(out, &p.to_array());
        floats(out, &normal.to_array());
        floats(out, &[uv.x, 1.0 - uv.y]);
        floats(out, &tangents[i].normalize_or(Vec3::X).to_array());
    }
    out.extend((g.indices.len() as u32).to_le_bytes());
    g.indices.iter().for_each(|i| out.extend((*i as u16).to_le_bytes()));
    out.extend((m.material as u32).to_le_bytes());
    out.extend(0u32.to_le_bytes());
    floats(out, &[0.0, 0.0]);
    let (low, high) = if g.positions.is_empty() { (Vec3::ZERO, Vec3::ZERO) } else { crate::car::bounds(g.positions.iter()) };
    floats(out, &((low + high) / 2.0).to_array());
    floats(out, &[(high - low).length() / 2.0]);
    out.push(1);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_come_back() {
        let g = Geometry { positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y], normals: vec![Vec3::Z; 3], uvs: vec![vec![Vec2::ZERO, Vec2::X, Vec2::new(0.0, 0.25)]], indices: vec![0, 1, 2], ..Geometry::default() };
        let material = Material { name: "m".into(), shader: "ksPerPixel".into(), blend: 1, properties: vec![Property { name: "ksDiffuse".into(), value: 0.4, more: [0.0; 9] }], textures: vec![("txDiffuse".into(), 0, "a.dds".into())], ..Material::default() };
        let model = Kn5 { version: 5, textures: vec![("a.dds".into(), vec![1, 2, 3])], materials: vec![material.clone()], root: Some(Node::group("root", Vec3::ZERO, vec![Node::group("WHEEL_LF", Vec3::new(0.8, 0.3, 1.2), vec![Node::mesh("tire", g, 0, true)])])) };
        let data = model.write().unwrap();
        let again = Kn5::read(&data).unwrap();
        assert_eq!((again.textures.len(), &again.materials[0]), (1, &material));
        let (path, mesh) = &again.meshes()[0];
        assert_eq!((path.as_str(), mesh.geometry.positions[1], mesh.geometry.uvs[0][2].y, mesh.transparent), ("root/WHEEL_LF/tire", Vec3::new(1.8, 0.3, 1.2), 0.25, true));
        for i in 6..data.len() {
            let mut bad = data.clone();
            bad[i] ^= 0x7F;
            let _ = Kn5::read(&bad);
            let _ = Kn5::read(&data[..i]);
        }
    }
}
