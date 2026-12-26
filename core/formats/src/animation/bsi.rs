//! clipd and skeld: tagged objects with animations packed by ACL, and skeletons.

use super::{Bone, Clip, Content, Curve, Skeleton, Track, known_name};
use crate::{
    Error, Result,
    bundle::{BUNDLE_TAG, Bundle, tag},
    err, model,
    reader::Reader,
};
use glam::{Mat4, Quat, Vec3};

pub const MAGIC: u32 = 0xB1A4_14CC;
const ANIMATION: u64 = 0xCBE9_77A8_5A54_EB5E;
const SKELETON: u64 = 0xB107_8885_37A7_DF23;
const HEADER: usize = 12;

struct Object<'a> {
    kind: u64,
    fields: Vec<&'a [u8]>,
}

/// An object has to fill `data` completely.
fn object(data: &[u8]) -> Option<Object<'_>> {
    let mut r = Reader::new(data);
    let size = r.u32().ok()? as usize;
    let kind = r.u32().ok()? as u64 | (r.u32().ok()? as u64) << 32;
    if size == 0 || size != r.remaining() {
        return None;
    }
    let mut fields = Vec::new();
    while r.remaining() > 0 {
        let size = r.u32().ok()? as usize;
        fields.push(r.bytes(size).ok()?);
    }
    Some(Object { kind, fields })
}

/// The object at the start of `data`, with its size
fn first(data: &[u8]) -> Option<&[u8]> {
    let size = u32::from_le_bytes(*data.first_chunk()?) as usize;
    data.get(..HEADER.checked_add(size)?)
}

/// Elements of a list: a count, sometimes a second number, then the elements. The size has to match exactly.
fn list<'a>(field: &'a [u8], sizes: &[usize]) -> Option<(usize, &'a [u8])> {
    let count = u32::from_le_bytes(*field.first_chunk()?) as usize;
    let fits = |size: &&usize, head: usize| count.checked_mul(**size).is_some_and(|n| n + head == field.len());
    [8, 4].into_iter().find_map(|head| sizes.iter().find(|s| fits(s, head)).map(|s| (*s, &field[head..])))
}

fn identifiers(field: &[u8]) -> Vec<u64> {
    match list(field, &[8, 4]) {
        Some((8, data)) => data.as_chunks().0.iter().map(|b| u64::from_le_bytes(*b)).collect(),
        Some((_, data)) => data.as_chunks().0.iter().map(|b| u32::from_le_bytes(*b).into()).collect(),
        None => Vec::new(),
    }
}

pub fn read(data: &[u8], name: &str) -> Result<Content> {
    let mut r = Reader::new(data);
    r.skip(4)?;
    let version = r.u8()?;
    let schema = r.u32()? as usize;
    if version != 1 {
        return err(format!("Version {version} of this animation file is not known"));
    }
    r.skip(schema)?;
    let main = r.bytes(first(&data[r.pos()..]).ok_or_else(|| Error("The animation file is incomplete".into()))?.len())?;
    if r.u32()? != MAGIC {
        return err("The animation file is damaged");
    }

    let keys = keys(main, 0);
    let mut content = Content::default();
    let mut clips = 0;
    for at in 4..main.len().saturating_sub(8) {
        let kind = u64::from_le_bytes(*main[at..].first_chunk().expect("length was checked"));
        if kind != ANIMATION && kind != SKELETON {
            continue;
        }
        let Some(found) = first(&main[at - 4..]).and_then(object) else { continue };
        let named = |i: usize| keys.get(i).map(|k| known_name(*k).map_or_else(|| format!("0x{k:X}"), str::to_owned));
        if found.kind == SKELETON {
            let name = named(content.skeletons.len()).unwrap_or_else(|| name.into());
            content.skeletons.extend(skeleton(&found, name));
        } else {
            let name = named(clips).unwrap_or_else(|| if clips == 0 { name.into() } else { format!("{name} {}", clips + 1) });
            clips += 1;
            match clip(&found, &name) {
                Ok(clip) => content.clips.push(clip),
                Err(e) => content.notes.push(format!("{name}: {e}")),
            }
        }
    }
    Ok(content)
}

/// Keys of the first table in the file. They name the clips.
fn keys(data: &[u8], depth: usize) -> Vec<u64> {
    let Some(object) = object(data).filter(|_| depth < 8) else { return Vec::new() };
    if let [count, entries, ..] = object.fields[..] {
        let number = |b: &[u8], at: usize| b.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let (count, entries) = match count.len() {
            4 => (number(count, 0), entries),
            8 if matches!(number(entries, 4), 4 | 8) => (number(entries, 0), &entries[8..]),
            _ => (0, entries),
        };
        for size in [8, 4] {
            let mut rest = entries;
            let mut found = Vec::new();
            while let Some((key, value)) = rest.split_at_checked(size) {
                let Some(value) = first(value).filter(|v| v.len() > HEADER) else { break };
                let high = if size == 8 { number(key, 4) } else { 0 };
                found.push(u64::from(number(key, 0)) | u64::from(high) << 32);
                rest = &rest[size + value.len()..];
            }
            if !found.is_empty() && rest.is_empty() && found.len() == count as usize {
                return found;
            }
        }
    }
    object.fields.iter().map(|f| keys(f, depth + 1)).find(|k| !k.is_empty()).unwrap_or_default()
}

