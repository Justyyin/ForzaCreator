//! Textures of GTA V: the ones in a YTD, and those a model brings itself. New pictures keep size and format.

use crate::{
    app::Shared,
    kit::{self, ToolPage},
    loader,
    theme::{self, Kind, palette},
};
use eframe::egui::{self, RichText, ScrollArea, Sense, Ui, vec2};
use egui_phosphor::regular as icon;
use torqsmith_formats::{gtav::{rsc::Resource, textures::{self, Entry}}, texture::Image};
use std::{collections::HashMap, path::{Path, PathBuf}};

#[derive(Default)]
pub struct TexturesPage {
    path: Option<PathBuf>,
    file: Option<Resource>,
    entries: Vec<Entry>,
    /// The file before each change
    before: Vec<Resource>,
    chosen: Option<usize>,
    search: String,
    tiles: HashMap<usize, Option<egui::TextureHandle>>,
}

impl TexturesPage {
    fn read(&mut self, path: PathBuf) -> Result<(), String> {
        let data = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let file = Resource::read(&data).map_err(|e| e.to_string())?;
        let entries = textures::all(&file).map_err(|e| e.to_string())?;
        if entries.is_empty() {
            return Err("This file has no textures of its own. Open the .ytd next to it.".into());
        }
        *self = Self { path: Some(path), file: Some(file), entries, ..Self::default() };
        Ok(())
    }

    fn replace(&mut self, ctx: &egui::Context, shared: &mut Shared, all: &[(usize, Image)]) {
        let Some(file) = &mut self.file else { return };
        let before = file.clone();
        let _ = ctx;
        for (i, image) in all {
            if let Err(e) = textures::replace(file, &self.entries[*i], image) {
                *file = before;
                return shared.error(e.to_string());
            }
        }
        self.before.push(before);
        // Whole files are kept; more steps would take too much memory.
        if self.before.len() > 8 {
            self.before.remove(0);
        }
        self.tiles.clear();
    }
}

impl ToolPage for TexturesPage {
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        if let Err(e) = self.read(path) {
            shared.error(e);
        }
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            let name = self.path.as_deref().map(kit::file_name).unwrap_or_else(|| "Textures of GTA V and FiveM".into());
            theme::page_header(ui, "YTD Textures", &format!("{name}{}", if self.before.is_empty() { "" } else { ", not saved yet" }), |_| {});
            self.commands(ui, shared);
            ui.add_space(6.0);
            self.tiles(ui);
        });
    }
}

