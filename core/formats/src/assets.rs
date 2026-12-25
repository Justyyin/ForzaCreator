//! A list of the materials, shaders and textures of an installed game, and what a car needs from them.

use crate::{
    Error, Result,
    bundle::{OwnedBundle, tag},
    codec,
    convert::{self, Requirements},
    err,
    builder::Game,
    mesh::Mesh,
    params::{Parameters, Value},
    reader::Reader,
    validate::base_path,
    zip::Archive,
};
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

const FIRST_LINE: &str = "ForzaCreator list of game files, version 1";
const KINDS: [&str; 3] = ["materialbin", "shaderbin", "swatchbin"];
const LIBRARIES: [&str; 3] = ["materials.zip", "shaders.zip", "textures.zip"];
/// Number of the archive for files that lie in a folder
const LOOSE: usize = usize::MAX;

type Opened = HashMap<usize, Option<Arc<Archive>>>;

pub struct Index {
    pub root: PathBuf,
    /// Archives, relative to the game's folder with "/"
    zips: Vec<String>,
    /// Number of the archive and name inside it
    files: Vec<(usize, String)>,
    by_name: HashMap<String, usize>,
    by_path: HashMap<String, usize>,
    opened: Mutex<Opened>,
}

fn normal(path: &str) -> String {
    let path = path.trim().replace('/', "\\").to_lowercase();
    path.strip_prefix("game:").unwrap_or(&path).trim_start_matches('\\').to_owned()
}
pub fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}
fn has_kind(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|e| KINDS.iter().any(|k| e.1.eq_ignore_ascii_case(k)))
}

/// Finds a file of the game without regard to case: the file itself, or an archive and the name inside.
pub fn locate(root: &Path, path: &str) -> Option<(PathBuf, Option<String>)> {
    let path = normal(path);
    let parts: Vec<&str> = path.split('\\').filter(|p| !p.is_empty()).collect();
    let mut at = root.to_owned();
    for (i, part) in parts.iter().enumerate() {
        let child = |name: &str| {
            let list = std::fs::read_dir(&at).ok()?;
            list.flatten().find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name)).map(|e| e.path())
        };
        if let Some(zip) = child(&format!("{part}.zip"))
            && i + 1 < parts.len()
            && let Ok(archive) = Archive::open(&zip)
            && let Some(entry) = archive.find(&parts[i + 1..].join("/"))
        {
            return Some((zip, Some(entry.name.clone())));
        }
        at = child(part)?;
    }
    at.is_file().then_some((at, None))
}

pub fn exists(root: &Path, path: &str) -> bool {
    locate(root, path).is_some()
}

fn walk(folder: &Path, library: bool, out: &mut Vec<(PathBuf, bool)>) {
    let Ok(list) = std::fs::read_dir(folder) else { return };
    let mut list: Vec<_> = list.flatten().collect();
    list.sort_by_key(|e| e.file_name());
    for entry in list {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        // Links are not followed, so that no loop can appear.
        match entry.file_type() {
            Ok(t) if t.is_dir() => walk(&entry.path(), library || name == "_library", out),
            Ok(t) if t.is_file() && (name.ends_with(".zip") || has_kind(&name)) => out.push((entry.path(), library || LIBRARIES.contains(&&*name))),
            _ => {}
        }
    }
}

impl Index {
    fn new(root: PathBuf, zips: Vec<String>, files: Vec<(usize, String)>) -> Self {
        let mut index = Self { root, zips, files, by_name: HashMap::new(), by_path: HashMap::new(), opened: Mutex::default() };
        for i in 0..index.files.len() {
            index.by_name.entry(file_name(&index.files[i].1).to_lowercase()).or_insert(i);
            index.by_path.entry(normal(&index.path(i))).or_insert(i);
        }
        index
    }

