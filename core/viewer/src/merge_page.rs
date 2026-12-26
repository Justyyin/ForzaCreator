//! Merging: a database or game file after an update, and widebody kits of another database.

use crate::{
    app::Shared,
    database_pages::{FILES, Shop, nothing_open},
    kit::{self, Job, ToolPage},
    theme::{self, Kind, caption, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use forzacreator_formats::merge::Merge;
use forzacreator_gamedb::{
    kits::KitOffer,
    merge::{Report, merge},
    names,
};
use std::{collections::BTreeSet, path::PathBuf};

const ASSETS: &[&str] = &["str", "xml", "txt"];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum View {
    #[default]
    Database,
    File,
    Kits,
}
const VIEWS: [(View, &str); 3] = [(View::Database, "Database"), (View::File, "Game File"), (View::Kits, "Widebody Kits")];

#[derive(Default)]
pub struct MergePage {
    view: View,
    /// New version, modded file and the version the mod was made for
    files: [Option<PathBuf>; 3],
    job: Option<(PathBuf, Job<Result<Report, String>>)>,
    report: Option<Report>,
    /// Tables that stay as they are in the new version
    leave: BTreeSet<String>,
    assets: [Option<PathBuf>; 3],
    asset: Option<Merge>,
    donor: Option<PathBuf>,
    offers: Vec<KitOffer>,
    filter: String,
    car: Option<i64>,
    replace: bool,
}

/// Three files to choose; true after a change
fn choose(ui: &mut Ui, texts: [(&str, &str); 3], files: &mut [Option<PathBuf>; 3], kind: &str, extensions: &[&str]) -> bool {
    let mut changed = false;
    for ((title, text), file) in texts.iter().zip(files) {
        ui.label(strong(*title, 14.0));
        caption(ui, *text, 12.0);
        ui.horizontal(|ui| {
            if theme::button(ui, icon::FOLDER_OPEN, "Choose", Kind::Standard).clicked()
                && let Some(path) = kit::pick(kind, extensions)
            {
                *file = Some(path);
                changed = true;
            }
            if file.is_some() && theme::button(ui, icon::X, "", Kind::Ghost).on_hover_text("Leave out").clicked() {
                *file = None;
                changed = true;
            }
            let name = file.as_deref().map_or("Not chosen".into(), kit::file_name);
            ui.add(egui::Label::new(name).truncate());
        });
        ui.add_space(8.0);
    }
    changed
}

impl MergePage {
    fn poll(&mut self, shared: &mut Shared) {
        let Some(done) = self.job.as_ref().and_then(|j| j.1.poll()) else { return };
        let path = self.job.take().map(|j| j.0).unwrap_or_default();
        match done.and_then(|r| r) {
            Ok(report) => {
                shared.saved(&path);
                self.report = Some(report);
            }
            Err(e) => shared.error(e),
        }
    }

    fn database(&mut self, ui: &mut Ui) {
        kit::columns(ui, &[1.0, 1.2], |ui, i| if i == 0 { self.database_files(ui) } else { self.database_report(ui) });
    }

    fn database_files(&mut self, ui: &mut Ui) {
        let texts = [
            ("1. New database of the game", "The untouched, decrypted database after the update"),
            ("2. Your modded database", "The one with your changes"),
            ("3. Old untouched database", "The version your mod was made for. Without it only new rows are added"),
        ];
        if choose(ui, texts, &mut self.files, "Database", FILES) {
            (self.report, self.leave) = (None, BTreeSet::new());
        }
        if !self.leave.is_empty() {
            caption(ui, format!("{} tables stay as they are in the new version. Merge again to use that.", self.leave.len()), 12.0);
        }
        let ready = self.files[0].is_some() && self.files[1].is_some() && self.job.is_none();
        ui.add_enabled_ui(ready, |ui| {
            if theme::button(ui, icon::GIT_MERGE, "Merge", Kind::Accent).clicked()
                && let ([Some(new), Some(modded), old], Some(output)) = (self.files.clone(), kit::pick_save("gamedbRC_merged.sqlite", "Database", "sqlite"))
            {
                let (target, leave) = (output.clone(), self.leave.clone());
                let work = move || merge(&new, &modded, old.as_deref(), &leave, &target).map_err(|e| e.0);
                (self.job, self.report) = (Some((output, Job::start(ui.ctx(), work))), None);
            }
        });
        if self.job.is_some() {
            ui.spinner();
        }
    }

    fn database_report(&mut self, ui: &mut Ui) {
        let Some(report) = &self.report else {
            ui.label("The result appears here.");
            return;
        };
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.label(strong(format!("{} tables changed", report.tables.len()), 15.0));
            caption(ui, "Untick tables that should stay as they are in the new version, then merge again.", 12.0);
            for (table, [added, changed, removed]) in &report.tables {
                let mut take = !self.leave.contains(table);
                if ui.checkbox(&mut take, format!("{table}: {added} added, {changed} changed, {removed} removed")).changed() {
                    if take { self.leave.remove(table) } else { self.leave.insert(table.clone()) };
                }
            }
            if !report.conflicts.is_empty() {
                ui.add_space(8.0);
                ui.label(strong(format!("{} values were changed by both; yours were kept", report.conflicts.len()), 15.0));
                for text in report.conflicts.iter().take(500) {
                    ui.add(egui::Label::new(RichText::new(text).size(12.0)).wrap());
                }
            }
            for text in &report.notes {
                ui.add(egui::Label::new(RichText::new(text).size(12.0)).wrap());
            }
            for text in &report.skipped {
                ui.add(egui::Label::new(RichText::new(text).size(12.0).color(palette(ui).critical)).wrap());
            }
        });
    }

    fn game_file(&mut self, ui: &mut Ui, shared: &mut Shared) {
        kit::columns(ui, &[1.0, 1.2], |ui, i| {
            if i == 0 {
                caption(ui, "String tables (.str), zipmanifest.xml and AnimResourceConfig.txt. Encrypted files have to be decrypted first.", 12.0);
                ui.add_space(6.0);
                let texts = [
                    ("1. New file of the game", "The untouched file after the update"),
                    ("2. Your modded file", "The one with your changes"),
                    ("3. Old untouched file", "The version your mod was made for. Without it every difference is a question"),
                ];
                if choose(ui, texts, &mut self.assets, "Game file", ASSETS) {
                    self.compare(shared);
                }
                let Some(merge) = &self.asset else { return };
                ui.label(format!("{} added, {} changed, {} removed", merge.added, merge.changed, merge.removed));
                if theme::button(ui, icon::GIT_MERGE, "Save merged file", Kind::Accent).clicked()
                    && let Some(new) = &self.assets[0]
                {
                    let extension = new.extension().unwrap_or_default().to_string_lossy().into_owned();
                    if let Some(path) = kit::pick_save(&kit::file_name(new), "Game file", &extension) {
                        let own = self.assets.iter().flatten().any(|p| p == &path);
                        let done = if own { Err("Choose a new name or folder. The sources are never overwritten.".into()) } else { merge.write().map_err(|e| e.0) };
                        match done.and_then(|data| kit::write_file(&path, &data)) {
                            Ok(()) => shared.saved(&path),
                            Err(e) => shared.error(e),
                        }
                    }
                }
                return;
            }
            let Some(merge) = &mut self.asset else {
                ui.label("Choose the new file and yours. Differences appear here.");
                return;
            };
            ui.label(strong(format!("{} questions", merge.conflicts.len()), 15.0));
            if merge.conflicts.is_empty() {
                caption(ui, "Nothing was changed by both sides.", 12.0);
                return;
            }
            ui.horizontal(|ui| {
                for (text, keep) in [("Take all of the mod", true), ("Take all of the update", false)] {
                    if theme::button(ui, "", text, Kind::Ghost).clicked() {
                        merge.conflicts.iter_mut().for_each(|c| c.keep_mod = keep);
                    }
                }
            });
            ScrollArea::vertical().auto_shrink(false).show_rows(ui, 74.0, merge.conflicts.len(), |ui, rows| {
                for c in &mut merge.conflicts[rows] {
                    ui.allocate_ui(egui::vec2(ui.available_width(), 74.0), |ui| {
                        ui.set_min_height(70.0);
                        ui.add(egui::Label::new(strong(&c.name, 13.0)).truncate());
                        for (keep, title, text) in [(false, "Update", &c.update), (true, "Mod", &c.modded)] {
                            ui.horizontal(|ui| {
                                ui.radio_value(&mut c.keep_mod, keep, title);
                                ui.add(egui::Label::new(RichText::new(text.replace('\n', " ")).size(12.0)).truncate());
                            });
                        }
                    });
                }
            });
        });
    }

    fn compare(&mut self, shared: &mut Shared) {
        self.asset = None;
        let [Some(new), Some(modded), old] = &self.assets else { return };
        let read = |path: &PathBuf| std::fs::read(path).map_err(|e| format!("{}: {e}", kit::file_name(path)));
        let work = || {
            let old = old.as_ref().map(read).transpose()?;
            Merge::new(&read(new)?, &read(modded)?, old.as_deref()).map_err(|e| e.0)
        };
        match work() {
            Ok(merge) => self.asset = Some(merge),
            Err(e) => shared.error(e),
        }
    }

    fn kits(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if shared.shop.database.is_none() {
            caption(ui, "Kits go into the database that is open in the Car Editor.", 13.0);
            return nothing_open(ui);
        }
        kit::columns(ui, &[1.0], |ui, _| {
            caption(ui, "Takes over the widebody kits and body parts of one car from another database of the same game. The files of the kit in the car ZIP are not part of it.", 12.0);
            ui.horizontal(|ui| {
                if theme::button(ui, icon::FOLDER_OPEN, "Choose other database", Kind::Standard).clicked()
                    && let Some(path) = kit::pick("Database", FILES)
                {
                    self.donor = Some(path);
                    self.read_offers(shared);
                }
                ui.label(self.donor.as_deref().map_or("Not chosen".into(), kit::file_name));
            });
            if self.donor.is_none() {
                return;
            }
            ui.horizontal(|ui| {
                ui.scope(|ui| {
                    ui.set_max_width(300.0);
                    kit::search_field(ui, &mut self.filter, "Search a car");
                });
                ui.checkbox(&mut self.replace, "Replace").on_hover_text("Also takes parts that the open database has with other values");
                let ready = self.car.is_some();
                if kit::command(ui, icon::DOWNLOAD_SIMPLE, "Take over", "Copies the kits and parts of the chosen car", ready)
                    && let (Some(car), Some(donor)) = (self.car, self.donor.clone())
                    && let Some(rows) = Shop::change(shared, "", |db| db.import_kits(&donor, car, self.replace))
                {
                    self.read_offers(shared);
                    shared.status = if rows == 0 { "Everything was here already.".into() } else { format!("{rows} rows were taken over.") };
                }
            });
            let wanted = self.filter.to_lowercase();
            let shown: Vec<(&KitOffer, String)> = self.offers.iter().map(|o| (o, names::friendly(&o.media))).filter(|(o, n)| format!("{n} {}", o.media).to_lowercase().contains(&wanted)).collect();
            if shown.is_empty() {
                caption(ui, "No car with kits or further body parts was found.", 12.0);
            }
            ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, shown.len(), |ui, rows| {
                for (offer, name) in &shown[rows] {
                    let detail = format!("{} kits, {} of them new, {} new parts for the normal body", offer.kits, offer.new_kits, offer.new_parts);
                    if kit::list_row(ui, self.car == Some(offer.car), name, &detail).clicked() {
                        self.car = Some(offer.car);
                    }
                }
            });
        });
    }

    fn read_offers(&mut self, shared: &mut Shared) {
        let (Some(donor), Some(db)) = (&self.donor, shared.shop.database.as_mut()) else { return };
        match db.kit_offers(donor) {
            Ok(offers) => self.offers = offers,
            Err(e) => {
                (self.donor, self.offers, self.car) = (None, Vec::new(), None);
                shared.error(e.0);
            }
        }
    }
}

