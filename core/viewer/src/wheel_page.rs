//! Wheel Maker: turns wheel models into replacements for stock FH6 rims.

use crate::{
    app::Shared,
    compose::Composer,
    data::Page,
    kit::{self, Job, ToolPage},
    loader::{self, Loaded},
    logos,
    rim_pictures::RimPictures,
    stage::{DECAL, Stage},
    store,
    theme::{self, Kind, caption, palette, strong},
    view::{SCENES, View},
};
use eframe::egui::{self, Color32, Rect, RichText, ScrollArea, Ui, pos2, vec2};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    geometry::Geometry,
    glam::Vec3,
    library as materials,
    rim::{
        self, ENGRAVING, LOGO, Level, PAINTABLE, Part, ZONES, ao,
        build::{FINISHES, Finish},
        decal::{Decal, Relief},
        fit::{self, Axis, Fit},
        is_patch, is_paintable,
        library::{self, Backups, Info, Settings, Stock},
    },
    texture::Image,
};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

/// Result of the background work for the preview
struct Analysis {
    fit: Fit,
    /// With the patches for logo and engraving
    parts: Vec<Part>,
    advice: Vec<(Level, String)>,
}

struct Wheel {
    name: String,
    path: Option<PathBuf>,
    source: Vec<Part>,
    axis: Axis,
    flip: bool,
    split: bool,
    settings: Settings,
    target: Option<Arc<Stock>>,
    analysis: Option<Analysis>,
    result: Option<(PathBuf, usize)>,
}

#[derive(Serialize, Deserialize, Clone)]
struct Entry {
    source: String,
    target: String,
    zip: PathBuf,
    vertices: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Fit,
    Zones,
    Finish,
    Logo,
    Engraving,
    Shadows,
    Output,
}

/// What to do with a rim of the game
#[derive(Clone, Copy)]
enum Pick {
    Show,
    Target,
    Edit,
}

struct Conversion {
    job: Job<Result<library::Package, String>>,
    output: PathBuf,
    progress: Arc<Mutex<f32>>,
    cancel: Arc<AtomicBool>,
}

/// A finished rim, shown as it is with its own materials
struct Viewing {
    name: String,
    /// All wheels of the file, with the shown one
    wheels: Vec<(usize, &'static str)>,
    active: usize,
}

pub struct WheelPage {
    viewing: Option<Viewing>,
    opening: Option<(String, Job<Result<Loaded, String>>)>,
    wheels: Vec<Wheel>,
    active: usize,
    tab: Tab,
    stage: Stage,
    /// Settings the preview was made for
    analyzing: Option<Job<Result<Analysis, String>>>,
    outdated: bool,
    frame: bool,
    library: Vec<Info>,
    library_folder: Option<PathBuf>,
    /// Rims of Forza Horizon 5, and if they are shown
    older: Vec<Info>,
    older_folder: Option<PathBuf>,
    show_older: bool,
    searched: bool,
    filter: String,
    converting: Option<Conversion>,
    history: Vec<Entry>,
    composer: Option<Composer>,
    pictures: RimPictures,
    /// Finished package that gets another rim, and the search for that rim
    moving: Option<(PathBuf, String)>,
}

impl Default for WheelPage {
    fn default() -> Self {
        let history = std::fs::read_to_string(folder().join("history.json")).ok().and_then(|t| serde_json::from_str(&t).ok());
        let mut stage = Stage::default();
        stage.options.choose_scene(SCENES.iter().position(|s| s.0 == "Studio").unwrap_or(0));
        Self {
            viewing: None,
            opening: None,
            wheels: Vec::new(),
            active: 0,
            tab: Tab::Fit,
            stage,
            analyzing: None,
            outdated: false,
            frame: false,
            library: Vec::new(),
            library_folder: None,
            older: Vec::new(),
            older_folder: None,
            show_older: false,
            searched: false,
            filter: String::new(),
            converting: None,
            history: history.unwrap_or_default(),
            composer: None,
            pictures: RimPictures::default(),
            moving: None,
        }
    }
}

fn folder() -> PathBuf {
    store::folder().join("Rims")
}

fn analyze(source: Vec<Part>, axis: Axis, flip: bool, split: bool, normalized: bool, settings: &Settings, target: bool) -> Result<Analysis, String> {
    let mut fit = if normalized { fit::normalized(&source) } else { fit::fit(&source, axis, flip) }.map_err(|e| e.to_string())?;
    if split && fit.parts.len() == 1 {
        fit.parts = fit::split(&fit.parts);
    }
    let (parts, notes) = library::with_patches(&fit.parts, settings);
    let vertices = parts.iter().map(|p| p.positions.len()).sum();
    let mut advice = rim::advice(&fit.parts, &fit, vertices, target);
    advice.extend(notes.into_iter().map(|n| (Level::Warning, n)));
    advice.sort_by_key(|a| std::cmp::Reverse(a.0));
    Ok(Analysis { fit, parts, advice })
}

fn read_picture(path: &Path) -> Result<Image, String> {
    let picture = image::open(path).map_err(|e| format!("{}: {e}", path.display()))?.into_rgba8();
    Ok(Image { width: picture.width(), height: picture.height(), rgba: picture.into_raw() })
}

const PICTURES: &[&str] = &["png", "jpg", "jpeg", "tga", "bmp", "webp"];

impl WheelPage {
    fn compose(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let Some(composer) = &mut self.composer else { return };
        let game = shared.settings.game_paths.get("FH6").map(PathBuf::from).unwrap_or_default();
        let rim = self.wheels.get(self.active).and_then(|w| w.target.as_ref()).map(|t| t.info.name.clone());
        let sheets = if rim.is_some() { library::menu_sheets(&game) } else { Vec::new() };
        let mut error = None;
        let answer = composer.show(ctx, !sheets.is_empty(), &mut error);
        if let Some(e) = error {
            shared.error(e);
        }
        let Some(picture) = answer else { return };
        self.composer = None;
        if let (Some(picture), Some(rim)) = (picture, rim) {
            match set_menu_picture(&sheets, &rim, picture) {
                Ok(()) => shared.status = format!("The menu picture of {rim} was changed."),
                Err(e) => shared.error(e),
            }
        }
    }

