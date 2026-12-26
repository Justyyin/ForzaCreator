//! Projects: everything that belongs to one mod in one file, and the mod itself at the press of a button.

use crate::{
    app::Shared,
    journal,
    cli::target_path,
    creator_page::{self, Recipe},
    data::Page,

    kit::{self, History, Job, Source, ToolPage, Watch, command},
    materials_page::game_combo,
    store, swatch_page,
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    autocarbin, carbin::Scene,
    builder::Game,
    codec::Guid,
    convert::TARGETS,
    import,
    texture::Texture,
    texture_write::FORMATS,
    validate::{self, Severity},
    zip::Archive,
    zip_write::{self, Packing},
};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

/// What happens to a file on its way into the mod
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Way {
    Copy,
    Model,
    Texture,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Part {
    source: PathBuf,
    /// Name inside the mod
    target: String,
    way: Way,
    #[serde(default = "yes")]
    on: bool,
    #[serde(default)]
    recipe: Recipe,
    /// Number of the texture format; chosen by the name if missing
    #[serde(default)]
    format: Option<u32>,
}

fn no() -> bool {
    false
}

fn yes() -> bool {
    true
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Project {
    /// For later versions
    version: u32,
    name: String,
    game: String,
    notes: String,
    /// Car ZIP of the game the mod is based on
    base: Option<PathBuf>,
    /// ZIP or folder that is written
    output: Option<PathBuf>,
    as_folder: bool,
    /// Enter new models into the carbin of the car. Off for projects made before this existed
    #[serde(default = "no")]
    auto_carbin: bool,
    parts: Vec<Part>,
}

impl Default for Project {
    fn default() -> Self {
        Self { version: 1, name: "My mod".into(), game: "FH6".into(), notes: String::new(), base: None, output: None, as_folder: false, auto_carbin: true, parts: Vec::new() }
    }
}

impl Project {
    fn game(&self) -> Game {
        Game::from_id(&self.game).unwrap_or(Game::Fh6)
    }
    fn paths(&mut self) -> impl Iterator<Item = &mut PathBuf> {
        self.parts.iter_mut().map(|p| &mut p.source).chain(&mut self.base).chain(&mut self.output)
    }
    /// Files next to the project are stored relative to it, so the folder can be moved.
    fn to_text(&self, folder: &Path) -> Result<String, String> {
        let mut copy = self.clone();
        for path in copy.paths() {
            if let Ok(inside) = path.strip_prefix(folder) {
                *path = inside.to_owned();
            }
        }
        serde_json::to_string_pretty(&copy).map_err(|e| e.to_string())
    }
    fn from_text(text: &str, folder: &Path) -> Result<Self, String> {
        let mut project: Self = serde_json::from_str(text).map_err(|e| format!("This is not a project of ForzaCreator: {e}"))?;
        if project.version > 1 {
            return Err("This project was made with a newer version of ForzaCreator".into());
        }
        project.paths().for_each(|p| *p = folder.join(&*p));
        Ok(project)
    }
}

#[derive(Clone, Default)]
struct Line {
    severity: Option<Severity>,
    text: String,
}

/// The same name gives the same identifier, so the game keeps finding a texture after the next build.
fn stable_guid(project: &str, target: &str) -> Guid {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(format!("{project}\n{}", target.to_lowercase()));
    let mut bytes: [u8; 16] = hash[..16].try_into().expect("32 bytes");
    bytes[7] = bytes[7] & 0x0F | 0x40;
    bytes[8] = bytes[8] & 0x3F | 0x80;
    Guid(bytes)
}

/// Builds all parts and writes the mod. `log` gets a line for every file.
fn build(p: &Project, work: &Path, game_folder: Option<&Path>, log: &Mutex<Vec<Line>>) -> Result<PathBuf, String> {
    let output = p.output.clone().ok_or("Choose first where the mod is written")?;
    if p.base.as_ref().is_some_and(|b| *b == output || std::fs::canonicalize(b).ok().zip(std::fs::canonicalize(&output).ok()).is_some_and(|(a, b)| a == b)) {
        return Err("The mod would replace the car ZIP it is based on. Choose another name or folder.".into());
    }
    let base = p.base.as_ref().map(|b| Archive::open(b).map_err(|e| format!("{}: {e}", b.display()))).transpose()?;
    let say = |severity, text: String| log.lock().expect("log").push(Line { severity, text });
    let parts: Vec<&Part> = p.parts.iter().filter(|p| p.on).collect();
    let mut names = std::collections::HashSet::new();
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    std::fs::create_dir_all(work).map_err(|e| e.to_string())?;
    for (i, part) in parts.iter().enumerate() {
        let name = part.target.trim().replace('\\', "/");
        let name = name.trim_matches('/').to_owned();
        target_path(Path::new("mod"), &name)?;
        if name.is_empty() || !names.insert(name.to_lowercase()) {
            return Err(format!("{}: every file needs its own name in the mod", part.source.display()));
        }
        let failed = |e: String| format!("{}: {e}", kit::file_name(&part.source));
        let data = match part.way {
            Way::Copy => std::fs::read(&part.source).map_err(|e| failed(e.to_string()))?,
            Way::Model => {
                let target = work.join(format!("{i}.modelbin"));
                creator_page::quick(&part.source, p.game(), &part.recipe, &target).map_err(failed)?;
                std::fs::read(&target).map_err(|e| failed(e.to_string()))?
            }
            Way::Texture => {
                // A texture of the car keeps its identifier.
                let old = base.as_ref().and_then(|b| b.extract(b.find(&name)?).ok()).and_then(|d| Texture::parse(&d).ok());
                let guid = old.and_then(|t| Guid::parse(&t.details?.guid)).unwrap_or_else(|| stable_guid(&p.name, &name));
                swatch_page::picture_to_swatchbin(&part.source, part.format, true, guid).map_err(failed)?.0
            }
        };
        say(None, format!("{name}  ·  {}", crate::backup_page::size_text(data.len() as u64)));
        files.push((name, data));
    }
    if files.is_empty() {
        return Err("The project has no files yet".into());
    }
    if p.auto_carbin {
        fill_carbin(p, base.as_ref(), &mut files, &say)?;
    }
    let lines = journal::quiet(|| write_mod(p, base.as_ref(), &output, work, &files))?;
    let report = validate::run(&output, Some(p.game()), game_folder, &mut |_, _, _| true);
    for f in report.findings.iter().filter(|f| f.severity != Severity::Info) {
        say(Some(f.severity), format!("{}: {}", f.file, f.message));
    }
    journal::update(&output, &lines);
    let problems: Vec<_> = report.findings.iter().filter_map(journal::Entry::finding).collect();
    journal::errors(&output, &problems, false);
    Ok(output)
}

/// Enters the models of the project into the carbin of the car.
fn fill_carbin(p: &Project, base: Option<&Archive>, files: &mut Vec<(String, Vec<u8>)>, say: &impl Fn(Option<Severity>, String)) -> Result<(), String> {
    let is = |name: &str, end: &str| name.to_lowercase().ends_with(end);
    let models: Vec<autocarbin::File> =
        files.iter().filter(|f| is(&f.0, ".modelbin")).map(|f| autocarbin::File { path: f.0.clone(), data: f.1.clone() }).collect();
    if models.is_empty() {
        return Ok(());
    }
    let own = files.iter().position(|f| is(&f.0, ".carbin"));
    let (name, data) = if let Some(i) = own {
        files[i].clone()
    } else if let Some((base, entry)) = base.and_then(|b| Some((b, b.entries.iter().find(|e| is(&e.name, ".carbin"))?))) {
        (entry.name.clone(), base.extract(entry).map_err(|e| format!("{}: {e}", entry.name))?)
    } else {
        // Without a car the mod only holds single parts.
        return Ok(());
    };
    let scene = match Scene::parse(&data) {
        Ok(scene) => scene,
        Err(e) => {
            say(Some(Severity::Warning), format!("Auto Carbin: {name} was left as it is. {e}"));
            return Ok(());
        }
    };
    let filled = autocarbin::build(Some(scene), &p.name, 0, &models).map_err(|e| format!("Auto Carbin: {e}"))?;
    for (model, part) in &filled.added {
        say(None, format!("Auto Carbin: {model} was added to {part}"));
    }
    for (model, what) in &filled.updated {
        say(None, format!("Auto Carbin: {model}, {what}"));
    }
    for (model, why) in &filled.skipped {
        say(Some(Severity::Warning), format!("Auto Carbin: {model} was left out. {why}"));
    }
    if filled.changed() {
        let data = filled.scene.write().map_err(|e| format!("Auto Carbin: {e}"))?;
        match own {
            Some(i) => files[i].1 = data,
            None => files.push((name, data)),
        }
    }
    Ok(())
}

/// Writes the ZIP or folder. Returns what differs from the last build, or from the original car at the first one.
fn write_mod(p: &Project, base: Option<&Archive>, output: &Path, work: &Path, files: &[(String, Vec<u8>)]) -> Result<Vec<String>, String> {
    let before = if p.as_folder { None } else { Archive::open(output).ok() };
    let old = |archive: Option<&Archive>, name: &str| archive.and_then(|a| a.extract(a.find(name)?).ok());
    let mut lines = Vec::new();
    for (name, data) in files {
        let was = if p.as_folder { std::fs::read(target_path(output, name)?).ok() } else { old(before.as_ref().or(base), name) };
        lines.extend(journal::change(name, was.as_deref(), Some(data)));
    }
    if let Some(before) = &before {
        let stays = |name: &str| files.iter().any(|f| f.0.eq_ignore_ascii_case(name)) || base.is_some_and(|b| b.find(name).is_some());
        let gone = before.entries.iter().filter(|e| !e.name.ends_with('/') && !stays(&e.name));
        lines.extend(gone.map(|e| format!("- Removed `{}`", e.name)));
        // Files taken out of the project are those of the original again.
        let back = before.entries.iter().filter(|e| !files.iter().any(|f| f.0.eq_ignore_ascii_case(&e.name)));
        for entry in back {
            if let Some(original) = base.and_then(|b| b.find(&entry.name)).filter(|o| o.crc != entry.crc) {
                lines.push(format!("- `{}` is the original again", original.name));
            }
        }
    }
    drop(before);
    if p.as_folder {
        for (name, data) in files {
            let path = target_path(output, name)?;
            std::fs::create_dir_all(path.parent().unwrap_or(output)).map_err(|e| e.to_string())?;
            kit::write_file(&path, data)?;
        }
    } else {
        if output.exists() {
            store::backup(output)?;
        }
        std::fs::create_dir_all(output.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
        if let Some(base) = &p.base {
            zip_write::rebuild(base, output, files).map_err(|e| e.to_string())?;
        } else {
            let mut list = Vec::new();
            for (i, (name, data)) in files.iter().enumerate() {
                let path = work.join(format!("{i}.part"));
                std::fs::write(&path, data).map_err(|e| e.to_string())?;
                list.push((path, name.clone()));
            }
            zip_write::create_with(output, &list, Packing::Store).map_err(|e| e.to_string())?;
        }
    }
    Ok(lines)
}

struct Open {
    path: Option<PathBuf>,
    project: Project,
    history: History<Project>,
    /// Names of all files in the car ZIP
    entries: Vec<String>,
}

#[derive(Default)]
pub struct ProjectPage {
    open: Option<Open>,
    selected: usize,
    search: String,
    log: Arc<Mutex<Vec<Line>>>,
    job: Option<Job<Result<PathBuf, String>>>,
    result: Option<PathBuf>,
    /// Builds again when one of the files changes
    follow: bool,
    watches: Vec<(PathBuf, Watch)>,
    message: String,
}

fn entries(base: Option<&Path>) -> Vec<String> {
    base.and_then(|b| Archive::open(b).ok()).map_or(Vec::new(), |a| a.entries.iter().map(|e| e.name.clone()).filter(|n| !n.ends_with('/')).collect())
}

impl Open {
    fn new(path: Option<PathBuf>, project: Project) -> Self {
        Self { path, entries: entries(project.base.as_deref()), history: History::new(&project), project }
    }

    fn add(&mut self, path: &Path) {
        if self.project.parts.iter().any(|p| p.source == path) {
            return;
        }
        let name = kit::file_name(path);
        let stem = name.rsplit_once('.').map_or(name.as_str(), |n| n.0).to_owned();
        let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let (way, name) = if import::EXTENSIONS.contains(&extension.as_str()) {
            (Way::Model, format!("{stem}.modelbin"))
        } else if swatch_page::PICTURES.contains(&extension.as_str()) {
            (Way::Texture, format!("{stem}.swatchbin"))
        } else {
            (Way::Copy, name)
        };
        // A file of the same name in the car is the one to replace.
        let known = self.entries.iter().find(|e| forzacreator_formats::scene::file_name(e).eq_ignore_ascii_case(&name));
        let target = known.cloned().unwrap_or(name);
        self.project.parts.push(Part { source: path.to_owned(), target, way, on: true, recipe: Recipe::default(), format: None });
    }

    fn save(&mut self, elsewhere: bool) -> Result<Option<PathBuf>, String> {
        let old = self.path.clone().filter(|_| !elsewhere);
        let choose = || kit::pick_save(&format!("{}.fcproject", self.project.name), "ForzaCreator project", "fcproject");
        let Some(path) = old.or_else(choose) else { return Ok(None) };
        let text = self.project.to_text(path.parent().unwrap_or(Path::new("")))?;
        kit::write_file(&path, text.as_bytes())?;
        self.path = Some(path.clone());
        self.history.dirty = false;
        Ok(Some(path))
    }
}

impl ToolPage for ProjectPage {
    fn unsaved(&self) -> Vec<kit::Unsaved> {
        let Some(open) = &self.open else { return Vec::new() };
        let source = open.path.clone().map_or(Source::New(format!("{}.fcproject", open.project.name)), Source::File);
        // The copy lies somewhere else, so all paths are complete.
        let text = || open.project.to_text(Path::new("\0")).map(String::into_bytes);
        kit::unsaved([(&source, &open.history, &text as _)])
    }

    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        if kit::has_extension(&path, "fcproject") {
            let folder = path.parent().unwrap_or(Path::new("")).to_owned();
            match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| Project::from_text(&t, &folder)) {
                Ok(project) => {
                    self.open = Some(Open::new(Some(path), project));
                    (self.selected, self.result) = (0, None);
                    self.log.lock().expect("log").clear();
                }
                Err(e) => shared.error(e),
            }
            return;
        }
        let open = self.open.get_or_insert_with(|| Open::new(None, Project::default()));
        if path.is_dir() {
            for (file, _) in zip_write::collect(&[path]).unwrap_or_default() {
                open.add(&file);
            }
        } else if kit::has_extension(&path, "zip") {
            open.entries = entries(Some(&path));
            open.project.base = Some(path);
        } else {
            open.add(&path);
        }
        open.history.changed(&open.project, "");
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(result) = self.job.as_ref().and_then(Job::poll) {
            self.job = None;
            match result.and_then(|r| r) {
                Ok(path) => {
                    let log = self.log.lock().expect("log");
                    let count = |s| log.iter().filter(|l| l.severity == Some(s)).count();
                    self.message = format!("Mod built: {} errors, {} warnings", count(Severity::Error), count(Severity::Warning));
                    shared.saved(&path);
                    self.result = Some(path);
                }
                Err(e) if self.follow => {
                    self.log.lock().expect("log").push(Line { severity: Some(Severity::Error), text: e });
                    self.message = "The mod could not be built".into();
                }
                Err(e) => shared.error(e),
            }
        }
        self.follow_files(ui.ctx(), shared);
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            self.commands(ui, shared);
            if self.open.is_none() {
                let rect = ui.available_rect_before_wrap();
                let text = "Start a new project, or drop models, pictures and a car ZIP here. The project remembers them, and Build Mod makes the finished mod.";
                return theme::empty_state(ui, rect, icon::BRIEFCASE, "No project open", text, crate::pages::OPEN_HINT);
            }
            kit::columns(ui, &[1.0, 1.4, 1.4], |ui, i| match i {
                0 => self.general(ui),
                1 => self.parts(ui),
                _ => self.details(ui),
            });
        });
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        if let Some(open) = &mut self.open {
            // Short paths for pictures
            let short = |p: &mut PathBuf| *p = Path::new("/mods/porsche").join(p.file_name().unwrap());
            open.project.paths().for_each(short);
            self.selected = usize::MAX;
            return;
        }
        let open = self.open.insert(Open::new(None, Project::default()));
        for name in ["/mods/hood.fbx", "/mods/hood_nrml.png", "/mods/seat.glb", "/mods/lights.bin"] {
            open.add(Path::new(name));
        }
    }
}

