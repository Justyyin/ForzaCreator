//! The files of a mod: a folder, a FiveM resource or an archive without encryption.

use crate::{
    app::Shared,
    data::Page,
    kit::{self, Job, ToolPage},
    theme::{self, palette},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use torqsmith_formats::gtav::rpf::{Entry, Rpf};
use std::path::{Path, PathBuf};

const KINDS: [(&str, &[&str]); 7] = [
    ("All", &[]),
    ("Vehicles and parts", &["yft"]),
    ("Objects", &["ydr"]),
    ("Clothes", &["ydd"]),
    ("Textures", &["ytd"]),
    ("Data", &["meta", "xml", "lua", "json", "cfg", "txt"]),
    ("Maps", &["ymap", "ytyp", "ybn"]),
];

#[derive(Clone)]
enum From {
    Disk(PathBuf),
    Archive(usize, Entry),
}

struct Row {
    path: String,
    size: u64,
    from: From,
}

#[derive(Default)]
struct Listed {
    rows: Vec<Row>,
    archives: Vec<Rpf>,
    notes: Vec<String>,
}

#[derive(Default)]
pub struct FilesPage {
    root: Option<PathBuf>,
    list: Listed,
    kind: usize,
    search: String,
    chosen: Option<usize>,
    reading: Option<Job<Listed>>,
}

fn list(root: &Path) -> Listed {
    let mut out = Listed::default();
    let mut folders = vec![(root.to_owned(), 0)];
    if root.is_file() {
        folders.clear();
        archive(&mut out, root, "");
    }
    while let Some((folder, depth)) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let (path, Ok(kind)) = (entry.path(), entry.file_type()) else { continue };
            let name = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
            if kind.is_dir() && depth < 12 {
                folders.push((path, depth + 1));
            } else if kind.is_file() && kit::has_extension(&path, "rpf") {
                archive(&mut out, &path, &name);
            } else if kind.is_file() && !name.contains(".DS_Store") {
                out.rows.push(Row { path: name, size: entry.metadata().map_or(0, |m| m.len()), from: From::Disk(path) });
            }
        }
    }
    out.rows.sort_by_cached_key(|r| r.path.to_lowercase());
    out
}

fn archive(out: &mut Listed, path: &Path, name: &str) {
    match Rpf::open(path) {
        Ok(rpf) => {
            let number = out.archives.len();
            let join = |p: &str| if name.is_empty() { p.to_owned() } else { format!("{name}/{p}") };
            out.rows.extend(rpf.entries.iter().map(|e| Row { path: join(&e.path), size: e.size, from: From::Archive(number, e.clone()) }));
            out.notes.extend(rpf.closed.iter().map(|c| format!("{c} is encrypted and stays closed")));
            out.archives.push(rpf);
        }
        Err(e) => out.notes.push(format!("{}: {e}", kit::file_name(path))),
    }
}

impl Listed {
    fn read(&self, row: &Row) -> Result<Vec<u8>, String> {
        match &row.from {
            From::Disk(path) => std::fs::read(path).map_err(|e| format!("{}: {e}", path.display())),
            From::Archive(number, entry) => self.archives[*number].read(entry).map_err(|e| e.to_string()),
        }
    }

    /// A place on disk for a file and what belongs to it
    fn unpacked(&self, row: &Row) -> Result<PathBuf, String> {
        if let From::Disk(path) = &row.from {
            return Ok(path.clone());
        }
        let name = row.path.rsplit('/').next().unwrap_or(&row.path);
        let folder_of = |p: &str| p.rsplit_once('/').map_or(String::new(), |f| f.0.to_owned());
        let stem = name.split('.').next().unwrap_or(name).trim_end_matches("_hi").to_lowercase();
        let folder = super::work().join("Opened").join(&stem);
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        for r in self.rows.iter().filter(|r| folder_of(&r.path) == folder_of(&row.path)) {
            let other = r.path.rsplit('/').next().unwrap_or(&r.path);
            // Names in an archive are not to be trusted as names on disk.
            if other.to_lowercase().starts_with(&stem) && !other.contains(['\\', ':']) && other != ".." {
                kit::write_file(&folder.join(other), &self.read(r)?)?;
            }
        }
        Ok(folder.join(name))
    }
}

/// Where a file opens
fn page_of(path: &str) -> Option<Page> {
    match path.rsplit('.').next()?.to_lowercase().as_str() {
        "yft" | "ydr" | "ydd" => Some(Page::VViewer),
        "ytd" => Some(Page::VTextures),
        "meta" => Some(Page::VMeta),
        _ => None,
    }
}

