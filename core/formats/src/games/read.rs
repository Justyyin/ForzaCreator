//! Reads the models of the other games, to look at them: Collada (BeamNG.drive), PIM (SCS), P3D and PAA (Arma 3, DayZ),
//! SMD and VTF (Source), and entities of Minecraft Bedrock.

use super::{Read, check::loose};
use crate::{Error, Result, err, geometry::Geometry, texture::{Image, decode}};
use glam::{Mat4, Vec2, Vec3};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub color: Option<[f32; 4]>,
    /// Name or path of the picture, as the file writes it
    pub texture: Option<String>,
    /// The game puts the color of the car here
    pub paint: bool,
}

/// A model, with the front to +Z, the left to +X and Y up, in meters
#[derive(Default)]
pub struct Shown {
    /// Name, material and triangles
    pub parts: Vec<(String, String, Geometry)>,
    pub looks: BTreeMap<String, Look>,
    pub notes: Vec<String>,
}

fn bad(what: &str) -> Error {
    Error(format!("The model is damaged: {what}"))
}

fn fits(g: &Geometry) -> Result<()> {
    if g.indices.iter().any(|i| *i as usize >= g.positions.len()) { Err(bad("a triangle has no corner")) } else { Ok(()) }
}

// ---------------------------------------------------------------- Collada

#[derive(Default)]
struct Tag {
    name: String,
    keys: Vec<(String, String)>,
    text: String,
    inside: Vec<Tag>,
}

impl Tag {
    fn key(&self, k: &str) -> &str {
        self.keys.iter().find(|x| x.0 == k).map_or("", |x| &x.1)
    }
    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Tag> {
        self.inside.iter().filter(move |t| t.name == name)
    }
    fn one(&self, name: &str) -> Option<&Tag> {
        self.inside.iter().find(|t| t.name == name)
    }
    fn deep<'a>(&'a self, name: &str, out: &mut Vec<&'a Tag>) {
        for t in &self.inside {
            if t.name == name {
                out.push(t);
            }
            t.deep(name, out);
        }
    }
    fn numbers(&self) -> Vec<f32> {
        self.text.split_ascii_whitespace().map(|n| n.parse().unwrap_or(0.0)).collect()
    }
}

fn plain(text: &str) -> String {
    if text.contains('&') { text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&") } else { text.to_owned() }
}

fn xml(text: &str) -> Result<Tag> {
    let mut open = vec![Tag::default()];
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        let words = rest[..at].trim();
        if !words.is_empty() {
            open.last_mut().expect("has the root").text.push_str(&plain(words));
        }
        rest = &rest[at..];
        if rest.starts_with("<!--") {
            rest = rest.find("-->").map_or("", |i| &rest[i + 3..]);
            continue;
        }
        let end = rest.find('>').ok_or_else(|| bad("a tag does not end"))?;
        let body = &rest[1..end];
        rest = &rest[end + 1..];
        if body.starts_with(['?', '!']) {
            continue;
        }
        if let Some(name) = body.strip_prefix('/') {
            let last = open.pop().ok_or_else(|| bad("tags do not match"))?;
            if last.name != name.trim() || open.is_empty() {
                return Err(bad("tags do not match"));
            }
            open.last_mut().expect("checked").inside.push(last);
            continue;
        }
        let closed = body.ends_with('/');
        let body = body.trim_end_matches('/');
        let (name, mut more) = body.split_once(char::is_whitespace).unwrap_or((body, ""));
        let mut tag = Tag { name: name.to_owned(), ..Tag::default() };
        while let Some((key, value)) = more.split_once('=') {
            let value = value.trim_start();
            let Some(quote) = value.chars().next().filter(|c| matches!(c, '"' | '\'')) else { break };
            let Some(end) = value[1..].find(quote) else { break };
            tag.keys.push((key.trim().to_owned(), plain(&value[1..=end])));
            more = &value[end + 2..];
        }
        if closed {
            open.last_mut().expect("has the root").inside.push(tag);
        } else if open.len() > 200 {
            return Err(bad("tags are nested too deeply"));
        } else {
            open.push(tag);
        }
    }
    if open.len() != 1 {
        return Err(bad("tags do not match"));
    }
    open.pop().and_then(|mut t| t.inside.pop()).ok_or_else(|| bad("it is empty"))
}

