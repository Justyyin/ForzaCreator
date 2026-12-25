//! FXB Editor: particle effects.

use crate::{
    app::Shared,
    data::Page,
    kit::{self, History, Source, ToolPage, command},
    theme::{self, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use forzacreator_formats::fxb::{self, Bank, Property, Value, f32_at, i32_at, set};
use std::path::PathBuf;

struct Open {
    source: Source,
    data: Vec<u8>,
    bank: Bank,
    history: History<Vec<u8>>,
}

#[derive(Default)]
pub struct FxbPage {
    file: Option<Open>,
    effect: usize,
    /// Phases first, then components
    part: usize,
    search: String,
    message: String,
}

impl ToolPage for FxbPage {
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        let source = Source::File(path);
        match source.read().and_then(|d| fxb::parse(&d).map(|b| (b, d)).map_err(|e| e.to_string())) {
            Ok((bank, data)) => {
                self.message = format!("{} - {} effects  /  {} bytes", bank.name, bank.effects.len(), data.len());
                self.file = Some(Open { source, history: History::new(&data), data, bank });
                (self.effect, self.part) = (0, 0);
            }
            Err(e) => shared.error(format!("{}: {e}", source.name())),
        }
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            let keys = kit::file_keys(ui);
            let text = "Inspect and edit FxStudio particle banks (.fxb): effects, phases, components and their properties.";
            theme::page_header(ui, "FXB Editor", text, |ui| {
                if (command(ui, icon::FILE_ARROW_UP, "Open", "Open a .fxb effect file (Ctrl+O)", true) || keys.open)
                    && let Some(path) = kit::pick("Particle bank", &["fxb"])
                {
                    shared.remember(&path, Page::Fxb);
                    self.open(&ui.ctx().clone(), shared, path);
                }
                let loaded = self.file.is_some();
                let save = command(ui, icon::FLOPPY_DISK, "Save", "Save changes back to the opened file (Ctrl+S)", loaded) || keys.save;
                let save_as =
                    command(ui, icon::FLOPPY_DISK_BACK, "Save As", "Save under a new name or location (Ctrl+Shift+S)", loaded) || keys.save_as;
                if (save || save_as)
                    && let Some(file) = &mut self.file
                {
                    let target =
                        if save_as { kit::pick_save(&file.source.name(), "Particle bank", "fxb").map(Source::File) } else { Some(file.source.clone()) };
                    if let Some(source) = target {
                        match source.write(&file.data) {
                            Ok(()) => {
                                self.message = format!("Saved: {}", source.name());
                                file.source = source;
                                file.history.dirty = false;
                            }
                            Err(e) => shared.error(e),
                        }
                    }
                }
                theme::separator(ui);
                if let Some(file) = &mut self.file {
                    file.history.buttons(ui, &mut file.data);
                }
                if command(ui, icon::X, "Close", "Close the current file (Ctrl+W)", loaded) || keys.close {
                    *self = Self::default();
                }
                let name = self.file.as_ref().map(|f| f.source.name()).unwrap_or_default();
                kit::status(ui, &name, &self.message);
            });
            if self.file.is_none() {
                let rect = ui.available_rect_before_wrap();
                let text = "Drag & drop an .fxb file here, or use Open";
                theme::empty_state(ui, rect, icon::SPARKLE, "No particle bank open", text, crate::pages::OPEN_HINT);
                return;
            }
            kit::columns(ui, &[1.0, 1.0, 2.0], |ui, i| match i {
                0 => self.effects(ui),
                1 => self.parts(ui),
                _ => self.form(ui),
            });
        });
    }
}