    fn load(&mut self, shared: &mut Shared, path: PathBuf) {
        match rim::load(&path) {
            Ok(source) => {
                let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                let same = self.library.iter().find(|i| i.name.eq_ignore_ascii_case(&name)).cloned();
                let split = source.len() == 1;
                self.add(Wheel {
                    name,
                    path: Some(path),
                    source,
                    axis: Axis::Auto,
                    flip: false,
                    split,
                    settings: Settings::default(),
                    target: None,
                    analysis: None,
                    result: None,
                });
                // A model named like a stock rim replaces that one.
                if let Some(info) = same {
                    self.set_target(shared, &info);
                }
            }
            Err(e) => shared.error(e.to_string()),
        }
    }

    /// Shows a rim of the game, a wheel model or the wheels of a car.
    fn view(&mut self, ctx: &egui::Context, shared: &Shared, name: String, path: PathBuf) {
        let older = self.older_folder.as_ref().is_some_and(|f| path.starts_with(f));
        let game = shared.settings.game_paths.get(if older { "FH5" } else { "FH6" }).filter(|p| !p.is_empty()).map(PathBuf::from);
        let job = Job::start(ctx, move || {
            loader::load_with(&path, game.as_deref(), &|_| {}).map_err(|e| format!("{}: {e}", kit::file_name(&path)))
        });
        self.opening = Some((name, job));
    }

    fn receive_view(&mut self, shared: &mut Shared) {
        let Some(done) = self.opening.as_ref().and_then(|(_, job)| job.poll()) else { return };
        let Some((name, _)) = self.opening.take() else { return };
        match done.and_then(|r| r) {
            Ok(loaded) => {
                let view = View::new(loaded, self.stage.options.clone());
                let wheels = view.wheels();
                if wheels.is_empty() {
                    return shared.error(format!("{name} holds no rim."));
                }
                self.stage.show_loaded(view.loaded);
                self.viewing = Some(Viewing { name, wheels, active: 0 });
                self.turn_to(0);
            }
            Err(e) => shared.error(e),
        }
    }

    fn turn_to(&mut self, index: usize) {
        let (Some(viewing), Some(view)) = (&mut self.viewing, &mut self.stage.view) else { return };
        viewing.active = index;
        self.stage.options.light[0] = view.show_wheel(viewing.wheels[index].0, 1.0);
        self.stage.frame_all();
        self.stage.redraw();
    }

    /// Back to the wheel that is worked on
    fn stop_viewing(&mut self) {
        if self.viewing.take().is_some() {
            self.stage.clear();
            (self.outdated, self.frame) = (true, true);
        }
    }

    /// Takes the shown rim into the list, to change it.
    fn edit_viewed(&mut self) {
        let (Some(viewing), Some(view)) = (&self.viewing, &self.stage.view) else { return };
        let scene = &view.loaded.scene;
        let wheel = Wheel {
            name: viewing.name.clone(),
            path: None,
            source: rim::from_stock(&scene.models[scene.instances[viewing.wheels[viewing.active].0].model].model),
            axis: Axis::X,
            flip: false,
            split: false,
            settings: Settings::default(),
            target: None,
            analysis: None,
            result: None,
        };
        self.add(wheel);
    }