pub fn dae(data: &[u8]) -> Result<Shown> {
    let root = xml(&String::from_utf8_lossy(data))?;
    if root.name != "COLLADA" {
        return err("This is not a Collada model");
    }
    let mut out = Shown::default();
    let asset = root.one("asset");
    let unit: f32 = asset.and_then(|a| a.one("unit")).and_then(|u| u.key("meter").parse().ok()).filter(|u| *u > 0.0).unwrap_or(1.0);
    let up = asset.and_then(|a| a.one("up_axis")).map_or("Y_UP", |u| u.text.as_str());
    // BeamNG looks to -Y, with +X to the left.
    let axes = if up == "Z_UP" { Mat4::from_cols_array(&[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]) } else { Mat4::IDENTITY } * Mat4::from_scale(Vec3::splat(unit));
    let mut effects = BTreeMap::new();
    let mut found = Vec::new();
    root.deep("effect", &mut found);
    for e in found.drain(..) {
        let mut diffuse = Vec::new();
        e.deep("diffuse", &mut diffuse);
        let mut look = Look::default();
        if let Some(d) = diffuse.first() {
            look.color = d.one("color").map(Tag::numbers).filter(|c| c.len() >= 3).map(|c| [c[0], c[1], c[2], c.get(3).copied().unwrap_or(1.0)]);
            if let Some(t) = d.one("texture") {
                // The sampler leads to a surface, and that to the picture.
                let mut params = Vec::new();
                e.deep("newparam", &mut params);
                let step = |id: &str, inner: &str| params.iter().find(|p| p.key("sid") == id).and_then(|p| { let mut l = Vec::new(); p.deep(inner, &mut l); l.first().map(|t| t.text.clone()) });
                let image = step(t.key("texture"), "source").and_then(|s| step(&s, "init_from")).unwrap_or_else(|| t.key("texture").to_owned());
                let mut images = Vec::new();
                root.deep("image", &mut images);
                look.texture = images.iter().find(|i| i.key("id") == image).and_then(|i| i.one("init_from")).map(|i| i.one("ref").map_or_else(|| i.text.clone(), |r| r.text.clone()));
            }
        }
        effects.insert(e.key("id").to_owned(), look);
    }
    let mut names = BTreeMap::new();
    root.deep("material", &mut found);
    for m in found.drain(..) {
        let name = if m.key("name").is_empty() { m.key("id") } else { m.key("name") };
        names.insert(m.key("id").to_owned(), name.to_owned());
        let look = m.one("instance_effect").and_then(|e| effects.get(e.key("url").trim_start_matches('#'))).cloned().unwrap_or_default();
        out.looks.insert(name.to_owned(), look);
    }
    let mut meshes: BTreeMap<String, Vec<(String, Geometry)>> = BTreeMap::new();
    root.deep("geometry", &mut found);
    for g in found.drain(..) {
        if let Some(mesh) = g.one("mesh") {
            meshes.insert(g.key("id").to_owned(), polygons(mesh)?);
        }
    }
    fn place(node: &Tag, above: Mat4, names: &BTreeMap<String, String>, meshes: &BTreeMap<String, Vec<(String, Geometry)>>, out: &mut Shown) {
        let mut at = above;
        for t in &node.inside {
            let n = t.numbers();
            match t.name.as_str() {
                "matrix" if n.len() == 16 => at *= Mat4::from_cols_slice(&n).transpose(),
                "translate" if n.len() == 3 => at *= Mat4::from_translation(Vec3::from_slice(&n)),
                "rotate" if n.len() == 4 => at *= Mat4::from_axis_angle(Vec3::from_slice(&n).normalize_or(Vec3::Z), n[3].to_radians()),
                "scale" if n.len() == 3 => at *= Mat4::from_scale(Vec3::from_slice(&n)),
                _ => {}
            }
        }
        for i in node.all("instance_geometry") {
            let mut binds = Vec::new();
            i.deep("instance_material", &mut binds);
            for (symbol, g) in meshes.get(i.key("url").trim_start_matches('#')).into_iter().flatten() {
                let id = binds.iter().find(|b| b.key("symbol") == symbol).map_or(symbol.as_str(), |b| b.key("target").trim_start_matches('#'));
                let mut g = g.clone();
                let turn = glam::Mat3::from_mat4(at).inverse().transpose();
                g.positions.iter_mut().for_each(|p| *p = at.transform_point3(*p));
                g.normals.iter_mut().for_each(|p| *p = (turn * *p).normalize_or_zero());
                if at.determinant() < 0.0 {
                    g.indices.as_chunks_mut::<3>().0.iter_mut().for_each(|t| t.swap(0, 1));
                }
                let name = if node.key("name").is_empty() { node.key("id") } else { node.key("name") };
                out.parts.push((name.to_owned(), names.get(id).cloned().unwrap_or_else(|| id.to_owned()), g));
            }
        }
        node.all("node").for_each(|n| place(n, at, names, meshes, out));
    }
    root.deep("visual_scene", &mut found);
    for scene in found {
        scene.all("node").for_each(|n| place(n, axes, &names, &meshes, &mut out));
    }
    Ok(out)
}

