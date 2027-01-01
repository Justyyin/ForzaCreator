//! What all editor pages need: undo, opening and saving, form fields and dialogs.

use crate::{
    app::Shared,
    journal, store,
    theme::{self, Kind, button, palette, strong},
};
use eframe::egui::{self, Align2, ScrollArea, FontId, Key, Modifiers, Response, RichText, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as icon;
use torqsmith_formats::{scene::Location, zip::Archive, zip_write};
use std::path::{Path, PathBuf};

/// A tool of the menu.
pub trait ToolPage {
    fn show(&mut self, ui: &mut Ui, shared: &mut Shared);
    /// Opens a file or folder that was dropped or chosen elsewhere.
    fn open(&mut self, ctx: &egui::Context, shared: &mut Shared, path: PathBuf);
    /// Documents with changes that are not saved, for the recovery after a crash
    fn unsaved(&self) -> Vec<Unsaved> {
        Vec::new()
    }
    /// For pictures of the page: does what a user would do.
    #[cfg(test)]
    fn demo(&mut self, _what: &str) {}
}

/// A changed document as it would be saved now
pub struct Unsaved {
    pub source: Source,
    pub data: Vec<u8>,
}

/// The changed ones among open documents
pub fn unsaved<'a, T: Clone + 'a>(
    files: impl IntoIterator<Item = (&'a Source, &'a History<T>, &'a dyn Fn() -> Result<Vec<u8>, String>)>,
) -> Vec<Unsaved> {
    let changed = files.into_iter().filter(|f| f.1.dirty);
    changed.filter_map(|(source, _, data)| Some(Unsaved { source: source.clone(), data: data().ok()? })).collect()
}

// ---------------------------------------------------------------- live preview

/// Notices when a file, or something in a folder, was saved by another program.
pub struct Watch {
    path: PathBuf,
    known: Option<Stamp>,
    /// A change that may not be written completely yet
    waiting: Option<Stamp>,
    looked: std::time::Instant,
}

/// Time of the last change and size
type Stamp = (std::time::SystemTime, u64);

impl Watch {
    const PAUSE: std::time::Duration = std::time::Duration::from_millis(700);

    pub fn new(path: &Path) -> Self {
        Self { path: path.to_owned(), known: Self::stamp(path), waiting: None, looked: std::time::Instant::now() }
    }

    fn stamp(path: &Path) -> Option<Stamp> {
        let data = std::fs::metadata(path).ok()?;
        if !data.is_dir() {
            return Some((data.modified().ok()?, data.len()));
        }
        // A folder is as new as its newest file.
        let (mut folders, mut seen) = (vec![path.to_owned()], 0);
        let mut newest = (data.modified().ok()?, 0);
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                let Ok(data) = entry.metadata() else { continue };
                seen += 1;
                if data.is_dir() && seen < 4000 {
                    folders.push(entry.path());
                }
                newest = (newest.0.max(data.modified().unwrap_or(newest.0)), newest.1 + data.len());
            }
        }
        Some(newest)
    }

    /// True once after every change, as soon as the file stays the same for a moment.
    pub fn changed(&mut self, ctx: &egui::Context) -> bool {
        ctx.request_repaint_after(Self::PAUSE);
        if self.looked.elapsed() < Self::PAUSE {
            return false;
        }
        self.looked = std::time::Instant::now();
        self.look()
    }

    fn look(&mut self) -> bool {
        // Some programs delete the file before they write the new one.
        let Some(now) = Self::stamp(&self.path) else { return false };
        if self.known == Some(now) {
            self.waiting = None;
            return false;
        }
        if self.waiting != Some(now) {
            self.waiting = Some(now);
            return false;
        }
        (self.known, self.waiting) = (Some(now), None);
        true
    }
}

// ---------------------------------------------------------------- undo

/// Earlier and later states of a document.
pub struct History<T> {
    snapshot: T,
    past: Vec<T>,
    future: Vec<T>,
    /// Edits with the same key, such as typing into one field, form one step.
    key: String,
    pub dirty: bool,
}

