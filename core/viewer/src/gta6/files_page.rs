//! File & Texture Editor: data, text tables and textures of the game. Changes are kept in the folder of a mod.

use super::{
    code::{self, Language},
    engine::{Gta, Task, files_in, finished},
    extension, handed, last_name,
    mod_bar::ModBar,
    mods::{self, GROUPS, GameFile, Kind},
};
use crate::{
    app::Shared,
    data::Page,
    kit::{self, History, Tab, ToolPage},
    theme::{self, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Sense, Ui, vec2};
use egui_phosphor::regular as icon;
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
};

/// What was changed in a file, compared with the game
#[derive(Clone, PartialEq, Debug)]
enum Content {
    Code(String),
    /// Only the words that differ from the game's
    Table(BTreeMap<String, String>),
    /// Pictures that take the place of textures, by name
    Textures(BTreeMap<String, PathBuf>),
}

struct Open {
    file: GameFile,
    content: Content,
    history: History<Content>,
    /// The version of the game
    stock: Stock,
    selected: Option<String>,
    search: String,
    only_changed: bool,
}

enum Stock {
    Code(String),
    Table(BTreeMap<String, String>),
    Textures(BTreeMap<String, PathBuf>),
}

/// Reads a file of the game and what the mod has made of it.
fn read(file: GameFile, folder: &Path) -> Result<Open, String> {
    let mine = file.inside(folder);
    let text = |p: &Path| std::fs::read(p).map(|b| String::from_utf8_lossy(&b).replace("\r\n", "\n")).map_err(|e| format!("{}: {e}", p.display()));
    let pictures = |folder: &Path| -> BTreeMap<String, PathBuf> {
        let all = files_in(folder).into_iter().filter(|f| kit::has_extension(f, "png"));
        all.map(|f| (f.file_stem().unwrap_or_default().to_string_lossy().into_owned(), f)).collect()
    };
    let (stock, content) = match file.kind {
        Kind::Code => {
            let stock = text(&file.stock)?;
            let now = if mine.is_file() { text(&mine)? } else { stock.clone() };
            (Stock::Code(stock), Content::Code(now))
        }
        Kind::Table => (Stock::Table(mods::read_table(&file.stock)?), Content::Table(if mine.is_file() { mods::read_table(&mine)? } else { BTreeMap::new() })),
        Kind::Textures => (Stock::Textures(pictures(&file.stock)), Content::Textures(pictures(&mine))),
    };
    let history = History::new(&content);
    Ok(Open { file, content, history, stock, selected: None, search: String::new(), only_changed: false })
}

impl Open {
    /// Whether the mod differs from the game here
    fn differs(&self) -> bool {
        match (&self.content, &self.stock) {
            (Content::Code(now), Stock::Code(stock)) => now != stock,
            (Content::Table(changed), _) => !changed.is_empty(),
            (Content::Textures(changed), _) => !changed.is_empty(),
            _ => false,
        }
    }

    /// Writes the changes into the mod. What is as in the game again is taken out of it.
    fn save(&mut self, folder: &Path) -> Result<(), String> {
        let mine = self.file.inside(folder);
        let differs = self.differs();
        match &mut self.content {
            Content::Textures(changed) => {
                let known: Vec<String> = files_in(&mine).iter().filter(|f| kit::has_extension(f, "png")).map(|f| kit::file_name(f)).collect();
                for name in known.iter().filter(|n| !changed.contains_key(n.trim_end_matches(".png"))) {
                    let file = mine.join(name);
                    crate::store::backup(&file)?;
                    std::fs::remove_file(&file).map_err(|e| format!("{}: {e}", file.display()))?;
                }
                for (name, picture) in changed.iter_mut() {
                    let target = mine.join(format!("{name}.png"));
                    if *picture != target {
                        std::fs::create_dir_all(&mine).map_err(|e| e.to_string())?;
                        kit::write_file(&target, &std::fs::read(&*picture).map_err(|e| format!("{}: {e}", picture.display()))?)?;
                        *picture = target;
                    }
                }
                if changed.is_empty() {
                    let _ = std::fs::remove_dir(&mine);
                }
            }
            _ if !differs => {
                if mine.is_file() {
                    crate::store::backup(&mine)?;
                    std::fs::remove_file(&mine).map_err(|e| format!("{}: {e}", mine.display()))?;
                }
            }
            Content::Code(text) => write(&mine, text)?,
            Content::Table(changed) => write(&mine, &serde_json::to_string_pretty(changed).map_err(|e| e.to_string())?)?,
        }
        self.history.dirty = false;
        Ok(())
    }
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::create_dir_all(path.parent().expect("has one")).map_err(|e| format!("{}: {e}", path.display()))?;
    kit::write_file(path, text.as_bytes())
}