impl ProjectPage {
    fn follow_files(&mut self, ctx: &egui::Context, shared: &Shared) {
        let Some(open) = self.open.as_ref().filter(|_| self.follow && shared.settings.live) else { return self.watches.clear() };
        let wanted: Vec<&PathBuf> = open.project.parts.iter().filter(|p| p.on).map(|p| &p.source).collect();
        self.watches.retain(|w| wanted.contains(&&w.0));
        for path in wanted {
            if !self.watches.iter().any(|w| w.0 == *path) {
                self.watches.push((path.clone(), Watch::new(path)));
            }
        }
        // While a build runs, changes wait for the next look.
        if self.job.is_none() && self.watches.iter_mut().filter_map(|w| w.1.changed(ctx).then_some(())).count() > 0 && open.project.output.is_some() {
            self.build(ctx, shared);
        }
    }

    fn build(&mut self, ctx: &egui::Context, shared: &Shared) {
        let Some(open) = &self.open else { return };
        self.log.lock().expect("log").clear();
        self.message = "Building…".into();
        let folder = shared.settings.game_paths.get(&open.project.game).map(PathBuf::from).filter(|f| f.is_dir());
        let (project, log) = (open.project.clone(), self.log.clone());
        let work = std::env::temp_dir().join(format!("forzacreator-build-{}", std::process::id()));
        self.job = Some(Job::start(ctx, move || {
            let result = build(&project, &work, folder.as_deref(), &log);
            // Only this folder was made here.
            let _ = std::fs::remove_dir_all(&work);
            if let (Err(e), Some(output)) = (&result, &project.output) {
                journal::errors(output, &[journal::Entry::failure(e, "")], true);
            }
            result
        }));
    }

    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let keys = kit::file_keys(ui);
        let text = "One file for a whole mod: its models, textures, settings and the car it is based on. Build Mod converts everything and checks the result.";
        theme::page_header(ui, "Projects", text, |ui| {
            let idle = self.job.is_none();
            let saved = self.open.as_ref().is_none_or(|o| !o.history.dirty);
            if command(ui, icon::PLUS, "New", "Start a new project", idle && saved) || keys.new && idle && saved {
                self.open = Some(Open::new(None, Project::default()));
                self.log.lock().expect("log").clear();
            }
            if (command(ui, icon::FOLDER_OPEN, "Open", "Open a project", idle && saved) || keys.open && idle && saved)
                && let Some(path) = kit::pick("ForzaCreator project", &["fcproject"])
            {
                shared.remember(&path, Page::Project);
                self.open(&ui.ctx().clone(), shared, path);
            }
            let Some(open) = &mut self.open else { return };
            for (symbol, title, hint, key, elsewhere) in [
                (icon::FLOPPY_DISK, "Save", "Save the project", keys.save, false),
                (icon::FLOPPY_DISK_BACK, "Save As", "Save under a new name", keys.save_as, true),
            ] {
                if command(ui, symbol, title, hint, true) || key {
                    match open.save(elsewhere) {
                        Ok(Some(path)) => {
                            shared.remember(&path, Page::Project);
                            shared.saved(&path);
                        }
                        Ok(None) => {}
                        Err(e) => shared.error(e),
                    }
                }
            }
            theme::separator(ui);
            open.history.buttons(ui, &mut open.project);
            theme::separator(ui);
            if theme::button(ui, icon::HAMMER, "Build Mod", Kind::Accent).on_hover_text("Convert everything, write the mod and check it").clicked() && idle {
                if open.project.output.is_none() {
                    choose_output(&mut open.project);
                    open.history.changed(&open.project, "");
                }
                if open.project.output.is_some() {
                    self.build(ui.ctx(), shared);
                }
            }
            if let Some(result) = self.result.clone() {
                if command(ui, icon::EYE, "Open in 3D Viewer", "Show the finished mod", idle) {
                    shared.open_in(Page::Viewer, result.clone());
                }
                if command(ui, icon::PULSE, "Open in Mod Validator", "All findings with their explanation", idle) {
                    shared.open_in(Page::ModValidator, result.clone());
                }
                for (note, hint) in journal::files(&result).iter().zip(["All changes of this mod", "Problems of this mod and their solution"]) {
                    if note.is_file() && command(ui, icon::NOTE, &kit::file_name(note), hint, idle) {
                        (shared.platform.open)(note.as_ref());
                    }
                }
            }
            if !idle {
                ui.spinner();
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
            kit::status(ui, "", &self.message);
        });
    }

