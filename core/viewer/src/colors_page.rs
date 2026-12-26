//! Manufacturer Colors: the factory paints of a car.

use crate::{
    app::Shared,
    data::Page,
    kit::{self, History, Source, ToolPage, command},
    theme::{self, Kind, strong},
};
use eframe::egui::{self, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    bundle::OwnedBundle,
    colors::{Colors, Entry, Group},
};
use std::path::PathBuf;

struct Open {
    source: Source,
    bundle: OwnedBundle,
    colors: Colors,
    history: History<Colors>,
}

enum Question {
    New(String),
    Parts { chosen: Vec<(String, bool)>, other: String, whole_group: bool },
}

#[derive(Clone, Copy, PartialEq)]
enum Selection {
    Group(usize),
    /// Group, second colour list, entry
    Entry(usize, bool, usize),
}

#[derive(Default)]
pub struct ColorsPage {
    file: Option<Open>,
    selected: Option<Selection>,
    question: Option<Question>,
    message: String,
}

const COMMON_PARTS: [&str; 5] = ["Body", "Hood", "Mirror", "Wing", "p_WingEndPlates"];

fn entries(group: &mut Group, secondary: bool) -> &mut Vec<Entry> {
    if secondary { &mut group.secondary } else { &mut group.entries }
}

impl ToolPage for ColorsPage {
    fn unsaved(&self) -> Vec<kit::Unsaved> {
        let Some(f) = &self.file else { return Vec::new() };
        let write = || {
            let mut bundle = f.bundle.clone();
            f.colors.store(&mut bundle).and_then(|()| bundle.write()).map_err(|e| e.to_string())
        };
        kit::unsaved([(&f.source, &f.history, &write as _)])
    }

    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        let source = Source::File(path);
        let bundle = source.read().and_then(|d| OwnedBundle::parse(&d).map_err(|e| e.to_string()));
        let bundle = match bundle {
            Ok(bundle) => bundle,
            Err(e) => return shared.error(format!("{}: {e}", source.name())),
        };
        let Some(blob) = bundle.first(forzacreator_formats::bundle::tag::MANUFACTURER_COLORS) else {
            return shared.error("File does not contain Manufacturer Colors data.");
        };
        match Colors::parse(blob) {
            Ok(colors) => {
                let history = History::new(&colors);
                self.message = format!("Blob v{}.{}", colors.version.0, colors.version.1);
                self.file = Some(Open { source, bundle, colors, history });
                self.selected = None;
            }
            Err(e) => shared.error(e.to_string()),
        }
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            self.commands(ui, shared);
            if self.file.is_none() {
                let rect = ui.available_rect_before_wrap();
                let text = "Drag & drop a ManufacturerColors.bin here, or use New / Open";
                theme::empty_state(ui, rect, icon::PALETTE, "No colour file open", text, crate::pages::OPEN_HINT);
                return;
            }
            kit::columns(ui, &[1.0, 1.6], |ui, i| if i == 0 { self.tree(ui) } else { self.details(ui) });
        });
        self.questions(ui);
    }
}