    /// Reads the directories of the game's archives. `progress` returns false to stop.
    pub fn build(root: &Path, progress: &mut dyn FnMut(&str) -> bool) -> Result<Self> {
        let media = locate_folder(root, "media").unwrap_or_else(|| root.to_owned());
        let mut found = Vec::new();
        walk(&media, false, &mut found);
        let is_zip = |p: &Path| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
        // Without the big libraries the cars have to do.
        let libraries = found.iter().any(|(p, library)| *library && is_zip(p));
        let (mut zips, mut files) = (Vec::new(), Vec::new());
        for (path, library) in found {
            let relative = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
            if !is_zip(&path) {
                files.push((LOOSE, relative));
                continue;
            }
            if libraries && !library {
                continue;
            }
            if !progress(&relative) {
                return err("Stopped");
            }
            let Ok(archive) = Archive::open(&path) else { continue };
            files.extend(archive.entries.iter().filter(|e| has_kind(&e.name)).map(|e| (zips.len(), e.name.clone())));
            zips.push(relative);
        }
        if files.is_empty() {
            return err(format!("No materials, shaders or textures were found in {}", root.display()));
        }
        Ok(Self::new(root.to_owned(), zips, files))
    }

    pub fn save(&self, file: &Path) -> Result<()> {
        let mut text = format!("{FIRST_LINE}\n{}\n", self.root.display());
        self.zips.iter().for_each(|z| text += &format!("*\t{z}\n"));
        for (zip, name) in &self.files {
            text += &if *zip == LOOSE { format!("-\t{name}\n") } else { format!("{zip}\t{name}\n") };
        }
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let temporary = file.with_extension("tmp");
        std::fs::write(&temporary, text)?;
        Ok(std::fs::rename(temporary, file)?)
    }

    /// Fails if the list belongs to another folder.
    pub fn load(file: &Path, root: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(file)?;
        let mut lines = text.lines();
        if lines.next() != Some(FIRST_LINE) || lines.next() != Some(&*root.display().to_string()) {
            return err("The list of game files is out of date");
        }
        let (mut zips, mut files) = (Vec::new(), Vec::new());
        for line in lines {
            let Some((kind, name)) = line.split_once('\t') else { return err("The list of game files is damaged") };
            match kind {
                "*" => zips.push(name.to_owned()),
                "-" => files.push((LOOSE, name.to_owned())),
                _ => files.push((kind.parse().ok().filter(|z| *z < zips.len()).ok_or(Error("The list of game files is damaged".into()))?, name.to_owned())),
            }
        }
        Ok(Self::new(root.to_owned(), zips, files))
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Path as the game writes it
    fn path(&self, i: usize) -> String {
        let (zip, name) = &self.files[i];
        let folder = self.zips.get(*zip).map(|z| format!("{}\\", &z[..z.len() - 4])).unwrap_or_default();
        format!("Game:\\{folder}{name}").replace('/', "\\")
    }

    pub fn contains(&self, path: &str) -> bool {
        self.by_path.contains_key(&normal(path)) || locate(&self.root, path).is_some()
    }

    /// Path of a file with the same name anywhere in the game
    pub fn same_name(&self, path: &str) -> Option<String> {
        self.by_name.get(&file_name(path).to_lowercase()).map(|i| self.path(*i))
    }

    /// The material of this game whose name and folder have the most words in common with a path
    pub fn similar_material(&self, path: &str) -> Option<String> {
        let words = |path: &str| -> Vec<String> {
            let path = normal(path);
            let tail: Vec<&str> = path.rsplit('\\').take(2).collect();
            let text = tail.join("_").replace(".materialbin", "");
            text.split(|c: char| !c.is_ascii_alphabetic()).filter(|w| w.len() > 2 && *w != "materials").map(str::to_owned).collect()
        };
        let wanted = words(path);
        let rate = |i: usize| {
            let own = words(&self.path(i));
            let shared = wanted.iter().filter(|w| own.contains(w)).map(String::len).sum::<usize>();
            let all: usize = wanted.iter().chain(&own).map(String::len).sum();
            (2000 * shared).checked_div(all).unwrap_or(0)
        };
        let materials = (0..self.files.len()).filter(|i| self.files[*i].1.to_lowercase().ends_with(".materialbin"));
        let best = materials.map(|i| (rate(i), i)).max_by_key(|m| (m.0, std::cmp::Reverse(m.1)))?;
        (best.0 >= 500).then(|| self.path(best.1))
    }

    fn archive(&self, number: usize) -> Option<Arc<Archive>> {
        let mut opened = self.opened.lock().ok()?;
        opened.entry(number).or_insert_with(|| Archive::open(&self.root.join(&self.zips[number])).ok().map(Arc::new)).clone()
    }

    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        let plain = normal(path);
        let listed = ["", "media\\", "media\\materials\\"].iter().find_map(|f| self.by_path.get(&format!("{f}{plain}")));
        let get = |i: usize| {
            let (zip, name) = &self.files[i];
            if *zip == LOOSE {
                return std::fs::read(self.root.join(name)).ok();
            }
            let archive = self.archive(*zip)?;
            archive.extract(archive.find(name)?).ok()
        };
        if let Some(data) = listed.and_then(|i| get(*i)) {
            return Some(data);
        }
        let direct = locate(&self.root, path).and_then(|(file, entry)| match entry {
            Some(name) => {
                let archive = Archive::open(&file).ok()?;
                archive.extract(archive.find(&name)?).ok()
            }
            None => std::fs::read(file).ok(),
        });
        direct.or_else(|| get(*self.by_name.get(file_name(&plain))?))
    }
}