    fn view_settings(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let Some(viewing) = &self.viewing else { return };
        ui.label(strong(&viewing.name, 15.0));
        caption(ui, "Shown as it is, with its own materials. The tire is not part of the rim.", 12.0);
        let mut chosen = None;
        if viewing.wheels.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                for (i, (_, name)) in viewing.wheels.iter().enumerate() {
                    if ui.selectable_label(i == viewing.active, *name).clicked() {
                        chosen = Some(i);
                    }
                }
            });
        }
        let (mut edit, mut close) = (false, false);
        ui.horizontal(|ui| {
            edit = theme::button(ui, icon::PENCIL_SIMPLE, "Edit this rim", Kind::Accent).clicked();
            close = theme::button(ui, icon::X, "Close", Kind::Standard).clicked();
        });
        theme::line(ui);
        ui.checkbox(&mut self.stage.options.tires, "Tire");
        logos::disc_choice(ui, &mut self.stage.options.disc);
        theme::line(ui);
        ui.label(strong("Logos and emblems", 13.0));
        let mut action = None;
        ScrollArea::vertical().id_salt("wheel-logos").auto_shrink(false).show(ui, |ui| {
            action = self.stage.view.as_mut().and_then(|view| logos::list(ui, view, shared));
        });
        match action {
            Some(logos::Action::Changed) => self.stage.reload(),
            Some(logos::Action::Show(id)) => {
                if let Some(view) = &mut self.stage.view {
                    view.selected = Some(id);
                }
                self.stage.redraw();
            }
            None => {}
        }
        if let Some(i) = chosen {
            self.turn_to(i);
        }
        if edit {
            self.edit_viewed();
        } else if close {
            self.stop_viewing();
        }
    }

    fn add(&mut self, wheel: Wheel) {
        self.stop_viewing();
        self.wheels.push(wheel);
        self.active = self.wheels.len() - 1;
        (self.outdated, self.frame, self.tab) = (true, true, Tab::Fit);
    }

    fn set_target(&mut self, shared: &mut Shared, info: &Info) {
        match Stock::load(info) {
            Ok(stock) => {
                if let Some(wheel) = self.wheels.get_mut(self.active) {
                    (wheel.target, wheel.result) = (Some(Arc::new(stock)), None);
                    self.outdated = true;
                }
            }
            Err(e) => shared.error(format!("{}: {e}", info.name)),
        }
    }

    /// Opens a rim of the game to change it.
    fn edit_stock(&mut self, shared: &mut Shared, info: &Info) {
        let read = Stock::load(info).and_then(|stock| Ok((forzacreator_formats::model::parse(&stock.modelbin)?, stock)));
        match read {
            // One of Forza Horizon 5 becomes a new rim for Forza Horizon 6, in place of its namesake if there is one.
            Ok((model, _)) if self.older.contains(info) => {
                let same = self.library.iter().find(|i| i.name.eq_ignore_ascii_case(&info.name)).and_then(|i| Stock::load(i).ok());
                self.add(Wheel {
                    name: info.name.clone(),
                    path: None,
                    source: rim::from_stock(&model),
                    axis: Axis::X,
                    flip: false,
                    split: false,
                    settings: Settings::default(),
                    target: same.map(Arc::new),
                    analysis: None,
                    result: None,
                });
            }
            Ok((model, stock)) => self.add(Wheel {
                name: info.name.clone(),
                path: None,
                source: rim::from_stock(&model),
                axis: Axis::X,
                flip: false,
                split: false,
                settings: Settings::default(),
                target: Some(Arc::new(stock)),
                analysis: None,
                result: None,
            }),
            Err(e) => shared.error(format!("{}: {e}", info.name)),
        }
    }

    /// Window in which a finished package gets another rim to replace.
    fn change_rim(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let Some((package, filter)) = &mut self.moving else { return };
        let (mut open, mut target) = (true, None);
        let game = shared.settings.game_paths.get("FH6").map(PathBuf::from);
        egui::Window::new("Change Rim of a ZIP").open(&mut open).default_width(380.0).default_height(420.0).show(ctx, |ui| {
            ui.label(strong(package.file_name().unwrap_or_default().to_string_lossy(), 13.0));
            caption(ui, "Choose the stock rim it should replace from now on. The package itself stays as it is, a new ZIP is written.", 12.0);
            if theme::button(ui, icon::FILE_ZIP, "Choose a rim ZIP", Kind::Standard).clicked()
                && let Some(path) = kit::pick("Rim", &["zip"])
            {
                let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                target = Some(Info { maker: String::new(), name, path });
            }
            if self.library.is_empty() {
                return;
            }
            kit::search_field(ui, filter, "Search a rim");
            let words = filter.to_lowercase();
            let shown: Vec<&Info> = self.library.iter().filter(|i| words.split_whitespace().all(|w| i.name.to_lowercase().contains(w))).collect();
            ScrollArea::vertical().auto_shrink(false).show_rows(ui, 48.0, shown.len(), |ui, rows| {
                for info in &shown[rows] {
                    ui.horizontal(|ui| {
                        let rect = ui.allocate_exact_size(vec2(48.0, 48.0), egui::Sense::hover()).0;
                        if let Some(picture) = self.pictures.get(ui.ctx(), game.as_ref(), info) {
                            let size = picture.resolution_vec2() * (46.0 / picture.resolution_vec2().max_elem());
                            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                            ui.painter().image(picture.id(), Rect::from_center_size(rect.center(), size), uv, Color32::WHITE);
                        }
                        if ui.selectable_label(false, &info.name).clicked() {
                            target = Some((*info).clone());
                        }
                    });
                }
            });
        });
        if let Some(info) = target
            && let Some(output) = kit::pick_save(&format!("{}.zip", info.name), "Rim", "zip")
        {
            let result = if output == *package || output == info.path {
                Err("Choose another place: the package and the stock rim are only read.".to_owned())
            } else {
                Stock::load(&info).and_then(|stock| library::move_to(package, &stock, &output)).map_err(|e| e.to_string())
            };
            match result {
                Ok(old) => {
                    crate::journal::made(&output, &[format!("- Rim package for {old} written again for {}", info.name)]);
                    shared.saved(&output);
                    shared.status = format!("The rim made for {old} now replaces {}.", info.name);
                    open = false;
                }
                Err(e) => shared.error(e),
            }
        }
        if !open {
            self.moving = None;
        }
    }

    fn find_library(&mut self, shared: &Shared) {
        let game = shared.settings.game_paths.get("FH6").map(PathBuf::from);
        let wheels = game.as_deref().and_then(library::folder);
        let older = shared.settings.game_paths.get("FH5").map(PathBuf::from).as_deref().and_then(library::folder);
        if !self.searched || older != self.older_folder {
            self.older = older.as_deref().map(library::scan).unwrap_or_default();
            self.older_folder = older;
        }
        if !self.searched || wheels != self.library_folder {
            self.library = wheels.as_deref().map(library::scan).unwrap_or_default();
            (self.library_folder, self.searched) = (wheels, true);
        }
    }

    /// Fits the active wheel in the background and shows it.
    fn refresh(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        if let Some(done) = self.analyzing.as_ref().and_then(Job::poll) {
            self.analyzing = None;
            match done.and_then(|r| r) {
                Ok(analysis) => {
                    if self.viewing.is_none() && let Some(wheel) = self.wheels.get_mut(self.active) {
                        show_wheel(&mut self.stage, wheel, &analysis, std::mem::take(&mut self.frame));
                        wheel.analysis = Some(analysis);
                    }
                }
                Err(e) => shared.error(e),
            }
        }
        if self.outdated && self.analyzing.is_none() {
            self.outdated = false;
            let Some(w) = self.wheels.get(self.active) else { return };
            let (source, axis, flip, split) = (w.source.clone(), w.axis, w.flip, w.split);
            let (settings, target, normalized) = (w.settings.clone(), w.target.is_some(), w.path.is_none());
            self.analyzing = Some(Job::start(ctx, move || analyze(source, axis, flip, split, normalized, &settings, target)));
        }
    }

    fn convert(&mut self, ctx: &egui::Context, output: PathBuf) {
        let Some(wheel) = self.wheels.get(self.active) else { return };
        let (Some(analysis), Some(target)) = (&wheel.analysis, wheel.target.clone()) else { return };
        let (parts, settings, library) = (analysis.parts.clone(), wheel.settings.clone(), self.library.clone());
        let (progress, cancel) = (Arc::new(Mutex::new(0.0f32)), Arc::new(AtomicBool::new(false)));
        let (shown, stop, to, context) = (progress.clone(), cancel.clone(), output.clone(), ctx.clone());
        let job = Job::start(ctx, move || {
            let report = |p: f32| {
                if let Ok(mut shown) = shown.lock() {
                    *shown = shown.max(p);
                }
                context.request_repaint();
            };
            library::convert(&parts, &target, &settings, &library, &to, &report, &stop).map_err(|e| e.to_string())
        });
        self.converting = Some(Conversion { job, output, progress, cancel });
    }

    fn finish_conversion(&mut self, shared: &mut Shared) {
        let Some(done) = self.converting.as_ref().and_then(|c| c.job.poll()) else { return };
        let Some(conversion) = self.converting.take() else { return };
        match done.and_then(|r| r) {
            Ok(package) => {
                let Some(wheel) = self.wheels.get_mut(self.active) else { return };
                let target = wheel.target.as_ref().map(|t| t.info.name.clone()).unwrap_or_default();
                wheel.result = Some((conversion.output.clone(), package.vertices));
                let entry = Entry { source: wheel.name.clone(), target, zip: conversion.output.clone(), vertices: package.vertices };
                self.history.retain(|e| e.zip != entry.zip);
                self.history.insert(0, entry);
                self.history.truncate(200);
                if let Ok(text) = serde_json::to_string_pretty(&self.history) {
                    let _ = std::fs::create_dir_all(folder());
                    let _ = kit::write_file(&folder().join("history.json"), text.as_bytes());
                }
                let line = format!("- Rim `{}` built in place of {}: {} vertices", self.history[0].source, self.history[0].target, package.vertices);
                crate::journal::made(&conversion.output, &[line]);
                shared.saved(&conversion.output);
                let notes = package.notes.join(" ");
                shared.status = format!("Converted with {} vertices. {notes}", package.vertices);
            }
            Err(e) if e == "Cancelled" => shared.status = "The conversion was cancelled.".into(),
            Err(e) => shared.error(e),
        }
    }

    // ------------------------------------------------------------ left

    fn list(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.label(strong("Wheels", 15.0));
        let mut chosen = None;
        for (i, wheel) in self.wheels.iter().enumerate() {
            let detail = match (&wheel.result, &wheel.target) {
                (Some(_), Some(t)) => format!("Converted, replaces {}", t.info.name),
                (None, Some(t)) => format!("Replaces {}", t.info.name),
                _ => "No target yet".into(),
            };
            if kit::list_row(ui, i == self.active && self.viewing.is_none(), &wheel.name, &detail).clicked() {
                chosen = Some(i);
            }
        }
        if chosen.is_some() {
            self.stop_viewing();
        }
        if let Some(i) = chosen.filter(|i| *i != self.active && self.converting.is_none()) {
            (self.active, self.outdated, self.frame) = (i, true, true);
        }
        ui.add_space(6.0);
        ui.label(strong("Rims of the game", 15.0));
        ui.horizontal(|ui| {
            for (older, name) in [(false, "Forza Horizon 6"), (true, "Forza Horizon 5")] {
                ui.selectable_value(&mut self.show_older, older, name);
            }
        });
        let older = self.show_older;
        if if older { self.older.is_empty() } else { self.library.is_empty() } {
            let text = if older {
                "Set the Forza Horizon 5 folder to see all its rims in 3D and to bring them to Forza Horizon 6."
            } else {
                "Set the Forza Horizon 6 folder to see the rims in 3D and to install a wheel. A single rim ZIP can be chosen too."
            };
            caption(ui, text, 12.0);
            if theme::button(ui, icon::GEAR, "Set up game folders", Kind::Standard).clicked() {
                shared.go(Page::Setup);
            }
        }
        if !older || !self.older.is_empty() {
            kit::search_field(ui, &mut self.filter, "Search a rim");
        }
        if !self.wheels.is_empty()
            && theme::button(ui, icon::FILE_ZIP, "Choose a rim ZIP", Kind::Standard).on_hover_text("The stock rim this wheel replaces").clicked()
            && let Some(path) = kit::pick("Rim", &["zip"])
        {
            let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            self.set_target(shared, &Info { maker: String::new(), name, path });
        }
        let filter = self.filter.to_lowercase();
        let fits = |i: &&Info| filter.split_whitespace().all(|w| i.name.to_lowercase().contains(w));
        if !older && self.library.is_empty() {
            // Without the game there are only the names.
            let names: Vec<&str> = library::names().filter(|n| filter.split_whitespace().all(|w| n.to_lowercase().contains(w))).collect();
            ScrollArea::vertical().id_salt("rim-names").auto_shrink(false).show_rows(ui, 20.0, names.len(), |ui, rows| {
                for name in &names[rows] {
                    ui.label(RichText::new(*name).size(12.0).color(theme::palette(ui).secondary));
                }
            });
            return;
        }
        let shown: Vec<Info> = if older { &self.older } else { &self.library }.iter().filter(fits).cloned().collect();
        let mut action = None;
        let game = shared.settings.game_paths.get(if older { "FH5" } else { "FH6" }).map(PathBuf::from);
        ScrollArea::vertical().id_salt("rims").auto_shrink(false).show_rows(ui, 48.0, shown.len(), |ui, rows| {
            for info in &shown[rows] {
                ui.horizontal(|ui| {
                    let (rect, response) = ui.allocate_exact_size(vec2(48.0, 48.0), egui::Sense::click());
                    if let Some(picture) = self.pictures.get(ui.ctx(), game.as_ref(), info) {
                        let size = picture.resolution_vec2() * (46.0 / picture.resolution_vec2().max_elem());
                        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                        ui.painter().image(picture.id(), Rect::from_center_size(rect.center(), size), uv, Color32::WHITE);
                    }
                    if response.on_hover_text("Show this rim in 3D").clicked() {
                        action = Some((info.clone(), Pick::Show));
                    }
                    let target = self.wheels.get(self.active).and_then(|w| w.target.as_ref()).is_some_and(|t| t.info == *info);
                    if ui.selectable_label(target, &info.name).on_hover_text(if self.wheels.is_empty() || older { "Show this rim in 3D" } else { "Replace this rim" }).clicked() {
                        action = Some((info.clone(), if self.wheels.is_empty() || older { Pick::Show } else { Pick::Target }));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::sized_button(ui, icon::PENCIL_SIMPLE, "", Kind::Ghost, vec2(24.0, 22.0)).on_hover_text(if older { "Bring this rim to Forza Horizon 6" } else { "Edit this rim" }).clicked() {
                            action = Some((info.clone(), Pick::Edit));
                        }
                        if theme::sized_button(ui, icon::EYE, "", Kind::Ghost, vec2(24.0, 22.0)).on_hover_text("Show this rim in 3D").clicked() {
                            action = Some((info.clone(), Pick::Show));
                        }
                    });
                });
            }
        });
        match action {
            Some((info, Pick::Edit)) => self.edit_stock(shared, &info),
            Some((info, Pick::Target)) => self.set_target(shared, &info),
            Some((info, Pick::Show)) => self.view(&ui.ctx().clone(), shared, info.name, info.path),
            None => {}
        }
    }

    // ------------------------------------------------------------ right

    fn settings(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.horizontal_wrapped(|ui| {
            for (tab, name) in [
                (Tab::Fit, "Fit"),
                (Tab::Zones, "Zones"),
                (Tab::Finish, "Finish"),
                (Tab::Logo, "Logo"),
                (Tab::Engraving, "Engraving"),
                (Tab::Shadows, "Shadows"),
                (Tab::Output, "Output"),
            ] {
                if ui.selectable_label(self.tab == tab, name).clicked() {
                    self.tab = tab;
                }
            }
        });
        theme::line(ui);
        let (tab, scenes) = (self.tab, self.tab == Tab::Output);
        ScrollArea::vertical().id_salt("wheel-settings").auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().slider_width = (ui.available_width() - 70.0).max(80.0);
            let Some(wheel) = self.wheels.get_mut(self.active) else { return };
            let changed = match tab {
                Tab::Fit => fit_settings(ui, wheel),
                Tab::Zones => zone_settings(ui, wheel),
                Tab::Finish => finish_settings(ui, wheel, shared),
                Tab::Logo => decal_settings(ui, &mut wheel.settings.logo, true, shared),
                Tab::Engraving => decal_settings(ui, &mut wheel.settings.engraving, false, shared),
                Tab::Shadows => shadow_settings(ui, wheel, shared),
                Tab::Output => false,
            };
            if changed {
                wheel.result = None;
                self.outdated = true;
            }
            if scenes {
                self.output(ui, shared);
            }
        });
    }

    fn output(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let Some(wheel) = self.wheels.get_mut(self.active) else { return };
        ui.label(strong("Levels of detail", 13.0));
        ui.horizontal(|ui| {
            for (i, on) in wheel.settings.lods.iter_mut().enumerate() {
                ui.checkbox(on, format!("LOD{i}"));
            }
        });
        ui.checkbox(&mut wheel.settings.motion_blur, "Copy the motion blur discs of the stock rim");
        theme::line(ui);
        let target = wheel.target.as_ref().map(|t| t.info.name.clone());
        let broken = wheel.analysis.as_ref().is_none_or(|a| a.advice.iter().any(|(l, _)| *l == Level::Error));
        let result = wheel.result.clone();
        if let Some(conversion) = &self.converting {
            let progress = conversion.progress.lock().map_or(0.0, |p| *p);
            ui.add(egui::ProgressBar::new(progress).show_percentage());
            if theme::button(ui, icon::X, "Cancel", Kind::Standard).clicked() {
                conversion.cancel.store(true, Ordering::Relaxed);
            }
            return;
        }
        let mut output = None;
        ui.add_enabled_ui(target.is_some() && !broken, |ui| {
            let size = vec2(ui.available_width(), 34.0);
            if theme::sized_button(ui, icon::PLAY, "Convert", Kind::Accent, size).clicked()
                && let Some(name) = &target
            {
                output = kit::pick_save(&format!("{name}.zip"), "Rim", "zip");
            }
        });
        if target.is_none() {
            caption(ui, "Pick the stock rim this wheel replaces first.", 12.0);
        }
        if let Some(output) = output {
            self.convert(ui.ctx(), output);
            return;
        }
        let backups = Backups(folder().join("Backups"));
        if let (Some(rim), Some(wheels)) = (&target, self.library_folder.clone()) {
            ui.add_enabled_ui(result.is_some(), |ui| {
                if theme::button(ui, icon::DOWNLOAD_SIMPLE, "Install into the game", Kind::Standard).clicked()
                    && let Some((zip, _)) = &result
                {
                    match backups.install(&wheels, rim, zip) {
                        Ok(()) => shared.status = format!("{rim} is installed. The stock rim was backed up."),
                        Err(e) => shared.error(e.to_string()),
                    }
                }
            });
            ui.add_enabled_ui(backups.can_undo(rim), |ui| {
                if theme::button(ui, icon::ARROW_COUNTER_CLOCKWISE, "Undo installation", Kind::Standard).clicked() {
                    match backups.undo(&wheels, rim) {
                        Ok(what) => shared.status = format!("{rim}: {what} is back."),
                        Err(e) => shared.error(e.to_string()),
                    }
                }
            });
            let game = shared.settings.game_paths.get("FH6").map(PathBuf::from).unwrap_or_default();
            let sheets = library::menu_sheets(&game);
            theme::line(ui);
            ui.label(strong("Picture in the menu", 13.0));
            let mut picture = None;
            ui.add_enabled_ui(!sheets.is_empty(), |ui| {
                ui.horizontal_wrapped(|ui| {
                    if theme::button(ui, icon::CAMERA, "From the preview", Kind::Standard).clicked() {
                        picture = Some(self.stage.snapshot(400));
                    }
                    if theme::button(ui, icon::IMAGE, "From a file", Kind::Standard).clicked()
                        && let Some(path) = kit::pick("Pictures", PICTURES)
                    {
                        picture = Some(read_picture(&path));
                    }
                });
            });
            if sheets.is_empty() {
                caption(ui, "Upgrade_Parts.zip was not found in the game folder.", 11.0);
            }
            if let Some(picture) = picture {
                match picture.and_then(|p| set_menu_picture(&sheets, rim, p)) {
                    Ok(()) => {
                        self.pictures.forget();
                        shared.status = format!("The menu picture of {rim} was changed.");
                    }
                    Err(e) => shared.error(e),
                }
            }
        }
        if theme::button(ui, icon::TEXT_AA, "Compose a menu picture", Kind::Standard).on_hover_text("The rim with your own text and background").clicked() {
            match self.stage.snapshot(512) {
                Ok(picture) => self.composer = Some(Composer::new(picture)),
                Err(e) => shared.error(e),
            }
        }
        if !self.history.is_empty() {
            theme::line(ui);
            ui.label(strong("My conversions", 13.0));
            for entry in self.history.iter().take(12) {
                let there = entry.zip.exists();
                let text = format!("{} replaces {}", entry.source, entry.target);
                let detail = if there { format!("{} vertices", entry.vertices) } else { "The file no longer exists".into() };
                if kit::list_row(ui, false, &text, &detail).on_hover_text(entry.zip.display().to_string()).clicked() && there {
                    (shared.platform.reveal)(&entry.zip);
                }
            }
        }
    }
}

