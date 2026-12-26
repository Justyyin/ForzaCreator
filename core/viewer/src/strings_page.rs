//! String Tables: the texts and names shown in the game.

use crate::{
    app::Shared,
    data::Page,
    kit::{self, History, Source, ToolPage, command, shortcut},
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, Align2, FontId, Key, Modifiers, RichText, ScrollArea, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as icon;
use forzacreator_formats::strings::{Entry, StringTable, hash};
use std::{collections::BTreeSet, path::PathBuf};

struct Open {
    source: Source,
    table: StringTable,
    history: History<StringTable>,
}

enum Question {
    New(String),
    Add { key: String, text: String },
}

#[derive(Default)]
pub struct StringsPage {
    files: Vec<Open>,
    active: usize,
    /// Indices into the entries
    selected: BTreeSet<usize>,
    anchor: usize,
    search: String,
    sort: Option<(usize, bool)>,
    view: Vec<usize>,
    refresh: bool,
    message: String,
    question: Option<Question>,
}

const COLUMNS: [&str; 4] = ["Hash ID (Hex)", "Hash ID (Dec)", "Key Name", "Content"];

/// Number under which the game's files refer to a text.
fn reference(table: u32, hash: u32) -> String {
    format!("_&{}", (table as u64) << 32 | hash as u64)
}

fn cell(entry: &Entry, table: u32, column: usize) -> String {
    match column {
        0 => format!("0x{:08X}", entry.hash),
        1 => reference(table, entry.hash),
        2 => entry.key.clone(),
        _ => entry.text.replace('\n', " "),
    }
}

impl ToolPage for StringsPage {
    fn unsaved(&self) -> Vec<kit::Unsaved> {
        let list = self.files.iter().map(|f| (f, || Ok(f.table.write())));
        list.flat_map(|(f, write)| kit::unsaved([(&f.source, &f.history, &write as _)])).collect()
    }

    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        if kit::has_extension(&path, "json") {
            let read = std::fs::read_to_string(&path).map_err(|e| e.to_string());
            return match read.and_then(|t| StringTable::from_json(&t).map_err(|e| e.0)) {
                Ok(table) => {
                    let mut history = History::new(&table);
                    history.dirty = true;
                    self.message = format!("{} entries. Save writes a new .str file.", table.entries.len());
                    self.files.push(Open { source: Source::New(format!("{}.str", table.name)), history, table });
                    self.activate(self.files.len() - 1);
                }
                Err(e) => shared.error(e),
            };
        }
        let sources = match kit::sources(&path, |name| name.ends_with(".str")) {
            Ok(sources) => sources,
            Err(e) => return shared.error(e),
        };
        if sources.is_empty() {
            return shared.error(format!("No .str files found in {}", kit::file_name(&path)));
        }
        let mut problems = Vec::new();
        for source in sources {
            if let Some(index) = self.files.iter().position(|f| f.source == source) {
                self.activate(index);
                continue;
            }
            let table = source.read().and_then(|d| StringTable::parse(&d).map_err(|e| e.to_string()));
            match table {
                Ok(table) => {
                    self.message = format!("{} entries", table.entries.len());
                    self.files.push(Open { source, history: History::new(&table), table });
                    self.activate(self.files.len() - 1);
                }
                Err(e) => problems.push(format!("{}: {e}", source.name())),
            }
        }
        if !problems.is_empty() {
            shared.error(problems.join("\n"));
        }
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            self.commands(ui, shared);
            if self.files.is_empty() {
                let rect = ui.available_rect_before_wrap();
                let text = "Drag & drop a .str file here, or use New / Open";
                theme::empty_state(ui, rect, icon::FILE_TEXT, "No string table open", text, crate::pages::OPEN_HINT);
                return;
            }
            if self.files.len() > 1 {
                self.file_list(ui);
            }
            if self.refresh {
                self.rebuild();
            }
            kit::columns(ui, &[2.4, 1.0], |ui, i| if i == 0 { self.list(ui) } else { self.editor(ui) });
        });
        self.questions(ui, shared);
    }
}

