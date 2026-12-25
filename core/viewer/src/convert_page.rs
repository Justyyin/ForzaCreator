//! Conversion Tool: cars and single files from one game to another.

use crate::{
    app::Shared,
    cli::target_path,
    data::Page,
    kit::{self, Job, ToolPage, command},
    materials_page::game_combo,
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    assets::{self, Fitter, Index},
    builder::Game,
    bundle::OwnedBundle,
    carbin::Scene,
    convert::{self, TARGETS},
    texture::Texture,
    zip::Archive,
    zip_write,
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Clone, Copy, PartialEq)]
enum State {
    Done,
    Copied,
    Warning,
    Failed,
}

#[derive(Clone)]
struct Line {
    state: State,
    name: String,
    detail: String,
}

/// Changes to the car itself, together with the conversion.
#[derive(Clone, Default)]
struct Edits {
    on: bool,
    ordinal: u32,
    name: String,
}

pub struct ConvertPage {
    files: Vec<PathBuf>,
    target: Game,
    as_zip: bool,
    edits: Edits,
    copy: bool,
    fit: bool,
    log: Arc<Mutex<Vec<Line>>>,
    stop: Arc<AtomicBool>,
    job: Option<Job<Result<PathBuf, String>>>,
    result: Option<PathBuf>,
    details: Vec<String>,
    message: String,
}

impl Default for ConvertPage {
    fn default() -> Self {
        Self {
            files: Vec::new(),
            target: Game::Fh6,
            as_zip: false,
            edits: Edits::default(),
            copy: false,
            fit: false,
            log: Arc::default(),
            stop: Arc::default(),
            job: None,
            result: None,
            details: Vec::new(),
            message: String::new(),
        }
    }
}

/// Position in `carbin::GAMES`.
fn scene_game(game: Game) -> usize {
    match game {
        Game::Fh6 => 6,
        Game::Fh5 => 5,
        Game::Fh4 | Game::Fh3 => 4,
        Game::Fm2023 => 2,
        _ => 5,
    }
}

/// Short text about a file for the left side.
fn describe(name: &str, data: &[u8]) -> Result<String, String> {
    let lower = name.to_lowercase();
    if lower.ends_with(".carbin") {
        let s = Scene::parse(data).map_err(|e| e.to_string())?;
        let game = forzacreator_formats::carbin::GAMES[s.game()].0;
        return Ok(format!("Carbin: {game}, {} models, {} parts, {} upgrade parts", s.models().count(), s.parts.len(), s.upgradable.len()));
    }
    let bundle = OwnedBundle::parse(data).map_err(|e| e.to_string())?;
    let game = convert::detect(&bundle).map_or("unknown game", Game::title);
    let count = |tag: u32| bundle.blobs.iter().filter(|b| b.tag == tag).count();
    use forzacreator_formats::bundle::tag;
    Ok(format!("Modelbin: {game}, {} meshes, {} materials", count(tag::MESH), count(tag::MATERIAL_INSTANCE)))
}

/// Replaces the car's name in a path, wherever it stands as a whole folder or file name part.
fn rename(path: &str, old: &str, new: &str) -> String {
    if old.is_empty() || old.eq_ignore_ascii_case(new) {
        return path.to_owned();
    }
    let (lower, old) = (path.to_lowercase(), old.to_lowercase());
    if lower.len() != path.len() {
        return path.to_owned();
    }
    let (mut out, mut at) = (String::new(), 0);
    while let Some(found) = lower[at..].find(&old) {
        out += &path[at..at + found];
        out += new;
        at += found + old.len();
    }
    out + &path[at..]
}

fn edit_scene(scene: &mut Scene, edits: &Edits) {
    let (old, number) = (scene.media_name.clone(), scene.ordinal);
    let new = if edits.name.trim().is_empty() { old.clone() } else { edits.name.trim().to_owned() };
    scene.skeleton_path = rename(&scene.skeleton_path, &old, &new);
    scene.for_each_model(|m| {
        m.path = rename(&m.path, &old, &new);
        m.ao_path = rename(&m.ao_path, &old, &new);
        m.ao_maps.iter_mut().for_each(|a| a.path = rename(&a.path, &old, &new));
    });
    let swap = |id: &mut i32| {
        if *id == number as i32 {
            *id = edits.ordinal as i32;
        }
    };
    for part in &mut scene.upgradable {
        for u in &mut part.upgrades {
            swap(&mut u.id);
            swap(&mut u.car_body_id);
        }
        part.models.iter_mut().flat_map(|m| &mut m.upgrade_ids).for_each(swap);
    }
    (scene.media_name, scene.ordinal) = (new, edits.ordinal);
}