    fn general(&mut self, ui: &mut Ui) {
        const W: f32 = 70.0;
        let Some(open) = &mut self.open else { return };
        let p = &mut open.project;
        let before = p.clone();
        ui.label(strong("Project", 16.0));
        kit::row(ui, W, "Name", |ui| {
            let width = ui.available_width();
            kit::text_field(ui, &mut p.name, width, "")
        });
        kit::row(ui, W, "Game", |ui| {
            let mut game = p.game();
            if game_combo(ui, "project-game", &mut game, &TARGETS) {
                p.game = game.id().into();
            }
        });
        kit::heading(ui, "Based on");
        let shown = |path: &Option<PathBuf>| path.as_ref().map(|p| p.display().to_string());
        theme::caption(ui, shown(&p.base).unwrap_or("No car ZIP: the mod contains only the files of this project.".into()), 12.0);
        ui.horizontal(|ui| {
            if theme::button(ui, icon::CAR, "Choose car ZIP", Kind::Standard).on_hover_text("The mod becomes a copy of this ZIP with your files in it").clicked()
                && let Some(path) = kit::pick("Car", &["zip"])
            {
                open.entries = entries(Some(&path));
                p.base = Some(path);
                p.as_folder = false;
            }
            if p.base.is_some() && theme::button(ui, icon::X, "", Kind::Ghost).on_hover_text("Without a car ZIP").clicked() {
                p.base = None;
                open.entries.clear();
            }
        });
        ui.checkbox(&mut p.auto_carbin, "Auto Carbin").on_hover_text("Enters the models of this project into the carbin of the car: new ones are added, material lists and paths corrected");
        kit::heading(ui, "Result");
        ui.add_enabled_ui(p.base.is_none(), |ui| {
            if ui.checkbox(&mut p.as_folder, "Folder instead of a ZIP").changed() {
                p.output = None;
            }
        });
        theme::caption(ui, shown(&p.output).unwrap_or("Asked for at the first build".into()), 12.0);
        if theme::button(ui, icon::FOLDER_OPEN, "Choose place", Kind::Standard).clicked() {
            choose_output(p);
        }
        ui.checkbox(&mut self.follow, "Build again when a file changes")
            .on_hover_text("Save in Blender or Photoshop and the mod is built again, as long as this page is open");
        kit::heading(ui, "Notes");
        ui.add(egui::TextEdit::multiline(&mut p.notes).desired_width(f32::INFINITY).desired_rows(5));
        if *p != before {
            let key = if p.name != before.name { "name" } else if p.notes != before.notes { "notes" } else { "" };
            open.history.changed(&open.project, key);
        }
    }

