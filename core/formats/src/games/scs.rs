//! Mods for Euro Truck Simulator 2 and American Truck Simulator: definitions, paint jobs, and models in the open text
//! form that the conversion tools of SCS read.

use super::{Info, Made, dds, has_alpha, plain};
use crate::{Result, car::{Car, Kind, split}, texture::Image};
use glam::Vec3;
use std::{collections::BTreeMap, fmt::Write};

/// Names inside definitions have 12 letters at most.
pub fn token(id: &str) -> &str {
    &id[..id.len().min(12)]
}

pub fn manifest(made: &mut Made, info: &Info, category: &str) -> Result<()> {
    made.text("manifest.sii", format!("SiiNunit\n{{\nmod_package : .package_name\n{{\n\tpackage_version: \"{}\"\n\tdisplay_name: \"{}\"\n\tauthor: \"{}\"\n\tcategory[]: \"{category}\"\n\ticon: \"mod_icon.jpg\"\n\tdescription_file: \"mod_description.txt\"\n}}\n}}\n", info.version, info.title, info.author()));
    made.text("mod_description.txt", format!("{}\n\n{}\n", info.title, info.about));
    made.note("Add a picture of 276 x 162 pixels named mod_icon.jpg, or the mod manager shows an empty one");
    Ok(())
}

/// The small file that says how a texture is used
pub fn tobj(path: &str, clamp: bool) -> Vec<u8> {
    let mut out = 1_890_650_625u32.to_le_bytes().to_vec();
    out.resize(40, 0);
    out[24] = 2;
    (out[26], out[27], out[28]) = (3, 3, 3);
    if clamp {
        (out[30], out[31], out[32]) = (2, 2, 2);
    }
    out.extend((path.len() as u32).to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(path.as_bytes());
    out
}

/// A texture with the file that belongs to it. `path` has no ending.
pub fn texture(made: &mut Made, path: &str, image: &Image, clamp: bool) -> Result<()> {
    made.add(format!("{path}.dds"), dds(image, if has_alpha(image) { 77 } else { 71 })?);
    made.add(format!("{path}.tobj"), tobj(&format!("/{path}.dds"), clamp));
    Ok(())
}

pub struct PaintJob<'a> {
    /// Such as `scania.s_2016`
    pub truck: &'a str,
    pub color: [f32; 3],
    pub price: u32,
    /// Finished picture, laid out like the template of the truck
    pub picture: Option<&'a Image>,
}

pub fn paint_job(info: &Info, job: &PaintJob) -> Result<Made> {
    info.check()?;
    let mut made = Made::default();
    let (id, t) = (token(&info.id), job.truck);
    manifest(&mut made, info, "paint_job")?;
    let short = t.rsplit('.').next().unwrap_or(t);
    let base = format!("vehicle/truck/upgrade/paintjob/{id}");
    let blank = plain([255; 4], 16);
    texture(&mut made, &format!("{base}/{id}"), job.picture.unwrap_or(&blank), false)?;
    let color = |c: [f32; 3]| format!("({}, {}, {})", c[0], c[1], c[2]);
    // With `airbrush` the picture is the paint itself; without, its channels say where the three colors go.
    made.text(format!("def/vehicle/truck/{t}/paint_job/{id}.sii"), format!("SiiNunit\n{{\naccessory_paint_job_data : {id}.{short}.paint_job\n{{\n\tname: \"{}\"\n\tprice: {}\n\tunlock: 0\n\ticon: \"{id}\"\n\tpaint_job_mask: \"/{base}/{id}.tobj\"\n\tairbrush: true\n\tbase_color: {}\n\tbase_color_locked: {}\n\tflipflake: false\n\tstock: false\n}}\n}}\n", info.title, job.price, color(job.color), job.picture.is_some()));
    let [r, g, b] = job.color.map(|c| (c * 255.0) as u8);
    let icon = job.picture.map_or_else(|| plain([r, g, b, 255], 64), |p| crate::gtav::textures::scaled(p, 64, 64));
    texture(&mut made, &format!("material/ui/accessory/{id}"), &icon, true)?;
    made.text(format!("material/ui/accessory/{id}.mat"), format!("effect : \"ui.rfx\" {{\n\ttexture : \"texture\" {{\n\t\tsource : \"{id}.tobj\"\n\t\tu_address : clamp_to_edge\n\t\tv_address : clamp_to_edge\n\t}}\n}}\n"));
    Ok(made)
}