impl<T: Clone> History<T> {
    const LIMIT: usize = 100;

    pub fn new(state: &T) -> Self {
        Self { snapshot: state.clone(), past: Vec::new(), future: Vec::new(), key: String::new(), dirty: false }
    }
    /// Call after every change. An empty key always makes a step of its own.
    pub fn changed(&mut self, state: &T, key: &str) {
        let before = std::mem::replace(&mut self.snapshot, state.clone());
        if key.is_empty() || self.key != key {
            self.past.push(before);
            if self.past.len() > Self::LIMIT {
                self.past.remove(0);
            }
        }
        self.key = key.into();
        self.future.clear();
        self.dirty = true;
    }
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
    pub fn undo(&mut self, state: &mut T) {
        if let Some(before) = self.past.pop() {
            self.future.push(std::mem::replace(state, before));
            self.settle(state);
        }
    }
    pub fn redo(&mut self, state: &mut T) {
        if let Some(after) = self.future.pop() {
            self.past.push(std::mem::replace(state, after));
            self.settle(state);
        }
    }
    fn settle(&mut self, state: &T) {
        self.snapshot = state.clone();
        self.key.clear();
        self.dirty = true;
    }

    /// Undo and Redo buttons with their shortcuts. Returns true when the document was changed.
    pub fn buttons(&mut self, ui: &mut Ui, state: &mut T) -> bool {
        let redo_key = shortcut(ui, Modifiers::COMMAND, Key::Y) || shortcut(ui, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
        let undo_key = shortcut(ui, Modifiers::COMMAND, Key::Z);
        let undo = command(ui, icon::ARROW_COUNTER_CLOCKWISE, "Undo", "Undo the last change", self.can_undo());
        let redo = command(ui, icon::ARROW_CLOCKWISE, "Redo", "Redo the last undone change", self.can_redo());
        if (undo || undo_key) && self.can_undo() {
            self.undo(state);
            return true;
        }
        if (redo || redo_key) && self.can_redo() {
            self.redo(state);
            return true;
        }
        false
    }
}

/// Work on another thread; the window stays usable.
pub struct Job<T>(std::sync::mpsc::Receiver<T>);

impl<T: Send + 'static> Job<T> {
    pub fn start(ctx: &egui::Context, work: impl FnOnce() -> T + Send + 'static) -> Self {
        let (sender, receiver) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = sender.send(work());
            ctx.request_repaint();
        });
        Self(receiver)
    }
    /// The result, once. `Err` when the work ended without one.
    pub fn poll(&self) -> Option<Result<T, String>> {
        match self.0.try_recv() {
            Ok(value) => Some(Ok(value)),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err("The operation stopped unexpectedly. No file was finished.".into())),
        }
    }
}

// ---------------------------------------------------------------- files

/// Where a document came from and where Save writes it.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    New(String),
    File(PathBuf),
    /// Archive and the name inside it
    Zip(PathBuf, String),
}

