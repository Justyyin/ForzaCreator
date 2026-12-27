//! TXD files of San Andreas: looking at textures, replacing, adding, renaming and exporting them.

use super::{PICTURES, save_png, thumbnail};
use crate::{
    app::Shared,
    kit::{self, ToolPage},
    loader,
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Sense, Ui, vec2};
use egui_phosphor::regular as icon;
use torqsmith_formats::gtasa::txd::{Txd, valid_name};
use std::{collections::HashMap, path::PathBuf};

#[derive(Default)]
pub struct TexturesPage {
    path: Option<PathBuf>,
    txd: Option<Txd>,
    /// Files as they were, for undo
    before: Vec<Vec<u8>>,
    chosen: Option<String>,
    search: String,
    tiles: HashMap<String, Option<egui::TextureHandle>>,
    rename: Option<(String, String)>,
    dirty: bool,
}

impl ToolPage for TexturesPage {
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|d| Txd::read(&d).map_err(|e| e.to_string())) {
            Ok(txd) => *self = Self { txd: Some(txd), path: Some(path), ..Self::default() },
            Err(e) => shared.error(e),
        }
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            let name = self.path.as_deref().map(kit::file_name).unwrap_or_else(|| "Textures of San Andreas and MTA".into());
            theme::page_header(ui, "TXD Textures", &format!("{name}{}", if self.dirty { ", not saved yet" } else { "" }), |_| {});
            self.commands(ui, shared);
            ui.add_space(6.0);
            self.tiles(ui);
        });
        self.dialogs(ui.ctx(), shared);
    }
}