fn hex(v: f32) -> String {
    format!("&{:08x}", v.to_bits())
}

/// A model and its materials as text, for the conversion tools
fn model(car: &Car, info: &Info, folder: &str) -> (String, String) {
    let clean = |t: &str| t.replace(|c: char| !c.is_ascii_alphanumeric(), "_").to_lowercase();
    let mut pieces: Vec<(usize, &'static str, crate::geometry::Geometry)> = Vec::new();
    for ((part, paint), g) in car.meshes() {
        pieces.extend(split(&g, 65_000).into_iter().map(|g| (paint, part, g)));
    }
    let mut parts: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    pieces.iter().enumerate().for_each(|(i, p)| parts.entry(p.1).or_default().push(i));
    let (corners, triangles) = (pieces.iter().map(|p| p.2.positions.len()).sum::<usize>(), pieces.iter().map(|p| p.2.indices.len() / 3).sum::<usize>());
    let head = |version: u32, kind: &str| format!("Header {{\n    FormatVersion: {version}\n    Source: \"Torqsmith\"\n    Type: \"{kind}\"\n    Name: \"{}\"\n}}\n", info.id);
    let mut out = head(5, "Model");
    let _ = write!(out, "Global {{\n    VertexCount: {corners}\n    TriangleCount: {triangles}\n    MaterialCount: {}\n    PieceCount: {}\n    PartCount: {}\n    BoneCount: 0\n    LocatorCount: 0\n    Skeleton: \"{}.pis\"\n}}\n", car.paints.len(), pieces.len(), parts.len(), info.id);
    let effect = |k: Kind| match k { Kind::Glass => "eut2.glass", Kind::Paint | Kind::Chrome | Kind::Metal | Kind::Lamp => "eut2.dif.spec.add.env", _ => "eut2.dif.spec" };
    let alias = |i: usize| format!("{}_{i}", clean(&car.paints[i].name));
    for (i, p) in car.paints.iter().enumerate() {
        let _ = write!(out, "Material {{\n    Alias: \"{}\"\n    Effect: \"{}\"\n}}\n", alias(i), effect(p.kind));
    }
    // The game looks to -Z.
    let turned = |p: Vec3| Vec3::new(-p.x, p.y, -p.z);
    for (i, (paint, _, g)) in pieces.iter().enumerate() {
        let n = g.positions.len();
        let _ = write!(out, "Piece {{\n    Index: {i}\n    Material: {paint}\n    VertexCount: {n}\n    TriangleCount: {}\n    StreamCount: 4\n", g.indices.len() / 3);
        for (tag, normals) in [("_POSITION", false), ("_NORMAL", true)] {
            let _ = write!(out, "    Stream {{\n        Format: FLOAT3\n        Tag: \"{tag}\"\n");
            for k in 0..n {
                let v = turned(if normals { g.normals.get(k).copied().unwrap_or(Vec3::Y) } else { g.positions[k] });
                let _ = writeln!(out, "        {k:<5}( {}  {}  {} )", hex(v.x), hex(v.y), hex(v.z));
            }
            out += "    }\n";
        }
        out += "    Stream {\n        Format: FLOAT2\n        Tag: \"_UV0\"\n        AliasCount: 1\n        Aliases: \"_TEXCOORD0\"\n";
        for k in 0..n {
            let uv = g.uvs.first().and_then(|u| u.get(k)).copied().unwrap_or_default();
            let _ = writeln!(out, "        {k:<5}( {}  {} )", hex(uv.x), hex(1.0 - uv.y));
        }
        out += "    }\n    Stream {\n        Format: FLOAT4\n        Tag: \"_RGBA\"\n";
        for k in 0..n {
            let _ = writeln!(out, "        {k:<5}( &3f800000  &3f800000  &3f800000  &3f800000 )");
        }
        out += "    }\n    Triangles {\n";
        for (k, t) in g.indices.as_chunks::<3>().0.iter().enumerate() {
            let _ = writeln!(out, "        {k:<5}( {:<5} {:<5} {:<5} )", t[2], t[1], t[0]);
        }
        out += "    }\n}\n";
    }
    for (name, list) in &parts {
        let _ = write!(out, "Part {{\n    Name: \"{name}\"\n    PieceCount: {}\n    LocatorCount: 0\n    Pieces: {}\n    Locators: \n}}\n", list.len(), list.iter().map(usize::to_string).collect::<Vec<_>>().join(" "));
    }
    let mut trait_ = head(1, "Trait");
    let _ = write!(trait_, "Global {{\n    LookCount: 1\n    VariantCount: 1\n    PartCount: {}\n    MaterialCount: {}\n}}\nLook {{\n    Name: \"default\"\n", parts.len(), car.paints.len());
    for (i, p) in car.paints.iter().enumerate() {
        let c = if p.picture.is_some() { [1.0; 3] } else { p.color.map(|c| (f32::from(c) / 255.0).powf(2.2)) };
        let (specular, shine, mirror) = match p.kind { Kind::Paint | Kind::Coat => (0.5, 120.0, 0.35), Kind::Chrome => (0.9, 200.0, 0.9), Kind::Metal => (0.5, 80.0, 0.3), Kind::Lamp | Kind::Glass => (0.6, 200.0, 0.4), Kind::Rubber => (0.03, 10.0, 0.0), Kind::Plain => (0.1, 25.0, 0.0) };
        let picture = p.picture.as_ref().filter(|t| car.pictures.contains_key(*t)).map_or_else(|| "white".into(), |t| clean(t));
        let mut attributes = vec![("FLOAT3", "diffuse", format!("{:.4} {:.4} {:.4}", c[0], c[1], c[2])), ("FLOAT3", "specular", format!("{specular:.2} {specular:.2} {specular:.2}")), ("FLOAT", "shininess", format!("{shine:.1}")), ("FLOAT", "add_ambient", "0.0".into())];
        let mut textures = vec![("texture_base", format!("/{folder}/{picture}"))];
        if effect(p.kind).contains("env") {
            attributes.push(("FLOAT3", "env_factor", format!("{mirror:.2} {mirror:.2} {mirror:.2}")));
            attributes.push(("FLOAT2", "fresnel", "0.2 0.9".into()));
            textures.push(("texture_reflection", "/material/environment/vehicle_reflection".into()));
        }
        let _ = write!(trait_, "    Material {{\n        Alias: \"{}\"\n        Effect: \"{}\"\n        Flags: 0\n        AttributeCount: {}\n        TextureCount: {}\n", alias(i), effect(p.kind), attributes.len(), textures.len());
        for (format, tag, value) in attributes {
            let _ = write!(trait_, "        Attribute {{\n            Format: {format}\n            Tag: \"{tag}\"\n            Value: ( {value} )\n        }}\n");
        }
        for (k, (tag, value)) in textures.into_iter().enumerate() {
            let _ = write!(trait_, "        Texture {{\n            Tag: \"texture[{k}]:{tag}\"\n            Value: \"{value}\"\n        }}\n");
        }
        trait_ += "    }\n";
    }
    trait_ += "}\nVariant {\n    Name: \"default\"\n";
    for name in parts.keys() {
        let _ = write!(trait_, "    Part {{\n        Name: \"{name}\"\n        AttributeCount: 1\n        Attribute {{\n            Format: INT\n            Tag: \"visible\"\n            Value: ( 1 )\n        }}\n    }}\n");
    }
    (out, trait_ + "}\n")
}

pub fn car(car: &Car, info: &Info) -> Result<Made> {
    let mut made = Made::default();
    manifest(&mut made, info, "other")?;
    let folder = format!("model/{}", info.id);
    let (pim, pit) = model(car, info, &folder);
    made.text(format!("{folder}/{}.pim", info.id), pim);
    made.text(format!("{folder}/{}.pit", info.id), pit);
    // The conversion tools take pictures with a small text beside them.
    let mut picture = |name: &str, image: &Image| -> Result<()> {
        made.add(format!("{folder}/{name}.png"), image.to_png()?);
        made.text(format!("{folder}/{name}.tobj"), format!("map\t2d\t{name}.png\naddr\n\trepeat\n\trepeat\n"));
        Ok(())
    };
    picture("white", &plain([255; 4], 16))?;
    for (t, image) in &car.pictures {
        picture(&t.replace(|c: char| !c.is_ascii_alphanumeric(), "_").to_lowercase(), image)?;
    }
    made.note("Copy the folder into conversion_tools/base of the conversion tools of the game and start convert.cmd. The game files are in rsrc/base/@cache afterwards");
    made.note("To show the car in the game, give the converted model a definition, for example as cargo or as an accessory");
    Ok(made)
}