impl Source {
    pub fn from(location: &Location) -> Self {
        match location {
            Location::File(path) => Self::File(path.clone()),
            Location::Zip(path, entry) => Self::Zip(path.clone(), entry.clone()),
        }
    }
    pub fn name(&self) -> String {
        match self {
            Source::New(name) => name.clone(),
            Source::File(path) => file_name(path),
            Source::Zip(_, entry) => torqsmith_formats::scene::file_name(entry).to_owned(),
        }
    }
    /// Name with the archive in front, for lists of open files.
    pub fn label(&self) -> String {
        match self {
            Source::Zip(path, _) => format!("[{}] {}", file_name(path), self.name()),
            _ => self.name(),
        }
    }
    pub fn is_new(&self) -> bool {
        matches!(self, Source::New(_))
    }
    pub fn read(&self) -> Result<Vec<u8>, String> {
        match self {
            Source::New(_) => Err("This file has not been saved yet".into()),
            Source::File(path) => std::fs::read(path).map_err(|e| format!("{}: {e}", path.display())),
            Source::Zip(path, entry) => {
                let archive = Archive::open(path).map_err(|e| e.to_string())?;
                let entry = archive.find(entry).ok_or_else(|| format!("{entry} is no longer in the archive"))?;
                archive.extract(entry).map_err(|e| e.to_string())
            }
        }
    }
    /// Writes over the file or archive entry, after a backup.
    pub fn write(&self, data: &[u8]) -> Result<(), String> {
        match self {
            Source::New(_) => Err("Choose a file name first".into()),
            Source::File(path) => write_file(path, data),
            Source::Zip(path, entry) => {
                store::backup(path)?;
                let before = journal::before_entry(path, entry);
                let result = zip_write::replace(path, entry, data).map_err(|e| {
                    let text = e.to_string();
                    if text.contains("method 21") {
                        return format!(
                            "The game stores {} with LZX compression, which cannot be replaced inside the ZIP. Extract the car ZIP in \
                             the Zip Viewer, edit the unpacked file and build a new ZIP. The archive was not changed.",
                            self.name()
                        );
                    }
                    text
                });
                if let Some(before) = before {
                    before.done(data, &result);
                }
                result
            }
        }
    }
}

pub fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// Backs up an existing file and replaces it in one step.
pub fn write_file(path: &Path, data: &[u8]) -> Result<(), String> {
    if path.exists() {
        store::backup(path)?;
    }
    let before = journal::before_file(path);
    let temporary = path.with_file_name(format!(".{}.{}.tmp", file_name(path), std::process::id()));
    let result = std::fs::write(&temporary, data).and_then(|()| std::fs::rename(&temporary, path)).map_err(|e| {
        let _ = std::fs::remove_file(&temporary);
        format!("{}: {e}", path.display())
    });
    if let Some(before) = before {
        before.done(data, &result);
    }
    result
}

pub fn pick(label: &str, extensions: &[&str]) -> Option<PathBuf> {
    rfd::FileDialog::new().add_filter(label, extensions).add_filter("All files", &["*"]).pick_file()
}

pub fn pick_many(label: &str, extensions: &[&str]) -> Vec<PathBuf> {
    rfd::FileDialog::new().add_filter(label, extensions).add_filter("All files", &["*"]).pick_files().unwrap_or_default()
}

pub fn pick_save(name: &str, label: &str, extension: &str) -> Option<PathBuf> {
    let path = rfd::FileDialog::new().add_filter(label, &[extension]).set_file_name(name).save_file()?;
    Some(if path.extension().is_some() { path } else { path.with_extension(extension) })
}

/// The file itself, or every entry of a ZIP with one of the extensions.
pub fn sources(path: &Path, wanted: impl Fn(&str) -> bool) -> Result<Vec<Source>, String> {
    if !has_extension(path, "zip") {
        return Ok(vec![Source::File(path.to_owned())]);
    }
    let archive = Archive::open(path).map_err(|e| e.to_string())?;
    let found = archive.entries.iter().filter(|e| wanted(&e.name.to_lowercase()));
    Ok(found.map(|e| Source::Zip(path.to_owned(), e.name.clone())).collect())
}

pub fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(extension))
}

// ---------------------------------------------------------------- commands

/// Button of the command row. Returns true on a click.
pub fn command(ui: &mut Ui, symbol: &str, text: &str, hint: &str, enabled: bool) -> bool {
    ui.add_enabled_ui(enabled, |ui| button(ui, symbol, text, Kind::Ghost).on_hover_text(hint).clicked()).inner
}

/// Whether a shortcut was pressed. Text fields keep their own undo and clipboard keys.
pub fn shortcut(ui: &Ui, modifiers: Modifiers, key: Key) -> bool {
    let editing = matches!(key, Key::Z | Key::Y | Key::C | Key::V | Key::A) && ui.ctx().egui_wants_keyboard_input();
    !editing && ui.ctx().input_mut(|i| i.consume_key(modifiers, key))
}