impl StringsPage {
    fn export_json(&mut self, shared: &mut Shared) {
        let Some(open) = self.files.get(self.active) else { return };
        if let Some(path) = kit::pick_save(&format!("{}.str.json", open.table.name), "JSON", "json") {
            match kit::write_file(&path, open.table.to_json().as_bytes()) {
                Ok(()) => shared.saved(&path),
                Err(e) => shared.error(e),
            }
        }
    }
    fn activate(&mut self, index: usize) {
        self.active = index;
        self.selected.clear();
        self.search.clear();
        self.sort = None;
        self.refresh = true;
    }

    fn rebuild(&mut self) {
        self.refresh = false;
        let Some(open) = self.files.get(self.active) else { return };
        let table = hash(&open.table.name);
        let term = self.search.trim().to_lowercase();
        let entries = &open.table.entries;
        self.view = (0..entries.len())
            .filter(|&i| term.is_empty() || (0..4).any(|c| cell(&entries[i], table, c).to_lowercase().contains(&term)))
            .collect();
        if let Some((column, ascending)) = self.sort {
            if column == 0 {
                self.view.sort_by_key(|&i| entries[i].hash);
            } else {
                self.view.sort_by_cached_key(|&i| cell(&entries[i], table, column).to_lowercase());
            }
            if !ascending {
                self.view.reverse();
            }
        }
        self.selected.retain(|&i| i < entries.len());
    }

    fn save(&mut self, shared: &mut Shared, choose: bool) {
        let Some(open) = self.files.get_mut(self.active) else { return };
        let mut source = open.source.clone();
        if choose || source.is_new() {
            let name = source.name();
            let name = name.trim_end_matches(".str");
            let Some(path) = kit::pick_save(&format!("{name}.str"), "Forza String Table", "str") else { return };
            source = Source::File(path);
        }
        match source.write(&open.table.write()) {
            Ok(()) => {
                self.message = format!("Saved: {}", source.name());
                open.source = source;
                open.history.dirty = false;
            }
            Err(e) => shared.error(e),
        }
    }

    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let new_key = shortcut(ui, Modifiers::COMMAND, Key::N);
        let open_key = shortcut(ui, Modifiers::COMMAND, Key::O);
        let save_as_key = shortcut(ui, Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
        let save_key = shortcut(ui, Modifiers::COMMAND, Key::S);
        let close_key = shortcut(ui, Modifiers::COMMAND, Key::W);
        let text = "Edit the texts and names the game shows (.str files): search, change, add and export entries.";
        theme::page_header(ui, "String Tables", text, |ui| {
            let loaded = self.active < self.files.len();
            if command(ui, icon::PLUS, "New", "Start a new, empty string table", true) || new_key {
                self.question = Some(Question::New(String::new()));
            }
            if (command(ui, icon::FILE_ARROW_UP, "Open", "Open a string table (.str) file", true) || open_key)
                && let Some(path) = kit::pick("String tables", &["str", "zip", "json"])
            {
                shared.remember(&path, Page::StringTables);
                self.open(&ui.ctx().clone(), shared, path);
            }
            if command(ui, icon::FLOPPY_DISK, "Save", "Save changes back to the opened file", loaded) || save_key {
                self.save(shared, false);
            }
            if command(ui, icon::FLOPPY_DISK_BACK, "Save As", "Save under a new name or location", loaded) || save_as_key {
                self.save(shared, true);
            }
            theme::separator(ui);
            if command(ui, icon::PLUS, "Add Entry", "Add a new string entry", loaded) {
                self.question = Some(Question::Add { key: String::new(), text: String::new() });
            }
            if command(ui, icon::TRASH, "Delete", "Delete the selected entries", !self.selected.is_empty()) {
                self.delete();
            }
            theme::separator(ui);
            if let Some(open) = self.files.get_mut(self.active) {
                self.refresh |= open.history.buttons(ui, &mut open.table);
                theme::separator(ui);
            }
            if command(ui, icon::EXPORT, "Export CSV", "Export the table as a CSV file", loaded) {
                self.export(shared);
            }
            if command(ui, icon::BRACKETS_CURLY, "Export JSON", "Save the table as a text file that any editor can change. Open it here again to continue", loaded) {
                self.export_json(shared);
            }
            if command(ui, icon::X, "Close", "Close the current file", loaded) || (close_key && loaded) {
                self.files.remove(self.active);
                self.activate(self.active.min(self.files.len().saturating_sub(1)));
                self.message = "File closed.".into();
            }
            let name = self.files.get(self.active).map(|f| f.source.name()).unwrap_or_default();
            kit::status(ui, &name, &self.message);
        });
    }

