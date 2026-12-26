//! FBX files: reading binary and text, writing binary.

use crate::{Error, Result, err, geometry::Geometry, import::Welder, model::Bone, reader::Reader};
use glam::{DMat4, DQuat, DVec3, Mat4, Vec2, Vec3, Vec4};
use std::{
    collections::HashMap,
    io::{Read as _, Write as _},
};

const MAGIC: &[u8] = b"Kaydara FBX Binary  \0\x1a\0";

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i64),
    Float(f64),
    Text(String),
    Ints(Vec<i64>),
    Floats(Vec<f64>),
    Raw(Vec<u8>),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Node {
    pub name: String,
    pub values: Vec<Value>,
    pub children: Vec<Node>,
}

impl Node {
    pub fn new(name: &str, values: Vec<Value>) -> Self {
        Self { name: name.into(), values, children: Vec::new() }
    }
    fn with(mut self, children: Vec<Node>) -> Self {
        self.children = children;
        self
    }
    pub fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |c| c.name == name)
    }
    fn int(&self, i: usize) -> Option<i64> {
        match self.values.get(i)? {
            Value::Int(v) => Some(*v),
            Value::Float(v) => Some(*v as i64),
            _ => None,
        }
    }
    fn text(&self, i: usize) -> &str {
        match self.values.get(i) {
            Some(Value::Text(t)) => t,
            _ => "",
        }
    }
    /// Name without the class, which stands behind a zero byte or in front of "::".
    fn title(&self) -> &str {
        let text = self.text(1);
        let text = text.split('\0').next().unwrap_or(text);
        text.rsplit("::").next().unwrap_or(text)
    }
    /// Numbers of an array, or of a list of single values as text files have it.
    fn floats(&self) -> Vec<f64> {
        let nested = self.child("a").unwrap_or(self);
        nested
            .values
            .iter()
            .flat_map(|v| match v {
                Value::Floats(v) => v.clone(),
                Value::Ints(v) => v.iter().map(|v| *v as f64).collect(),
                Value::Float(v) => vec![*v],
                Value::Int(v) => vec![*v as f64],
                _ => Vec::new(),
            })
            .collect()
    }
    fn ints(&self) -> Vec<i64> {
        self.floats().iter().map(|v| *v as i64).collect()
    }
    /// Entry of a "Properties70" block.
    fn property(&self, name: &str) -> Option<Vec<f64>> {
        let entry = self.child("Properties70")?.all("P").find(|p| p.text(0) == name)?;
        let values = entry.values.iter().skip(4);
        Some(values.filter_map(|v| if let Value::Float(v) = v { Some(*v) } else if let Value::Int(v) = v { Some(*v as f64) } else { None }).collect())
    }
    fn vector(&self, name: &str, default: f64) -> DVec3 {
        self.property(name).filter(|v| v.len() >= 3).map_or(DVec3::splat(default), |v| DVec3::new(v[0], v[1], v[2]))
    }
}

// ---------------------------------------------------------------- reading

pub fn parse(data: &[u8]) -> Result<Node> {
    if !data.starts_with(&MAGIC[..18]) {
        return text(&String::from_utf8_lossy(data));
    }
    let mut r = Reader::at(data, 23);
    let wide = r.u32()? >= 7500;
    let mut root = Node::default();
    while let Some(node) = binary(data, &mut r, wide, 0)? {
        root.children.push(node);
    }
    Ok(root)
}