/// File name and message at the end of the command row.
pub fn status(ui: &mut Ui, file: &str, message: &str) {
    ui.add_space(12.0);
    if !file.is_empty() {
        ui.label(strong(file, 12.0));
    }
    let color = palette(ui).secondary;
    ui.label(RichText::new(message).size(12.0).color(color));
}

/// The file shortcuts all editors share.
pub struct Keys {
    pub new: bool,
    pub open: bool,
    pub save: bool,
    pub save_as: bool,
    pub close: bool,
}

pub fn file_keys(ui: &Ui) -> Keys {
    let key = |modifiers, key| shortcut(ui, modifiers, key);
    // Shift first, because the shorter combination would match as well.
    let save_as = key(Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
    Keys {
        new: key(Modifiers::COMMAND, Key::N),
        open: key(Modifiers::COMMAND, Key::O),
        save: key(Modifiers::COMMAND, Key::S),
        save_as,
        close: key(Modifiers::COMMAND, Key::W),
    }
}

pub enum Tab {
    Select(usize),
    Close(usize),
}

/// Heading that switches between the views of a page, with a line under the active one.
pub fn pivot(ui: &mut Ui, active: bool, title: &str) -> bool {
    let p = palette(ui);
    let font = FontId::new(16.0, if active { theme::semibold() } else { egui::FontFamily::Proportional });
    let galley = ui.painter().layout_no_wrap(title.into(), font, if active { p.text } else { p.secondary });
    let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(16.0, 14.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS, p.subtle);
    }
    ui.painter().galley(rect.min + vec2(8.0, 5.0), galley, p.text);
    if active {
        let line = egui::Rect::from_min_max(rect.left_bottom() + vec2(8.0, -4.0), rect.right_bottom() - vec2(8.0, 1.0));
        ui.painter().rect_filled(line, 1.5, ui.visuals().selection.bg_fill);
    }
    response.clicked()
}

/// Open files next to each other.
pub fn tab_bar(ui: &mut Ui, names: &[String], active: usize) -> Option<Tab> {
    let mut action = None;
    ScrollArea::horizontal().id_salt("tabs").show(ui, |ui| {
        ui.horizontal(|ui| {
            for (i, name) in names.iter().enumerate() {
                if ui.add(egui::Button::new(name).selected(i == active).fill(egui::Color32::TRANSPARENT)).clicked() {
                    action = Some(Tab::Select(i));
                }
                if theme::button(ui, icon::X, "", Kind::Ghost).on_hover_text("Close tab").clicked() {
                    action = Some(Tab::Close(i));
                }
            }
        });
    });
    action
}

// ---------------------------------------------------------------- dialogs

/// Dialog with a title, content and two buttons. Returns Some(true) for the first button.
pub fn dialog(ctx: &egui::Context, title: &str, accept: &str, enabled: bool, content: impl FnOnce(&mut Ui)) -> Option<bool> {
    let mut answer = None;
    let frame = egui::Frame::popup(&ctx.style_of(ctx.theme())).corner_radius(12).inner_margin(24);
    let modal = egui::Modal::new(egui::Id::unique(("kit-dialog", title))).frame(frame).show(ctx, |ui| {
        ui.set_width(460.0);
        ui.label(strong(title, 20.0));
        ui.add_space(4.0);
        egui::ScrollArea::vertical().max_height(ctx.content_rect().height() - 220.0).show(ui, content);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let half = vec2((ui.available_width() - 8.0) / 2.0, 28.0);
            ui.add_enabled_ui(enabled, |ui| {
                if theme::sized_button(ui, "", accept, Kind::Accent, half).clicked() {
                    answer = Some(true);
                }
            });
            if theme::sized_button(ui, "", "Cancel", Kind::Standard, half).clicked() {
                answer = Some(false);
            }
        });
    });
    if modal.should_close() { Some(false) } else { answer }
}

// ---------------------------------------------------------------- form fields