fn polygons(mesh: &Tag) -> Result<Vec<(String, Geometry)>> {
    let source = |id: &str| -> Option<(Vec<f32>, usize)> {
        let s = mesh.all("source").find(|s| s.key("id") == id.trim_start_matches('#'))?;
        let mut a = Vec::new();
        s.deep("accessor", &mut a);
        Some((s.one("float_array")?.numbers(), a.first().and_then(|a| a.key("stride").parse().ok()).unwrap_or(3).max(1)))
    };
    let corners = mesh.one("vertices").and_then(|v| v.all("input").find(|i| i.key("semantic") == "POSITION").map(|i| i.key("source").to_owned())).unwrap_or_default();
    let mut out = Vec::new();
    for t in mesh.inside.iter().filter(|t| matches!(t.name.as_str(), "triangles" | "polylist" | "polygons")) {
        let inputs: Vec<(&str, usize, Option<(Vec<f32>, usize)>)> = t.all("input").map(|i| { let kind = i.key("semantic"); (kind, i.key("offset").parse().unwrap_or(0), source(if kind == "VERTEX" { &corners } else { i.key("source") })) }).collect();
        let step = inputs.iter().map(|i| i.1 + 1).max().unwrap_or(1);
        let read = |t: &Tag| t.text.split_ascii_whitespace().map(|n| n.parse::<usize>().map_err(|_| bad("a corner is no number"))).collect::<Result<Vec<_>>>();
        let (p, counts) = if t.name == "polygons" {
            let lists = t.all("p").map(read).collect::<Result<Vec<_>>>()?;
            let counts = lists.iter().map(|l| l.len() / step).collect::<Vec<_>>();
            (lists.concat(), counts)
        } else {
            let p = t.one("p").map(read).transpose()?.unwrap_or_default();
            let counts = match t.one("vcount") { Some(v) => read(v)?, None => vec![3; p.len() / step / 3] };
            (p, counts)
        };
        let mut g = Geometry { uvs: vec![Vec::new()], ..Geometry::default() };
        for corner in p.chunks_exact(step) {
            let value = |kind: &str, k: usize| -> f32 { inputs.iter().find(|i| i.0 == kind).and_then(|i| { let (v, stride) = i.2.as_ref()?; v.get(corner[i.1].checked_mul(*stride)?.checked_add(k)?).copied() }).unwrap_or(0.0) };
            let v = |kind| Vec3::new(value(kind, 0), value(kind, 1), value(kind, 2));
            g.positions.push(v("VERTEX"));
            g.normals.push(v("NORMAL"));
            g.uvs[0].push(Vec2::new(value("TEXCOORD", 0), value("TEXCOORD", 1)));
        }
        let mut at = 0u32;
        for n in counts {
            let n = u32::try_from(n).unwrap_or(0);
            for k in 2..n {
                g.indices.extend([at, at + k - 1, at + k]);
            }
            at = at.saturating_add(n);
        }
        fits(&g)?;
        out.push((t.key("material").to_owned(), g));
    }
    Ok(out)
}

