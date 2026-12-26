//! Pictures of the cars from the folder of the game or a folder of the user. They are only read and never copied.

use crate::kit::Job;
use eframe::egui;
use forzacreator_formats::{texture::Texture, zip::Archive};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

const PICTURES: [&str; 5] = ["png", "jpg", "jpeg", "webp", "bmp"];
const MOST_FILES: usize = 20_000;
const MOST_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
struct Place {
    file: PathBuf,
    entry: Option<String>,
    /// Lower is better
    rank: i32,
}

type Index = HashMap<String, Place>;
type Picture = Option<egui::ColorImage>;

#[derive(Default)]
pub struct Thumbnails {
    root: PathBuf,
    index: Option<Index>,
    indexing: Option<Job<Index>>,
    pictures: HashMap<String, Option<egui::TextureHandle>>,
    loading: Option<(String, Job<Picture>)>,
}

/// Number of the car or its model name, and how good the picture is.
fn key(name: &str) -> Option<(String, i32)> {
    let name = name.rsplit(['/', '\\']).next()?.to_lowercase();
    let (stem, extension) = name.rsplit_once('.')?;
    let native = extension == "swatchbin";
    if !native && !PICTURES.contains(&extension) {
        return None;
    }
    let number = |text: &str| text.parse::<u64>().ok().map(|n| n.to_string());
    let bare = stem.strip_prefix("thumbnail_").unwrap_or(stem);
    let (bare, small) = match bare.rsplit_once('_') {
        Some((front, "big")) => (front, 0),
        Some((front, "small")) => (front, 4),
        _ => (bare, 0),
    };
    if let Some(id) = number(bare) {
        return Some((id, small));
    }
    if native {
        return None;
    }
    // "1234_0123456789abcdefbm0_big" of the offline archive
    if let Some((id, rest)) = bare.split_once('_')
        && let Some(id) = number(id)
        && let Some((hash, model)) = rest.split_once("bm")
        && hash.len() == 16
        && hash.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Some((id, if model == "0" { 1 } else { 2 }));
    }
    // "NIS_Skyline_99"
    let mut parts = bare.split('_');
    let year = parts.next_back().is_some_and(|y| y.len() == 2 && y.bytes().all(|b| b.is_ascii_digit()));
    (year && parts.count() >= 2).then(|| (bare.to_owned(), 0))
}

fn is_archive(name: &str) -> bool {
    let name = name.to_lowercase();
    let number = name.strip_prefix("rc").and_then(|n| n.strip_suffix(".zip")).map(|n| n.trim_end_matches("hires"));
    name == "offlinethumbnails.zip" || number.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn add(index: &mut Index, name: &str, file: &Path, entry: Option<&str>) {
    let Some((key, mut rank)) = key(name) else { return };
    if entry.is_some() && name.to_lowercase().ends_with(".swatchbin") {
        let large = file.file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase().ends_with("hires"));
        rank -= if large { 2 } else { 1 };
    }
    if index.get(&key).is_none_or(|old| rank < old.rank) {
        index.insert(key, Place { file: file.into(), entry: entry.map(str::to_owned), rank });
    }
}

fn walk(folder: &Path, depth: usize, count: &mut usize, index: &mut Index) {
    let Ok(list) = std::fs::read_dir(folder) else { return };
    let mut list: Vec<_> = list.flatten().collect();
    list.sort_by_key(|e| e.file_name());
    for item in list {
        *count += 1;
        if *count > MOST_FILES {
            return;
        }
        let (name, path) = (item.file_name().to_string_lossy().into_owned(), item.path());
        match item.file_type() {
            Ok(t) if t.is_dir() && depth < 5 => walk(&path, depth + 1, count, index),
            Ok(t) if t.is_file() && is_archive(&name) => archive(&path, index),
            Ok(t) if t.is_file() => add(index, &name, &path, None),
            _ => {}
        }
    }
}

fn archive(path: &Path, index: &mut Index) {
    let Ok(archive) = Archive::open(path) else { return };
    for entry in archive.entries.iter().filter(|e| (1..=MOST_BYTES).contains(&(e.size as usize))) {
        add(index, &entry.name, path, Some(&entry.name));
    }
}