fn binary<'a>(data: &'a [u8], r: &mut Reader<'a>, wide: bool, depth: usize) -> Result<Option<Node>> {
    if depth > 64 {
        return err("FBX: nested too deeply");
    }
    let size = |r: &mut Reader| -> Result<usize> {
        if wide { Ok(u64::from_le_bytes(r.bytes(8)?.try_into().expect("eight bytes")) as usize) } else { Ok(r.u32()? as usize) }
    };
    let (end, count, _) = (size(r)?, size(r)?, size(r)?);
    let name_len = r.u8()? as usize;
    let mut node = Node { name: String::from_utf8_lossy(r.bytes(name_len)?).into_owned(), ..Node::default() };
    if end == 0 {
        return Ok(None);
    }
    if end > data.len() || end < r.pos() {
        return err("FBX: damaged file");
    }
    for _ in 0..count {
        node.values.push(match r.u8()? {
            b'Y' => Value::Int(r.i16()?.into()),
            b'C' | b'B' => Value::Int(r.u8()?.into()),
            b'I' => Value::Int(r.i32()?.into()),
            b'L' => Value::Int(i64::from_le_bytes(r.bytes(8)?.try_into().expect("8"))),
            b'F' => Value::Float(r.f32()?.into()),
            b'D' => Value::Float(f64::from_le_bytes(r.bytes(8)?.try_into().expect("8"))),
            b'S' => {
                let len = r.count(1)?;
                Value::Text(String::from_utf8_lossy(r.bytes(len)?).into_owned())
            }
            b'R' => {
                let len = r.count(1)?;
                Value::Raw(r.bytes(len)?.to_vec())
            }
            kind @ (b'f' | b'd' | b'i' | b'l' | b'b' | b'c') => {
                let (count, packed, len) = (r.u32()? as usize, r.u32()?, r.u32()? as usize);
                let width = match kind {
                    b'd' | b'l' => 8,
                    b'f' | b'i' => 4,
                    _ => 1,
                };
                let expected = count.saturating_mul(width);
                let raw = r.bytes(if packed == 1 { len } else { expected })?;
                let bytes = if packed == 1 {
                    let mut out = Vec::new();
                    let source = flate2::read::ZlibDecoder::new(raw).take(expected as u64);
                    std::io::BufReader::new(source).read_to_end(&mut out).map_err(|e| Error(format!("FBX: {e}")))?;
                    out
                } else {
                    raw.to_vec()
                };
                if bytes.len() != expected {
                    return err("FBX: an array is shorter than stated");
                }
                match kind {
                    b'd' => Value::Floats(bytes.as_chunks::<8>().0.iter().map(|b| f64::from_le_bytes(*b)).collect()),
                    b'f' => Value::Floats(bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b).into()).collect()),
                    b'l' => Value::Ints(bytes.as_chunks::<8>().0.iter().map(|b| i64::from_le_bytes(*b)).collect()),
                    b'i' => Value::Ints(bytes.as_chunks::<4>().0.iter().map(|b| i32::from_le_bytes(*b).into()).collect()),
                    _ => Value::Ints(bytes.iter().map(|b| i64::from(*b)).collect()),
                }
            }
            kind => return err(format!("FBX: unknown value type 0x{kind:02X}")),
        });
    }
    while r.pos() < end {
        match binary(data, r, wide, depth + 1)? {
            Some(child) => node.children.push(child),
            None => break,
        }
    }
    *r = Reader::at(data, end);
    Ok(Some(node))
}

fn text(source: &str) -> Result<Node> {
    if !source.contains("FBXHeaderExtension") && !source.contains("Objects:") {
        return err("Not an FBX file");
    }
    let mut stack = vec![Node::default()];
    let mut chars = source.char_indices().peekable();
    let finish = |stack: &mut Vec<Node>| {
        let node = stack.pop().expect("at least the root");
        stack.last_mut().expect("parent").children.push(node);
    };
    // True while the values of the newest node may still go on.
    let mut open = false;
    let mut braces = 0;
    while let Some((start, c)) = chars.next() {
        match c {
            ';' => while chars.next_if(|c| c.1 != '\n').is_some() {},
            '"' => {
                while chars.next_if(|c| c.1 != '"').is_some() {}
                let end = chars.next().map_or(source.len(), |c| c.0);
                stack.last_mut().expect("node").values.push(Value::Text(source[start + 1..end].replace("&quot;", "\"")));
            }
            '{' => {
                if !open {
                    return err("FBX: unexpected bracket");
                }
                open = false;
                braces += 1;
                if braces > 64 {
                    return err("FBX: nested too deeply");
                }
            }
            '}' => {
                if open {
                    finish(&mut stack);
                    open = false;
                }
                if braces == 0 {
                    return err("FBX: unexpected bracket");
                }
                braces -= 1;
                finish(&mut stack);
            }
            c if c.is_whitespace() || c == ',' => {}
            '*' => while chars.next_if(|c| c.1.is_ascii_digit()).is_some() {},
            _ => {
                let mut end = start + c.len_utf8();
                while let Some((i, c)) = chars.next_if(|c| !c.1.is_whitespace() && !",{}:\"".contains(c.1)) {
                    end = i + c.len_utf8();
                }
                let word = &source[start..end];
                if chars.next_if(|c| c.1 == ':').is_some() {
                    if open {
                        finish(&mut stack);
                    }
                    stack.push(Node::new(word, Vec::new()));
                    open = true;
                    continue;
                }
                let node = stack.last_mut().expect("node");
                match word.parse::<i64>() {
                    Ok(v) => node.values.push(Value::Int(v)),
                    Err(_) => match word.parse::<f64>() {
                        Ok(v) => node.values.push(Value::Float(v)),
                        Err(_) => node.values.push(Value::Text(word.into())),
                    },
                }
            }
        }
    }
    while stack.len() > 1 {
        finish(&mut stack);
    }
    Ok(stack.pop().expect("root"))
}

