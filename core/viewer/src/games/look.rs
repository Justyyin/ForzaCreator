//! A color, a material or a picture of the user, as one picture for any game.

use crate::{kit, loader, studio::patterns::{FINISHES, Finish, tinted}, theme::{self, Kind}};
use eframe::egui::{self, Ui, vec2};
use egui_phosphor::regular as icon;
use torqsmith_formats::{gtav::textures::scaled, paints, texture::Image};
use std::path::PathBuf;

#[derive(Clone, PartialEq)]
pub struct Look {
    pub color: [u8; 3],
    pub finish: Finish,
    pub picture: Option<PathBuf>,
}

impl Default for Look {
    fn default() -> Self {
        Self { color: [190, 195, 205], finish: Finish::Gloss, picture: None }
    }
}

impl Look {
    pub fn image(&self) -> Result<Image, String> {
        let base = match &self.picture {
            Some(path) => loader::read_logo(path, false)?,
            None => self.finish.picture().unwrap_or_else(|| Image { width: 64, height: 64, rgba: vec![255; 64 * 64 * 4] }),
        };
        Ok(tinted(&base, self.color))
    }

    /// The look on a picture that is there: a pattern covers it, a color tints it.
    pub fn over(&self, old: &Image) -> Image {
        let base = self.finish.picture().map_or_else(|| Image { width: old.width, height: old.height, rgba: old.rgba.clone() }, |p| {
            let mut new = scaled(&p, old.width, old.height);
            new.rgba.iter_mut().zip(&old.rgba).skip(3).step_by(4).for_each(|(n, o)| *n = *o);
            new
        });
        tinted(&base, self.color)
    }

    /// Controls; true when something changed
    pub fn show(&mut self, ui: &mut Ui, width: f32, pictures: bool) -> bool {
        let old = self.clone();
        if pictures {
            let text = self.picture.as_ref().map_or_else(|| "Choose a picture".into(), |p| kit::file_name(p));
            if theme::sized_button(ui, icon::IMAGE, &text, Kind::Standard, vec2(width, 30.0)).clicked()
                && let Some(path) = kit::pick("Pictures", &["png", "jpg", "jpeg", "webp", "bmp", "tga", "dds", "swatchbin"])
            {
                (self.picture, self.color) = (Some(path), [255; 3]);
            }
            if self.picture.is_some() && theme::link(ui, "Use a color or material instead", 12.0).clicked() {
                *self = Self::default();
            }
        }
        ui.horizontal(|ui| {
            ui.color_edit_button_srgb(&mut self.color);
            ui.label(if self.picture.is_some() { "Tint; white leaves it as it is" } else { "Color" });
        });
        if self.picture.is_none() {
            egui::ComboBox::from_id_salt("finish").width(width - 12.0).selected_text(self.finish.name()).show_ui(ui, |ui| {
                for (f, name) in FINISHES.into_iter().skip(1) {
                    ui.selectable_value(&mut self.finish, f, name);
                }
                for (i, p) in paints::all().iter().enumerate().filter(|p| p.1.kind == paints::Kind::Camouflage) {
                    if ui.selectable_label(self.finish == Finish::Camouflage(i), p.name).clicked() {
                        (self.finish, self.color) = (Finish::Camouflage(i), [255; 3]);
                    }
                }
            });
        }
        *self != old
    }
}

pub fn texture(ctx: &egui::Context, name: &str, image: &Image) -> egui::TextureHandle {
    let plain = Image { width: image.width, height: image.height, rgba: image.rgba.clone() };
    let small = loader::limited(plain, 1024).remove(0);
    ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied([small.width as usize, small.height as usize], &small.rgba), Default::default())
}
