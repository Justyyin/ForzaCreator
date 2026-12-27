//! IMG archives of San Andreas: looking inside, taking out, putting in, renaming and rebuilding.

use crate::{
    app::Shared,
    data::Page,
    kit::{self, Job, ToolPage},
    theme::{self, Kind, palette},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use torqsmith_formats::gtasa::img::{Change, Img, valid_name};
use std::{collections::BTreeSet, path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicU32, Ordering}}};

#[derive(Clone, PartialEq, Debug)]
struct Row {
    name: String,
    size: u64,
    /// New or replaced, not saved yet
    new: bool,
}

const KINDS: [(&str, &str); 6] = [("", "All"), ("dff", "Models"), ("txd", "Textures"), ("col", "Collisions"), ("ifp", "Animations"), ("ipl", "Placements")];

#[derive(Default)]
pub struct ArchivePage {
    img: Option<Arc<Img>>,
    changes: Vec<Change>,
    rows: Vec<Row>,
    search: String,
    kind: usize,
    chosen: BTreeSet<String>,
    rename: Option<(String, String)>,
    writing: Option<Job<Result<PathBuf, String>>>,
    progress: Arc<AtomicU32>,
}

/// The files as they will be after the changes
fn rows(img: &Img, changes: &[Change]) -> Vec<Row> {
    let mut rows: Vec<Row> = img.entries.iter().map(|e| Row { name: e.name.clone(), size: e.size, new: false }).collect();
    for change in changes {
        let at = |rows: &[Row], name: &str| rows.iter().position(|r| r.name.eq_ignore_ascii_case(name));
        match change {
            Change::Put(name, data) => {
                let row = Row { name: name.clone(), size: data.len() as u64, new: true };
                match at(&rows, name) {
                    Some(i) => rows[i] = Row { name: rows[i].name.clone(), ..row },
                    None => rows.push(row),
                }
            }
            Change::Remove(name) => {
                if let Some(i) = at(&rows, name) {
                    rows.remove(i);
                }
            }
            Change::Rename(name, new) => {
                if let Some(i) = at(&rows, name) {
                    rows[i] = Row { name: new.clone(), new: true, ..rows[i].clone() };
                }
            }
        }
    }
    rows
}

/// The data of a file, from the changes or the archive
fn data(img: &Img, changes: &[Change], name: &str) -> Result<Vec<u8>, String> {
    let mut name = name.to_owned();
    for change in changes.iter().rev() {
        match change {
            Change::Put(n, data) if n.eq_ignore_ascii_case(&name) => return Ok(data.clone()),
            Change::Rename(old, new) if new.eq_ignore_ascii_case(&name) => name.clone_from(old),
            _ => {}
        }
    }
    img.read(&name).map_err(|e| e.to_string())
}

impl ToolPage for ArchivePage {
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        if self.img.is_some() && !kit::has_extension(&path, "img") {
            return self.put(shared, &[path]);
        }
        match Img::open(&path) {
            Ok(img) => {
                shared.status = format!("{} files in {}", img.entries.len(), kit::file_name(&path));
                *self = Self { rows: rows(&img, &[]), img: Some(Arc::new(img)), ..Self::default() };
            }
            Err(e) => shared.error(e.to_string()),
        }
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(result) = self.writing.as_ref().and_then(Job::poll) {
            self.writing = None;
            match result.and_then(|r| r) {
                Ok(path) => {
                    shared.saved(&path);
                    self.open(ui.ctx(), shared, path);
                }
                Err(e) => shared.error(e),
            }
        }
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            theme::page_header(ui, "IMG Archives", "Files of San Andreas. Changes go into a new archive; the opened one stays.", |_| {});
            self.commands(ui, shared);
            ui.add_space(6.0);
            self.list(ui, shared);
        });
        self.dialogs(ui.ctx());
    }
}

impl ArchivePage {
    fn put(&mut self, shared: &mut Shared, files: &[PathBuf]) {
        for file in files {
            let name = kit::file_name(file);
            if !valid_name(&name) {
                shared.error(format!("\"{name}\" is no name for a file in an archive. It may have 23 letters at most, and no spaces."));
                continue;
            }
            match std::fs::read(file) {
                Ok(data) => self.changes.push(Change::Put(name, data)),
                Err(e) => shared.error(format!("{}: {e}", file.display())),
            }
        }
        self.fill();
    }