fn set_menu_picture(sheets: &[(PathBuf, u32)], rim: &str, p: Image) -> Result<(), String> {
    let whole = image::RgbaImage::from_raw(p.width, p.height, p.rgba).ok_or("The picture is damaged")?;
    sheets.iter().try_for_each(|(sheet, size)| {
        let scaled = image::imageops::resize(&whole, *size, *size, image::imageops::FilterType::Triangle);
        store::backup(sheet)?;
        let picture = Image { width: *size, height: *size, rgba: scaled.into_raw() };
        library::set_menu_picture(sheet, rim, &picture).map_err(|e| e.to_string())
    })
}

fn show_wheel(stage: &mut Stage, wheel: &Wheel, analysis: &Analysis, frame: bool) {
    // A lip of 18 inches stands on the ground.
    const LIP: f32 = 0.23;
    let scale = LIP / fit::STOCK_LIP;
    let width = (analysis.fit.width_to_diameter * 2.0 * LIP).clamp(0.05, 0.6);
    let lift = analysis.fit.max_radius * scale;
    let mut pictures = Vec::new();
    for (decal, zone) in [(&wheel.settings.logo, LOGO), (&wheel.settings.engraving, ENGRAVING)] {
        if let Some(p) = &decal.picture {
            pictures.push((format!("{DECAL}{zone}"), Image { width: p.width, height: p.height, rgba: p.rgba.clone() }));
        }
    }
    let objects = analysis.parts.iter().map(|part| {
        let count = part.positions.len();
        let place = |p: &Vec3| Vec3::new(p.x * width, p.y * scale + lift, p.z * scale);
        let positions: Vec<Vec3> = part.positions.iter().map(place).collect();
        let smooth = || forzacreator_formats::geometry::smooth_normals(&positions, &part.indices, forzacreator_formats::geometry::CREASE_ANGLE);
        let normals = match &part.normals {
            Some(n) if n.len() == count => n.iter().map(|n| Vec3::new(n.x / width, n.y / scale, n.z / scale).normalize_or(Vec3::X)).collect(),
            _ => smooth(),
        };
        let finish = if is_paintable(&part.zone) { wheel.settings.body } else { wheel.settings.hardware };
        let material = if is_patch(&part.zone) {
            format!("{DECAL}{}", part.zone)
        } else {
            match finish {
                Finish::Chrome => "chrome",
                Finish::Steel => "rim steel",
                Finish::Black => "black",
                Finish::Paint => "carpaint",
                Finish::Stock if is_paintable(&part.zone) => "carpaint",
                Finish::Stock => "chrome",
            }
            .into()
        };
        let uvs = part.uvs.iter().filter(|uv| uv.len() == count).cloned().collect();
        Geometry { name: part.name.clone(), material, positions, normals, uvs, indices: part.indices.clone(), ..Geometry::default() }
    });
    stage.set(objects.collect(), pictures, frame);
}

