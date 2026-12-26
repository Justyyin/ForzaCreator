//! The rims in the game folder, finished packages and the way back.

use super::{
    Part, ENGRAVING, LOGO, BADGE2, CENTER_CAP,
    ao,
    build::{self, Choices, Finish, FINISHES, Overrides},
    decal::{self, Decal, Relief},
};
use crate::{
    Error, Result, bundle::{OwnedBlob, OwnedBundle, tag}, codec::Guid, err, params::{Parameters, Value}, texture::{Image, Texture}, texture_write, zip::Archive, zip_write,
};
use glam::Vec4;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
};

#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    pub name: String,
    pub maker: String,
    pub path: PathBuf,
}

/// Folder with the rims inside the game folder.
pub fn folder(game: &Path) -> Option<PathBuf> {
    // Linux tells upper from lower case, the game's files do not care.
    let mut path = game.to_owned();
    for part in ["media", "cars", "_library", "scene", "wheels"] {
        let exact = path.join(part);
        path = if exact.is_dir() {
            exact
        } else {
            let entries = std::fs::read_dir(&path).ok()?.flatten();
            entries.map(|e| e.path()).find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(part)))?
        };
    }
    path.is_dir().then_some(path)
}

pub fn scan(folder: &Path) -> Vec<Info> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path());
    let mut list: Vec<Info> = entries
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")))
        .map(|path| {
            let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            Info { maker: name.split('_').next().unwrap_or_default().into(), name, path }
        })
        .collect();
    list.sort_by_key(|i| i.name.to_lowercase());
    list
}

/// Names of all rims of Forza Horizon 6, to look through without the game. The models are only in the game.
pub fn names() -> impl Iterator<Item = &'static str> {
    include_str!("../data/rims_fh6.txt").lines().filter(|l| !l.is_empty())
}

/// A rim as the game ships it.
pub struct Stock {
    pub info: Info,
    pub bundle: OwnedBundle,
    pub modelbin: Vec<u8>,
    modelbin_entry: String,
    /// Name in the archive and content
    ao: Option<(String, Vec<u8>)>,
}

impl Stock {
    pub fn load(info: &Info) -> Result<Self> {
        let archive = Archive::open(&info.path)?;
        let find = |ends: &str| archive.entries.iter().find(|e| e.name.to_lowercase().ends_with(ends));
        let Some(entry) = find("wheellf.modelbin").or_else(|| find(".modelbin")) else {
            return err(format!("{} has no modelbin", info.name));
        };
        let modelbin = archive.extract(entry)?;
        let bundle = OwnedBundle::parse(&modelbin)?;
        let ao = archive.entries.iter().find(|e| is_ao(&e.name));
        let ao = ao.map(|e| archive.extract(e).map(|data| (e.name.clone(), data))).transpose()?;
        Ok(Self { info: info.clone(), bundle, modelbin, modelbin_entry: entry.name.clone(), ao })
    }
}

/// Everything the user can choose for one rim.
#[derive(Clone)]
pub struct Settings {
    pub keep_uvs: bool,
    pub lods: [bool; 4],
    pub motion_blur: bool,
    /// Rays for each point of the shadows; none without shadows
    pub ao_samples: Option<usize>,
    /// Own shadow picture, 512 x 512 grey values
    pub own_ao: Option<Arc<Vec<u8>>>,
    pub body: Finish,
    pub hardware: Finish,
    /// Materials from files, by slot
    pub materials: Overrides,
    pub logo: Decal,
    pub engraving: Decal,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            keep_uvs: true,
            lods: [true; 4],
            motion_blur: true,
            ao_samples: Some(48),
            own_ao: None,
            body: Finish::Stock,
            hardware: Finish::Stock,
            materials: Overrides::new(),
            logo: Decal::logo(),
            engraving: Decal::engraving(),
        }
    }
}

