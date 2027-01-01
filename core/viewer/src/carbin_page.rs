//! Carbin Editor: the parts of a car, their models and how each of them behaves in the game.

use crate::{
    app::Shared,
    data::Page,
    kit::{self, History, Source, Tab, ToolPage, command},
    theme::{self, Kind, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use crate::carbin_auto::{self, Answer, Auto};
use torqsmith_formats::{
    autocarbin::assembly_name,
    bundle::{Bundle, tag},
    carbin::{
        AoMap, Bounds, DRAW_GROUPS, Effects, GAMES, LODS, Model, PART_TYPES, Part, Scene, Series, SharedModel, UpgradablePart,
        Upgrade, part_name,
    },
    codec::Guid,
};
use std::{collections::BTreeMap, path::PathBuf};
use torqsmith_gamedb::upgrades::UpgradeId;

/// Which list a part is in.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum List {
    #[default]
    Standard,
    Upgrades,
}

#[derive(Clone, Copy, PartialEq, Default)]
enum View {
    #[default]
    Configuration,
    Parts(List),
}

struct Open {
    source: Source,
    scene: Scene,
    history: History<Scene>,
    /// Game the file is written for, index into `GAMES`
    target: usize,
    scene_name: String,
    view: View,
    /// Selected part and model of both lists
    part: [usize; 2],
    model: [usize; 2],
    upgrade: usize,
    search: [String; 2],
}

enum Question {
    /// Choose one of the carbins in an archive
    Entry(Vec<Source>, usize),
    /// Path in the game for a new model; the rest waits
    Path { model: Box<Model>, reason: &'static str, rest: Vec<PathBuf>, for_all: bool },
    /// Copy a model, or only its material indices, from another car
    FromCar { scene: Box<Scene>, choice: usize, materials_only: bool, rest: Vec<PathBuf> },
    MoveModel(usize),
    UpgradeId { id: i32, remove: bool },
    Text { title: &'static str, value: String, ao: bool },
}

#[derive(Default)]
pub struct CarbinPage {
    files: Vec<Open>,
    active: usize,
    find: String,
    message: String,
    question: Option<Question>,
    auto: Option<Auto>,
    /// Folder chosen for all remaining models of one selection
    folder: Option<String>,
    /// Upgrades of the chosen part in the game's database: car, type and state they were read for
    known: Option<((u32, u32, u64), Vec<UpgradeId>)>,
}

/// What an upgrade is called, for people
fn upgrade_label(part: &UpgradablePart, i: usize) -> String {
    let u = &part.upgrades[i];
    let same = |o: &Upgrade| o.is_stock == u.is_stock && o.level == u.level && o.car_body_id == u.car_body_id;
    let name = if u.is_stock { "Stock".to_owned() } else { format!("Level {}", u.level) };
    let bodies = part.upgrades.iter().any(|o| o.car_body_id != u.car_body_id) && u.car_body_id != 0;
    let body = if bodies { format!("  ·  body {}", u.car_body_id) } else { String::new() };
    let twins = part.upgrades.iter().filter(|o| same(o)).count();
    let number = if twins > 1 { format!(" ({})", part.upgrades[..=i].iter().filter(|o| same(o)).count()) } else { String::new() };
    format!("{name}{number}{body}")
}

/// Names of all upgrades a model is shown with
fn used_by(part: &UpgradablePart, ids: &[i32]) -> String {
    if ids.is_empty() {
        return "Never shown: belongs to no upgrade".into();
    }
    let names: Vec<String> = ids.iter().map(|id| part.upgrades.iter().position(|u| u.id == *id).map_or(format!("unknown ID {id}"), |i| upgrade_label(part, i))).collect();
    format!("Shown with: {}", names.join(", "))
}

// ---------------------------------------------------------------- one view on both lists

fn part_count(s: &Scene, list: List) -> usize {
    if list == List::Standard { s.parts.len() } else { s.upgradable.len() }
}
fn part_kind(s: &mut Scene, list: List, i: usize) -> Option<&mut u32> {
    match list {
        List::Standard => s.parts.get_mut(i).map(|p| &mut p.kind),
        List::Upgrades => s.upgradable.get_mut(i).map(|p| &mut p.kind),
    }
}
/// Models of a part. Before version 3 the upgrades hold them, those follow at the end.
fn models(s: &Scene, list: List, i: usize) -> Vec<&Model> {
    match list {
        List::Standard => s.parts.get(i).map(|p| p.models.iter().collect()),
        List::Upgrades => s.upgradable.get(i).map(|p| {
            p.models.iter().map(|m| &m.model).chain(p.upgrades.iter().flat_map(|u| &u.models)).collect()
        }),
    }
    .unwrap_or_default()
}
fn model_mut(s: &mut Scene, list: List, i: usize, m: usize) -> Option<&mut Model> {
    match list {
        List::Standard => s.parts.get_mut(i)?.models.get_mut(m),
        List::Upgrades => {
            let part = s.upgradable.get_mut(i)?;
            let shared = part.models.len();
            if m < shared {
                return Some(&mut part.models[m].model);
            }
            part.upgrades.iter_mut().flat_map(|u| &mut u.models).nth(m - shared)
        }
    }
}
/// Upgrade ids of a model; None when the model belongs to exactly one upgrade.
fn ids_mut(s: &mut Scene, i: usize, m: usize) -> Option<&mut Vec<i32>> {
    s.upgradable.get_mut(i)?.models.get_mut(m).map(|m| &mut m.upgrade_ids)
}
fn remove_model(s: &mut Scene, list: List, i: usize, m: usize) -> Option<SharedModel> {
    match list {
        List::Standard => {
            let models = &mut s.parts.get_mut(i)?.models;
            (m < models.len()).then(|| SharedModel { upgrade_ids: Vec::new(), model: models.remove(m) })
        }
        List::Upgrades => {
            let part = s.upgradable.get_mut(i)?;
            if m < part.models.len() {
                return Some(part.models.remove(m));
            }
            let mut m = m - part.models.len();
            for upgrade in &mut part.upgrades {
                if m < upgrade.models.len() {
                    return Some(SharedModel { upgrade_ids: vec![upgrade.id], model: upgrade.models.remove(m) });
                }
                m -= upgrade.models.len();
            }
            None
        }
    }
}
/// Adds a model behind position `after`, or at the end. Returns its position.
fn insert_model(s: &mut Scene, list: List, i: usize, after: Option<usize>, new: SharedModel) -> Option<usize> {
    match list {
        List::Standard => {
            let models = &mut s.parts.get_mut(i)?.models;
            let at = after.map_or(models.len(), |a| (a + 1).min(models.len()));
            models.insert(at, new.model);
            Some(at)
        }
        List::Upgrades => {
            let part = s.upgradable.get_mut(i)?;
            if part.version < 3 {
                // Old files keep the models inside the upgrades.
                let id = new.upgrade_ids.first();
                let u = part.upgrades.iter().position(|u| Some(&u.id) == id).unwrap_or(0);
                let before: usize = part.models.len() + part.upgrades.iter().take(u + 1).map(|u| u.models.len()).sum::<usize>();
                part.upgrades.get_mut(u)?.models.push(new.model);
                return Some(before);
            }
            let at = after.map_or(part.models.len(), |a| (a + 1).min(part.models.len()));
            let first = part.upgrades.first().map_or(0, |u| u.id);
            let ids = if new.upgrade_ids.is_empty() { vec![first] } else { new.upgrade_ids };
            part.models.insert(at, SharedModel { upgrade_ids: ids, model: new.model });
            Some(at)
        }
    }
}

/// Number for a new model; the game needs a different one for every model.
fn next_horizon_id(s: &Scene) -> Option<u8> {
    if s.series != Series::Horizon {
        return Some(0);
    }
    s.models().map(|m| m.horizon_id).max().map_or(Some(0), |m| m.checked_add(1))
}

fn folder_of(path: &str) -> Option<String> {
    let path = path.replace('/', "\\");
    let end = path.rfind('\\')?;
    path.to_lowercase().starts_with("game:").then(|| path[..=end].to_owned())
}
fn common_folder<'a>(models: impl Iterator<Item = &'a Model>) -> Option<String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    models.filter_map(|m| folder_of(&m.path)).for_each(|f| *counts.entry(f).or_default() += 1);
    counts.into_iter().max_by_key(|c| c.1).map(|c| c.0)
}

/// "Game:\Media\..." if the file lies in an unpacked game folder.
fn game_path(path: &std::path::Path) -> Option<String> {
    let text = path.to_string_lossy().replace('/', "\\");
    let start = text.to_lowercase().rfind("\\media\\")?;
    Some(format!("game:{}", &text[start..]))
}

fn material_names(path: &std::path::Path) -> Result<Vec<String>, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let bundle = Bundle::parse(&data).map_err(|e| e.to_string())?;
    Ok(bundle.all(tag::MATERIAL_INSTANCE).filter_map(|b| b.name()).collect())
}