fn locate_folder(root: &Path, name: &str) -> Option<PathBuf> {
    let list = std::fs::read_dir(root).ok()?;
    list.flatten().find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name) && e.path().is_dir()).map(|e| e.path())
}

/// Shows every path to a material or texture to `change`, which may return a new one. Tells whether something changed.
pub fn change_paths(bundle: &mut OwnedBundle, change: &mut dyn FnMut(&str) -> Option<String>) -> Result<bool> {
    let mut changed = false;
    let wanted = |p: &str| p.rsplit_once('.').is_some_and(|e| ["materialbin", "swatchbin"].iter().any(|k| e.1.trim().eq_ignore_ascii_case(k)));
    for blob in &mut bundle.blobs {
        match blob.tag {
            tag::MATERIAL_INSTANCE => {
                let Ok(mut inner) = OwnedBundle::parse(&blob.data) else { continue };
                if change_paths(&mut inner, change)? {
                    blob.data = inner.write()?;
                    changed = true;
                }
            }
            tag::MATERIAL_RESOURCE => {
                let Ok((path, _)) = codec::read(&blob.data, |c, s: &mut String| c.string7(s)) else { continue };
                if let Some(mut new) = Some(path).filter(|p| wanted(p)).and_then(|p| change(&p)) {
                    blob.data = codec::write(&mut new, |c, s| c.string7(s))?;
                    changed = true;
                }
            }
            tag::MATERIAL_PARAMETERS | tag::DEFAULT_PARAMETERS => {
                let Ok(mut parameters) = Parameters::read(blob) else { continue };
                let mut own = false;
                for p in &mut parameters.list {
                    if let Value::Texture { path, .. } = &mut p.value
                        && wanted(path)
                        && let Some(new) = change(path)
                    {
                        *path = new;
                        own = true;
                    }
                }
                if own {
                    parameters.write(blob)?;
                    changed = true;
                }
            }
            _ => {}
        }
    }
    Ok(changed)
}

/// The shader of a material file
fn shader_path(material: &OwnedBundle) -> Option<String> {
    let blob = material.first(tag::MATERIAL_SHADER)?;
    let mut r = Reader::new(&blob.data);
    let count = 1 + usize::from(blob.at_least(1, 1)) + usize::from(blob.at_least(1, 2));
    let paths: Vec<String> = (0..count).map_while(|_| r.string7().ok()).collect();
    paths.into_iter().rev().find(|p| !p.trim().is_empty())
}

/// Bits of the vertex data that a shader reads
fn shader_inputs(shader: &OwnedBundle) -> Option<u32> {
    let mut all = None;
    for blob in shader.blobs.iter().filter(|b| b.tag == tag::LIGHT_SCENARIO) {
        let Some(meta) = blob.meta(tag::META_SHADER_INPUTS).filter(|m| m.version >= 2) else { continue };
        let mut r = Reader::new(&meta.data);
        let mut read = || -> Result<u32> {
            let mut bits = 0;
            for _ in 0..if meta.version >= 3 { r.u32()? } else { 1 } {
                if meta.version >= 4 {
                    r.skip(2)?;
                }
                for _ in 0..r.u32()? {
                    r.skip(4)?; // hash of the name
                    bits |= r.u32()?;
                }
            }
            Ok(bits)
        };
        if let Ok(bits) = read() {
            all = Some(all.unwrap_or(0) | bits);
        }
    }
    all
}