/// Help from the installed games for a conversion
#[derive(Clone, Default)]
struct Help {
    copy: bool,
    fit: bool,
    /// Games that are set up
    games: Vec<(Game, PathBuf)>,
}

/// The name of the car and its game, from the first files that tell it
fn peek(files: &[PathBuf]) -> (Option<String>, Option<Game>) {
    let (mut name, mut game) = (None, None);
    let mut look = |file: &str, data: &dyn Fn() -> Option<Vec<u8>>| {
        let lower = file.to_lowercase();
        if name.is_none() && lower.ends_with(".carbin") {
            name = data().and_then(|d| Scene::parse(&d).ok()).map(|s| s.media_name);
        } else if game.is_none() && lower.ends_with(".modelbin") {
            game = data().and_then(|d| OwnedBundle::parse(&d).ok()).and_then(|b| convert::detect(&b));
        }
    };
    for file in files {
        if kit::has_extension(file, "zip") {
            let Ok(archive) = Archive::open(file) else { continue };
            archive.entries.iter().for_each(|e| look(&e.name, &|| archive.extract(e).ok()));
        } else if let Ok(list) = zip_write::collect(std::slice::from_ref(file)) {
            list.iter().for_each(|(path, name)| look(name, &|| std::fs::read(path).ok()));
        }
    }
    (name, game)
}

/// The list of a game's files; made and kept if there is none yet.
fn index(game: Game, root: &Path, log: &Mutex<Vec<Line>>, stop: &AtomicBool) -> Result<Index, String> {
    let file = crate::store::list_file(game.id());
    if let Ok(index) = Index::load(&file, root) {
        return Ok(index);
    }
    let detail = "This is only needed once".to_owned();
    log.lock().expect("log").push(Line { state: State::Copied, name: format!("Listing the files of {}", game.title()), detail });
    let index = Index::build(root, &mut |_| !stop.load(Ordering::Relaxed)).map_err(|e| e.0)?;
    let _ = index.save(&file);
    Ok(index)
}

fn fitter(files: &[PathBuf], target: Game, edits: &Edits, help: &Help, log: &Mutex<Vec<Line>>, stop: &AtomicBool) -> Result<Fitter, String> {
    let Some((_, root)) = help.games.iter().find(|g| g.0 == target) else {
        return Err(format!("Set the folder of {} in the Game Setup first, or switch off \"Path Conversion\" and \"Advanced VLay blob patch\"", target.title()));
    };
    let (old, source) = peek(files);
    let stem = || files[0].file_stem().map_or("car".into(), |s| s.to_string_lossy().into_owned());
    let old = old.filter(|n| !n.is_empty()).unwrap_or_else(stem);
    let index_of_target = index(target, root, log, stop)?;
    let mut sources = Vec::new();
    if help.copy {
        // The game the car comes from first
        let mut others: Vec<_> = help.games.iter().filter(|g| g.0 != target).collect();
        others.sort_by_key(|g| Some(g.0) != source);
        for (game, root) in others {
            match index(*game, root, log, stop) {
                Ok(index) => sources.push(index),
                Err(detail) => log.lock().expect("log").push(Line { state: State::Warning, name: game.title().into(), detail }),
            }
        }
    }
    let new = Some(edits.name.trim()).filter(|n| edits.on && !n.is_empty()).map_or(old.clone(), str::to_owned);
    let mut fitter = Fitter::new(index_of_target, sources, new);
    fitter.old_car = old;
    Ok(fitter)
}