impl ToolPage for CarbinPage {
    fn unsaved(&self) -> Vec<kit::Unsaved> {
        let list = self.files.iter().map(|f| (f, || f.scene.write().map_err(|e| e.to_string())));
        list.flat_map(|(f, write)| kit::unsaved([(&f.source, &f.history, &write as _)])).collect()
    }

    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        let mut sources = match kit::sources(&path, |n| n.ends_with(".carbin")) {
            Ok(sources) => sources,
            Err(e) => return shared.error(e),
        };
        match sources.len() {
            0 => shared.error(format!("No .carbin files found in {}.", kit::file_name(&path))),
            1 => self.load(shared, sources.remove(0)),
            _ => self.question = Some(Question::Entry(sources, 0)),
        }
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        self.finish_auto(&ui.ctx().clone(), shared);
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            self.commands(ui, shared);
            if self.files.is_empty() {
                let rect = ui.available_rect_before_wrap();
                let text = "Drag & drop a .carbin file here, or use New / Open";
                theme::empty_state(ui, rect, icon::STACK, "Start with a car", text, crate::pages::OPEN_HINT);
                return;
            }
            if self.files.len() > 1 {
                let star = |f: &Open| if f.history.dirty { " *" } else { "" };
                let names: Vec<String> = self.files.iter().map(|f| f.source.label() + star(f)).collect();
                match kit::tab_bar(ui, &names, self.active) {
                    Some(Tab::Select(i)) => self.active = i,
                    Some(Tab::Close(i)) => self.close(i),
                    None => {}
                }
            }
            let Some(file) = self.files.get_mut(self.active) else { return };
            ui.horizontal(|ui| {
                for (view, title) in [
                    (View::Configuration, "Configuration"),
                    (View::Parts(List::Standard), "Standard Parts"),
                    (View::Parts(List::Upgrades), "Upgrades"),
                ] {
                    if kit::pivot(ui, file.view == view, title) {
                        file.view = view;
                    }
                }
                ui.add_space(20.0);
                find_box(ui, file, &mut self.find);
            });
            match file.view {
                View::Configuration => configuration(ui, file),
                View::Parts(list) => self.parts(ui, shared, list),
            }
        });
        self.questions(ui, shared);
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        if std::env::var("TORQSMITH_DEMO").as_deref() == Ok("parts")
            && let Some(file) = self.files.first_mut()
        {
            file.view = View::Parts(List::Standard);
        }
        if std::env::var("TORQSMITH_DEMO").as_deref() == Ok("ids")
            && let Some(file) = self.files.first_mut()
        {
            file.view = View::Parts(List::Upgrades);
            file.part[1] = file.scene.upgradable.iter().position(|p| part_name(p.kind) == "FrontBumper").unwrap_or(0);
        }
        if std::env::var("TORQSMITH_DEMO").as_deref() == Ok("auto") {
            self.auto = Some(Auto::demo(std::env::var("TORQSMITH_AUTO").unwrap().into()));
        }
    }
}

/// Searches parts and models of both lists.
fn find_box(ui: &mut Ui, file: &mut Open, find: &mut String) {
    let response = ui.add(egui::TextEdit::singleline(find).hint_text("Find in car (part, model, path)").desired_width(280.0));
    let term = find.trim().to_lowercase();
    if term.is_empty() {
        return;
    }
    let mut hits = Vec::new();
    for list in [List::Standard, List::Upgrades] {
        for p in 0..part_count(&file.scene, list) {
            let kind = part_kind(&mut file.scene, list, p).map_or("", |k| part_name(*k));
            for (m, model) in models(&file.scene, list, p).iter().enumerate() {
                if kind.to_lowercase().contains(&term) || model.path.to_lowercase().contains(&term) {
                    hits.push((list, p, m, format!("{kind}  ·  {}", model.file_name())));
                }
            }
        }
    }
    let mut chosen = None;
    egui::Popup::from_response(&response).open(true).show(|ui| {
        ui.set_min_width(360.0);
        if hits.is_empty() {
            ui.label("Nothing found");
        }
        ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for (i, hit) in hits.iter().enumerate().take(200) {
                if kit::list_row(ui, false, &hit.3, "").clicked() {
                    chosen = Some(i);
                }
            }
        });
    });
    if let Some((list, part, model, _)) = chosen.map(|i| hits.swap_remove(i)) {
        file.view = View::Parts(list);
        file.part[list as usize] = part;
        file.model[list as usize] = model;
        file.search[list as usize].clear();
        find.clear();
    }
}

fn configuration(ui: &mut Ui, file: &mut Open) {
    let mut change = None;
    kit::columns(ui, &[1.0], |ui, _| {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            const W: f32 = 160.0;
            ui.set_max_width(760.0);
            let s = &mut file.scene;
            ui.label(strong("File Metadata", 16.0));
            let series = if s.series == Series::Horizon { "Horizon" } else { "Motorsport" };
            ui.label(format!("Scene Version: {}  |  Model Version: {}  |  Series: {series}", s.version, s.model_version()));
            kit::heading(ui, "Scene Settings");
            let games: Vec<(String, &str)> = GAMES.iter().enumerate().map(|(i, g)| (i.to_string(), g.0)).collect();
            let games: Vec<(&str, &str)> = games.iter().map(|g| (g.0.as_str(), g.1)).collect();
            let mut target = file.target.to_string();
            kit::row(ui, W, "Output Game Version", |ui| theme::combo(ui, "target", 380.0, &mut target, &games));
            file.target = target.parse().unwrap_or(file.target);
            if file.target != s.game() {
                let text = "Saving converts the car to this game. Use Save As to keep the original file.";
                theme::caption(ui, text, 12.0);
            }
            if kit::row(ui, W, "Ordinal", |ui| kit::integer(ui, &mut s.ordinal, 140.0)) {
                change = Some("ordinal");
            }
            let text = |ui: &mut Ui, label: &str, value: &mut String, hint: &str| {
                kit::row(ui, W, label, |ui| {
                    let width = ui.available_width();
                    kit::text_field(ui, value, width, hint)
                })
            };
            text(ui, "Scene Name", &mut file.scene_name, "e.g., CUSTOMCAR");
            if text(ui, "Media Name", &mut s.media_name, "e.g., CUSTOMCAR") {
                change = Some("media");
            }
            if text(ui, "Skeleton Path", &mut s.skeleton_path, "game:\\media\\cars\\CUSTOMCAR\\scene\\_skeleton.modelbin") {
                change = Some("skeleton");
            }
            if ui.checkbox(&mut s.build_strict, "Build Strict Mode").changed() {
                change = Some("");
            }
            kit::heading(ui, "Level of Detail (LOD)");
            if lod_boxes(ui, &mut s.lods) {
                change = Some("");
            }
        });
    });
    if let Some(key) = change {
        file.history.changed(&file.scene, key);
    }
}

fn lod_boxes(ui: &mut Ui, lods: &mut u16) -> bool {
    let mut flags = u32::from(*lods);
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        for (i, name) in LODS.iter().enumerate() {
            changed |= kit::bit(ui, &mut flags, 1 << i, name);
        }
    });
    *lods = flags as u16;
    changed
}

fn bounds(ui: &mut Ui, title: &str, b: &mut Bounds) -> bool {
    let mut changed = false;
    egui::CollapsingHeader::new(title).show(ui, |ui| {
        for (name, corner) in [("Min", &mut b.min), ("Max", &mut b.max)] {
            ui.push_id(name, |ui| {
                ui.horizontal(|ui| {
                    for (axis, value) in ["X", "Y", "Z"].iter().zip(corner.as_mut()) {
                        kit::label(ui, &format!("{name} {axis}"));
                        changed |= kit::number32(ui, value, 90.0);
                    }
                });
            });
        }
    });
    changed
}

fn type_combo(ui: &mut Ui, kind: &mut u32) -> bool {
    let before = *kind;
    egui::ComboBox::from_id_salt("part-type").width(ui.available_width().clamp(90.0, 200.0)).selected_text(part_name(*kind)).show_ui(ui, |ui| {
        for (i, name) in PART_TYPES.iter().enumerate() {
            ui.selectable_value(kind, i as u32, *name);
        }
    });
    *kind != before
}

