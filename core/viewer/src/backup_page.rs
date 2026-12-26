//! Backups: every copy the app made before it changed a file, and the way back.

use crate::{
    app::Shared,
    kit::{self, ToolPage, command},
    store::{self, Backup},
    theme::{self, Kind},
};
use eframe::egui::{self, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use std::{collections::BTreeSet, path::PathBuf};

enum Question {
    Restore,
    /// Names in the backup folder
    Delete(Vec<String>),
}

#[derive(Default)]
pub struct BackupPage {
    list: Option<Vec<Backup>>,
    selected: BTreeSet<String>,
    search: String,
    question: Option<Question>,
    message: String,
}

const DAY: u64 = 24 * 60 * 60;

pub fn size_text(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.0} KB", bytes as f64 / 1024.0),
        1_048_576..1_073_741_824 => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
        _ => format!("{:.2} GB", bytes as f64 / 1_073_741_824.0),
    }
}

pub fn age_text(time: u64) -> String {
    match store::now().saturating_sub(time) / 60 {
        0 => "just now".into(),
        n @ 1..60 => format!("{n} min ago"),
        n @ 60..1440 => format!("{} h ago", n / 60),
        n => format!("{} days ago", n / 1440),
    }
}

impl ToolPage for BackupPage {
    fn open(&mut self, _ctx: &egui::Context, _shared: &mut Shared, _path: PathBuf) {}

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let list = self.list.get_or_insert_with(store::backups).clone();
        let chosen: Vec<&Backup> = list.iter().filter(|b| self.selected.contains(&b.file)).collect();
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            let text = "Every file is copied here before the app changes it for the first time in a session. Restore brings a copy back.";
            theme::page_header(ui, "Backups", text, |ui| {
                if command(ui, icon::ARROW_COUNTER_CLOCKWISE, "Restore", "Put the selected copies back where they came from", !chosen.is_empty()) {
                    self.question = Some(Question::Restore);
                }
                if command(ui, icon::FLOPPY_DISK, "Save As", "Save a copy of the selected backup in another place", chosen.len() == 1)
                    && let Some(target) = rfd::FileDialog::new().set_file_name(chosen[0].name()).save_file()
                {
                    match store::restore(chosen[0], &target) {
                        Ok(()) => shared.saved(&target),
                        Err(e) => shared.error(e),
                    }
                }
                theme::separator(ui);
                if command(ui, icon::TRASH, "Delete", "Delete the selected copies", !chosen.is_empty()) {
                    self.question = Some(Question::Delete(chosen.iter().map(|b| b.file.clone()).collect()));
                }
                let old: Vec<String> = list.iter().filter(|b| store::now().saturating_sub(b.time) > 30 * DAY).map(|b| b.file.clone()).collect();
                if command(ui, icon::BROOM, "Delete old ones", "Delete all copies that are older than 30 days", !old.is_empty()) {
                    self.question = Some(Question::Delete(old));
                }
                theme::separator(ui);
                if command(ui, icon::FOLDER_OPEN, "Open folder", "Show the backup folder", true) {
                    let folder = store::backups_folder();
                    let _ = std::fs::create_dir_all(&folder);
                    (shared.platform.open)(folder.as_os_str());
                }
                if command(ui, icon::ARROWS_CLOCKWISE, "Refresh", "Read the folder again", true) {
                    self.list = None;
                }
                let total: u64 = list.iter().map(|b| b.size).sum();
                kit::status(ui, &format!("{} copies, {}", list.len(), size_text(total)), &self.message);
            });
            if list.is_empty() {
                let rect = ui.available_rect_before_wrap();
                let text = "As soon as a tool changes one of your files, the original appears here.";
                return theme::empty_state(ui, rect, icon::CLOCK_COUNTER_CLOCKWISE, "No backups yet", text, "");
            }
            kit::search_field(ui, &mut self.search, "Search by name or folder");
            let term = self.search.trim().to_lowercase();
            let place = |b: &Backup| b.path.as_ref().map_or("Origin unknown, use Save As".into(), |p| p.display().to_string());
            let shown: Vec<&Backup> = list.iter().filter(|b| format!("{} {}", b.name(), place(b)).to_lowercase().contains(&term)).collect();
            ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, shown.len(), |ui, rows| {
                for b in &shown[rows] {
                    let detail = format!("{}  ·  {}  ·  {}", age_text(b.time), size_text(b.size), place(b));
                    if kit::list_row(ui, self.selected.contains(&b.file), &b.name(), &detail).clicked() {
                        let several = ui.input(|i| i.modifiers.command || i.modifiers.shift);
                        if !several {
                            self.selected.clear();
                        }
                        if !self.selected.remove(&b.file) {
                            self.selected.insert(b.file.clone());
                        }
                    }
                }
            });
        });
        self.ask(ui.ctx(), shared, &chosen);
    }
}

