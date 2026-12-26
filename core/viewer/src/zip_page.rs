//! Zip Viewer: look inside archives, replace files and build new ones.

use crate::{
    app::Shared,
    kit::ToolPage,
    store,
    theme::{self, Kind, button, palette},
};
use eframe::egui::{self, Align2, FontId, Key, Modifiers, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2};
use egui_phosphor::regular as icon;
use forzacreator_formats::{Error, minizip::MiniZip, zip::Archive, zip_write};
use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, channel},
    },
};

const COLUMNS: [(&str, f32); 7] =
    [("Name", 300.0), ("Size", 100.0), ("Packed", 100.0), ("Modified", 140.0), ("Type", 110.0), ("Attributes", 80.0), ("Method", 100.0)];

enum Opened {
    Zip(Archive),
    Mini(MiniZip),
}

/// Loaded archive with its tree, or the message of a finished job.
enum Finished {
    Loaded(PathBuf, Opened),
    Message(String),
    Reload(PathBuf, String),
    Failed(String),
}

#[derive(Default)]
struct Node {
    children: BTreeMap<String, Node>,
    file: Option<File>,
}

struct File {
    columns: [String; 6],
}

pub struct ZipPage {
    archive: Option<(PathBuf, Arc<Opened>)>,
    /// Files and folders for a new archive.
    new_files: Vec<PathBuf>,
    tree: Node,
    count: usize,
    closed: HashSet<String>,
    selected: String,
    name: String,
    format: String,
    message: String,
    job: Option<Receiver<Finished>>,
}

impl Default for ZipPage {
    fn default() -> Self {
        Self {
            archive: None,
            new_files: Vec::new(),
            tree: Node::default(),
            count: 0,
            closed: HashSet::new(),
            selected: String::new(),
            name: "NewArchive".into(),
            format: "standard".into(),
            message: String::new(),
            job: None,
        }
    }
}

impl ToolPage for ZipPage {
    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        self.page(ui, shared);
    }
    fn open(&mut self, ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        self.drop_file(ctx, path);
    }
}

enum Action {
    Extract(String),
    Replace(String),
}

impl ZipPage {
    fn start(&mut self, ctx: &egui::Context, message: &str, job: impl FnOnce() -> Result<Finished, Error> + Send + 'static) {
        let (sender, receiver) = channel();
        let ctx = ctx.clone();
        self.message = message.into();
        self.job = Some(receiver);
        std::thread::spawn(move || {
            let _ = sender.send(job().unwrap_or_else(|e| Finished::Failed(e.to_string())));
            ctx.request_repaint();
        });
    }