/// Photos the game took of the cars in the garage: a list of names, and files named after a GUID
fn photos(folder: &Path) -> Option<Index> {
    let list = std::fs::read(folder.join(".manifest")).ok().filter(|d| d.len() <= 2 * MOST_BYTES)?;
    let number = |at: usize| list.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let count = number(4).filter(|c| number(0) == Some(2) && *c <= MOST_FILES)?;
    let (mut index, mut at) = (Index::new(), 8);
    for _ in 0..count {
        let length = number(at).filter(|l| (1..=2048).contains(l))?;
        let name = std::str::from_utf8(list.get(at + 4..at + 4 + length)?).ok()?;
        let g = list.get(at + 4 + length..at + 20 + length)?;
        at += 20 + length;
        // The first three parts of a GUID are stored backwards.
        let order = [3, 2, 1, 0, 5, 4, 7, 6, 8, 9, 10, 11, 12, 13, 14, 15];
        let hex: String = order.iter().map(|i| format!("{:02x}", g[*i])).collect();
        let file = folder.join(format!("{}-{}-{}-{}-{}.webp", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]));
        index.insert(name.to_lowercase(), Place { file, entry: None, rank: 0 });
    }
    Some(index)
}

/// `chosen` is a folder of pictures or archives; the folder of a game is only searched where the pictures are.
fn collect(root: &Path, chosen: bool) -> Index {
    let mut index = Index::new();
    if chosen {
        walk(root, 0, &mut 0, &mut index);
        return index;
    }
    let locate = |path: &str| forzacreator_formats::assets::locate(root, path).filter(|f| f.1.is_none()).map(|f| f.0);
    for place in ["", "stripped\\", "media\\stripped\\", "content\\media\\stripped\\"] {
        if let Some(folder) = locate(&format!("{place}rc0.zip")).as_deref().and_then(Path::parent) {
            let files = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path());
            files.filter(|f| is_archive(&crate::kit::file_name(f))).for_each(|f| archive(&f, &mut index));
        }
    }
    for place in ["", "media\\", "content\\media\\"] {
        if let Some(file) = locate(&format!("{place}ui\\textures\\offlinethumbnails.zip")) {
            archive(&file, &mut index);
        }
    }
    index
}

fn load(place: &Place) -> Picture {
    let data = match &place.entry {
        Some(name) => {
            let archive = Archive::open(&place.file).ok()?;
            archive.extract(archive.find(name)?).ok()?
        }
        None => std::fs::read(&place.file).ok().filter(|d| d.len() <= MOST_BYTES)?,
    };
    let name = place.entry.clone().unwrap_or_else(|| crate::kit::file_name(&place.file));
    let picture = if name.to_lowercase().ends_with(".swatchbin") {
        let image = Texture::parse(&data).and_then(|t| t.decode()).ok()?;
        image::RgbaImage::from_raw(image.width, image.height, image.rgba)?
    } else {
        image::load_from_memory(&data).ok()?.to_rgba8()
    };
    let (w, h) = picture.dimensions();
    let scale = (640.0 / w.max(h) as f32).min(1.0);
    let size = [w, h].map(|v| ((v as f32 * scale) as u32).max(1));
    let small = image::imageops::thumbnail(&picture, size[0], size[1]);
    Some(egui::ColorImage::from_rgba_unmultiplied(size.map(|v| v as usize), &small))
}

impl Thumbnails {
    /// The picture of a car, as soon as it is read.
    pub fn get(&mut self, ctx: &egui::Context, folder: Option<(PathBuf, bool)>, id: i64, media: &str) -> Option<egui::TextureHandle> {
        let (root, chosen) = folder?;
        self.prepare(ctx, root, move |root| collect(root, chosen));
        // A picture named like the model comes from a mod and goes first.
        self.find(ctx, &[media.to_lowercase(), id.to_string()])
    }

