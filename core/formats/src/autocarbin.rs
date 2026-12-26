//! Auto Carbin: enters modelbins into a carbin, or makes a new one from them.

use crate::{
    Result,
    bundle::{OwnedBundle, tag},
    carbin::{Bounds, Effects, GAMES, Model, Part, Scene, Series, SharedModel, file_name},
    err,
    mesh::Mesh,
    model,
};
use glam::Vec3;
use std::collections::{BTreeMap, HashSet};

/// A modelbin of the mod
pub struct File {
    /// Path inside the car, such as "scene/exterior/hood_a.modelbin"
    pub path: String,
    pub data: Vec<u8>,
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub scene: Scene,
    /// Model and the part it was put into
    pub added: Vec<(String, &'static str)>,
    /// Entries that were there, with what is new
    pub updated: Vec<(String, String)>,
    pub skipped: Vec<(String, String)>,
    /// Models of the carbin that are not among the files; they may lie in the game
    pub elsewhere: Vec<String>,
}

const CAR_BODY: u32 = 2;
/// Words in file names and the part they stand for. The first match counts.
const WORDS: [(&[&str], u32); 19] = [
    (&["steeringwheel", "steering_wheel"], CAR_BODY),
    (&["bumperf", "bumper_f", "frontbumper", "front_bumper"], 34),
    (&["bumperr", "bumper_r", "rearbumper", "rear_bumper"], 35),
    (&["hood", "bonnet"], 36),
    (&["skirt"], 37),
    (&["wing", "spoiler"], 9),
    (&["exhaust", "muffler"], 18),
    (&["intercooler"], 29),
    (&["intake"], 19),
    (&["supercharger"], 27),
    (&["turbo"], 24),
    (&["brake", "caliper", "rotor"], 4),
    (&["spring", "damper"], 5),
    (&["transmission", "gearbox"], 31),
    (&["driveshaft", "driveline"], 32),
    (&["differential"], 33),
    (&["tire"], 8),
    (&["wheel", "rim_"], 44),
    (&["engine"], 0),
];

fn kind_of(name: &str) -> u32 {
    let name = name.to_lowercase();
    WORDS.iter().find(|w| w.0.iter().any(|w| name.contains(w))).map_or(CAR_BODY, |w| w.1)
}

/// Name of the group a file belongs to: without the letter at the end.
pub fn assembly_name(file: &str) -> String {
    let stem = file.rsplit_once('.').map_or(file, |s| s.0);
    match stem.rsplit_once('_') {
        Some((name, end)) if !name.is_empty() && end.len() == 1 => name.into(),
        _ => stem.into(),
    }
}

struct Facts {
    materials: Vec<String>,
    lods: u16,
    bounds: Option<(Vec3, Vec3)>,
}

/// `None` for files without anything to draw, such as skeletons
fn facts(data: &[u8]) -> Result<Option<Facts>> {
    let bundle = OwnedBundle::parse(data)?;
    let meshes: Vec<Mesh> = bundle.blobs.iter().filter(|b| b.tag == tag::MESH).filter_map(|b| Mesh::read(b).ok()).collect();
    if meshes.is_empty() {
        return Ok(None);
    }
    let materials = bundle.blobs.iter().filter(|b| b.tag == tag::MATERIAL_INSTANCE).filter_map(|b| b.name()).collect();
    // Bit 0 belongs to files without levels; 0x7E are LOD0 to LOD5.
    let lods = meshes.iter().fold(0, |all, m| all | m.lods) & 0x7E;
    let points = model::parse(data)?.meshes.into_iter().flat_map(|m| m.positions);
    let bounds = points.filter(|p| p.is_finite()).fold(None, |b: Option<(Vec3, Vec3)>, p| Some(b.map_or((p, p), |b| (b.0.min(p), b.1.max(p)))));
    Ok(Some(Facts { materials, lods: if lods == 0 { 0x7E } else { lods }, bounds }))
}

fn widen(b: &mut Bounds, new: Option<(Vec3, Vec3)>) {
    let Some((low, high)) = new else { return };
    if b.min.truncate() == b.max.truncate() {
        *b = Bounds { min: low.extend(b.min.w), max: high.extend(b.max.w) };
    } else {
        *b = Bounds { min: b.min.min(low.extend(b.min.w)), max: b.max.max(high.extend(b.max.w)) };
    }
}

/// Where a model stands: its list, part and the upgrades it belongs to
#[derive(Clone)]
enum Home {
    Part(usize),
    Upgrade(usize, Vec<i32>),
}

fn homes(s: &Scene) -> Vec<(Home, &Model)> {
    let mut all: Vec<(Home, &Model)> = s.parts.iter().enumerate().flat_map(|(i, p)| p.models.iter().map(move |m| (Home::Part(i), m))).collect();
    for (i, part) in s.upgradable.iter().enumerate() {
        all.extend(part.models.iter().map(|m| (Home::Upgrade(i, m.upgrade_ids.clone()), &m.model)));
        all.extend(part.upgrades.iter().flat_map(|u| u.models.iter().map(move |m| (Home::Upgrade(i, vec![u.id]), m))));
    }
    all
}

/// The most frequent draw groups of the cabin or the outside
fn usual_groups(s: &Scene, cabin: bool) -> i32 {
    let mut counts: BTreeMap<i32, usize> = BTreeMap::new();
    s.models().filter(|m| m.in_cabin() == cabin).for_each(|m| *counts.entry(m.draw_groups).or_default() += 1);
    // Without an example: outside is Exterior, the cabin is seen from both.
    counts.into_iter().max_by_key(|c| c.1).map_or(if cabin { 3 } else { 1 }, |c| c.0)
}

/// Enters the files into a carbin. Without one, a new car is made for `game`, a place in [`GAMES`].
/// What is already set for a known model stays; only new materials are added and a wrong path is corrected.
pub fn build(base: Option<Scene>, name: &str, game: usize, files: &[File]) -> Result<Outcome> {
    let new_car = base.is_none();
    let mut scene = base.unwrap_or_else(|| {
        let mut scene = Scene::new();
        scene.media_name = name.into();
        scene.skeleton_path = format!("game:\\media\\cars\\{name}\\scene\\_skeleton.modelbin");
        scene.convert(game);
        scene
    });
    let root = format!("game:\\media\\cars\\{}\\", if scene.media_name.is_empty() { name } else { &scene.media_name });
    // Without models a scene does not tell its game, so the chosen one counts.
    let model_version = match scene.model_version() {
        0 if new_car => GAMES[game].2,
        0 => GAMES[scene.game()].2,
        version => version,
    };
    let mut out = Outcome::default();
    let inside: HashSet<String> = files.iter().map(|f| f.path.replace('/', "\\").trim_start_matches('\\').to_lowercase()).collect();
    let mut seen = HashSet::new();
    for file in files {
        let inner = file.path.replace('/', "\\");
        let inner = inner.trim_start_matches('\\');
        let short = file_name(inner).to_owned();
        if !seen.insert(inner.to_lowercase()) {
            continue;
        }
        let facts = match facts(&file.data) {
            Ok(Some(facts)) => facts,
            Ok(None) => {
                if new_car && short.to_lowercase().contains("skeleton") {
                    scene.skeleton_path = format!("{root}{inner}");
                }
                out.skipped.push((short, "It has no meshes".into()));
                continue;
            }
            Err(e) => {
                out.skipped.push((short, e.0));
                continue;
            }
        };
        if inner.to_lowercase().contains("proxylod") {
            out.skipped.push((short, "The game loads distant models by itself".into()));
            continue;
        }
        let path = format!("{root}{inner}");
        let ends_like = |m: &Model| {
            let p = m.path.replace('/', "\\").to_lowercase();
            p == inner.to_lowercase() || p.ends_with(&format!("\\{}", inner.to_lowercase()))
        };
        let exact = scene.models().any(ends_like);
        // The same name in another folder is this model, unless that file is in the mod as well.
        let moved = |m: &Model| {
            let p = m.path.replace('/', "\\").to_lowercase();
            m.file_name().eq_ignore_ascii_case(&short) && !inside.iter().any(|i| p.ends_with(&format!("\\{i}")))
        };
        let mut notes = Vec::new();
        let mut known = false;
        scene.for_each_model(|m| {
            if !(if exact { ends_like(m) } else { moved(m) }) {
                return;
            }
            known = true;
            if !exact {
                m.path.clone_from(&path);
                notes.push("path corrected".to_owned());
            }
            // Entries the model does not have stay: cars of the game have such entries too, with paint values.
            let listed = |n: &&String| m.material_indexes.iter().any(|x| x.0.eq_ignore_ascii_case(n));
            let fresh: Vec<_> = facts.materials.iter().filter(|n| !listed(n)).map(|n| (n.clone(), 0)).collect();
            if !fresh.is_empty() {
                notes.push(format!("new materials: {}", fresh.iter().map(|f| f.0.as_str()).collect::<Vec<_>>().join(", ")));
            }
            m.material_indexes.extend(fresh);
        });
        if known {
            notes.dedup();
            if !notes.is_empty() {
                out.updated.push((short, notes.join(", ")));
            }
            continue;
        }

        // A model of the same group shows where the new one belongs.
        let group = assembly_name(&short);
        let all = homes(&scene);
        let same = all.iter().find(|(_, m)| assembly_name(m.file_name()).eq_ignore_ascii_case(&group)).map(|(h, m)| (h.clone(), (*m).clone()));
        let mut model = Model::new(&path);
        model.version = model_version;
        model.assembly_name = group;
        model.lods = facts.lods;
        model.material_indexes = facts.materials.iter().map(|n| (n.clone(), 0)).collect();
        if let Some((_, m)) = &same {
            (model.bone_name, model.bone_id, model.snap_to_parent) = (m.bone_name.clone(), m.bone_id, m.snap_to_parent);
            (model.draw_groups, model.transform, model.is_interior) = (m.draw_groups, m.transform, m.is_interior);
            model.set_effects(m.effects(scene.series));
        } else {
            let cabin = model.in_cabin();
            model.draw_groups = usual_groups(&scene, cabin);
            model.is_interior = cabin;
            model.set_effects(Effects::for_part(cabin));
        }
        if scene.series == Series::Horizon {
            let Some(id) = scene.models().map(|m| m.horizon_id).max().map_or(Some(0), |m| m.checked_add(1)) else {
                out.skipped.push((short, "All 256 numbers for models are in use".into()));
                continue;
            };
            model.horizon_id = id;
        }
        let kind = kind_of(&short);
        let home = same.map(|s| s.0).or_else(|| {
            let i = scene.upgradable.iter().position(|p| p.kind == kind && !p.upgrades.is_empty())?;
            let upgrades = &scene.upgradable[i].upgrades;
            Some(Home::Upgrade(i, vec![upgrades.iter().find(|u| u.is_stock).unwrap_or(&upgrades[0]).id]))
        });
        let home = home.unwrap_or_else(|| {
            let i = scene.parts.iter().position(|p| p.kind == kind).or_else(|| {
                // Existing cars keep their parts; the body takes what has no place.
                scene.parts.iter().position(|p| p.kind == CAR_BODY).filter(|_| !new_car)
            });
            Home::Part(i.unwrap_or_else(|| {
                let current = scene.series == Series::Motorsport && scene.version >= 10;
                let version = scene.parts.first().map_or(if current { 3 } else { 2 }, |p| p.version);
                scene.parts.push(Part { version, kind, ..Part::default() });
                scene.parts.len() - 1
            }))
        });
        let kind = match home {
            Home::Part(i) => {
                let part = &mut scene.parts[i];
                part.models.push(model);
                widen(&mut part.bounds, facts.bounds);
                part.kind
            }
            Home::Upgrade(i, ids) => {
                let part = &mut scene.upgradable[i];
                part.upgrades.iter_mut().filter(|u| ids.contains(&u.id)).for_each(|u| widen(&mut u.bounds, facts.bounds));
                if part.version < 3 {
                    // Old files keep the models inside the upgrades.
                    let at = part.upgrades.iter().position(|u| ids.contains(&u.id)).unwrap_or(0);
                    part.upgrades[at].models.push(model);
                } else {
                    part.models.push(SharedModel { upgrade_ids: ids, model });
                }
                part.kind
            }
        };
        out.added.push((short, crate::carbin::part_name(kind)));
    }
    let names: HashSet<String> = files.iter().map(|f| file_name(&f.path).to_lowercase()).collect();
    let mut elsewhere: Vec<String> = scene.models().filter(|m| !names.contains(&m.file_name().to_lowercase())).map(|m| m.path.clone()).collect();
    elsewhere.sort();
    elsewhere.dedup();
    if scene.models().next().is_none() {
        return err("None of the files is a model that can be drawn");
    }
    (out.elsewhere, out.scene) = (elsewhere, scene);
    Ok(out)
}

impl Outcome {
    pub fn changed(&self) -> bool {
        !self.added.is_empty() || !self.updated.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(name: &str) -> Vec<u8> {
        std::fs::read(format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }
    fn files(model: &str, names: &[&str]) -> Vec<File> {
        names.iter().map(|n| File { path: (*n).into(), data: data(model) }).collect()
    }

    #[test]
    fn a_new_car_is_made_for_every_game() {
        let list = ["scene/exterior/body_a.modelbin", "scene/exterior/hood_a.modelbin", "scene/exterior/bumperF_a.modelbin", "scene/interior/steeringWheel_a.modelbin"];
        for (game, info) in GAMES.iter().enumerate() {
            let out = build(None, "MY_Car_26", game, &files("ref_fh6.modelbin", &list)).unwrap();
            assert_eq!(out.added.iter().map(|a| a.1).collect::<Vec<_>>(), ["CarBody", "Hood", "FrontBumper", "CarBody"]);
            let again = Scene::parse(&out.scene.write().unwrap()).unwrap();
            assert_eq!((again.models().count(), again.game(), again.media_name.as_str()), (4, game, "MY_Car_26"), "{}", info.0);
            let hood = again.models().find(|m| m.file_name() == "hood_a.modelbin").unwrap();
            assert_eq!(hood.path, "game:\\media\\cars\\MY_Car_26\\scene\\exterior\\hood_a.modelbin");
            assert!(!hood.material_indexes.is_empty() && hood.lods != 0 && hood.assembly_name == "hood");
            assert!(again.parts[0].bounds.min.x < again.parts[0].bounds.max.x);
        }
        assert!(build(None, "x", 0, &[]).is_err());
    }

    #[test]
    fn known_models_keep_their_settings() {
        for name in ["scene_fh3.carbin", "scene_fh6.carbin", "scene_fm2023.carbin"] {
            let base = Scene::parse(&data(name)).unwrap();
            let old = base.models().next().unwrap().clone();
            let first = old.path.replace('\\', "/").split("/scene/").nth(1).map_or_else(|| old.file_name().to_owned(), |p| format!("scene/{p}"));
            let sibling = format!("{}_z.modelbin", assembly_name(old.file_name()));
            let out = build(Some(base.clone()), "", 0, &files("ref_fh6.modelbin", &[&first, &format!("scene/{sibling}"), "scene/thing.modelbin"])).unwrap();
            assert_eq!(out.added.len(), 2, "{name}: {out:?}");
            assert_eq!(out.scene.models().count(), base.models().count() + 2);
            let now = out.scene.models().next().unwrap();
            assert_eq!((now.guid, now.draw_groups, &now.bone_name, now.transform), (old.guid, old.draw_groups, &old.bone_name, old.transform));
            let new = out.scene.models().find(|m| m.file_name() == sibling).unwrap();
            assert_eq!((&new.bone_name, new.draw_groups), (&old.bone_name, old.draw_groups));
            let again = Scene::parse(&out.scene.write().unwrap()).unwrap();
            assert_eq!(again.models().count(), out.scene.models().count());
            // A second run finds nothing to do.
            let twice = build(Some(again), "", 0, &files("ref_fh6.modelbin", &[&first, &format!("scene/{sibling}"), "scene/thing.modelbin"])).unwrap();
            assert!(!twice.changed(), "{name}: {:?} {:?}", twice.added, twice.updated);
        }
    }

    #[test]
    fn entries_of_the_carbin_are_never_removed() {
        let mut base = Scene::parse(&data("scene_fh6.carbin")).unwrap();
        let mut path = String::new();
        let mut first = true;
        base.for_each_model(|m| {
            if std::mem::take(&mut first) {
                m.material_indexes = vec![("carPaint".into(), 17_860_124_554_584_237_685)];
                path = m.path.replace('\\', "/").split("/scene/").nth(1).map_or_else(|| m.file_name().to_owned(), |p| format!("scene/{p}"));
            }
        });
        let out = build(Some(base), "", 0, &files("ref_fh6.modelbin", &[&path])).unwrap();
        let now = &out.scene.models().next().unwrap().material_indexes;
        assert!(now.contains(&("carPaint".into(), 17_860_124_554_584_237_685)) && now.len() > 1, "{now:?}");
    }

    #[test]
    fn files_without_meshes_are_named() {
        let list = [File { path: "scene/bad.modelbin".into(), data: vec![1, 2, 3] }, File { path: "scene/a.modelbin".into(), data: data("ref_fh6.modelbin") }];
        let out = build(None, "x", 0, &list).unwrap();
        assert_eq!((out.added.len(), out.skipped.len()), (1, 1));
        for (name, kind) in [("engine_a", 0), ("Wheel_rimL", 44), ("doorL_a", 2), ("wingRace", 9)] {
            assert_eq!(kind_of(name), kind, "{name}");
        }
    }
}