// ---------------------------------------------------------------- import

/// Data of a layer such as normals: how the values belong to the corners.
struct Layer {
    values: Vec<f64>,
    indices: Vec<i64>,
    per_vertex: bool,
    width: usize,
}

impl Layer {
    fn read(node: &Node, values: &str, indices: &str, width: usize) -> Self {
        let mapping = node.child("MappingInformationType").map_or("", |n| n.text(0));
        Self {
            values: node.child(values).map(Node::floats).unwrap_or_default(),
            indices: node.child(indices).map(Node::ints).unwrap_or_default(),
            per_vertex: mapping.starts_with("ByVert"),
            width,
        }
    }
    fn at(&self, corner: usize, vertex: usize) -> Option<&[f64]> {
        let i = if self.per_vertex { vertex } else { corner };
        let i = if self.indices.is_empty() { i } else { usize::try_from(*self.indices.get(i)?).ok()? };
        self.values.get(i * self.width..(i + 1) * self.width)
    }
}

fn euler(degrees: DVec3) -> DQuat {
    let r = degrees * std::f64::consts::PI / 180.0;
    DQuat::from_rotation_z(r.z) * DQuat::from_rotation_y(r.y) * DQuat::from_rotation_x(r.x)
}

fn local_transform(model: &Node) -> DMat4 {
    let v = |name| model.vector(name, 0.0);
    let (t, pivot_r, pivot_s) = (v("Lcl Translation"), v("RotationPivot"), v("ScalingPivot"));
    let rotation = euler(v("PreRotation")) * euler(v("Lcl Rotation")) * euler(v("PostRotation")).inverse();
    let scale = model.vector("Lcl Scaling", 1.0);
    DMat4::from_translation(t + v("RotationOffset") + pivot_r)
        * DMat4::from_quat(rotation)
        * DMat4::from_translation(v("ScalingOffset") - pivot_r + pivot_s)
        * DMat4::from_scale(scale)
        * DMat4::from_translation(-pivot_s)
}

/// Turns the file's axes into X right, Y up, and its unit into metres.
fn axes(root: &Node) -> DMat4 {
    let Some(settings) = root.child("GlobalSettings") else { return DMat4::from_scale(DVec3::splat(0.01)) };
    let number = |name: &str, or: f64| settings.property(name).and_then(|v| v.first().copied()).unwrap_or(or);
    let axis = |name: &str, sign: &str, or: usize| {
        let mut v = [0.0; 3];
        v[(number(name, or as f64) as usize).min(2)] = if number(sign, 1.0) < 0.0 { -1.0 } else { 1.0 };
        DVec3::from_array(v)
    };
    let (up, front) = (axis("UpAxis", "UpAxisSign", 1), axis("FrontAxis", "FrontAxisSign", 2));
    let right = axis("CoordAxis", "CoordAxisSign", 0);
    let to = glam::DMat3::from_cols(right, up, front).transpose();
    let to = if to.determinant().abs() > 0.5 { to } else { glam::DMat3::IDENTITY };
    DMat4::from_scale(DVec3::splat(number("UnitScaleFactor", 1.0) / 100.0)) * DMat4::from_mat3(to)
}

