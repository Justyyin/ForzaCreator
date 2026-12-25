//! Checks a mod before it is shared. Nothing is ever changed here.

use crate::{
    Result,
    builder::Game,
    bundle::{BUNDLE_TAG, OwnedBundle, tag},
    carbin::{GAMES, Scene, Series, file_name},
    codec,
    convert,
    mesh::{Mesh, ModelInfo, bucket},
    model,
    params::{Parameters, Value},
    texture, weather,
    zip::Archive,
    zip_write,
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub severity: Severity,
    pub rule: &'static str,
    pub message: String,
    /// File the finding is about
    pub file: String,
    pub items: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Report {
    pub findings: Vec<Finding>,
    pub files: usize,
    pub parsed: usize,
    /// Which file uses which, for the tree: user, used and whether it was found
    pub links: Vec<Link>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub from: String,
    pub to: String,
    pub state: Found,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    InMod,
    /// Same name, other folder
    ByName,
    InGame,
    Missing,
    /// Points into the game, whose folder is not known
    Unknown,
}

impl Report {
    pub fn count(&self, severity: Severity) -> usize {
        self.findings.iter().filter(|f| f.severity == severity).count()
    }
}

/// Meaning and remedy of a rule: rule, category, meaning, fix.
pub const RULES: &[(&str, &str, &str, &str)] = &include!("rules.in");

enum Input {
    Zip(Archive),
    Files(Vec<(PathBuf, String)>),
}

struct Check<'a> {
    report: Report,
    /// Paths in lower case with "\", and how they are really written
    names: HashMap<String, String>,
    by_name: HashMap<String, Vec<String>>,
    game: Option<&'a Path>,
    game_known: HashMap<String, bool>,
    /// References that could not be checked
    unknown: BTreeSet<String>,
    used: HashSet<String>,
}

fn key(path: &str) -> String {
    let path = path.replace('/', "\\").to_lowercase();
    let path = path.trim_start_matches('\\');
    path.strip_prefix("game:").unwrap_or(path).trim_start_matches('\\').to_owned()
}

impl Check<'_> {
    fn add(&mut self, severity: Severity, rule: &'static str, file: &str, message: impl Into<String>, items: Vec<String>) {
        self.report.findings.push(Finding { severity, rule, message: message.into(), file: file.into(), items });
    }

    /// Looks for a file in the mod and then in the game.
    fn find(&mut self, path: &str) -> (Found, Option<String>) {
        let wanted = key(path);
        // Mods may start at the game folder, at "media" or at the car itself.
        for (name, written) in &self.names {
            if *name == wanted || wanted.ends_with(&format!("\\{name}")) || name.ends_with(&format!("\\{wanted}")) {
                return (Found::InMod, Some(written.clone()));
            }
        }
        let in_game = self.game.map(|root| {
            *self.game_known.entry(wanted.clone()).or_insert_with(|| exists_in_game(root, &wanted))
        });
        if in_game == Some(true) {
            return (Found::InGame, None);
        }
        if let Some(list) = self.by_name.get(file_name(&wanted)) {
            return (Found::ByName, list.first().cloned());
        }
        (if in_game.is_some() { Found::Missing } else { Found::Unknown }, None)
    }

    /// Follows a reference and reports what is wrong with it.
    fn reference(&mut self, file: &str, path: &str, what: &str, rule: &'static str, severity: Severity) -> Option<String> {
        if path.trim().is_empty() {
            self.add(Severity::Warning, "PATH-001", file, format!("{what}: the path is empty"), Vec::new());
            return None;
        }
        let bytes = path.as_bytes();
        if bytes.len() > 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() || path.starts_with("\\\\") {
            self.add(Severity::Error, "PATH-002", file, format!("{what} points to a PC folder"), vec![path.into()]);
            return None;
        }
        if path.split(['/', '\\']).any(|p| p == "..") || path.chars().any(|c| c.is_control() || "<>|\"?*".contains(c)) {
            self.add(Severity::Error, "PATH-003", file, format!("{what} has an invalid path"), vec![path.into()]);
            return None;
        }
        if path.contains('/') {
            self.add(Severity::Info, "PATH-004", file, format!("{what} mixes separators"), vec![path.into()]);
        }
        let (state, target) = self.find(path);
        self.report.links.push(Link { from: file.into(), to: target.clone().unwrap_or_else(|| path.into()), state });
        match state {
            Found::Missing => self.add(severity, rule, file, format!("{what} is missing"), vec![path.into()]),
            Found::ByName => {
                let found = target.clone().unwrap_or_default();
                self.add(Severity::Warning, "REF-005", file, format!("{what} lies in another folder"), vec![path.into(), found]);
            }
            Found::Unknown => {
                self.unknown.insert(path.to_owned());
            }
            Found::InMod | Found::InGame => {}
        }
        if let Some(target) = &target {
            self.used.insert(target.clone());
        }
        target
    }
}