/// Adds the patches for logo and engraving; the texts tell about ones without a surface.
pub fn with_patches(parts: &[Part], settings: &Settings) -> (Vec<Part>, Vec<String>) {
    let (mut all, mut notes) = (parts.to_vec(), Vec::new());
    for (decal, zone) in [(&settings.logo, LOGO), (&settings.engraving, ENGRAVING)] {
        if decal.picture.is_none() {
            continue;
        }
        match decal::patch(parts, decal, zone) {
            Some(patch) => all.push(patch),
            None => notes.push(format!("The {zone} does not lie on a surface. Move it onto the face, or pick another zone.")),
        }
    }
    (all, notes)
}

#[derive(Debug)]
pub struct Package {
    pub vertices: usize,
    pub notes: Vec<String>,
}

fn limited(picture: &Image) -> Image {
    let mut out = Image { width: picture.width, height: picture.height, rgba: picture.rgba.clone() };
    while out.width.max(out.height) > 1024 {
        out = texture_write::half_size(&out);
    }
    out
}

fn swatch(picture: &Image, format: u32) -> Result<Vec<u8>> {
    texture_write::swatchbin(&texture_write::encode(picture, format, false)?, Guid::random())
}

/// Converts a rim and writes it as a ZIP that takes the place of the stock one.
pub fn convert(
    parts: &[Part],
    target: &Stock,
    settings: &Settings,
    library: &[Info],
    output: &Path,
    progress: &(dyn Fn(f32) + Sync),
    cancel: &AtomicBool,
) -> Result<Package> {
    let mut notes = Vec::new();
    let others = || library.iter().filter(|i| i.name != target.info.name).take(120).filter_map(|i| Stock::load(i).ok());
    let mut own = Overrides::new();
    for (finish, body, group) in [(settings.body, true, "paintable zones"), (settings.hardware, false, "hardware zones")] {
        if finish == Finish::Stock {
            continue;
        }
        let found = build::finish_in(&target.bundle, finish).or_else(|| others().find_map(|s| build::finish_in(&s.bundle, finish)));
        match found {
            Some(blob) => own.extend(build::finish_zones(body).into_iter().map(|z| (z.to_owned(), blob.clone()))),
            None => {
                let name = FINISHES.iter().find(|f| f.0 == finish).map_or("", |f| f.1);
                notes.push(format!("The {} material was not found in the stock rims, so the {group} keep the stock material.", name.to_lowercase()));
            }
        }
    }
    own.extend(settings.materials.clone());
    progress(0.05);

    let slot = |name: &str| {
        let find = |b: &OwnedBundle| build::materials(b).into_iter().find(|m| m.0.eq_ignore_ascii_case(name)).map(|m| m.1);
        find(&target.bundle).or_else(|| others().find_map(|s| find(&s.bundle)))
    };
    let (mut files, mut cut_out): (Vec<(String, Vec<u8>)>, Vec<String>) = (Vec::new(), Vec::new());
    let rim = &target.info.name;
    let mut parts = parts.to_vec();
    let has = |parts: &[Part], zone: &str| parts.iter().any(|p| p.zone == zone);
    if let Some(picture) = settings.logo.picture.as_deref().filter(|_| has(&parts, LOGO)) {
        if let Some(base) = slot(CENTER_CAP) {
            let picture = limited(picture);
            let (color, normal) = (format!("Textures/Decal/{rim}_logo_color.swatchbin"), format!("Textures/Decal/{rim}_logo_normal.swatchbin"));
            files.push((color.clone(), swatch(&picture, 99)?));
            let mut normal_path = decal::FLAT_NORMAL.to_owned();
            if settings.logo.relief != Relief::None {
                let map = decal::normal_map(&decal::relief(&picture, settings.logo.relief), picture.width, picture.height, 6.0);
                files.push((normal.clone(), swatch(&map, 98)?));
                normal_path = decal::game_path(rim, &normal);
            }
            let light = settings.logo.light.clamp(0.0, 1.5);
            let textures = [(decal::COLOR_ALPHA, decal::game_path(rim, &color)), (decal::NORMAL, normal_path)];
            let floats = [(decal::ROUGHNESS_SHIFT, (0.5 - settings.logo.gloss.clamp(0.0, 1.0)) * 1.8)];
            let colors = [(decal::COLOR_TINT, Vec4::new(light, light, light, 1.0))];
            own.insert(LOGO.into(), decal::with_values(&base, &textures, &floats, &colors)?);
            cut_out.push(LOGO.into());
        } else {
            notes.push("No stock rim has a center cap material to base the logo on, so the logo was left out.".into());
            parts.retain(|p| p.zone != LOGO);
        }
    }
    if let Some(picture) = settings.engraving.picture.as_deref().filter(|_| has(&parts, ENGRAVING)) {
        if let Some(base) = slot(BADGE2) {
            let picture = limited(picture);
            let heights = decal::heights(&picture);
            let grey = heights.iter().flat_map(|h| { let v = (h * 255.0) as u8; [v, v, v, 255] }).collect();
            let mask = Image { width: picture.width, height: picture.height, rgba: grey };
            let deep: Vec<f32> = heights.iter().map(|h| 1.0 - h).collect();
            let (alpha, normal) = (format!("Textures/Decal/{rim}_engrave_alpha.swatchbin"), format!("Textures/Decal/{rim}_engrave_normal.swatchbin"));
            files.push((alpha.clone(), swatch(&mask, 98)?));
            files.push((normal.clone(), swatch(&decal::normal_map(&deep, picture.width, picture.height, 4.0), 98)?));
            let textures = [(decal::ALPHA, decal::game_path(rim, &alpha)), (decal::NORMAL, decal::game_path(rim, &normal))];
            own.insert(ENGRAVING.into(), decal::with_values(&base, &textures, &[], &[])?);
            cut_out.push(ENGRAVING.into());
        } else {
            notes.push("No stock rim has a badge material to base the engraving on, so the engraving was left out.".into());
            parts.retain(|p| p.zone != ENGRAVING);
        }
    }

    let choices = Choices {
        keep_uvs: settings.keep_uvs,
        lods: (0..4).filter(|l| settings.lods[*l as usize]).collect(),
        motion_blur: settings.motion_blur,
        materials: own,
        cut_out,
    };
    let built = build::build(&parts, &target.bundle, &choices)?;
    notes.extend(built.notes);
    progress(0.2);
    files.push((target.modelbin_entry.clone(), built.bundle.write()?));
    if let Some((name, stock)) = &target.ao {
        let picture = match (&settings.own_ao, settings.ao_samples) {
            (Some(own), _) => own.to_vec(),
            (None, None) => ao::flat(&built.meshes),
            (None, Some(samples)) => {
                let Some(picture) = ao::bake(&built.meshes, samples, &|p| progress(0.2 + p * 0.7), cancel) else {
                    return err("Cancelled");
                };
                picture
            }
        };
        files.push((name.clone(), ao_file(stock, picture)?));
    } else {
        notes.push("The target rim has no ambient occlusion texture, so none was written.".into());
    }
    progress(0.95);
    zip_write::rebuild(&target.info.path, output, &files)?;
    progress(1.0);
    Ok(Package { vertices: built.meshes.iter().map(|m| m.positions.len()).sum(), notes })
}