/// Fits the cars of one game to another game: paths, missing files and vertex data.
pub struct Fitter {
    pub target: Index,
    /// Games to take missing files from
    pub sources: Vec<Index>,
    /// Name of the car, for its folder in the game
    pub car: String,
    /// Its name before the conversion; its own files stay in its folder
    pub old_car: String,
    /// New files for the folder "converted" of the car
    pub files: BTreeMap<String, Vec<u8>>,
    /// Original path in lower case, and the new one if there is any
    known: HashMap<String, Option<String>>,
    /// Vertex data that the shader of a material reads
    inputs: HashMap<String, Option<u32>>,
}

/// What `Fitter::paths` did
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Moved {
    pub found: usize,
    pub copied: usize,
    /// Materials whose shader the target game does not have, and what was taken instead
    pub replaced: Vec<(String, String)>,
    pub missing: Vec<String>,
}

impl Fitter {
    pub fn new(target: Index, sources: Vec<Index>, car: String) -> Self {
        Self { target, sources, old_car: car.clone(), car, files: BTreeMap::new(), known: HashMap::new(), inputs: HashMap::new() }
    }

    /// New path for a file, None if it can stay or was not found
    fn resolve(&mut self, path: &str, moved: &mut Moved, depth: usize) -> Option<String> {
        let key = normal(path);
        if let Some(known) = self.known.get(&key) {
            return known.clone();
        }
        let own = format!("cars\\{}\\", self.old_car.to_lowercase());
        if !self.old_car.is_empty() && path.len() == path.to_lowercase().len()
            && let Some(at) = path.replace('/', "\\").to_lowercase().find(&own)
        {
            let new = (self.old_car != self.car).then(|| format!("{}cars\\{}\\{}", &path[..at], self.car, &path[at + own.len()..]));
            self.known.insert(key, new.clone());
            return new;
        }
        if self.target.contains(path) {
            self.known.insert(key, None);
            return None;
        }
        if let Some(new) = self.target.same_name(path) {
            moved.found += 1;
            self.known.insert(key, Some(new.clone()));
            return Some(new);
        }
        let Some(mut data) = self.sources.iter().find_map(|s| s.read(path)) else {
            moved.missing.push(path.to_owned());
            self.known.insert(key, None);
            return None;
        };
        // A material is useless without its shader, and shaders cannot be converted.
        let shader = if key.ends_with(".materialbin") { OwnedBundle::parse(&data).ok().and_then(|m| shader_path(&m)) } else { None };
        if let Some(shader) = shader.filter(|s| !self.target.contains(s) && self.target.same_name(s).is_none()) {
            if let Some(new) = self.target.similar_material(path) {
                moved.replaced.push((path.to_owned(), new.clone()));
                self.known.insert(key, Some(new.clone()));
                return Some(new);
            }
            moved.missing.push(shader);
        }
        let name = file_name(path);
        let (stem, end) = name.rsplit_once('.').unwrap_or((name, ""));
        let taken = |n: &str| self.files.keys().any(|k| k.eq_ignore_ascii_case(n));
        let name = (1..).map(|i| if i == 1 { name.to_owned() } else { format!("{stem}_{i}.{end}") }).find(|n| !taken(n)).unwrap_or_default();
        let new = format!("Game:\\media\\cars\\{}\\converted\\{name}", self.car);
        self.known.insert(key, Some(new.clone()));
        self.files.insert(name.clone(), Vec::new());
        moved.copied += 1;
        // A copied material brings its textures along.
        if end.eq_ignore_ascii_case("materialbin")
            && depth < 8
            && let Ok(mut material) = OwnedBundle::parse(&data)
            && change_paths(&mut material, &mut |p| self.resolve(p, moved, depth + 1)) == Ok(true)
            && let Ok(new) = material.write()
        {
            data = new;
        }
        self.files.insert(name, data);
        Some(new)
    }

    /// Points the materials of a model to files the target game has.
    pub fn paths(&mut self, bundle: &mut OwnedBundle) -> Result<Moved> {
        let mut moved = Moved::default();
        change_paths(bundle, &mut |p| self.resolve(p, &mut moved, 0))?;
        Ok(moved)
    }