fn exists_in_game(root: &Path, path: &str) -> bool {
    let parts: Vec<&str> = path.split('\\').filter(|p| !p.is_empty()).collect();
    // Folder names are compared without case, because the game's files come from Windows.
    let mut at = root.to_owned();
    for (i, part) in parts.iter().enumerate() {
        let child = |name: &str| {
            let list = std::fs::read_dir(&at).ok()?;
            list.flatten().find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name)).map(|e| e.path())
        };
        if let Some(zip) = child(&format!("{part}.zip"))
            && i + 1 < parts.len()
            && let Ok(archive) = Archive::open(&zip)
            && archive.find(&parts[i + 1..].join("/")).is_some()
        {
            return true;
        }
        match child(part) {
            Some(next) => at = next,
            None => return false,
        }
    }
    at.is_file()
}

struct ModelFacts {
    game: Option<Game>,
    materials: Vec<String>,
    /// Weather problems of the visible meshes: flat height, no usable rain channel
    flat: bool,
    no_rain: bool,
}

/// `progress` gets the current file and returns false to stop.
pub fn run(path: &Path, target: Option<Game>, game_folder: Option<&Path>, progress: &mut dyn FnMut(usize, usize, &str) -> bool) -> Report {
    let mut check = Check {
        report: Report::default(),
        names: HashMap::new(),
        by_name: HashMap::new(),
        game: game_folder,
        game_known: HashMap::new(),
        unknown: BTreeSet::new(),
        used: HashSet::new(),
    };
    let zip = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    let input = if zip {
        Archive::open(path).map(Input::Zip).map_err(|e| e.to_string())
    } else {
        zip_write::collect(&[path.to_owned()]).map_err(|e| e.to_string()).map(|files| {
            let base = if path.is_dir() { path } else { path.parent().unwrap_or(path) };
            let named = files.into_iter().map(|(p, _)| {
                let name = p.strip_prefix(base).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                (p, name)
            });
            Input::Files(named.collect())
        })
    };
    let input = match input {
        Ok(input) => input,
        Err(e) => {
            check.add(Severity::Error, "ARC-001", "", e, Vec::new());
            return check.report;
        }
    };
    let files: Vec<String> = match &input {
        Input::Zip(archive) => archive.entries.iter().map(|e| e.name.clone()).collect(),
        Input::Files(list) => list.iter().map(|f| f.1.clone()).collect(),
    };
    check.report.files = files.len();
    names(&mut check, &files);

    let mut models: HashMap<String, ModelFacts> = HashMap::new();
    let mut carbins: Vec<(String, Scene)> = Vec::new();
    let (mut other, mut large) = (Vec::new(), Vec::new());
    let mut versions: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (i, name) in files.iter().enumerate() {
        if !progress(i, files.len(), name) {
            return check.report;
        }
        let extension = name.rsplit_once('.').map_or(String::new(), |e| e.1.to_lowercase());
        let size = match &input {
            Input::Zip(a) => a.entries[i].size as u64,
            Input::Files(list) => std::fs::metadata(&list[i].0).map_or(0, |m| m.len()),
        };
        if size == 0 {
            check.add(Severity::Error, "COR-001", name, "The file is empty", Vec::new());
            continue;
        }
        if size > 256 << 20 {
            large.push(format!("{name}  ({} MB)", size >> 20));
        }
        if extension == "zip" || extension == "minizip" {
            let rule = if extension == "zip" { "ARC-009" } else { "ARC-008" };
            check.add(Severity::Info, rule, name, "Archive inside the mod, not checked", Vec::new());
            continue;
        }
        if !matches!(extension.as_str(), "modelbin" | "carbin" | "swatchbin" | "materialbin" | "shaderbin") {
            const KNOWN: [&str; 14] =
                ["bin", "xml", "bxml", "str", "avpins", "fxb", "clipd", "skeld", "gsf", "pb", "json", "txt", "bank", "ini"];
            if !KNOWN.contains(&extension.as_str()) {
                other.push(name.clone());
            }
            continue;
        }
        let data = match &input {
            Input::Zip(a) => a.extract(&a.entries[i]).map_err(|e| e.to_string()),
            Input::Files(list) => std::fs::read(&list[i].0).map_err(|e| e.to_string()),
        };
        let data = match data {
            Ok(data) => data,
            Err(e) => {
                let rule = if e.contains("method") { "ARC-003" } else { "ARC-002" };
                check.add(Severity::Error, rule, name, e, Vec::new());
                continue;
            }
        };
        check.report.parsed += 1;
        match extension.as_str() {
            "carbin" => match Scene::parse(&data) {
                Ok(scene) => carbins.push((name.clone(), scene)),
                Err(e) => check.add(Severity::Error, "COR-005", name, e.to_string(), Vec::new()),
            },
            _ if !data.starts_with(&BUNDLE_TAG.to_le_bytes()) => {
                check.add(Severity::Error, "COR-002", name, "The file is not a valid game bundle", Vec::new());
            }
            "swatchbin" => match texture::Texture::parse(&data) {
                Ok(_) => {}
                Err(e) if e.to_string().to_lowercase().contains("xbox") => {
                    check.add(Severity::Warning, "VER-005", name, e.to_string(), Vec::new());
                }
                Err(e) => check.add(Severity::Error, "COR-007", name, e.to_string(), Vec::new()),
            },
            "modelbin" => {
                if let Some(facts) = modelbin(&mut check, name, &data) {
                    if let Some(game) = facts.game {
                        versions.entry(game.id().into()).or_default().push(name.clone());
                    }
                    models.insert(key(name), facts);
                }
            }
            "materialbin" => match OwnedBundle::parse(&data) {
                Ok(bundle) => material(&mut check, name, "Material", &bundle, false),
                Err(e) => check.add(Severity::Error, "COR-003", name, e.to_string(), Vec::new()),
            },
            _ => {}
        }
    }

    for (name, scene) in &carbins {
        carbin(&mut check, name, scene, &models, target);
    }
    same_cars(&mut check, &carbins);
    if let Some(target) = target {
        for (id, list) in &versions {
            let found = Game::from_id(id);
            // Both games use the same versions for simple parts.
            let twins = matches!((found, target), (Some(Game::Fh4), Game::Fh5) | (Some(Game::Fh5), Game::Fh4));
            if found != Some(target) && !twins {
                let text = format!("{} modelbins are from {id}, the target is {}", list.len(), target.id());
                check.add(Severity::Error, "VER-001", "", text, list.clone());
            }
        }
    }
    let families: BTreeSet<&str> = versions.keys().map(|k| if k == "FH4" { "FH5" } else { k.as_str() }).collect();
    if families.len() > 1 {
        let list = versions.iter().flat_map(|(id, l)| l.iter().map(move |n| format!("{id}: {n}"))).collect();
        check.add(Severity::Warning, "VER-002", "", "The mod mixes modelbins from different games", list);
    }
    if !other.is_empty() {
        check.add(Severity::Info, "UNS-001", "", format!("{} files of unknown type", other.len()), other);
    }
    if !large.is_empty() {
        check.add(Severity::Warning, "WRN-002", "", format!("{} very large files", large.len()), large);
    }
    if !check.unknown.is_empty() {
        let list: Vec<String> = std::mem::take(&mut check.unknown).into_iter().collect();
        let text = format!("{} references point to the game and could not be checked", list.len());
        check.add(Severity::Info, "REF-008", "", text, list);
    }
    unused(&mut check, &files, !carbins.is_empty());
    check.report.findings.sort_by(|a, b| (a.severity, a.rule, &a.file).cmp(&(b.severity, b.rule, &b.file)));
    check.report
}