/// One grey channel with the identifier of the stock texture.
fn ao_file(stock: &[u8], picture: Vec<u8>) -> Result<Vec<u8>> {
    let old = Texture::parse(stock)?;
    let guid = old.details.as_ref().and_then(|d| Guid::parse(&d.guid)).ok_or(Error("The stock texture has no identifier".into()))?;
    let size = ao::SIZE as u32;
    let texture = Texture { width: size, height: size, mips: 1, cube: false, layers: 1, depth: 1, format: 61, details: old.details, data: picture };
    texture_write::swatchbin(&texture, guid)
}

/// Name of the rim a package was made for: its own files are named after it in the materials.
fn made_for(bundle: &OwnedBundle, package: &Path) -> String {
    let mut found: Vec<(String, usize)> = Vec::new();
    for (_, material) in build::materials(bundle) {
        for path in textures(&material).unwrap_or_default() {
            if let Some((rim, _)) = in_library(&path) {
                match found.iter_mut().find(|f| f.0.eq_ignore_ascii_case(rim)) {
                    Some(f) => f.1 += 1,
                    None => found.push((rim.to_owned(), 1)),
                }
            }
        }
    }
    found.into_iter().max_by_key(|f| f.1).map_or_else(|| package.file_stem().unwrap_or_default().to_string_lossy().into_owned(), |f| f.0)
}

