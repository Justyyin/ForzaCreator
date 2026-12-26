//! Skeletons of cars (`.skeld`) as JSON that can be edited, and back. Same layout as in the Forza Mod Tool,
//! so its files can be used here and the other way round.

use crate::{Error, Result, base64, err};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

const MAGIC: u32 = 0xB1A4_14CC;
const SKELETON: u64 = 0xB107_8885_37A7_DF23;
const FORMAT: &str = "FH6-SKELD-BSI-v1";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Bone {
    index: usize,
    id: String,
    parent: i16,
    translation: [f32; 3],
    scale: f32,
    rotation: [f32; 4],
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Document {
    format: String,
    original_sha256: String,
    original_base64: String,
    bones: Vec<Bone>,
}

struct Places {
    count: usize,
    ids: usize,
    parents: usize,
    transforms: usize,
}

fn number(data: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(*data.get(at..)?.first_chunk()?) as usize)
}

fn places(data: &[u8]) -> Option<Places> {
    if number(data, 0)? != MAGIC as usize || *data.get(4)? != 1 {
        return None;
    }
    let root = 9 + number(data, 5)?;
    let footer = (root + 12).checked_add(number(data, root)?)?;
    if number(data, footer)? != MAGIC as usize {
        return None;
    }
    let start = (root + 12..footer.checked_sub(12)?).find(|at| {
        let kind = data[at + 4..].first_chunk().map(|b| u64::from_le_bytes(*b));
        kind == Some(SKELETON) && number(data, *at).is_some_and(|size| at + 12 + size <= footer)
    })?;
    let mut fields = Vec::new();
    let (mut at, end) = (start + 12, start + 12 + number(data, start)?);
    while at < end && fields.len() < 3 {
        let size = number(data, at)?;
        fields.push((at + 4, size));
        at = (at + 4).checked_add(size)?;
    }
    let [ids, parents, transforms] = fields[..] else { return None };
    let count = number(data, ids.0)?;
    let fits = |field: (usize, usize), size: usize| count.checked_mul(size).is_some_and(|n| n + 4 == field.1) && number(data, field.0) == Some(count);
    let good = at <= footer && count > 0 && fits(ids, 8) && fits(parents, 2) && fits(transforms, 32);
    good.then_some(Places { count, ids: ids.0 + 4, parents: parents.0 + 4, transforms: transforms.0 + 4 })
}

fn sum(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02X}")).collect()
}

fn bones(data: &[u8]) -> Option<Vec<Bone>> {
    let p = places(data)?;
    let float = |at: usize| f32::from_le_bytes(*data[at..].first_chunk().expect("inside the file"));
    let bones = (0..p.count).map(|i| {
        let at = p.transforms + i * 32;
        Bone {
            index: i,
            id: format!("0x{:016X}", u64::from_le_bytes(*data[p.ids + i * 8..].first_chunk().expect("inside the file"))),
            parent: i16::from_le_bytes(*data[p.parents + i * 2..].first_chunk().expect("inside the file")),
            translation: [0, 4, 8].map(|o| float(at + o)),
            scale: float(at + 12),
            rotation: [16, 20, 24, 28].map(|o| float(at + o)),
        }
    });
    Some(bones.collect())
}

pub fn to_json(data: &[u8]) -> Result<String> {
    let Some(bones) = bones(data) else { return err("This skeleton has a layout that is not supported") };
    let document = Document { format: FORMAT.into(), original_sha256: sum(data), original_base64: base64::encode(data), bones };
    serde_json::to_string_pretty(&document).map_err(|e| Error(e.to_string()))
}

pub fn from_json(text: &str) -> Result<Vec<u8>> {
    let document: Document = serde_json::from_str(text).map_err(|e| Error(format!("This is not an exported skeleton: {e}")))?;
    if document.format != FORMAT {
        return err("This is not an exported skeleton");
    }
    let data = base64::decode(&document.original_base64).filter(|d| sum(d).eq_ignore_ascii_case(&document.original_sha256));
    let Some(mut data) = data else { return err("The original skeleton inside the JSON file is damaged") };
    let Some(p) = places(&data) else { return err("The original skeleton inside the JSON file has an unknown layout") };
    let bones = &document.bones;
    if bones.len() != p.count {
        return err(format!("The skeleton needs {} bones. Bones cannot be added or removed", p.count));
    }
    let mut known = HashSet::new();
    for (i, bone) in bones.iter().enumerate() {
        let id = u64::from_str_radix(bone.id.trim_start_matches("0x").trim_start_matches("0X"), 16).ok().filter(|id| known.insert(*id));
        let Some(id) = id else { return err(format!("Bone {i} has an invalid or repeated ID")) };
        let numbers = bone.translation.iter().chain([&bone.scale]).chain(&bone.rotation);
        if bone.index != i || !numbers.clone().all(|v| v.is_finite()) {
            return err(format!("Bone {i} has an invalid index or place"));
        }
        // Going up from any bone has to end at a root.
        let (mut parent, mut steps) = (bone.parent, 0);
        while parent != -1 {
            let next = usize::try_from(parent).ok().and_then(|p| bones.get(p)).filter(|_| steps < p.count);
            let Some(next) = next else { return err(format!("Bone {i} has an invalid parent")) };
            (parent, steps) = (next.parent, steps + 1);
        }
        data[p.ids + i * 8..][..8].copy_from_slice(&id.to_le_bytes());
        data[p.parents + i * 2..][..2].copy_from_slice(&bone.parent.to_le_bytes());
        for (k, value) in numbers.enumerate() {
            data[p.transforms + i * 32 + k * 4..][..4].copy_from_slice(&value.to_le_bytes());
        }
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(kind: u64, body: &[u8]) -> Vec<u8> {
        [&(body.len() as u32).to_le_bytes()[..], &kind.to_le_bytes(), body].concat()
    }
    fn field(body: &[u8]) -> Vec<u8> {
        [&(body.len() as u32).to_le_bytes()[..], body].concat()
    }

    #[test]
    fn skeletons_can_be_edited_as_text() {
        let list = |data: Vec<u8>| field(&[&2u32.to_le_bytes()[..], &data].concat());
        let ids = [7u64, 8].iter().flat_map(|v| v.to_le_bytes()).collect();
        let parents = [-1i16, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
        let places = (0..16).flat_map(|v| (v as f32).to_le_bytes()).collect();
        let bones = object(SKELETON, &[list(ids), list(parents), list(places)].concat());
        let main = object(1, &[field(&[0; 4]), field(&bones)].concat());
        let file = [&MAGIC.to_le_bytes()[..], &[1], &0u32.to_le_bytes(), &main, &MAGIC.to_le_bytes(), &[0; 9]].concat();
        let text = to_json(&file).unwrap();
        assert_eq!(from_json(&text).unwrap(), file);
        let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["Bones"][1]["Id"], "0x0000000000000008");
        value["Bones"][1]["Translation"][0] = 0.25.into();
        let changed = from_json(&value.to_string()).unwrap();
        assert!(changed != file && changed.len() == file.len());
        assert!(to_json(&changed).unwrap().contains("0.25"));
        value["Bones"][0]["Parent"] = 1.into();
        assert!(from_json(&value.to_string()).is_err(), "bones in a circle");
        assert!(to_json(&file[..60]).is_err());
    }
}
