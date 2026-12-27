//! Mods for Arma 3 and DayZ: models (MLOD), textures (PAA), archives (PBO) and the configs that go with them.

use super::{Files, Info, Made, Read, guess, has_alpha, levels};
use crate::{Result, car::{Atlas, Car, Kind, WHEELS, split}, err, geometry::Geometry, texture::Image};
use glam::{Vec2, Vec3};
use std::collections::BTreeMap;

/// A texture (PAA)
pub fn paa(image: &Image) -> Result<Vec<u8>> {
    if !image.width.is_power_of_two() || !image.height.is_power_of_two() || image.width.max(image.height) > 4096 {
        return err("The sides of a texture have to be 4, 8, 16 and so on, up to 4096");
    }
    let clear = has_alpha(image);
    let (_, data) = levels(image, if clear { 77 } else { 71 })?;
    let mut out = if clear { 0xFF05u16 } else { 0xFF01 }.to_le_bytes().to_vec();
    let count = (image.width * image.height).max(1) as u64;
    let mean = |i: usize| (image.rgba.iter().skip(i).step_by(4).map(|v| u64::from(*v)).sum::<u64>() / count) as u8;
    let mut tag = |name: &[u8; 4], data: &[u8]| {
        out.extend(b"GGAT");
        out.extend(name.iter().rev());
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
    };
    tag(b"AVGC", &[mean(2), mean(1), mean(0), mean(3)]);
    tag(b"MAXC", &[255; 4]);
    if clear {
        tag(b"FLAG", &1u32.to_le_bytes());
    }
    // The smallest sizes have less than one block and are left out.
    let sizes: Vec<(u32, u32, &Vec<u8>)> = data.iter().enumerate().map(|(m, d)| (image.width >> m, image.height >> m, d)).take_while(|s| s.0.min(s.1) >= 4).take(15).collect();
    let mut at = out.len() + 12 + 64 + 2;
    let mut places = [0u8; 64];
    for (i, s) in sizes.iter().enumerate() {
        places[i * 4..i * 4 + 4].copy_from_slice(&(at as u32).to_le_bytes());
        at += 7 + s.2.len();
    }
    out.extend(b"GGATSFFO");
    out.extend(64u32.to_le_bytes());
    out.extend(places);
    out.extend([0; 2]);
    for (w, h, d) in sizes {
        out.extend((w as u16).to_le_bytes());
        out.extend((h as u16).to_le_bytes());
        out.extend(&(d.len() as u32).to_le_bytes()[..3]);
        out.extend(d);
    }
    out.extend([0; 6]);
    Ok(out)
}

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h = [0x6745_2301u32, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
    let mut all = data.to_vec();
    all.push(0x80);
    all.resize((all.len() + 8).next_multiple_of(64) - 8, 0);
    all.extend((data.len() as u64 * 8).to_be_bytes());
    for block in all.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for i in 0..80 {
            w[i] = if i < 16 { u32::from_be_bytes(block[i * 4..i * 4 + 4].try_into().unwrap()) } else { (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1) };
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, w) in w.iter().enumerate() {
            let (f, k) = match i / 20 { 0 => (b & c | !b & d, 0x5A82_7999), 1 => (b ^ c ^ d, 0x6ED9_EBA1), 2 => (b & c | b & d | c & d, 0x8F1B_BCDC), _ => (b ^ c ^ d, 0xCA62_C1D6u32) };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*w);
            (e, d, c, b, a) = (d, c, b.rotate_left(30), a, t);
        }
        for (h, v) in h.iter_mut().zip([a, b, c, d, e]) {
            *h = h.wrapping_add(v);
        }
    }
    let mut out = [0; 20];
    h.iter().enumerate().for_each(|(i, v)| out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes()));
    out
}

/// An archive. `prefix` is the place its files have in the game.
pub fn pbo(files: &Files, prefix: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut entry = |name: &str, kind: u32, size: usize| {
        out.extend(name.replace('/', "\\").as_bytes());
        out.push(0);
        for v in [kind, size as u32, 0, 0, size as u32] {
            out.extend(v.to_le_bytes());
        }
    };
    entry("", 0x5665_7273, 0);
    out.extend(format!("prefix\0{prefix}\0\0").as_bytes());
    let mut entry = |name: &str, size: usize| {
        out.extend(name.replace('/', "\\").as_bytes());
        out.push(0);
        for v in [0, size as u32, 0, 0, size as u32] {
            out.extend(v.to_le_bytes());
        }
    };
    let mut sorted: Vec<&(String, Vec<u8>)> = files.iter().collect();
    sorted.sort_by_key(|f| f.0.to_lowercase());
    sorted.iter().for_each(|f| entry(&f.0, f.1.len()));
    entry("", 0);
    sorted.iter().for_each(|f| out.extend(&f.1));
    let sum = sha1(&out);
    out.push(0);
    out.extend(sum);
    out
}

