//! Pictures of the user. The games only know shapes, so for them a picture is built again from squares.

use crate::{Error, Kind, Layer, Project, Result, Transform, err, image as squares, logos::Picture};
use std::{collections::BTreeMap, sync::Arc};

/// Logos of the games have smaller numbers.
pub const FIRST: u32 = 0x0100_0000;
/// Longer side in pixels; a side of the car is drawn with 2048
const LARGEST: u32 = 1024;
const DETAILS: [u32; 12] = [160, 144, 128, 112, 96, 80, 64, 52, 40, 32, 24, 16];

#[derive(Debug, Clone)]
pub struct Own {
    /// PNG
    pub file: Arc<Vec<u8>>,
    pub picture: Arc<Picture>,
    /// Colors and most layers in the game
    pub colors: usize,
    pub most: usize,
}

impl PartialEq for Own {
    fn eq(&self, other: &Self) -> bool {
        (self.colors, self.most) == (other.colors, other.most) && (Arc::ptr_eq(&self.file, &other.file) || self.file == other.file)
    }
}

pub type Pictures = BTreeMap<u32, Own>;

/// What the game will show
pub struct Built {
    pub layers: Vec<Layer>,
    pub picture: Picture,
}

impl Own {
    pub fn new(picture: image::DynamicImage) -> Result<Self> {
        let small = if picture.width().max(picture.height()) > LARGEST { picture.resize(LARGEST, LARGEST, image::imageops::FilterType::Triangle) } else { picture };
        let rgba = small.into_rgba8();
        if rgba.pixels().all(|p| p[3] == 0) {
            return err("The picture is completely transparent");
        }
        let mut file = std::io::Cursor::new(Vec::new());
        rgba.write_to(&mut file, image::ImageFormat::Png).map_err(|e| Error(e.to_string()))?;
        Ok(Self::with(file.into_inner(), rgba))
    }

    fn with(file: Vec<u8>, rgba: image::RgbaImage) -> Self {
        let size = [rgba.width() as usize, rgba.height() as usize];
        Self { file: Arc::new(file), picture: Arc::new(Picture { size, rgba: rgba.into_raw() }), colors: 16, most: 900 }
    }

    /// Reads a stored PNG.
    pub fn read(file: Vec<u8>) -> Result<Self> {
        let rgba = image::load_from_memory_with_format(&file, image::ImageFormat::Png).map_err(|e| Error(e.to_string()))?.into_rgba8();
        Ok(Self::with(file, rgba))
    }

    /// The finest version that stays below the wanted number of layers
    pub fn build(&self) -> Result<Built> {
        let [w, h] = self.picture.size;
        let full = image::RgbaImage::from_raw(w as u32, h as u32, self.picture.rgba.clone()).ok_or_else(|| Error("The picture is damaged".into()))?;
        let width = self.picture.half()[0] * 2.0;
        let mut last = None;
        for detail in DETAILS {
            let scale = f64::from(detail) / w.max(h) as f64;
            let size = [w, h].map(|v| ((v as f64 * scale).round() as u32).max(1));
            let small = image::imageops::resize(&full, size[0], size[1], image::imageops::FilterType::Triangle);
            // The colors come from a smaller version, that is much faster.
            let layers = squares::trace(small.as_raw(), size[0] as usize, self.colors, width)?;
            let fits = layers.len() <= self.most;
            last = Some((layers, size));
            if fits {
                break;
            }
        }
        let (mut layers, size) = last.ok_or_else(|| Error("The picture is empty".into()))?;
        let cell = width / f64::from(size[0]);
        let picture = drawn(&layers, size.map(|s| s as usize), cell);
        for layer in &mut layers {
            // A little larger, so nothing shines through between two squares
            layer.transform.scale += cell * 0.05 / 128.0;
        }
        Ok(Built { layers, picture })
    }
}

fn drawn(layers: &[Layer], size: [usize; 2], cell: f64) -> Picture {
    const ZOOM: usize = 6;
    let whole = size.map(|s| s * ZOOM);
    let mut rgba = vec![0; whole[0] * whole[1] * 4];
    for layer in layers {
        let Kind::Shape { color, .. } = layer.kind else { continue };
        let (at, half) = (layer.transform.position / cell, layer.transform.scale * 64.0 / cell);
        let left = ((at.x - half.x + size[0] as f64 / 2.0).round() as usize) * ZOOM;
        let top = ((size[1] as f64 / 2.0 - at.y - half.y).round() as usize) * ZOOM;
        let (w, h) = ((half.x * 2.0).round() as usize * ZOOM, (half.y * 2.0).round() as usize * ZOOM);
        for y in top..(top + h).min(whole[1]) {
            for x in left..(left + w).min(whole[0]) {
                rgba[(y * whole[0] + x) * 4..][..4].copy_from_slice(&color);
            }
        }
    }
    Picture { size: whole, rgba }
}