/// Rim and file of a path in the folder of the rims
fn in_library(path: &str) -> Option<(&str, &str)> {
    const FOLDER: &str = "\\_library\\scene\\wheels\\";
    let start = path.to_ascii_lowercase().replace('/', "\\").find(FOLDER)? + FOLDER.len();
    let rest = path.get(start..)?;
    let end = rest.find(['\\', '/'])?;
    Some((&rest[..end], &rest[end + 1..]))
}

fn textures(material: &OwnedBlob) -> Result<Vec<String>> {
    let inner = OwnedBundle::parse(&material.data)?;
    let Some(blob) = inner.first(tag::MATERIAL_PARAMETERS) else { return Ok(Vec::new()) };
    let values = Parameters::read(blob)?.list.into_iter().map(|p| p.value);
    Ok(values.filter_map(|v| if let Value::Texture { path, .. } = v { Some(path) } else { None }).collect())
}

fn is_ao(name: &str) -> bool {
    let name = name.replace('\\', "/").to_lowercase();
    name.contains("/ao/") && name.ends_with(".swatchbin")
}

/// Writes a finished package again, so that it takes the place of another stock rim.
/// Returns the name of the rim it was made for.
pub fn move_to(package: &Path, target: &Stock, output: &Path) -> Result<String> {
    let made = Stock::load(&Info { name: String::new(), maker: String::new(), path: package.into() })?;
    let archive = Archive::open(package)?;
    let old = made_for(&made.bundle, package);
    let new = &target.info.name;
    if old.eq_ignore_ascii_case(new) {
        return err(format!("This package already replaces {new}"));
    }
    let same = |a: &str, b: &str| a.replace('\\', "/").eq_ignore_ascii_case(&b.replace('\\', "/"));
    let renamed = |entry: &str| {
        // The shadows go where the other rim has them; everything else keeps its place under the new name.
        if let Some((name, _)) = target.ao.as_ref().filter(|_| made.ao.as_ref().is_some_and(|a| same(&a.0, entry))) {
            return name.clone();
        }
        match entry.to_ascii_lowercase().find(&old.to_ascii_lowercase()) {
            Some(at) if entry.is_char_boundary(at) => format!("{}{new}{}", &entry[..at], &entry[at + old.len()..]),
            _ => entry.to_owned(),
        }
    };
    let mut bundle = made.bundle;
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for blob in bundle.blobs.iter_mut().filter(|b| b.tag == tag::MATERIAL_INSTANCE) {
        let mut inner = OwnedBundle::parse(&blob.data)?;
        let Some(values) = inner.first_mut(tag::MATERIAL_PARAMETERS) else { continue };
        let mut parameters = Parameters::read(values)?;
        let mut changed = false;
        for parameter in &mut parameters.list {
            let Value::Texture { hash, path } = &mut parameter.value else { continue };
            let Some((_, file)) = in_library(path).filter(|f| f.0.eq_ignore_ascii_case(&old)) else { continue };
            // Files the package does not bring along stay the ones of the first rim.
            let Some(entry) = archive.entries.iter().find(|e| same(&e.name, file)) else { continue };
            let name = renamed(&entry.name);
            *path = decal::game_path(new, &name);
            *hash = decal::path_hash(path);
            changed = true;
            if !is_ao(&entry.name) && !files.iter().any(|f| same(&f.0, &name)) {
                files.push((name, archive.extract(entry)?));
            }
        }
        if changed {
            parameters.write(values)?;
            blob.data = inner.write()?;
        }
    }
    files.push((target.modelbin_entry.clone(), bundle.write()?));
    if let Some((name, data)) = &made.ao {
        let identifier = target.ao.as_ref().and_then(|t| Texture::parse(&t.1).ok()?.details).and_then(|d| Guid::parse(&d.guid));
        let data = match identifier {
            Some(guid) => texture_write::swatchbin(&Texture::parse(data)?, guid)?,
            None => data.clone(),
        };
        files.push((renamed(name), data));
    }
    zip_write::rebuild(&target.info.path, output, &files)?;
    Ok(old)
}

