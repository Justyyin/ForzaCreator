//! Text files of San Andreas: how vehicles drive, what they are and which colors they have.

use crate::{
    app::Shared,
    kit::{self, History, ToolPage},
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use torqsmith_formats::gtasa::data::{self, HANDLING, HANDLING_FLAGS, MODEL_FLAGS, Text};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    Handling,
    Vehicles,
    Colors,
}

struct Open {
    path: PathBuf,
    what: What,
    text: Text,
    history: History<Text>,
}

#[derive(Default)]
pub struct HandlingPage {
    open: Option<Open>,
    chosen: usize,
    search: String,
    /// Copied values of a car
    copied: Option<Vec<String>>,
}

fn recognize(text: &Text) -> Option<What> {
    if !data::handling(text).is_empty() {
        Some(What::Handling)
    } else if !data::vehicles(text).is_empty() {
        Some(What::Vehicles)
    } else {
        (!data::colors(text).is_empty()).then_some(What::Colors)
    }
}

impl ToolPage for HandlingPage {
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        let text = match std::fs::read(&path) {
            Ok(data) => Text::read(&data),
            Err(e) => return shared.error(format!("{}: {e}", path.display())),
        };
        match recognize(&text) {
            Some(what) => {
                (self.chosen, self.search) = (0, String::new());
                self.open = Some(Open { path, what, history: History::new(&text), text });
            }
            None => shared.error("Nothing of handling.cfg, vehicles.ide or carcols.dat was found in this file."),
        }
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            let name = self.open.as_ref().map_or("handling.cfg, vehicles.ide and carcols.dat".into(), |o| kit::file_name(&o.path));
            theme::page_header(ui, "Handling & Vehicles", &name, |_| {});
            ui.horizontal(|ui| {
                let saved = self.open.as_ref().is_none_or(|o| !o.history.dirty);
                if kit::command(ui, icon::FOLDER_OPEN, "Open", "From the data folder of the game", saved)
                    && let Some(path) = kit::pick("Files of San Andreas", &["cfg", "ide", "dat"])
                {
                    self.open(ui.ctx(), shared, path);
                }
                let Some(open) = &mut self.open else { return };
                open.history.buttons(ui, &mut open.text);
                if theme::button(ui, icon::FLOPPY_DISK, "Save", if open.history.dirty { Kind::Accent } else { Kind::Standard }).clicked() {
                    match kit::write_file(&open.path, &open.text.write()) {
                        Ok(()) => {
                            open.history.dirty = false;
                            shared.saved(&open.path);
                        }
                        Err(e) => shared.error(e),
                    }
                }
            });
            ui.add_space(6.0);
            let Some(open) = &mut self.open else {
                let rect = ui.available_rect_before_wrap();
                return theme::empty_state(ui, rect, icon::GAUGE, "No file open", "Open handling.cfg, vehicles.ide or carcols.dat.", "Only the lines you change are written new; everything else stays, comments included.");
            };
            let (chosen, search, copied) = (&mut self.chosen, &mut self.search, &mut self.copied);
            match open.what {
                What::Handling => handling(ui, open, chosen, search, copied),
                What::Vehicles => vehicles(ui, open, chosen, search),
                What::Colors => colors(ui, open, chosen, search),
            }
        });
    }
}

/// A list on the left, with search. Gives the chosen one.
fn choose(ui: &mut Ui, names: &[(String, String)], chosen: &mut usize, search: &mut String) {
    kit::search_field(ui, search, "Search");
    let words = search.trim().to_lowercase();
    let found: Vec<usize> = (0..names.len()).filter(|i| names[*i].0.to_lowercase().contains(&words) || names[*i].1.to_lowercase().contains(&words)).collect();
    ScrollArea::vertical().id_salt("names").auto_shrink(false).show_rows(ui, 42.0, found.len(), |ui, range| {
        for &i in &found[range] {
            if kit::list_row(ui, *chosen == i, &names[i].0, &names[i].1).clicked() {
                *chosen = i;
            }
        }
    });
}