    fn inputs(&mut self, path: &str) -> Option<u32> {
        let key = normal(path);
        if let Some(known) = self.inputs.get(&key) {
            return *known;
        }
        let find = || {
            let material = match self.files.iter().find(|f| key.ends_with(&format!("\\converted\\{}", f.0.to_lowercase()))) {
                Some((_, data)) => OwnedBundle::parse(data).ok()?,
                None => OwnedBundle::parse(&self.target.read(path)?).ok()?,
            };
            shader_inputs(&OwnedBundle::parse(&self.target.read(&shader_path(&material)?)?).ok()?)
        };
        let found = find();
        self.inputs.insert(key, found);
        found
    }

    /// Vertex data every layout of the model needs for the shaders of the target game, and materials without an answer
    pub fn requirements(&mut self, bundle: &OwnedBundle) -> (Requirements, Vec<String>) {
        let (mut needed, mut unknown) = (Requirements::new(), Vec::new());
        let mut materials = HashMap::new();
        for blob in bundle.blobs.iter().filter(|b| b.tag == tag::MATERIAL_INSTANCE) {
            if let (Some(id), Ok(inner)) = (blob.id(), OwnedBundle::parse(&blob.data))
                && let Some(path) = base_path(&inner)
            {
                materials.insert(id as i32, path);
            }
        }
        for mesh in bundle.blobs.iter().filter(|b| b.tag == tag::MESH).filter_map(|b| Mesh::read(b).ok()) {
            let Some(path) = materials.get(&i32::from(mesh.material())) else { continue };
            match self.inputs(path) {
                Some(bits) => *needed.entry(mesh.layout).or_default() |= bits,
                None if !unknown.contains(path) => unknown.push(path.clone()),
                None => {}
            }
        }
        (needed, unknown)
    }
}