fn clip(object: &Object, name: &str) -> Result<Clip> {
    let field = |i: usize| object.fields.get(i).copied().unwrap_or_default();
    let Some((_, packed)) = list(field(0), &[1]) else { return err("the animation data is missing") };
    let samples = forzacreator_acl::read(packed).map_err(Error)?;
    let bones = identifiers(field(6));
    if bones.len() != samples.tracks {
        return err(format!("{} bones are named, but {} are animated", bones.len(), samples.tracks));
    }
    let duration = field(10).first_chunk().map_or(0.0, |b| f32::from_le_bytes(*b));
    let duration = if duration.is_finite() && duration > 0.0 { duration } else { samples.duration };
    let knots: Vec<f32> = match samples.count {
        1 => Vec::new(),
        n => (0..n).map(|i| duration * i as f32 / (n - 1) as f32).collect(),
    };
    let tracks = bones.iter().enumerate().map(|(t, hash)| {
        let curve = |width, get: &dyn Fn(&forzacreator_acl::Transform) -> Vec<f32>| {
            let controls = samples.rows.iter().skip(t).step_by(samples.tracks).flat_map(get).collect();
            Curve { degree: 1, width, knots: knots.clone(), controls }
        };
        let mut rotation = curve(4, &|r| r.rotation.to_vec());
        rotation.align();
        Track {
            name: known_name(*hash).map_or_else(|| format!("0x{hash:016X}"), str::to_owned),
            hash: *hash,
            position: curve(3, &|r| r.translation.to_vec()),
            rotation,
            scale: curve(3, &|r| r.scale.to_vec()),
        }
    });
    Ok(Clip { name: name.into(), duration, additive: field(11) == [1], tracks: tracks.collect() })
}

fn skeleton(object: &Object, name: String) -> Option<Skeleton> {
    let [ids, parents, places, ..] = object.fields[..] else { return None };
    let ids = identifiers(ids);
    let (_, parents) = list(parents, &[2])?;
    let (size, places) = list(places, &[64, 40, 32])?;
    let bones = ids.iter().zip(parents.as_chunks::<2>().0).zip(places.chunks_exact(size)).enumerate();
    let bones = bones.map(|(i, ((hash, parent), place))| {
        let mut r = Reader::new(place);
        let local = if size == 64 {
            r.matrix()?
        } else if size == 32 {
            // Files of FH6
            let (position, scale) = (r.vec3()?, r.f32()?);
            Mat4::from_scale_rotation_translation(Vec3::splat(scale), Quat::from_vec4(r.vec4()?).normalize(), position)
        } else {
            let position = r.vec3()?;
            let rotation = Quat::from_vec4(r.vec4()?);
            Mat4::from_scale_rotation_translation(r.vec3()?, rotation.normalize(), position)
        };
        let name = known_name(*hash).map_or_else(|| format!("bone_{hash:016X}"), str::to_owned);
        let parent = usize::try_from(i16::from_le_bytes(*parent)).ok().filter(|p| *p < i);
        Ok(Bone::new(name, *hash, parent, local))
    });
    let bones: Vec<Bone> = bones.collect::<Result<_>>().ok()?;
    (!bones.is_empty()).then_some(Skeleton { name, bones })
}

/// Modelbin with a skeleton, or an older file with animations as its parts
pub fn read_bundle(data: &[u8], name: &str) -> Result<Content> {
    const PART_ANIMATION: u32 = 0x416E_696D;
    const PART_CLIPS: u32 = 0x436C_734C;
    let bundle = Bundle::parse(data)?;
    let mut content = Content::default();
    if bundle.all(tag::SKELETON).next().is_some() {
        let model = model::parse(data)?;
        if !model.bones.is_empty() {
            content.skeletons.push(Skeleton::of_model(name, &model.bones));
        }
    }
    let mut add = |data: &[u8]| {
        let number = content.clips.len();
        let title = if number == 0 { name.to_owned() } else { format!("{name} {}", number + 1) };
        match first(data).and_then(object).map(|o| clip(&o, &title)) {
            Some(Ok(clip)) => content.clips.push(clip),
            Some(Err(e)) => content.notes.push(e.to_string()),
            None => content.notes.push("An animation in the file has an unknown layout".into()),
        }
    };
    bundle.all(PART_ANIMATION).for_each(|b| add(b.data));
    for list in bundle.all(PART_CLIPS) {
        let Ok(inner) = Bundle::parse(list.data) else { continue };
        for part in inner.blobs.iter().filter(|b| b.data.starts_with(&BUNDLE_TAG.to_le_bytes())) {
            if let Ok(part) = Bundle::parse(part.data) {
                part.all(PART_ANIMATION).for_each(|b| add(b.data));
            }
        }
    }
    Ok(content)
}