impl BackupPage {
    fn ask(&mut self, ctx: &egui::Context, shared: &mut Shared, chosen: &[&Backup]) {
        let Some(question) = &self.question else { return };
        let answer = match question {
            Question::Restore => {
                let known = chosen.iter().filter(|b| b.path.is_some()).count();
                kit::dialog(ctx, "Restore backups", "Restore", known > 0, |ui| {
                    ui.label("The files are replaced by these copies. What is there now becomes a backup first.");
                    for b in chosen {
                        let place = b.path.as_ref().map_or("Origin unknown, use Save As".into(), |p| p.display().to_string());
                        theme::caption(ui, place, 12.0);
                    }
                })
            }
            Question::Delete(files) => kit::dialog(ctx, "Delete backups", "Delete", true, |ui| {
                ui.label(format!("{} copies are deleted. This cannot be undone.", files.len()));
            }),
        };
        let Some(answer) = answer else { return };
        let question = self.question.take().expect("asked above");
        if !answer {
            return;
        }
        match question {
            Question::Restore => {
                // The oldest copy of a file last, so it is the one that stays.
                let mut done = 0;
                for b in chosen {
                    let Some(path) = &b.path else { continue };
                    if let Err(e) = store::restore(b, path) {
                        shared.error(e);
                        break;
                    }
                    shared.saved(path);
                    done += 1;
                }
                self.message = format!("{done} files restored");
            }
            Question::Delete(files) => {
                // Only names of the list that was read from this folder
                let gone = files.iter().filter(|f| std::fs::remove_file(store::backups_folder().join(f)).is_ok()).count();
                self.message = format!("{gone} copies deleted");
            }
        }
        self.selected.clear();
        self.list = None;
    }
}

/// Shown at the start when an earlier run left unsaved work behind. Returns true when it was answered.
pub fn recover_dialog(ui: &mut Ui, shared: &mut Shared, entries: &[crate::recovery::Entry]) -> bool {
    use crate::recovery;
    ui.set_width(480.0);
    ui.label(theme::strong("Unsaved work found", 20.0));
    ui.label("The app was closed before these documents were saved:");
    ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
        for e in entries {
            let detail = format!("{}  ·  {}  ·  {}", e.page.tool().title, age_text(e.time), if e.from.is_empty() { "new" } else { &e.from });
            kit::list_row(ui, false, &e.name, &detail);
        }
    });
    theme::caption(ui, "Recover opens copies. Use Save As to put them in place; your files stay untouched until then.", 12.0);
    ui.add_space(8.0);
    let mut answered = false;
    ui.horizontal(|ui| {
        if theme::button(ui, icon::ARROW_COUNTER_CLOCKWISE, "Recover", Kind::Accent).clicked() {
            answered = true;
            match recovery::recover(entries) {
                Ok(files) => {
                    if let Some((_, path)) = files.first() {
                        shared.saved(path);
                    }
                    files.into_iter().filter(|f| !kit::has_extension(&f.1, "json")).for_each(|(page, path)| shared.later(page, path));
                    if entries.iter().any(|e| e.name.ends_with(".json")) {
                        shared.status = "The lights were recovered as a layout. Open the car in the Light Editor and use Load layout.".into();
                    }
                }
                Err(e) => shared.error(e),
            }
        }
        if theme::button(ui, icon::TRASH, "Delete them", Kind::Standard).clicked() {
            recovery::discard(entries);
            answered = true;
        }
        answered |= theme::button(ui, "", "Ask again next time", Kind::Ghost).clicked();
    });
    answered
}
