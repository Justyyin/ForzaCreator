//! Small pictures of the rims in the list: the ones from the menu of the game, or drawn from the rim itself.
//! They are only read and never copied.

use crate::kit::Job;
use eframe::egui;
use forzacreator_formats::{
    model,
    rim::{
        self, fit,
        library::{self, Info, Stock},
    },
    zip::Archive,
};
use std::{collections::HashMap, path::PathBuf, sync::Arc};

/// Pictures read at the same time
const AT_ONCE: usize = 3;
const MOST: usize = 400;
const SIZE: u32 = 128;

type Picture = Option<egui::ColorImage>;

#[derive(Default)]
pub struct RimPictures {
    game: Option<PathBuf>,
    sheet: Option<Arc<Archive>>,
    done: HashMap<PathBuf, Option<egui::TextureHandle>>,
    loading: Vec<(PathBuf, Job<Picture>)>,
}

fn load(sheet: Option<&Archive>, info: &Info) -> Picture {
    if let Some(p) = sheet.and_then(|s| library::menu_picture(s, &info.name)) {
        return shrink(image::RgbaImage::from_raw(p.width, p.height, p.rgba)?);
    }
    let model = model::parse(&Stock::load(info).ok()?.modelbin).ok()?;
    let parts = fit::normalized(&rim::from_stock(&model)).ok()?.parts;
    shrink(image::RgbaImage::from_raw(SIZE * 2, SIZE * 2, rim::preview(&parts, SIZE * 2))?)
}

fn shrink(picture: image::RgbaImage) -> Picture {
    let (w, h) = picture.dimensions();
    let scale = (SIZE as f32 / w.max(h) as f32).min(1.0);
    let size = [w, h].map(|v| ((v as f32 * scale) as u32).max(1));
    let small = image::imageops::thumbnail(&picture, size[0], size[1]);
    Some(egui::ColorImage::from_rgba_unmultiplied(size.map(|v| v as usize), &small))
}

impl RimPictures {
    /// The picture of a rim, as soon as it is read. Only rows on the screen ask for theirs.
    pub fn get(&mut self, ctx: &egui::Context, game: Option<&PathBuf>, info: &Info) -> Option<egui::TextureHandle> {
        if self.game.as_ref() != game {
            let sheet = game.and_then(|g| library::menu_sheets(g).into_iter().next()).and_then(|s| Archive::open(&s.0).ok());
            *self = Self { game: game.cloned(), sheet: sheet.map(Arc::new), ..Self::default() };
        }
        let done = &mut self.done;
        self.loading.retain(|(path, job)| {
            let Some(result) = job.poll() else { return true };
            let picture = result.ok().flatten().map(|p| ctx.load_texture(format!("rim-{}", path.display()), p, egui::TextureOptions::LINEAR));
            done.insert(path.clone(), picture);
            false
        });
        if let Some(picture) = self.done.get(&info.path) {
            return picture.clone();
        }
        if self.loading.len() < AT_ONCE && !self.loading.iter().any(|l| l.0 == info.path) {
            if self.done.len() > MOST {
                self.done.clear();
            }
            let (sheet, info) = (self.sheet.clone(), info.clone());
            self.loading.push((info.path.clone(), Job::start(ctx, move || load(sheet.as_deref(), &info))));
        }
        None
    }

    /// Needed after a rim or its menu picture was changed
    pub fn forget(&mut self) {
        *self = Self::default();
    }
}