/// Prefix and files of an archive
pub fn read_pbo(data: &[u8]) -> Result<(String, Files)> {
    let (mut r, mut prefix, mut list) = (Read::new(data), String::new(), Vec::new());
    loop {
        let name = r.line()?;
        let (kind, _, _, _, size) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?, r.u32()?);
        match (name.is_empty(), kind) {
            (true, 0x5665_7273) => loop {
                let key = r.line()?;
                if key.is_empty() {
                    break;
                }
                let value = r.line()?;
                if key.eq_ignore_ascii_case("prefix") {
                    prefix = value;
                }
            },
            (true, _) => break,
            (false, 0) => list.push((name, size as usize)),
            _ => return err(format!("{name} is packed or protected and cannot be read here")),
        }
    }
    let files = list.into_iter().map(|(name, size)| Ok((name.replace('\\', "/"), r.take(size)?.to_vec()))).collect::<Result<_>>()?;
    Ok((prefix, files))
}

/// One level of detail
struct Lod {
    resolution: f32,
    points: Vec<Vec3>,
    normals: Vec<Vec3>,
    /// Corners as point, normal and place on the texture, and the material: texture and rvmat
    faces: Vec<([(u32, u32, Vec2); 3], usize)>,
    /// Name, points, faces
    selections: Vec<(String, Vec<u32>, Vec<u32>)>,
    properties: Vec<(&'static str, String)>,
    mass: Option<f32>,
}

fn lod(resolution: f32) -> Lod {
    Lod { resolution, points: Vec::new(), normals: Vec::new(), faces: Vec::new(), selections: Vec::new(), properties: Vec::new(), mass: None }
}

fn mlod(lods: &[Lod], materials: &[(String, String)]) -> Vec<u8> {
    let mut out = b"MLOD".to_vec();
    let u = |out: &mut Vec<u8>, v: u32| out.extend(v.to_le_bytes());
    u(&mut out, 257);
    u(&mut out, lods.len() as u32);
    for l in lods {
        out.extend(b"P3DM");
        for v in [28, 256, l.points.len() as u32, l.normals.len() as u32, l.faces.len() as u32, 0] {
            u(&mut out, v);
        }
        for p in &l.points {
            p.to_array().iter().for_each(|v| out.extend(v.to_le_bytes()));
            u(&mut out, 0);
        }
        for n in &l.normals {
            (-*n).to_array().iter().for_each(|v| out.extend(v.to_le_bytes()));
        }
        for (corners, material) in &l.faces {
            u(&mut out, 3);
            for (p, n, uv) in corners {
                u(&mut out, *p);
                u(&mut out, *n);
                out.extend(uv.x.to_le_bytes());
                out.extend(uv.y.to_le_bytes());
            }
            out.extend([0; 16]);
            u(&mut out, 0);
            let (texture, rvmat) = materials.get(*material).map_or(("", ""), |m| (&m.0, &m.1));
            out.extend(format!("{texture}\0{rvmat}\0").as_bytes());
        }
        out.extend(b"TAGG");
        let mut tag = |name: &str, data: &[u8]| {
            out.push(1);
            out.extend(name.as_bytes());
            out.push(0);
            out.extend((data.len() as u32).to_le_bytes());
            out.extend(data);
        };
        for (name, points, faces) in &l.selections {
            let mut bytes = vec![0u8; l.points.len() + l.faces.len()];
            points.iter().for_each(|p| bytes[*p as usize] = 1);
            faces.iter().for_each(|f| bytes[l.points.len() + *f as usize] = 1);
            tag(name, &bytes);
        }
        if let Some(mass) = l.mass {
            let each = mass / l.points.len().max(1) as f32;
            tag("#Mass#", &(0..l.points.len()).flat_map(|_| each.to_le_bytes()).collect::<Vec<_>>());
        }
        for (key, value) in &l.properties {
            let mut bytes = [0; 128];
            bytes[..key.len()].copy_from_slice(key.as_bytes());
            let n = value.len().min(63);
            bytes[64..64 + n].copy_from_slice(&value.as_bytes()[..n]);
            tag("#Property#", &bytes);
        }
        if !l.faces.is_empty() {
            let mut bytes = 0u32.to_le_bytes().to_vec();
            l.faces.iter().flat_map(|f| f.0).for_each(|c| { bytes.extend(c.2.x.to_le_bytes()); bytes.extend(c.2.y.to_le_bytes()); });
            tag("#UVSet#", &bytes);
        }
        tag("#EndOfFile#", &[]);
        out.extend(l.resolution.to_le_bytes());
    }
    out
}

/// Right is +X in these games, so the sides change; what is seen stays the same.
fn turn(p: Vec3) -> Vec3 {
    Vec3::new(-p.x, p.y, p.z)
}

fn add(l: &mut Lod, g: &Geometry, material: usize) -> (Vec<u32>, Vec<u32>) {
    let (points, normals, faces) = (l.points.len() as u32, l.normals.len() as u32, l.faces.len() as u32);
    l.points.extend(g.positions.iter().map(|p| turn(*p)));
    l.normals.extend((0..g.positions.len()).map(|i| turn(g.normals.get(i).copied().unwrap_or(Vec3::Y))));
    let uv = |i: u32| g.uvs.first().and_then(|u| u.get(i as usize)).map_or(Vec2::ZERO, |u| Vec2::new(u.x, 1.0 - u.y));
    l.faces.extend(g.indices.as_chunks::<3>().0.iter().map(|t| (t.map(|i| (points + i, normals + i, uv(i))), material)));
    ((points..l.points.len() as u32).collect(), (faces..l.faces.len() as u32).collect())
}

fn cube(low: Vec3, high: Vec3) -> Geometry {
    let mut g = Geometry { uvs: vec![vec![Vec2::ZERO; 8]], ..Geometry::default() };
    for i in 0..8 {
        let p = Vec3::new(if i & 1 > 0 { high.x } else { low.x }, if i & 2 > 0 { high.y } else { low.y }, if i & 4 > 0 { high.z } else { low.z });
        g.normals.push((p - (low + high) / 2.0).normalize_or(Vec3::Y));
        g.positions.push(p);
    }
    g.indices = vec![0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4, 6, 1, 3, 5, 3, 7, 5];
    g
}

pub fn mod_cpp(info: &Info) -> String {
    format!("name = \"{0}\";\nauthor = \"{1}\";\nversion = \"{2}\";\noverview = \"{0}\";\n", info.title, info.author(), info.version)
}

pub fn patches(info: &Info, needs: &[&str], units: &[String]) -> String {
    let list = |all: &[String]| all.iter().map(|u| format!("\"{u}\"")).collect::<Vec<_>>().join(", ");
    format!("class CfgPatches\n{{\n\tclass {}\n\t{{\n\t\tname = \"{}\";\n\t\tauthor = \"{}\";\n\t\trequiredVersion = 0.1;\n\t\trequiredAddons[] = {{{}}};\n\t\tunits[] = {{{}}};\n\t\tweapons[] = {{}};\n\t}};\n}};\n", info.class(), info.title, info.author(), list(&needs.iter().map(ToString::to_string).collect::<Vec<_>>()), list(units))
}

pub fn car(car: &Car, info: &Info, dayz: bool) -> Result<Made> {
    let mut made = Made::default();
    let id = &info.id;
    let addon = format!("@{id}/addons/{id}");
    let every: Vec<usize> = (0..car.paints.len()).filter(|i| car.paints[*i].kind != Kind::Paint).collect();
    let atlas = Atlas::new(car, &every, 2048);
    if atlas.flattened > 0 {
        made.note(format!("{} textures that repeat became plain colors, because the details share one texture", atlas.flattened));
    }
    let body = car.paints.iter().find(|p| p.kind == Kind::Paint).map_or([180, 20, 20], |p| p.color);
    made.add(format!("{addon}/data/body_co.paa"), paa(&super::plain([body[0], body[1], body[2], 255], 16))?);
    made.add(format!("{addon}/data/detail_ca.paa"), paa(&atlas.image)?);
    let shine = |specular: f32, power: f32| format!("ambient[] = {{1,1,1,1}};\ndiffuse[] = {{1,1,1,1}};\nforcedDiffuse[] = {{0,0,0,0}};\nemmisive[] = {{0,0,0,0}};\nspecular[] = {{{specular},{specular},{specular},1}};\nspecularPower = {power};\nPixelShaderID = \"Normal\";\nVertexShaderID = \"Basic\";\n");
    made.text(format!("{addon}/data/body.rvmat"), shine(0.6, 120.0));
    made.text(format!("{addon}/data/detail.rvmat"), shine(0.15, 40.0));
    let materials = [("body_co.paa", "body.rvmat"), ("detail_ca.paa", "detail.rvmat")].map(|(t, m)| (format!("{id}\\data\\{t}"), format!("{id}\\data\\{m}")));

    // What is seen, in three steps; the names are the ones configs and animations use.
    let wheel = |w: usize| ["wheel_2_1_steering", "wheel_1_1_steering", "wheel_2_2_steering", "wheel_1_2_steering"][w];
    let mut lods = Vec::new();
    for (resolution, most) in [(1.0, 60_000usize), (4.0, 15_000), (10.0, 3_000)] {
        let mut l = lod(resolution);
        let mut names: BTreeMap<String, (Vec<u32>, Vec<u32>)> = BTreeMap::new();
        let all = car.meshes();
        let total: usize = all.values().map(|g| g.indices.len() / 3).sum();
        for ((part, number), g) in all {
            let paint = car.paints[number].kind == Kind::Paint;
            let mut g = if paint { g } else { atlas.place(number, &g) };
            if total > most {
                g = crate::simplify::simplify(&g, most as f32 / total as f32);
            }
            for g in split(&g, 32_000) {
                let new = add(&mut l, &g, usize::from(!paint));
                let part = WHEELS.iter().position(|w| *w == part).map_or_else(|| part.to_owned(), |w| wheel(w).to_owned());
                for name in [part].into_iter().chain(paint.then(|| "camo".to_owned())) {
                    let list = names.entry(name).or_default();
                    list.0.extend(&new.0);
                    list.1.extend(&new.1);
                }
            }
        }
        l.selections = names.into_iter().map(|(n, (p, f))| (n, p, f)).collect();
        lods.push(l);
    }
    if lods[0].points.len() > 32_767 {
        made.note("The nearest view has more than 32767 points. If the tools of the game refuse it, convert with fewer triangles");
    }
    let g = guess(car);
    let (low, high) = (Vec3::new(car.low.x * 0.95, car.radius * 0.7, car.low.z * 0.97), Vec3::new(car.high.x * 0.95, car.high.y * 0.6, car.high.z * 0.97));
    let shapes = [cube(low, high), cube(Vec3::new(low.x * 0.75, high.y, low.z * 0.45), Vec3::new(high.x * 0.75, car.high.y * 0.97, high.z * 0.35))];
    for (resolution, heavy) in [(1e13, true), (7e15, false), (6e15, false)] {
        let mut l = lod(resolution);
        for (i, shape) in shapes.iter().enumerate() {
            let new = add(&mut l, shape, usize::MAX);
            l.selections.push((format!("Component{:02}", i + 1), new.0, new.1));
        }
        if heavy {
            l.mass = Some(g.mass);
            l.properties = vec![("autocenter", "0".into()), ("canocclude", "0".into()), ("map", "hide".into()), ("class", if dayz { "land_decal" } else { "car" }.into()), ("damage", "no".into()), ("sbsource", "shadowvolume".into()), ("prefershadowvolume", "0".into())];
        }
        lods.push(l);
    }
    let mut memory = lod(1e15);
    let mut point = |name: &str, all: &[Vec3]| {
        let first = memory.points.len() as u32;
        memory.points.extend(all.iter().map(|p| turn(*p)));
        memory.selections.push((name.into(), (first..memory.points.len() as u32).collect(), Vec::new()));
    };
    for (w, p) in car.places.iter().enumerate() {
        let out = Vec3::X * if w % 2 == 1 { 0.15 } else { -0.15 };
        let name = wheel(w).trim_end_matches("_steering");
        point(&format!("{name}_axis"), &[*p, *p + out]);
        point(&format!("{name}_bound"), &[*p - Vec3::Y * car.radius]);
        point(&format!("{name}_center"), &[*p]);
    }
    let (x, z) = (car.high.x * 0.65, car.high.z * 0.93);
    let lamp = car.high.y * 0.5;
    point("light_l", &[Vec3::new(x, lamp, z)]);
    point("light_l_end", &[Vec3::new(x, lamp, z + 1.0)]);
    point("light_r", &[Vec3::new(-x, lamp, z)]);
    point("light_r_end", &[Vec3::new(-x, lamp, z + 1.0)]);
    point("pos driver", &[Vec3::new(car.high.x + 0.7, 0.0, 0.0)]);
    point("pos driver dir", &[Vec3::new(car.high.x, 0.0, 0.0)]);
    point("pos cargo", &[Vec3::new(car.low.x - 0.7, 0.0, 0.0)]);
    point("pos cargo dir", &[Vec3::new(car.low.x, 0.0, 0.0)]);
    point("exhaust_start", &[Vec3::new(0.4, 0.3, car.low.z + 0.1)]);
    point("exhaust_end", &[Vec3::new(0.4, 0.3, car.low.z)]);
    point("drivewheel_axis", &[Vec3::new(0.36, car.high.y * 0.6, 0.35), Vec3::new(0.36, car.high.y * 0.66, 0.18)]);
    lods.push(memory);
    let mut land = lod(2e15);
    land.points = car.places.iter().map(|p| turn(*p - Vec3::Y * car.radius)).collect();
    lods.push(land);
    made.add(format!("{addon}/{id}.p3d"), mlod(&lods, &materials));

    let class = info.class();
    if dayz {
        made.text(format!("{addon}/config.cpp"), format!("{}\nclass CfgVehicles\n{{\n\tclass HouseNoDestruct;\n\tclass Land_{class}: HouseNoDestruct\n\t{{\n\t\tscope = 2;\n\t\tdisplayName = \"{}\";\n\t\tmodel = \"\\{id}\\{id}.p3d\";\n\t\thiddenSelections[] = {{\"camo\"}};\n\t\thiddenSelectionsTextures[] = {{\"{id}\\data\\body_co.paa\"}};\n\t}};\n}};\n", patches(info, &["DZ_Data"], &[format!("Land_{class}")]), info.title));
        made.text(format!("@{id}/mod.cpp"), mod_cpp(info));
        made.note(format!("In the game the object is called Land_{class}. Place it with the editor DayZ Editor or a server script"));
        return Ok(made);
    }
    let bones: String = (0..4).map(|w| { let n = wheel(w); let s = n.trim_end_matches("_steering"); format!("\t\t\t\"{s}\",\"\",\n\t\t\t\"{n}\",\"{s}\",\n") }).collect();
    let sections = "\"camo\"";
    let turns: String = (0..4).map(|w| { let n = wheel(w); let s = n.trim_end_matches("_steering"); let source = ["wheel_2_1", "wheel_1_1", "wheel_2_2", "wheel_1_2"][w]; let mut t = format!("\t\t\tclass {s}_turn\n\t\t\t{{\n\t\t\t\ttype = \"rotationX\";\n\t\t\t\tsource = \"{source}_source\";\n\t\t\t\tselection = \"{n}\";\n\t\t\t\taxis = \"{s}_axis\";\n\t\t\t\tsourceAddress = \"loop\";\n\t\t\t\tminValue = 0;\n\t\t\t\tmaxValue = 1;\n\t\t\t\tangle0 = 0;\n\t\t\t\tangle1 = \"rad -360\";\n\t\t\t}};\n"); if w < 2 { t += &format!("\t\t\tclass {s}_steer\n\t\t\t{{\n\t\t\t\ttype = \"rotationY\";\n\t\t\t\tsource = \"drivingWheel\";\n\t\t\t\tselection = \"{s}\";\n\t\t\t\taxis = \"{s}_center\";\n\t\t\t\tminValue = -1;\n\t\t\t\tmaxValue = 1;\n\t\t\t\tangle0 = \"rad 35\";\n\t\t\t\tangle1 = \"rad -35\";\n\t\t\t}};\n"); } t }).collect();
    made.text(format!("{addon}/model.cfg"), format!("class CfgSkeletons\n{{\n\tclass {id}_skeleton\n\t{{\n\t\tisDiscrete = 1;\n\t\tskeletonInherit = \"\";\n\t\tskeletonBones[] =\n\t\t{{\n{}\n\t\t}};\n\t}};\n}};\nclass CfgModels\n{{\n\tclass {id}\n\t{{\n\t\tskeletonName = \"{id}_skeleton\";\n\t\tsectionsInherit = \"\";\n\t\tsections[] = {{{sections}}};\n\t\tclass Animations\n\t\t{{\n{turns}\t\t}};\n\t}};\n}};\n", bones.trim_end().trim_end_matches(',')));
    let wheels: String = (0..4).map(|w| { let s = wheel(w).trim_end_matches("_steering"); let name = ["RF", "LF", "RR", "LR"][w]; format!("\t\t\tclass {name}\n\t\t\t{{\n\t\t\t\tboneName = \"{s}\";\n\t\t\t\tsteering = {};\n\t\t\t\tside = \"{}\";\n\t\t\t\tcenter = \"{s}_axis\";\n\t\t\t\tboundary = \"{s}_bound\";\n\t\t\t\twidth = \"{:.2}\";\n\t\t\t\tmass = 20;\n\t\t\t\tMOI = {:.2};\n\t\t\t\tdampingRate = 0.5;\n\t\t\t\tmaxBrakeTorque = {:.0};\n\t\t\t\tmaxHandBrakeTorque = {};\n\t\t\t\tsuspTravelDirection[] = {{0,-1,0}};\n\t\t\t\tsuspForceAppPointOffset = \"{s}_axis\";\n\t\t\t\ttireForceAppPointOffset = \"{s}_axis\";\n\t\t\t\tmaxCompression = 0.10;\n\t\t\t\tmaxDroop = 0.12;\n\t\t\t\tsprungMass = {:.0};\n\t\t\t\tspringStrength = {:.0};\n\t\t\t\tspringDamperRate = {:.0};\n\t\t\t\tlongitudinalStiffnessPerUnitGravity = 10000;\n\t\t\t\tlatStiffX = 25;\n\t\t\t\tlatStiffY = 180;\n\t\t\t\tfrictionVsSlipGraph[] = {{{{0,1}},{{0.5,1}},{{1,1}}}};\n\t\t\t}};\n", u8::from(w < 2), if w % 2 == 1 { "left" } else { "right" }, g.tire_width, 0.5 * 20.0 * g.radius * g.radius, g.mass * 1.6, if w < 2 { 0 } else { 3000 }, g.mass / 4.0, g.mass / 4.0 * 120.0, g.mass / 4.0 * 13.0) }).collect();
    made.text(format!("{addon}/config.cpp"), format!("{}\nclass CfgVehicles\n{{\n\tclass Car;\n\tclass Car_F: Car {{}};\n\tclass {class}: Car_F\n\t{{\n\t\tauthor = \"{}\";\n\t\tscope = 2;\n\t\tscopeCurator = 2;\n\t\tside = 3;\n\t\tfaction = \"CIV_F\";\n\t\tcrew = \"C_man_1\";\n\t\tdisplayName = \"{}\";\n\t\tmodel = \"\\{id}\\{id}.p3d\";\n\t\teditorSubcategory = \"EdSubcat_Cars\";\n\t\thiddenSelections[] = {{\"camo\"}};\n\t\thiddenSelectionsTextures[] = {{\"{id}\\data\\body_co.paa\"}};\n\t\tdriverAction = \"driver_offroad01\";\n\t\tgetInAction = \"GetInLow\";\n\t\tgetOutAction = \"GetOutLow\";\n\t\ttransportSoldier = 0;\n\t\tsimulation = \"carx\";\n\t\tdampersBumpCoef = 0.3;\n\t\tdifferentialType = \"rear_limited\";\n\t\tfrontRearSplit = 0.5;\n\t\trearBias = 1.3;\n\t\tmaxSpeed = 260;\n\t\tenginePower = {:.0};\n\t\tpeakTorque = {:.0};\n\t\tmaxOmega = 754;\n\t\tminOmega = 90;\n\t\tidleRpm = 860;\n\t\tredRpm = 7200;\n\t\tthrustDelay = 0.1;\n\t\tbrakeIdleSpeed = 1.8;\n\t\tfuelCapacity = 65;\n\t\tclutchStrength = 55;\n\t\ttorqueCurve[] = {{{{0.12,0.5}},{{0.3,0.8}},{{0.45,0.95}},{{0.6,1}},{{0.8,0.94}},{{1,0.75}}}};\n\t\tclass complexGearbox\n\t\t{{\n\t\t\tGearboxRatios[] = {{\"R1\",-3.4,\"N\",0,\"D1\",3.6,\"D2\",2.2,\"D3\",1.55,\"D4\",1.2,\"D5\",0.97,\"D6\",0.8}};\n\t\t\tTransmissionRatios[] = {{\"High\",3.6}};\n\t\t\tgearBoxMode = \"auto\";\n\t\t\tmoveOffGear = 1;\n\t\t\tdriveString = \"D\";\n\t\t\tneutralString = \"N\";\n\t\t\treverseString = \"R\";\n\t\t}};\n\t\tclass Wheels\n\t\t{{\n{wheels}\t\t}};\n\t}};\n}};\n", patches(info, &["A3_Soft_F"], std::slice::from_ref(&class)), info.author(), info.title, f64::from(g.torque) * 4000.0 * 6.28318 / 60.0 / 1000.0 * 1.6, g.torque));
    made.text(format!("@{id}/mod.cpp"), mod_cpp(info));
    made.note("Wheels turn and steer only after Addon Builder of the Arma 3 Tools has built the addon, because the skeleton in model.cfg is read there");
    Ok(made)
}

/// The files with every folder under `addons` packed as an archive
pub fn packed(files: &Files, info: &Info) -> Result<Files> {
    let (mut out, mut addons): (Files, BTreeMap<String, Files>) = (Vec::new(), BTreeMap::new());
    for (name, data) in files {
        let lower = name.to_lowercase();
        let place = lower.find("addons/").map(|i| i + 7);
        match place.and_then(|i| name[i..].split_once('/').map(|(a, rest)| (format!("{}{a}", &name[..i]), rest))) {
            Some((addon, rest)) => addons.entry(addon).or_default().push((rest.to_owned(), data.clone())),
            None => out.push((name.clone(), data.clone())),
        }
    }
    if addons.is_empty() {
        return err(format!("Put the files of the addon into @{0}/addons/{0}", info.id));
    }
    for (addon, files) in addons {
        let own = files.iter().find(|f| f.0.eq_ignore_ascii_case("$PBOPREFIX$")).map(|f| String::from_utf8_lossy(&f.1).trim().to_owned());
        let prefix = own.unwrap_or_else(|| addon.rsplit('/').next().unwrap_or(&addon).to_owned());
        let files = files.into_iter().filter(|f| !f.0.starts_with('$')).collect();
        out.push((format!("{addon}.pbo"), pbo(&files, &prefix)));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archives_and_textures_come_back() {
        assert_eq!(sha1(b"abc")[..4], [0xA9, 0x99, 0x3E, 0x36]);
        let files = vec![("config.cpp".into(), b"class A {};".to_vec()), ("data/a.paa".into(), vec![1, 2, 3])];
        let data = pbo(&files, "my\\mod");
        assert_eq!(read_pbo(&data).unwrap(), ("my\\mod".into(), files));
        for i in 0..data.len() {
            let _ = read_pbo(&data[..i]);
        }
        let t = paa(&crate::games::plain([1, 2, 3, 255], 16)).unwrap();
        // The place of the first size stands in the list of places.
        let list = t.windows(8).position(|w| w == b"GGATSFFO").unwrap() + 12;
        let first = u32::from_le_bytes(t[list..list + 4].try_into().unwrap()) as usize;
        assert_eq!((u16::from_le_bytes([t[first], t[first + 1]]), t[first + 4]), (16, 128));
    }

    #[test]
    fn sides_and_faces_fit() {
        let car = crate::car::tests::sample();
        let door = car.pieces.iter().find(|p| p.part == "door_lf").unwrap();
        let mut l = lod(1.0);
        add(&mut l, &door.geometry, 0);
        assert!(l.points.iter().all(|p| p.x < -0.85), "left is -X");
        let shape = cube(Vec3::splat(-1.0), Vec3::splat(1.0));
        for t in shape.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| shape.positions[i as usize]);
            assert!((b - a).cross(c - a).dot(a + b + c) > 0.0, "{t:?}");
        }
    }
}