/// Converts a model and adds the vertex data that the target's shaders need. Falls back to the plain conversion.
pub fn fit_modelbin(bundle: &mut OwnedBundle, game: Game, needed: &Requirements) -> Result<Vec<String>> {
    let mut copy = bundle.clone();
    match convert::modelbin_with(&mut copy, game, needed) {
        Ok(log) => {
            *bundle = copy;
            Ok(log)
        }
        Err(e) => {
            let mut log = convert::modelbin(bundle, game)?;
            log.push(format!("Warning: the vertex data was not extended: {e}"));
            Ok(log)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        builder::library_material,
        bundle::{OwnedBlob, OwnedMetadata},
        mesh::Layout,
        params::Parameter,
        zip_write,
    };

    fn text(s: &str) -> Vec<u8> {
        codec::write(&mut s.to_owned(), |c, s| c.string7(s)).unwrap()
    }
    fn blob(tag: u32, version: (u8, u8), data: Vec<u8>, metadata: Vec<OwnedMetadata>) -> OwnedBlob {
        OwnedBlob { tag, version, metadata, data }
    }
    fn file(blobs: Vec<OwnedBlob>) -> Vec<u8> {
        OwnedBundle { version: (1, 1), blobs }.write().unwrap()
    }
    fn zip(folder: &Path, path: &str, files: &[(&str, Vec<u8>)]) {
        let parts = folder.join("parts");
        std::fs::create_dir_all(&parts).unwrap();
        let list = files.iter().enumerate().map(|(i, f)| {
            std::fs::write(parts.join(i.to_string()), &f.1).unwrap();
            (parts.join(i.to_string()), f.0.to_owned())
        });
        let list: Vec<_> = list.collect();
        let path = folder.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        zip_write::create(&path, &list).unwrap();
    }

    #[test]
    fn a_material_without_its_shader_is_replaced() {
        let files = ["paint/carpaint_metallic.materialbin", "glass/glass_window_tint.materialbin", "a/shader.shaderbin"];
        let index = Index::new("/none".into(), vec!["Media/materials.zip".into()], files.iter().map(|f| (0, f.to_string())).collect());
        let find = |name: &str| index.similar_material(&format!("Game:\\Media\\materials\\{name}.materialbin"));
        assert!(find("glass\\glass_window_dark").unwrap().ends_with("glass_window_tint.materialbin"));
        assert!(find("paint\\carpaint_metallic_02").unwrap().ends_with("carpaint_metallic.materialbin"));
        assert_eq!(find("leather\\seat_stitch"), None);
    }

    #[test]
    fn missing_materials_are_copied_and_layouts_fit_the_shader() {
        let base = std::env::temp_dir().join(format!("forzacreator-assets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (old, new) = (base.join("old"), base.join("new"));
        // The shader reads all five texture channels, three tangents and the color.
        let bits: Vec<u8> = [1u32, 1, 7, 0x4FF].iter().flat_map(|v| v.to_le_bytes()).collect();
        let inputs = OwnedMetadata { tag: tag::META_SHADER_INPUTS, version: 3, data: bits };
        let shader = file(vec![blob(tag::LIGHT_SCENARIO, (1, 0), vec![], vec![inputs])]);
        let mut list = Parameters::empty_blob();
        let texture = Value::Texture { path: "Game:\\Media\\cars\\_library\\textures\\Old.swatchbin".into(), hash: 3 };
        Parameters { list: vec![Parameter { version: (2, 0), hash: 1, value: texture, ..Default::default() }], trailing: vec![0; 12] }.write(&mut list).unwrap();
        let material = file(vec![blob(tag::MATERIAL_SHADER, (1, 0), text("Game:\\Media\\Shaders\\car.shaderbin"), vec![]), list]);
        zip(&old, "Media/cars/_library/materials.zip", &[("paint/Only_Old.materialbin", material.clone()), ("trim/both.materialbin", material.clone())]);
        zip(&old, "Media/cars/_library/textures.zip", &[("Old.swatchbin", vec![1, 2, 3])]);
        zip(&new, "media/cars/_library/Materials.zip", &[("other/Both.materialbin", material)]);
        zip(&new, "media/shaders.zip", &[("car.shaderbin", shader)]);

        let index = Index::build(&new, &mut |_| true).unwrap();
        index.save(&base.join("list/new.txt")).unwrap();
        assert!(Index::load(&base.join("list/new.txt"), &old).is_err());
        let index = Index::load(&base.join("list/new.txt"), &new).unwrap();
        assert_eq!(index.len(), 2);
        assert!(index.contains("game:/MEDIA/cars/_library/materials/other/both.materialbin"));
        assert!(Index::build(&new, &mut |_| false).is_err());

        let mut fitter = Fitter::new(index, vec![Index::build(&old, &mut |_| true).unwrap()], "ABC_Car".into());
        let mut model = OwnedBundle::parse(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/ref_fh4.modelbin")).unwrap()).unwrap();
        let paths = ["Game:\\Media\\cars\\_library\\materials\\paint\\Only_Old.materialbin", "Game:\\Media\\cars\\_library\\materials\\trim\\both.materialbin", "Game:\\Media\\cars\\_library\\materials\\none.materialbin"];
        let at: Vec<usize> = (0..model.blobs.len()).filter(|i| model.blobs[*i].tag == tag::MATERIAL_INSTANCE).collect();
        let ids: Vec<_> = at.iter().map(|i| model.blobs[*i].metadata.clone()).collect();
        for (n, i) in at.iter().enumerate() {
            model.blobs[*i] = library_material("m", Some(paths[n % 3])).unwrap();
            model.blobs[*i].metadata = ids[n].clone();
        }
        for path in paths.iter().skip(at.len()) {
            model.blobs.push(library_material("extra", Some(path)).unwrap());
        }
        let moved = fitter.paths(&mut model).unwrap();
        assert_eq!((moved.found, moved.copied, moved.missing), (1, 2, vec![paths[2].to_owned()]));
        assert_eq!(fitter.files["Old.swatchbin"], [1, 2, 3]);
        let copied = OwnedBundle::parse(&fitter.files["Only_Old.materialbin"]).unwrap();
        let list = Parameters::read(copied.first(tag::MATERIAL_PARAMETERS).unwrap()).unwrap();
        assert!(matches!(&list.list[0].value, Value::Texture { path, .. } if path == "Game:\\media\\cars\\ABC_Car\\converted\\Old.swatchbin"));

        let (needed, _) = fitter.requirements(&model);
        assert!(needed.values().any(|b| *b == 0x4FF), "{needed:?}");
        fit_modelbin(&mut model, Game::Fh5, &needed).unwrap();
        crate::model::parse(&model.write().unwrap()).unwrap();
        for (layout, bits) in needed {
            let blob = model.blobs.iter().filter(|b| b.tag == tag::VERTEX_LAYOUT).find(|b| b.id() == Some(layout as u32)).unwrap();
            assert_eq!(Layout::read(blob).unwrap().flags & bits, bits);
        }
        std::fs::remove_dir_all(base).unwrap();
    }
}
