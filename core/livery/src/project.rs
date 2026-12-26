//! Projects of Forza Livery Studio (.3so): JSON packed with gzip.

use crate::{Error, Kind, Layer, Project, Result, Transform, car, err};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use glam::DVec2;
use serde_json::{Map, Value, json};
use std::{
    io::{Read, Write},
    sync::Arc,
};

const FORMATS: [&str; 2] = ["fls_editor_project", "fh6_editor_project"];

pub fn read(file: &[u8]) -> Result<Project> {
    let mut text = String::new();
    GzDecoder::new(file).read_to_string(&mut text).map_err(|_| Error("This is not a .3so project".into()))?;
    let document: Value = serde_json::from_str(&text).map_err(|e| Error(format!("The project is damaged: {e}")))?;
    if !FORMATS.iter().any(|f| document["format"] == *f) {
        return err("This is not a project of Forza Livery Studio");
    }
    let Some(children) = document["root"]["children"].as_array() else { return err("The project was made with an old version; save it again there first") };
    // A livery that cannot be read any more does not keep the layers from opening.
    let source = document["livery_source"].as_str().filter(|s| !s.is_empty()).and_then(from_base64);
    let livery = source.and_then(|raw| car::Livery::parse(raw, None).ok()).map(|l| car::Shared(Arc::new(l)));
    let mut paint = livery.as_ref().map(|l| l.0.paint()).unwrap_or_default();
    for material in &mut paint {
        if let Some(saved) = find(&document, material.hash) {
            material.change(&saved);
        }
    }
    let header = document["source_header"].as_str().filter(|s| !s.is_empty()).and_then(from_base64);
    Ok(Project {
        livery,
        paint,
        name: document["name"].as_str().unwrap_or("Untitled").into(),
        root: Layer::group("Project", children.iter().map(layer).collect()),
        header,
        pictures: pictures(&document),
        document: Some(document),
    })
}

/// Pictures of the user; the original program passes over them.
fn pictures(document: &Value) -> crate::own::Pictures {
    let read = |(id, v): (&String, &Value)| {
        let mut own = crate::own::Own::read(from_base64(v["png"].as_str()?)?).ok()?;
        let number = |name: &str, old: usize| v[name].as_u64().map_or(old, |n| n as usize);
        (own.colors, own.most) = (number("colors", own.colors).clamp(1, 64), number("layers", own.most).clamp(1, 3000));
        Some((id.parse().ok()?, own))
    };
    document["forzacreator_pictures"].as_object().into_iter().flatten().filter_map(read).collect()
}

/// Paint as the original program stores it
fn find(document: &Value, hash: u64) -> Option<Value> {
    let list = document["livery_paint"]["materials"].as_array()?;
    list.iter().find(|m| m["material_hash"].as_str().and_then(|h| u64::from_str_radix(h, 16).ok()) == Some(hash)).cloned()
}

fn layer(v: &Value) -> Layer {
    let number = |v: &Value, old: f64| v.as_f64().filter(|v| v.is_finite()).unwrap_or(old);
    let t = &v["transform"];
    let transform = Transform {
        position: DVec2::new(number(&t["x"], 0.0), number(&t["y"], 0.0)),
        scale: DVec2::new(number(&t["scale_x"], 1.0), number(&t["scale_y"], 1.0)),
        rotation: number(&t["rotation"], 0.0),
        skew: number(&t["skew"], 0.0),
    };
    let kind = match v["kind"].as_str() {
        Some("group") => Kind::Group(v["children"].as_array().into_iter().flatten().map(layer).collect()),
        Some("shape") => {
            let channel = |i: usize| v["color"][i].as_u64().unwrap_or(255).min(255) as u8;
            let visual = &v["visual"];
            let logo = (visual["kind"] == "raster").then(|| visual["raster_id"].as_u64().unwrap_or(0) as u32);
            Kind::Shape {
                shape: visual["shape_id"].as_u64().unwrap_or(0) as u16,
                logo,
                // Stored as blue, green, red
                color: [channel(2), channel(1), channel(0), channel(3)],
                mask: v["mask"].as_bool().unwrap_or(false),
            }
        }
        _ => Kind::Other,
    };
    let mut raw = v.clone();
    if let Some(entry) = raw.as_object_mut() {
        entry.remove("children");
    }
    Layer {
        name: v["name"].as_str().unwrap_or("Layer").into(),
        visible: v["visible"].as_bool().unwrap_or(true),
        locked: v["locked"].as_bool().unwrap_or(false),
        transform,
        kind,
        section: v["livery_section_slot"].as_u64().filter(|_| v["is_livery_section"] == true).map(|s| s as usize).filter(|s| *s < car::SECTIONS.len()),
        raw: Some(raw),
    }
}