fn names(check: &mut Check, files: &[String]) {
    let (mut twice, mut junk, mut bad, mut cases) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for name in files {
        let lower = name.to_lowercase();
        let leaf = lower.rsplit(['/', '\\']).next().unwrap_or(&lower).to_owned();
        if name.split(['/', '\\']).any(|p| p == "..") || name.starts_with(['/', '\\']) || name.contains(':') {
            bad.push(name.clone());
        }
        if matches!(leaf.as_str(), "thumbs.db" | ".ds_store" | "desktop.ini") || leaf.ends_with(".bak") || leaf.ends_with(".tmp") || lower.contains("__macosx") {
            junk.push(name.clone());
        }
        if let Some(first) = check.names.insert(key(name), name.clone()) {
            if first == *name { twice.push(name.clone()) } else { cases.push(format!("{first}  /  {name}")) }
        }
        check.by_name.entry(leaf).or_default().push(name.clone());
    }
    for (severity, rule, text, list) in [
        (Severity::Error, "ARC-005", "File names leave the mod folder", bad),
        (Severity::Error, "ARC-006", "The same file name appears more than once", twice),
        (Severity::Warning, "PATH-006", "Names differ only in case or separators", cases),
        (Severity::Warning, "WRN-001", "Leftover system or editor files", junk),
    ] {
        if !list.is_empty() {
            check.add(severity, rule, "", text, list);
        }
    }
}