    fn load(&mut self, ctx: &egui::Context, path: PathBuf) {
        if self.job.is_some() {
            return;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.start(ctx, &format!("Loading {name}…"), move || {
            let opened = if MiniZip::is_minizip(&path) {
                Opened::Mini(MiniZip::open(&path)?)
            } else {
                Opened::Zip(Archive::open(&path)?)
            };
            Ok(Finished::Loaded(path, opened))
        });
    }

    fn close(&mut self) {
        *self = Self { message: "Ready to build new archive.".into(), ..Default::default() };
    }

    /// Dropped files: an archive is opened, everything else goes into the new archive.
    fn drop_file(&mut self, ctx: &egui::Context, path: PathBuf) {
        let extension = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        if self.new_files.is_empty() && (extension == "zip" || extension == "minizip") {
            self.load(ctx, path);
        } else if self.archive.is_none() {
            self.add(vec![path]);
        }
    }

    fn add(&mut self, paths: Vec<PathBuf>) {
        for path in paths {
            if !self.new_files.contains(&path) {
                self.new_files.push(path);
            }
        }
        self.tree = Node::default();
        self.count = 0;
        match zip_write::collect(&self.new_files) {
            Ok(files) => {
                for (path, name) in &files {
                    let info = std::fs::metadata(path);
                    let size = info.as_ref().map_or(0, |i| i.len());
                    let modified = info.and_then(|i| i.modified()).map(|t| {
                        let (y, m, d, h, min, _) = zip_write::civil_time(t);
                        format!("{y}-{m:02}-{d:02} {h:02}:{min:02}")
                    });
                    let columns =
                        [size_text(size), String::new(), modified.unwrap_or_default(), "File".into(), "A".into(), String::new()];
                    self.insert(name, File { columns });
                }
            }
            Err(e) => self.message = e.to_string(),
        }
    }

    fn insert(&mut self, name: &str, file: File) {
        let mut node = &mut self.tree;
        for part in name.split('/').filter(|p| !p.is_empty()) {
            node = node.children.entry(part.to_owned()).or_default();
        }
        node.file = Some(file);
        self.count += 1;
    }

    fn loaded(&mut self, path: PathBuf, opened: Opened) {
        let title = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.tree = Node::default();
        self.count = 0;
        self.new_files.clear();
        match &opened {
            Opened::Zip(archive) => {
                for e in &archive.entries {
                    let columns = [
                        size_text(e.size as u64),
                        size_text(e.compressed as u64),
                        e.modified_text(),
                        "File".into(),
                        "A".into(),
                        method_text(e.method),
                    ];
                    self.insert(&e.name, File { columns });
                }
                self.message = format!("Loaded {title}");
            }
            Opened::Mini(archive) => {
                for e in &archive.entries {
                    let columns = [
                        size_text(e.size as u64),
                        size_text(e.compressed as u64),
                        String::new(),
                        e.kind.into(),
                        "A".into(),
                        method_text(e.method),
                    ];
                    self.insert(&e.name, File { columns });
                }
                self.message = format!("Loaded {title} — {} entries (MiniZip v{})", self.count, archive.version);
            }
        }
        self.name = title;
        self.archive = Some((path, Arc::new(opened)));
    }

    /// Unpacks the whole archive, or one file or folder of it.
    fn extract(&mut self, ctx: &egui::Context, only: Option<String>) {
        let Some((_, archive)) = &self.archive else { return };
        let Some(folder) = rfd::FileDialog::new().pick_folder() else { return };
        let archive = archive.clone();
        self.start(ctx, "Extracting...", move || {
            let wanted = |name: &str| {
                let rest = only.as_ref().map(|o| name.strip_prefix(o.as_str()));
                rest.is_none_or(|r| r.is_some_and(|r| r.is_empty() || r.starts_with('/')))
            };
            let names: Vec<&str> = match &*archive {
                Opened::Zip(a) => a.entries.iter().map(|e| e.name.as_str()).collect(),
                Opened::Mini(a) => a.entries.iter().map(|e| e.name.as_str()).collect(),
            };
            let (mut written, mut errors) = (0, Vec::new());
            for (i, name) in names.iter().enumerate().filter(|(_, n)| wanted(n)) {
                let result = crate::cli::target_path(&folder, name).map_err(Error).and_then(|path| {
                    let data = match &*archive {
                        Opened::Zip(a) => a.extract(&a.entries[i])?,
                        Opened::Mini(a) => a.extract(i)?,
                    };
                    std::fs::create_dir_all(path.parent().unwrap_or(&folder))?;
                    Ok(std::fs::write(path, data)?)
                });
                match result {
                    Ok(()) => written += 1,
                    Err(e) => errors.push(e.to_string()),
                }
            }
            match errors.first() {
                None => Ok(Finished::Message(format!("Extraction Complete. {written} files."))),
                Some(first) => Ok(Finished::Failed(format!(
                    "{written} files were extracted, {} could not be. First problem: {first}",
                    errors.len()
                ))),
            }
        });
    }

    fn replace(&mut self, ctx: &egui::Context, name: String) {
        let Some((path, _)) = &self.archive else { return };
        let Some(file) = rfd::FileDialog::new().pick_file() else { return };
        let path = path.clone();
        self.start(ctx, &format!("Replacing {name}…"), move || {
            let data = std::fs::read(&file)?;
            store::backup(&path).map_err(Error)?;
            let before = crate::journal::before_entry(&path, &name);
            let result = zip_write::replace(&path, &name, &data);
            if let Some(before) = before {
                before.done(&data, &result.as_ref().map(|_| ()).map_err(|e| e.0.clone()));
            }
            result?;
            Ok(Finished::Reload(path, format!("Replaced {name}.")))
        });
    }

    fn build(&mut self, ctx: &egui::Context) {
        if self.new_files.is_empty() {
            self.message = "No files selected.".into();
            return;
        }
        let name = format!("{}.zip", self.name.trim().trim_end_matches(".zip"));
        let Some(path) = rfd::FileDialog::new().add_filter("Zip Archive", &["zip"]).set_file_name(name).save_file() else {
            return;
        };
        let files = self.new_files.clone();
        let packing = match self.format.as_str() {
            "forza" => zip_write::Packing::Store,
            "lzx" => zip_write::Packing::Lzx,
            _ => zip_write::Packing::Deflate,
        };
        self.start(ctx, "Creating Zip...", move || {
            let files = zip_write::collect(&files)?;
            let there = path.exists();
            zip_write::create_with(&path, &files, packing)?;
            let mut lines = vec![format!("- {} the ZIP from {} files", if there { "Built again" } else { "Built" }, files.len())];
            lines.extend(files.iter().take(200).map(|f| format!("  - `{}`", f.1)));
            crate::journal::made(&path, &lines);
            Ok(Finished::Message(format!("Zip Created Successfully! {}", path.display())))
        });
    }

    fn page(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let ctx = ui.ctx().clone();
        if let Some(finished) = self.job.as_ref().and_then(|j| j.try_recv().ok()) {
            self.job = None;
            match finished {
                Finished::Loaded(path, opened) => self.loaded(path, opened),
                Finished::Message(text) => self.message = text,
                Finished::Reload(path, text) => {
                    shared.status = text;
                    self.load(&ctx, path);
                }
                Finished::Failed(text) => {
                    self.message = text.clone();
                    shared.error(text);
                }
            }
        }
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            self.header(ui, shared);
            if self.archive.is_none() {
                self.build_settings(ui);
            }
            let bottom = 30.0;
            let area = ui.available_rect_before_wrap();
            let table = Rect::from_min_max(area.min, pos2(area.right(), area.bottom() - bottom));
            let action = self.table(ui, table);
            let p = palette(ui);
            let y = area.bottom() - bottom / 2.0 + 4.0;
            let font = FontId::proportional(12.0);
            ui.painter().text(pos2(area.left() + 12.0, y), Align2::LEFT_CENTER, &self.message, font.clone(), p.secondary);
            let count = format!("{} items", self.count);
            ui.painter().text(pos2(area.right() - 12.0, y), Align2::RIGHT_CENTER, count, font, p.tertiary);
            match action {
                Some(Action::Extract(name)) => self.extract(&ctx, Some(name)),
                Some(Action::Replace(name)) => self.replace(&ctx, name),
                None => {}
            }
        });
    }

    fn header(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let ctx = ui.ctx().clone();
        let idle = self.job.is_none();
        let building = self.archive.is_none();
        let key = |key| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, key));
        let (new, open) = (key(Key::N), key(Key::O));
        theme::page_header(
            ui,
            "Zip Viewer",
            "Look inside Forza ZIP archives, replace files and build new mod ZIPs with the right compression.",
            |ui| {
                ui.add_enabled_ui(idle, |ui| {
                    ui.horizontal(|ui| {
                        let hint = "Start a new, empty archive";
                        if button(ui, icon::PLUS, "New Archive", Kind::Ghost).on_hover_text(hint).clicked() || new {
                            self.close();
                        }
                        let hint = "Open an existing ZIP to view or change its contents";
                        if (button(ui, icon::FILE_ARROW_UP, "Open Existing", Kind::Ghost).on_hover_text(hint).clicked() || open)
                            && let Some(file) = rfd::FileDialog::new()
                                .add_filter("Archives", &["zip", "minizip"])
                                .add_filter("All files", &["*"])
                                .pick_file()
                        {
                            shared.remember(&file, crate::data::Page::Zip);
                            self.load(&ctx, file);
                        }
                        theme::separator(ui);
                        ui.add_enabled_ui(!building, |ui| {
                            let hint = "Extract every file of the archive to a folder";
                            if button(ui, icon::DOWNLOAD_SIMPLE, "Extract", Kind::Ghost).on_hover_text(hint).clicked() {
                                self.extract(&ctx, None);
                            }
                        });
                        theme::separator(ui);
                        ui.add_enabled_ui(building, |ui| {
                            if button(ui, icon::FILE, "Add Files", Kind::Ghost).clicked()
                                && let Some(files) = rfd::FileDialog::new().pick_files()
                            {
                                self.add(files);
                            }
                            if button(ui, icon::FOLDER, "Add Folder", Kind::Ghost).clicked()
                                && let Some(folder) = rfd::FileDialog::new().pick_folder()
                            {
                                self.add(vec![folder]);
                            }
                            if button(ui, icon::TRASH, "Clear", Kind::Ghost).on_hover_text("Remove all files from the list").clicked() {
                                self.close();
                                self.message.clear();
                            }
                        });
                        theme::separator(ui);
                        if building {
                            let hint = "Build the ZIP archive from the files in the list";
                            if button(ui, icon::FLOPPY_DISK, "Build ZIP", Kind::Ghost).on_hover_text(hint).clicked() {
                                self.build(&ctx);
                            }
                        } else if button(ui, icon::X, "Close", Kind::Ghost).on_hover_text("Close this archive and start over").clicked() {
                            self.close();
                        }
                    });
                });
            },
        );
    }

    fn build_settings(&mut self, ui: &mut Ui) {
        egui::Frame::new().fill(palette(ui).layer_alt).corner_radius(8).inner_margin(12).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label("Filename:");
                ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(284.0).margin(vec2(8.0, 6.0)));
                ui.add_space(8.0);
                ui.label("Format:");
                let formats = [("standard", "Standard Zip (Deflate)"), ("forza", "Forza Zip (Store)"), ("lzx", "Forza Zip (LZX, as in the games)")];
                theme::combo(ui, "zip-format", 200.0, &mut self.format, &formats);
            });
        });
        ui.add_space(4.0);
    }

    fn table(&mut self, ui: &mut Ui, rect: Rect) -> Option<Action> {
        let p = palette(ui);
        ui.painter().rect(rect, 4.0, p.layer_alt, Stroke::new(1.0, p.card_stroke), egui::StrokeKind::Inside);
        let head = Rect::from_min_size(rect.min, vec2(rect.width(), 32.0));
        let painter = ui.painter().with_clip_rect(rect);
        let mut x = rect.left() + 12.0;
        for (i, (title, width)) in COLUMNS.iter().enumerate() {
            let at = pos2(x + if i == 0 { 12.0 } else { 0.0 }, head.center().y);
            painter.text(at, Align2::LEFT_CENTER, *title, FontId::new(12.0, theme::semibold()), p.secondary);
            x += self.width(i, *width, rect.width());
        }
        painter.hline(rect.x_range(), head.bottom(), Stroke::new(1.0, p.divider));
        let body = Rect::from_min_max(head.left_bottom(), rect.max);
        if self.job.is_some() {
            let center = Rect::from_center_size(body.center() - vec2(0.0, 20.0), vec2(40.0, 40.0));
            ui.put(center, egui::Spinner::new().size(40.0));
            let at = body.center() + vec2(0.0, 22.0);
            ui.painter().text(at, Align2::CENTER_CENTER, &self.message, FontId::proportional(13.0), p.secondary);
            return None;
        }
        if self.count == 0 {
            theme::empty_state(
                ui,
                body,
                icon::PACKAGE,
                "No archive open",
                "Use Open Existing to look inside a Forza ZIP, or New Archive, Add Files and Add Folder to build one",
                "Open is at the top of the page. You can also drop a ZIP anywhere on the window.",
            );
            return None;
        }

        let mut rows = Vec::new();
        flatten(&self.tree, "", 0, &self.closed, &mut rows);
        let mut action = None;
        let mut toggle = None;
        let mut select = None;
        let builder = egui::UiBuilder::new().max_rect(body.shrink2(vec2(4.0, 2.0)));
        ui.scope_builder(builder, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical().auto_shrink(false).show_rows(ui, 28.0, rows.len(), |ui, range| {
                for row in &rows[range] {
                    let (line, response) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                    let selected = self.selected == row.path;
                    if response.hovered() || selected {
                        ui.painter().rect_filled(line.shrink2(vec2(2.0, 1.0)), theme::RADIUS, p.subtle);
                    }
                    if selected {
                        crate::pages::indicator(ui, line);
                    }
                    let middle = line.center().y;
                    let mut x = line.left() + 8.0;
                    let name_width = self.width(0, COLUMNS[0].1, rect.width());
                    let indent = row.depth as f32 * 16.0;
                    let folder = row.file.is_none();
                    let cell = |x: f32, width: f32| {
                        ui.painter().with_clip_rect(Rect::from_x_y_ranges(x..=x + width - 6.0, line.y_range()).intersect(ui.clip_rect()))
                    };
                    let painter = cell(x, name_width);
                    if folder {
                        let caret = if self.closed.contains(&row.path) { icon::CARET_RIGHT } else { icon::CARET_DOWN };
                        painter.text(pos2(x + indent, middle), Align2::LEFT_CENTER, caret, FontId::proportional(11.0), p.secondary);
                    }
                    let (symbol, color) = if folder { (icon::FOLDER, p.accent) } else { (icon::FILE, p.secondary) };
                    painter.text(pos2(x + indent + 18.0, middle), Align2::LEFT_CENTER, symbol, FontId::proportional(15.0), color);
                    let font = if folder { FontId::new(14.0, theme::semibold()) } else { FontId::proportional(14.0) };
                    painter.text(pos2(x + indent + 40.0, middle), Align2::LEFT_CENTER, row.name, font, p.text);
                    x += name_width;
                    let folder_columns = ["", "", "", "Folder", "D", ""];
                    for i in 0..6 {
                        let text = row.file.map_or(folder_columns[i], |f| f.columns[i].as_str());
                        let width = COLUMNS[i + 1].1;
                        cell(x, width).text(pos2(x, middle), Align2::LEFT_CENTER, text, FontId::proportional(12.0), p.secondary);
                        x += width;
                    }
                    if response.clicked() {
                        select = Some(row.path.clone());
                        if folder {
                            toggle = Some(row.path.clone());
                        }
                    }
                    if self.archive.is_some() {
                        response.context_menu(|ui| {
                            let label = if folder { "Extract Folder" } else { "Extract File" };
                            if theme::menu_item(ui, icon::DOWNLOAD_SIMPLE, label).clicked() {
                                action = Some(Action::Extract(row.path.clone()));
                                ui.close();
                            }
                            let zip = matches!(self.archive.as_ref().map(|a| &*a.1), Some(Opened::Zip(_)));
                            if !folder && zip && theme::menu_item(ui, icon::PENCIL_SIMPLE, "Replace File").clicked() {
                                action = Some(Action::Replace(row.path.clone()));
                                ui.close();
                            }
                        });
                    }
                }
            });
        });
        if let Some(path) = select {
            self.selected = path;
        }
        if let Some(path) = toggle
            && !self.closed.remove(&path)
        {
            self.closed.insert(path);
        }
        action
    }

    /// The name column takes the room that is left, up to 500.
    fn width(&self, column: usize, width: f32, total: f32) -> f32 {
        if column > 0 {
            return width;
        }
        let others: f32 = COLUMNS[1..].iter().map(|c| c.1).sum();
        (total - others - 24.0).clamp(200.0, 500.0)
    }
}