    /// The photo the game took of a car in the garage. `folder` is its folder CacheThumbnails.
    pub fn photo(&mut self, ctx: &egui::Context, folder: &Path, reference: &str) -> Option<egui::TextureHandle> {
        let name = reference.get(..4).filter(|s| s.eq_ignore_ascii_case("CTN:")).map(|_| format!("{}_bigthumb.webp", reference[4..].to_lowercase()))?;
        self.prepare(ctx, folder.to_owned(), |root| photos(root).unwrap_or_default());
        self.find(ctx, &[name])
    }

    fn prepare(&mut self, ctx: &egui::Context, root: PathBuf, collect: impl FnOnce(&Path) -> Index + Send + 'static) {
        if self.root != root {
            *self = Self { root: root.clone(), ..Self::default() };
            self.indexing = Some(Job::start(ctx, move || collect(&root)));
        }
        if let Some(done) = self.indexing.as_ref().and_then(Job::poll) {
            (self.index, self.indexing) = (Some(done.unwrap_or_default()), None);
        }
    }

    fn find(&mut self, ctx: &egui::Context, names: &[String]) -> Option<egui::TextureHandle> {
        if let Some(done) = self.loading.as_ref().and_then(|l| l.1.poll())
            && let Some((key, _)) = self.loading.take()
        {
            if self.pictures.len() > 120 {
                self.pictures.clear();
            }
            let picture = done.ok().flatten().map(|p| ctx.load_texture(format!("car-{key}"), p, egui::TextureOptions::LINEAR));
            self.pictures.insert(key, picture);
        }
        let index = self.index.as_ref()?;
        let (key, place) = names.iter().find_map(|k| Some((k.clone(), index.get(k)?.clone())))?;
        if let Some(picture) = self.pictures.get(&key) {
            return picture.clone();
        }
        if self.loading.is_none() {
            self.loading = Some((key, Job::start(ctx, move || load(&place))));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_found_by_car() {
        let of = |n: &str| key(n).map(|k| k.0);
        assert_eq!(of("a/thumbnail_0385_big.swatchbin").as_deref(), Some("385"));
        assert_eq!(of("385.webp").as_deref(), Some("385"));
        assert_eq!(of("385_0123456789abcdefbm0_Big.webp").as_deref(), Some("385"));
        assert_eq!(of("NIS_Skyline_99.png").as_deref(), Some("nis_skyline_99"));
        for other in ["NIS_Skyline_99.swatchbin", "logo.png", "385.txt", "385_x.png"] {
            assert_eq!(of(other), None, "{other}");
        }
        assert!(is_archive("RC0.zip") && is_archive("RC12HiRes.zip") && !is_archive("RCx.zip") && !is_archive("cars.zip"));

        let folder = std::env::temp_dir().join(format!("forzacreator-thumbs-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("Media/UI/Textures")).unwrap();
        image::RgbaImage::from_pixel(1280, 720, image::Rgba([9, 8, 7, 255])).save(folder.join("385_big.png")).unwrap();
        let source = folder.join("385_big.png");
        let zip = folder.join("Media/UI/Textures/OfflineThumbnails.zip");
        forzacreator_formats::zip_write::create(&zip, &[(source, "0385_big.png".into())]).unwrap();
        let index = collect(&folder, false);
        assert_eq!(index["385"].entry.as_deref(), Some("0385_big.png"));
        assert_eq!(load(&index["385"]).unwrap().resolution(), [640, 360]);
        assert_eq!(collect(&folder, true)["385"].entry, None);
        // Photos of the garage
        let guid: Vec<u8> = (0..16).collect();
        image::RgbaImage::from_pixel(32, 18, image::Rgba([1, 2, 3, 255])).save(folder.join("03020100-0504-0706-0809-0a0b0c0d0e0f.webp")).unwrap();
        let name = b"12_ab_bigThumb.webp";
        let list = [&2u32.to_le_bytes()[..], &1u32.to_le_bytes(), &(name.len() as u32).to_le_bytes(), name, &guid, b"more"].concat();
        std::fs::write(folder.join(".manifest"), &list).unwrap();
        let index = photos(&folder).unwrap();
        assert_eq!(load(&index["12_ab_bigthumb.webp"]).unwrap().resolution(), [32, 18]);
        std::fs::write(folder.join(".manifest"), &list[..30]).unwrap();
        assert!(photos(&folder).is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