// ---------------------------------------------------------------- settings; true when the preview has to change

fn fit_settings(ui: &mut Ui, wheel: &mut Wheel) -> bool {
    let before = (wheel.axis, wheel.flip, wheel.split, wheel.settings.keep_uvs);
    ui.label(strong("Spin axis", 13.0));
    ui.add_enabled_ui(wheel.path.is_some(), |ui| {
        ui.horizontal_wrapped(|ui| {
            for (axis, name) in [(Axis::Auto, "Find automatically"), (Axis::X, "X axis"), (Axis::Y, "Y axis"), (Axis::Z, "Z axis")] {
                ui.radio_value(&mut wheel.axis, axis, name);
            }
        });
        ui.checkbox(&mut wheel.flip, "Flip face").on_hover_text("Turns the rim around when the inside looks outward");
        ui.add_enabled(wheel.source.len() == 1, egui::Checkbox::new(&mut wheel.split, "Auto-split"))
            .on_hover_text("Separates one mesh into lugs, center cap, lip and spokes");
    });
    ui.checkbox(&mut wheel.settings.keep_uvs, "Keep the UV map of the model")
        .on_hover_text("Off: the projection of the stock rims, which suits patterns and flakes");
    if let Some(analysis) = &wheel.analysis {
        theme::line(ui);
        let vertices: usize = analysis.parts.iter().map(|p| p.positions.len()).sum();
        let lip = analysis.fit.source_lip * 2.0;
        ui.label(format!("{vertices} vertices, {} parts, lip {lip:.3} across in your model", analysis.parts.len()));
        for (level, text) in &analysis.advice {
            let (symbol, color) = match level {
                Level::Error => (icon::X_CIRCLE, palette(ui).critical),
                Level::Warning => (icon::WARNING, Color32::from_rgb(0xFF, 0xC1, 0x4D)),
                Level::Info => (icon::INFO, palette(ui).secondary),
            };
            ui.horizontal_top(|ui| {
                ui.label(RichText::new(symbol).color(color));
                ui.add(egui::Label::new(RichText::new(text).size(12.0)).wrap());
            });
        }
    }
    before != (wheel.axis, wheel.flip, wheel.split, wheel.settings.keep_uvs)
}