/// Path of the .materialbin a material is based on.
pub fn base_path(bundle: &OwnedBundle) -> Option<String> {
    let blob = bundle.first(tag::MATERIAL_RESOURCE)?;
    codec::read(&blob.data, |c, s: &mut String| c.string7(s)).ok().map(|r| r.0).filter(|p| !p.trim().is_empty())
}

fn material(check: &mut Check, file: &str, name: &str, bundle: &OwnedBundle, instance: bool) {
    let base = base_path(bundle);
    let mut count = 0;
    let mut empty = 0;
    for blob in bundle.blobs.iter().filter(|b| matches!(b.tag, tag::MATERIAL_PARAMETERS | tag::DEFAULT_PARAMETERS)) {
        let Ok(parameters) = Parameters::read(blob) else {
            check.add(Severity::Warning, "COR-004", file, format!("{name}: the parameters cannot be read"), Vec::new());
            continue;
        };
        count += parameters.list.len();
        for p in &parameters.list {
            if let Value::Texture { path, .. } = &p.value {
                if path.trim().is_empty() {
                    empty += 1;
                } else {
                    check.reference(file, path, &format!("{name}: texture"), "REF-006", Severity::Warning);
                }
            }
        }
    }
    match base {
        Some(path) => {
            check.reference(file, &path, &format!("{name}: materialbin"), "REF-004", Severity::Error);
        }
        None if instance && count == 0 => {
            check.add(Severity::Warning, "REF-009", file, format!("{name} has neither a materialbin nor parameters"), Vec::new());
        }
        None => {}
    }
    if empty > 0 {
        check.add(Severity::Info, "SHD-002", file, format!("{name}: {empty} texture parameters without a path"), Vec::new());
    }
}