impl ToolPage for MergePage {
    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        self.poll(shared);
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            theme::page_header(ui, "Merge", "Keep your mods after a game update, and take widebody kits from another database.", |ui| {
                for (view, name) in VIEWS {
                    if kit::pivot(ui, self.view == view, name) {
                        self.view = view;
                    }
                }
            });
            match self.view {
                View::Database => self.database(ui),
                View::File => self.game_file(ui, shared),
                View::Kits => self.kits(ui, shared),
            }
        });
    }
    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        let Ok(folder) = std::env::var("FORZACREATOR_MERGE") else { return };
        let file = |n: &str| Some(PathBuf::from(format!("{folder}/{n}")));
        self.view = View::File;
        self.assets = [file("new.str"), file("mod.str"), file("old.str")];
        let read = |i: usize| std::fs::read(self.assets[i].as_ref().unwrap()).unwrap();
        self.asset = Merge::new(&read(0), &read(1), Some(&read(2))).ok();
    }
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        let asset = ASSETS.iter().any(|e| kit::has_extension(&path, e));
        let files = if asset { &mut self.assets } else { &mut self.files };
        self.view = if asset { View::File } else { View::Database };
        if let Some(free) = files.iter_mut().find(|f| f.is_none()) {
            *free = Some(path);
        }
        if asset {
            self.compare(shared);
        }
    }
}