/// Fits a picture to the size of the texture it takes the place of.
fn fit(picture: &Path, stock: &Path, name: &str) -> Result<PathBuf, String> {
    let (width, height) = image::image_dimensions(stock).map_err(|e| e.to_string())?;
    let data = std::fs::read(picture).map_err(|e| e.to_string())?;
    let image = image::load_from_memory(&data).map_err(|e| format!("{} is not a picture: {e}", kit::file_name(picture)))?.into_rgba8();
    let image = if image.dimensions() == (width, height) { image } else { image::imageops::resize(&image, width, height, image::imageops::FilterType::Lanczos3) };
    let folder = Gta::now().work().join("files/pictures");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let target = folder.join(format!("{name}-{}.png", crate::view::next_id()));
    image.save(&target).map_err(|e| e.to_string())?;
    Ok(target)
}

enum Done {
    List(Vec<String>),
    Open(Box<Open>),
    Texture(String, String, PathBuf),
}

#[derive(Default)]
pub struct FilesPage {
    all: Vec<String>,
    listed: String,
    search: String,
    group: usize,
    /// Places in the list that fit the search
    found: Vec<usize>,
    open: Vec<Open>,
    active: usize,
    waiting: Vec<String>,
    task: Option<Task<Done>>,
    bar: ModBar,
    edit_mod: String,
    pictures: HashMap<PathBuf, Option<egui::TextureHandle>>,
    close: Option<usize>,
}

impl ToolPage for FilesPage {
    fn open(&mut self, _ctx: &egui::Context, _shared: &mut Shared, _path: PathBuf) {}

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(result) = finished(ui.ctx(), &mut self.task) {
            match result {
                Ok(Done::List(all)) => {
                    self.all = all;
                    self.filter();
                }
                Ok(Done::Open(open)) => {
                    self.open.push(*open);
                    self.active = self.open.len() - 1;
                }
                Ok(Done::Texture(entry, name, path)) => {
                    if let Some(open) = self.open.iter_mut().find(|o| o.file.entry == entry)
                        && let Stock::Textures(all) = &mut open.stock
                    {
                        all.insert(name.clone(), path);
                        (open.selected, open.search) = (Some(name), String::new());
                    }
                }
                Err(e) => shared.error(e),
            }
        }
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            if super::ready(ui, shared) {
                self.page(ui, shared);
            }
        });
    }
}