impl CarbinPage {
    fn file(&mut self) -> Option<&mut Open> {
        self.files.get_mut(self.active)
    }

    fn add(&mut self, source: Source, scene: Scene) {
        let history = History::new(&scene);
        self.files.push(Open {
            source,
            target: scene.game(),
            scene_name: scene.media_name.clone(),
            history,
            scene,
            view: View::default(),
            part: [0; 2],
            model: [0; 2],
            upgrade: 0,
            search: Default::default(),
        });
        self.active = self.files.len() - 1;
    }

    fn load(&mut self, shared: &mut Shared, source: Source) {
        if let Some(i) = self.files.iter().position(|f| f.source == source) {
            self.active = i;
            return;
        }
        let data = source.read();
        match data.and_then(|d| Scene::parse(&d).map(|s| (s, d)).map_err(|e| e.to_string())) {
            Ok((scene, data)) => {
                let series = if scene.series == Series::Horizon { "Horizon" } else { "Motorsport" };
                self.message = format!("Loaded: Scene v{}, Model v{}, {series}", scene.version, scene.model_version());
                if scene.write().ok().as_deref() != Some(&data) {
                    shared.error(format!(
                        "{} contains data that is not fully understood. You can look at it, but keep the original file: \
                         a saved copy may differ in places you did not change.",
                        source.name()
                    ));
                }
                self.add(source, scene);
            }
            Err(e) => shared.error(format!("{}: {e}", source.name())),
        }
    }

    /// Takes the result of Auto Carbin over as an unsaved change.
    fn finish_auto(&mut self, ctx: &eframe::egui::Context, shared: &mut Shared) {
        let Some(answer) = self.auto.as_mut().and_then(|a| a.show(ctx)) else { return };
        match answer {
            Answer::Closed => self.auto = None,
            Answer::Failed(e) => {
                self.auto = None;
                shared.error(e);
            }
            Answer::Open(source, base, scene, text) => {
                self.auto = None;
                if let Some(i) = self.files.iter().position(|f| f.source == source) {
                    if self.files[i].history.dirty {
                        return shared.error(format!("{} is open with unsaved changes. Save or close it, then try again.", source.name()));
                    }
                    self.files.remove(i);
                }
                self.add(source, base.map_or_else(Scene::new, |b| *b));
                if let Some(file) = self.files.last_mut() {
                    (file.target, file.scene_name) = (scene.game(), scene.media_name.clone());
                    file.scene = *scene;
                    file.history.changed(&file.scene, "");
                }
                self.message = format!("Auto Carbin: {text}. Not saved yet.");
            }
        }
    }

    fn close(&mut self, i: usize) {
        self.files.remove(i);
        self.active = self.active.min(self.files.len().saturating_sub(1));
        self.message = "File closed.".into();
    }