pub fn import(data: &[u8]) -> Result<Vec<Geometry>> {
    let root = parse(data)?;
    let Some(objects) = root.child("Objects") else { return err("FBX: the file contains no objects") };
    let models: HashMap<i64, &Node> = objects.all("Model").filter_map(|n| Some((n.int(0)?, n))).collect();
    let materials: HashMap<i64, &Node> = objects.all("Material").filter_map(|n| Some((n.int(0)?, n))).collect();
    let mut parents: HashMap<i64, i64> = HashMap::new();
    let mut users: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut used_materials: HashMap<i64, Vec<&str>> = HashMap::new();
    for c in root.child("Connections").into_iter().flat_map(|n| n.all("C")) {
        let (Some(from), Some(to)) = (c.int(1), c.int(2)) else { continue };
        if models.contains_key(&from) {
            parents.insert(from, to);
        } else if let Some(material) = materials.get(&from) {
            used_materials.entry(to).or_default().push(material.title());
        } else {
            users.entry(from).or_default().push(to);
        }
    }
    let axes = axes(&root);
    let mut out = Vec::new();
    for geometry in objects.all("Geometry").filter(|g| g.text(2) == "Mesh") {
        let points = geometry.child("Vertices").map(Node::floats).unwrap_or_default();
        let corners = geometry.child("PolygonVertexIndex").map(Node::ints).unwrap_or_default();
        let id = geometry.int(0).unwrap_or(0);
        let instances: Vec<Option<i64>> = match users.get(&id) {
            Some(list) => list.iter().filter(|m| models.contains_key(m)).map(|m| Some(*m)).collect(),
            None => vec![None],
        };
        let normals = geometry.child("LayerElementNormal").map(|n| Layer::read(n, "Normals", "NormalsIndex", 3));
        let colors = geometry.child("LayerElementColor").map(|n| Layer::read(n, "Colors", "ColorIndex", 4));
        let uvs: Vec<Layer> = geometry.all("LayerElementUV").map(|n| Layer::read(n, "UV", "UVIndex", 2)).collect();
        let slots = geometry.child("LayerElementMaterial").and_then(|n| n.child("Materials")).map(Node::ints).unwrap_or_default();

        for instance in instances {
            let mut world = DMat4::IDENTITY;
            let mut next = instance;
            for _ in 0..256 {
                let Some((id, model)) = next.and_then(|id| Some((id, models.get(&id)?))) else { break };
                world = local_transform(model) * world;
                next = parents.get(&id).copied();
            }
            let model = instance.and_then(|id| models.get(&id));
            if let Some(model) = model {
                world *= DMat4::from_translation(model.vector("GeometricTranslation", 0.0))
                    * DMat4::from_quat(euler(model.vector("GeometricRotation", 0.0)))
                    * DMat4::from_scale(model.vector("GeometricScaling", 1.0));
            }
            let world: Mat4 = (axes * world).as_mat4();
            let name = model.map_or(geometry.title(), |m| m.title());
            let names = instance.and_then(|id| used_materials.get(&id));
            let mut parts: Vec<(i64, Welder)> = Vec::new();
            let (mut start, mut polygon) = (0, 0);
            for (i, corner) in corners.iter().enumerate() {
                if *corner >= 0 {
                    continue;
                }
                let slot = slots.get(polygon).or(slots.first().filter(|_| slots.len() == 1)).copied().unwrap_or(0);
                polygon += 1;
                let part = parts.iter().position(|p| p.0 == slot).unwrap_or_else(|| {
                    let material = names.and_then(|n| n.get(usize::try_from(slot).ok()?)).copied().unwrap_or("Default");
                    parts.push((slot, Welder::new(name, material)));
                    parts.len() - 1
                });
                for k in start + 1..i {
                    for c in [start, k, k + 1] {
                        let vertex = if corners[c] < 0 { !corners[c] } else { corners[c] } as usize;
                        let Some(p) = points.get(vertex * 3..vertex * 3 + 3) else {
                            return err("FBX: a face points to a vertex that does not exist");
                        };
                        let vec3 = |v: &[f64]| Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32);
                        let normal = normals.as_ref().and_then(|l| l.at(c, vertex)).map(vec3);
                        let color = colors.as_ref().and_then(|l| l.at(c, vertex));
                        let color = color.map(|v| Vec4::new(v[0] as f32, v[1] as f32, v[2] as f32, v[3] as f32));
                        let uv = uvs.iter().map(|l| l.at(c, vertex).map_or(Vec2::ZERO, |v| Vec2::new(v[0] as f32, v[1] as f32)));
                        parts[part].1.corner(vec3(p), normal, &uv.collect::<Vec<_>>(), color);
                    }
                }
                start = i + 1;
            }
            for (_, part) in parts {
                let mut g = part.geometry;
                if g.normals.iter().all(|n| *n == Vec3::ZERO) {
                    g.normals.clear();
                }
                g.transform(world);
                out.push(g);
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- writing

fn write_node(out: &mut Vec<u8>, node: &Node) -> Result<()> {
    let start = out.len();
    out.extend([0; 24]);
    out.push(node.name.len() as u8);
    out.extend(node.name.as_bytes());
    let values = out.len();
    for value in &node.values {
        let mut array = |kind: u8, count: usize, bytes: Vec<u8>| -> Result<()> {
            let mut packed = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
            packed.write_all(&bytes)?;
            let packed = packed.finish()?;
            out.push(kind);
            for v in [count as u32, 1, packed.len() as u32] {
                out.extend(v.to_le_bytes());
            }
            out.extend(packed);
            Ok(())
        };
        match value {
            Value::Floats(v) => array(b'd', v.len(), v.iter().flat_map(|v| v.to_le_bytes()).collect())?,
            Value::Ints(v) => array(b'i', v.len(), v.iter().flat_map(|v| (*v as i32).to_le_bytes()).collect())?,
            // Identifiers need 64 bits, all other numbers are expected with 32.
            Value::Int(v) if v.unsigned_abs() > i32::MAX as u64 || node.name == "C" || is_object(&node.name) => {
                out.push(b'L');
                out.extend(v.to_le_bytes());
            }
            Value::Int(v) => {
                out.push(b'I');
                out.extend((*v as i32).to_le_bytes());
            }
            Value::Float(v) => {
                out.push(b'D');
                out.extend(v.to_le_bytes());
            }
            Value::Text(t) => {
                out.push(b'S');
                out.extend((t.len() as u32).to_le_bytes());
                out.extend(t.as_bytes());
            }
            Value::Raw(b) => {
                out.push(b'R');
                out.extend((b.len() as u32).to_le_bytes());
                out.extend(b);
            }
        }
    }
    let values_len = (out.len() - values) as u64;
    if !node.children.is_empty() || node.values.is_empty() {
        node.children.iter().try_for_each(|c| write_node(out, c))?;
        out.extend([0; 25]);
    }
    let end = out.len() as u64;
    for (i, v) in [end, node.values.len() as u64, values_len].into_iter().enumerate() {
        out[start + i * 8..start + i * 8 + 8].copy_from_slice(&v.to_le_bytes());
    }
    Ok(())
}

fn is_object(name: &str) -> bool {
    matches!(name, "Geometry" | "Model" | "Material" | "Texture" | "Video")
}

pub fn write(root: &Node) -> Result<Vec<u8>> {
    let mut out = MAGIC.to_vec();
    out.extend(7500u32.to_le_bytes());
    root.children.iter().try_for_each(|n| write_node(&mut out, n))?;
    out.extend([0; 25]);
    // Fixed end of every binary file.
    out.extend([0xFA, 0xBC, 0xAB, 0x09, 0xD0, 0xC8, 0xD4, 0x66, 0xB1, 0x76, 0xFB, 0x83, 0x1C, 0xF7, 0x26, 0x7E]);
    out.extend([0; 4]);
    out.resize(out.len().next_multiple_of(16), 0);
    out.extend(7500u32.to_le_bytes());
    out.extend([0; 120]);
    out.extend([0xF8, 0x5A, 0x8C, 0x6A, 0xDE, 0xF5, 0xD9, 0x7E, 0xEC, 0xE9, 0x0C, 0xE3, 0x75, 0x8F, 0x29, 0x0B]);
    Ok(out)
}

/// Color and texture of an exported material.
#[derive(Debug, Clone, Default)]
pub struct Surface {
    pub name: String,
    pub color: Vec3,
    pub opacity: f32,
    /// Path of a picture, relative to the FBX file
    pub texture: Option<String>,
}

/// Writes objects with their materials. Positions are in metres, Y is up.
pub fn export(objects: &[Geometry], surfaces: &[Surface], bones: &[Bone]) -> Result<Vec<u8>> {
    let int = |v: i64| Value::Int(v);
    let text = |t: &str| Value::Text(t.into());
    let class = |name: &str, class: &str| Value::Text(format!("{name}\0\x01{class}"));
    let p = |name: &str, kind: &str, label: &str, values: Vec<Value>| {
        let mut all = vec![text(name), text(kind), text(label), text("")];
        all.extend(values);
        Node::new("P", all)
    };
    let one = |name: &str, value: Value| Node::new(name, vec![value]);
    let mut nodes = vec![
        Node::new("FBXHeaderExtension", vec![]).with(vec![one("FBXHeaderVersion", int(1003)), one("FBXVersion", int(7500))]),
        Node::new("GlobalSettings", vec![]).with(vec![
            one("Version", int(1000)),
            Node::new("Properties70", vec![]).with(vec![
                p("UpAxis", "int", "Integer", vec![int(1)]),
                p("UpAxisSign", "int", "Integer", vec![int(1)]),
                p("FrontAxis", "int", "Integer", vec![int(2)]),
                p("FrontAxisSign", "int", "Integer", vec![int(1)]),
                p("CoordAxis", "int", "Integer", vec![int(0)]),
                p("CoordAxisSign", "int", "Integer", vec![int(1)]),
                p("UnitScaleFactor", "double", "Number", vec![Value::Float(100.0)]),
            ]),
        ]),
    ];
    let (mut list, mut links) = (Vec::new(), Vec::new());
    let mut link = |kind: &str, from: i64, to: i64, property: Option<&str>| {
        let mut values = vec![text(kind), int(from), int(to)];
        values.extend(property.map(text));
        links.push(Node::new("C", values));
    };
    let material_id = |i: usize| 3_000_000_000 + i as i64;
    for (i, s) in surfaces.iter().enumerate() {
        let color = [s.color.x, s.color.y, s.color.z].map(|v| Value::Float(v.into())).to_vec();
        let mut material = Node::new("Material", vec![int(material_id(i)), class(&s.name, "Material"), text("")]);
        material.children = vec![
            one("Version", int(102)),
            one("ShadingModel", text("phong")),
            Node::new("Properties70", vec![]).with(vec![
                p("DiffuseColor", "Color", "", color),
                p("Opacity", "double", "Number", vec![Value::Float(s.opacity.into())]),
                p("TransparencyFactor", "Number", "", vec![Value::Float((1.0 - s.opacity).into())]),
            ]),
        ];
        list.push(material);
        if let Some(file) = &s.texture {
            let id = 4_000_000_000 + i as i64;
            let mut texture = Node::new("Texture", vec![int(id), class(&s.name, "Texture"), text("")]);
            texture.children = vec![one("Type", text("TextureVideoClip")), one("FileName", text(file)), one("RelativeFilename", text(file))];
            list.push(texture);
            link("OP", id, material_id(i), Some("DiffuseColor"));
        }
    }
    for (i, g) in objects.iter().enumerate() {
        let (geometry_id, model_id) = (1_000_000_000 + i as i64, 2_000_000_000 + i as i64);
        let mut corners: Vec<i64> = g.indices.iter().map(|v| i64::from(*v)).collect();
        corners.as_chunks_mut::<3>().0.iter_mut().for_each(|t| t[2] = !t[2]);
        let per_vertex = |name: &str, number: usize, title: &str, values: &str, data: Vec<f64>| {
            Node::new(name, vec![int(number as i64)]).with(vec![
                one("Version", int(101)),
                one("Name", text(title)),
                one("MappingInformationType", text("ByVertice")),
                one("ReferenceInformationType", text("Direct")),
                one(values, Value::Floats(data)),
            ])
        };
        let mut geometry = Node::new("Geometry", vec![int(geometry_id), class(&g.name, "Geometry"), text("Mesh")]);
        geometry.children = vec![
            one("GeometryVersion", int(124)),
            one("Vertices", Value::Floats(g.positions.iter().flat_map(|p| p.to_array()).map(f64::from).collect())),
            one("PolygonVertexIndex", Value::Ints(corners)),
        ];
        let mut layers = vec![Vec::new(); g.uvs.len().max(1)];
        let entry = |kind: &str, i: usize| {
            Node::new("LayerElement", vec![]).with(vec![one("Type", text(kind)), one("TypedIndex", int(i as i64))])
        };
        if g.normals.len() == g.positions.len() {
            let data = g.normals.iter().flat_map(|n| n.to_array()).map(f64::from).collect();
            geometry.children.push(per_vertex("LayerElementNormal", 0, "", "Normals", data));
            layers[0].push(entry("LayerElementNormal", 0));
        }
        if let Some(colors) = &g.colors {
            let data = colors.iter().flat_map(|c| c.to_array()).map(f64::from).collect();
            geometry.children.push(per_vertex("LayerElementColor", 0, "Color", "Colors", data));
            layers[0].push(entry("LayerElementColor", 0));
        }
        for (c, uvs) in g.uvs.iter().enumerate() {
            // Texture coordinates are read reliably everywhere only with an index per corner.
            let mut uv = per_vertex("LayerElementUV", c, &format!("UV{c}"), "UV", uvs.iter().flat_map(|v| v.to_array()).map(f64::from).collect());
            uv.children[2] = one("MappingInformationType", text("ByPolygonVertex"));
            uv.children[3] = one("ReferenceInformationType", text("IndexToDirect"));
            uv.children.push(one("UVIndex", Value::Ints(g.indices.iter().map(|v| i64::from(*v)).collect())));
            geometry.children.push(uv);
            layers[c].push(entry("LayerElementUV", c));
        }
        let mut material = Node::new("LayerElementMaterial", vec![int(0)]);
        material.children = vec![
            one("Version", int(101)),
            one("Name", text("")),
            one("MappingInformationType", text("AllSame")),
            one("ReferenceInformationType", text("IndexToDirect")),
            one("Materials", Value::Ints(vec![0])),
        ];
        geometry.children.push(material);
        layers[0].push(entry("LayerElementMaterial", 0));
        for (n, elements) in layers.into_iter().enumerate() {
            let mut layer = Node::new("Layer", vec![int(n as i64)]);
            layer.children.push(one("Version", int(100)));
            layer.children.extend(elements);
            geometry.children.push(layer);
        }
        list.push(geometry);
        let mut model = Node::new("Model", vec![int(model_id), class(&g.name, "Model"), text("Mesh")]);
        model.children = vec![one("Version", int(232)), Node::new("Properties70", vec![]).with(vec![p("DefaultAttributeIndex", "int", "Integer", vec![int(0)])])];
        list.push(model);
        link("OO", model_id, 0, None);
        link("OO", geometry_id, model_id, None);
        if let Some(m) = surfaces.iter().position(|s| s.name == g.material) {
            link("OO", material_id(m), model_id, None);
        }
    }
    let bone_id = |i: usize| 5_000_000_000 + i as i64;
    let matrix = |m: Mat4| Value::Floats(m.to_cols_array().map(f64::from).to_vec());
    for (i, bone) in bones.iter().enumerate() {
        let parent = usize::try_from(bone.parent).ok();
        let local = parent.map_or(bone.world, |p| bones[p].world.inverse() * bone.world).as_dmat4();
        let (scale, turn, place) = local.to_scale_rotation_translation();
        let (z, y, x) = turn.to_euler(glam::EulerRot::ZYX);
        let values = |v: DVec3| v.to_array().map(Value::Float).to_vec();
        let id = 6_000_000_000 + i as i64;
        list.push(Node::new("NodeAttribute", vec![int(id), class(&bone.name, "NodeAttribute"), text("LimbNode")]).with(vec![one("TypeFlags", text("Skeleton"))]));
        let mut model = Node::new("Model", vec![int(bone_id(i)), class(&bone.name, "Model"), text("LimbNode")]);
        model.children = vec![
            one("Version", int(232)),
            Node::new("Properties70", vec![]).with(vec![
                p("Lcl Translation", "Lcl Translation", "", values(place)),
                p("Lcl Rotation", "Lcl Rotation", "", values(DVec3::new(x, y, z).map(f64::to_degrees))),
                p("Lcl Scaling", "Lcl Scaling", "", values(scale)),
            ]),
        ];
        list.push(model);
        link("OO", id, bone_id(i), None);
        link("OO", bone_id(i), parent.map_or(0, bone_id), None);
    }
    let mut deformers = 0;
    for (i, g) in objects.iter().enumerate() {
        let Some(bone) = g.bone else { continue };
        let (skin, cluster) = (7_000_000_000 + i as i64, 8_000_000_000 + i as i64);
        list.push(Node::new("Deformer", vec![int(skin), class("", "Deformer"), text("Skin")]).with(vec![one("Version", int(101)), one("Link_DeformAcuracy", Value::Float(50.0))]));
        list.push(Node::new("Deformer", vec![int(cluster), class("", "SubDeformer"), text("Cluster")]).with(vec![
            one("Version", int(100)),
            Node::new("UserData", vec![text(""), text("")]),
            one("Indexes", Value::Ints((0..g.positions.len() as i64).collect())),
            one("Weights", Value::Floats(vec![1.0; g.positions.len()])),
            one("Transform", matrix(bones[bone].world.inverse())),
            one("TransformLink", matrix(bones[bone].world)),
        ]));
        link("OO", skin, 1_000_000_000 + i as i64, None);
        link("OO", cluster, skin, None);
        link("OO", bone_id(bone), cluster, None);
        deformers += 2;
    }
    if !bones.is_empty() {
        let pose = |id: i64, m: Mat4| Node::new("PoseNode", vec![]).with(vec![one("Node", int(id)), one("Matrix", matrix(m))]);
        let mut poses: Vec<Node> = (0..objects.len()).map(|i| pose(2_000_000_000 + i as i64, Mat4::IDENTITY)).collect();
        poses.extend(bones.iter().enumerate().map(|(i, b)| pose(bone_id(i), b.world)));
        let mut node = Node::new("Pose", vec![int(9_000_000_000), class("BindPose", "Pose"), text("BindPose")]);
        node.children = vec![one("Type", text("BindPose")), one("Version", int(100)), one("NbPoseNodes", int(poses.len() as i64))];
        node.children.extend(poses);
        list.push(node);
    }
    let count = |kind: &str, n: usize| Node::new("ObjectType", vec![text(kind)]).with(vec![one("Count", int(n as i64))]);
    nodes.push(Node::new("Definitions", vec![]).with(vec![
        one("Version", int(100)),
        one("Count", int((objects.len() * 2 + surfaces.len() + bones.len() * 2 + deformers + usize::from(!bones.is_empty())) as i64)),
        count("Model", objects.len() + bones.len()),
        count("NodeAttribute", bones.len()),
        count("Deformer", deformers),
        count("Pose", usize::from(!bones.is_empty())),
        count("Geometry", objects.len()),
        count("Material", surfaces.len()),
    ]));
    nodes.push(Node::new("Objects", vec![]).with(list));
    nodes.push(Node::new("Connections", vec![]).with(links));
    write(&Node::default().with(nodes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle() -> Geometry {
        Geometry {
            name: "hood_a".into(),
            material: "paint".into(),
            positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y * 2.0],
            normals: vec![Vec3::Z; 3],
            uvs: vec![vec![Vec2::ZERO, Vec2::X, Vec2::Y], vec![Vec2::ONE; 3]],
            colors: Some(vec![Vec4::new(0.5, 0.0, 0.0, 1.0); 3]),
            indices: vec![0, 1, 2],
            ..Geometry::default()
        }
    }

    #[test]
    fn export_can_be_imported() {
        let surface = Surface { name: "paint".into(), color: Vec3::X, opacity: 1.0, texture: Some("a.png".into()) };
        // The bones do not change the shape, neither here nor in a GLB file.
        let bones = [
            Bone { name: "root".into(), parent: -1, world: Mat4::from_scale(Vec3::splat(2.0)) },
            Bone { name: "door".into(), parent: 0, world: Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0)) * Mat4::from_rotation_y(0.5) },
        ];
        let hung = Geometry { bone: Some(1), ..triangle() };
        let glb = crate::gltf::export(std::slice::from_ref(&hung), std::slice::from_ref(&surface), &bones, &|_| None).unwrap();
        let length = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let json: serde_json::Value = serde_json::from_slice(&glb[20..20 + length]).unwrap();
        assert_eq!((json["skins"][0]["joints"].to_string(), json["nodes"][1]["children"].to_string()), ("[1,2]".into(), "[2]".into()));
        assert_eq!((json["scenes"][0]["nodes"].to_string(), json["nodes"][0]["skin"].to_string()), ("[0,1]".into(), "0".into()));
        let with_bones = import(&export(&[hung], std::slice::from_ref(&surface), &bones).unwrap()).unwrap();
        assert_eq!((with_bones.len(), &with_bones[0].positions), (1, &triangle().positions));
        let file = export(&[triangle()], &[surface], &[]).unwrap();
        let back = import(&file).unwrap();
        let (a, b) = (&back[0], triangle());
        assert_eq!((&a.name, &a.material), (&b.name, &b.material));
        assert_eq!((&a.positions, &a.normals, &a.uvs, &a.colors), (&b.positions, &b.normals, &b.uvs, &b.colors));
    }

    #[test]
    fn text_files_with_z_up_and_transforms() {
        let source = r#"; FBX 7.4.0
FBXHeaderExtension:  { FBXVersion: 7400 }
GlobalSettings:  { Properties70:  {
    P: "UpAxis", "int", "Integer", "",2
    P: "FrontAxis", "int", "Integer", "",1
    P: "FrontAxisSign", "int", "Integer", "",-1
    P: "UnitScaleFactor", "double", "Number", "",100 } }
Objects:  {
    Geometry: 10, "Geometry::g", "Mesh" {
        Vertices: *12 { a: 0,0,0, 1,0,0, 1,0,1, 0,0,1 }
        PolygonVertexIndex: *4 { a: 0,1,2,-4 }
    }
    Model: 20, "Model::part", "Mesh" { Properties70:  { P: "Lcl Translation", "Lcl Translation", "", "A",0,0,5 } }
}
Connections:  { C: "OO",20,0
    C: "OO",10,20 }"#;
        let mut parts = import(source.as_bytes()).unwrap();
        parts[0].complete();
        assert_eq!(parts[0].name, "part");
        assert_eq!(parts[0].indices.len(), 6);
        let (min, max) = parts[0].bounds();
        assert!((min - Vec3::new(0.0, 5.0, 0.0)).length() < 1e-5 && (max - Vec3::new(1.0, 6.0, 0.0)).length() < 1e-5, "{min} {max}");
        assert!(import(b"nothing").is_err());
    }
}
