//! Material Extractor and Materials & Shaders, and the parameter list other editors use too.

use crate::{
    app::Shared,
    data::Page,
    kit::{self, History, Source, ToolPage, command},
    store,
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use torqsmith_formats::{
    builder::Game,
    bundle::{OwnedBundle, tag},
    codec,
    library::{self, Materials},
    names,
    params::{Parameter, Parameters, TYPES, Value},
    validate::base_path,
    zip::Archive,
};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------- library

/// One file for each game, in the format of the Windows version.
pub fn library_file(game: Game) -> PathBuf {
    store::folder().join("Materials").join(format!("materials_{}.json", game.id()))
}
pub fn load_library(game: Game) -> Materials {
    std::fs::read_to_string(library_file(game)).ok().and_then(|t| library::read(&t).ok()).unwrap_or_default()
}
fn save_library(game: Game, materials: &Materials) -> Result<(), String> {
    let file = library_file(game);
    std::fs::create_dir_all(file.parent().expect("has a folder")).map_err(|e| e.to_string())?;
    let temporary = file.with_extension("tmp");
    std::fs::write(&temporary, library::write(materials)).and_then(|()| std::fs::rename(temporary, file)).map_err(|e| e.to_string())
}

pub fn game_combo(ui: &mut Ui, id: &str, game: &mut Game, games: &[Game]) -> bool {
    let before = *game;
    egui::ComboBox::from_id_salt(id).width(ui.available_width().clamp(120.0, 230.0)).selected_text(game.title()).show_ui(ui, |ui| {
        for g in games {
            ui.selectable_value(game, *g, g.title());
        }
    });
    *game != before
}

pub fn all_games() -> Vec<Game> {
    Game::ALL.iter().map(|g| g.0).collect()
}

// ---------------------------------------------------------------- parameter list

/// Table of shader parameters. Returns the undo key of a change.
pub fn parameter_table(ui: &mut Ui, list: &mut Vec<Parameter>, search: &mut String) -> Option<String> {
    let mut change = None;
    ui.horizontal(|ui| {
        ui.label(strong(format!("Shader Parameters ({})", list.len()), 14.0));
        ui.menu_button(format!("{}  Add Parameter", icon::PLUS), |ui| {
            let id = ui.scope_id().with("new-hash");
            let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
            kit::label(ui, "Name or hash (0x…)");
            kit::text_field(ui, &mut text, 240.0, "BaseColorParam");
            let hash = parse_hash(&text);
            for (kind, name) in TYPES {
                if ui.add_enabled(hash.is_some(), egui::Button::new(name)).clicked() {
                    let version = list.first().map_or((2, 0), |p| p.version);
                    let value = Value::new(kind).unwrap_or_default();
                    list.push(Parameter { version, hash: hash.unwrap_or(0), value, ..Parameter::default() });
                    change = Some(String::new());
                    ui.close();
                }
            }
            ui.data_mut(|d| d.insert_temp(id, text));
        });
        kit::search_field(ui, search, "Search parameters");
    });
    let term = search.trim().to_lowercase();
    let mut gone = None;
    ScrollArea::vertical().id_salt("parameters").auto_shrink(false).show(ui, |ui| {
        for (i, p) in list.iter_mut().enumerate() {
            let name = names::lookup(p.hash).map_or_else(|| format!("0x{:08X}", p.hash), str::to_owned);
            let texture = if let Value::Texture { path, .. } = &p.value { path.to_lowercase() } else { String::new() };
            if !name.to_lowercase().contains(&term) && !texture.contains(&term) {
                continue;
            }
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    if theme::button(ui, icon::TRASH, "", Kind::Ghost).on_hover_text("Remove this parameter").clicked() {
                        gone = Some(i);
                    }
                    let (rect, response) = ui.allocate_exact_size(egui::vec2(230.0, 28.0), egui::Sense::hover());
                    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                    let (top, small) = (rect.left_top() + egui::vec2(0.0, 1.0), palette(ui).secondary);
                    painter.text(top, egui::Align2::LEFT_TOP, &name, egui::FontId::proportional(13.0), palette(ui).text);
                    let kind = p.value.type_name();
                    painter.text(rect.left_bottom(), egui::Align2::LEFT_BOTTOM, kind, egui::FontId::proportional(10.0), small);
                    response.on_hover_text(format!("{name}\n0x{:08X}, version {}.{}", p.hash, p.version.0, p.version.1));
                    if value_field(ui, &mut p.value) {
                        change = Some(format!("parameter{i}"));
                    }
                });
            });
        }
    });
    if let Some(i) = gone {
        list.remove(i);
        change = Some(String::new());
    }
    change
}