fn modelbin(check: &mut Check, file: &str, data: &[u8]) -> Option<ModelFacts> {
    let bundle = match OwnedBundle::parse(data) {
        Ok(bundle) => bundle,
        Err(e) => {
            check.add(Severity::Error, "COR-003", file, e.to_string(), Vec::new());
            return None;
        }
    };
    let blobs: Vec<_> = bundle.blobs.iter().filter(|b| b.tag == tag::MESH).collect();
    let mut facts = ModelFacts { game: convert::detect(&bundle), materials: Vec::new(), flat: false, no_rain: false };
    if blobs.is_empty() {
        if bundle.first(tag::SKELETON).is_none() {
            check.add(Severity::Error, "COR-008", file, "The modelbin has no meshes", Vec::new());
        }
        return Some(facts);
    }
    let instances: Vec<_> = bundle.blobs.iter().filter(|b| b.tag == tag::MATERIAL_INSTANCE).collect();
    let ids: HashSet<i16> = instances.iter().enumerate().map(|(i, b)| b.id().map_or(i as i16, |id| id as i16)).collect();
    for blob in &instances {
        let name = blob.name().unwrap_or_default();
        match OwnedBundle::parse(&blob.data) {
            Ok(inner) => material(check, file, &name, &inner, true),
            Err(_) if blob.data.len() < 64 => {} // empty placeholders of original files
            Err(e) => check.add(Severity::Error, "COR-004", file, format!("{name}: {e}"), Vec::new()),
        }
        facts.materials.push(name);
    }
    if let Some(info) = bundle.first(tag::MODEL).and_then(|b| ModelInfo::read(b).ok())
        && (info.meshes as usize != blobs.len() || info.materials as usize != instances.len())
    {
        let text = format!("The header states {} meshes and {} materials, the file has {} and {}", info.meshes, info.materials, blobs.len(), instances.len());
        check.add(Severity::Warning, "COR-009", file, text, Vec::new());
    }
    let (mut no_material, mut off, mut unknown, mut visible, mut near) = (Vec::new(), Vec::new(), Vec::new(), 0, false);
    for blob in &blobs {
        let name = blob.name().unwrap_or_default();
        let Ok(mesh) = Mesh::read(blob) else {
            check.add(Severity::Error, "COR-003", file, format!("The mesh {name} cannot be read"), Vec::new());
            continue;
        };
        if !mesh.is(bucket::SHADOW) {
            visible += 1;
            near |= mesh.lods & 3 != 0;
            if mesh.material() >= 0 && !ids.contains(&mesh.material()) {
                no_material.push(format!("{name}: material {}", mesh.material()));
            }
        }
        if mesh.lods == 0 {
            off.push(name.clone());
        }
        if mesh.lods & !0x7F != 0 && mesh.lods != 0xFFFF {
            unknown.push(format!("{name}: 0x{:04X}", mesh.lods));
        }
    }
    if visible > 0 && !near && off.len() < blobs.len() && !file.to_lowercase().contains("lod") {
        check.add(Severity::Warning, "LOD-003", file, "No visible mesh is drawn at LOD0", Vec::new());
    }
    for (severity, rule, text, list) in [
        (Severity::Error, "MAT-001", "Meshes use materials that do not exist", no_material),
        (Severity::Warning, "LOD-001", "Meshes without any level of detail", off),
        (Severity::Warning, "LOD-002", "Unknown level of detail flags", unknown),
    ] {
        if !list.is_empty() {
            check.add(severity, rule, file, text, list);
        }
    }

    match model::parse(data) {
        Ok(shape) => {
            for warning in &shape.warnings {
                check.add(Severity::Warning, "COR-003", file, warning.clone(), Vec::new());
            }
            let lower = file.to_lowercase();
            let car_part = !["interior", "wheel", "rim", "tire", "tyre", "engine", "light", "emblem", "badge", "cockpit"].iter().any(|w| lower.contains(w));
            let (mut flat, mut copied, mut missing) = (Vec::new(), Vec::new(), Vec::new());
            for mesh in shape.meshes.iter().filter(|m| !m.shadow) {
                let p = weather::check(mesh);
                for (on, list) in [(p.flat_height, &mut flat), (p.copied_uv, &mut copied), (p.missing_uv, &mut missing)] {
                    if on {
                        list.push(mesh.name.clone());
                    }
                }
            }
            facts.flat = !flat.is_empty();
            facts.no_rain = !copied.is_empty() || !missing.is_empty();
            if car_part && matches!(facts.game, Some(Game::Fh5 | Game::Fh6)) {
                for (rule, text, list) in [
                    ("WEA-001", "Red vertex color is one mid value: no height for dirt and snow", flat),
                    ("WEA-002", "UV4 is a copy of another UV layout: rain is stretched", copied),
                    ("WEA-003", "No UV4: rain and dirt cannot be placed", missing),
                ] {
                    if !list.is_empty() {
                        check.add(Severity::Warning, rule, file, text, list);
                    }
                }
            }
        }
        Err(e) => check.add(Severity::Error, "COR-003", file, e.to_string(), Vec::new()),
    }
    Some(facts)
}