#[cfg(test)]
mod tests {
    use super::{super::name_hash, *};
    use forzacreator_acl::Transform;

    fn pack(kind: u64, fields: &[Vec<u8>]) -> Vec<u8> {
        let body: Vec<u8> = fields.iter().flat_map(|f| [&(f.len() as u32).to_le_bytes()[..], f].concat()).collect();
        [&(body.len() as u32).to_le_bytes()[..], &kind.to_le_bytes(), &body].concat()
    }
    fn many(count: usize, data: &[u8]) -> Vec<u8> {
        [&(count as u32).to_le_bytes()[..], &(count as u32).to_le_bytes(), data].concat()
    }
    fn file(main: &[u8]) -> Vec<u8> {
        [&MAGIC.to_le_bytes()[..], &[1], &0u32.to_le_bytes(), main, &MAGIC.to_le_bytes(), &[0; 7]].concat()
    }

    #[test]
    fn clips_and_skeletons_are_read() {
        let row = |s: usize| {
            let (sin, cos) = (s as f32 * 0.05).sin_cos();
            Transform { translation: [0.0, s as f32 * 0.1, 0.0], rotation: [0.0, sin, 0.0, cos], scale: [1.0; 3] }
        };
        let rows: Vec<Transform> = (0..11).map(row).collect();
        let packed = forzacreator_acl::write(1, 10.0, &rows);
        let id = name_hash("anchor_brake").to_le_bytes();
        let empty = || many(0, &[]);
        let animation = pack(ANIMATION, &[
            many(packed.len(), &packed), empty(), empty(), empty(), empty(), empty(), many(1, &id), empty(), empty(),
            11u32.to_le_bytes().to_vec(), 1f32.to_le_bytes().to_vec(), vec![1], vec![1],
        ]);
        // A table with one entry
        let key = name_hash("anchor_butt").to_le_bytes();
        let table = pack(7, &[1u32.to_le_bytes().to_vec(), [&key[..], &animation].concat()]);
        let content = super::super::read(&file(&table), "car.clipd").unwrap();
        assert_eq!(content.clips.len(), 1, "{:?}", content.notes);
        let clip = &content.clips[0];
        assert_eq!((clip.name.as_str(), clip.tracks[0].name.as_str(), clip.duration), ("anchor_butt", "anchor_brake", 1.0));
        assert!(clip.additive);
        let mut v = [0.0; 4];
        clip.tracks[0].position.at(0.55, &mut v);
        assert!((v[1] - 0.55).abs() < 2e-3);

        // FH6 stores place, scale and rotation in 32 bytes.
        let places: Vec<u8> = [1f32, 2.0, 3.0, 2.0, 0.0, 0.0, 0.0, 1.0].iter().flat_map(|v| v.to_le_bytes()).collect();
        let small = pack(SKELETON, &[[&1u32.to_le_bytes()[..], &id].concat(), [&1u32.to_le_bytes()[..], &(-1i16).to_le_bytes()].concat(), [&1u32.to_le_bytes()[..], &places].concat()]);
        let content = super::super::read(&file(&pack(7, &[small])), "car.skeld").unwrap();
        let bone = &content.skeletons[0].bones[0];
        assert_eq!((bone.position, bone.local().transform_vector3(Vec3::X), bone.parent), (Vec3::new(1.0, 2.0, 3.0), Vec3::X * 2.0, None));

        let places: Vec<u8> = [1f32, 2.0, 3.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0].iter().flat_map(|v| v.to_le_bytes()).collect();
        let bones = pack(SKELETON, &[many(1, &id), many(1, &(-1i16).to_le_bytes()), many(1, &places)]);
        let content = super::super::read(&file(&bones), "car.skeld").unwrap();
        let bone = &content.skeletons[0].bones[0];
        assert_eq!((bone.name.as_str(), bone.parent, bone.position.to_array()), ("anchor_brake", None, [1.0, 2.0, 3.0]));

        let whole = file(&table);
        for cut in 0..whole.len().min(200) {
            let _ = super::super::read(&whole[..cut], "x.clipd");
        }
        let mut broken = whole.clone();
        let middle = broken.len() / 2;
        broken[middle] ^= 0xFF;
        assert!(super::super::read(&broken, "x.clipd").is_err());
    }
}