fn zone_settings(ui: &mut Ui, wheel: &mut Wheel) -> bool {
    let mut changed = false;
    caption(ui, "The first five zones take the paint of the player. Name parts like the zones in your 3D program and they are found.", 12.0);
    let split = wheel.split && wheel.source.len() == 1;
    if split {
        // Once the user changes a zone, the found pieces become the parts.
        if let Some(analysis) = &wheel.analysis {
            ui.label(format!("{} pieces were found.", analysis.fit.parts.len()));
            if theme::button(ui, icon::PENCIL_SIMPLE, "Edit the pieces", Kind::Standard).clicked() {
                let pieces = analysis.fit.parts.clone();
                (wheel.source, wheel.split, wheel.path) = (pieces, false, None);
                return true;
            }
        }
        return false;
    }
    for (i, part) in wheel.source.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 136.0).max(60.0);
            let triangles = part.indices.len() / 3;
            ui.add_sized([width, 22.0], egui::Label::new(&part.name).truncate()).on_hover_text(format!("{}, {triangles} triangles", part.name));
            let name = ZONES.iter().find(|z| z.0 == part.zone).map_or(part.zone.as_str(), |z| z.1);
            egui::ComboBox::from_id_salt(("zone", i)).width(120.0).selected_text(name).show_ui(ui, |ui| {
                for (k, (zone, name)) in ZONES.iter().enumerate() {
                    if k == PAINTABLE {
                        ui.separator();
                    }
                    changed |= ui.selectable_value(&mut part.zone, (*zone).to_owned(), *name).changed();
                }
            });
        });
    }
    changed
}