impl FxbPage {
    fn effects(&mut self, ui: &mut Ui) {
        let Some(file) = &self.file else { return };
        ui.label(strong("Effects", 16.0));
        kit::search_field(ui, &mut self.search, "Search effects");
        let term = self.search.trim().to_lowercase();
        let shown: Vec<usize> = (0..file.bank.effects.len()).filter(|i| file.bank.effects[*i].name.to_lowercase().contains(&term)).collect();
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, shown.len(), |ui, rows| {
            for i in &shown[rows] {
                let e = &file.bank.effects[*i];
                let name = if e.name.is_empty() { format!("[0x{:X}]", e.id) } else { e.name.clone() };
                let detail = format!("ID=0x{:X}  {}s", e.id, f32_at(&file.data, e.duration));
                if kit::list_row(ui, self.effect == *i, &name, &detail).clicked() {
                    (self.effect, self.part) = (*i, 0);
                }
            }
        });
    }

    fn parts(&mut self, ui: &mut Ui) {
        let Some(file) = &mut self.file else { return };
        let Some(e) = file.bank.effects.get(self.effect) else { return };
        let mut change = None;
        kit::row(ui, 90.0, "Duration (s)", |ui| float(ui, &mut file.data, e.duration, 90.0, &mut change));
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.label(strong("Phases", 14.0));
            for (i, p) in e.phases.iter().enumerate() {
                let name = if p.name.is_empty() { "(unnamed phase)" } else { &p.name };
                let count = i32_at(&file.data, p.play_count);
                let count = if count == -1 { "endless".to_owned() } else { format!("x{count}") };
                let detail = format!("{}s  {count}", f32_at(&file.data, p.duration));
                if kit::list_row(ui, self.part == i, name, &detail).clicked() {
                    self.part = i;
                }
            }
            ui.label(strong("Components", 14.0));
            for (i, c) in e.components.iter().enumerate() {
                let n = i + e.phases.len();
                let name = if c.kind.is_empty() { "(component)" } else { &c.kind };
                if ui.push_id(n, |ui| kit::list_row(ui, self.part == n, name, &format!("{} properties", c.properties.len()))).inner.clicked() {
                    self.part = n;
                }
            }
        });
        if let Some(at) = change {
            file.history.changed(&file.data, &format!("{at}"));
        }
    }

    fn form(&mut self, ui: &mut Ui) {
        let Some(file) = &mut self.file else { return };
        let Some(e) = file.bank.effects.get(self.effect) else {
            ui.label("Select an effect in the tree to begin.");
            return;
        };
        let mut change = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if let Some(p) = e.phases.get(self.part) {
                ui.label(strong(format!("Phase  {}", p.name), 16.0));
                kit::row(ui, 160.0, "Duration (s)", |ui| float(ui, &mut file.data, p.duration, 120.0, &mut change));
                kit::row(ui, 160.0, "Play Count (-1 = ∞)", |ui| int(ui, &mut file.data, p.play_count, 120.0, &mut change));
                return;
            }
            let Some(c) = e.components.get(self.part - e.phases.len()) else { return };
            ui.label(strong(format!("Component  {}", c.kind), 16.0));
            kit::row(ui, 160.0, "Start Time (s)", |ui| float(ui, &mut file.data, c.start, 120.0, &mut change));
            kit::row(ui, 160.0, "End Time (s)", |ui| float(ui, &mut file.data, c.end, 120.0, &mut change));
            kit::heading(ui, "Property Values");
            for (i, p) in c.properties.iter().enumerate() {
                ui.push_id(i, |ui| property(ui, p, &mut file.data, &mut change));
            }
        });
        if let Some(at) = change {
            file.history.changed(&file.data, &format!("{at}"));
        }
    }
}

fn float(ui: &mut Ui, data: &mut [u8], at: usize, width: f32, change: &mut Option<usize>) {
    let mut value = f32_at(data, at);
    if kit::number32(ui, &mut value, width) {
        set(data, at, value.to_le_bytes());
        *change = Some(at);
    }
}
fn int(ui: &mut Ui, data: &mut [u8], at: usize, width: f32, change: &mut Option<usize>) {
    let mut value = i32_at(data, at);
    if kit::integer(ui, &mut value, width) {
        set(data, at, value.to_le_bytes());
        *change = Some(at);
    }
}

fn property(ui: &mut Ui, p: &Property, data: &mut [u8], change: &mut Option<usize>) {
    let name = if p.name.is_empty() { "(property)" } else { &p.name };
    // Lists of frames get their own lines, everything else stands next to the name.
    let frames = |ui: &mut Ui, title: &str, count: usize, row: &mut dyn FnMut(&mut Ui, usize)| {
        egui::CollapsingHeader::new(format!("{name}  ·  {title} x{count}")).show(ui, |ui| {
            for i in 0..count {
                ui.push_id(i, |ui| ui.horizontal(|ui| row(ui, i)));
            }
        });
    };
    match &p.value {
        Value::Linear(at, n) => frames(ui, "Linear", *n, &mut |ui, i| {
            for (k, title) in ["Time", "Value"].into_iter().enumerate() {
                kit::label(ui, title);
                float(ui, data, at + i * 8 + k * 4, 90.0, change);
            }
        }),
        Value::Cubic(at, n) => frames(ui, "Cubic", *n, &mut |ui, i| {
            for (k, title) in ["End", "A", "B", "C", "D"].into_iter().enumerate() {
                kit::label(ui, title);
                float(ui, data, at + i * 20 + k * 4, 70.0, change);
            }
        }),
        Value::Colors(at, n) => frames(ui, "Colors", *n, &mut |ui, i| {
            kit::label(ui, "Time");
            float(ui, data, at + i * 8, 90.0, change);
            let place = at + i * 8 + 4;
            let [b, g, r, a] = i32_at(data, place).to_le_bytes();
            let mut rgba = [r, g, b, a];
            if ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed() {
                let [r, g, b, a] = rgba;
                set(data, place, [b, g, r, a]);
                *change = Some(place);
            }
        }),
        value => {
            kit::row(ui, 200.0, name, |ui| match value {
                Value::Integer(at) => int(ui, data, *at, 120.0, change),
                Value::Float(at) => float(ui, data, *at, 120.0, change),
                Value::IntegerRange(at) => (0..2).for_each(|k| {
                    ui.push_id(k, |ui| int(ui, data, at + k * 4, 100.0, change));
                }),
                Value::FloatRange(at) => (0..2).for_each(|k| {
                    ui.push_id(k, |ui| float(ui, data, at + k * 4, 100.0, change));
                }),
                Value::Vector(at, n) => (0..*n).for_each(|k| {
                    ui.push_id(k, |ui| float(ui, data, at + k * 4, 84.0, change));
                }),
                Value::Text(text) => {
                    ui.label(RichText::new(text).monospace());
                }
                Value::Other(kind) => kit_label(ui, *kind),
                _ => {}
            });
        }
    }
}

fn kit_label(ui: &mut Ui, kind: u32) {
    let name = fxb::TYPE_NAMES.get(kind as usize).copied().unwrap_or("Unknown type");
    kit::label(ui, &format!("{name}, shown only"));
}