fn parse_hash(text: &str) -> Option<u32> {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix("0x") {
        return u32::from_str_radix(hex, 16).ok();
    }
    names::find(text)
}

fn value_field(ui: &mut Ui, value: &mut Value) -> bool {
    match value {
        Value::Float(v) => kit::number32(ui, v, 110.0),
        Value::Int(v) => kit::integer(ui, v, 110.0),
        Value::Bool(v) => theme::switch(ui, v).changed(),
        Value::Vector2(v) => {
            let mut parts = v.to_array();
            let changed = numbers(ui, &mut parts);
            *v = parts.into();
            changed
        }
        Value::Color(v) => {
            let mut rgb = v.truncate();
            let mut changed = ui.push_id("rgb", |ui| kit::color(ui, &mut rgb)).inner;
            kit::label(ui, "A");
            changed |= kit::number32(ui, &mut v.w, 60.0);
            *v = rgb.extend(v.w);
            changed
        }
        Value::Vector(v) | Value::Swizzle(v) | Value::Range(v) => numbers(ui, v.as_mut()),
        Value::Texture { path, .. } => {
            let width = ui.available_width();
            kit::text_field(ui, path, width, "Game:\\Media\\...\\texture.swatchbin")
        }
        Value::Sampler { u, v, kind } => {
            let mut changed = false;
            for (name, part) in [("U", u), ("V", v), ("Type", kind)] {
                kit::label(ui, name);
                changed |= kit::integer(ui, part, 60.0);
            }
            changed
        }
        Value::Gradient(list) => {
            let mut changed = false;
            for (i, v) in list.iter_mut().enumerate().take(8) {
                let mut bytes = v.truncate().to_array().map(|c| (c * 255.0).clamp(0.0, 255.0) as u8);
                if ui.push_id(i, |ui| ui.color_edit_button_srgb(&mut bytes).changed()).inner {
                    let c = bytes.map(|b| b as f32 / 255.0);
                    (v.x, v.y, v.z) = (c[0], c[1], c[2]);
                    changed = true;
                }
            }
            changed
        }
    }
}

fn numbers(ui: &mut Ui, values: &mut [f32]) -> bool {
    let mut changed = false;
    for v in values {
        changed |= kit::number32(ui, v, 76.0);
    }
    changed
}

/// Path of the library material and the parameters of one material.
pub fn material_editor(ui: &mut Ui, bundle: &mut OwnedBundle, search: &mut String) -> Option<String> {
    let mut change = None;
    if let Some(mut path) = base_path(bundle).or_else(|| bundle.first(tag::MATERIAL_RESOURCE).map(|_| String::new())) {
        kit::label(ui, "Material Path");
        let width = ui.available_width();
        if kit::text_field(ui, &mut path, width, "Game:\\Media\\cars\\_library\\materials\\...") {
            if let (Some(blob), Ok(data)) = (bundle.first_mut(tag::MATERIAL_RESOURCE), codec::write(&mut path, |c, s| c.string7(s))) {
                blob.data = data;
            }
            change = Some("material-path".into());
        }
    }
    let Some(blob) = bundle.blobs.iter_mut().find(|b| matches!(b.tag, tag::MATERIAL_PARAMETERS | tag::DEFAULT_PARAMETERS)) else {
        ui.label("This material has no parameter list.");
        return change;
    };
    match Parameters::read(blob) {
        Ok(mut parameters) => {
            if let Some(key) = parameter_table(ui, &mut parameters.list, search)
                && parameters.write(blob).is_ok()
            {
                change = Some(key);
            }
        }
        Err(e) => {
            ui.label(format!("The parameters cannot be read: {e}"));
        }
    }
    change
}

// ---------------------------------------------------------------- Material Extractor

pub struct ExtractorPage {
    game: Game,
    materials: Option<Materials>,
    selected: Option<String>,
    search: String,
    message: String,
    job: Option<kit::Job<(Materials, Vec<String>)>>,
}

