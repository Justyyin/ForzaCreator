//! Loading outside the window thread: the scene and all textures its surfaces need.

use torqsmith_formats::{
    Result,
    material::Look,
    scene::Scene,
    texture::Image,
};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

const MAX_TEXTURE: u32 = 2048;

pub struct Loaded {
    pub scene: Scene,
    /// Look of each mesh, by model and mesh index.
    pub looks: Vec<Vec<Look>>,
    /// Diffuse textures by lower-case path, each with its smaller mip levels.
    pub textures: HashMap<String, Vec<Image>>,
    pub warnings: Vec<String>,
    /// Textures of the game that a picture of the user stands in for
    pub own: HashSet<String>,
    /// Baked shadows by model and mesh. They lie on the third texture layout.
    pub shade: HashMap<(usize, usize), String>,
    /// Shows the parts as they are after a crash.
    pub damaged: bool,
}

pub fn load(path: &Path, progress: &(dyn Fn(String) + Sync)) -> Result<Loaded> {
    load_with(path, None, progress)
}

/// `game` is the folder of the game, for models and textures all cars share.
pub fn load_with(path: &Path, game: Option<&Path>, progress: &(dyn Fn(String) + Sync)) -> Result<Loaded> {
    if ["glb", "gltf"].iter().any(|e| crate::kit::has_extension(path, e)) {
        return crate::gta6::load_gltf(path).map_err(torqsmith_formats::Error);
    }
    if ["dff", "col"].iter().any(|e| crate::kit::has_extension(path, e)) {
        return crate::studio::sa::load(path).map_err(torqsmith_formats::Error);
    }
    if ["yft", "ydr", "ydd"].iter().any(|e| crate::kit::has_extension(path, e)) {
        return crate::studio::v::load(path).map_err(torqsmith_formats::Error);
    }
    if ["wft", "wdr", "wdd"].iter().any(|e| crate::kit::has_extension(path, e)) {
        return crate::studio::iv::load(path).map_err(torqsmith_formats::Error);
    }
    if crate::studio::other::ENDS.iter().any(|e| crate::kit::has_extension(path, e)) {
        return crate::studio::other::load(path).map_err(torqsmith_formats::Error);
    }
    if crate::kit::has_extension(path, "kn5") {
        return crate::studio::ac::load(path).map_err(torqsmith_formats::Error);
    }
    let mut scene = Scene::open(path, &|text| progress(text.to_owned()))?;
    scene.add_tires(game);
    scene.use_game(game);
    let looks: Vec<Vec<Look>> = scene
        .models
        .iter()
        .enumerate()
        .map(|(i, m)| m.model.meshes.iter().map(|mesh| scene.look(i, mesh)).collect())
        .collect();

    let mut shade = HashMap::new();
    for (i, model) in scene.models.iter().enumerate() {
        if let Some(texture) = shade_of(&scene, &model.path) {
            let meshes = model.model.meshes.iter().enumerate().filter(|(_, m)| spread_out(m));
            shade.extend(meshes.map(|(k, _)| ((i, k), texture.clone())));
        }
    }
    let mut wanted: Vec<String> =
        looks.iter().flatten().flat_map(|l| [l.diffuse_texture.as_ref()].into_iter().chain(l.maps.textures())).flatten().map(|t| t.to_lowercase()).collect();
    let colors: HashSet<String> = looks.iter().flatten().filter_map(|l| l.diffuse_texture.as_ref()).map(|t| t.to_lowercase()).collect();
    wanted.extend(shade.values().cloned());
    wanted.sort();
    wanted.dedup();
    // Shared textures live in the game's library and are normally not part of a car file.
    let total = wanted.len();
    let (mut own, mut replaced) = (HashMap::new(), HashMap::new());
    wanted.retain(|path| {
        let there = scene.has_texture(path);
        if there {
            return true;
        }
        // The choice of the user first, then the mod's own version of the picture.
        if let Some(image) = own_picture(&scene.title, path) {
            own.insert(path.clone(), limited(image, MAX_TEXTURE));
        } else if let Some(image) = other_version(&scene, path) {
            replaced.insert(path.clone(), limited(image, MAX_TEXTURE));
        }
        false
    });
    let total = total - own.len() - replaced.len();
    let mut warnings = scene.warnings.clone();
    if wanted.len() < total {
        warnings.push(format!("{} textures were not found; they belong to the game and are drawn from their description. Choose the folder of the game in the settings to see them", total - wanted.len()));
    }

    let next = AtomicUsize::new(0);
    let results = Mutex::new((HashMap::new(), warnings));
    let threads = std::thread::available_parallelism().map_or(4, usize::from).min(wanted.len());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(path) = wanted.get(next.fetch_add(1, Ordering::Relaxed)) {
                    progress(format!("Texture {}", torqsmith_formats::scene::file_name(path)));
                    let image = scene.load_texture(path).and_then(|t| t.decode()).map(|image| {
                        // Relief and gloss need less detail than colors.
                        limited(image, if colors.contains(path) { MAX_TEXTURE } else { MAX_TEXTURE / 2 })
                    });
                    let mut results = results.lock().expect("no panics while locked");
                    match image {
                        Ok(image) => {
                            results.0.insert(path.clone(), image);
                        }
                        Err(e) => results.1.push(e.to_string()),
                    }
                }
            });
        }
    });
    let (mut textures, warnings) = results.into_inner().expect("no panics while locked");
    let names = own.keys().cloned().collect();
    textures.extend(own);
    textures.extend(replaced);
    Ok(Loaded { scene, looks, textures, warnings, own: names, shade, damaged: false })
}