impl ToolPage for FilesPage {
    fn open(&mut self, ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        let root = if path.is_dir() || kit::has_extension(&path, "rpf") { path } else { path.parent().map_or(path.clone(), Path::to_owned) };
        *self = Self { root: Some(root.clone()), reading: Some(Job::start(ctx, move || list(&root))), ..Self::default() };
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(result) = self.reading.as_ref().and_then(Job::poll) {
            self.reading = None;
            match result {
                Ok(list) => {
                    shared.status = format!("{} files", list.rows.len());
                    if list.rows.is_empty() && let Some(note) = list.notes.first() {
                        shared.error(note.clone());
                    }
                    self.list = list;
                }
                Err(e) => shared.error(e),
            }
        }
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            theme::page_header(ui, "GTA V Files", "Mods, FiveM resources and open archives. Encrypted archives of the game stay closed.", |_| {});
            self.commands(ui, shared);
            ui.add_space(6.0);
            self.rows(ui, shared);
        });
    }
}

impl FilesPage {
    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let row = self.chosen.and_then(|i| self.list.rows.get(i));
        let is = |ends: &[&str]| row.is_some_and(|r| ends.iter().any(|e| r.path.to_lowercase().ends_with(&format!(".{e}"))));
        let mut open: Option<Page> = None;
        let mut new = None;
        ui.horizontal_wrapped(|ui| {
            if kit::command(ui, icon::FOLDER_OPEN, "Open folder", "A mod or a FiveM resource", true) {
                new = rfd::FileDialog::new().pick_folder();
            }
            if kit::command(ui, icon::ARCHIVE, "Open archive", "An .rpf of a mod, without encryption", true) {
                new = kit::pick("Archives", &["rpf"]);
            }
            for (page, symbol, text, ends) in [
                (Page::VViewer, icon::CUBE, "View in 3D", &["yft", "ydr", "ydd"][..]),
                (Page::VStudio, icon::PAINT_BUCKET, "Open in the studio", &["yft", "ydr", "ydd"]),
                (Page::VTextures, icon::IMAGES, "Textures", &["ytd", "yft", "ydr", "ydd"]),
                (Page::VMeta, icon::GAUGE, "Edit data", &["meta", "xml"]),
            ] {
                if kit::command(ui, symbol, text, "", is(ends)) {
                    open = Some(page);
                }
            }
            if kit::command(ui, icon::EXPORT, "Save as", "Saves the file", row.is_some())
                && let Some(row) = row
                && let Some(folder) = rfd::FileDialog::new().pick_folder()
            {
                let target = folder.join(row.path.rsplit(['/', '\\']).next().unwrap_or("file"));
                match self.list.read(row).and_then(|d| kit::write_file(&target, &d)) {
                    Ok(()) => shared.saved(&target),
                    Err(e) => shared.error(e),
                }
            }
        });
        if let Some(page) = open {
            self.go(shared, page);
        }
        if let Some(path) = new {
            self.open(ui.ctx(), shared, path);
        }
    }

    fn go(&self, shared: &mut Shared, page: Page) {
        let Some(row) = self.chosen.and_then(|i| self.list.rows.get(i)) else { return };
        match self.list.unpacked(row) {
            Ok(path) => shared.open_in(page, path),
            Err(e) => shared.error(e),
        }
    }

    fn rows(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if self.reading.is_some() {
            ui.spinner();
        }
        if self.root.is_none() {
            let rect = ui.available_rect_before_wrap();
            return theme::empty_state(ui, rect, icon::FOLDER_OPEN, "Nothing open", "Open the folder of a mod or a FiveM resource.", "Cars, clothes, objects, textures and data files are listed together.");
        }
        ui.horizontal_wrapped(|ui| {
            for (i, (name, _)) in KINDS.iter().enumerate() {
                if ui.selectable_label(self.kind == i, *name).clicked() {
                    self.kind = i;
                }
            }
        });
        kit::search_field(ui, &mut self.search, "Search files");
        for note in self.list.notes.iter().take(3) {
            ui.label(RichText::new(note).size(11.0).color(palette(ui).secondary));
        }
        let (search, ends) = (self.search.trim().to_lowercase(), KINDS[self.kind].1);
        let found: Vec<usize> = self
            .list
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| { let p = r.path.to_lowercase(); p.contains(&search) && (ends.is_empty() || ends.iter().any(|e| p.ends_with(&format!(".{e}")))) })
            .map(|r| r.0)
            .collect();
        let mut open = false;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, found.len(), |ui, range| {
            for &i in &found[range] {
                let row = &self.list.rows[i];
                let (folder, name) = row.path.rsplit_once('/').unwrap_or(("", &row.path));
                let response = kit::list_row(ui, self.chosen == Some(i), name, &format!("{folder}  ·  {} KB", row.size.div_ceil(1024)));
                if response.clicked() {
                    self.chosen = Some(i);
                }
                if response.double_clicked() {
                    (self.chosen, open) = (Some(i), true);
                }
            }
        });
        if open && let Some(page) = self.chosen.and_then(|i| page_of(&self.list.rows[i].path)) {
            self.go(shared, page);
        }
    }
}