impl TexturesPage {
    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let (open, chosen) = (self.file.is_some(), self.chosen);
        ui.horizontal_wrapped(|ui| {
            if kit::command(ui, icon::FOLDER_OPEN, "Open", "A .ytd, or a model with textures of its own", self.before.is_empty())
                && let Some(path) = kit::pick("Textures and models", &["ytd", "yft", "ydr", "ydd"])
            {
                self.open(ui.ctx(), shared, path);
            }
            if kit::command(ui, icon::IMAGE, "Replace", "Any picture; it gets the size of the old one", chosen.is_some())
                && let Some(i) = chosen
                && let Some(path) = kit::pick("Pictures", &["png", "jpg", "jpeg", "webp", "bmp", "tga", "dds"])
            {
                match loader::read_logo(&path, false) {
                    Ok(image) => self.replace(ui.ctx(), shared, &[(i, image)]),
                    Err(e) => shared.error(e),
                }
            }
            if kit::command(ui, icon::IMAGES, "Replace many", "Pictures with the names of textures take their places", open) {
                let mut all = Vec::new();
                for path in kit::pick_many("Pictures", &["png", "jpg", "jpeg", "webp", "bmp", "tga", "dds"]) {
                    let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                    let place = self.entries.iter().position(|e| e.name.eq_ignore_ascii_case(&name));
                    if let (Some(i), Ok(image)) = (place, loader::read_logo(&path, false)) {
                        all.push((i, image));
                    }
                }
                if all.is_empty() {
                    shared.status = "No picture has the name of a texture".into();
                } else {
                    shared.status = format!("{} textures replaced", all.len());
                    self.replace(ui.ctx(), shared, &all);
                }
            }
            if kit::command(ui, icon::EXPORT, "Export", "Saves the chosen texture as PNG", chosen.is_some())
                && let Some(i) = chosen
                && let Some(path) = kit::pick_save(&format!("{}.png", self.entries[i].name), "Picture", "png")
            {
                match self.png(i, &path) {
                    Ok(()) => shared.saved(&path),
                    Err(e) => shared.error(e),
                }
            }
            if kit::command(ui, icon::FOLDER, "Export all", "Saves every texture as PNG into a folder", open)
                && let Some(folder) = rfd::FileDialog::new().pick_folder()
            {
                let safe = |n: &str| !n.is_empty() && !n.contains(['/', '\\', ':']) && !n.starts_with('.');
                let result = (0..self.entries.len()).filter(|i| safe(&self.entries[*i].name)).try_for_each(|i| self.png(i, &folder.join(format!("{}.png", self.entries[i].name))));
                match result {
                    Ok(()) => shared.status = format!("{} textures saved to {}", self.entries.len(), folder.display()),
                    Err(e) => shared.error(e),
                }
            }
            if kit::command(ui, icon::ARROW_U_UP_LEFT, "Undo", "Takes the last change back", !self.before.is_empty()) {
                self.file = self.before.pop();
                self.tiles.clear();
            }
            ui.add_enabled_ui(open, |ui| {
                if theme::button(ui, icon::FLOPPY_DISK, "Save", if self.before.is_empty() { Kind::Standard } else { Kind::Accent }).clicked()
                    && let (Some(file), Some(path)) = (&self.file, &self.path)
                {
                    match file.write().map_err(|e| e.to_string()).and_then(|d| kit::write_file(path, &d)) {
                        Ok(()) => {
                            shared.saved(path);
                            self.before.clear();
                        }
                        Err(e) => shared.error(e),
                    }
                }
            });
        });
        if let Some(e) = chosen.and_then(|i| self.entries.get(i)) {
            ui.label(RichText::new(format!("{}: {} x {}, {}, {} sizes", e.name, e.width, e.height, e.format, e.mips)).size(11.0).color(palette(ui).secondary));
        }
    }

    fn png(&self, i: usize, path: &Path) -> Result<(), String> {
        let image = textures::picture(self.file.as_ref().ok_or("No file is open")?, &self.entries[i]).map_err(|e| e.to_string())?;
        image::RgbaImage::from_raw(image.width, image.height, image.rgba).ok_or("The picture is damaged")?.save(path).map_err(|e| e.to_string())
    }

    fn tiles(&mut self, ui: &mut Ui) {
        let Some(file) = &self.file else {
            let rect = ui.available_rect_before_wrap();
            return theme::empty_state(ui, rect, icon::IMAGES, "No textures open", "Open a .ytd, or drop it here.", "Liveries, badges, dials, interiors: every picture can be replaced. Files locked by their maker stay locked.");
        };
        kit::search_field(ui, &mut self.search, "Search textures");
        let search = self.search.to_lowercase();
        let found: Vec<usize> = (0..self.entries.len()).filter(|i| self.entries[*i].name.to_lowercase().contains(&search)).collect();
        const TILE: egui::Vec2 = egui::Vec2::new(152.0, 190.0);
        let across = ((ui.available_width() / (TILE.x + 8.0)) as usize).max(1);
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, TILE.y, found.len().div_ceil(across), |ui, range| {
            for row in range {
                ui.horizontal(|ui| {
                    for &i in found.iter().skip(row * across).take(across) {
                        let e = &self.entries[i];
                        let (rect, response) = ui.allocate_exact_size(TILE, Sense::click());
                        let p = palette(ui);
                        if self.chosen == Some(i) || response.hovered() {
                            ui.painter().rect_filled(rect, 8.0, p.subtle);
                        }
                        let tile = self.tiles.entry(i).or_insert_with(|| {
                            let small = loader::limited(textures::picture(file, e).ok()?, 256).remove(0);
                            Some(ui.ctx().load_texture(&e.name, egui::ColorImage::from_rgba_unmultiplied([small.width as usize, small.height as usize], &small.rgba), Default::default()))
                        });
                        if let Some(tile) = tile {
                            let size = tile.resolution_vec2();
                            let place = egui::Rect::from_center_size(rect.center_top() + vec2(0.0, 74.0), size * (134.0 / size.x.max(size.y)));
                            egui::Image::new(&*tile).paint_at(ui, place);
                        }
                        let text = |at: f32, text: String, size: f32| ui.painter().with_clip_rect(rect).text(rect.left_top() + vec2(6.0, at), egui::Align2::LEFT_TOP, text, egui::FontId::proportional(size), p.text);
                        text(148.0, e.name.clone(), 12.0);
                        text(166.0, format!("{} x {}  {}", e.width, e.height, e.format), 10.0);
                        if response.on_hover_text(&e.name).clicked() {
                            self.chosen = Some(i);
                        }
                    }
                });
            }
        });
    }
}