    fn save(&mut self, shared: &mut Shared, choose: bool) {
        let Some(file) = self.files.get_mut(self.active) else { return };
        let mut source = file.source.clone();
        if choose || source.is_new() {
            let Some(path) = kit::pick_save(&source.name(), "Forza Carbin", "carbin") else { return };
            source = Source::File(path);
        }
        let mut scene = file.scene.clone();
        if file.target != scene.game() {
            scene.convert(file.target);
        }
        match scene.write().map_err(|e| e.to_string()).and_then(|d| source.write(&d)) {
            Ok(()) => {
                self.message = format!("Saved: {}", source.name());
                file.source = source;
                if file.scene != scene {
                    file.scene = scene;
                    file.history.changed(&file.scene, "");
                }
                file.history.dirty = false;
            }
            Err(e) => shared.error(e),
        }
    }

    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let keys = kit::file_keys(ui);
        let text = "Edit the parts, models, paths and weather flags of a car.";
        theme::page_header(ui, "Carbin Editor", text, |ui| {
            let loaded = !self.files.is_empty();
            if command(ui, icon::PLUS, "New", "Start a new, empty carbin (Ctrl+N)", true) || keys.new {
                self.add(Source::New("New_Car.carbin".into()), Scene::new());
                self.message = "New carbin initialized. Ready to edit.".into();
            }
            if (command(ui, icon::FILE_ARROW_UP, "Open", "Open a .carbin file (Ctrl+O)", true) || keys.open)
                && let Some(path) = kit::pick("Carbin", &["carbin", "zip"])
            {
                shared.remember(&path, Page::Carbin);
                self.open(&ui.ctx().clone(), shared, path);
            }
            if command(ui, icon::FLOPPY_DISK, "Save", "Save changes back to the opened carbin (Ctrl+S)", loaded) || keys.save {
                self.save(shared, false);
            }
            let hint = "Save the carbin under a new name or location (Ctrl+Shift+S)";
            if command(ui, icon::FLOPPY_DISK_BACK, "Save As", hint, loaded) || keys.save_as {
                self.save(shared, true);
            }
            if let Some(path) = carbin_auto::buttons(ui) {
                self.auto = Some(Auto::start(ui.ctx(), path));
            }
            let on_disk = self.files.get(self.active).is_some_and(|f| !f.source.is_new());
            if command(ui, icon::ARROWS_CLOCKWISE, "Reload", "Reload current file from disk", on_disk) {
                let source = self.files.remove(self.active).source;
                self.load(shared, source);
            }
            if (command(ui, icon::X, "Close", "Close the current file (Ctrl+W)", loaded) || keys.close) && loaded {
                self.close(self.active);
            }
            if command(ui, icon::X_SQUARE, "Close All", "Close all loaded files", loaded) {
                self.files.clear();
                self.message = "All files closed.".into();
            }
            theme::separator(ui);
            if let Some(file) = self.files.get_mut(self.active) {
                file.history.buttons(ui, &mut file.scene);
                if let Some(text) = effects_menu(ui, file) {
                    self.message = text;
                }
            }
            let name = self.files.get(self.active).map(|f| f.source.name()).unwrap_or_default();
            kit::status(ui, &name, &self.message);
        });
    }

    fn parts(&mut self, ui: &mut Ui, shared: &mut Shared, list: List) {
        kit::columns(ui, &[1.0, 1.4, 2.0], |ui, i| match i {
            0 => self.part_list(ui, shared, list),
            1 => self.model_list(ui, shared, list),
            _ => {
                let Some(file) = self.files.get_mut(self.active) else { return };
                let (part, index) = (file.part[list as usize], file.model[list as usize]);
                let hashes = saved_hashes(&file.scene);
                let series = file.scene.series;
                let Some(model) = model_mut(&mut file.scene, list, part, index) else {
                    ui.label("Select a model");
                    return;
                };
                let mut form = ModelForm { changed: None, load: false, series, hashes };
                ScrollArea::vertical().id_salt(("model", list as usize)).auto_shrink(false).show(ui, |ui| {
                    ui.push_id((part, index), |ui| form.show(ui, model));
                });
                if let Some(key) = form.changed {
                    let key = if key.is_empty() { key } else { format!("{list:?}{part}.{index}.{key}") };
                    file.history.changed(&file.scene, &key);
                }
                if form.load {
                    self.load_materials(shared);
                }
            }
        });
    }

    fn part_list(&mut self, ui: &mut Ui, shared: &mut Shared, list: List) {
        let Some(file) = self.files.get_mut(self.active) else { return };
        let l = list as usize;
        let s = &mut file.scene;
        let mut change: Option<String> = None;
        ui.horizontal(|ui| {
            ui.label(strong(if list == List::Standard { "Parts List" } else { "Upgrade Parts" }, 14.0));
            let exists = file.part[l] < part_count(s, list);
            let button = |ui: &mut Ui, symbol: &str, hint: &str, on: bool| {
                ui.add_enabled_ui(on, |ui| theme::button(ui, symbol, "", Kind::Ghost).on_hover_text(hint).clicked()).inner
            };
            let current = s.series == Series::Motorsport && s.version >= 10;
            if button(ui, icon::PLUS, "Add Part", true) {
                if list == List::Standard {
                    s.parts.push(Part { version: if current { 3 } else { 2 }, kind: 2, ..Part::default() });
                } else {
                    s.upgradable.push(UpgradablePart { version: if current { 4 } else { 3 }, kind: 34, ..UpgradablePart::default() });
                }
                file.part[l] = part_count(s, list) - 1;
                change = Some(String::new());
            }
            if button(ui, icon::TRASH, "Remove Part", exists) {
                if list == List::Standard {
                    s.parts.remove(file.part[l]);
                } else {
                    s.upgradable.remove(file.part[l]);
                }
                change = Some(String::new());
            }
            let hint = if list == List::Standard { "Convert to Upgradable Part" } else { "Convert to Standard Part" };
            if button(ui, icon::ARROWS_LEFT_RIGHT, hint, exists) && change.is_none() {
                if list == List::Standard {
                    let part = s.parts.remove(file.part[l]);
                    let models = part.models.into_iter().map(|model| SharedModel { upgrade_ids: vec![0], model }).collect();
                    let stock = Upgrade { version: 3, is_stock: true, parent_is_stock: true, bounds: part.bounds, ..Upgrade::default() };
                    let version = if current { 4 } else { 3 };
                    s.upgradable.push(UpgradablePart { version, kind: part.kind, upgrades: vec![stock], models });
                    file.part[1] = s.upgradable.len() - 1;
                    file.view = View::Parts(List::Upgrades);
                } else {
                    let part = s.upgradable.remove(file.part[l]);
                    let bounds = part.upgrades.iter().find(|u| u.is_stock).or(part.upgrades.first()).map(|u| u.bounds.clone());
                    let old = part.upgrades.into_iter().flat_map(|u| u.models);
                    let models = part.models.into_iter().map(|m| m.model).chain(old).collect();
                    s.parts.push(Part { version: if current { 3 } else { 2 }, kind: part.kind, models, bounds: bounds.unwrap_or_default() });
                    file.part[0] = s.parts.len() - 1;
                    file.view = View::Parts(List::Standard);
                }
                change = Some(String::new());
            }
        });
        if change.is_some() {
            file.part[l] = file.part[l].min(part_count(s, list).saturating_sub(1));
            file.model[l] = 0;
            file.upgrade = 0;
        }
        let height = ui.available_height() * if list == List::Standard { 0.6 } else { 0.4 };
        ScrollArea::vertical().id_salt("part-list").max_height(height).auto_shrink(false).show(ui, |ui| {
            for i in 0..part_count(s, list) {
                let count = models(s, list, i).len();
                let detail = match list {
                    List::Standard => format!("{count} Models"),
                    List::Upgrades => format!("{} Upgrades | {count} Models", s.upgradable[i].upgrades.len()),
                };
                let name = part_kind(s, list, i).map_or("", |k| part_name(*k));
                if kit::list_row(ui, file.part[l] == i, name, &detail).clicked() {
                    file.part[l] = i;
                    file.model[l] = 0;
                    file.upgrade = 0;
                }
            }
        });
        theme::line(ui);
        ScrollArea::vertical().id_salt("part-form").auto_shrink(false).show(ui, |ui| {
            let p = file.part[l];
            let Some(kind) = part_kind(s, list, p) else { return };
            ui.label(strong("Part Configuration", 14.0));
            if kit::row(ui, 80.0, "Part Type", |ui| type_combo(ui, kind)) {
                change = Some(String::new());
            }
            if list == List::Standard {
                let part = &mut s.parts[p];
                kit::row(ui, 80.0, "Version", |ui| ui.label(part.version.to_string()));
                if bounds(ui, "Bounding Box", &mut part.bounds) {
                    change = Some(format!("bounds{p}"));
                }
            } else {
                let (car, kind) = (s.ordinal, s.upgradable[p].kind);
                let key = (car, kind, shared.shop.version());
                if self.known.as_ref().is_none_or(|k| k.0 != key) {
                    let ids = shared.shop.database.as_ref().and_then(|d| d.upgrade_ids(i64::from(car), part_name(kind)).ok());
                    self.known = Some((key, ids.unwrap_or_default()));
                }
                let known = self.known.as_ref().map_or(&[][..], |k| &k.1);
                from_game(ui, shared, car, &mut s.upgradable[p], known, &mut change);
                upgrades(ui, car, &mut s.upgradable[p], &mut file.upgrade, &mut change);
            }
        });
        if let Some(key) = change {
            file.history.changed(&file.scene, &key);
        }
    }

    fn model_list(&mut self, ui: &mut Ui, shared: &mut Shared, list: List) {
        let Some(file) = self.files.get_mut(self.active) else { return };
        let l = list as usize;
        let part = file.part[l];
        if part >= part_count(&file.scene, list) {
            ui.label("Select a part");
            return;
        }
        let selected = file.model[l];
        let exists = selected < models(&file.scene, list, part).len();
        let mut question = None;
        let mut add = false;
        let mut change = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(strong("Models", 14.0));
            let button = |ui: &mut Ui, symbol: &str, hint: &str, on: bool| {
                ui.add_enabled_ui(on, |ui| theme::button(ui, symbol, "", Kind::Ghost).on_hover_text(hint).clicked()).inner
            };
            add = button(ui, icon::PLUS, "Add Model", true);
            if button(ui, icon::TRASH, "Remove Model", exists) {
                remove_model(&mut file.scene, list, part, selected);
                file.model[l] = selected.saturating_sub(1);
                change = true;
            }
            if button(ui, icon::COPY, "Duplicate Model", exists) && !change {
                match next_horizon_id(&file.scene) {
                    None => shared.error("Cannot duplicate model: all Horizon ID values are in use."),
                    Some(id) => {
                        let mut model = models(&file.scene, list, part)[selected].clone();
                        let ids = ids_mut(&mut file.scene, part, selected).filter(|_| list == List::Upgrades).cloned();
                        (model.guid, model.drop_guid, model.horizon_id) = (Guid::random(), Guid::default(), id);
                        self.message = format!("Duplicated '{}'.", model.file_name());
                        let new = SharedModel { upgrade_ids: ids.unwrap_or_default(), model };
                        file.model[l] = insert_model(&mut file.scene, list, part, Some(selected), new).unwrap_or(0);
                        change = true;
                    }
                }
            }
            if button(ui, icon::SUN_DIM, "Set AO Swatchbin", exists) {
                let model = models(&file.scene, list, part)[selected];
                let value = model.ao_maps.first().map_or(&model.ao_path, |m| &m.path).clone();
                question = Some(Question::Text { title: "Edit AO Path", value, ao: true });
            }
            if button(ui, icon::ARROW_BEND_UP_RIGHT, "Move Model to Another Part", exists) {
                question = Some(Question::MoveModel(part));
            }
            if button(ui, icon::PENCIL_SIMPLE, "Edit Model Path", exists) {
                let value = models(&file.scene, list, part)[selected].path.clone();
                question = Some(Question::Text { title: "Edit Model Path", value, ao: false });
            }
        });
        kit::search_field(ui, &mut file.search[l], "Search models...");
        let term = file.search[l].trim().to_lowercase();
        let all = models(&file.scene, list, part);
        let shown: Vec<usize> = (0..all.len()).filter(|&i| all[i].path.to_lowercase().contains(&term)).collect();
        let height = if list == List::Upgrades { ui.available_height() * 0.5 } else { ui.available_height() };
        ScrollArea::vertical().id_salt("models").max_height(height.max(80.0)).auto_shrink(false).show_rows(ui, 42.0, shown.len(), |ui, rows| {
            for &i in &shown[rows] {
                let detail = match file.scene.upgradable.get(part).and_then(|p| p.models.get(i).map(|m| used_by(p, &m.upgrade_ids))) {
                    Some(text) if list == List::Upgrades => text,
                    _ => all[i].path.clone(),
                };
                if kit::list_row(ui, selected == i, all[i].file_name(), &detail).on_hover_text(&all[i].path).clicked() {
                    file.model[l] = i;
                }
            }
        });
        if list == List::Upgrades {
            theme::line(ui);
            let mut key = None;
            ui.horizontal_wrapped(|ui| {
                ui.label(strong("Shown with these upgrades", 14.0));
                let button = |ui: &mut Ui, symbol: &str, hint: &str| {
                    theme::button(ui, symbol, "", Kind::Ghost).on_hover_text(hint).clicked()
                };
                if button(ui, icon::PLUS, "Add an ID that is not in the list")
                    && let Some(ids) = ids_mut(&mut file.scene, part, selected)
                {
                    ids.push(0);
                    change = true;
                }
                if button(ui, icon::LIST_PLUS, "Show all models of this part with an upgrade") {
                    question = Some(Question::UpgradeId { id: 0, remove: false });
                }
                if button(ui, icon::LIST_DASHES, "Take an upgrade away from all models of this part") {
                    question = Some(Question::UpgradeId { id: 0, remove: true });
                }
            });
            ScrollArea::vertical().id_salt("ids").auto_shrink(false).show(ui, |ui| {
                let entries: Vec<(i32, String)> = file.scene.upgradable.get(part).map(|p| (0..p.upgrades.len()).map(|i| (p.upgrades[i].id, upgrade_label(p, i))).collect()).unwrap_or_default();
                let Some(ids) = ids_mut(&mut file.scene, part, selected) else {
                    kit::label(ui, if exists { "This file version stores the model inside one upgrade." } else { "Choose a model above." });
                    return;
                };
                theme::caption(ui, "Tick every upgrade of the shop with which the game shows this model.", 11.0);
                for (id, name) in &entries {
                    let mut on = ids.contains(id);
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut on, name).changed() {
                            if on { ids.push(*id) } else { ids.retain(|i| i != id) }
                            change = true;
                        }
                        copy_id(ui, *id);
                    });
                }
                if entries.is_empty() {
                    theme::caption(ui, "This part has no upgrades yet. Add one on the left, or read them from the game's database there.", 12.0);
                }
                let mut gone = None;
                // Only IDs without an upgrade are left as numbers.
                for (i, id) in ids.iter_mut().enumerate().filter(|(_, id)| !entries.iter().any(|e| e.0 == **id)) {
                    ui.push_id(i, |ui| {
                        ui.horizontal(|ui| {
                            if kit::integer(ui, id, 140.0) {
                                key = Some(format!("id{part}.{selected}.{i}"));
                            }
                            ui.colored_label(egui::Color32::from_rgb(232, 100, 88), "No such upgrade").on_hover_text("The part on the left has no upgrade with this ID, so the game never shows the model with it");
                            if theme::button(ui, icon::TRASH, "", Kind::Ghost).on_hover_text("Remove Selected").clicked() {
                                gone = Some(i);
                            }
                        })
                    });
                }
                if let Some(i) = gone {
                    ids.remove(i);
                    change = true;
                }
            });
            if let Some(key) = key {
                file.history.changed(&file.scene, &key);
            }
        }
        if change {
            file.history.changed(&file.scene, "");
        }
        if question.is_some() {
            self.question = question;
        }
        if add {
            self.folder = None;
            let files = kit::pick_many("Models", &["modelbin", "carbin"]);
            self.add_models(shared, files);
        }
    }

    // ------------------------------------------------------------ adding models

    fn list(&self) -> List {
        match self.files.get(self.active).map(|f| f.view) {
            Some(View::Parts(list)) => list,
            _ => List::Standard,
        }
    }

    /// Adds files one after the other; stops when one needs an answer.
    fn add_models(&mut self, shared: &mut Shared, mut files: Vec<PathBuf>) {
        let list = self.list();
        while !files.is_empty() {
            let path = files.remove(0);
            if kit::has_extension(&path, "carbin") {
                match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|d| Scene::parse(&d).map_err(|e| e.to_string())) {
                    Ok(scene) if scene.models().next().is_some() => {
                        let scene = Box::new(scene);
                        self.question = Some(Question::FromCar { scene, choice: 0, materials_only: false, rest: files });
                        return;
                    }
                    Ok(_) => shared.error(format!("No models found in {}.", kit::file_name(&path))),
                    Err(e) => shared.error(format!("Error reading {}: {e}", kit::file_name(&path))),
                }
                continue;
            }
            let names = match material_names(&path) {
                Ok(names) => names,
                Err(e) => {
                    shared.error(format!("{}: {e}", kit::file_name(&path)));
                    continue;
                }
            };
            let Some(file) = self.files.get(self.active) else { return };
            let name = kit::file_name(&path);
            let scene = &file.scene;
            let same = scene.models().find(|m| m.file_name().eq_ignore_ascii_case(&name));
            let mut reason = None;
            let target = if let Some(path) = game_path(&path) {
                path
            } else if let Some(folder) = &self.folder {
                format!("{folder}{name}")
            } else if let Some(model) = same {
                model.path.clone()
            } else if let Some(folder) = common_folder(models(scene, list, file.part[list as usize]).into_iter()) {
                reason = Some("Suggested from the folder the other models of this part use.");
                format!("{folder}{name}")
            } else if let Some(folder) = common_folder(scene.models()) {
                reason = Some("Suggested from the folder most models of this car use.");
                format!("{folder}{name}")
            } else {
                reason = Some("Default scene folder of this car.");
                format!("game:\\media\\cars\\{}\\scene\\{name}", file.scene_name)
            };
            let mut model = Model::new(&target);
            model.material_indexes = names.into_iter().map(|n| (n, 0)).collect();
            model.assembly_name = assembly_name(&name);
            if let Some(effects) = crate::creator_page::read_effects(&path) {
                model.set_effects(effects);
            }
            if let Some(reason) = reason {
                self.question = Some(Question::Path { model: Box::new(model), reason, rest: files, for_all: false });
                return;
            }
            self.add_model(shared, model);
        }
    }

    fn add_model(&mut self, shared: &mut Shared, mut model: Model) {
        let list = self.list();
        let Some(file) = self.file() else { return };
        let Some(id) = next_horizon_id(&file.scene) else {
            return shared.error("Cannot add model: all Horizon ID values are in use.");
        };
        model.horizon_id = id;
        model.version = match file.scene.model_version() {
            0 => GAMES[file.target].2,
            version => version,
        };
        let name = model.file_name().to_owned();
        let new = SharedModel { upgrade_ids: Vec::new(), model };
        let Some(at) = insert_model(&mut file.scene, list, file.part[list as usize], None, new) else {
            return shared.error("Add an upgrade to this part first.");
        };
        file.model[list as usize] = at;
        file.history.changed(&file.scene, "");
        self.message = format!("Added '{name}'.");
    }

    fn load_materials(&mut self, shared: &mut Shared) {
        let Some(path) = kit::pick("Modelbin or Carbin", &["modelbin", "carbin"]) else { return };
        if kit::has_extension(&path, "carbin") {
            let scene = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|d| Scene::parse(&d).map_err(|e| e.to_string()));
            match scene {
                Ok(scene) => {
                    self.question =
                        Some(Question::FromCar { scene: Box::new(scene), choice: 0, materials_only: true, rest: Vec::new() });
                }
                Err(e) => shared.error(format!("{}: {e}", kit::file_name(&path))),
            }
            return;
        }
        match material_names(&path) {
            Ok(names) => self.edit_model(|m| {
                for name in names {
                    if !m.material_indexes.iter().any(|x| x.0 == name) {
                        m.material_indexes.push((name, 0));
                    }
                }
            }),
            Err(e) => shared.error(format!("{}: {e}", kit::file_name(&path))),
        }
    }

    /// Changes the selected model as one undo step.
    fn edit_model(&mut self, edit: impl FnOnce(&mut Model)) {
        let list = self.list();
        let Some(file) = self.file() else { return };
        if let Some(model) = model_mut(&mut file.scene, list, file.part[list as usize], file.model[list as usize]) {
            edit(model);
            file.history.changed(&file.scene, "");
        }
    }

    // ------------------------------------------------------------ dialogs

    fn questions(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let ctx = ui.ctx().clone();
        let list = self.list();
        let Some(question) = &mut self.question else { return };
        let file = self.files.get(self.active);
        let model_choice = |ui: &mut Ui, scene: &Scene, choice: &mut usize| {
            ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for (i, m) in scene.models().enumerate() {
                    if kit::list_row(ui, *choice == i, m.file_name(), &m.path).clicked() {
                        *choice = i;
                    }
                }
            });
        };
        let answer = match question {
            Question::Entry(sources, choice) => kit::dialog(&ctx, "Choose a Carbin", "Open", true, |ui| {
                ui.label("This ZIP contains several carbins:");
                for (i, source) in sources.iter().enumerate() {
                    let Source::Zip(_, entry) = source else { continue };
                    if kit::list_row(ui, *choice == i, &source.name(), entry).clicked() {
                        *choice = i;
                    }
                }
            }),
            Question::Path { model, reason, rest, for_all } => {
                let title = format!("Model Path for {}", model.file_name());
                let enabled = !model.path.trim().is_empty();
                kit::dialog(&ctx, &title, "Add Model", enabled, |ui| {
                    ui.label(format!(
                        "The game loads this model from the path below. {reason} Change it only if your mod places the file somewhere else."
                    ));
                    let width = ui.available_width();
                    kit::text_field(ui, &mut model.path, width, "");
                    if !rest.is_empty() {
                        ui.checkbox(for_all, "Use this folder for the other selected modelbins");
                    }
                })
            }
            Question::FromCar { scene, choice, materials_only, .. } => {
                let (title, button) = if *materials_only { ("Copy Material Indices", "Copy") } else { ("Add Model from Carbin", "Add") };
                kit::dialog(&ctx, title, button, true, |ui| {
                    ui.label(format!("Choose a model of {}:", scene.media_name));
                    model_choice(ui, scene, choice);
                })
            }
            Question::MoveModel(target) => {
                let Some(file) = file else { return };
                kit::dialog(&ctx, "Move Model to Another Part", "Move", *target != file.part[list as usize], |ui| {
                    for i in 0..part_count(&file.scene, list) {
                        let kind = if list == List::Standard { file.scene.parts[i].kind } else { file.scene.upgradable[i].kind };
                        if kit::list_row(ui, *target == i, part_name(kind), "").clicked() {
                            *target = i;
                        }
                    }
                })
            }
            Question::UpgradeId { id, remove } => {
                let (title, button) = if *remove {
                    ("Take an Upgrade away from All Models", "Remove")
                } else {
                    ("Show All Models with an Upgrade", "Add")
                };
                kit::dialog(&ctx, title, button, true, |ui| {
                    let verb = if *remove { "remove from" } else { "add to" };
                    ui.label(format!("Choose the upgrade to {verb} all models of this part."));
                    if let Some(part) = file.and_then(|f| f.scene.upgradable.get(f.part[1])) {
                        for (i, u) in part.upgrades.iter().enumerate() {
                            if kit::list_row(ui, *id == u.id, &upgrade_label(part, i), &format!("ID {}", u.id)).clicked() {
                                *id = u.id;
                            }
                        }
                    }
                    kit::row(ui, 100.0, "Upgrade ID", |ui| kit::integer(ui, id, 160.0));
                })
            }
            Question::Text { title, value, .. } => kit::dialog(&ctx, title, "Apply", true, |ui| {
                let width = ui.available_width();
                kit::text_field(ui, value, width, "game:\\media\\...");
            }),
        };
        let Some(accepted) = answer else { return };
        let Some(question) = self.question.take().filter(|_| accepted) else { return };
        match question {
            Question::Entry(mut sources, choice) => self.load(shared, sources.swap_remove(choice)),
            Question::Path { model, rest, for_all, .. } => {
                if for_all {
                    self.folder = folder_of(&model.path);
                }
                self.add_model(shared, *model);
                self.add_models(shared, rest);
            }
            Question::FromCar { scene, choice, materials_only, rest } => {
                let Some(model) = scene.models().nth(choice).cloned() else { return };
                if materials_only {
                    self.edit_model(|m| m.material_indexes = model.material_indexes);
                    return;
                }
                let effects = model.effects(scene.series);
                let mut model = Model { guid: Guid::random(), ..model };
                model.set_effects(effects);
                self.add_model(shared, model);
                self.add_models(shared, rest);
            }
            Question::MoveModel(target) => {
                let Some(file) = self.file() else { return };
                let l = list as usize;
                if let Some(mut model) = remove_model(&mut file.scene, list, file.part[l], file.model[l]) {
                    // The ids belong to the old part; the first upgrade of the new one takes over.
                    model.upgrade_ids.clear();
                    let back = model.clone();
                    let at = insert_model(&mut file.scene, list, target, None, model);
                    if at.is_none() {
                        insert_model(&mut file.scene, list, file.part[l], None, back);
                        return shared.error("The target part has no upgrades yet. Add one first.");
                    }
                    (file.part[l], file.model[l]) = (target, at.unwrap_or(0));
                    file.history.changed(&file.scene, "");
                }
            }
            Question::UpgradeId { id, remove } => {
                let Some(file) = self.file() else { return };
                let Some(part) = file.scene.upgradable.get_mut(file.part[1]) else { return };
                let mut count = 0;
                for model in &mut part.models {
                    let before = model.upgrade_ids.len();
                    if remove {
                        model.upgrade_ids.retain(|i| *i != id);
                    } else if !model.upgrade_ids.contains(&id) {
                        model.upgrade_ids.push(id);
                    }
                    count += usize::from(model.upgrade_ids.len() != before);
                }
                if count > 0 {
                    file.history.changed(&file.scene, "");
                }
                let verb = if remove { "Removed" } else { "Added" };
                self.message = format!("{verb} upgrade ID {id}: {count} model(s).");
            }
            Question::Text { value, ao, .. } => self.edit_model(|m| {
                if !ao {
                    m.path = value;
                } else if m.version < 9 {
                    m.ao_path = value;
                } else if value.is_empty() {
                    m.ao_maps.clear();
                } else if let Some(first) = m.ao_maps.first_mut() {
                    first.path = value;
                } else {
                    m.ao_maps.push(AoMap::for_path(&value));
                }
            }),
        }
    }
}