/// The new content of a file; files that are the same in all games come back unchanged.
fn convert_file(name: &str, data: Vec<u8>, target: Game, edits: &Edits, help: &Help, fitter: Option<&mut Fitter>) -> (Vec<u8>, State, String) {
    let lower = name.to_lowercase();
    let failed = |data: Vec<u8>, e: String| (data, State::Failed, format!("{e}. The original file was kept."));
    if lower.ends_with(".modelbin") {
        let mut bundle = match OwnedBundle::parse(&data) {
            Ok(bundle) => bundle,
            Err(e) => return failed(data, e.to_string()),
        };
        // Files with only a skeleton have nothing that depends on the game.
        if bundle.first(forzacreator_formats::bundle::tag::MESH).is_none() {
            return (data, State::Copied, "no meshes, copied".into());
        }
        let mut notes = Vec::new();
        let mut needed = convert::Requirements::new();
        if let Some(fitter) = fitter {
            if help.copy {
                match fitter.paths(&mut bundle) {
                    Ok(moved) => {
                        if moved.found + moved.copied > 0 {
                            notes.push(format!("{} files found under another path, {} copied", moved.found, moved.copied));
                        }
                        let short = assets::file_name;
                        notes.extend(moved.replaced.iter().map(|(old, new)| format!("Warning: {} was replaced by {}, because its shader does not exist in this game", short(old), short(new))));
                        notes.extend(moved.missing.iter().map(|m| format!("Warning: {m} was not found")));
                    }
                    Err(e) => notes.push(format!("Warning: the paths were not changed: {e}")),
                }
            }
            if help.fit {
                let (bits, unknown) = fitter.requirements(&bundle);
                needed = bits;
                notes.extend(unknown.iter().map(|m| format!("Warning: the shader of {} could not be read", assets::file_name(m))));
            }
        }
        let result = assets::fit_modelbin(&mut bundle, target, &needed).and_then(|mut log| {
            log.append(&mut notes);
            let new = bundle.write()?;
            forzacreator_formats::model::parse(&new)?;
            Ok((new, log))
        });
        return match result {
            Ok((new, log)) => {
                let warned = log.iter().any(|l| l.starts_with("Warning"));
                (new, if warned { State::Warning } else { State::Done }, log.join(". "))
            }
            Err(e) => failed(data, e.to_string()),
        };
    }
    if lower.ends_with(".carbin") {
        let result = Scene::parse(&data).and_then(|mut scene| {
            if scene.game() != scene_game(target) {
                scene.convert(scene_game(target));
            }
            if edits.on {
                edit_scene(&mut scene, edits);
            }
            let new = scene.write()?;
            let count = Scene::parse(&new)?.models().count();
            Ok((new, count))
        });
        return match result {
            Ok((new, count)) => (new, State::Done, format!("{count} models")),
            Err(e) => failed(data, e.to_string()),
        };
    }
    if lower.ends_with(".swatchbin")
        && let Err(e) = Texture::parse(&data)
    {
        return (data, State::Warning, format!("{e}. Copied without change."));
    }
    (data, State::Copied, "copied".into())
}

#[expect(clippy::too_many_arguments)]
fn work(
    files: &[PathBuf],
    target: Game,
    edits: &Edits,
    help: &Help,
    output: &Path,
    as_zip: bool,
    log: &Mutex<Vec<Line>>,
    stop: &AtomicBool,
) -> Result<PathBuf, String> {
    let staging = if as_zip { output.with_extension(format!("{}.parts", std::process::id())) } else { output.to_owned() };
    let mut fitter = if help.copy || help.fit { Some(fitter(files, target, edits, help, log, stop)?) } else { None };
    let mut one = |name: String, data: Result<Vec<u8>, String>| -> Result<(), String> {
        if stop.load(Ordering::Relaxed) {
            return Err("Cancelled. The files written so far are kept.".into());
        }
        let line = |state, detail| Line { state, name: name.clone(), detail };
        let data = match data {
            Ok(data) => data,
            Err(e) => {
                log.lock().expect("log").push(line(State::Failed, e));
                return Ok(());
            }
        };
        let (data, state, detail) = convert_file(&name, data, target, edits, help, fitter.as_mut());
        let path = target_path(&staging, &name)?;
        std::fs::create_dir_all(path.parent().unwrap_or(&staging)).map_err(|e| e.to_string())?;
        std::fs::write(&path, data).map_err(|e| format!("{}: {e}", path.display()))?;
        log.lock().expect("log").push(line(state, detail));
        Ok(())
    };
    let mut run = || -> Result<(), String> {
        for file in files {
            if kit::has_extension(file, "zip") {
                let archive = Archive::open(file).map_err(|e| e.to_string())?;
                for entry in &archive.entries {
                    one(entry.name.clone(), archive.extract(entry).map_err(|e| e.to_string()))?;
                }
                continue;
            }
            for (path, name) in zip_write::collect(std::slice::from_ref(file)).map_err(|e| e.to_string())? {
                // The chosen folder itself is not repeated in the result.
                let name = if file.is_dir() { name.split_once('/').map_or(name.clone(), |n| n.1.to_owned()) } else { name };
                one(name, std::fs::read(&path).map_err(|e| e.to_string()))?;
            }
        }
        Ok(())
    };
    let result = run().and_then(|()| {
        let Some(fitter) = &fitter else { return Ok(()) };
        for (name, data) in &fitter.files {
            let path = target_path(&staging, &format!("converted/{name}"))?;
            std::fs::create_dir_all(path.parent().unwrap_or(&staging)).map_err(|e| e.to_string())?;
            std::fs::write(&path, data).map_err(|e| format!("{}: {e}", path.display()))?;
            log.lock().expect("log").push(Line { state: State::Done, name: format!("converted/{name}"), detail: "copied from another game".into() });
        }
        Ok(())
    });
    if !as_zip {
        return result.map(|()| output.to_owned());
    }
    let result = result.and_then(|()| {
        let entries: Vec<PathBuf> =
            std::fs::read_dir(&staging).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).collect();
        let list = zip_write::collect(&entries).map_err(|e| e.to_string())?;
        zip_write::create(output, &list).map_err(|e| e.to_string())
    });
    // Only this folder was made here.
    let _ = std::fs::remove_dir_all(&staging);
    result.map(|_| output.to_owned())
}