impl Default for ExtractorPage {
    fn default() -> Self {
        Self { game: Game::Fh6, materials: None, selected: None, search: String::new(), message: String::new(), job: None }
    }
}

fn extract(paths: &[PathBuf]) -> (Materials, Vec<String>) {
    let (mut all, mut problems) = (Materials::new(), Vec::new());
    let mut add = |name: &str, data: Result<Vec<u8>, String>| match data.and_then(|d| library::of_modelbin(&d).map_err(|e| e.to_string())) {
        Ok(found) => all.extend(found),
        Err(e) => problems.push(format!("{name}: {e}")),
    };
    for path in paths {
        if !kit::has_extension(path, "zip") {
            add(&kit::file_name(path), std::fs::read(path).map_err(|e| e.to_string()));
            continue;
        }
        match Archive::open(path) {
            Ok(archive) => {
                for entry in archive.entries.iter().filter(|e| e.name.to_lowercase().ends_with(".modelbin")) {
                    add(&entry.name, archive.extract(entry).map_err(|e| e.to_string()));
                }
            }
            Err(e) => add(&kit::file_name(path), Err(e.to_string())),
        }
    }
    (all, problems)
}

impl ToolPage for ExtractorPage {
    fn open(&mut self, ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        self.job = Some(kit::Job::start(ctx, move || extract(&[path])));
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(result) = self.job.as_ref().and_then(kit::Job::poll) {
            self.job = None;
            match result {
                Ok((found, problems)) => {
                    let mut all = load_library(self.game);
                    let count = found.len();
                    all.extend(found);
                    match save_library(self.game, &all) {
                        Ok(()) => self.message = format!("Extracted {count} materials into {}.", kit::file_name(&library_file(self.game))),
                        Err(e) => shared.error(e),
                    }
                    self.materials = Some(all);
                    if let Some(first) = problems.first() {
                        shared.error(format!("{} files could not be read. First problem: {first}", problems.len()));
                    }
                }
                Err(e) => shared.error(e),
            }
        }
        let game = self.game;
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            let text = "Collect the materials of existing modelbins into a library, so the Modelbin Creator can reuse them. Start with Extract Materials from Files.";
            theme::page_header(ui, "Material Extractor", text, |ui| {
                let hint = "Extract materials from game files into the library";
                if command(ui, icon::EXPORT, "Extract Materials from Files", hint, self.job.is_none()) {
                    let files = kit::pick_many("Modelbins and car ZIPs", &["modelbin", "zip"]);
                    if !files.is_empty() {
                        self.job = Some(kit::Job::start(ui.ctx(), move || extract(&files)));
                    }
                }
                if command(ui, icon::ARROWS_CLOCKWISE, "Refresh Library", "Scan the library folder again", true) {
                    self.materials = None;
                }
                if command(ui, icon::FOLDER, "Open Folder", "Open the material library folder", true) {
                    let folder = store::folder().join("Materials");
                    let _ = std::fs::create_dir_all(&folder);
                    (shared.platform.open)(folder.as_os_str());
                }
                theme::separator(ui);
                kit::label(ui, "Game Library");
                if game_combo(ui, "library-game", &mut self.game, &all_games()) {
                    self.materials = None;
                    self.selected = None;
                }
                if self.job.is_some() {
                    ui.spinner();
                }
                kit::status(ui, "", &self.message);
            });
            let materials = self.materials.get_or_insert_with(|| load_library(game));
            if materials.is_empty() {
                let rect = ui.available_rect_before_wrap();
                let text = "Pick modelbins or car ZIPs with Extract Materials from Files. Their materials are saved here, and the Modelbin Creator offers them when you assign materials to a new model.";
                theme::empty_state(ui, rect, icon::BOOKS, "No materials in this library yet", text, "");
                return;
            }
            let mut change = false;
            kit::columns(ui, &[1.0, 1.8], |ui, i| {
                if i == 0 {
                    ui.label(strong(format!("Saved Materials ({})", materials.len()), 16.0));
                    kit::search_field(ui, &mut self.search, "Search materials");
                    let term = self.search.trim().to_lowercase();
                    let shown: Vec<_> = materials.iter().filter(|m| m.0.to_lowercase().contains(&term)).collect();
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, shown.len(), |ui, rows| {
                        for (name, blob) in &shown[rows] {
                            let selected = self.selected.as_ref() == Some(*name);
                            if kit::list_row(ui, selected, name, &format!("{} bytes", blob.data.len())).clicked() {
                                self.selected = Some((*name).clone());
                            }
                        }
                    });
                    return;
                }
                let Some(name) = self.selected.clone().filter(|n| materials.contains_key(n)) else {
                    ui.label("Select a material");
                    return;
                };
                ui.label(strong(name.clone(), 16.0));
                ui.horizontal(|ui| {
                    if theme::button(ui, icon::EXPORT, "Save to JSON", Kind::Standard).clicked()
                        && let Some(path) = kit::pick_save(&format!("{name}.json"), "JSON File", "json")
                    {
                        let one = Materials::from([(name.clone(), materials[&name].clone())]);
                        match kit::write_file(&path, library::write(&one).as_bytes()) {
                            Ok(()) => shared.saved(&path),
                            Err(e) => shared.error(e),
                        }
                    }
                    if theme::button(ui, icon::TRASH, "Remove from Library", Kind::Standard).clicked() {
                        materials.remove(&name);
                        change = true;
                    }
                });
                if let Some(Ok(bundle)) = materials.get(&name).map(|m| OwnedBundle::parse(&m.data)) {
                    describe(ui, &bundle);
                }
            });
            if change && let Err(e) = save_library(game, materials) {
                shared.error(e);
            }
        });
    }
}