    fn parts(&mut self, ui: &mut Ui) {
        let Some(open) = &mut self.open else { return };
        ui.label(strong(format!("Files ({})", open.project.parts.len()), 16.0));
        let mut changed = false;
        ui.horizontal(|ui| {
            if theme::button(ui, icon::FILE_PLUS, "Add files", Kind::Ghost).clicked() {
                for path in rfd::FileDialog::new().pick_files().unwrap_or_default() {
                    open.add(&path);
                    changed = true;
                }
            }
            ui.add_enabled_ui(self.selected < open.project.parts.len(), |ui| {
                if theme::button(ui, icon::TRASH, "Remove", Kind::Ghost).on_hover_text("Only from the project; the file stays").clicked() {
                    open.project.parts.remove(self.selected);
                    changed = true;
                }
            });
        });
        ScrollArea::vertical().id_salt("project-parts").auto_shrink(false).show(ui, |ui| {
            for (i, part) in open.project.parts.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        changed |= ui.checkbox(&mut part.on, "").changed();
                        let symbol = match part.way {
                            Way::Copy => icon::FILE,
                            Way::Model => icon::CUBE,
                            Way::Texture => icon::IMAGE,
                        };
                        ui.label(RichText::new(symbol).size(16.0));
                        if kit::list_row(ui, self.selected == i, &kit::file_name(&part.source), &format!("→ {}", part.target)).clicked() {
                            self.selected = i;
                        }
                    });
                });
            }
        });
        if changed {
            open.history.changed(&open.project, "");
        }
    }

    fn details(&mut self, ui: &mut Ui) {
        const W: f32 = 90.0;
        let Some(open) = &mut self.open else { return };
        if let Some(part) = open.project.parts.get_mut(self.selected) {
            let before = part.clone();
            ui.label(strong(kit::file_name(&part.source), 16.0));
            theme::caption(ui, part.source.display().to_string(), 12.0);
            if !part.source.is_file() {
                let color = palette(ui).critical;
                ui.label(RichText::new("This file no longer exists.").color(color));
            }
            kit::row(ui, W, "Name in mod", |ui| {
                let width = ui.available_width();
                kit::text_field(ui, &mut part.target, width, "scene/exterior/hood.modelbin")
            });
            if !open.entries.is_empty() {
                let known = open.entries.iter().any(|e| e.replace('\\', "/").eq_ignore_ascii_case(&part.target.replace('\\', "/")));
                theme::caption(ui, if known { "Replaces this file of the car." } else { "Is added to the car as a new file." }, 12.0);
                theme::menu(ui, icon::LIST_MAGNIFYING_GLASS, "Choose from the car", 28.0, |ui| {
                    ui.set_min_width(420.0);
                    ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search").desired_width(400.0)).request_focus();
                    let term = self.search.to_lowercase();
                    ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                        for entry in open.entries.iter().filter(|e| e.to_lowercase().contains(&term)).take(200) {
                            if theme::menu_item(ui, "", entry).clicked() {
                                part.target.clone_from(entry);
                                ui.close();
                            }
                        }
                    });
                });
            }
            kit::row(ui, W, "Treatment", |ui| {
                let extension = part.source.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                let options = [
                    (Way::Copy, "Copy as it is", true),
                    (Way::Model, "Build a modelbin", import::EXTENSIONS.contains(&extension.as_str())),
                    (Way::Texture, "Make a texture", swatch_page::PICTURES.contains(&extension.as_str())),
                ];
                let text = options.iter().find(|o| o.0 == part.way).map_or("", |o| o.1);
                egui::ComboBox::from_id_salt("project-way").width(180.0).selected_text(text).show_ui(ui, |ui| {
                    for (way, name, _) in options.iter().filter(|o| o.2) {
                        ui.selectable_value(&mut part.way, *way, *name);
                    }
                });
            });
            match part.way {
                Way::Model => {
                    crate::batch_page::recipe(ui, &mut part.recipe);
                }
                Way::Texture => {
                    let name = |f: Option<u32>| FORMATS.iter().find(|x| Some(x.0) == f).map_or("By the name".to_owned(), |x| format!("{}: {}", x.2, x.3));
                    kit::row(ui, W, "Format", |ui| {
                        egui::ComboBox::from_id_salt("project-format").width(260.0).selected_text(name(part.format)).show_ui(ui, |ui| {
                            for f in std::iter::once(None).chain(FORMATS.iter().map(|f| Some(f.0))) {
                                ui.selectable_value(&mut part.format, f, name(f));
                            }
                        });
                    });
                }
                Way::Copy => {}
            }
            if *part != before {
                let key = if part.target != before.target { "target" } else { "" };
                open.history.changed(&open.project, key);
            }
            ui.add_space(10.0);
        }
        ui.label(strong("Last build", 16.0));
        let p = palette(ui);
        let log = self.log.lock().expect("log");
        if log.is_empty() {
            theme::caption(ui, "Build Mod writes the mod and lists here what it contains and what the check found.", 12.0);
        }
        ScrollArea::vertical().id_salt("project-log").auto_shrink(false).show(ui, |ui| {
            for line in log.iter() {
                let (symbol, color) = match line.severity {
                    Some(Severity::Error) => (icon::X_CIRCLE, p.critical),
                    Some(_) => (icon::WARNING, egui::Color32::from_rgb(0xFF, 0xB0, 0x20)),
                    None => (icon::CHECK_CIRCLE, p.success),
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(symbol).color(color));
                    ui.label(&line.text);
                });
            }
        });
    }
}