/// Colors and pictures from a `*.materials.json` of BeamNG
pub fn beam_materials(text: &str) -> BTreeMap<String, Look> {
    let mut out = BTreeMap::new();
    for (key, m) in loose(text).ok().as_ref().and_then(|v| v.as_object()).into_iter().flatten() {
        let stage = &m["Stages"][0];
        let color = stage["baseColorFactor"].as_array().or_else(|| stage["diffuseColor"].as_array()).map(|c| { let f = |i: usize| c.get(i).and_then(serde_json::Value::as_f64).unwrap_or(1.0) as f32; [f(0), f(1), f(2), stage["opacityFactor"].as_f64().map_or(f(3), |o| o as f32)] });
        let texture = ["baseColorMap", "colorMap", "diffuseMap"].iter().find_map(|k| stage[*k].as_str()).map(str::to_owned);
        out.insert(m["mapTo"].as_str().unwrap_or(key).to_owned(), Look { color, texture, paint: stage["instanceDiffuse"] == true });
    }
    out
}

// ---------------------------------------------------------------- SCS

/// Sections of the text form of SCS: name, lines, sections inside
struct Section<'a> {
    name: &'a str,
    lines: Vec<&'a str>,
    inside: Vec<Section<'a>>,
}

impl<'a> Section<'a> {
    fn read(text: &'a str) -> Result<Self> {
        let mut open = vec![Section { name: "", lines: Vec::new(), inside: Vec::new() }];
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            if let Some(name) = line.strip_suffix('{') {
                open.push(Section { name: name.trim(), lines: Vec::new(), inside: Vec::new() });
            } else if line == "}" {
                let last = open.pop().filter(|_| !open.is_empty()).ok_or_else(|| bad("braces do not match"))?;
                open.last_mut().expect("checked").inside.push(last);
            } else {
                open.last_mut().expect("has the root").lines.push(line);
            }
        }
        if open.len() == 1 { Ok(open.remove(0)) } else { Err(bad("braces do not match")) }
    }
    fn value(&self, key: &str) -> Option<&'a str> {
        self.lines.iter().find_map(|l| l.split_once(':').filter(|p| p.0 == key)).map(|p| p.1.trim().trim_matches('"'))
    }
    fn all(&'a self, name: &'a str) -> impl Iterator<Item = &'a Section<'a>> {
        self.inside.iter().filter(move |s| s.name == name)
    }
}

fn row(line: &str) -> Vec<f32> {
    let inner = line.split_once('(').map_or("", |p| p.1).split(')').next().unwrap_or("");
    inner.split_ascii_whitespace().map(|n| n.strip_prefix('&').and_then(|h| u32::from_str_radix(h, 16).ok()).map_or_else(|| n.parse().unwrap_or(0.0), f32::from_bits)).collect()
}