/// Read-only list of what a material uses.
fn describe(ui: &mut Ui, bundle: &OwnedBundle) {
    if let Some(path) = base_path(bundle) {
        kit::label(ui, "Material Path");
        ui.add(egui::Label::new(path).selectable(true).wrap());
    }
    ScrollArea::vertical().id_salt("describe").auto_shrink(false).show(ui, |ui| {
        for blob in bundle.blobs.iter().filter(|b| matches!(b.tag, tag::MATERIAL_PARAMETERS | tag::DEFAULT_PARAMETERS)) {
            let Ok(parameters) = Parameters::read(blob) else { continue };
            for p in parameters.list {
                let name = names::lookup(p.hash).map_or_else(|| format!("0x{:08X}", p.hash), str::to_owned);
                kit::row(ui, 230.0, &name, |ui| ui.add(egui::Label::new(value_text(&p.value)).selectable(true).truncate()));
            }
        }
    });
}

fn value_text(value: &Value) -> String {
    match value {
        Value::Float(v) => v.to_string(),
        Value::Int(v) => v.to_string(),
        Value::Bool(v) => v.to_string(),
        Value::Texture { path, .. } if path.is_empty() => "(no texture)".into(),
        Value::Texture { path, .. } => path.clone(),
        Value::Vector(v) | Value::Color(v) | Value::Swizzle(v) | Value::Range(v) => format!("{:.4}, {:.4}, {:.4}, {:.4}", v.x, v.y, v.z, v.w),
        Value::Vector2(v) => format!("{:.4}, {:.4}", v.x, v.y),
        Value::Sampler { u, v, kind } => format!("U {u}, V {v}, type {kind}"),
        Value::Gradient(list) => format!("{} colors", list.len()),
    }
}

// ---------------------------------------------------------------- Materials & Shaders

struct Open {
    source: Source,
    bundle: OwnedBundle,
    history: History<OwnedBundle>,
}

#[derive(Default)]
pub struct ShadersPage {
    file: Option<Open>,
    view: usize,
    search: String,
    message: String,
}

fn four_letters(tag: u32) -> String {
    tag.to_be_bytes().iter().map(|b| if b.is_ascii_graphic() { *b as char } else { ' ' }).collect()
}

