//! Archive Browser: every file of the game, archive by archive.

use super::{
    engine::{self, Gta, Task, finished},
    extension, hand_over, handed, is_model, last_name, mods, size_text,
};
use crate::{
    app::Shared,
    data::Page,
    kit::{self, ToolPage},
    theme::{self, palette},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use serde_json::Value;
use std::{
    collections::{BTreeSet, HashMap},
    path::PathBuf,
    sync::Arc,
};

/// One file of an archive
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// From the game folder on, archives included
    pub path: String,
    pub named: bool,
    pub hash: String,
    pub size: u64,
    pub stored: u64,
    pub encrypted: bool,
    /// Size of the part with the structures; 0 when it is no resource
    pub virt: u64,
}

impl Entry {
    /// `root` is the game folder, which the archive tool puts in front.
    pub fn read(value: &Value, root: &str) -> Option<Self> {
        let path = value["path"].as_str()?.replace('\\', "/");
        let root = format!("{}/", root.trim_end_matches('/'));
        Some(Self {
            path: path.strip_prefix(&root).unwrap_or(&path).to_owned(),
            named: value["name"].is_string(),
            hash: value["hash"].as_str().unwrap_or("").into(),
            size: value["size"].as_u64().unwrap_or(0),
            stored: value["stored"].as_u64().unwrap_or(0),
            encrypted: value["encrypted"].as_bool().unwrap_or(false),
            virt: value["virtual"].as_u64().unwrap_or(0),
        })
    }

    pub fn is_archive(&self) -> bool {
        extension(&self.path) == "rpf"
    }
}

/// What a file is, by its ending
pub fn type_name(path: &str, named: bool) -> String {
    match extension(path).as_str() {
        "rpf" => "Archive",
        "zdr" | "pdr" | "ydr" => "Drawable",
        "zdd" | "pdd" | "ydd" => "Drawable Dictionary",
        "zft" | "pft" | "yft" => "Fragment",
        "ztd" | "ptd" | "ytd" => "Texture Dictionary",
        "zcd" | "pcd" | "ycd" => "Clip Dictionary",
        "zbn" | "pbn" | "ybn" => "Collision",
        "zmap" | "pmap" | "ymap" => "Map",
        "ztyp" | "ptyp" | "ytyp" => "Archetypes",
        "zmt" | "pmt" | "ymt" => "Metadata",
        "zld" | "pld" | "yld" => "Cloth",
        "awc" => "Audio",
        "ttpf" => "Texture Store",
        "xml" => "XML",
        "json" => "JSON",
        "txt" => "Text",
        "bik" => "Video",
        "" if !named => "Unnamed",
        "" => "File",
        other => return other.to_uppercase(),
    }
    .into()
}

fn symbol(path: &str) -> &'static str {
    match extension(path).as_str() {
        "rpf" => icon::ARCHIVE,
        _ if is_model(path) => icon::CUBE,
        "ztd" | "ptd" | "ytd" | "ttpf" | "dds" | "png" => icon::IMAGE,
        "awc" => icon::SPEAKER_HIGH,
        "bik" => icon::FILM_STRIP,
        "zcd" | "pcd" | "ycd" => icon::PERSON_SIMPLE_RUN,
        _ => icon::FILE,
    }
}

/// The files of an archive, or of one inside it
pub fn list(run: &engine::Runner, archive: &str) -> Result<Vec<Entry>, String> {
    let now = Gta::now();
    let said = run.archives(&["--json", "ls", "-l", &now.full(archive)])?;
    let entries: Vec<Entry> = said.lines().iter().filter_map(|l| Entry::read(l, &now.game)).collect();
    if entries.is_empty() && !said.ok {
        return Err(format!("{archive} could not be listed.\n\n{}", engine::last_lines(&said.err)));
    }
    Ok(entries)
}

#[derive(Clone, PartialEq, Debug)]
enum Row {
    Folder(String),
    Entry(usize),
}

