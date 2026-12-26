//! Pictures of the logos the games offer. They belong to the games and come from the user's own copy of
//! Forza Livery Studio (assets/raster/decal_textures.bin); nothing of them is part of this program.

use crate::{Error, Result, err};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex},
};

#[derive(Debug, Clone)]
pub struct Picture {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
}

impl Picture {
    /// Half width and height as a layer: the longer side is as long as a shape
    pub fn half(&self) -> [f64; 2] {
        let most = self.size[0].max(self.size[1]).max(1) as f64;
        self.size.map(|s| 64.0 * s as f64 / most)
    }
    /// Color at a place between 0 and 1, from the top left
    pub fn at(&self, u: f64, v: f64) -> [u8; 4] {
        let pick = |t: f64, count: usize| ((t * count as f64) as usize).min(count - 1);
        let i = (pick(v, self.size[1]) * self.size[0] + pick(u, self.size[0])) * 4;
        self.rgba[i..i + 4].try_into().expect("four bytes")
    }
}

type Known = Arc<Mutex<HashMap<usize, Option<Arc<Picture>>>>>;

#[derive(Debug, Clone, Default)]
pub struct Logos {
    data: Arc<Vec<u8>>,
    entries: Vec<([usize; 2], std::ops::Range<usize>)>,
    games: HashMap<String, HashMap<u32, usize>>,
    packed: bool,
    known: Known,
}

impl Logos {
    /// Looks below the folder of Forza Livery Studio.
    pub fn load(folder: &Path) -> Result<Self> {
        let places = ["assets/raster", "raster", "../raster", ""];
        let file = places.iter().map(|p| folder.join(p).join("decal_textures.bin")).find(|p| p.is_file());
        let Some(file) = file else { return err("The folder holds no decal_textures.bin") };
        Self::parse(std::fs::read(file).map_err(|e| Error(e.to_string()))?)
    }

    pub fn parse(data: Vec<u8>) -> Result<Self> {
        let number = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().expect("four bytes")) as usize);
        let damaged = || Error("The file with the logos is damaged".into());
        let packed = data.starts_with(b"FLSRAST2");
        if !packed && !data.starts_with(b"FH6RAST1") {
            return err("This file holds no logos");
        }
        let (first, second) = (number(8).ok_or_else(damaged)?, number(12).ok_or_else(damaged)?);
        let (pictures, logos, record) = if packed { (first, second, 16) } else { (second, 0, 24) };
        let end = pictures.checked_mul(record).and_then(|n| n.checked_add(logos.checked_mul(16)? + 16)).filter(|e| *e <= data.len()).ok_or_else(damaged)?;
        let mut entries = Vec::new();
        let mut games: HashMap<String, HashMap<u32, usize>> = HashMap::new();
        for i in 0..pictures {
            let at = 16 + i * record + if packed { 0 } else { 4 };
            let v = [0, 4, 8, 12].map(|o| number(at + o).unwrap_or(0));
            let sound = v[0] > 0 && v[1] > 0 && v[0] < 16_384 && v[1] < 16_384 && v[2] >= end && v[2] + v[3] <= data.len();
            if !sound || !packed && v[3] != v[0] * v[1] * 4 {
                return Err(damaged());
            }
            entries.push(([v[0], v[1]], v[2]..v[2] + v[3]));
            if !packed {
                games.entry("FH6".into()).or_default().insert(number(at - 4).unwrap_or(0) as u32, i);
            }
        }
        for i in 0..logos {
            let at = 16 + pictures * record + i * 16;
            let game = String::from_utf8_lossy(&data[at..at + 8]).trim_end_matches('\0').to_owned();
            let picture = number(at + 12).filter(|p| *p < pictures).ok_or_else(damaged)?;
            games.entry(game).or_default().insert(number(at + 8).unwrap_or(0) as u32, picture);
        }
        Ok(Self { data: Arc::new(data), entries, games, packed, known: Known::default() })
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn list(&self, game: &str) -> Option<&HashMap<u32, usize>> {
        self.games.get(game).or_else(|| self.games.get("FH6"))
    }

    /// Numbers of the logos a game has
    pub fn ids(&self, game: &str) -> Vec<u32> {
        let mut ids: Vec<u32> = self.list(game).into_iter().flat_map(|l| l.keys().copied()).collect();
        ids.sort_unstable();
        ids
    }

    pub fn picture(&self, game: &str, id: u32) -> Option<Arc<Picture>> {
        let index = *self.list(game)?.get(&id)?;
        let mut known = self.known.lock().ok()?;
        known
            .entry(index)
            .or_insert_with(|| {
                let (size, range) = &self.entries[index];
                let data = &self.data[range.clone()];
                let rgba = if self.packed {
                    let picture = image::load_from_memory_with_format(data, image::ImageFormat::WebP).ok()?.into_rgba8();
                    ([picture.width() as usize, picture.height() as usize] == *size).then(|| picture.into_raw())?
                } else {
                    data.to_vec()
                };
                Some(Arc::new(Picture { size: *size, rgba }))
            })
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_are_read_and_damaged_ones_refused() {
        let mut picture = std::io::Cursor::new(Vec::new());
        let source = image::RgbaImage::from_fn(4, 2, |x, _| image::Rgba([x as u8 * 60, 9, 8, 255]));
        source.write_to(&mut picture, image::ImageFormat::WebP).unwrap();
        let picture = picture.into_inner();
        let mut file = b"FLSRAST2".to_vec();
        for v in [1u32, 1, 4, 2, 48, picture.len() as u32] {
            file.extend(v.to_le_bytes());
        }
        file.extend(b"FH5\0\0\0\0\0");
        file.extend([12u32, 0].map(u32::to_le_bytes).concat());
        file.extend(&picture);
        let logos = Logos::parse(file.clone()).unwrap();
        assert_eq!(logos.ids("FH5"), [12]);
        let read = logos.picture("FH5", 12).unwrap();
        assert_eq!((read.size, read.half(), read.at(0.9, 0.5)), ([4, 2], [64.0, 32.0], [180, 9, 8, 255]));
        assert!(logos.picture("FH5", 13).is_none());
        for cut in 0..file.len() {
            assert!(Logos::parse(file[..cut].to_vec()).is_err());
        }
    }
}