/// An ID that is copied with a click
fn copy_id(ui: &mut Ui, id: i32) {
    if ui.small_button(format!("ID {id}")).on_hover_text("Copy this upgrade ID").clicked() {
        ui.ctx().copy_text(id.to_string());
    }
}

/// Adds upgrades of the game's database that the part does not have yet, and gives the others their level and body.
fn take_from_game(part: &mut UpgradablePart, known: &[UpgradeId]) -> usize {
    let mut count = 0;
    let version = if part.version >= 3 { 3 } else { 2 };
    for k in known {
        let (Ok(id), Ok(level)) = (i32::try_from(k.id), u8::try_from(k.level)) else { continue };
        if part.upgrades.iter().any(|u| u.id == id) {
            continue;
        }
        let bounds = part.upgrades.iter().find(|u| u.is_stock).map(|u| u.bounds.clone()).unwrap_or_default();
        part.upgrades.push(Upgrade { version, level, is_stock: k.stock, id, car_body_id: k.body as i32, parent_is_stock: true, bounds, ..Upgrade::default() });
        count += 1;
    }
    count
}

/// The upgrades the game itself has for this part, with their IDs
fn from_game(ui: &mut Ui, shared: &mut Shared, car: u32, part: &mut UpgradablePart, known: &[UpgradeId], change: &mut Option<String>) {
    ui.label(strong("Upgrade IDs of the game", 14.0));
    if shared.shop.database.is_none() {
        theme::caption(ui, "Open the decrypted database of the game once, and every ID of this car is listed here.", 11.0);
        if theme::button(ui, icon::DATABASE, "Open database", Kind::Standard).clicked()
            && let Some(path) = kit::pick("Database of the game", &["sqlite", "slt", "db"])
        {
            match torqsmith_gamedb::Database::open(&path) {
                Ok(db) => shared.shop.replace(db),
                Err(e) => shared.error(e.to_string()),
            }
        }
        theme::caption(ui, format!("Without it: IDs of this car start with {car}. Stock is mostly {}, then it counts up.", i64::from(car) * 1000), 11.0);
        return;
    }
    if known.is_empty() {
        theme::caption(ui, format!("The database has no upgrades of this type for car {car}. Add a place on the page Car Editor under Body parts."), 11.0);
        return;
    }
    for k in known {
        let here = part.upgrades.iter().any(|u| i64::from(u.id) == k.id);
        let name = if k.stock { "Stock".to_owned() } else { format!("Level {}", k.level) };
        ui.horizontal(|ui| {
            ui.label(if here { icon::CHECK } else { icon::CIRCLE_DASHED }).on_hover_text(if here { "In this carbin" } else { "Not in this carbin yet" });
            let more = if k.body > 0 && k.body != i64::from(car) * 1000 { "  ·  widebody" } else { "" };
            ui.label(format!("{name}{more}")).on_hover_text(k.price.map_or(String::new(), |p| format!("{p} credits, body {}", k.body)));
            copy_id(ui, k.id as i32);
        });
    }
    let missing = known.iter().filter(|k| !part.upgrades.iter().any(|u| i64::from(u.id) == k.id)).count();
    if missing > 0 && theme::button(ui, icon::DOWNLOAD_SIMPLE, &format!("Add the {missing} missing"), Kind::Standard).clicked() {
        take_from_game(part, known);
        *change = Some(String::new());
    }
}