impl FilesPage {
    fn page(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let now = Gta::now();
        self.waiting.extend(handed(Page::GtaFiles));
        if self.task.is_none() {
            if let Some(entry) = self.waiting.pop() {
                self.open_entry(ui.ctx(), entry);
            } else if self.listed != now.game {
                self.listed = now.game.clone();
                self.task = Some(Task::start(ui.ctx(), "Reading the list of files", |run| mods::editable(run).map(Done::List)));
            }
        }
        if self.edit_mod != now.edit_mod {
            // The same files, as the other mod has them
            self.edit_mod = now.edit_mod.clone();
            self.waiting.extend(self.open.drain(..).map(|o| o.file.entry));
            self.active = 0;
        }
        if let Some(task) = &self.task {
            super::working(ui, task);
        }
        let area = ui.available_rect_before_wrap();
        let main = egui::Rect::from_min_max(area.min, egui::pos2(area.right(), area.bottom() - 40.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(main), |ui| {
            kit::columns(ui, &[0.28, 0.72], |ui, column| if column == 0 { self.list(ui, &now) } else { self.document(ui, shared) });
        });
        ui.add_space(6.0);
        let unsaved = self.open.iter().any(|o| o.history.dirty);
        if self.bar.show(ui, shared, unsaved).save {
            let folder = now.mod_folder(&now.edit_mod);
            for open in self.open.iter_mut().filter(|o| o.history.dirty) {
                match open.save(&folder) {
                    Ok(()) => shared.status = format!("Saved into {}", folder.display()),
                    Err(e) => shared.error(e),
                }
            }
        }
        if let Some(index) = self.close {
            let name = self.open.get(index).map(|o| last_name(&o.file.entry).to_owned()).unwrap_or_default();
            let answer = kit::dialog(ui.ctx(), "Close without saving?", "Close", true, |ui| {
                ui.label(format!("The unsaved changes to {name} are lost."));
            });
            if let Some(yes) = answer {
                self.close = None;
                if yes {
                    self.remove(index);
                }
            }
        }
    }

    fn remove(&mut self, index: usize) {
        if index < self.open.len() {
            self.open.remove(index);
            self.active = self.active.min(self.open.len().saturating_sub(1));
        }
    }

    fn open_entry(&mut self, ctx: &egui::Context, entry: String) {
        if let Some(index) = self.open.iter().position(|o| o.file.entry == entry) {
            self.active = index;
            return;
        }
        self.task = Some(Task::start(ctx, "Opening", move |run| {
            let now = Gta::now();
            read(mods::open(run, &entry)?, &now.mod_folder(&now.edit_mod)).map(|o| Done::Open(Box::new(o)))
        }));
    }

    fn filter(&mut self) {
        let words = self.search.trim().to_lowercase();
        let words: Vec<&str> = words.split_whitespace().collect();
        let fits = |p: &String| mods::in_group(p, self.group) && { let p = p.to_lowercase(); words.iter().all(|w| p.contains(w)) };
        self.found = (0..self.all.len()).filter(|&i| fits(&self.all[i])).collect();
    }

    fn list(&mut self, ui: &mut Ui, now: &Gta) {
        let mut open = None;
        let changed = mods::changed_files(&now.mod_folder(&now.edit_mod));
        if !changed.is_empty() {
            kit::heading(ui, "In this mod");
            ScrollArea::vertical().id_salt("changed").max_height(150.0).show(ui, |ui| {
                for entry in changed {
                    ui.add_enabled_ui(mods::can_edit(&entry), |ui| {
                        if kit::list_row(ui, false, last_name(&entry), "").on_hover_text(&entry).clicked() {
                            open = Some(entry);
                        }
                    });
                }
            });
        }
        kit::heading(ui, "Files of the game");
        let before = self.group;
        egui::ComboBox::from_id_salt("gta-file-group").width(ui.available_width()).selected_text(GROUPS[self.group]).show_ui(ui, |ui| {
            for (i, name) in GROUPS.iter().enumerate() {
                ui.selectable_value(&mut self.group, i, *name);
            }
        });
        if kit::search_field(ui, &mut self.search, "Search, several words are allowed") || before != self.group {
            self.filter();
        }
        ui.label(RichText::new(format!("{} of {}", self.found.len(), self.all.len())).size(11.0).color(palette(ui).secondary));
        ScrollArea::vertical().id_salt("files").auto_shrink(false).show_rows(ui, 42.0, self.found.len(), |ui, range| {
            for &i in &self.found[range] {
                let path = &self.all[i];
                let folder = path.rsplit_once('/').map_or("", |p| p.0);
                if kit::list_row(ui, false, last_name(path), folder).on_hover_text(path).clicked() {
                    open = Some(path.clone());
                }
            }
        });
        self.waiting.extend(open);
    }

    fn document(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if self.open.is_empty() {
            let rect = ui.available_rect_before_wrap();
            return theme::empty_state(ui, rect, icon::FILE_CODE, "No file open", "Choose a file on the left.", "Data opens as XML or text, words as a table, textures as pictures. The files of the game stay as they are.");
        }
        let names: Vec<String> = self.open.iter().map(|o| format!("{}{}", if o.history.dirty { "● " } else { "" }, last_name(&o.file.entry))).collect();
        match kit::tab_bar(ui, &names, self.active) {
            Some(Tab::Select(i)) => self.active = i,
            Some(Tab::Close(i)) if self.open[i].history.dirty => self.close = Some(i),
            Some(Tab::Close(i)) => return self.remove(i),
            None => {}
        }
        let open = &mut self.open[self.active];
        ui.horizontal(|ui| {
            open.history.buttons(ui, &mut open.content);
            if kit::command(ui, icon::CLOCK_COUNTER_CLOCKWISE, "Back to original", "Takes all changes to this file back", open.differs()) {
                open.content = match &open.stock {
                    Stock::Code(text) => Content::Code(text.clone()),
                    Stock::Table(_) => Content::Table(BTreeMap::new()),
                    Stock::Textures(_) => Content::Textures(BTreeMap::new()),
                };
                open.history.changed(&open.content, "");
            }
            ui.label(RichText::new(&open.file.entry).size(11.0).color(palette(ui).secondary));
        });
        match open.file.kind {
            Kind::Code => {
                let Content::Code(text) = &mut open.content else { return };
                let shown = format!("{}{}", open.file.entry, open.file.form);
                if code::edit(ui, &open.file.entry, text, Language::of(&shown)) {
                    open.history.changed(&open.content, "typing");
                }
            }
            Kind::Table => table(ui, open),
            Kind::Textures => {
                let free = self.task.is_none();
                if let Some(name) = textures(ui, shared, open, &mut self.pictures).filter(|_| free) {
                    let store = open.file.entry.clone();
                    self.task = Some(Task::start(ui.ctx(), "Opening the texture", move |run| {
                        let path = mods::store_texture(run, &store, &name)?;
                        Ok(Done::Texture(store, name, path))
                    }));
                }
            }
        }
    }
}

/// Words of the game: labels, what is shown for them, and a field for new words
fn table(ui: &mut Ui, open: &mut Open) {
    let (Stock::Table(stock), Content::Table(changed)) = (&open.stock, &mut open.content) else { return };
    ui.horizontal(|ui| {
        kit::text_field(ui, &mut open.search, (ui.available_width() - 140.0).max(120.0), "Search labels and words");
        ui.checkbox(&mut open.only_changed, "Only changed");
    });
    let words = open.search.trim().to_lowercase();
    let now = |label: &str| changed.get(label).or_else(|| stock.get(label)).cloned().unwrap_or_default();
    let rows: Vec<&String> = stock
        .keys()
        .filter(|l| (!open.only_changed || changed.contains_key(*l)) && (words.is_empty() || l.to_lowercase().contains(&words) || now(l).to_lowercase().contains(&words)))
        .collect();
    ui.label(RichText::new(format!("{} of {} texts", rows.len(), stock.len())).size(11.0).color(palette(ui).secondary));
    let height = (ui.available_height() - 150.0).max(80.0);
    ScrollArea::vertical().id_salt("words").max_height(height).auto_shrink(false).show_rows(ui, 42.0, rows.len(), |ui, range| {
        for label in &rows[range] {
            let mark = if changed.contains_key(*label) { "● " } else { "" };
            if kit::list_row(ui, open.selected.as_ref() == Some(label), &format!("{mark}{}", now(label).replace('\n', " ")), label).clicked() {
                open.selected = Some((*label).clone());
            }
        }
    });
    let Some(label) = open.selected.clone() else { return };
    ui.separator();
    ui.label(strong(&label, 13.0));
    let mut text = now(&label);
    let edited = ui.add(egui::TextEdit::multiline(&mut text).desired_width(f32::INFINITY).desired_rows(3)).changed();
    let original = stock.get(&label).cloned().unwrap_or_default();
    let reset = kit::command(ui, icon::CLOCK_COUNTER_CLOCKWISE, "Original words", "Puts the words of the game back", changed.contains_key(&label));
    if edited || reset {
        if reset || text == original {
            changed.remove(&label);
        } else {
            changed.insert(label.clone(), text);
        }
        open.history.changed(&open.content, &label);
    }
}

/// Tiles with the textures. Gives the name of one to open from a store.
fn textures(ui: &mut Ui, shared: &mut Shared, open: &mut Open, pictures: &mut HashMap<PathBuf, Option<egui::TextureHandle>>) -> Option<String> {
    let (Stock::Textures(stock), Content::Textures(changed)) = (&open.stock, &mut open.content) else { return None };
    let store = extension(&open.file.entry) == "ttpf";
    let mut wanted = None;
    let mut step = false;
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 330.0).max(120.0);
        kit::text_field(ui, &mut open.search, width, if store { "Name of a texture, then Open" } else { "Search textures" });
        if store && kit::command(ui, icon::MAGNIFYING_GLASS, "Open", "A store holds thousands of pictures; each is opened by its name", !open.search.trim().is_empty()) {
            wanted = Some(open.search.trim().to_owned());
        }
        let chosen = open.selected.clone().filter(|s| stock.contains_key(s) || changed.contains_key(s));
        if kit::command(ui, icon::IMAGE, "Replace", "Any picture; it is fitted to the size of the texture", chosen.is_some())
            && let Some(name) = &chosen
            && let Some(picture) = kit::pick("Pictures", &["png", "jpg", "jpeg", "webp", "bmp", "tga"])
        {
            match fit(&picture, stock.get(name).or_else(|| changed.get(name)).expect("one has it"), name) {
                Ok(made) => {
                    changed.insert(name.clone(), made);
                    step = true;
                }
                Err(e) => shared.error(e),
            }
        }
        if kit::command(ui, icon::EXPORT, "Export", "Saves the picture as PNG", chosen.is_some())
            && let Some(name) = &chosen
            && let Some(target) = kit::pick_save(&format!("{name}.png"), "Picture", "png")
        {
            let source = changed.get(name).or_else(|| stock.get(name)).expect("one has it");
            match std::fs::read(source).map_err(|e| e.to_string()).and_then(|d| kit::write_file(&target, &d)) {
                Ok(()) => shared.saved(&target),
                Err(e) => shared.error(e),
            }
        }
        if kit::command(ui, icon::CLOCK_COUNTER_CLOCKWISE, "", "Back to the picture of the game", chosen.as_ref().is_some_and(|c| changed.contains_key(c))) {
            changed.remove(chosen.as_ref().expect("checked"));
            step = true;
        }
    });
    let words = if store { String::new() } else { open.search.trim().to_lowercase() };
    let mut names: Vec<&String> = stock.keys().chain(changed.keys()).filter(|n| n.to_lowercase().contains(&words)).collect();
    names.sort();
    names.dedup();
    const TILE: egui::Vec2 = egui::Vec2::new(148.0, 172.0);
    let across = ((ui.available_width() / (TILE.x + 8.0)) as usize).max(1);
    ScrollArea::vertical().id_salt("tiles").auto_shrink(false).show_rows(ui, TILE.y, names.len().div_ceil(across), |ui, range| {
        for row in range {
            ui.horizontal(|ui| {
                for name in names.iter().skip(row * across).take(across) {
                    let path = changed.get(*name).or_else(|| stock.get(*name)).expect("one has it");
                    let (rect, response) = ui.allocate_exact_size(TILE, Sense::click());
                    let p = palette(ui);
                    if open.selected.as_ref() == Some(*name) || response.hovered() {
                        ui.painter().rect_filled(rect, 8.0, p.subtle);
                    }
                    let picture = pictures.entry(path.clone()).or_insert_with(|| {
                        let small = image::open(path).ok()?.thumbnail(280, 280).into_rgba8();
                        let size = [small.width() as usize, small.height() as usize];
                        Some(ui.ctx().load_texture(name.as_str(), egui::ColorImage::from_rgba_unmultiplied(size, &small), Default::default()))
                    });
                    if let Some(texture) = picture {
                        let size = texture.resolution_vec2();
                        let scale = (132.0 / size.x.max(size.y)).min(1.0);
                        let place = egui::Rect::from_center_size(rect.center_top() + vec2(0.0, 74.0), size * scale);
                        egui::Image::new(&*texture).paint_at(ui, place);
                    }
                    let mark = if changed.contains_key(*name) { "● " } else { "" };
                    let galley = ui.painter().layout(format!("{mark}{name}"), egui::FontId::proportional(11.0), p.text, TILE.x - 8.0);
                    ui.painter().with_clip_rect(rect).galley(rect.left_top() + vec2(4.0, 144.0), galley, p.text);
                    if response.on_hover_text(*name).clicked() {
                        open.selected = Some((*name).clone());
                    }
                }
            });
        }
    });
    if step {
        open.history.changed(&open.content, "");
    }
    wanted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changes_go_into_the_mod() {
        let root = std::env::temp_dir().join(format!("torqsmith-gta-files-{}", std::process::id()));
        let folder = root.join("mod");
        std::fs::create_dir_all(root.join("stock/tex")).unwrap();
        std::fs::write(root.join("stock/words.json"), r#"{"A":"One","B":"Two"}"#).unwrap();
        image::RgbaImage::new(4, 8).save(root.join("stock/tex/logo.png")).unwrap();
        image::RgbaImage::new(16, 16).save(root.join("new.png")).unwrap();
        let file = |entry: &str, kind, stock: &str, form| GameFile { entry: entry.into(), kind, stock: root.join("stock").join(stock), form };

        let words = file("lang.rpf/a.zldbmt", Kind::Table, "words.json", ".json");
        let mut open = read(words.clone(), &folder).unwrap();
        assert!(!open.differs());
        open.content = Content::Table(BTreeMap::from([("B".into(), "Zwei".into())]));
        open.save(&folder).unwrap();
        assert_eq!(mods::read_table(&folder.join("lang.rpf/a.zldbmt.json")).unwrap(), BTreeMap::from([("B".into(), "Zwei".into())]));
        assert_eq!(mods::changed_files(&folder), ["lang.rpf/a.zldbmt"]);
        let mut open = read(words, &folder).unwrap();
        assert!(open.differs());

        let pictures = file("x.rpf/t.ztd", Kind::Textures, "tex", "");
        let mut textures = read(pictures.clone(), &folder).unwrap();
        // The work folder of the tests lies in the temporary folder.
        let made = root.join("fitted.png");
        image::RgbaImage::new(4, 8).save(&made).unwrap();
        textures.content = Content::Textures(BTreeMap::from([("logo".into(), made)]));
        textures.save(&folder).unwrap();
        assert!(folder.join("x.rpf/t.ztd/logo.png").is_file());
        assert!(read(pictures, &folder).unwrap().differs());
        open.selected = None;
        std::fs::remove_dir_all(root).unwrap();
    }
}