struct Row<'a> {
    path: String,
    name: &'a str,
    depth: usize,
    file: Option<&'a File>,
}

/// Visible lines, folders before files.
fn flatten<'a>(node: &'a Node, prefix: &str, depth: usize, closed: &HashSet<String>, out: &mut Vec<Row<'a>>) {
    let folders = node.children.iter().filter(|(_, n)| n.file.is_none());
    let files = node.children.iter().filter(|(_, n)| n.file.is_some());
    for (name, child) in folders.chain(files) {
        let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
        out.push(Row { path: path.clone(), name, depth, file: child.file.as_ref() });
        if child.file.is_none() && !closed.contains(&path) {
            flatten(child, &path, depth + 1, closed, out);
        }
    }
}

fn method_text(method: u16) -> String {
    match method {
        0 => "Store".into(),
        8 => "Deflate".into(),
        21 => "LZX (21)".into(),
        other => format!("Method {other}"),
    }
}

fn size_text(bytes: u64) -> String {
    let mut value = bytes as f64;
    let mut unit = 0;
    while (value / 1024.0).round() >= 1.0 && unit < 4 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", ["B", "KB", "MB", "GB", "TB"][unit])
}

/// One-line summary of a file for the "Open with" question.
pub fn describe(path: &Path) -> String {
    let Ok(info) = std::fs::metadata(path) else {
        return "The file could not be read.".into();
    };
    if info.is_dir() {
        return "Folder".into();
    }
    let size = format!("{:.1} MB", info.len() as f64 / 1_048_576.0);
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        return size;
    }
    match Archive::open(path) {
        Ok(archive) => {
            let count = |extension: &str| archive.entries.iter().filter(|e| e.name.to_lowercase().ends_with(extension)).count();
            format!(
                "{size}. {} entries: {} carbins, {} modelbins, {} textures.",
                archive.entries.len(),
                count(".carbin"),
                count(".modelbin"),
                count(".swatchbin")
            )
        }
        Err(e) => format!("The file could not be read: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_tree_rows() {
        assert_eq!((size_text(500).as_str(), size_text(1536).as_str()), ("500.0 B", "1.5 KB"));
        let mut page = ZipPage::default();
        for name in ["z.txt", "scene/a.bin", "scene/deep/b.bin"] {
            page.insert(name, File { columns: Default::default() });
        }
        let mut rows = Vec::new();
        flatten(&page.tree, "", 0, &HashSet::from(["scene/deep".to_owned()]), &mut rows);
        let paths: Vec<_> = rows.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths, ["scene", "scene/deep", "scene/a.bin", "z.txt"]);
    }
}