    fn fill(&mut self) {
        if let Some(img) = &self.img {
            self.rows = rows(img, &self.changes);
            self.chosen.retain(|c| self.rows.iter().any(|r| r.name == *c));
        }
    }

    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let (open, free, some) = (self.img.is_some(), self.writing.is_none(), !self.chosen.is_empty());
        ui.horizontal_wrapped(|ui| {
            if kit::command(ui, icon::FOLDER_OPEN, "Open", "An .img of San Andreas, such as models/gta3.img", free)
                && let Some(path) = kit::pick("Archives", &["img"])
            {
                self.img = None;
                self.open(ui.ctx(), shared, path);
            }
            if kit::command(ui, icon::CUBE, "View in 3D", "Opens the model with its textures", self.chosen.iter().any(|c| c.to_lowercase().ends_with(".dff") || c.to_lowercase().ends_with(".col"))) {
                self.view(shared, Page::SaViewer);
            }
            if kit::command(ui, icon::PAINT_BUCKET, "Open in the studio", "Paint, rims, pictures and more", self.chosen.iter().any(|c| c.to_lowercase().ends_with(".dff"))) {
                self.view(shared, Page::SaStudio);
            }
            if kit::command(ui, icon::EXPORT, "Extract", "Saves the chosen files", some)
                && let Some(folder) = rfd::FileDialog::new().pick_folder()
            {
                self.extract(shared, &folder);
            }
            if kit::command(ui, icon::PLUS, "Add or replace", "Files with the name of one in the archive take its place", open && free) {
                let files = kit::pick_many("Files", &["dff", "txd", "col", "ifp", "ipl", "dat", "rrr", "scm"]);
                self.put(shared, &files);
            }
            if kit::command(ui, icon::PENCIL_SIMPLE, "Rename", "Another name in the archive", self.chosen.len() == 1) {
                self.rename = self.chosen.first().map(|c| (c.clone(), c.clone()));
            }
            if kit::command(ui, icon::TRASH, "Remove", "Leaves the chosen files out of the new archive", some && free) {
                self.changes.extend(std::mem::take(&mut self.chosen).into_iter().map(Change::Remove));
                self.fill();
            }
            if kit::command(ui, icon::ARROW_U_UP_LEFT, "Undo", "Takes the last change back", !self.changes.is_empty() && free) {
                self.changes.pop();
                self.fill();
            }
            ui.add_enabled_ui(!self.changes.is_empty() && free, |ui| {
                if theme::button(ui, icon::FLOPPY_DISK, "Save as", Kind::Accent).clicked() {
                    self.save(ui.ctx(), shared);
                }
            });
        });
        if self.writing.is_some() {
            let done = f32::from_bits(self.progress.load(Ordering::Relaxed));
            ui.add(egui::ProgressBar::new(done).text("Writing the archive"));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    fn save(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let Some(img) = self.img.clone() else { return };
        let Some(target) = kit::pick_save(&kit::file_name(&img.path), "Archives", "img") else { return };
        if target == img.path {
            return shared.error("Choose another name or folder. The opened archive is read while the new one is written.");
        }
        let (changes, progress) = (self.changes.clone(), self.progress.clone());
        progress.store(0, Ordering::Relaxed);
        self.writing = Some(Job::start(ctx, move || {
            // A half archive never stands under the final name.
            let part = target.with_extension("part");
            let done = img.rebuild(&changes, &part, &|p| progress.store(p.to_bits(), Ordering::Relaxed)).map_err(|e| e.to_string());
            let done = done.and_then(|()| std::fs::rename(&part, &target).map_err(|e| e.to_string()));
            if done.is_err() {
                let _ = std::fs::remove_file(&part);
            }
            done.map(|()| target)
        }));
    }

    fn extract(&mut self, shared: &mut Shared, folder: &Path) {
        let Some(img) = &self.img else { return };
        let mut done = 0;
        for name in &self.chosen {
            match data(img, &self.changes, name).and_then(|d| kit::write_file(&folder.join(name), &d)) {
                Ok(()) => done += 1,
                Err(e) => return shared.error(e),
            }
        }
        shared.status = format!("{done} files saved to {}", folder.display());
    }

    /// Takes the model and its textures out and opens them.
    fn view(&mut self, shared: &mut Shared, page: Page) {
        let Some(img) = &self.img else { return };
        let Some(name) = self.chosen.iter().find(|c| [".dff", ".col"].iter().any(|e| c.to_lowercase().ends_with(e)) && (page == Page::SaViewer || c.to_lowercase().ends_with(".dff"))) else { return };
        let folder = super::work().join("Opened").join(name.rsplit_once('.').map_or(name.as_str(), |n| n.0));
        let mut files = vec![name.clone()];
        let stem = name.rsplit_once('.').map_or("", |n| n.0);
        files.extend(self.rows.iter().filter(|r| r.name.eq_ignore_ascii_case(&format!("{stem}.txd"))).map(|r| r.name.clone()));
        let result = std::fs::create_dir_all(&folder).map_err(|e| e.to_string()).and_then(|()| files.iter().try_for_each(|f| kit::write_file(&folder.join(f), &data(img, &self.changes, f)?)));
        match result {
            Ok(()) => shared.open_in(page, folder.join(name)),
            Err(e) => shared.error(e),
        }
    }

    fn list(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if self.img.is_none() {
            let rect = ui.available_rect_before_wrap();
            return theme::empty_state(ui, rect, icon::ARCHIVE, "No archive open", "Open an .img of San Andreas, or drop it here.", "Archives are read as they are. The game does not have to be installed.");
        }
        ui.horizontal(|ui| {
            for (i, (_, name)) in KINDS.iter().enumerate() {
                if ui.selectable_label(self.kind == i, *name).clicked() {
                    self.kind = i;
                }
            }
        });
        kit::search_field(ui, &mut self.search, "Search files");
        let (search, end) = (self.search.trim().to_lowercase(), format!(".{}", KINDS[self.kind].0));
        let found: Vec<&Row> = self.rows.iter().filter(|r| { let n = r.name.to_lowercase(); n.contains(&search) && (self.kind == 0 || n.ends_with(&end)) }).collect();
        ui.label(RichText::new(format!("{} of {} files, {} changes not saved", found.len(), self.rows.len(), self.changes.len())).size(11.0).color(palette(ui).secondary));
        let (mut click, mut open) = (None, None);
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, found.len(), |ui, range| {
            for row in &found[range] {
                let detail = format!("{} KB{}", row.size.div_ceil(1024), if row.new { "  ·  changed" } else { "" });
                let response = kit::list_row(ui, self.chosen.contains(&row.name), &row.name, &detail);
                if response.clicked() {
                    click = Some(row.name.clone());
                }
                if response.double_clicked() {
                    open = Some(row.name.clone());
                }
            }
        });
        if let Some(name) = click {
            let more = ui.input(|i| i.modifiers.command || i.modifiers.shift);
            if !more {
                self.chosen.clear();
            }
            if !self.chosen.remove(&name) || !more {
                self.chosen.insert(name);
            }
        }
        if let Some(name) = open {
            self.chosen = BTreeSet::from([name.clone()]);
            if name.to_lowercase().ends_with(".txd") {
                let (Some(img), folder) = (&self.img, super::work().join("Opened")) else { return };
                let done = data(img, &self.changes, &name).and_then(|d| std::fs::create_dir_all(&folder).map_err(|e| e.to_string()).and_then(|()| kit::write_file(&folder.join(&name), &d)));
                match done {
                    Ok(()) => shared.open_in(Page::SaTextures, folder.join(&name)),
                    Err(e) => shared.error(e),
                }
            } else {
                self.view(shared, Page::SaViewer);
            }
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some((old, new)) = &mut self.rename else { return };
        let taken = self.rows.iter().any(|r| r.name.eq_ignore_ascii_case(new)) && !new.eq_ignore_ascii_case(old);
        let answer = kit::dialog(ctx, "Rename", "Rename", valid_name(new) && !taken && old != new, |ui| {
            kit::text_field(ui, new, 300.0, "Name");
            kit::label(ui, "23 letters at most, no spaces, and no name that is taken.");
        });
        if let Some(yes) = answer {
            let (old, new) = self.rename.take().expect("checked");
            if yes {
                self.changes.push(Change::Rename(old, new.clone()));
                self.chosen = BTreeSet::from([new]);
                self.fill();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_shows_what_will_be_saved() {
        let path = std::env::temp_dir().join(format!("torqsmith-archive-page-{}.img", std::process::id()));
        torqsmith_formats::gtasa::img::create(&[("a.dff".into(), vec![1]), ("b.txd".into(), vec![2])], &path).unwrap();
        let img = Img::open(&path).unwrap();
        let changes = [Change::Put("A.dff".into(), vec![7, 8]), Change::Rename("a.dff".into(), "c.dff".into()), Change::Remove("b.txd".into())];
        assert_eq!(rows(&img, &changes), [Row { name: "c.dff".into(), size: 2, new: true }]);
        assert_eq!(data(&img, &changes, "c.dff").unwrap(), [7, 8]);
        std::fs::remove_file(path).unwrap();
    }
}