fn entry(layer: &Layer, number: &mut u32) -> Value {
    *number += 1;
    let mut v = layer.raw.as_ref().and_then(Value::as_object).cloned().unwrap_or_default();
    let mut set = |key: &str, value: Value| drop(v.insert(key.into(), value));
    let t = &layer.transform;
    set("name", json!(layer.name));
    set("visible", json!(layer.visible));
    set("locked", json!(layer.locked));
    set("transform", json!({"x": t.position.x, "y": t.position.y, "scale_x": t.scale.x, "scale_y": t.scale.y, "rotation": t.rotation, "skew": t.skew}));
    match &layer.kind {
        Kind::Group(children) => {
            set("kind", json!("group"));
            set("is_livery_section", json!(layer.section.is_some()));
            set("livery_section_slot", json!(layer.section.map_or(-1, |s| s as i64)));
            set("id", json!(format!("group_{number}")));
            set("children", children.iter().map(|c| entry(c, number)).collect());
        }
        Kind::Shape { shape, logo, color, mask } => {
            set("kind", json!("shape"));
            set("id", json!(format!("layer_{number}")));
            set("mask", json!(mask));
            set("opacity", json!(f64::from(color[3]) / 255.0));
            set("color", json!([color[2], color[1], color[0], color[3]]));
            let visual = match logo {
                None => json!({"kind": "vector", "shape_id": shape}),
                Some(id) => {
                    let mut old = layer.raw.as_ref().map_or(json!({}), |r| r["visual"].clone());
                    if !old.is_object() {
                        old = json!({"width": 256, "height": 256});
                    }
                    (old["kind"], old["raster_id"]) = (json!("raster"), json!(id));
                    old
                }
            };
            set("visual", visual);
        }
        Kind::Other => {}
    }
    Value::Object(v)
}

pub fn write(project: &Project) -> Result<Vec<u8>> {
    let mut document: Map<String, Value> = project.document.as_ref().and_then(Value::as_object).cloned().unwrap_or_default();
    let mut number = 0;
    let children: Vec<Value> = project.root.children().iter().map(|c| entry(c, &mut number)).collect();
    document.insert("format".into(), json!(FORMATS[0]));
    document.entry("version").or_insert(json!(8));
    document.insert("name".into(), json!(project.name));
    if let Some(livery) = &project.livery {
        document.insert("is_livery".into(), json!(true));
        document.insert("car_id".into(), json!(livery.0.car));
        let paint: Vec<Value> = project.paint.iter().map(crate::paint::Material::entry).collect();
        let mut state = document.get("livery_paint").and_then(Value::as_object).cloned().unwrap_or_default();
        state.insert("materials".into(), json!(paint));
        state.entry("game").or_insert(json!(livery.0.game()));
        document.insert("livery_paint".into(), Value::Object(state));
        document.insert("livery_source".into(), json!(to_base64(&livery.0.raw)));
    }
    if let Some(header) = &project.header {
        document.insert("source_header".into(), json!(to_base64(header)));
    }
    let mut used = std::collections::BTreeSet::new();
    project.root.walk(glam::DAffine2::IDENTITY, &mut Vec::new(), &mut |layer, _, _| if let Kind::Shape { logo: Some(id), .. } = &layer.kind { used.insert(*id); });
    let own = project.pictures.iter().filter(|p| used.contains(p.0));
    let own: Map<String, Value> = own.map(|(id, p)| (id.to_string(), json!({"png": to_base64(&p.file), "colors": p.colors, "layers": p.most}))).collect();
    document.remove("forzacreator_pictures");
    if !own.is_empty() {
        document.insert("forzacreator_pictures".into(), Value::Object(own));
    }
    document.insert("root".into(), json!({"children": children}));
    let text = serde_json::to_vec_pretty(&document).map_err(|e| Error(e.to_string()))?;
    let mut packer = GzEncoder::new(Vec::new(), Compression::default());
    packer.write_all(&text).and_then(|()| packer.finish()).map_err(|e| Error(e.to_string()))
}

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn to_base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for part in data.chunks(3) {
        let bits = part.iter().fold(0u32, |v, b| v << 8 | u32::from(*b)) << (8 * (3 - part.len()));
        for i in 0..4 {
            out.push(if i <= part.len() { LETTERS[(bits >> (18 - 6 * i) & 63) as usize].into() } else { '=' });
        }
    }
    out
}

fn from_base64(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=').as_bytes();
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut places = [255u8; 256];
    (0..64).for_each(|i| places[usize::from(LETTERS[usize::from(i)])] = i);
    for part in text.chunks(4) {
        let values = part.iter().map(|c| Some(usize::from(places[usize::from(*c)])).filter(|v| *v < 64)).collect::<Option<Vec<_>>>()?;
        let bits = values.iter().fold(0u32, |v, b| v << 6 | *b as u32) << (6 * (4 - part.len()));
        out.extend(&bits.to_be_bytes()[1..part.len()]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_comes_back() {
        assert_eq!(to_base64(b"Forza"), "Rm9yemE=");
        for n in 0..40u8 {
            let data: Vec<u8> = (0..n).map(|i| i.wrapping_mul(37)).collect();
            assert_eq!(from_base64(&to_base64(&data)), Some(data));
        }
    }
}