/// Converted models often have a third layout with all corners in one place, which shows nothing.
fn spread_out(mesh: &torqsmith_formats::model::Mesh) -> bool {
    use torqsmith_formats::glam::Vec2;
    let Some(layout) = mesh.uvs.get(2).filter(|uv| uv.len() == mesh.positions.len()) else { return false };
    let area: f32 = mesh.indices.as_chunks::<3>().0.iter().map(|t| {
        let [a, b, c] = t.map(|i| layout.get(i as usize).copied().unwrap_or(Vec2::ZERO));
        (b - a).perp_dot(c - a).abs()
    }).sum();
    area > 1e-3
}

/// The picture with the baked shadows of a model: the one the car names, or for a rim the one called like it.
fn shade_of(scene: &Scene, model: &str) -> Option<String> {
    if let Some(named) = scene.shade_of(model).filter(|t| scene.has_texture(t)) {
        return Some(named.to_lowercase());
    }
    let file = |path: &str| path.rsplit(['\\', '/']).next().unwrap_or(path).to_lowercase();
    let name = file(model);
    let start = format!("{}_ao", name.strip_suffix(".modelbin").filter(|n| n.contains("wheel"))?);
    scene.textures.iter().find(|t| file(t).starts_with(&start)).map(|t| t.to_lowercase())
}

/// Name of a texture without the mark that each export puts behind it
fn plain_name(path: &str) -> Option<String> {
    let name = path.rsplit(['\\', '/']).next()?.to_lowercase();
    let (name, mark) = name.strip_suffix(".swatchbin")?.rsplit_once('_')?;
    // "ya3wh2h" or a long identifier, but not "alpha" or "001"
    let is_mark = mark.len() >= 7 && mark.bytes().any(|b| b.is_ascii_digit());
    (is_mark && name.contains('_')).then(|| name.to_owned())
}

/// The same picture in the opened file, saved again by its author under another mark.
fn other_version(scene: &Scene, path: &str) -> Option<Image> {
    let wanted = plain_name(path)?;
    let found = scene.textures.iter().find(|t| plain_name(t).is_some_and(|n| n == wanted))?;
    scene.load_texture(&found.to_lowercase()).and_then(|t| t.decode()).ok()
}

/// Where a picture of the user for a texture of the game is kept. Every mod has its own.
pub fn own_file(title: &str, path: &str) -> PathBuf {
    let car: String = title.trim_end_matches(".zip").chars().map(|c| if c.is_alphanumeric() || "_- ".contains(c) { c } else { '_' }).collect();
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path).to_lowercase();
    let name = name.strip_suffix(".swatchbin").unwrap_or(&name);
    crate::store::folder().join("Logos").join(car).join(format!("{name}.png"))
}

