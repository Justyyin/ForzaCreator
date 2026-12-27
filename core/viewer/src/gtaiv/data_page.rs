//! handling.dat, vehicles.ide and carcols.dat of GTA IV, line by line with the meaning of each value.

use crate::{
    app::Shared,
    journal,
    kit::{self, History, ToolPage},
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use torqsmith_formats::gtaiv::data::{Table, Text, help};
use std::path::PathBuf;

struct Open {
    path: PathBuf,
    text: Text,
    tables: Vec<Table>,
    history: History<Text>,
    log: Vec<String>,
}

#[derive(Default)]
pub struct DataPage {
    open: Option<Open>,
    table: usize,
    row: usize,
    search: String,
    copy: Option<String>,
}

impl ToolPage for DataPage {
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        let text = match std::fs::read(&path) {
            Ok(data) => Text::read(&data),
            Err(e) => return shared.error(format!("{}: {e}", path.display())),
        };
        let tables = text.tables();
        if tables.is_empty() {
            return shared.error("There are no lines with values in this file");
        }
        *self = Self { open: Some(Open { path, history: History::new(&text), text, tables, log: Vec::new() }), ..Self::default() };
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            let name = self.open.as_ref().map_or("handling.dat, vehicles.ide and carcols.dat".into(), |o| kit::file_name(&o.path));
            theme::page_header(ui, "GTA 4 Handling & Data", &name, |_| {});
            self.commands(ui, shared);
            ui.add_space(6.0);
            let Some(open) = &mut self.open else {
                let rect = ui.available_rect_before_wrap();
                return theme::empty_state(ui, rect, icon::GAUGE, "No file open", "Open handling.dat, vehicles.ide or carcols.dat from the folder common/data.", "Only the values you change are written new. Work on a copy, or keep the original.");
            };
            if open.tables.len() > 1 {
                ui.horizontal_wrapped(|ui| {
                    for (i, t) in open.tables.iter().enumerate() {
                        if ui.selectable_label(self.table == i, if t.section.is_empty() { "Cars" } else { &t.section }).clicked() {
                            (self.table, self.row) = (i, 0);
                        }
                    }
                });
            }
            let (table, row, search) = (self.table.min(open.tables.len() - 1), &mut self.row, &mut self.search);
            kit::columns(ui, &[0.28, 0.72], |ui, column| {
                let t = &open.tables[table];
                if column == 0 {
                    kit::search_field(ui, search, "Search lines");
                    let words = search.to_lowercase();
                    ScrollArea::vertical().id_salt("rows").auto_shrink(false).show(ui, |ui| {
                        for (i, r) in t.rows.iter().enumerate().filter(|r| r.1.values[0].to_lowercase().contains(&words)) {
                            if kit::list_row(ui, *row == i, &r.values[0], &r.values.iter().skip(1).take(4).cloned().collect::<Vec<_>>().join("  ")).clicked() {
                                *row = i;
                            }
                        }
                    });
                    return;
                }
                let Some(r) = t.rows.get(*row).cloned() else { return };
                ui.label(strong(&r.values[0], 16.0));
                let mut change = None;
                ScrollArea::vertical().id_salt("values").auto_shrink(false).show(ui, |ui| {
                    for (c, value) in r.values.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let known = help(&t.columns, c);
                            kit::row(ui, 190.0, known.map_or(t.columns.get(c).map_or("", String::as_str), |h| h.0), |ui| {
                                if let Some(new) = kit::text_when_done(ui, (table, *row, c), value, 170.0, "") {
                                    change = Some((c, new));
                                }
                            });
                            if let Some(h) = known {
                                ui.label(RichText::new(h.1).size(11.0).color(palette(ui).secondary));
                            }
                        });
                    }
                });
                if let Some((c, new)) = change {
                    match open.text.set(&r, c, &new) {
                        Ok(()) => {
                            open.log.push(format!("- {}: {} changed from {} to {new}", r.values[0], help(&t.columns, c).map_or(t.columns[c].as_str(), |h| h.0), r.values[c]));
                            open.tables = open.text.tables();
                            let text = open.text.clone();
                            open.history.changed(&text, "");
                        }
                        Err(e) => shared.error(e),
                    }
                }
            });
        });
        self.dialog(ui.ctx(), shared);
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        let text = Text::read(b"; name mass drag sub x y\nINFERNUS 1200 5.0 85 0 0\nBANSHEE 1300 6.0 85 0 0\n");
        self.open = Some(Open { path: "handling.dat".into(), history: History::new(&text), tables: text.tables(), text, log: Vec::new() });
    }
}

impl DataPage {
    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.horizontal(|ui| {
            let clean = self.open.as_ref().is_none_or(|o| !o.history.dirty);
            if kit::command(ui, icon::FOLDER_OPEN, "Open", "handling.dat, vehicles.ide or carcols.dat", clean)
                && let Some(path) = kit::pick("Data files", &["dat", "ide"])
            {
                self.open(ui.ctx(), shared, path);
            }
            let (table, row) = (self.table, self.row);
            let Some(open) = &mut self.open else { return };
            if open.history.buttons(ui, &mut open.text) {
                open.tables = open.text.tables();
            }
            let name = open.tables.get(table).and_then(|t| t.rows.get(row)).map(|r| r.values[0].clone());
            if kit::command(ui, icon::COPY, "New line from this one", "For a new car, with all values of this one", name.is_some()) {
                self.copy = name;
            }
            if theme::button(ui, icon::FLOPPY_DISK, "Save", if open.history.dirty { Kind::Accent } else { Kind::Standard }).clicked() {
                match journal::quiet(|| kit::write_file(&open.path, &open.text.write())) {
                    Ok(()) => {
                        open.history.dirty = false;
                        journal::update(&open.path, &std::mem::take(&mut open.log));
                        shared.saved(&open.path);
                    }
                    Err(e) => {
                        journal::errors(&open.path, &[journal::Entry::failure(&e, &kit::file_name(&open.path))], true);
                        shared.error(e);
                    }
                }
            }
        });
    }

    fn dialog(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let Some(name) = &mut self.copy else { return };
        let answer = kit::dialog(ctx, "New line", "Add", !name.trim().is_empty(), |ui| {
            kit::text_field(ui, name, 260.0, "Name");
        });
        let Some(yes) = answer else { return };
        let name = self.copy.take().unwrap_or_default();
        let Some(open) = self.open.as_mut().filter(|_| yes) else { return };
        let Some(row) = open.tables.get(self.table).and_then(|t| t.rows.get(self.row)).cloned() else { return };
        match open.text.duplicate(&row, name.trim()) {
            Ok(()) => {
                open.log.push(format!("- {} added, with the values of {}", name.trim(), row.values[0]));
                open.tables = open.text.tables();
                self.row += 1;
                let text = open.text.clone();
                open.history.changed(&text, "");
            }
            Err(e) => shared.error(e),
        }
    }
}