/// Folders and files of a folder, or everything in the archive that matches the filter
fn rows(entries: &[Entry], folder: &str, filter: &str) -> Vec<Row> {
    let filter = filter.trim().to_lowercase();
    if !filter.is_empty() {
        return (0..entries.len()).filter(|&i| entries[i].path.to_lowercase().contains(&filter)).take(20000).map(Row::Entry).collect();
    }
    let prefix = format!("{folder}/");
    let mut folders = BTreeSet::new();
    let mut files = Vec::new();
    for (i, entry) in entries.iter().enumerate() {
        let Some(rest) = entry.path.strip_prefix(&prefix) else { continue };
        match rest.split_once('/') {
            Some((name, _)) => {
                folders.insert(name.to_owned());
            }
            None => files.push(i),
        }
    }
    files.sort_by_cached_key(|&i| (!entries[i].is_archive(), type_name(&entries[i].path, entries[i].named), entries[i].path.to_lowercase()));
    folders.into_iter().map(|f| Row::Folder(prefix.clone() + &f)).chain(files.into_iter().map(Row::Entry)).collect()
}

enum Done {
    Archives(Vec<(String, u64)>),
    Listed(String, Vec<Entry>, String),
    Model(PathBuf),
    Said(String),
}

#[derive(Default)]
pub struct ArchivePage {
    archives: Vec<(String, u64)>,
    /// The game folder the list is of
    listed: String,
    known: HashMap<String, Arc<Vec<Entry>>>,
    archive: String,
    folder: String,
    filter: String,
    rows: Vec<Row>,
    selected: Option<Row>,
    task: Option<Task<Done>>,
}

impl ToolPage for ArchivePage {
    fn open(&mut self, _ctx: &egui::Context, _shared: &mut Shared, _path: PathBuf) {}

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            if super::ready(ui, shared) {
                self.page(ui, shared);
            }
        });
    }
}

impl ArchivePage {
    fn page(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(result) = finished(ui.ctx(), &mut self.task) {
            match result {
                Ok(done) => self.done(shared, done),
                Err(e) => shared.error(e),
            }
        }
        let now = Gta::now();
        if self.listed != now.game && self.task.is_none() {
            *self = Self { listed: now.game.clone(), ..Self::default() };
            self.task = Some(Task::start(ui.ctx(), "Looking for archives", move |run| {
                let found = run.core(&["archives", "--game", &now.game])?;
                let rows = found["archives"].as_array().into_iter().flatten();
                Ok(Done::Archives(rows.filter_map(|a| Some((a["id"].as_str()?.to_owned(), a["size"].as_u64().unwrap_or(0)))).collect()))
            }));
        }
        if let Some(path) = handed(Page::GtaArchives).pop() {
            self.go_to(ui.ctx(), &path);
        }
        self.commands(ui, shared);
        ui.add_space(6.0);
        kit::columns(ui, &[0.27, 0.73], |ui, column| if column == 0 { self.archive_list(ui) } else { self.entry_list(ui, shared) });
    }

    fn done(&mut self, shared: &mut Shared, done: Done) {
        match done {
            Done::Archives(all) => {
                shared.status = format!("{} archives in {}", all.len(), self.listed);
                self.archives = all;
            }
            Done::Listed(archive, entries, folder) => {
                let unnamed = entries.iter().filter(|e| !e.named).count();
                shared.status = format!("{} entries in {archive}, {unnamed} without a name", entries.len());
                self.known.insert(archive.clone(), Arc::new(entries));
                self.archive = archive;
                self.show_folder(folder);
            }
            Done::Model(path) => shared.open_in(Page::GtaViewer, path),
            Done::Said(text) => shared.status = text,
        }
    }

    fn show_folder(&mut self, folder: String) {
        self.folder = folder;
        self.selected = None;
        self.fill();
    }

    fn fill(&mut self) {
        self.rows = self.known.get(&self.archive).map(|e| rows(e, &self.folder, &self.filter)).unwrap_or_default();
    }