fn upgrades(ui: &mut Ui, car: u32, part: &mut UpgradablePart, selected: &mut usize, change: &mut Option<String>) {
    ui.horizontal(|ui| {
        ui.label(strong("Upgrade Levels", 14.0));
        if theme::button(ui, icon::PLUS, "", Kind::Ghost).on_hover_text("Add a new upgrade entry").clicked() {
            let n = part.upgrades.len();
            let version = if part.version >= 3 { 3 } else { 2 };
            // The game counts the upgrades of a car from its number on.
            let id = part.upgrades.iter().map(|u| u.id).max().map_or(i32::try_from(i64::from(car) * 1000).unwrap_or(0), |i| i.saturating_add(1));
            part.upgrades.push(Upgrade { version, level: n as u8, is_stock: n == 0, id, parent_is_stock: true, ..Upgrade::default() });
            *selected = n;
            *change = Some(String::new());
        }
        ui.add_enabled_ui(*selected < part.upgrades.len(), |ui| {
            if theme::button(ui, icon::MINUS, "", Kind::Ghost).on_hover_text("Remove the selected upgrade entry").clicked() {
                part.upgrades.remove(*selected);
                *selected = selected.saturating_sub(1);
                *change = Some(String::new());
            }
        });
    });
    for (i, u) in part.upgrades.iter().enumerate() {
        let count = part.models.iter().filter(|m| m.upgrade_ids.contains(&u.id)).count() + u.models.len();
        let detail = format!("ID {}  ·  {count} models", u.id);
        if kit::list_row(ui, *selected == i, &upgrade_label(part, i), &detail).clicked() {
            *selected = i;
        }
    }
    let Some(u) = part.upgrades.get_mut(*selected) else { return };
    ui.label(strong("Upgrade Configuration", 14.0));
    ui.push_id(("upgrade", *selected), |ui| {
        let mut changed = kit::row(ui, 80.0, "Level", |ui| kit::integer(ui, &mut u.level, 120.0));
        changed |= kit::row(ui, 80.0, "ID", |ui| kit::integer(ui, &mut u.id, 120.0));
        changed |= kit::row(ui, 80.0, "Body ID", |ui| kit::integer(ui, &mut u.car_body_id, 120.0));
        kit::row(ui, 80.0, "Version", |ui| ui.label(u.version.to_string()));
        changed |= ui.checkbox(&mut u.is_stock, "Is Stock").changed();
        changed |= ui.checkbox(&mut u.parent_is_stock, "Parent Is Stock").changed();
        changed |= bounds(ui, "Upgrade Bounding Box", &mut u.bounds);
        if changed {
            *change = Some(format!("upgrade{selected}"));
        }
    });
}