/// `pit` is the file with the materials, when it is there.
pub fn pim(text: &str, pit: Option<&str>) -> Result<Shown> {
    let root = Section::read(text)?;
    if !root.all("Header").any(|h| h.value("Type") == Some("Model")) {
        return err("This is not a model of SCS in the text form");
    }
    let mut out = Shown::default();
    let names: Vec<String> = root.all("Material").map(|m| m.value("Alias").unwrap_or("").to_owned()).collect();
    let mut parts: BTreeMap<usize, String> = BTreeMap::new();
    for p in root.all("Part") {
        for i in p.value("Pieces").unwrap_or("").split_ascii_whitespace().filter_map(|i| i.parse().ok()) {
            parts.insert(i, p.value("Name").unwrap_or("").to_owned());
        }
    }
    for (number, piece) in root.all("Piece").enumerate() {
        let mut g = Geometry { uvs: vec![Vec::new()], ..Geometry::default() };
        let turned = |v: Vec<f32>| if v.len() < 3 { Vec3::ZERO } else { Vec3::new(-v[0], v[1], -v[2]) };
        for s in piece.all("Stream") {
            match s.value("Tag") {
                Some("_POSITION") => g.positions = s.lines.iter().filter(|l| l.contains('(')).map(|l| turned(row(l))).collect(),
                Some("_NORMAL") => g.normals = s.lines.iter().filter(|l| l.contains('(')).map(|l| turned(row(l))).collect(),
                Some("_UV0") => g.uvs[0] = s.lines.iter().filter(|l| l.contains('(')).map(|l| { let v = row(l); Vec2::new(v.first().copied().unwrap_or(0.0), 1.0 - v.get(1).copied().unwrap_or(0.0)) }).collect(),
                _ => {}
            }
        }
        for t in piece.all("Triangles").flat_map(|t| &t.lines) {
            let v = row(t);
            if v.len() == 3 {
                g.indices.extend([v[2] as u32, v[1] as u32, v[0] as u32]);
            }
        }
        fits(&g)?;
        let material = piece.value("Material").and_then(|m| m.parse::<usize>().ok()).and_then(|m| names.get(m)).cloned().unwrap_or_default();
        out.parts.push((parts.get(&number).cloned().unwrap_or_default(), material, g));
    }
    if let Some(look) = pit.map(Section::read).transpose()?.as_ref().and_then(|p| p.inside.iter().find(|s| s.name == "Look")) {
        for m in look.all("Material") {
            let color = m.all("Attribute").find(|a| a.value("Tag") == Some("diffuse")).and_then(|a| a.lines.iter().find(|l| l.starts_with("Value"))).map(|l| row(l)).filter(|c| c.len() >= 3);
            let alpha = if m.value("Effect").is_some_and(|e| e.contains("glass")) { 0.4 } else { 1.0 };
            let texture = m.all("Texture").find(|t| t.value("Tag").is_some_and(|t| t.ends_with("texture_base"))).and_then(|t| t.value("Value")).map(str::to_owned);
            // The files hold linear light.
            let shown = |v: f32| v.max(0.0).powf(1.0 / 2.2);
            out.looks.insert(m.value("Alias").unwrap_or("").to_owned(), Look { color: color.map(|c| [shown(c[0]), shown(c[1]), shown(c[2]), alpha]), texture, paint: false });
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- Arma 3 and DayZ

pub fn p3d(data: &[u8]) -> Result<Shown> {
    if data.starts_with(b"ODOL") {
        return err("This model is binarized for the game and cannot be opened. Take the editable .p3d (MLOD) of its maker");
    }
    if !data.starts_with(b"MLOD") {
        return err("This is not a model of Arma or DayZ");
    }
    let mut r = Read::new(data);
    r.at = 12;
    // The first level is the one with the most details.
    if r.take(4)? != b"P3DM" {
        return err("This kind of model is not known");
    }
    r.take(8)?;
    let (points, normals, faces) = (r.u32()? as usize, r.u32()? as usize, r.u32()? as usize);
    r.u32()?;
    let turn = |r: &mut Read| -> Result<Vec3> { Ok(Vec3::new(-r.f32()?, r.f32()?, r.f32()?)) };
    let (mut p, mut n) = (Vec::new(), Vec::new());
    for _ in 0..points {
        p.push(turn(&mut r)?);
        r.u32()?;
    }
    for _ in 0..normals {
        n.push(-turn(&mut r)?);
    }
    let mut meshes: BTreeMap<String, Geometry> = BTreeMap::new();
    for _ in 0..faces {
        let sides = r.u32()?;
        let mut corners = Vec::new();
        for _ in 0..4 {
            let (a, b, u, v) = (r.u32()? as usize, r.u32()? as usize, r.f32()?, r.f32()?);
            corners.push((a, b, Vec2::new(u, 1.0 - v)));
        }
        r.u32()?;
        let (texture, _) = (r.line()?, r.line()?);
        let g = meshes.entry(texture).or_insert_with(|| Geometry { uvs: vec![Vec::new()], ..Geometry::default() });
        let first = g.positions.len() as u32;
        for c in &corners[..sides.clamp(3, 4) as usize] {
            g.positions.push(*p.get(c.0).ok_or_else(|| bad("a triangle has no corner"))?);
            g.normals.push(n.get(c.1).copied().unwrap_or(Vec3::Y));
            g.uvs[0].push(c.2);
        }
        g.indices.extend([first, first + 1, first + 2]);
        if sides == 4 {
            g.indices.extend([first, first + 2, first + 3]);
        }
    }
    let mut out = Shown::default();
    for (texture, g) in meshes {
        // Colors can be written in place of a file: #(argb,8,8,3)color(1,0,0,1,CO)
        let color = texture.split_once("color(").map(|c| c.1.split([',', ')']).take(4).map(|v| v.trim().parse().unwrap_or(1.0)).collect::<Vec<f32>>()).filter(|c| c.len() == 4).map(|c| [c[0], c[1], c[2], c[3]]);
        out.looks.insert(texture.clone(), Look { color, texture: Some(texture.clone()).filter(|t| !t.is_empty() && !t.starts_with('#')), paint: false });
        out.parts.push(("body".into(), texture, g));
    }
    Ok(out)
}

/// The largest size of a PAA
pub fn paa(data: &[u8]) -> Result<Image> {
    let mut r = Read::new(data);
    let kind = r.take(2)?;
    let (format, block) = match kind { [0x01, 0xFF] => (71, 8), [0x05, 0xFF] => (77, 16), _ => return err("This kind of PAA cannot be shown") };
    while data[r.at..].starts_with(b"GGAT") {
        r.take(8)?;
        let n = r.u32()? as usize;
        r.take(n)?;
    }
    let palette = r.take(2)?;
    let n = usize::from(u16::from_le_bytes([palette[0], palette[1]])) * 3;
    r.take(n)?;
    let head = r.take(7)?;
    let (w, h) = (u32::from(u16::from_le_bytes([head[0], head[1]])), u32::from(u16::from_le_bytes([head[2], head[3]])));
    if w & 0x8000 != 0 {
        return err("This PAA is packed a second time (LZO) and cannot be shown");
    }
    let size = (w.div_ceil(4) * h.div_ceil(4)) as usize * block;
    let rgba = decode(format, r.take(size)?, w as usize, h as usize)?;
    Ok(Image { width: w, height: h, rgba })
}

// ---------------------------------------------------------------- Source

pub fn smd(text: &str) -> Result<Shown> {
    let mut lines = text.lines().map(str::trim).skip_while(|l| *l != "triangles").skip(1);
    let mut meshes: BTreeMap<String, Geometry> = BTreeMap::new();
    while let Some(material) = lines.next().filter(|l| *l != "end" && !l.is_empty()) {
        let g = meshes.entry(material.to_owned()).or_insert_with(|| Geometry { uvs: vec![Vec::new()], ..Geometry::default() });
        for _ in 0..3 {
            let v: Vec<f32> = lines.next().unwrap_or("").split_ascii_whitespace().map(|n| n.parse().unwrap_or(0.0)).collect();
            if v.len() < 9 {
                return Err(bad("a corner is not complete"));
            }
            g.indices.push(g.positions.len() as u32);
            g.positions.push(Vec3::new(-v[1], v[3], v[2]) / 39.37);
            g.normals.push(Vec3::new(-v[4], v[6], v[5]));
            g.uvs[0].push(Vec2::new(v[7], v[8]));
        }
    }
    if meshes.is_empty() {
        return err("There are no triangles in this file. Animations have none");
    }
    let looks = meshes.keys().map(|m| (m.clone(), Look { color: m.contains("glass").then_some([0.12, 0.14, 0.16, 0.45]), texture: Some(m.clone()), paint: false })).collect();
    Ok(Shown { parts: meshes.into_iter().map(|(m, g)| ("body".into(), m, g)).collect(), looks, notes: Vec::new() })
}

/// The largest size of a VTF
pub fn vtf(data: &[u8]) -> Result<Image> {
    let mut r = Read::new(data);
    if r.take(4)? != b"VTF\0" {
        return err("This is not a texture of the Source engine");
    }
    r.take(8)?;
    let head = r.u32()?;
    let size = r.take(4)?;
    let (w, h) = (u32::from(u16::from_le_bytes([size[0], size[1]])), u32::from(u16::from_le_bytes([size[2], size[3]])));
    if data.len() < 57 || head as usize > data.len() || w == 0 || h == 0 || w > 8192 || h > 8192 {
        return Err(bad("its head"));
    }
    let format = u32::from_le_bytes(data[52..56].try_into().unwrap());
    let pixels = (w * h) as usize;
    // The largest size is the last one in the file.
    let tail = |n: usize| data.len().checked_sub(n).filter(|s| *s >= head as usize).map(|s| &data[s..]).ok_or_else(|| bad("the picture is too short"));
    let blocks = (w.div_ceil(4) * h.div_ceil(4)) as usize;
    let swap = |d: &[u8], n: usize, order: [usize; 3]| d.chunks_exact(n).flat_map(|p| [p[order[0]], p[order[1]], p[order[2]], if n == 4 { p[3] } else { 255 }]).collect();
    let rgba = match format {
        13 | 20 => decode(71, tail(blocks * 8)?, w as usize, h as usize)?,
        14 => decode(74, tail(blocks * 16)?, w as usize, h as usize)?,
        15 => decode(77, tail(blocks * 16)?, w as usize, h as usize)?,
        0 => tail(pixels * 4)?.to_vec(),
        12 | 16 => swap(tail(pixels * 4)?, 4, [2, 1, 0]),
        2 => swap(tail(pixels * 3)?, 3, [0, 1, 2]),
        3 => swap(tail(pixels * 3)?, 3, [2, 1, 0]),
        f => return err(format!("Textures of the kind {f} cannot be shown")),
    };
    Ok(Image { width: w, height: h, rgba })
}

// ---------------------------------------------------------------- Minecraft Bedrock

pub fn bedrock(text: &str) -> Result<Shown> {
    let v = loose(text).map_err(Error)?;
    let Some(model) = v["minecraft:geometry"].get(0) else { return err("There is no geometry of Bedrock in this file") };
    let about = &model["description"];
    let side = |k: &str| about[k].as_f64().unwrap_or(64.0).max(1.0) as f32;
    let (tw, th) = (side("texture_width"), side("texture_height"));
    let mut out = Shown::default();
    let three = |v: &serde_json::Value| Vec3::from_array([0, 1, 2].map(|i| v.get(i).and_then(serde_json::Value::as_f64).unwrap_or(0.0) as f32));
    for bone in model["bones"].as_array().into_iter().flatten() {
        let mut g = Geometry { uvs: vec![Vec::new()], ..Geometry::default() };
        for cube in bone["cubes"].as_array().into_iter().flatten() {
            let (o, s) = (three(&cube["origin"]), three(&cube["size"]));
            // Six sides: normal, two directions along it, name
            for (normal, a, b, name) in [(Vec3::Z, Vec3::X, Vec3::Y, "south"), (-Vec3::Z, -Vec3::X, Vec3::Y, "north"), (Vec3::X, -Vec3::Z, Vec3::Y, "east"), (-Vec3::X, Vec3::Z, Vec3::Y, "west"), (Vec3::Y, Vec3::X, -Vec3::Z, "up"), (-Vec3::Y, Vec3::X, Vec3::Z, "down")] {
                let two = |v: &serde_json::Value| Vec2::new(v.get(0).and_then(serde_json::Value::as_f64).unwrap_or(0.0) as f32, v.get(1).and_then(serde_json::Value::as_f64).unwrap_or(0.0) as f32);
                let (from, size) = if cube["uv"].is_object() {
                    let f = &cube["uv"][name];
                    if f.is_null() { continue; }
                    (two(&f["uv"]), two(&f["uv_size"]))
                } else {
                    // The old way: all sides unfolded around the depth
                    let c = two(&cube["uv"]);
                    let (x, y, z) = (s.x, s.y, s.z);
                    let (at, size) = match name { "north" => ((z, z), (x, y)), "south" => ((z * 2.0 + x, z), (x, y)), "east" => ((0.0, z), (z, y)), "west" => ((z + x, z), (z, y)), "up" => ((z, 0.0), (x, z)), _ => ((z + x, 0.0), (x, z)) };
                    (c + Vec2::from(at), Vec2::from(size))
                };
                let middle = o + s / 2.0 + normal * s / 2.0;
                let first = g.positions.len() as u32;
                for (x, y) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                    let p = middle + a * s * x + b * s * y;
                    g.positions.push(Vec3::new(-p.x, p.y, -p.z) / 16.0);
                    g.normals.push(Vec3::new(-normal.x, normal.y, -normal.z));
                    g.uvs[0].push(Vec2::new((from.x + size.x * (x + 0.5)) / tw, 1.0 - (from.y + size.y * (0.5 - y)) / th));
                }
                g.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
            }
        }
        if !g.indices.is_empty() {
            out.parts.push((bone["name"].as_str().unwrap_or("bone").to_owned(), "entity".into(), g));
        }
    }
    let id = about["identifier"].as_str().unwrap_or("").trim_start_matches("geometry.").to_owned();
    out.looks.insert("entity".into(), Look { color: None, texture: Some(id), paint: false });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{super::*, *};

    /// The model a converter writes looks like the car it came from.
    #[test]
    fn converted_cars_can_be_looked_at() {
        let car = crate::car::tests::sample();
        let info = Info { id: "box".into(), ..Info::default() };
        for (game, end) in [(Game::BeamNg, ".dae"), (Game::Truck, ".pim"), (Game::Arma, ".p3d"), (Game::GarrysMod, ".smd"), (Game::Minecraft, ".geo.json")] {
            let files = game.car(&car, &info).unwrap().files;
            let of = |e: &str| &files.iter().find(|f| f.0.ends_with(e)).unwrap().1;
            let data = of(end);
            let text = String::from_utf8_lossy(data);
            let read = |data: &[u8]| { let text = String::from_utf8_lossy(data).into_owned(); match end { ".dae" => dae(data), ".pim" => pim(&text, None), ".p3d" => p3d(data), ".smd" => smd(&text), _ => bedrock(&text) } };
            let shown = read(data).unwrap();
            let (low, high) = crate::car::bounds(shown.parts.iter().flat_map(|p| &p.2.positions));
            let near = if end == ".geo.json" { 0.25 } else { 0.02 };
            assert!(low.distance(Vec3::new(-0.9, 0.0, -2.2)) < near && high.distance(Vec3::new(0.95, 1.4, 2.2)) < near, "{game:?} {low} {high}");
            // Triangles face the way their normals do.
            let good = shown.parts.iter().flat_map(|p| p.2.indices.as_chunks::<3>().0.iter().map(move |t| (&p.2, t))).all(|(g, t)| { let [a, b, c] = t.map(|i| g.positions[i as usize]); (b - a).cross(c - a).dot(g.normals[t[0] as usize]) >= 0.0 });
            assert!(good, "{game:?}");
            for i in (0..data.len()).step_by(data.len() / 60 + 1) {
                let mut broken = data.clone();
                broken[i] ^= 0x15;
                let _ = read(&broken);
                let _ = read(&data[..i]);
            }
            if end == ".dae" {
                let looks = beam_materials(&String::from_utf8_lossy(of("materials.json")));
                assert!(shown.parts.iter().all(|p| looks.contains_key(&p.1)), "{:?}", looks.keys());
            }
            if end == ".pim" {
                let shown = pim(&text, Some(&String::from_utf8_lossy(of(".pit")))).unwrap();
                assert!(shown.parts.iter().all(|p| shown.looks.contains_key(&p.1)));
            }
        }
        for color in [[200, 0, 0, 255], [0, 200, 0, 128]] {
            let p = super::super::plain(color, 16);
            for got in [paa(&arma::paa(&p).unwrap()).unwrap(), vtf(&gmod::vtf(&p).unwrap()).unwrap()] {
                assert!(got.width == 16 && (0..4).all(|i| got.rgba[i].abs_diff(color[i]) < 9), "{:?}", &got.rgba[..4]);
            }
        }
    }
}