fn handling(ui: &mut Ui, open: &mut Open, chosen: &mut usize, search: &mut String, copied: &mut Option<Vec<String>>) {
    let cars = data::handling(&open.text);
    let names: Vec<_> = cars.iter().map(|c| (c.1[0].clone(), format!("{} km/h, {} kg", c.1[12], c.1[1]))).collect();
    kit::columns(ui, &[0.26, 0.74], |ui, column| {
        if column == 0 {
            return choose(ui, &names, chosen, search);
        }
        let Some((line, values)) = cars.get(*chosen) else { return };
        let mut values = values.clone();
        let mut key = None;
        ui.horizontal(|ui| {
            ui.label(strong(&values[0], 16.0));
            if kit::command(ui, icon::COPY, "Copy", "Copies how this vehicle drives", true) {
                *copied = Some(values.clone());
            }
            if kit::command(ui, icon::CLIPBOARD, "Paste", "Gives this vehicle the copied values", copied.is_some())
                && let Some(from) = copied
            {
                values[1..].clone_from_slice(&from[1..]);
                key = Some(String::new());
            }
        });
        ScrollArea::vertical().id_salt("values").auto_shrink(false).show(ui, |ui| {
            egui::Grid::new("handling").num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
                for (i, (name, help)) in HANDLING.iter().enumerate().skip(1) {
                    ui.label(*name).on_hover_text(*help);
                    if kit::text_field(ui, &mut values[i], 120.0, "") {
                        key = Some(format!("{i}"));
                    }
                    let problem = data::handling_problem(i, &values[i]);
                    ui.label(RichText::new(problem.unwrap_or(help)).size(11.0).color(if problem.is_some() { palette(ui).critical } else { palette(ui).secondary }));
                    ui.end_row();
                }
            });
            for (i, title, names) in [(31, "Model flags", &MODEL_FLAGS[..]), (32, "Handling flags", &HANDLING_FLAGS[..])] {
                kit::heading(ui, title);
                let Ok(mut bits) = u32::from_str_radix(&values[i], 16) else { continue };
                egui::Grid::new(title).num_columns(3).show(ui, |ui| {
                    for (bit, name) in names.iter().enumerate() {
                        if kit::bit(ui, &mut bits, 1 << bit, name) {
                            values[i] = format!("{bits:X}");
                            key = Some(String::new());
                        }
                        if bit % 3 == 2 {
                            ui.end_row();
                        }
                    }
                });
            }
        });
        if let Some(key) = key {
            data::set_handling(&mut open.text, *line, &values);
            open.history.changed(&open.text, &key);
        }
    });
}

fn vehicles(ui: &mut Ui, open: &mut Open, chosen: &mut usize, search: &mut String) {
    let all = data::vehicles(&open.text);
    let names: Vec<_> = all.iter().map(|v| (v.model.clone(), format!("{}, {}", v.id, v.kind))).collect();
    kit::columns(ui, &[0.26, 0.74], |ui, column| {
        if column == 0 {
            return choose(ui, &names, chosen, search);
        }
        let Some(mut v) = all.get(*chosen).cloned() else { return };
        ui.label(strong(format!("{} ({})", v.model, v.id), 16.0));
        let mut key = None;
        for (name, value, help) in [
            ("Model", &mut v.model, "Name of the .dff"),
            ("Textures", &mut v.textures, "Name of the .txd"),
            ("Kind", &mut v.kind, "car, mtruck, quad, heli, plane, boat, train, bike, bmx, trailer"),
            ("Handling", &mut v.handling, "Name in handling.cfg"),
            ("Name", &mut v.name, "Entry in the text file of the game"),
        ] {
            kit::row(ui, 110.0, name, |ui| {
                // A comma would push all later values aside.
                if kit::text_field(ui, value, 220.0, help) {
                    value.retain(|c| c != ',' && !c.is_whitespace());
                    key = Some(name);
                }
            });
            ui.label(RichText::new(help).size(11.0).color(palette(ui).secondary));
        }
        if let Some(key) = key {
            data::set_vehicle(&mut open.text, &v);
            open.history.changed(&open.text, key);
        }
    });
}

fn colors(ui: &mut Ui, open: &mut Open, chosen: &mut usize, search: &mut String) {
    let palette_list = data::colors(&open.text);
    let cars = data::car_colors(&open.text);
    let names: Vec<_> = cars.iter().map(|c| (c.1.clone(), format!("{} sets of colors", c.2.len()))).collect();
    kit::columns(ui, &[0.26, 0.74], |ui, column| {
        if column == 0 {
            return choose(ui, &names, chosen, search);
        }
        ScrollArea::vertical().id_salt("colors").auto_shrink(false).show(ui, |ui| {
            if let Some((line, model, sets)) = cars.get(*chosen) {
                ui.label(strong(model, 16.0));
                let size = sets.first().map_or(2, Vec::len);
                let mut sets = sets.clone();
                let mut changed = false;
                let mut gone = None;
                for (i, set) in sets.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        for number in set.iter_mut() {
                            let [r, g, b] = palette_list.get(*number as usize).map_or([0; 3], |c| c.1);
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(24.0, 20.0), egui::Sense::hover());
                            ui.painter().rect_filled(rect, 4.0, egui::Color32::from_rgb(r, g, b));
                            changed |= ui.add(egui::DragValue::new(number).range(0..=palette_list.len().saturating_sub(1).min(255))).changed();
                        }
                        if kit::command(ui, icon::TRASH, "", "Takes this set out", true) {
                            gone = Some(i);
                        }
                    });
                }
                if let Some(i) = gone {
                    sets.remove(i);
                    changed = true;
                }
                if kit::command(ui, icon::PLUS, "Add a set", "Another combination the game may choose", sets.len() < 8) {
                    sets.push(vec![1; size]);
                    changed = true;
                }
                if changed {
                    data::set_car_colors(&mut open.text, *line, model, &sets);
                    open.history.changed(&open.text, "set");
                }
            }
            kit::heading(ui, "All colors of the game");
            ui.horizontal_wrapped(|ui| {
                for (i, (line, color)) in palette_list.iter().enumerate() {
                    let mut new = *color;
                    if ui.color_edit_button_srgb(&mut new).on_hover_text(format!("Color {i}")).changed() {
                        data::set_color(&mut open.text, *line, new);
                        open.history.changed(&open.text, &format!("color{i}"));
                    }
                }
            });
        });
    });
}