impl ColorsPage {
    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let keys = kit::file_keys(ui);
        let text = "Edit the factory paint colors a car offers and the parts they paint.";
        theme::page_header(ui, "Manufacturer Colors", text, |ui| {
            let loaded = self.file.is_some();
            if command(ui, icon::PLUS, "New", "Start a new, empty manufacturer colors file", true) || keys.new {
                self.question = Some(Question::New("2".into()));
            }
            if (command(ui, icon::FILE_ARROW_UP, "Open", "Open a manufacturer colors file", true) || keys.open)
                && let Some(path) = kit::pick("Manufacturer colors", &["bin"])
            {
                shared.remember(&path, Page::ManufacturerColors);
                self.open(&ui.ctx().clone(), shared, path);
            }
            let save = command(ui, icon::FLOPPY_DISK, "Save", "Save changes back to the opened file", loaded) || keys.save;
            let save_as = command(ui, icon::FLOPPY_DISK_BACK, "Save As", "Save under a new name or location", loaded);
            if save || save_as || keys.save_as {
                self.save(shared, save_as || keys.save_as);
            }
            theme::separator(ui);
            if let Some(file) = &mut self.file {
                if file.history.buttons(ui, &mut file.colors) {
                    self.selected = None;
                }
                if command(ui, icon::PLUS, "Add Group", "Add a new color group", true) {
                    file.colors.groups.push(Group::default());
                    self.selected = Some(Selection::Group(file.colors.groups.len() - 1));
                    file.history.changed(&file.colors, "");
                }
            }
            if command(ui, icon::X, "Close", "Close the current file", loaded) || keys.close {
                *self = Self::default();
            }
            let name = self.file.as_ref().map(|f| f.source.name()).unwrap_or_default();
            kit::status(ui, &name, &self.message);
        });
    }

    fn save(&mut self, shared: &mut Shared, choose: bool) {
        let Some(file) = &mut self.file else { return };
        let mut source = file.source.clone();
        if choose || source.is_new() {
            let Some(path) = kit::pick_save(&source.name(), "Binary File", "bin") else { return };
            source = Source::File(path);
        }
        let result = file.colors.store(&mut file.bundle).and_then(|()| file.bundle.write()).map_err(|e| e.to_string());
        match result.and_then(|data| source.write(&data)) {
            Ok(()) => {
                self.message = format!("Saved: {}", source.name());
                file.source = source;
                file.history.dirty = false;
            }
            Err(e) => shared.error(e),
        }
    }

    fn tree(&mut self, ui: &mut Ui) {
        let Some(file) = &mut self.file else { return };
        ui.label(strong("File Structure", 16.0));
        let mut changed = false;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let mut remove = None;
            for (g, group) in file.colors.groups.iter_mut().enumerate() {
                ui.push_id(g, |ui| {
                    ui.horizontal(|ui| {
                        let width = ui.available_width() - 84.0;
                        let row = ui.allocate_ui(egui::vec2(width, 30.0), |ui| {
                            let selected = self.selected == Some(Selection::Group(g));
                            kit::list_row(ui, selected, &format!("Group {g}"), "")
                        });
                        if row.inner.clicked() {
                            self.selected = Some(Selection::Group(g));
                        }
                        if theme::button(ui, icon::PLUS, "", Kind::Ghost).on_hover_text("Add Materialbin").clicked()
                            && let Some(path) = kit::pick("Materialbin", &["materialbin"])
                        {
                            group.entries.push(Entry { path: path.to_string_lossy().into_owned(), ..Entry::default() });
                            self.selected = Some(Selection::Entry(g, false, group.entries.len() - 1));
                            changed = true;
                        }
                        if theme::button(ui, icon::TRASH, "", Kind::Ghost).on_hover_text("Remove Group").clicked() {
                            remove = Some(g);
                        }
                    });
                    for secondary in [false, true] {
                        for i in 0..entries(group, secondary).len() {
                            let path = &entries(group, secondary)[i].path;
                            let name = forzacreator_formats::carbin::file_name(path);
                            let title = match (secondary, name.is_empty()) {
                                (false, true) => "[New Entry]".to_owned(),
                                (false, false) => name.to_owned(),
                                (true, true) => "[Secondary Color]".to_owned(),
                                (true, false) => format!("[Secondary] {name}"),
                            };
                            ui.horizontal(|ui| {
                                ui.add_space(22.0);
                                let here = Selection::Entry(g, secondary, i);
                                if kit::list_row(ui, self.selected == Some(here), &title, "").clicked() {
                                    self.selected = Some(here);
                                }
                            });
                        }
                    }
                });
            }
            if let Some(g) = remove {
                file.colors.groups.remove(g);
                self.selected = None;
                changed = true;
            }
        });
        if changed {
            file.history.changed(&file.colors, "");
        }
    }

    fn details(&mut self, ui: &mut Ui) {
        let Some(file) = &mut self.file else { return };
        let names_parts = file.colors.names_parts();
        let layout_with_trailer = names_parts && !file.colors.secondary_layout;
        let mut change: Option<String> = None;
        let mut remove = false;
        match self.selected {
            None => {
                ui.label("Select an entry to edit its properties");
            }
            Some(Selection::Group(g)) => {
                let Some(group) = file.colors.groups.get_mut(g) else { return };
                ui.label(strong("Group Details", 16.0));
                kit::row(ui, 160.0, "Group Name", |ui| ui.label(format!("Group {g}")));
                kit::row(ui, 160.0, "Entry Count", |ui| ui.label((group.entries.len() + group.secondary.len()).to_string()));
                if layout_with_trailer {
                    for (title, value) in [
                        ("Primary Group Preview Color", &mut group.primary_color),
                        ("Secondary Group Preview Color", &mut group.secondary_color),
                    ] {
                        kit::heading(ui, title);
                        if ui.push_id(title, |ui| kit::color(ui, value)).inner {
                            change = Some(format!("{title}{g}"));
                        }
                    }
                }
            }
            Some(Selection::Entry(g, secondary, i)) => {
                let Some(entry) = file.colors.groups.get_mut(g).and_then(|x| entries(x, secondary).get_mut(i)) else { return };
                ui.horizontal(|ui| {
                    ui.label(strong("Entry Details", 16.0));
                    remove = theme::button(ui, icon::TRASH, "Remove Entry", Kind::Ghost).clicked();
                });
                kit::label(ui, "Materialbin Path");
                let width = ui.available_width();
                if kit::text_field(ui, &mut entry.path, width, "game:\\media\\...") {
                    change = Some(format!("path{g}{i}"));
                }
                if names_parts && !secondary {
                    ui.horizontal(|ui| {
                        ui.label(strong("Parts", 14.0));
                        if theme::button(ui, icon::PLUS, "", Kind::Ghost).on_hover_text("Add Part").clicked() {
                            entry.parts.push(String::new());
                            change = Some(String::new());
                        }
                        if theme::button(ui, icon::LIST_CHECKS, "", Kind::Ghost).on_hover_text("Choose parts from a list").clicked() {
                            self.question = Some(Question::Parts { chosen: Vec::new(), other: String::new(), whole_group: false });
                        }
                    });
                    let mut gone = None;
                    for (n, part) in entry.parts.iter_mut().enumerate() {
                        ui.push_id(n, |ui| {
                            ui.horizontal(|ui| {
                                if kit::text_field(ui, part, width - 50.0, "Part name") {
                                    change = Some(format!("part{g}{i}{n}"));
                                }
                                if theme::button(ui, icon::TRASH, "", Kind::Ghost).on_hover_text("Remove this part").clicked() {
                                    gone = Some(n);
                                }
                            })
                        });
                    }
                    if let Some(n) = gone {
                        entry.parts.remove(n);
                        change = Some(String::new());
                    }
                } else if !secondary && kit::row(ui, 160.0, "Material Index Mask", |ui| kit::integer(ui, &mut entry.mask, 140.0)) {
                    change = Some(format!("mask{g}{i}"));
                }
                kit::heading(ui, "Preview Color");
                if kit::color(ui, &mut entry.color) {
                    change = Some(format!("color{g}{i}"));
                }
                if remove {
                    entries(&mut file.colors.groups[g], secondary).remove(i);
                    self.selected = Some(Selection::Group(g));
                    change = Some(String::new());
                }
            }
        }
        if let Some(key) = change {
            file.history.changed(&file.colors, &key);
        }
        self.fill_part_list();
    }

    /// Names for the list: the usual ones and all that occur in this file.
    fn fill_part_list(&mut self) {
        let (Some(file), Some(Selection::Entry(g, false, i))) = (&self.file, self.selected) else { return };
        let Some(Question::Parts { chosen, .. }) = &mut self.question else { return };
        if !chosen.is_empty() {
            return;
        }
        let mut known: Vec<String> = COMMON_PARTS.map(str::to_owned).to_vec();
        let mut from_file: Vec<&String> = file.colors.groups.iter().flat_map(|g| &g.entries).flat_map(|e| &e.parts).collect();
        from_file.sort_by_key(|n| n.to_lowercase());
        for name in from_file {
            if !name.trim().is_empty() && !known.iter().any(|k| k.eq_ignore_ascii_case(name)) {
                known.push(name.clone());
            }
        }
        let current = &file.colors.groups[g].entries[i].parts;
        *chosen = known.into_iter().map(|n| (n.clone(), current.iter().any(|c| c.eq_ignore_ascii_case(&n)))).collect();
    }

    fn questions(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let group = if let Some(Selection::Entry(g, ..)) = self.selected { g } else { 0 };
        let answer = match &mut self.question {
            None => return,
            Some(Question::New(version)) => kit::dialog(&ctx, "New Manufacturer Colors", "Create", true, |ui| {
                ui.label("Which game is the file for?");
                ui.radio_value(version, "1".into(), "Forza Horizon 3 to 5 (version 1)");
                ui.radio_value(version, "2".into(), "Forza Horizon 6 (version 2)");
            }),
            Some(Question::Parts { chosen, other, whole_group }) => kit::dialog(&ctx, "Choose Parts", "Apply", true, |ui| {
                for (name, on) in chosen.iter_mut() {
                    ui.checkbox(on, name.as_str());
                }
                let width = ui.available_width();
                kit::text_field(ui, other, width, "Other part (optional)");
                ui.checkbox(whole_group, format!("Apply to every entry in Group {group}"));
            }),
        };
        let Some(accepted) = answer else { return };
        let question = self.question.take().filter(|_| accepted);
        match question {
            Some(Question::New(version)) => {
                let mut colors = Colors::new(version.parse().unwrap_or(2));
                colors.version.1 = 0;
                let mut history = History::new(&colors);
                history.dirty = true;
                let bundle = OwnedBundle { version: (1, 1), blobs: Vec::new() };
                self.message = format!("Blob v{}.0", colors.version.0);
                self.file = Some(Open { source: Source::New("ManufacturerColors.bin".into()), bundle, colors, history });
                self.selected = Some(Selection::Group(0));
            }
            Some(Question::Parts { chosen, other, whole_group }) => {
                let (Some(file), Some(Selection::Entry(g, _, i))) = (&mut self.file, self.selected) else { return };
                let mut parts: Vec<String> = chosen.into_iter().filter(|c| c.1).map(|c| c.0).collect();
                if !other.trim().is_empty() {
                    parts.push(other.trim().to_owned());
                }
                for (n, entry) in file.colors.groups[g].entries.iter_mut().enumerate() {
                    if n == i || whole_group {
                        entry.parts = parts.clone();
                    }
                }
                file.history.changed(&file.colors, "");
            }
            None => {}
        }
    }
}