fn finish_settings(ui: &mut Ui, wheel: &mut Wheel, shared: &mut Shared) -> bool {
    let mut changed = false;
    for (title, id, value) in [("Paintable zones", "body", &mut wheel.settings.body), ("Hardware", "hardware", &mut wheel.settings.hardware)] {
        ui.label(strong(title, 13.0));
        let (_, name, text) = *FINISHES.iter().find(|f| f.0 == *value).unwrap_or(&FINISHES[0]);
        egui::ComboBox::from_id_salt(id).width(ui.available_width()).selected_text(name).show_ui(ui, |ui| {
            for (finish, name, _) in FINISHES {
                changed |= ui.selectable_value(value, finish, name).changed();
            }
        });
        caption(ui, text, 11.0);
    }
    theme::line(ui);
    ui.label(strong("Materials from files", 13.0));
    caption(ui, "A material .json, as the Material Extractor writes it, replaces the material of one zone.", 11.0);
    let mut used: Vec<String> = wheel.source.iter().map(|p| p.zone.clone()).collect();
    used.sort();
    used.dedup();
    for zone in used {
        ui.horizontal(|ui| {
            let name = ZONES.iter().find(|z| z.0 == zone).map_or("", |z| z.1);
            ui.label(name);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if wheel.settings.materials.contains_key(&zone) {
                    if theme::button(ui, icon::X, "Remove", Kind::Ghost).clicked() {
                        wheel.settings.materials.remove(&zone);
                        changed = true;
                    }
                } else if theme::button(ui, icon::FILE_PLUS, "Choose", Kind::Ghost).clicked()
                    && let Some(path) = kit::pick("Material", &["json"])
                {
                    let read = std::fs::read_to_string(&path).map_err(|e| e.to_string());
                    match read.and_then(|t| materials::read(&t).map_err(|e| e.to_string())) {
                        Ok(list) => match list.into_values().next() {
                            Some(material) => {
                                wheel.settings.materials.insert(zone.clone(), material);
                                changed = true;
                            }
                            None => shared.error("The file contains no material."),
                        },
                        Err(e) => shared.error(e),
                    }
                }
            });
        });
    }
    changed
}

fn slider(ui: &mut Ui, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>) -> bool {
    ui.label(RichText::new(label).size(12.0));
    ui.add(egui::Slider::new(value, range).max_decimals(2)).changed()
}

fn decal_settings(ui: &mut Ui, decal: &mut Decal, logo: bool, shared: &mut Shared) -> bool {
    let mut changed = false;
    let text = if logo {
        "A picture in full color that lies on the rim like a sticker. The part under it still takes paint."
    } else {
        "A picture cut into the metal. Its transparency, or its brightness, is the depth."
    };
    caption(ui, text, 12.0);
    ui.horizontal(|ui| {
        if theme::button(ui, icon::IMAGE, "Choose a picture", Kind::Standard).clicked()
            && let Some(path) = kit::pick("Pictures", PICTURES)
        {
            match read_picture(&path) {
                Ok(picture) => {
                    (decal.picture, decal.name) = (Some(Arc::new(picture)), kit::file_name(&path));
                    changed = true;
                }
                Err(e) => shared.error(e),
            }
        }
        if decal.picture.is_some() && theme::button(ui, icon::X, "Remove", Kind::Ghost).clicked() {
            decal.picture = None;
            changed = true;
        }
    });
    let Some(picture) = &decal.picture else { return changed };
    ui.label(format!("{}, {} x {}", decal.name, picture.width, picture.height));
    if logo && !picture.rgba.as_chunks::<4>().0.iter().any(|p| p[3] < 250) {
        caption(ui, "The picture has no transparent area, so its whole rectangle is visible.", 11.0);
    }
    changed |= slider(ui, "Right / left", &mut decal.center.x, -1.0..=1.0);
    changed |= slider(ui, "Up / down", &mut decal.center.y, -1.0..=1.0);
    changed |= slider(ui, "Size", &mut decal.size, 0.02..=2.0);
    changed |= slider(ui, "Rotation (°)", &mut decal.rotation, -180.0..=180.0);
    changed |= slider(ui, "Gap to the surface (mm)", &mut decal.gap_mm, 0.05..=2.0);
    ui.label(RichText::new("On zone").size(12.0));
    let name = ZONES.iter().find(|z| z.0 == decal.zone).map_or("Best surface", |z| z.1);
    egui::ComboBox::from_id_salt("decal-zone").selected_text(name).show_ui(ui, |ui| {
        changed |= ui.selectable_value(&mut decal.zone, String::new(), "Best surface").changed();
        for (zone, name) in ZONES {
            changed |= ui.selectable_value(&mut decal.zone, zone.to_owned(), name).changed();
        }
    });
    if logo {
        ui.label(RichText::new("Surface of the sticker").size(12.0));
        ui.horizontal_wrapped(|ui| {
            for (relief, name) in [(Relief::None, "Flat"), (Relief::RaisedEdge, "Raised edge"), (Relief::Bubbles, "Bubbles")] {
                changed |= ui.radio_value(&mut decal.relief, relief, name).changed();
            }
        });
        changed |= slider(ui, "Gloss", &mut decal.gloss, 0.0..=1.0);
        changed |= slider(ui, "Brightness", &mut decal.light, 0.0..=1.5);
    }
    changed
}

fn shadow_settings(ui: &mut Ui, wheel: &mut Wheel, shared: &mut Shared) -> bool {
    caption(ui, "Soft shadows in the corners of the spokes, as the stock rims have them (ambient occlusion).", 12.0);
    let s = &mut wheel.settings;
    for (samples, name) in [(None, "None"), (Some(24), "Fast"), (Some(48), "Normal"), (Some(128), "High")] {
        ui.radio_value(&mut s.ao_samples, samples, name);
    }
    theme::line(ui);
    ui.label(strong("Own shadow picture", 13.0));
    if s.own_ao.is_some() {
        ui.label("Your picture is used.");
        if theme::button(ui, icon::X, "Remove", Kind::Standard).clicked() {
            s.own_ao = None;
        }
    } else if theme::button(ui, icon::IMAGE, "Choose a picture", Kind::Standard)
        .on_hover_text("Front of the rim in the left half, back in the right half")
        .clicked()
        && let Some(path) = kit::pick("Pictures", PICTURES)
    {
        match image::open(&path) {
            Ok(picture) => {
                let size = ao::SIZE as u32;
                let grey = image::imageops::resize(&picture.into_luma8(), size, size, image::imageops::FilterType::Triangle);
                s.own_ao = Some(Arc::new(grey.into_raw()));
            }
            Err(e) => shared.error(e.to_string()),
        }
    }
    false
}