/// The picture of a rim in the menu
pub fn menu_picture(sheet: &Archive, rim: &str) -> Option<Image> {
    let wanted = format!("Tire_Rims/Licensed_Rims/{rim}.swatchbin");
    let entry = sheet.entries.iter().find(|e| e.name.replace('\\', "/").eq_ignore_ascii_case(&wanted))?;
    Texture::parse(&sheet.extract(entry).ok()?).and_then(|t| t.decode()).ok()
}

// ---------------------------------------------------------------- installing

/// Copies of what was in the game before.
pub struct Backups(pub PathBuf);

impl Backups {
    fn path(&self, rim: &str, kind: &str) -> PathBuf {
        self.0.join(rim).join(format!("{kind}.zip"))
    }
    pub fn can_undo(&self, rim: &str) -> bool {
        ["previous", "original"].iter().any(|k| self.path(rim, k).is_file())
    }
    /// Puts a finished package into the game; the stock rim is kept forever, the last version until the next undo.
    pub fn install(&self, wheels: &Path, rim: &str, package: &Path) -> Result<()> {
        let target = wheels.join(format!("{rim}.zip"));
        std::fs::create_dir_all(self.0.join(rim))?;
        if target.is_file() {
            let original = self.path(rim, "original");
            let keep = if original.exists() { self.path(rim, "previous") } else { original };
            std::fs::copy(&target, keep)?;
        }
        copy_whole(package, &target)
    }
    pub fn undo(&self, wheels: &Path, rim: &str) -> Result<&'static str> {
        let target = wheels.join(format!("{rim}.zip"));
        let (previous, original) = (self.path(rim, "previous"), self.path(rim, "original"));
        if previous.is_file() {
            copy_whole(&previous, &target)?;
            std::fs::remove_file(previous)?;
            return Ok("the previous version");
        }
        if original.is_file() {
            copy_whole(&original, &target)?;
            return Ok("the stock rim");
        }
        err("There is no backup of this rim")
    }
}

/// Copies next to the target first, so the game never sees half a file.
fn copy_whole(from: &Path, to: &Path) -> Result<()> {
    let temporary = to.with_extension("zip.tmp");
    std::fs::copy(from, &temporary)?;
    std::fs::rename(&temporary, to)?;
    Ok(())
}

/// Pictures of the rims in the menu, in normal and high resolution, if the game folder has them.
pub fn menu_sheets(game: &Path) -> Vec<(PathBuf, u32)> {
    let places = [("media/UI/Textures/Data_Bound/Upgrade_Parts.zip", 200), ("media/UI/Textures/HiRes/Data_Bound/Upgrade_Parts.zip", 400)];
    places.iter().map(|(p, size)| (game.join(p), *size)).filter(|(p, _)| p.is_file()).collect()
}

/// Writes the menu picture of a rim into one sheet. `picture` has the size of the sheet.
pub fn set_menu_picture(sheet: &Path, rim: &str, picture: &Image) -> Result<()> {
    let archive = Archive::open(sheet)?;
    let wanted = format!("Tire_Rims/Licensed_Rims/{rim}.swatchbin");
    let entry = archive.entries.iter().find(|e| e.name.replace('\\', "/").eq_ignore_ascii_case(&wanted));
    let entry = entry.ok_or_else(|| Error(format!("The game has no menu picture for {rim}")))?;
    let old = Texture::parse(&archive.extract(entry)?)?;
    let guid = old.details.as_ref().and_then(|d| Guid::parse(&d.guid)).ok_or(Error("The menu picture has no identifier".into()))?;
    // The game expects colors that are already darkened by their transparency.
    let mut rgba = picture.rgba.clone();
    for p in rgba.as_chunks_mut::<4>().0 {
        let alpha = u16::from(p[3]);
        p[..3].iter_mut().for_each(|c| *c = (u16::from(*c) * alpha / 255) as u8);
    }
    let picture = Image { width: picture.width, height: picture.height, rgba };
    let mut texture = texture_write::encode(&picture, if old.format == 98 { 98 } else { 99 }, false)?;
    texture.details = old.details;
    let name = entry.name.clone();
    zip_write::replace(sheet, &name, &texture_write::swatchbin(&texture, guid)?)
}
