//! Material files (.json) as ForzaTech Studio writes them: name, header and material as hexadecimal text.

use crate::{
    Error, Result,
    builder::name_meta,
    bundle::{BUNDLE_TAG, OwnedBlob, OwnedBundle, tag},
    err,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Material instances by name.
pub type Materials = BTreeMap<String, OwnedBlob>;

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

fn bytes(text: &str) -> Result<Vec<u8>> {
    let digits: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'-').collect();
    let value = |b: u8| (b as char).to_digit(16).map(|v| v as u8);
    let pairs = digits.as_chunks::<2>();
    let list: Option<Vec<u8>> = pairs.0.iter().map(|p| Some(value(p[0])? << 4 | value(p[1])?)).collect();
    match list {
        Some(list) if pairs.1.is_empty() => Ok(list),
        _ => err("The material data is damaged"),
    }
}

/// Header with the name, laid out as in a modelbin.
fn header(name: &str) -> String {
    let mut out = tag::META_NAME.to_le_bytes().to_vec();
    out.extend([0x08, 0x00, 0x10, 0x00]);
    out.extend(tag::META_ID.to_le_bytes());
    out.extend([0x40, 0x00, (name.len() + 8) as u8, 0x00]);
    out.extend(name.as_bytes());
    out.extend([0; 4]);
    hex(&out)
}

pub fn write(materials: &Materials) -> String {
    let entries = materials.iter().map(|(name, blob)| {
        (name.clone(), json!({"MaterialMetaData": header(name), "MaterialBlob": hex(&blob.data)}))
    });
    serde_json::to_string_pretty(&Value::Object(entries.collect())).unwrap_or_default()
}

pub fn read(text: &str) -> Result<Materials> {
    let root: Value = serde_json::from_str(text.trim_start_matches('\u{FEFF}')).map_err(|e| Error(format!("Not a material file: {e}")))?;
    let Some(entries) = root.as_object() else { return err("Not a material file") };
    let mut out = Materials::new();
    for (name, entry) in entries {
        let Some(data) = entry["MaterialBlob"].as_str() else { continue };
        let data = bytes(data)?;
        if !data.starts_with(&BUNDLE_TAG.to_le_bytes()) {
            return err(format!("The material {name} is damaged"));
        }
        OwnedBundle::parse(&data)?;
        let blob = OwnedBlob { tag: tag::MATERIAL_INSTANCE, version: (1, 0), metadata: vec![name_meta(name)], data };
        out.insert(name.clone(), blob);
    }
    if out.is_empty() {
        return err("No materials found in JSON file.");
    }
    Ok(out)
}

/// All materials of a modelbin.
pub fn of_modelbin(data: &[u8]) -> Result<Materials> {
    let bundle = OwnedBundle::parse(data)?;
    let instances = bundle.blobs.into_iter().filter(|b| b.tag == tag::MATERIAL_INSTANCE);
    let named = instances.filter_map(|b| Some((b.name().filter(|n| !n.is_empty())?, b)));
    Ok(named.filter(|(_, b)| OwnedBundle::parse(&b.data).is_ok()).collect())
}