fn carbin(check: &mut Check, file: &str, scene: &Scene, models: &HashMap<String, ModelFacts>, target: Option<Game>) {
    if !scene.trailing.is_empty() {
        check.add(Severity::Warning, "COR-006", file, format!("{} extra bytes follow the scene", scene.trailing.len()), Vec::new());
    }
    if !scene.skeleton_path.trim().is_empty() {
        check.reference(file, &scene.skeleton_path, "Skeleton", "REF-002", Severity::Error);
    }
    let game = scene.game();
    let id = GAMES[game].0;
    let fits = |g: Game| match g {
        Game::Fh6 => game == 6,
        Game::Fh5 => game == 5,
        Game::Fh4 | Game::Fh3 => game == 4,
        Game::Fh2 => game == 3,
        Game::Fm2023 => game == 2,
        Game::Fm6 | Game::Fm7 => game == 1 || game == 0,
        Game::Fm5 => game == 0,
    };
    if let Some(target) = target.filter(|t| !fits(*t)) {
        check.add(Severity::Error, "VER-003", file, format!("The carbin is for {id}, the target is {}", target.title()), Vec::new());
    }
    let (mut mixed, mut no_effects, mut dirty_cabin, mut useless) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for m in scene.models() {
        let name = m.file_name().to_owned();
        let found = check.reference(file, &m.path, &format!("Model {name}"), "REF-001", Severity::Error);
        for ao in m.ao_maps.iter().map(|a| &a.path).chain((m.version < 9).then_some(&m.ao_path)) {
            if !ao.trim().is_empty() {
                check.reference(file, ao, &format!("{name}: ambient occlusion"), "REF-003", Severity::Warning);
            }
        }
        let mut seen = HashSet::new();
        let twice: Vec<String> = m.material_indexes.iter().filter(|e| !seen.insert(&e.0)).map(|e| e.0.clone()).collect();
        if !twice.is_empty() {
            check.add(Severity::Warning, "MAT-005", file, format!("{name} lists materials several times"), twice);
        }
        let facts = found.as_deref().and_then(|f| models.get(&key(f)));
        if let Some(facts) = facts {
            let listed = |n: &String| m.material_indexes.iter().any(|e| e.0.eq_ignore_ascii_case(n));
            let known = |n: &String| facts.materials.iter().any(|k| k.eq_ignore_ascii_case(n));
            let gone: Vec<String> = m.material_overrides.iter().map(|e| &e.0).filter(|n| !known(n)).cloned().collect();
            if !gone.is_empty() {
                check.add(Severity::Warning, "MAT-002", file, format!("{name} has no such materials"), gone);
            }
            let open: Vec<String> = facts.materials.iter().filter(|n| !listed(n)).cloned().collect();
            if !open.is_empty() && !m.material_indexes.is_empty() {
                check.add(Severity::Info, "MAT-004", file, format!("{name} has materials the carbin does not list"), open);
            }
            if facts.game.is_some_and(|g| !fits(g) && !(g == Game::Fh4 && game == 5) && !(g == Game::Fh5 && game == 4)) {
                mixed.push(format!("{name}: {}", facts.game.map_or("", Game::id)));
            }
        }
        let modern = scene.series == Series::Horizon && m.version >= 18;
        if !modern || m.draw_groups & (1 | 2 | 8) == 0 {
            continue;
        }
        let e = m.effects(scene.series);
        if m.in_cabin() {
            if e.dirt {
                dirty_cabin.push(name);
            }
        } else if !(e.snow || e.dirt || e.wet || e.damage || e.scratches) {
            no_effects.push(name);
        } else if facts.is_some_and(|f| e.dirt && f.flat || e.wet && f.no_rain) {
            useless.push(name);
        }
    }
    for (severity, rule, text, list) in [
        (Severity::Error, "VER-004", "The carbin and these modelbins come from different games", mixed),
        (Severity::Warning, "WEA-004", "Exterior models without any weather or damage effect", no_effects),
        (Severity::Warning, "WEA-005", "Interior models with dirt switched on", dirty_cabin),
        (Severity::Warning, "WEA-006", "Effects are on, but the modelbins have no data for them", useless),
    ] {
        if !list.is_empty() {
            check.add(severity, rule, file, text, list);
        }
    }
}