    fn export(&mut self, shared: &mut Shared) {
        let Some(open) = self.files.get(self.active) else { return };
        let name = open.source.name();
        let Some(path) = kit::pick_save(&format!("{}.csv", name.trim_end_matches(".str")), "CSV File", "csv") else { return };
        // The byte order mark makes spreadsheet programs read the text as UTF-8.
        match kit::write_file(&path, format!("\u{FEFF}{}", open.table.to_csv()).as_bytes()) {
            Ok(()) => shared.saved(&path),
            Err(e) => shared.error(e),
        }
    }

    fn delete(&mut self) {
        let Some(open) = self.files.get_mut(self.active) else { return };
        for &i in self.selected.iter().rev() {
            open.table.entries.remove(i);
        }
        open.history.changed(&open.table, "");
        self.message = format!("{} entries", open.table.entries.len());
        self.selected.clear();
        self.refresh = true;
    }

    fn file_list(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("Open files:");
            let label = |f: &Open| format!("{}{}", f.source.label(), if f.history.dirty { " *" } else { "" });
            let mut active = self.active;
            egui::ComboBox::from_id_salt("string-files").width(420.0).selected_text(label(&self.files[active])).show_ui(
                ui,
                |ui| {
                    for (i, file) in self.files.iter().enumerate() {
                        ui.selectable_value(&mut active, i, label(file));
                    }
                },
            );
            if active != self.active {
                self.activate(active);
            }
            if command(ui, "", "Close All", "Close every open file", true) {
                self.files.clear();
                self.message = "All files closed.".into();
            }
        });
        ui.add_space(4.0);
    }

    fn list(&mut self, ui: &mut Ui) {
        if kit::search_field(ui, &mut self.search, "Search entries...") {
            self.refresh = true;
        }
        let Some(open) = self.files.get(self.active) else { return };
        let p = palette(ui);
        let table = hash(&open.table.name);
        let total = ui.available_width();
        let widths = [130.0, 200.0, (total - 330.0) * 0.4, (total - 330.0) * 0.6];
        let (head, _) = ui.allocate_exact_size(vec2(total, 28.0), Sense::hover());
        let mut x = head.left();
        for (i, title) in COLUMNS.iter().enumerate() {
            let rect = egui::Rect::from_min_size(pos2(x, head.top()), vec2(widths[i], 28.0));
            let response = ui.interact(rect, ui.scope_id().with(("sort", i)), Sense::click());
            let arrow = match self.sort {
                Some((column, up)) if column == i => if up { " ↑" } else { " ↓" },
                _ => "",
            };
            let font = FontId::new(12.0, theme::semibold());
            ui.painter().text(rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, format!("{title}{arrow}"), font, p.secondary);
            if response.on_hover_text("Sort by this column. Click again to reverse").clicked() {
                self.sort = Some((i, !self.sort.is_some_and(|s| s == (i, true))));
                self.refresh = true;
            }
            x += widths[i];
        }
        theme::line(ui);
        let (mut click, mut menu) = (None, None);
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, 28.0, self.view.len(), |ui, rows| {
            for row in rows {
                let index = self.view[row];
                let entry = &open.table.entries[index];
                let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                if self.selected.contains(&index) || response.hovered() {
                    ui.painter().rect_filled(rect, 3.0, if self.selected.contains(&index) { p.control_hover } else { p.subtle });
                }
                let mut x = rect.left();
                for (i, width) in widths.iter().enumerate() {
                    let clip = egui::Rect::from_min_size(pos2(x, rect.top()), vec2(width - 6.0, 28.0));
                    let font = if i < 2 { FontId::monospace(12.0) } else { FontId::proportional(13.0) };
                    let text = cell(entry, table, i);
                    let painter = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
                    painter.text(clip.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, text, font, p.text);
                    x += width;
                }
                if response.clicked() {
                    click = Some((row, index));
                }
                response.context_menu(|ui| {
                    let row_text = format!("{}\t{}\t{}", cell(entry, table, 0), entry.key, entry.text);
                    for (label, text) in [
                        ("Copy Hash ID (Hex)", cell(entry, table, 0)),
                        ("Copy Hash ID (Dec)", cell(entry, table, 1)),
                        ("Copy Key Name", entry.key.clone()),
                        ("Copy Content", entry.text.clone()),
                        ("Copy Row", row_text),
                    ] {
                        if theme::menu_item(ui, icon::COPY, label).clicked() {
                            ui.ctx().copy_text(text);
                            ui.close();
                        }
                    }
                    if theme::menu_item(ui, icon::TRASH, "Delete Entry").clicked() {
                        menu = Some(index);
                        ui.close();
                    }
                });
            }
        });
        if let Some((row, index)) = click {
            let modifiers = ui.input(|i| i.modifiers);
            if modifiers.shift {
                let anchor = self.view.iter().position(|&i| i == self.anchor).unwrap_or(row);
                self.selected = self.view[anchor.min(row)..=anchor.max(row)].iter().copied().collect();
            } else if modifiers.command {
                if !self.selected.remove(&index) {
                    self.selected.insert(index);
                }
                self.anchor = index;
            } else {
                self.selected = BTreeSet::from([index]);
                self.anchor = index;
            }
        }
        if let Some(index) = menu {
            self.selected = BTreeSet::from([index]);
            self.delete();
        }
        if !self.selected.is_empty() && !ui.ctx().egui_wants_keyboard_input() {
            if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
                ui.ctx().copy_text(self.selection_text());
            }
            let pasted = ui.input(|i| i.events.iter().find_map(|e| if let egui::Event::Paste(t) = e { Some(t.clone()) } else { None }));
            if let Some(text) = pasted {
                self.paste(&text);
            }
        }
    }

    fn selection_text(&self) -> String {
        let Some(open) = self.files.get(self.active) else { return String::new() };
        let rows = self.selected.iter().map(|&i| &open.table.entries[i]);
        rows.map(|e| format!("0x{:08X}\t{}\t{}", e.hash, e.key, e.text)).collect::<Vec<_>>().join("\n")
    }

    /// Rows as they were copied: hash, key and text with tabs between.
    fn paste(&mut self, text: &str) {
        let Some(open) = self.files.get_mut(self.active) else { return };
        let mut added = 0;
        for line in text.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            let [id, key, text] = parts[..] else { continue };
            let number = u32::from_str_radix(id.trim_start_matches("0x"), 16).unwrap_or_else(|_| hash(key));
            open.table.entries.push(Entry { hash: number, key: key.into(), text: text.into() });
            added += 1;
        }
        if added > 0 {
            open.history.changed(&open.table, "");
            self.message = format!("Added {added} entries");
            self.refresh = true;
        }
    }

    fn editor(&mut self, ui: &mut Ui) {
        let p = palette(ui);
        let Some(open) = self.files.get_mut(self.active) else { return };
        if self.selected.len() != 1 {
            let count = self.selected.len();
            ui.vertical_centered(|ui| {
                ui.add_space(60.0);
                ui.label(RichText::new(icon::TEXT_AA).size(38.0).color(p.tertiary));
                if count == 0 {
                    ui.label("Select an entry to edit");
                    return;
                }
                ui.label(format!("{count} entries selected"));
                let copy = theme::button(ui, icon::COPY, "Copy Selected Rows", Kind::Standard).clicked();
                let delete = theme::button(ui, icon::TRASH, "Delete Selected Entries", Kind::Standard).clicked();
                if copy {
                    ui.ctx().copy_text(self.selection_text());
                }
                if delete {
                    self.delete();
                }
            });
            return;
        }
        let index = *self.selected.first().expect("one entry");
        let Some(entry) = open.table.entries.get_mut(index) else { return };
        let mut changed = None;
        let mut delete = false;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.label(strong("Edit Entry", 16.0));
            let width = ui.available_width();
            kit::label(ui, "HASH ID (HEX)");
            ui.add(egui::Label::new(RichText::new(format!("0x{:08X}", entry.hash)).monospace()).selectable(true));
            kit::label(ui, "HASH ID (DEC)");
            let text = reference(hash(&open.table.name), entry.hash);
            ui.add(egui::Label::new(RichText::new(text).monospace()).selectable(true));
            kit::label(ui, "KEY NAME");
            if kit::text_field(ui, &mut entry.key, width, "e.g. CAR_BMW_M3_NAME") {
                changed = Some(format!("key{index}"));
            }
            ui.add_enabled_ui(!entry.key.is_empty(), |ui| {
                if theme::button(ui, icon::ARROW_CLOCKWISE, "Recompute Hash from Key Name", Kind::Standard).clicked() {
                    entry.hash = hash(&entry.key);
                    changed = Some(String::new());
                }
            });
            kit::label(ui, "CONTENT");
            let edit = egui::TextEdit::multiline(&mut entry.text).hint_text("Display string value...").desired_rows(8);
            if ui.add(edit.desired_width(width - 20.0).margin(vec2(10.0, 8.0))).changed() {
                changed = Some(format!("text{index}"));
            }
            ui.add_space(8.0);
            delete = theme::button(ui, icon::TRASH, "Delete This Entry", Kind::Standard).clicked();
        });
        if let Some(key) = changed {
            open.history.changed(&open.table, &key);
        }
        if delete {
            self.delete();
        }
    }

    fn questions(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let ctx = ui.ctx().clone();
        let answer = match &mut self.question {
            None => return,
            Some(Question::New(name)) => kit::dialog(&ctx, "New String Table", "Create", !name.trim().is_empty(), |ui| {
                ui.label("Table name (used as the file base name and embedded in the file header):");
                let width = ui.available_width();
                kit::text_field(ui, name, width, "e.g. CarNames");
            }),
            Some(Question::Add { key, text }) => kit::dialog(&ctx, "Add Entry", "Add", !key.trim().is_empty(), |ui| {
                ui.label("Key Name (used to compute the Hash ID):");
                let width = ui.available_width();
                kit::text_field(ui, key, width, "e.g. CAR_BMW_M3_NAME");
                kit::label(ui, &format!("Hash: 0x{:08X}", hash(key.trim())));
                ui.label("Content (display string):");
                let edit = egui::TextEdit::multiline(text).hint_text("Display string value...").desired_rows(4);
                ui.add(edit.desired_width(width - 20.0).margin(vec2(10.0, 8.0)));
            }),
        };
        let Some(accepted) = answer else { return };
        let question = self.question.take();
        if !accepted {
            return;
        }
        match question {
            Some(Question::New(name)) => {
                let table = StringTable::new(name.trim());
                let source = Source::New(format!("{}.str", table.name));
                let mut history = History::new(&table);
                history.dirty = true;
                self.message = format!("New string table: {}", table.name);
                self.files.push(Open { source, history, table });
                self.activate(self.files.len() - 1);
            }
            Some(Question::Add { key, text }) => {
                let Some(open) = self.files.get_mut(self.active) else { return };
                let key = key.trim().to_owned();
                let number = hash(&key);
                if open.table.entries.iter().any(|e| e.hash == number) {
                    return shared.error(format!("An entry with the hash 0x{number:08X} already exists. The game can use only one of them."));
                }
                open.table.entries.push(Entry { hash: number, key, text });
                open.history.changed(&open.table, "");
                self.selected = BTreeSet::from([open.table.entries.len() - 1]);
                self.message = format!("Added 0x{number:08X}  ·  {} total entries", open.table.entries.len());
                self.refresh = true;
            }
            None => {}
        }
    }
}