/// Adds a picture and returns its number. The same one is only kept once.
pub fn insert(pictures: &mut Pictures, own: Own) -> u32 {
    let hash = own.file.iter().fold(0x811C_9DC5u32, |h, b| (h ^ u32::from(*b)).wrapping_mul(0x0100_0193));
    let mut id = FIRST | hash & 0x00FF_FFFF;
    while pictures.get(&id).is_some_and(|p| p.file != own.file) {
        id = FIRST | (id + 1) & 0x00FF_FFFF;
    }
    pictures.entry(id).or_insert(own);
    id
}

/// The layers a picture becomes in the game, in place of its layer
pub fn shapes(layer: &Layer, built: &Built) -> Layer {
    let Kind::Shape { color, mask, .. } = layer.kind else { return layer.clone() };
    let children = built.layers.iter().cloned().map(|mut l| {
        if let Kind::Shape { color: c, mask: m, .. } = &mut l.kind {
            (c[3], *m) = (color[3], mask);
        }
        l
    });
    Layer { visible: layer.visible, locked: layer.locked, transform: layer.transform, ..Layer::group(&layer.name, children.collect()) }
}

/// The project as the games can read it: all pictures of the user became shapes.
pub fn for_game(project: &Project) -> Result<Project> {
    fn change(layer: &Layer, pictures: &Pictures, built: &mut BTreeMap<u32, Built>) -> Result<Layer> {
        Ok(match &layer.kind {
            Kind::Group(children) => Layer { kind: Kind::Group(children.iter().map(|c| change(c, pictures, built)).collect::<Result<_>>()?), ..layer.clone() },
            Kind::Shape { logo: Some(id), .. } if *id >= FIRST => {
                if !built.contains_key(id) {
                    let Some(own) = pictures.get(id) else { return err(format!("The picture of the layer \"{}\" is missing", layer.name)) };
                    built.insert(*id, own.build()?);
                }
                shapes(layer, &built[id])
            }
            _ => layer.clone(),
        })
    }
    let mut new = project.clone();
    new.root = change(&project.root, &project.pictures, &mut BTreeMap::new())?;
    Ok(new)
}

/// Placement in which the longer side of a picture has a length
pub fn placed(position: glam::DVec2, length: f64) -> Transform {
    Transform { position, scale: glam::DVec2::splat(length / 128.0), ..Transform::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec2;

    fn sample() -> Own {
        let picture = image::RgbaImage::from_fn(200, 100, |x, y| if (x / 50 + y / 50) % 2 == 0 { image::Rgba([240, 20, 10, 255]) } else { image::Rgba([0, 0, 0, 0]) });
        Own::new(picture.into()).unwrap()
    }

    #[test]
    fn pictures_stay_in_the_project_and_become_shapes() {
        let mut project = Project::default();
        let id = insert(&mut project.pictures, sample());
        assert_eq!(insert(&mut project.pictures, sample()), id);
        let mut layer = Layer::shape(0, [255, 255, 255, 128]);
        layer.kind = Kind::Shape { shape: 0, logo: Some(id), color: [255, 255, 255, 128], mask: false };
        layer.transform = placed(DVec2::new(30.0, 40.0), 256.0);
        project.root = Layer::group("Project", vec![layer]);
        let again = crate::project::read(&crate::project::write(&project).unwrap()).unwrap();
        assert_eq!(again.pictures, project.pictures);

        let game = for_game(&again).unwrap();
        let squares = game.root.children()[0].children();
        assert!(!squares.is_empty() && squares.len() < 40, "{}", squares.len());
        let Kind::Shape { color, logo: None, .. } = squares[0].kind else { panic!() };
        assert!(color[0] > 230 && color[3] == 128);
        let back = crate::game::read(&crate::game::write(&game).unwrap(), None).unwrap();
        assert_eq!(back.root.count(), squares.len());
        project.pictures.clear();
        assert!(for_game(&project).is_err());
        // The layer of the picture itself is nothing a game could read.
        assert!(crate::game::write(&project).is_err());
    }

    #[test]
    fn detail_follows_the_number_of_layers() {
        let noise = image::RgbaImage::from_fn(300, 300, |x, y| image::Rgba([(x * 7 % 256) as u8, (y * 13 % 256) as u8, (x * y % 256) as u8, 255]));
        let mut own = Own::new(noise.into()).unwrap();
        own.most = 700;
        let built = own.build().unwrap();
        assert!(built.layers.len() <= 700 && built.layers.len() > 100, "{}", built.layers.len());
        assert!(built.picture.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    }
}