fn same_cars(check: &mut Check, carbins: &[(String, Scene)]) {
    let mut cars: BTreeMap<(String, u32), Vec<String>> = BTreeMap::new();
    for (name, scene) in carbins {
        cars.entry((scene.media_name.to_lowercase(), scene.ordinal)).or_default().push(name.clone());
    }
    for ((name, ordinal), list) in cars.into_iter().filter(|c| c.1.len() > 1) {
        // One car may ship several scenes in one folder, for example for the garage.
        let folders: HashSet<&str> = list.iter().map(|n| n.rsplit_once(['/', '\\']).map_or("", |p| p.0)).collect();
        if folders.len() > 1 {
            check.add(Severity::Warning, "DUP-004", "", format!("Several carbins use {name} with ordinal {ordinal}"), list);
        }
    }
}

fn unused(check: &mut Check, files: &[String], has_scene: bool) {
    if !has_scene {
        return;
    }
    // Loaded by their folder or name, without a reference in the files.
    const BY_FOLDER: [&str; 12] =
        ["livery", "proxylod", "damage", "wiper", "gauge", "ui", "skeleton", "physics", "ao", "mask", "lod", "tire"];
    let list: Vec<String> = files
        .iter()
        .filter(|f| {
            let lower = f.to_lowercase();
            let kind = lower.ends_with(".modelbin") || lower.ends_with(".swatchbin") || lower.ends_with(".materialbin");
            kind && !check.used.contains(*f) && !BY_FOLDER.iter().any(|w| lower.contains(w))
        })
        .cloned()
        .collect();
    if !list.is_empty() {
        check.add(Severity::Info, "DEP-002", "", format!("{} files that nothing in the mod points to", list.len()), list);
    }
}

/// Text of the report, to copy or save.
pub fn to_text(report: &Report, title: &str) -> String {
    let mut out = format!(
        "{title}\n{} errors, {} warnings, {} infos in {} files\n",
        report.count(Severity::Error),
        report.count(Severity::Warning),
        report.count(Severity::Info),
        report.files
    );
    for f in &report.findings {
        out += &format!("\n[{:?}] {} {}\n    {}\n", f.severity, f.rule, f.file, f.message);
        for item in &f.items {
            out += &format!("      {item}\n");
        }
    }
    out
}

/// Writes every "/" of the reported paths as "\" in place; the files keep their size.
pub fn fix_separators(data: &mut [u8], paths: &[String]) -> usize {
    let mut fixed = 0;
    for path in paths.iter().filter(|p| p.contains('/')) {
        let bytes = path.as_bytes();
        let mut at = 0;
        while let Some(found) = data[at..].windows(bytes.len()).position(|w| w == bytes) {
            data[at + found..at + found + bytes.len()].iter_mut().filter(|b| **b == b'/').for_each(|b| *b = b'\\');
            at += found + bytes.len();
            fixed += 1;
        }
    }
    fixed
}

pub fn check_file(path: &Path) -> Result<Report> {
    Ok(run(path, None, None, &mut |_, _, _| true))
}