fn own_picture(title: &str, path: &str) -> Option<Image> {
    let picture = image::open(own_file(title, path)).ok()?.into_rgba8();
    Some(Image { width: picture.width(), height: picture.height(), rgba: picture.into_raw() })
}

/// Reads a picture or texture file. As a mask, its transparency counts, or else its brightness.
pub fn read_logo(file: &Path, mask: bool) -> std::result::Result<Image, String> {
    let is = |e: &str| file.extension().is_some_and(|x| x.eq_ignore_ascii_case(e));
    let mut image = if is("swatchbin") || is("dds") {
        let data = std::fs::read(file).map_err(|e| e.to_string())?;
        torqsmith_formats::texture::Texture::parse(&data).and_then(|t| t.decode()).map_err(|e| e.to_string())?
    } else {
        let picture = image::open(file).map_err(|e| format!("{}: {e}", file.display()))?.into_rgba8();
        Image { width: picture.width(), height: picture.height(), rgba: picture.into_raw() }
    };
    if mask {
        let pixels = image.rgba.as_chunks_mut::<4>().0;
        let see_through = pixels.iter().any(|p| p[3] < 250);
        for p in pixels {
            let value = if see_through { p[3] } else { ((u32::from(p[0]) * 3 + u32::from(p[1]) * 6 + u32::from(p[2])) / 10) as u8 };
            *p = [value, value, value, 255];
        }
    }
    Ok(image)
}

/// All levels down to 1 x 1, starting at a size every graphics card can handle.
pub fn mip_chain(image: Image) -> Vec<Image> {
    limited(image, MAX_TEXTURE)
}

pub fn limited(mut image: Image, side: u32) -> Vec<Image> {
    while image.width > side || image.height > side {
        image = half_size(&image);
    }
    let mut levels = vec![image];
    while let Some(last) = levels.last().filter(|l| l.width > 1 || l.height > 1) {
        levels.push(half_size(last));
    }
    levels
}

pub fn half_size(image: &Image) -> Image {
    let (width, height) = ((image.width / 2).max(1), (image.height / 2).max(1));
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    let at = |x: u32, y: u32, c: usize| {
        let (x, y) = (x.min(image.width - 1), y.min(image.height - 1));
        image.rgba[((y * image.width + x) * 4) as usize + c] as u32
    };
    for y in 0..height {
        for x in 0..width {
            for c in 0..4 {
                let (x, y) = (x * 2, y * 2);
                rgba.push(((at(x, y, c) + at(x + 1, y, c) + at(x, y + 1, c) + at(x + 1, y + 1, c) + 2) / 4) as u8);
            }
        }
    }
    Image { width, height, rgba }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_of_exports_are_ignored() {
        let name = |p| plain_name(p);
        assert_eq!(name("Game:\\x\\POR_Emblem_001_BaseColorAlpha_ya3wh2h.swatchbin"), Some("por_emblem_001_basecoloralpha".into()));
        assert_eq!(name("a/por_emblem_001_basecoloralpha_0f543ec9-c577-4b2b.swatchbin"), Some("por_emblem_001_basecoloralpha".into()));
        assert_eq!(name("a/por_emblem_basecoloralpha.swatchbin"), None);
        assert_ne!(own_file("A.zip", "x/logo.swatchbin"), own_file("B.zip", "x/logo.swatchbin"));
    }

    #[test]
    fn mip_chain_ends_at_one_pixel() {
        let image = Image { width: 5, height: 2, rgba: [10, 20, 30, 40].repeat(10) };
        let sizes: Vec<_> = mip_chain(image).iter().map(|l| (l.width, l.height, l.rgba.len(), l.rgba[2])).collect();
        assert_eq!(sizes, [(5, 2, 40, 30), (2, 1, 8, 30), (1, 1, 4, 30)]);
    }
}