fn choose_output(p: &mut Project) {
    let chosen = if p.as_folder {
        rfd::FileDialog::new().set_title("Folder for the mod").pick_folder()
    } else {
        kit::pick_save(&format!("{}.zip", p.name), "Mod", "zip")
    };
    if chosen.is_some() {
        p.output = chosen;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_becomes_a_checked_mod() {
        let folder = std::env::temp_dir().join(format!("forzacreator-project-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = |name: &str| folder.join(name);
        std::fs::write(file("hood.obj"), "o hood\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0.5\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nusemtl paint\nf 1/1 2/2 3/3 4/4\n").unwrap();
        image::RgbImage::from_pixel(8, 8, image::Rgb([200, 100, 50])).save(file("paint.png")).unwrap();
        std::fs::write(file("notes.txt"), "original").unwrap();
        // A car with a texture and a model of the same names
        let guid = Guid::random();
        let (old, _) = swatch_page::picture_to_swatchbin(&file("paint.png"), None, true, guid).unwrap();
        std::fs::write(file("paint.swatchbin"), &old).unwrap();
        let entry = |f: &str, n: &str| (file(f), n.to_owned());
        zip_write::create(&file("car.zip"), &[entry("paint.swatchbin", "textures/Paint.swatchbin"), entry("notes.txt", "notes.txt")]).unwrap();

        let mut open = Open::new(None, Project { base: Some(file("car.zip")), output: Some(file("mod.zip")), ..Project::default() });
        open.add(&file("hood.obj"));
        open.add(&file("paint.png"));
        assert_eq!(open.project.parts[1].target, "textures/Paint.swatchbin");
        open.project.parts[0].target = "scene/exterior/hood.modelbin".into();

        // The project file can move together with its folder.
        let text = open.project.to_text(&folder).unwrap();
        assert!(!text.contains(folder.to_str().unwrap()), "{text}");
        assert!(Project::from_text(&text, &folder).unwrap() == open.project);
        assert!(Project::from_text("{\"version\": 9}", &folder).is_err());

        let log = Mutex::default();
        build(&open.project, &file("work"), None, &log).unwrap();
        let mod_zip = Archive::open(&file("mod.zip")).unwrap();
        let read = |name: &str| mod_zip.extract(mod_zip.find(name).unwrap()).unwrap();
        assert_eq!(mod_zip.entries.len(), 3);
        assert_eq!(read("notes.txt"), b"original");
        let texture = Texture::parse(&read("textures/Paint.swatchbin")).unwrap();
        assert!(Guid::parse(&texture.details.unwrap().guid) == Some(guid));
        assert!(!forzacreator_formats::model::parse(&read("scene/exterior/hood.modelbin")).unwrap().meshes.is_empty());

        // The second build names only what changed since the first one.
        let car = std::fs::read(format!("{}/../formats/tests/data/scene_fh6.carbin", env!("CARGO_MANIFEST_DIR"))).unwrap();
        std::fs::write(file("car.carbin"), &car).unwrap();
        zip_write::create(&file("car2.zip"), &[entry("car.carbin", "scene/car.carbin"), entry("notes.txt", "notes.txt")]).unwrap();
        let mut second = Project { base: Some(file("car2.zip")), output: Some(file("mod2.zip")), ..open.project.clone() };
        build(&second, &file("work"), None, &log).unwrap();
        let read = |name: &str| { let a = Archive::open(&file("mod2.zip")).unwrap(); a.extract(a.find(name).unwrap()).unwrap() };
        let filled = Scene::parse(&read("scene/car.carbin")).unwrap();
        assert!(filled.models().any(|m| m.path.ends_with("\\scene\\exterior\\hood.modelbin")));
        second.parts.remove(1);
        let base = Archive::open(&file("car2.zip")).unwrap();
        let rest = vec![("scene/exterior/hood.modelbin".to_owned(), read("scene/exterior/hood.modelbin"))];
        let lines = write_mod(&second, Some(&base), &file("mod2.zip"), &file("work"), &rest).unwrap();
        assert_eq!(lines, ["- Removed `textures/Paint.swatchbin`", "- `scene/car.carbin` is the original again"]);

        // Never over the original, and never outside of the mod
        let mut wrong = open.project.clone();
        wrong.output = wrong.base.clone();
        assert!(build(&wrong, &file("work"), None, &log).is_err());
        let mut wrong = open.project.clone();
        wrong.parts[0].target = "../../hood.modelbin".into();
        assert!(build(&wrong, &file("work"), None, &log).is_err());
        assert!(stable_guid("a", "B.swatchbin") == stable_guid("a", "b.swatchbin") && stable_guid("a", "b") != stable_guid("b", "b"));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