impl ToolPage for ShadersPage {
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        let source = Source::File(path);
        match source.read().and_then(|d| OwnedBundle::parse(&d).map_err(|e| e.to_string())) {
            Ok(bundle) => {
                self.message = format!("Bundle v{}.{}, {} parts", bundle.version.0, bundle.version.1, bundle.blobs.len());
                self.file = Some(Open { source, history: History::new(&bundle), bundle });
            }
            Err(e) => shared.error(format!("{}: {e}", source.name())),
        }
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            let keys = kit::file_keys(ui);
            let text = "Open a materialbin or shaderbin to see and change which shader, parameters and textures a material uses.";
            theme::page_header(ui, "Materials & Shaders", text, |ui| {
                let mut pick = None;
                if command(ui, icon::FILE_ARROW_UP, "Open Materialbin", "Open a .materialbin file", true) || keys.open {
                    pick = kit::pick("Materialbin", &["materialbin"]);
                }
                if command(ui, icon::FILE_CODE, "Open Shaderbin", "Open a .shaderbin file", true) {
                    pick = kit::pick("Shaderbin", &["shaderbin"]);
                }
                if let Some(path) = pick {
                    shared.remember(&path, Page::MaterialsShaders);
                    self.open(&ui.ctx().clone(), shared, path);
                }
                let loaded = self.file.is_some();
                let save = command(ui, icon::FLOPPY_DISK, "Save", "Save changes back to the opened file", loaded) || keys.save;
                let save_as = command(ui, icon::FLOPPY_DISK_BACK, "Save As", "Save under a new name or location", loaded) || keys.save_as;
                if (save || save_as)
                    && let Some(file) = &mut self.file
                {
                    let target = if save_as { kit::pick_save(&file.source.name(), "Forza bundle", "materialbin").map(Source::File) } else { Some(file.source.clone()) };
                    if let Some(source) = target {
                        match file.bundle.write().map_err(|e| e.to_string()).and_then(|d| source.write(&d)) {
                            Ok(()) => {
                                self.message = format!("Saved: {}", source.name());
                                file.source = source;
                                file.history.dirty = false;
                            }
                            Err(e) => shared.error(e),
                        }
                    }
                }
                theme::separator(ui);
                if let Some(file) = &mut self.file {
                    file.history.buttons(ui, &mut file.bundle);
                }
                if command(ui, icon::X, "Close", "Close the current file", loaded) || keys.close {
                    self.file = None;
                }
                let name = self.file.as_ref().map(|f| f.source.name()).unwrap_or_default();
                kit::status(ui, &name, &self.message);
            });
            let Some(file) = &mut self.file else {
                let rect = ui.available_rect_before_wrap();
                theme::empty_state(ui, rect, icon::PUZZLE_PIECE, "No material open", "Open a materialbin or shaderbin to begin", crate::pages::OPEN_HINT);
                return;
            };
            ui.horizontal(|ui| {
                for (i, title) in ["Material", "Raw Bundle"].into_iter().enumerate() {
                    if kit::pivot(ui, self.view == i, title) {
                        self.view = i;
                    }
                }
            });
            kit::columns(ui, &[1.0], |ui, _| {
                if self.view == 0 {
                    if let Some(key) = material_editor(ui, &mut file.bundle, &mut self.search) {
                        file.history.changed(&file.bundle, &key);
                    }
                    return;
                }
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    egui::Grid::new("raw").striped(true).num_columns(5).spacing([24.0, 8.0]).show(ui, |ui| {
                        for title in ["Part", "Version", "Size", "Name", "Text"] {
                            ui.label(strong(title, 12.0));
                        }
                        ui.end_row();
                        for blob in &file.bundle.blobs {
                            ui.label(RichText::new(four_letters(blob.tag)).monospace());
                            ui.label(format!("{}.{}", blob.version.0, blob.version.1));
                            ui.label(format!("{} bytes", blob.data.len()));
                            ui.label(blob.name().unwrap_or_default());
                            ui.add(egui::Label::new(readable(&blob.data)).truncate());
                            ui.end_row();
                        }
                    });
                });
            });
        });
    }
}

/// Game paths inside a part, such as those of the shaders.
fn readable(data: &[u8]) -> String {
    let texts = data.split(|b| !(0x20..0x7F).contains(b)).filter(|t| t.len() > 8);
    let texts = texts.map(|t| String::from_utf8_lossy(t).into_owned());
    texts.filter(|t| t.contains('\\') || t.contains('/')).take(4).collect::<Vec<_>>().join("  ·  ")
}

pub fn read_json(path: &Path) -> Result<Materials, String> {
    std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|t| library::read(&t).map_err(|e| e.to_string()))
}