impl ToolPage for WheelPage {
    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        self.find_library(shared);
        self.finish_conversion(shared);
        self.refresh(&ui.ctx().clone(), shared);
        self.receive_view(shared);
        self.compose(&ui.ctx().clone(), shared);
        self.change_rim(&ui.ctx().clone(), shared);
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            theme::page_header(ui, "Wheel Maker", "Turn a wheel model into a replacement for a stock Forza Horizon 6 rim.", |ui| {
                let keys = kit::file_keys(ui);
                if theme::button(ui, icon::PLUS, "Add Wheel", Kind::Ghost).on_hover_text("OBJ, FBX or GLB").clicked() || keys.open {
                    for path in kit::pick_many("Wheel models", &["obj", "fbx", "glb"]) {
                        self.load(shared, path);
                    }
                }
                let hint = "A rim of the game, a wheel modelbin or a car: shown in 3D as it is";
                if theme::button(ui, icon::EYE, "View Rim", Kind::Ghost).on_hover_text(hint).clicked()
                    && let Some(path) = kit::pick("Rims and cars", &["modelbin", "zip"])
                {
                    self.view(&ui.ctx().clone(), shared, path.file_stem().unwrap_or_default().to_string_lossy().into_owned(), path);
                }
                if theme::button(ui, icon::SWAP, "Change Rim of a ZIP", Kind::Ghost).on_hover_text("A finished rim package gets another stock rim to replace").clicked()
                    && let Some(path) = kit::pick("Finished rim", &["zip"])
                {
                    self.moving = Some((path, String::new()));
                }
                let idle = self.converting.is_none() && self.viewing.is_none();
                let wheel = self.wheels.get(self.active);
                let path = wheel.and_then(|w| w.path.clone());
                let some = wheel.is_some();
                if kit::command(ui, icon::ARROWS_CLOCKWISE, "Reload Model", "Read the file again and keep all settings", idle && path.is_some())
                    && let Some(path) = path
                {
                    match rim::load(&path) {
                        Ok(mut source) => {
                            let wheel = &mut self.wheels[self.active];
                            // Parts with the same name keep their zone.
                            for part in &mut source {
                                if let Some(old) = wheel.source.iter().find(|o| o.name == part.name) {
                                    part.zone.clone_from(&old.zone);
                                }
                            }
                            (wheel.source, wheel.result, self.outdated) = (source, None, true);
                        }
                        Err(e) => shared.error(e.to_string()),
                    }
                }
                if kit::command(ui, icon::X, "Remove", "Take this wheel off the list", idle && some) {
                    self.wheels.remove(self.active);
                    self.active = self.active.min(self.wheels.len().saturating_sub(1));
                    (self.outdated, self.frame) = (true, true);
                    if self.wheels.is_empty() {
                        self.stage.clear();
                    }
                }
                if !self.wheels.is_empty() || self.viewing.is_some() {
                    theme::separator(ui);
                    let scene = self.stage.options.scene;
                    egui::ComboBox::from_id_salt("wheel-scene").selected_text(scene).show_ui(ui, |ui| {
                        for (i, s) in SCENES.iter().enumerate() {
                            if ui.selectable_label(scene == s.0, s.0).clicked() {
                                self.stage.options.choose_scene(i);
                            }
                        }
                    });
                    theme::flyout(ui, icon::SUN, "Light and weather", 28.0, |ui| {
                        let o = &mut self.stage.options;
                        ui.horizontal(|ui| {
                            let mut paint = o.paint.map(|c| (c * 255.0).round() as u8);
                            if ui.color_edit_button_srgb(&mut paint).changed() {
                                o.paint = paint.map(|c| f32::from(c) / 255.0);
                            }
                            ui.label("Paint");
                        });
                        ui.checkbox(&mut o.wireframe, "Wireframe");
                        slider(ui, "Reflection of the ground", &mut o.reflection, 0.0..=1.0);
                        slider(ui, "Light strength", &mut o.surroundings.sun_strength, 0.0..=5.0);
                        slider(ui, "Light Horizontal (°)", &mut o.light[0], 0.0..=360.0);
                        slider(ui, "Light Vertical (°)", &mut o.light[1], 5.0..=90.0);
                        for (name, value) in ["Fog", "Rain", "Falling snow"].iter().zip(&mut o.weather) {
                            slider(ui, name, value, 0.0..=1.0);
                        }
                    });
                    if theme::button(ui, icon::EYE, "Front", Kind::Ghost).clicked() {
                        self.stage.look_from(Vec3::NEG_X);
                    }
                }
            });
            let area = ui.available_rect_before_wrap();
            let (left, right) = (area.left() + 230.0, area.right() - 300.0);
            let sides = [
                Rect::from_min_max(area.min, pos2(left, area.bottom())),
                Rect::from_min_max(pos2(right, area.top()), area.max),
            ];
            for (i, rect) in sides.into_iter().enumerate() {
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect).id_salt(("wheel-side", i)), |ui| {
                    kit::panel(ui, |ui| {
                        ui.set_height(ui.available_height());
                        match i {
                            0 => self.list(ui, shared),
                            _ if self.viewing.is_some() => self.view_settings(ui, shared),
                            _ => self.settings(ui, shared),
                        }
                    });
                });
            }
            let middle = Rect::from_min_max(pos2(left + 10.0, area.top()), pos2(right - 10.0, area.bottom()));
            if self.opening.is_some() {
                ui.put(Rect::from_center_size(middle.center(), vec2(30.0, 30.0)), egui::Spinner::new().size(26.0));
            } else if self.wheels.is_empty() && self.viewing.is_none() {
                let hint = "The rim is sized, centred and turned automatically, whatever its size in your 3D program.";
                theme::empty_state(ui, middle, icon::TIRE, "No wheel open", "Drop a wheel model (OBJ, FBX or GLB) here, or a rim or car of the game to see it in 3D", hint);
            } else {
                self.stage.show(ui, middle, shared.gpu.as_ref());
                if self.analyzing.is_some() {
                    ui.put(Rect::from_center_size(middle.center(), vec2(30.0, 30.0)), egui::Spinner::new().size(26.0));
                }
            }
        });
    }

    fn open(&mut self, ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        self.find_library(shared);
        let ends = |e: &str| path.extension().is_some_and(|x| x.eq_ignore_ascii_case(e));
        if path.is_dir() || ends("modelbin") || ends("zip") {
            let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            return self.view(ctx, shared, name, path);
        }
        self.load(shared, path);
    }
}