/// Values of FH6 materials that occur in this car, to choose from.
fn saved_hashes(scene: &Scene) -> BTreeMap<u64, String> {
    let entries = scene.models().filter(|m| m.version >= 21).flat_map(|m| &m.material_indexes);
    entries.filter(|e| e.1 != 0).map(|(name, value)| (*value, name.clone())).collect()
}

/// Menu that switches one effect for all outer parts at once.
fn effects_menu(ui: &mut Ui, file: &mut Open) -> Option<String> {
    let mut message = None;
    let mut apply = |name: &str, edit: &dyn Fn(&mut Model, Effects)| {
        let series = file.scene.series;
        let mut count = 0;
        file.scene.for_each_model(|m| {
            if name.is_empty() || !m.in_cabin() {
                let effects = m.effects(series);
                edit(m, effects);
                count += 1;
            }
        });
        file.history.changed(&file.scene, "");
        message = Some(if name.is_empty() { format!("Surface flags set on {count} models.") } else { format!("{name} for {count} exterior models.") });
    };
    let title = RichText::new(format!("{}  Weather and damage", icon::CLOUD_RAIN));
    let menu = ui.menu_button(title, |ui| {
        let hint = "Exterior models take every effect, interior models only snow and scratches, like on the original cars";
        if ui.button("Set all like FH6 (exterior and interior)").on_hover_text(hint).clicked() {
            apply("", &|m, _| m.set_effects(Effects::for_part(m.in_cabin())));
            ui.close();
        }
        ui.separator();
        type Set = fn(&mut Effects, bool);
        let items: [(&str, Set); 4] = [
            ("Snow", |e, on| e.snow = on),
            ("Dirt", |e, on| e.dirt = on),
            ("Wet and rain", |e, on| e.wet = on),
            ("Damage and scratches", |e, on| (e.damage, e.scratches) = (on, on)),
        ];
        for (name, set) in items {
            ui.menu_button(name, |ui| {
                for (on, label) in [(true, "On for all exterior models"), (false, "Off for all exterior models")] {
                    if ui.button(label).clicked() {
                        let state = if on { "on" } else { "off" };
                        apply(&format!("{name} is now {state}"), &|m, mut e| {
                            set(&mut e, on);
                            m.set_effects(e);
                        });
                        ui.close();
                    }
                }
            });
        }
    });
    menu.response.on_hover_text("Switch one effect on or off for every exterior model of the carbin at once");
    message
}

// ---------------------------------------------------------------- one model

struct ModelForm {
    changed: Option<String>,
    load: bool,
    series: Series,
    hashes: BTreeMap<u64, String>,
}

impl ModelForm {
    fn note(&mut self, changed: bool, key: &str) {
        if changed {
            self.changed = Some(key.to_owned());
        }
    }