/// Small grey label above or in front of a field.
pub fn label(ui: &mut Ui, text: &str) -> Response {
    let color = palette(ui).secondary;
    ui.label(RichText::new(text).size(12.0).color(color))
}

pub fn text_field(ui: &mut Ui, value: &mut String, width: f32, hint: &str) -> bool {
    let edit = egui::TextEdit::singleline(value).hint_text(hint).desired_width(width - 16.0).margin(vec2(8.0, 5.0));
    ui.add(edit).changed()
}

pub fn search_field(ui: &mut Ui, value: &mut String, hint: &str) -> bool {
    let width = ui.available_width();
    text_field(ui, value, width, hint)
}

/// Number that can be typed or dragged.
pub fn number(ui: &mut Ui, value: &mut f64, width: f32) -> bool {
    let speed = (value.abs() * 0.01).max(0.001);
    let field = egui::DragValue::new(value).speed(speed).max_decimals(6).update_while_editing(false);
    ui.add_sized([width, 28.0], field).changed()
}

pub fn number32(ui: &mut Ui, value: &mut f32, width: f32) -> bool {
    let mut wide = *value as f64;
    let changed = number(ui, &mut wide, width);
    if changed {
        *value = wide as f32;
    }
    changed
}

pub fn integer<T: egui::emath::Numeric>(ui: &mut Ui, value: &mut T, width: f32) -> bool {
    ui.add_sized([width, 28.0], egui::DragValue::new(value).speed(0.1).update_while_editing(false)).changed()
}

/// Number in hexadecimal, taken over when the field is left. `digits` includes leading zeros.
pub fn hex(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, value: &mut u64, digits: usize, width: f32) -> bool {
    let shown = format!("0x{value:0digits$X}");
    let typed = text_when_done(ui, id, &shown, width, &shown);
    let Some(number) = typed.and_then(|t| {
        let t = t.trim().to_lowercase();
        u64::from_str_radix(t.trim_start_matches("0x"), 16).ok()
    }) else {
        return false;
    };
    let number = if digits >= 16 { number } else { number & ((1 << (digits * 4)) - 1) };
    std::mem::replace(value, number) != number
}

/// Text field whose new text is only returned when the user leaves it.
pub fn text_when_done(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, text: &str, width: f32, hint: &str) -> Option<String> {
    let id = ui.scope_id().with(id);
    let mut edited = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| text.to_owned());
    let edit = egui::TextEdit::singleline(&mut edited).id(id).hint_text(hint).desired_width(width - 16.0).margin(vec2(8.0, 5.0));
    let response = ui.add(edit);
    if response.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, edited));
        return None;
    }
    ui.data_mut(|d| d.remove::<String>(id));
    (response.lost_focus() && edited != text).then_some(edited)
}

pub fn check<T: Copy + Default + PartialEq + From<bool>>(ui: &mut Ui, value: &mut T, text: &str, hint: &str) -> bool {
    let mut on = *value != T::default();
    let response = ui.checkbox(&mut on, text);
    let changed = response.changed();
    if !hint.is_empty() {
        response.on_hover_text(hint);
    }
    if changed {
        *value = on.into();
    }
    changed
}

/// Check box for one bit of a number.
pub fn bit(ui: &mut Ui, value: &mut u32, mask: u32, text: &str) -> bool {
    let mut on = *value & mask != 0;
    let changed = ui.checkbox(&mut on, text).changed();
    if changed {
        *value = if on { *value | mask } else { *value & !mask };
    }
    changed
}

/// Colour as button and as numbers from 0 to 1.
pub fn color(ui: &mut Ui, value: &mut torqsmith_formats::glam::Vec3) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let mut bytes = value.to_array().map(|v| (v * 255.0).clamp(0.0, 255.0) as u8);
        if ui.color_edit_button_srgb(&mut bytes).changed() {
            *value = torqsmith_formats::glam::Vec3::from_array(bytes.map(|b| b as f32 / 255.0));
            changed = true;
        }
        for (name, component) in [("R", &mut value.x), ("G", &mut value.y), ("B", &mut value.z)] {
            label(ui, name);
            changed |= number32(ui, component, 80.0);
        }
    });
    changed
}