impl TexturesPage {
    fn change(&mut self, shared: &mut Shared, work: impl FnOnce(&mut Txd) -> Result<(), String>) {
        let Some(txd) = &mut self.txd else { return };
        let before = txd.write();
        match work(txd) {
            Ok(()) => {
                self.before.push(before);
                // Older steps than these are given up.
                if self.before.len() > 30 {
                    self.before.remove(0);
                }
                (self.dirty, self.tiles) = (true, HashMap::new());
            }
            Err(e) => shared.error(e),
        }
    }

    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let (open, one) = (self.txd.is_some(), self.chosen.is_some());
        let chosen = self.chosen.clone().unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            if kit::command(ui, icon::FILE_PLUS, "New", "An empty file for textures", !self.dirty) {
                *self = Self { txd: Some(Txd::new()), ..Self::default() };
            }
            if kit::command(ui, icon::FOLDER_OPEN, "Open", "A .txd of San Andreas or MTA", !self.dirty)
                && let Some(path) = kit::pick("Textures", &["txd"])
            {
                self.open(ui.ctx(), shared, path);
            }
            if kit::command(ui, icon::IMAGE, "Replace", "Any picture takes the place of the chosen texture", one)
                && let Some(path) = kit::pick("Pictures", PICTURES)
            {
                match loader::read_logo(&path, false) {
                    Ok(image) => self.change(shared, |t| t.set(&chosen, &image).map_err(|e| e.to_string())),
                    Err(e) => shared.error(e),
                }
            }
            if kit::command(ui, icon::PLUS, "Add", "Pictures become textures with the names of their files", open) {
                for path in kit::pick_many("Pictures", PICTURES) {
                    let name: String = path.file_stem().unwrap_or_default().to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).take(31).collect();
                    match loader::read_logo(&path, false) {
                        Ok(image) => self.change(shared, |t| t.set(&name, &image).map_err(|e| e.to_string())),
                        Err(e) => shared.error(e),
                    }
                }
            }
            if kit::command(ui, icon::EXPORT, "Export", "Saves the chosen texture as PNG", one)
                && let Some(path) = kit::pick_save(&format!("{chosen}.png"), "Picture", "png")
                && let Some(txd) = &self.txd
            {
                match txd.picture(&chosen).map_err(|e| e.to_string()).and_then(|i| save_png(&i, &path)) {
                    Ok(()) => shared.saved(&path),
                    Err(e) => shared.error(e),
                }
            }
            if kit::command(ui, icon::IMAGES, "Export all", "Saves every texture as PNG into a folder", open)
                && let Some(folder) = rfd::FileDialog::new().pick_folder()
                && let Some(txd) = &self.txd
            {
                let names: Vec<String> = txd.entries().into_iter().flatten().map(|e| e.name).filter(|n| valid_name(n) && !n.contains(['/', '\\', ':'])).collect();
                let result = names.iter().try_for_each(|n| txd.picture(n).map_err(|e| e.to_string()).and_then(|i| save_png(&i, &folder.join(format!("{n}.png")))));
                match result {
                    Ok(()) => shared.status = format!("{} textures saved to {}", names.len(), folder.display()),
                    Err(e) => shared.error(e),
                }
            }
            if kit::command(ui, icon::PENCIL_SIMPLE, "Rename", "Models find a texture by its name", one) {
                self.rename = Some((chosen.clone(), chosen.clone()));
            }
            if kit::command(ui, icon::TRASH, "Remove", "Takes the texture out", one) {
                self.change(shared, |t| { t.remove(&chosen); Ok(()) });
                self.chosen = None;
            }
            if kit::command(ui, icon::ARROW_U_UP_LEFT, "Undo", "Takes the last change back", !self.before.is_empty())
                && let Some(Ok(txd)) = self.before.pop().map(|b| Txd::read(&b))
            {
                (self.txd, self.tiles) = (Some(txd), HashMap::new());
                self.dirty = !self.before.is_empty();
            }
            ui.add_enabled_ui(open, |ui| {
                let press = theme::button(ui, icon::FLOPPY_DISK, "Save", if self.dirty { Kind::Accent } else { Kind::Standard }).clicked();
                if press && let Some(txd) = &self.txd {
                    let target = self.path.clone().or_else(|| kit::pick_save("textures.txd", "Textures", "txd"));
                    if let Some(path) = target {
                        match kit::write_file(&path, &txd.write()) {
                            Ok(()) => {
                                shared.saved(&path);
                                (self.path, self.dirty) = (Some(path), false);
                            }
                            Err(e) => shared.error(e),
                        }
                    }
                }
            });
        });
        if let Some(text) = self.chosen.as_ref().and_then(|c| self.txd.as_ref()?.details(c)) {
            ui.label(RichText::new(text).size(11.0).color(palette(ui).secondary));
        }
    }

    fn tiles(&mut self, ui: &mut Ui) {
        let Some(txd) = &self.txd else {
            let rect = ui.available_rect_before_wrap();
            return theme::empty_state(ui, rect, icon::IMAGES, "No textures open", "Open a .txd, or drop it here.", "Pictures of any size go in; they are fitted to sizes the game takes and compressed.");
        };
        kit::search_field(ui, &mut self.search, "Search textures");
        let search = self.search.to_lowercase();
        let entries = txd.entries();
        let bad = entries.iter().filter_map(|e| e.as_ref().err()).map(|e| e.to_string()).next();
        if let Some(bad) = bad {
            ui.label(RichText::new(bad).size(11.0).color(palette(ui).critical));
        }
        let entries: Vec<_> = entries.into_iter().flatten().filter(|e| e.name.to_lowercase().contains(&search)).collect();
        const TILE: egui::Vec2 = egui::Vec2::new(152.0, 190.0);
        let across = ((ui.available_width() / (TILE.x + 8.0)) as usize).max(1);
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, TILE.y, entries.len().div_ceil(across), |ui, range| {
            for row in range {
                ui.horizontal(|ui| {
                    for entry in entries.iter().skip(row * across).take(across) {
                        let (rect, response) = ui.allocate_exact_size(TILE, Sense::click());
                        let p = palette(ui);
                        if self.chosen.as_ref() == Some(&entry.name) || response.hovered() {
                            ui.painter().rect_filled(rect, 8.0, p.subtle);
                        }
                        let tile = self.tiles.entry(entry.name.clone()).or_insert_with(|| txd.picture(&entry.name).ok().map(|i| thumbnail(ui.ctx(), &entry.name, &i)));
                        if let Some(tile) = tile {
                            let size = tile.resolution_vec2();
                            let place = egui::Rect::from_center_size(rect.center_top() + vec2(0.0, 74.0), size * (134.0 / size.x.max(size.y)));
                            egui::Image::new(&*tile).paint_at(ui, place);
                        }
                        let text = |at: f32, text: String, size: f32| ui.painter().with_clip_rect(rect).text(rect.left_top() + vec2(6.0, at), egui::Align2::LEFT_TOP, text, egui::FontId::proportional(size), p.text);
                        text(148.0, entry.name.clone(), 12.0);
                        text(166.0, format!("{} x {}  {}", entry.width, entry.height, entry.format), 10.0);
                        if response.on_hover_text(&entry.name).clicked() {
                            self.chosen = Some(entry.name.clone());
                        }
                    }
                });
            }
        });
    }

    fn dialogs(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let Some((_, new)) = &mut self.rename else { return };
        let answer = kit::dialog(ctx, "Rename the texture", "Rename", valid_name(new), |ui| {
            ui.label(strong("The model has to use the same name.", 12.0));
            kit::text_field(ui, new, 300.0, "Name");
        });
        if let Some(yes) = answer {
            let (old, new) = self.rename.take().expect("checked");
            if yes {
                self.change(shared, |t| t.rename(&old, &new).map_err(|e| e.to_string()));
                self.chosen = Some(new);
            }
        }
    }
}