impl ToolPage for ConvertPage {
    fn open(&mut self, _ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        if self.job.is_some() || self.files.contains(&path) {
            return;
        }
        let name = kit::file_name(&path);
        let text = if path.is_dir() {
            "Folder with a whole car".to_owned()
        } else if kit::has_extension(&path, "zip") {
            match Archive::open(&path) {
                Ok(a) => {
                    let scene = a.entries.iter().find(|e| e.name.to_lowercase().ends_with(".carbin"));
                    let scene = scene.and_then(|e| a.extract(e).ok()).and_then(|d| Scene::parse(&d).ok());
                    if let Some(s) = &scene {
                        (self.edits.ordinal, self.edits.name) = (s.ordinal, s.media_name.clone());
                    }
                    let game = scene.map_or("no carbin", |s| forzacreator_formats::carbin::GAMES[s.game()].0);
                    format!("{} files, {game}", a.entries.len())
                }
                Err(e) => e.to_string(),
            }
        } else {
            let data = std::fs::read(&path).map_err(|e| e.to_string());
            if let Some(s) = data.as_ref().ok().and_then(|d| Scene::parse(d).ok()).filter(|_| kit::has_extension(&path, "carbin")) {
                (self.edits.ordinal, self.edits.name) = (s.ordinal, s.media_name);
            }
            data.and_then(|d| describe(&name, &d)).unwrap_or_else(|e| e)
        };
        self.files.push(path);
        self.details.push(text);
        self.result = None;
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(result) = self.job.as_ref().and_then(Job::poll) {
            self.job = None;
            match result.and_then(|r| r) {
                Ok(path) => {
                    let log = self.log.lock().expect("log");
                    let failed = log.iter().filter(|l| l.state == State::Failed).count();
                    self.message = format!("{} files finished, {failed} failed", log.len());
                    shared.saved(&path);
                    self.result = Some(path);
                }
                Err(e) => shared.error(e),
            }
        }
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            self.commands(ui, shared);
            if self.files.is_empty() {
                let rect = ui.available_rect_before_wrap();
                let text = "Drag & drop a .modelbin, .carbin, car ZIP or car folder here, or use Open";
                theme::empty_state(ui, rect, icon::ARROWS_LEFT_RIGHT, "Nothing to convert yet", text, crate::pages::OPEN_HINT);
                return;
            }
            kit::columns(ui, &[1.0, 1.4], |ui, i| if i == 0 { self.settings(ui) } else { self.results(ui) });
        });
    }
}