    fn show(&mut self, ui: &mut Ui, m: &mut Model) {
        const W: f32 = 130.0;
        let wide = m.version >= 21;
        ui.horizontal(|ui| {
            ui.label(strong(m.file_name(), 15.0));
            kit::label(ui, &format!("Version {}", m.version));
        });

        ui.horizontal(|ui| {
            ui.label(strong("Material Indices", 14.0));
            if theme::button(ui, icon::PLUS, "", Kind::Ghost).on_hover_text("Add Material").clicked() {
                m.material_indexes.push(("material_name".into(), 0));
                self.note(true, "");
            }
            self.load = theme::button(ui, icon::FILE_ARROW_UP, "", Kind::Ghost).on_hover_text("Load from Modelbin or Carbin").clicked();
        });
        let mut gone = None;
        for (i, (name, value)) in m.material_indexes.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    let room = ui.available_width() - 50.0;
                    let changed = kit::text_field(ui, name, room * if wide { 0.4 } else { 0.65 }, "Material Name");
                    self.note(changed, &format!("material{i}"));
                    if !wide {
                        let changed = kit::integer(ui, value, room * 0.3);
                        self.note(changed, &format!("index{i}"));
                    } else {
                        let changed = kit::hex(ui, "hash", value, 16, room * 0.42);
                        self.note(changed, "");
                        let before = *value;
                        egui::ComboBox::from_id_salt("saved").width(50.0).selected_text("…").show_ui(ui, |ui| {
                            for (hash, name) in &self.hashes {
                                ui.selectable_value(value, *hash, format!("0x{hash:016X}  {name}"));
                            }
                        });
                        self.note(*value != before, "");
                    }
                    if theme::button(ui, icon::TRASH, "", Kind::Ghost).on_hover_text("Remove Material").clicked() {
                        gone = Some(i);
                    }
                });
            });
        }
        if let Some(i) = gone {
            m.material_indexes.remove(i);
            self.note(true, "");
        }

        kit::heading(ui, "Transform & Bone");
        let changed = kit::row(ui, W, "Bone Name", |ui| {
            let width = ui.available_width();
            kit::text_field(ui, &mut m.bone_name, width, "<root>")
        });
        self.note(changed, "bone");
        let changed = kit::row(ui, W, "Bone ID", |ui| kit::integer(ui, &mut m.bone_id, 100.0));
        self.note(changed, "bone-id");
        self.check(ui, &mut m.snap_to_parent, "Snap to Parent", "");
        let changed = kit::row(ui, W, "Position", |ui| {
            let mut changed = false;
            let w = &mut m.transform.w_axis;
            for (axis, value) in [("X", 0), ("Y", 1), ("Z", 2)] {
                kit::label(ui, axis);
                changed |= kit::number32(ui, &mut w[value], 84.0);
            }
            changed
        });
        self.note(changed, "position");
        kit::row(ui, W, "Scale", |ui| {
            let before = m.transform.x_axis.truncate().length();
            let mut scale = before;
            if kit::number32(ui, &mut scale, 100.0) && scale > 0.0 && before > 0.0 {
                let factor = scale / before;
                m.transform.x_axis *= factor;
                m.transform.y_axis *= factor;
                m.transform.z_axis *= factor;
                self.note(true, "scale");
            }
        });

        kit::heading(ui, "Level of Detail (LOD)");
        let changed = lod_boxes(ui, &mut m.lods);
        self.note(changed, "");

        kit::heading(ui, "Drop Part Data");
        self.check(ui, &mut m.droppable, "Is Droppable", "");
        if m.droppable {
            let changed = kit::row(ui, W, "Drop Value", |ui| kit::number32(ui, &mut m.drop_value, 120.0));
            self.note(changed, "drop");
            kit::row(ui, W, "Drop Part ID (hex)", |ui| {
                let mut id = u64::from(m.drop_part_id as u32);
                if kit::hex(ui, "drop-id", &mut id, 8, 130.0) {
                    m.drop_part_id = id as u32 as i32;
                    self.note(true, "");
                }
            });
        }

        egui::CollapsingHeader::new("Draw Flags").show(ui, |ui| {
            let mut groups = m.draw_groups as u32;
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                for (mask, name) in DRAW_GROUPS {
                    changed |= kit::bit(ui, &mut groups, mask as u32, name);
                }
            });
            m.draw_groups = groups as i32;
            self.note(changed, "");
        });

        let hint = "Which effects this model takes in game. Exterior parts take all of them; interior parts only snow and scratches.";
        egui::CollapsingHeader::new("Weather and Damage").default_open(true).show(ui, |ui| {
            let mut e = m.effects(self.series);
            let mut both = e.damage && e.scratches;
            ui.horizontal_wrapped(|ui| {
                let mut changed = kit::check(ui, &mut e.snow, "Snow", "Snow and splatter on this model (splatter mask)");
                changed |= kit::check(ui, &mut e.dirt, "Dirt", "Dirt builds up from the ground, together with oil and rubber.");
                changed |= kit::check(ui, &mut e.wet, "Wet and rain", "Rain drops, wetness and splashes.");
                let text = "The model takes crash damage, scratches and dents (the damage flag and the impact mask)";
                if kit::check(ui, &mut both, "Damage and scratches", text) {
                    (e.damage, e.scratches) = (both, both);
                    changed = true;
                }
                if changed {
                    // Only what was switched: oil and rubber may differ from dirt in original files.
                    let old = (m.oil, m.rubber, m.dirt != 0);
                    m.set_effects(e);
                    if e.dirt == old.2 {
                        (m.oil, m.rubber) = (old.0, old.1);
                    }
                    self.note(true, "");
                }
            });
            theme::caption(ui, "A flag only switches the effect on. The data behind it is part of the modelbin.", 12.0);
        })
        .header_response
        .on_hover_text(hint);

        egui::CollapsingHeader::new("Advanced Render Parameters").show(ui, |ui| {
            kit::label(ui, "Surface Interactions");
            ui.horizontal_wrapped(|ui| {
                self.check(ui, &mut m.interior_windshield, "Int Windshield", "");
                self.check(ui, &mut m.impact, "Impact Mask", "");
                self.check(ui, &mut m.splatter, "Splatter", "");
                self.check(ui, &mut m.damage, "Damage", "");
                self.check(ui, &mut m.dirt, "Dirt", "");
                self.check(ui, &mut m.oil, "Oil", "");
                self.check(ui, &mut m.rubber, "Rubber", "");
                if self.series == Series::Horizon {
                    self.check(ui, &mut m.horizon_rain, "Rain", "");
                } else {
                    self.check(ui, &mut m.rain, "Rain", "");
                }
            });
            if self.series == Series::Motorsport && m.version >= 20 {
                kit::label(ui, "Game Specific (FM23)");
                ui.horizontal_wrapped(|ui| {
                    self.check(ui, &mut m.is_interior, "Interior", "");
                    self.check(ui, &mut m.left_window, "Left Window", "");
                    self.check(ui, &mut m.right_window, "Right Window", "");
                    self.check(ui, &mut m.nascar_wiper, "Nascar Wiper", "");
                    self.check(ui, &mut m.license_plate, "License Plate", "");
                });
            }
        });

        kit::heading(ui, "GUIDs & Assembly");
        for (label, guid) in [("GUID", m.guid), ("Drop GUID", m.drop_guid)] {
            kit::row(ui, W, label, |ui| ui.add(egui::Label::new(RichText::new(guid.to_string()).monospace().size(12.0)).selectable(true)));
        }
        let changed = kit::row(ui, W, "Assembly Name", |ui| {
            let width = ui.available_width();
            kit::text_field(ui, &mut m.assembly_name, width, "Optional assembly reference")
        });
        self.note(changed, "assembly");
        if self.series == Series::Horizon && m.version >= 17 {
            let changed = kit::row(ui, W, "Horizon ID", |ui| kit::integer(ui, &mut m.horizon_id, 100.0));
            self.note(changed, "horizon-id");
        }
        if self.series == Series::Horizon && wide {
            kit::heading(ui, "FH6 Details");
            self.check(ui, &mut m.details_flag, "Interior part", "1 on the interior parts of the original cars: dash, seats, engine bay and so on");
            let changed = kit::row(ui, W, "Details swatchbin", |ui| {
                let width = ui.available_width();
                kit::text_field(ui, &mut m.details_path, width, "game:\\media\\...\\details.swatchbin")
            });
            self.note(changed, "details");
        }
    }

    fn check<T: Copy + Default + PartialEq + From<bool>>(&mut self, ui: &mut Ui, value: &mut T, text: &str, hint: &str) {
        let changed = kit::check(ui, value, text, hint);
        self.note(changed, "");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn car(name: &str) -> Scene {
        let path = format!("{}/../formats/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
        Scene::parse(&std::fs::read(path).unwrap()).unwrap()
    }

    #[test]
    fn models_can_be_moved_in_old_and_new_files() {
        for name in ["scene_fh3.carbin", "scene_fh6.carbin", "scene_fm2023.carbin"] {
            let mut s = car(name);
            assert_eq!(models(&s, List::Upgrades, 0).len(), 2, "{name}");
            let taken = remove_model(&mut s, List::Upgrades, 0, 1).unwrap();
            assert_eq!(models(&s, List::Upgrades, 0).len(), 1);
            assert_eq!(taken.upgrade_ids, [101]);
            let at = insert_model(&mut s, List::Upgrades, 0, None, taken.clone()).unwrap();
            assert_eq!(models(&s, List::Upgrades, 0)[at], &taken.model, "{name}");
            assert_eq!(s, car(name));
        }
    }

    #[test]
    fn every_car_converts_to_every_game() {
        for name in ["scene_fh3.carbin", "scene_fh5.carbin", "scene_fh6.carbin", "scene_fm7.carbin", "scene_fm2023.carbin"] {
            for (target, game) in GAMES.iter().enumerate() {
                let mut s = car(name);
                let count = s.models().count();
                s.convert(target);
                let again = Scene::parse(&s.write().unwrap()).unwrap();
                assert_eq!((again.version, again.model_version(), again.series), (game.1, game.2, game.3), "{name} {}", game.0);
                assert_eq!((again.models().count(), again.game()), (count, target), "{name} {}", game.0);
                assert!(again.trailing.is_empty());
            }
        }
    }

    #[test]
    fn names_for_new_models() {
        assert_eq!(assembly_name("hood_a.modelbin"), "hood");
        assert_eq!(assembly_name("hood_race.modelbin"), "hood_race");
        assert_eq!(folder_of("Game:/Media/cars/x.modelbin").as_deref(), Some("Game:\\Media\\cars\\"));
        assert_eq!(game_path("/x/Media/cars/a.modelbin".as_ref()).as_deref(), Some("game:\\Media\\cars\\a.modelbin"));
    }

    #[test]
    fn upgrades_have_names_and_come_from_the_game() {
        let mut part = UpgradablePart { version: 3, kind: 34, ..UpgradablePart::default() };
        let id = |id, level, stock, body| UpgradeId { id, level, stock, body, price: Some(5000) };
        let known = [id(368000, 0, true, 368000), id(368001, 3, false, 368000), id(368002, 3, false, 368000), id(368003, 0, true, 368001)];
        assert_eq!((take_from_game(&mut part, &known), take_from_game(&mut part, &known)), (4, 0));
        let names: Vec<String> = (0..4).map(|i| upgrade_label(&part, i)).collect();
        assert_eq!(names, ["Stock  ·  body 368000", "Level 3 (1)  ·  body 368000", "Level 3 (2)  ·  body 368000", "Stock  ·  body 368001"]);
        part.upgrades.truncate(2);
        assert_eq!(used_by(&part, &[368001, 7]), "Shown with: Level 3, unknown ID 7");
        assert!(used_by(&part, &[]).contains("Never"));
    }
}
