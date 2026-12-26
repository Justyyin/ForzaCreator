//! Loading outside the window thread: the scene and all textures its surfaces need.

use forzacreator_formats::{
    Result,
    material::Look,
    scene::Scene,
    texture::Image,
};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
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
    /// Shows the parts as they are after a crash.
    pub damaged: bool,
}

pub fn load(path: &Path, progress: &(dyn Fn(String) + Sync)) -> Result<Loaded> {
    load_with(path, None, progress)
}

/// `game` is the folder of the game, for models and textures all cars share.
pub fn load_with(path: &Path, game: Option<&Path>, progress: &(dyn Fn(String) + Sync)) -> Result<Loaded> {
    let mut scene = Scene::open(path, &|text| progress(text.to_owned()))?;
    scene.add_tires(game);
    scene.use_game(game);
    let looks: Vec<Vec<Look>> = scene
        .models
        .iter()
        .enumerate()
        .map(|(i, m)| m.model.meshes.iter().map(|mesh| scene.look(i, mesh)).collect())
        .collect();

    let mut wanted: Vec<String> =
        looks.iter().flatten().flat_map(|l| [l.diffuse_texture.as_ref()].into_iter().chain(l.maps.textures())).flatten().map(|t| t.to_lowercase()).collect();
    let colors: HashSet<String> = looks.iter().flatten().filter_map(|l| l.diffuse_texture.as_ref()).map(|t| t.to_lowercase()).collect();
    wanted.sort();
    wanted.dedup();
    // Shared textures live in the game's library and are normally not part of a car file.
    let total = wanted.len();
    wanted.retain(|path| scene.has_texture(path));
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
                    progress(format!("Texture {}", forzacreator_formats::scene::file_name(path)));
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
    let (textures, warnings) = results.into_inner().expect("no panics while locked");
    Ok(Loaded { scene, looks, textures, warnings, damaged: false })
}

/// All levels down to 1 x 1, starting at a size every graphics card can handle.
pub fn mip_chain(image: Image) -> Vec<Image> {
    limited(image, MAX_TEXTURE)
}

fn limited(mut image: Image, side: u32) -> Vec<Image> {
    while image.width > side || image.height > side {
        image = half_size(&image);
    }
    let mut levels = vec![image];
    while let Some(last) = levels.last().filter(|l| l.width > 1 || l.height > 1) {
        levels.push(half_size(last));
    }
    levels
}

fn half_size(image: &Image) -> Image {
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
    fn mip_chain_ends_at_one_pixel() {
        let image = Image { width: 5, height: 2, rgba: [10, 20, 30, 40].repeat(10) };
        let sizes: Vec<_> = mip_chain(image).iter().map(|l| (l.width, l.height, l.rgba.len(), l.rgba[2])).collect();
        assert_eq!(sizes, [(5, 2, 40, 30), (2, 1, 8, 30), (1, 1, 4, 30)]);
    }
}
