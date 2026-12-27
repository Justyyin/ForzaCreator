//! Data files of GTA V: handling, vehicles, colors and tuning, as fields with short help.

use crate::{
    app::Shared,
    gta6::code::{self, Language},
    kit::{self, History, ToolPage},
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use torqsmith_formats::gtav::meta::{HELP, Meta};
use std::path::PathBuf;

struct Open {
    path: PathBuf,
    meta: Meta,
    history: History<String>,
}

#[derive(Default)]
pub struct MetaPage {
    open: Option<Open>,
    chosen: usize,
    search: String,
    fields: String,
    /// The text itself in place of the fields
    raw: Option<String>,
}

impl MetaPage {
    fn read(&mut self, path: PathBuf) -> Result<(), String> {
        let data = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if data.starts_with(b"PSIN") || data.starts_with(b"RSC7") || data.starts_with(b"RBF0") {
            return Err("This file is stored in the form of the game. Export it as XML first, for example with CodeWalker or OpenIV.".into());
        }
        let text = String::from_utf8(data).map_err(|_| "This is not a text file")?;
        let meta = Meta::read(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
        if meta.fields.is_empty() {
            return Err("There are no values in this file".into());
        }
        let history = History::new(&meta.text);
        *self = Self { open: Some(Open { path, meta, history }), ..Self::default() };
        Ok(())
    }
}

impl ToolPage for MetaPage {
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        if let Err(e) = self.read(path) {
            shared.error(e);
        }
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            let name = self.open.as_ref().map_or("handling.meta, vehicles.meta, carcols.meta, carvariations.meta and others".into(), |o| kit::file_name(&o.path));
            theme::page_header(ui, "Handling & Data", &name, |_| {});
            self.commands(ui, shared);
            ui.add_space(6.0);
            let Some(open) = &mut self.open else {
                let rect = ui.available_rect_before_wrap();
                return theme::empty_state(ui, rect, icon::GAUGE, "No file open", "Open a .meta of a FiveM car.", "Only the values you change are written new; everything else stays, comments included.");
            };
            if let Some(raw) = &mut self.raw {
                code::edit(ui, "v-meta", raw, Language::Markup);
                return;
            }
            let (chosen, search, fields) = (&mut self.chosen, &mut self.search, &mut self.fields);
            kit::columns(ui, &[0.26, 0.74], |ui, column| {
                if column == 0 {
                    kit::search_field(ui, search, "Search entries");
                    let words = search.to_lowercase();
                    ScrollArea::vertical().id_salt("items").auto_shrink(false).show(ui, |ui| {
                        for (i, name) in open.meta.items.iter().enumerate().filter(|n| n.1.to_lowercase().contains(&words)) {
                            if kit::list_row(ui, *chosen == i, name, "").clicked() {
                                *chosen = i;
                            }
                        }
                    });
                    return;
                }
                values(ui, open, *chosen, fields, shared);
            });
        });
    }
}

fn values(ui: &mut Ui, open: &mut Open, chosen: usize, search: &mut String, shared: &mut Shared) {
    let Some(name) = open.meta.items.get(chosen) else { return };
    ui.label(strong(name, 16.0));
    kit::search_field(ui, search, "Search values");
    let words = search.to_lowercase();
    let list: Vec<(usize, String, String)> = open.meta.of(chosen).filter(|f| f.1.name.to_lowercase().contains(&words)).map(|(i, f)| (i, if f.part.is_empty() || f.part == "value" { f.name.clone() } else { format!("{} {}", f.name, f.part) }, f.value.clone())).collect();
    let mut change = None;
    ScrollArea::vertical().id_salt("values").auto_shrink(false).show_rows(ui, 30.0, list.len(), |ui, range| {
        for (i, name, value) in &list[range] {
            ui.horizontal(|ui| {
                ui.set_height(26.0);
                let help = HELP.iter().find(|h| h.0 == open.meta.fields[*i].name).map(|h| h.1);
                let (rect, response) = ui.allocate_exact_size(egui::vec2(270.0, 22.0), egui::Sense::hover());
                ui.painter().with_clip_rect(rect).text(rect.left_center(), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(12.0), palette(ui).text);
                response.on_hover_text(name);
                if matches!(value.as_str(), "true" | "false") {
                    let mut on = value == "true";
                    if theme::switch(ui, &mut on).changed() {
                        change = Some((*i, on.to_string()));
                    }
                } else if let Some(new) = kit::text_when_done(ui, (chosen, *i), value, 230.0, "") {
                    change = Some((*i, new));
                }
                if let Some(help) = help {
                    ui.label(RichText::new(help).size(11.0).color(palette(ui).secondary));
                }
            });
        }
    });
    if let Some((i, value)) = change {
        match open.meta.set(i, &value) {
            Ok(()) => {
                let text = open.meta.text.clone();
                open.history.changed(&text, "");
            }
            Err(e) => shared.error(e.to_string()),
        }
    }
}

impl MetaPage {
    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.horizontal(|ui| {
            let saved = self.open.as_ref().is_none_or(|o| !o.history.dirty) && self.raw.is_none();
            if kit::command(ui, icon::FOLDER_OPEN, "Open", "A .meta of a car, weapon or person", saved)
                && let Some(path) = kit::pick("Data files", &["meta", "xml"])
            {
                self.open(ui.ctx(), shared, path);
            }
            let Some(open) = &mut self.open else { return };
            if self.raw.is_none() {
                let mut text = open.meta.text.clone();
                if open.history.buttons(ui, &mut text)
                    && let Ok(meta) = Meta::read(&text)
                {
                    open.meta = meta;
                }
            }
            let label = if self.raw.is_some() { "Back to the values" } else { "As text" };
            if kit::command(ui, icon::CODE, label, "Shows the file itself, for changes the fields do not offer", true) {
                match self.raw.take() {
                    None => self.raw = Some(open.meta.text.clone()),
                    Some(raw) => match Meta::read(&raw) {
                        Ok(meta) => {
                            open.meta = meta;
                            if raw != open.history_text() {
                                open.history.changed(&raw, "");
                            }
                        }
                        Err(e) => {
                            shared.error(e.to_string());
                            self.raw = Some(raw);
                        }
                    },
                }
            }
            ui.add_enabled_ui(self.raw.is_none(), |ui| {
                if theme::button(ui, icon::FLOPPY_DISK, "Save", if open.history.dirty { Kind::Accent } else { Kind::Standard }).clicked() {
                    match kit::write_file(&open.path, open.meta.text.as_bytes()) {
                        Ok(()) => {
                            open.history.dirty = false;
                            shared.saved(&open.path);
                        }
                        Err(e) => shared.error(e),
                    }
                }
            });
        });
    }
}

impl Open {
    fn history_text(&self) -> String {
        std::fs::read_to_string(&self.path).unwrap_or_default()
    }
}