    /// Shows a folder of an archive, or the archive itself.
    fn go_to(&mut self, ctx: &egui::Context, path: &str) {
        self.filter.clear();
        // The innermost archive on the way
        let Some(end) = path.to_lowercase().rmatch_indices(".rpf").map(|m| m.0 + 4).find(|&e| path[e..].is_empty() || path[e..].starts_with('/')) else { return };
        let (archive, folder) = (path[..end].to_owned(), path.to_owned());
        if self.known.contains_key(&archive) {
            self.archive = archive;
            self.show_folder(folder);
            return;
        }
        self.task = Some(Task::start(ctx, &format!("Reading {archive}"), move |run| list(run, &archive).map(|e| Done::Listed(archive, e, folder))));
    }

    fn entry(&self) -> Option<Entry> {
        match self.selected {
            Some(Row::Entry(i)) => self.known.get(&self.archive)?.get(i).cloned(),
            _ => None,
        }
    }

    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let entry = self.entry();
        let free = self.task.is_none();
        let is = |test: fn(&Entry) -> bool| free && entry.as_ref().is_some_and(test);
        ui.horizontal_wrapped(|ui| {
            let up = self.folder.contains('/');
            if kit::command(ui, icon::ARROW_UP, "", "Up", up && free) {
                let parent = self.folder.rsplit_once('/').map(|p| p.0.to_owned()).unwrap_or_default();
                self.go_to(ui.ctx(), &parent);
            }
            if kit::command(ui, icon::CUBE, "View in 3D", "Opens the model in the 3D viewer", is(|e| is_model(&e.path))) {
                self.view(ui.ctx(), &entry.as_ref().expect("checked").path);
            }
            if kit::command(ui, icon::PENCIL_SIMPLE, "Edit", "Opens texts, tables and textures in the File Editor", is(|e| mods::can_edit(&e.path))) {
                hand_over(shared, Page::GtaFiles, entry.as_ref().expect("checked").path.clone());
            }
            if kit::command(ui, icon::EXPORT, "Convert", "Saves models as glTF, textures as PNG, data as XML or JSON", is(|e| !e.is_archive())) {
                self.save(ui.ctx(), &entry.as_ref().expect("checked").path, true);
            }
            if kit::command(ui, icon::DOWNLOAD_SIMPLE, "Extract", "Saves the file as it is in the game", is(|_| true)) {
                self.save(ui.ctx(), &entry.as_ref().expect("checked").path, false);
            }
            if kit::command(ui, icon::TARGET, "Swap: replace this", "The file Model Swap replaces", is(|e| !e.is_archive())) {
                hand_over(shared, Page::GtaSwap, format!("target:{}", entry.as_ref().expect("checked").path));
            }
            if kit::command(ui, icon::SWAP, "Swap: use this", "The file Model Swap puts in its place", is(|e| !e.is_archive())) {
                hand_over(shared, Page::GtaSwap, format!("source:{}", entry.as_ref().expect("checked").path));
            }
            if kit::command(ui, icon::COPY, "", "Copy the path", self.selected.is_some()) {
                let folder = if let Some(Row::Folder(f)) = &self.selected { f.clone() } else { String::new() };
                ui.ctx().copy_text(entry.as_ref().map_or(folder, |e| e.path.clone()));
            }
        });
    }

    fn view(&mut self, ctx: &egui::Context, path: &str) {
        let path = path.to_owned();
        self.task = Some(Task::start(ctx, "Converting", move |run| engine::model(run, &path).map(Done::Model)));
    }

    fn save(&mut self, ctx: &egui::Context, path: &str, convert: bool) {
        let Some(folder) = rfd::FileDialog::new().pick_folder() else { return };
        let path = path.to_owned();
        let name = last_name(&path).to_owned();
        self.task = Some(Task::start(ctx, &format!("Saving {name}"), move |run| {
            let (out, full) = (folder.to_string_lossy().into_owned(), Gta::now().full(&path));
            let said = run.archives(&[if convert { "convert" } else { "extract" }, &full, "-o", &out])?;
            if said.ok { Ok(Done::Said(format!("Saved {name} to {out}"))) } else { Err(engine::last_lines(&said.all())) }
        }));
    }

    fn archive_list(&mut self, ui: &mut Ui) {
        kit::heading(ui, "Archives");
        let mut open = None;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, self.archives.len(), |ui, range| {
            for (id, size) in &self.archives[range] {
                if kit::list_row(ui, self.archive == *id, id, &size_text(*size)).clicked() {
                    open = Some(id.clone());
                }
            }
        });
        if let Some(id) = open {
            self.go_to(ui.ctx(), &id);
        }
    }

    fn entry_list(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(task) = &self.task {
            super::working(ui, task);
        }
        let mut go = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let mut end = 0;
            for part in self.folder.split('/').filter(|p| !p.is_empty()) {
                end += part.len() + usize::from(end > 0);
                if theme::link(ui, part, 12.0).clicked() {
                    go = Some(self.folder[..end].to_owned());
                }
                ui.label(RichText::new("/").size(12.0).color(palette(ui).secondary));
            }
        });
        if kit::search_field(ui, &mut self.filter, "Search the whole archive") {
            self.fill();
        }
        ui.add_space(4.0);
        if self.rows.is_empty() && self.task.is_none() {
            let text = if self.filter.trim().is_empty() { "Choose an archive on the left" } else { "Nothing matches" };
            ui.label(RichText::new(text).color(palette(ui).secondary));
        }
        let Some(entries) = self.known.get(&self.archive).cloned() else { return };
        let mut open = None;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, self.rows.len(), |ui, range| {
            for row in &self.rows[range] {
                let (title, detail) = match row {
                    Row::Folder(path) => (format!("{}  {}", icon::FOLDER, last_name(path)), "Folder".to_owned()),
                    Row::Entry(i) => {
                        let e = &entries[*i];
                        let searching = !self.filter.trim().is_empty();
                        let name = if searching { &e.path } else { last_name(&e.path) };
                        (format!("{}  {name}", symbol(&e.path)), format!("{}  ·  {}", type_name(&e.path, e.named), size_text(e.size)))
                    }
                };
                let response = kit::list_row(ui, self.selected.as_ref() == Some(row), &title, &detail);
                if response.clicked() {
                    self.selected = Some(row.clone());
                    if let Row::Entry(i) = row {
                        let e = &entries[*i];
                        let locked = if e.encrypted { "  ·  encrypted" } else { "" };
                        shared.status = format!("{}  ·  {} ({} stored)  ·  hash {}{locked}", e.path, size_text(e.size), size_text(e.stored), e.hash);
                    }
                }
                if response.double_clicked() {
                    open = Some(row.clone());
                }
            }
        });
        match open {
            Some(Row::Folder(path)) => go = Some(path),
            Some(Row::Entry(i)) => {
                let path = entries[i].path.clone();
                if entries[i].is_archive() {
                    go = Some(path);
                } else if is_model(&path) {
                    self.view(ui.ctx(), &path);
                } else if mods::can_edit(&path) {
                    hand_over(shared, Page::GtaFiles, path);
                }
            }
            None => {}
        }
        if let Some(path) = go {
            self.go_to(ui.ctx(), &path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_come_before_files_and_a_filter_searches_everything() {
        let line = |path: &str| serde_json::json!({"path": format!("/game/{path}"), "name": "x", "size": 3, "stored": 2, "hash": "ab", "virtual": 16});
        let all = ["a.rpf/data/b.xml", "a.rpf/z.zft", "a.rpf/inner.rpf", "a.rpf/data/deep/car.zft"];
        let entries: Vec<Entry> = all.iter().filter_map(|p| Entry::read(&line(p), "/game/")).collect();
        assert_eq!(entries[0].path, "a.rpf/data/b.xml");
        assert_eq!(rows(&entries, "a.rpf", ""), [Row::Folder("a.rpf/data".into()), Row::Entry(2), Row::Entry(1)]);
        assert_eq!(rows(&entries, "a.rpf", "CAR"), [Row::Entry(3)]);
        assert_eq!((type_name("a.zft", true), type_name("0123", false), type_name("a.zpm", true)), ("Fragment".into(), "Unnamed".into(), "ZPM".into()));
    }
}