impl ConvertPage {
    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let keys = kit::file_keys(ui);
        let text = "Convert car files (carbin and modelbin), or a whole car, from one game to another.";
        theme::page_header(ui, "Conversion Tool", text, |ui| {
            let idle = self.job.is_none();
            if command(ui, icon::FILE_ARROW_UP, "Open", "Choose the file or files to convert (Ctrl+O)", idle) || keys.open && idle {
                for path in kit::pick_many("Car files", &["modelbin", "carbin", "zip"]) {
                    shared.remember(&path, Page::Conversion);
                    self.open(&ui.ctx().clone(), shared, path);
                }
            }
            if command(ui, icon::FOLDER, "Open Folder", "Choose an unpacked car", idle)
                && let Some(path) = rfd::FileDialog::new().pick_folder()
            {
                self.open(&ui.ctx().clone(), shared, path);
            }
            let ready = idle && !self.files.is_empty();
            if command(ui, icon::PLAY, "Convert", "Convert the selected files to the chosen target game", ready) {
                self.start(ui.ctx(), shared);
            }
            if !idle && command(ui, icon::STOP, "Cancel", "Stop after the current file", true) {
                self.stop.store(true, Ordering::Relaxed);
            }
            if command(ui, icon::TRASH, "Clear", "Remove all files from the list", ready) {
                let target = self.target;
                *self = Self { target, ..Self::default() };
            }
            let viewable = self.result.as_ref().filter(|p| kit::has_extension(p, "zip")).cloned();
            if command(ui, icon::EYE, "Open in 3D Viewer", "Show the converted car", viewable.is_some())
                && let Some(path) = viewable
            {
                shared.open_in(Page::Viewer, path);
            }
            if !idle {
                ui.spinner();
            }
            kit::status(ui, "", &self.message);
        });
    }

    fn start(&mut self, ctx: &egui::Context, shared: &Shared) {
        let output = if self.as_zip {
            let stem = self.files[0].file_stem().map_or("car".into(), |s| s.to_string_lossy().into_owned());
            kit::pick_save(&format!("{stem}_{}.zip", self.target.id()), "ZIP Archive", "zip")
        } else {
            rfd::FileDialog::new().set_title("Folder for the converted files").pick_folder()
        };
        let Some(output) = output else { return };
        if self.files.iter().any(|f| *f == output || f.is_dir() && output.starts_with(f)) {
            self.message = "Choose another place: the original files would be overwritten.".into();
            return;
        }
        self.log.lock().expect("log").clear();
        self.stop.store(false, Ordering::Relaxed);
        self.message = "Converting…".into();
        let (files, target, edits, as_zip) = (self.files.clone(), self.target, self.edits.clone(), self.as_zip);
        let games = TARGETS.into_iter().filter_map(|g| {
            let path = shared.settings.game_paths.get(g.id()).filter(|p| !p.is_empty())?;
            Some((g, crate::store::check_game(g.id(), Path::new(path)).ok()?))
        });
        let help = Help { copy: self.copy, fit: self.fit, games: games.collect() };
        let (log, stop) = (self.log.clone(), self.stop.clone());
        self.job = Some(Job::start(ctx, move || work(&files, target, &edits, &help, &output, as_zip, &log, &stop)));
    }

    fn settings(&mut self, ui: &mut Ui) {
        ui.label(strong("Source Files", 16.0));
        let mut gone = None;
        ScrollArea::vertical().id_salt("files").max_height(ui.available_height() * 0.4).show(ui, |ui| {
            for (i, (path, text)) in self.files.iter().zip(&self.details).enumerate() {
                ui.horizontal(|ui| {
                    if theme::button(ui, icon::X, "", Kind::Ghost).on_hover_text("Remove from the list").clicked() {
                        gone = Some(i);
                    }
                    kit::list_row(ui, false, &kit::file_name(path), text).on_hover_text(path.display().to_string());
                });
            }
        });
        if let Some(i) = gone.filter(|_| self.job.is_none()) {
            self.files.remove(i);
            self.details.remove(i);
        }
        kit::heading(ui, "Conversion Target");
        kit::row(ui, 130.0, "Target Game", |ui| game_combo(ui, "convert-game", &mut self.target, &TARGETS));
        kit::row(ui, 130.0, "Batch Output Format", |ui| {
            ui.radio_value(&mut self.as_zip, false, "Output as folder");
            ui.radio_value(&mut self.as_zip, true, "Repack as Forza zip");
        });
        kit::heading(ui, "Carbin Edits");
        ui.checkbox(&mut self.edits.on, "Swap ordinal and names");
        ui.add_enabled_ui(self.edits.on, |ui| {
            kit::row(ui, 130.0, "Ordinal", |ui| kit::integer(ui, &mut self.edits.ordinal, 120.0));
            kit::row(ui, 130.0, "Scene name", |ui| {
                let width = ui.available_width();
                kit::text_field(ui, &mut self.edits.name, width, "e.g. NIS_Skyline_99")
            });
            theme::caption(ui, "IDs matching the original ordinal and paths containing the original name are updated too.", 12.0);
        });
        ui.add_space(6.0);
        kit::heading(ui, "Installed Games");
        ui.checkbox(&mut self.copy, "Path Conversion (copy missing game materials)");
        ui.checkbox(&mut self.fit, "Advanced VLay blob patch");
        let text = "Both need the folders from the Game Setup. The first looks up every material and texture in the target game and copies what is missing from your other games into the folder \"converted\" of the car. The second adds the vertex data the shaders of the target game read. Shaders cannot be converted: a material without its shader is replaced by the most similar one of the target game.";
        theme::caption(ui, text, 12.0);
    }

    fn results(&mut self, ui: &mut Ui) {
        ui.label(strong("Conversion Log", 16.0));
        let log = self.log.lock().expect("log");
        if log.is_empty() {
            ui.label("Conversion output will appear here");
            return;
        }
        let p = palette(ui);
        ScrollArea::vertical().auto_shrink(false).stick_to_bottom(true).show_rows(ui, 34.0, log.len(), |ui, rows| {
            for line in &log[rows] {
                ui.horizontal(|ui| {
                    ui.set_height(34.0);
                    let (symbol, color) = match line.state {
                        State::Done => (icon::CHECK_CIRCLE, p.success),
                        State::Copied => (icon::COPY, p.secondary),
                        State::Warning => (icon::WARNING, egui::Color32::from_rgb(0xFF, 0xB0, 0x20)),
                        State::Failed => (icon::X_CIRCLE, p.critical),
                    };
                    ui.label(RichText::new(symbol).size(16.0).color(color));
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.add(egui::Label::new(RichText::new(&line.name).size(12.0)).truncate());
                        ui.add(egui::Label::new(RichText::new(&line.detail).size(11.0).color(p.secondary)).truncate()).on_hover_text(&line.detail);
                    });
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_numbers_are_swapped() {
        assert_eq!(rename("Game:\\Media\\cars\\ABC_x\\abc_X.modelbin", "ABC_X", "NEW"), "Game:\\Media\\cars\\NEW\\NEW.modelbin");
        assert_eq!(rename("a", "", "b"), "a");
    }

    #[test]
    fn a_folder_is_converted_and_the_source_stays() {
        let base = std::env::temp_dir().join(format!("forzacreator-convert-{}", std::process::id()));
        let (source, output) = (base.join("car"), base.join("out"));
        std::fs::create_dir_all(source.join("scene")).unwrap();
        let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../formats/tests/data/");
        for (from, to) in [("scene_fh5.carbin", "car.carbin"), ("ref_fh5.modelbin", "scene/body.modelbin"), ("tex.dds", "a.dds")] {
            std::fs::copy(format!("{data}{from}"), source.join(to)).unwrap();
        }
        let edits = Edits { on: true, ordinal: 77, name: "NEW_Car".into() };
        let log = Mutex::default();
        work(std::slice::from_ref(&source), Game::Fh6, &edits, &Help::default(), &output, false, &log, &AtomicBool::new(false)).unwrap();
        assert!(log.lock().unwrap().iter().all(|l| l.state != State::Failed));
        let scene = Scene::parse(&std::fs::read(output.join("car.carbin")).unwrap()).unwrap();
        assert_eq!((scene.game(), scene.ordinal, scene.media_name.as_str()), (6, 77, "NEW_Car"));
        let model = OwnedBundle::parse(&std::fs::read(output.join("scene/body.modelbin")).unwrap()).unwrap();
        assert_eq!(convert::detect(&model), Some(Game::Fh6));
        let zip = base.join("car.zip");
        work(std::slice::from_ref(&source), Game::Fh6, &edits, &Help::default(), &zip, true, &log, &AtomicBool::new(false)).unwrap();
        assert_eq!(Archive::open(&zip).unwrap().entries.len(), 3);
        assert_eq!(std::fs::read_dir(&base).unwrap().count(), 3);
        assert_eq!(std::fs::read(source.join("car.carbin")).unwrap(), std::fs::read(format!("{data}scene_fh5.carbin")).unwrap());
        // Help from the games needs their folders.
        let help = Help { copy: true, fit: true, games: Vec::new() };
        let without = work(std::slice::from_ref(&source), Game::Fh6, &edits, &help, &base.join("no"), false, &log, &AtomicBool::new(false));
        assert!(without.unwrap_err().contains("Game Setup"));
        assert_eq!(peek(std::slice::from_ref(&source)).1, Some(Game::Fh5));
        std::fs::remove_dir_all(base).unwrap();
    }
}