/// Label in a column of fixed width with a field behind it.
pub fn row<R>(ui: &mut Ui, width: f32, text: &str, field: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
        let color = palette(ui).secondary;
        ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, text, FontId::proportional(13.0), color);
        field(ui)
    })
    .inner
}

pub fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(strong(text, 14.0));
}

/// Line of a list with an optional second line.
pub fn list_row(ui: &mut Ui, selected: bool, title: &str, detail: &str) -> Response {
    let p = palette(ui);
    let height = if detail.is_empty() { 30.0 } else { 42.0 };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    if selected || response.hovered() {
        ui.painter().rect_filled(rect.shrink2(vec2(0.0, 1.0)), theme::RADIUS, p.subtle);
    }
    if selected {
        crate::pages::indicator(ui, rect);
    }
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    // what is too long ends with three dots
    let line = |y: f32, text: &str, size: f32, color: egui::Color32| {
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), FontId::proportional(size), color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 20.0);
        let galley = painter.layout_job(job);
        painter.galley(pos2(rect.left() + 12.0, y - galley.size().y / 2.0), galley, color);
    };
    if detail.is_empty() {
        line(rect.center().y, title, 13.0, p.text);
    } else {
        line(rect.top() + 14.0, title, 13.0, p.text);
        line(rect.top() + 30.0, detail, 11.0, p.secondary);
    }
    response
}

/// Panel with the look of the original's boxes that fills the given width.
pub fn panel<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    let fill = palette(ui).layer_alt;
    crate::theme::glass(ui, fill, 12, 10, content)
}

/// Splits the remaining space into columns with the given shares and shows a panel in each.
pub fn columns(ui: &mut Ui, shares: &[f32], mut content: impl FnMut(&mut Ui, usize)) {
    let area = ui.available_rect_before_wrap();
    let gap = 10.0;
    let total: f32 = shares.iter().sum();
    let room = area.width() - gap * (shares.len() - 1) as f32;
    let mut x = area.left();
    for (i, share) in shares.iter().enumerate() {
        let width = room * share / total;
        let rect = egui::Rect::from_min_size(pos2(x, area.top()), vec2(width, area.height()));
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect).id_salt(("column", i)), |ui| {
            ui.set_clip_rect(rect.intersect(ui.clip_rect()));
            panel(ui, |ui| {
                ui.set_height(ui.available_height());
                content(ui, i);
            });
        });
        x += width + gap;
    }
    ui.allocate_rect(area, Sense::hover());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_watch_waits_until_a_file_is_complete() {
        let folder = std::env::temp_dir().join(format!("torqsmith-watch-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("inside")).unwrap();
        let path = folder.join("inside/a.txt");
        std::fs::write(&path, "1").unwrap();
        let (mut file, mut all) = (Watch::new(&path), Watch::new(&folder));
        assert!(!file.look() && !all.look());
        std::fs::write(&path, "12").unwrap();
        assert!(!file.look() && !all.look());
        std::fs::write(&path, "123").unwrap();
        assert!(!file.look());
        assert!(file.look() && !file.look());
        assert!(!all.look() && all.look() && !all.look());
        std::fs::remove_file(&path).unwrap();
        assert!(!file.look());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn typing_is_one_undo_step() {
        let mut state = String::new();
        let mut history = History::new(&state);
        for c in ["a", "b", "c"] {
            state.push_str(c);
            history.changed(&state, "name");
        }
        state.push('!');
        history.changed(&state, "");
        history.undo(&mut state);
        assert_eq!(state, "abc");
        history.undo(&mut state);
        assert_eq!(state, "");
        assert!(!history.can_undo());
        history.redo(&mut state);
        assert_eq!(state, "abc");
        state.push('x');
        history.changed(&state, "name");
        assert!(!history.can_redo());
    }
}
