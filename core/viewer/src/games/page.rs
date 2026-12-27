//! Mod Studio: templates, a converted car, liveries, all files with an editor, checks and packing, for each game.

use super::{look::{Look, texture}, tools as programs};
use crate::{
    app::Shared,
    auto_car::problems,
    car_source::{self, Order},
    data::Page,
    gta6::code::{self, Language},
    journal,
    kit::{self, Job, ToolPage},
    loader::{self, Loaded},
    stage::Stage,
    studio::ac::picture,
    theme::{self, Kind, palette, strong},
    view::SCENES,
};
use eframe::egui::{self, RichText, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;
use torqsmith_formats::{
    games::{Files, Game, Info, Made, ace, arma, check::{self, Problem}, dds_of, gmod, kinds, kn5::Kn5, livery, read, repair, templates, tools},
    texture::Image,
    zip::Archive,
};
use std::{collections::BTreeMap, path::{Path, PathBuf}, sync::Arc};

/// More than this is not held in memory at once
const MOST: u64 = 1 << 30;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Start,
    Car,
    Create,
    Livery,
    Files,
    Check,
    Tools,
}

enum Preview {
    None,
    Text(String),
    Picture(egui::TextureHandle),
    /// Materials and textures of a KN5
    Model(Vec<String>, Vec<(String, usize)>),
}

pub struct GamePage {
    game: Game,
    tab: Tab,
    info: Info,
    files: Files,
    /// The files as they were saved last
    saved: BTreeMap<String, Vec<u8>>,
    /// Folder the mod lies in
    root: Option<PathBuf>,
    notes: Vec<String>,
    /// What one step changed: name and content before
    past: Vec<Vec<(String, Option<Vec<u8>>)>>,
    chosen: Option<String>,
    search: String,
    rename: Option<String>,
    preview: Preview,
    problems: Option<Vec<Problem>>,
    car: Option<PathBuf>,
    loaded: Option<Arc<Loaded>>,
    order: Order,
    stage: Stage,
    /// Two copies: one to look at, one to convert
    reading: Option<Job<Result<(Loaded, Loaded), String>>>,
    working: Option<Job<Result<Made, String>>>,
    /// Where Auto Car puts the finished mod
    auto: Option<PathBuf>,
    /// What Auto Car or the repair did
    done: Vec<String>,
    livery: livery::Order,
    images: [Option<PathBuf>; 2],
    /// Color, material or picture for what is made
    look: Look,
    shown: Option<egui::TextureHandle>,
    /// Chosen kind in Create, and the thing of the game it builds on
    kind: usize,
    base: String,
}

const PICTURES: [&str; 8] = ["png", "jpg", "jpeg", "dds", "tga", "bmp", "paa", "vtf"];

fn seen(name: &str, data: &[u8]) -> Option<Image> {
    match name.rsplit('.').next().unwrap_or("").to_lowercase().as_str() {
        "paa" => read::paa(data).ok(),
        "vtf" => read::vtf(data).ok(),
        _ => picture(name, data),
    }
}

/// A picture in the form a game wants
fn packed(ending: &str, p: &Image) -> Result<Vec<u8>, String> {
    let fit = |v: u32| v.next_power_of_two().clamp(4, 4096);
    let sized = || torqsmith_formats::gtav::textures::scaled(p, fit(p.width), fit(p.height));
    match ending {
        "png" => p.to_png(),
        "paa" => arma::paa(&sized()),
        "vtf" => gmod::vtf(&sized()),
        _ => dds_of(&sized()),
    }.map_err(|e| e.to_string())
}

fn jpeg(p: &Image) -> Option<Vec<u8>> {
    let rgb = image::RgbaImage::from_raw(p.width, p.height, p.rgba.clone())?;
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(rgb).into_rgb8().write_to(&mut out, image::ImageFormat::Jpeg).ok()?;
    Some(out.into_inner())
}

/// A name that is safe as a place inside a folder
fn safe(name: &str) -> Option<String> {
    let name = name.replace('\\', "/").trim_start_matches('/').to_owned();
    (!name.is_empty() && !name.contains(':') && name.split('/').all(|p| !p.is_empty() && p != "." && p != "..")).then_some(name)
}

/// All files of a mod: a folder or any archive the games use
fn load(path: &Path) -> Result<Files, String> {
    let fail = |e: torqsmith_formats::Error| format!("{}: {e}", kit::file_name(path));
    let read = || std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()));
    let too_large = "This is too large to open as a whole. Unpack the part you want to change first";
    let mut out: Files = Vec::new();
    if path.is_dir() {
        let (mut folders, mut size) = (vec![(path.to_owned(), 0)], 0);
        while let Some((folder, depth)) = folders.pop() {
            for e in std::fs::read_dir(folder).map_err(|e| e.to_string())?.flatten() {
                let (p, Ok(kind)) = (e.path(), e.file_type()) else { continue };
                if kind.is_dir() && depth < 16 {
                    folders.push((p, depth + 1));
                } else if kind.is_file() && !kit::file_name(&p).starts_with('.') {
                    size += e.metadata().map_or(0, |m| m.len());
                    if size > MOST {
                        return Err(too_large.into());
                    }
                    let name = p.strip_prefix(path).unwrap_or(&p).components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
                    out.push((name, std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?));
                }
            }
        }
    } else if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > MOST && !kit::has_extension(path, "kspkg") {
        return Err(too_large.into());
    } else if ["zip", "scs", "mcaddon", "mcpack", "mcworld"].iter().any(|e| kit::has_extension(path, e)) {
        if kit::has_extension(path, "scs") && read()?.starts_with(b"SCS#") {
            return Err("This .scs is stored in the closed form of the game (HashFS). Unpack it with the free archive extractor of SCS first".into());
        }
        let zip = Archive::open(path).map_err(fail)?;
        for e in zip.entries.iter().filter(|e| !e.name.ends_with('/')) {
            out.push((e.name.clone(), zip.extract(e).map_err(fail)?));
        }
    } else if kit::has_extension(path, "gma") {
        out = gmod::read_gma(&read()?).map_err(fail)?.2;
    } else if kit::has_extension(path, "pbo") {
        let (prefix, files) = arma::read_pbo(&read()?).map_err(fail)?;
        let id = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        out = files.into_iter().map(|(n, d)| (format!("@{id}/addons/{id}/{n}"), d)).collect();
        if !prefix.is_empty() {
            out.push((format!("@{id}/addons/{id}/$PBOPREFIX$"), prefix.into_bytes()));
        }
    } else if kit::has_extension(path, "kspkg") {
        let p = ace::Package::open(path).map_err(fail)?;
        if p.entries.iter().map(|e| e.size).sum::<u64>() > MOST {
            return Err("This package has more than 1 GB. Those of the game itself are not opened here; take a mod".into());
        }
        for e in &p.entries {
            out.push((e.name.clone(), p.read(e).map_err(fail)?));
        }
    } else {
        out.push((kit::file_name(path), read()?));
    }
    let count = out.len();
    let mut files: Files = out.into_iter().filter_map(|(n, d)| safe(&n).map(|n| (n, d))).collect();
    files.sort_by_cached_key(|f| f.0.to_lowercase());
    if files.len() < count && files.is_empty() {
        return Err("The names in this archive are not safe to use".into());
    }
    Ok(files)
}

fn id_of(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    let out = out.trim_matches('_').trim_start_matches(|c: char| !c.is_ascii_lowercase()).to_owned();
    if out.is_empty() { "my_mod".into() } else { out.chars().take(32).collect() }
}

impl GamePage {
    pub fn new(game: Game) -> Self {
        let mut stage = Stage::default();
        stage.options.single_color = false;
        stage.options.choose_scene(SCENES.iter().position(|s| s.0 == "Studio").unwrap_or(0));
        let most = match game { Game::Minecraft => 40_000, Game::BeamNg | Game::DayZ | Game::GarrysMod => 80_000, Game::Truck | Game::Arma => 100_000, _ => 150_000 };
        Self {
            game, tab: Tab::Start, info: Info::default(), files: Vec::new(), saved: BTreeMap::new(), root: None, notes: Vec::new(), past: Vec::new(), chosen: None, search: String::new(), rename: None, preview: Preview::None, problems: None,
            car: None, loaded: None, order: Order { most, ..Order::default() }, stage, reading: None, working: None, auto: None, done: Vec::new(),
            livery: livery::Order { vehicle: livery::vehicles(game).first().map(|v| (*v).to_owned()).unwrap_or_default(), texture: String::new(), color: [0.8; 3], stickers: true }, images: [None, None], look: Look::default(), shown: None, kind: 0, base: String::new(),
        }
    }

    fn dirty(&self) -> bool {
        self.files.len() != self.saved.len() || self.files.iter().any(|f| self.saved.get(&f.0) != Some(&f.1))
    }

    /// Puts files into the mod as one step that can be taken back.
    fn put(&mut self, new: Files) {
        let mut step = Vec::new();
        for (name, data) in new {
            match self.files.iter_mut().find(|f| f.0 == name) {
                Some(f) => step.push((name, Some(std::mem::replace(&mut f.1, data)))),
                None => {
                    self.files.push((name.clone(), data));
                    step.push((name, None));
                }
            }
        }
        self.step(step);
    }

    fn remove(&mut self, name: &str) {
        if let Some(i) = self.files.iter().position(|f| f.0 == name) {
            let old = self.files.remove(i);
            self.step(vec![(old.0, Some(old.1))]);
        }
    }

    fn step(&mut self, step: Vec<(String, Option<Vec<u8>>)>) {
        self.past.push(step);
        if self.past.len() > 60 {
            self.past.remove(0);
        }
        self.files.sort_by_cached_key(|f| f.0.to_lowercase());
        self.problems = None;
        self.preview = Preview::None;
    }

    fn undo(&mut self) {
        for (name, old) in self.past.pop().into_iter().flatten().rev() {
            self.files.retain(|f| f.0 != name);
            self.files.extend(old.map(|d| (name, d)));
        }
        self.files.sort_by_cached_key(|f| f.0.to_lowercase());
        (self.problems, self.preview) = (None, Preview::None);
    }

    fn take(&mut self, mut made: Made) {
        // The mod manager of the truck games wants a JPEG, in this size.
        if self.game == Game::Truck && made.files.iter().any(|f| f.0 == "manifest.sii") {
            let icon = self.look.image().map(|p| torqsmith_formats::gtav::textures::scaled(&p, 276, 162));
            if let Some(data) = icon.ok().and_then(|p| jpeg(&p)) {
                made.add("mod_icon.jpg", data);
                made.notes.retain(|n| !n.contains("mod_icon.jpg"));
            }
        }
        self.notes = made.notes;
        self.put(made.files);
        self.problems = Some(check::check(self.game, &self.files));
    }

    fn folder(&self) -> Option<PathBuf> {
        self.root.clone()
    }

    fn write_notes(&self, target: &Path, lines: &[String]) {
        journal::update(target, lines);
        let list: Vec<journal::Entry> = check::check(self.game, &self.files).iter().map(|p| journal::Entry::new(p.error, &p.title, &p.file, &p.cause, &p.solution)).collect();
        journal::errors(target, &list, false);
    }

    fn save(&mut self, shared: &mut Shared) {
        let root = match self.folder() {
            Some(r) => r,
            None => {
                let Some(folder) = rfd::FileDialog::new().set_title("Where should the mod go? It gets a folder of its own").pick_folder() else { return };
                folder.join(&self.info.id)
            }
        };
        match self.store(&root) {
            Ok(()) => {
                self.root = Some(root.clone());
                shared.saved(&root);
            }
            Err(e) => {
                journal::errors(&root, &[journal::Entry::failure(&e, "")], true);
                shared.error(e);
            }
        }
        self.problems = Some(check::check(self.game, &self.files));
    }

    /// Writes what changed. Files that were taken out are deleted only when they are as the app wrote or read them.
    fn store(&mut self, root: &Path) -> Result<(), String> {
        let new_place = self.root.as_deref() != Some(root);
        let mut lines = Vec::new();
        for (name, data) in &self.files {
            let old = self.saved.get(name);
            if old == Some(data) && !new_place {
                continue;
            }
            let name = safe(name).ok_or_else(|| format!("{name} is no place for a file"))?;
            let target = root.join(&name);
            std::fs::create_dir_all(target.parent().unwrap_or(root)).map_err(|e| format!("{}: {e}", target.display()))?;
            journal::quiet(|| kit::write_file(&target, data))?;
            if old != Some(data) {
                lines.extend(journal::change(&name, old.map(Vec::as_slice), Some(data)));
            }
        }
        for (name, old) in &self.saved {
            if !self.files.iter().any(|f| f.0 == *name) {
                let target = root.join(name);
                if !new_place && std::fs::read(&target).is_ok_and(|now| now == *old) {
                    std::fs::remove_file(&target).map_err(|e| format!("{}: {e}", target.display()))?;
                }
                lines.extend(journal::change(name, Some(old), None));
            }
        }
        self.write_notes(root, &lines);
        self.saved = self.files.iter().cloned().collect();
        Ok(())
    }

    fn pack(&mut self, shared: &mut Shared) {
        let (ending, data) = match self.game.pack(&self.files, &self.info) {
            Ok(p) => p,
            Err(e) => return shared.error(e.to_string()),
        };
        let Some(target) = kit::pick_save(&format!("{}.{ending}", self.info.id), "Mod", &ending) else { return };
        match kit::write_file(&target, &data) {
            Ok(()) => {
                self.write_notes(&target, &[format!("- Packed: {} files, {} KB", self.files.len(), data.len().div_ceil(1024))]);
                self.problems = Some(check::check(self.game, &self.files));
                shared.saved(&target);
            }
            Err(e) => shared.error(e),
        }
    }

    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let free = self.working.is_none();
        let (some, clean) = (!self.files.is_empty(), self.files.is_empty() || !self.dirty());
        ui.horizontal_wrapped(|ui| {
            if kit::command(ui, icon::FILE_PLUS, "New", "An empty mod. Save the open one first", some && clean) {
                *self = Self::new(self.game);
            }
            if kit::command(ui, icon::FOLDER_OPEN, "Open folder", "A mod that is unpacked", clean)
                && let Some(path) = rfd::FileDialog::new().pick_folder()
            {
                self.open_mod(shared, &path);
            }
            let ends: &[&str] = match self.game { Game::GarrysMod => &["gma", "zip"], Game::Arma | Game::DayZ => &["pbo", "zip"], Game::AcEvo => &["kspkg", "zip"], Game::Truck => &["scs", "zip"], Game::Minecraft => &["zip", "mcaddon", "mcpack"], Game::AssettoCorsa => &["zip", "kn5"], _ => &["zip"] };
            if kit::command(ui, icon::ARCHIVE, "Open archive", "A packed mod", clean)
                && let Some(path) = kit::pick("Mods", ends)
            {
                self.open_mod(shared, &path);
            }
            if kit::command(ui, icon::ARROW_U_UP_LEFT, "Undo", "Takes the last step back", !self.past.is_empty()) {
                self.undo();
            }
            ui.add_enabled_ui(some && free, |ui| {
                if theme::button(ui, icon::FLOPPY_DISK, "Save", if clean { Kind::Standard } else { Kind::Accent }).clicked() {
                    self.save(shared);
                }
                if theme::button(ui, icon::PACKAGE, "Pack", Kind::Standard).on_hover_text("One file for the game or for sharing").clicked() {
                    self.pack(shared);
                }
            });
            if let Some((page, model)) = self.model()
                && kit::command(ui, icon::CUBE, "View in 3D", "The model of the mod in the full viewer, with scenes, light and weather", true)
            {
                match self.unpacked(&model) {
                    Ok(path) => shared.open_in(page, path),
                    Err(e) => shared.error(e),
                }
            }
            if let Some(root) = self.root.clone()
                && kit::command(ui, icon::FOLDER, "Show", "Update.md and Error.md lie beside the folder of the mod", true)
            {
                (shared.platform.open)(root.as_os_str());
            }
        });
    }

    /// The viewer of the game and the model it shows
    fn model(&self) -> Option<(Page, String)> {
        let (page, end) = match self.game {
            Game::AssettoCorsa | Game::AcEvo => (Page::AcViewer, ".kn5"),
            Game::BeamNg => (Page::BeamViewer, ".dae"),
            Game::Truck => (Page::TruckViewer, ".pim"),
            Game::Minecraft => (Page::MinecraftViewer, ".geo.json"),
            Game::GarrysMod => (Page::GmodViewer, ".smd"),
            Game::Arma => (Page::ArmaViewer, ".p3d"),
            Game::DayZ => (Page::DayzViewer, ".p3d"),
            Game::Cyberpunk => (Page::CyberViewer, ".glb"),
            Game::AcRally => return None,
        };
        let is = |n: &String| n.to_lowercase().ends_with(end);
        let name = self.chosen.clone().filter(is).or_else(|| self.files.iter().filter(|f| is(&f.0) && !f.0.ends_with("collider.kn5")).max_by_key(|f| f.1.len()).map(|f| f.0.clone()))?;
        Some((page, name))
    }

    /// Puts the open state of the mod where the viewer can read it.
    fn unpacked(&self, model: &str) -> Result<PathBuf, String> {
        let folder = crate::store::folder().join("Preview").join(format!("{:?}", self.game)).join(&self.info.id);
        for (name, data) in &self.files {
            let target = folder.join(safe(name).ok_or("A file has no safe name")?);
            if std::fs::metadata(&target).is_ok_and(|m| m.len() == data.len() as u64) && std::fs::read(&target).is_ok_and(|d| d == *data) {
                continue;
            }
            std::fs::create_dir_all(target.parent().unwrap_or(&folder)).map_err(|e| e.to_string())?;
            journal::quiet(|| kit::write_file(&target, data))?;
        }
        Ok(folder.join(model))
    }

    fn open_mod(&mut self, shared: &mut Shared, path: &Path) {
        match load(path) {
            Ok(files) => {
                let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                *self = Self { info: Info { id: id_of(&name), title: name.replace('_', " "), ..Info::default() }, tab: Tab::Files, ..Self::new(self.game) };
                if path.is_dir() {
                    self.saved = files.iter().cloned().collect();
                    self.root = Some(path.into());
                }
                shared.status = format!("{} files", files.len());
                self.problems = Some(check::check(self.game, &files));
                self.files = files;
            }
            Err(e) => shared.error(e),
        }
    }

    fn start(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let about = self.game.about();
        let mut make = None;
        kit::columns(ui, &[0.46, 0.54], |ui, column| {
            ScrollArea::vertical().id_salt(column).auto_shrink(false).show(ui, |ui| {
                if column == 0 {
                    kit::heading(ui, "The mod");
                    let wide = ui.available_width() - 12.0;
                    for (name, value, hint) in [("Name", &mut self.info.title, "My Mod"), ("Short name", &mut self.info.id, "my_mod"), ("Author", &mut self.info.author, "Your name"), ("Version", &mut self.info.version, "1.0"), ("Description", &mut self.info.about, "What it does")] {
                        kit::label(ui, name);
                        kit::text_field(ui, value, wide, hint);
                    }
                    if let Err(e) = self.info.check() {
                        ui.label(RichText::new(format!("{}  {e}", icon::WARNING)).size(12.0));
                    }
                    kit::heading(ui, "Where it goes");
                    ui.label(RichText::new(about.place).size(12.0).color(palette(ui).secondary));
                    kit::heading(ui, "Good to know");
                    ui.label(RichText::new(about.limits).size(12.0).color(palette(ui).secondary));
                    kit::heading(ui, "More about it");
                    for (name, url) in about.links {
                        if theme::link(ui, name, 12.0).clicked() {
                            shared.open_url(url);
                        }
                    }
                    return;
                }
                kit::heading(ui, "Start with");
                let ok = self.info.check().is_ok();
                if !about.car.is_empty() && kit::list_row(ui, false, "A car of Forza or Blender", about.car).clicked() {
                    self.tab = Tab::Car;
                }
                if livery::can(self.game) && kit::list_row(ui, false, "A livery", "Any picture on a vehicle of the game").clicked() {
                    self.tab = Tab::Livery;
                }
                ui.add_enabled_ui(ok, |ui| {
                    for t in templates::of(self.game) {
                        if kit::list_row(ui, false, t.title, t.about).clicked() {
                            make = Some(t);
                        }
                    }
                });
                for area in kinds::Area::ALL {
                    let all: Vec<_> = kinds::of(self.game).iter().enumerate().filter(|k| k.1.area == area).collect();
                    if !all.is_empty() {
                        kit::heading(ui, area.title());
                    }
                    for (i, k) in all {
                        if kit::list_row(ui, false, k.title, k.about).clicked() {
                            self.choose(i);
                            self.tab = Tab::Create;
                        }
                    }
                }
                self.told(ui);
            });
        });
        if let Some(t) = make {
            match (t.make)(&self.info) {
                Ok(made) => {
                    self.take(made);
                    self.chosen = self.files.iter().map(|f| f.0.clone()).find(|n| n.contains(&self.info.id));
                    self.tab = Tab::Files;
                }
                Err(e) => shared.error(e.to_string()),
            }
        }
    }

    fn told(&self, ui: &mut Ui) {
        if !self.notes.is_empty() {
            kit::heading(ui, "Notes");
            for n in &self.notes {
                ui.label(RichText::new(format!("{}  {n}", icon::INFO)).size(12.0).color(palette(ui).secondary));
            }
        }
    }

    fn convert(&mut self, ui: &mut Ui, shared: &mut Shared) {
        kit::columns(ui, &[0.64, 0.36], |ui, column| {
            if column == 0 {
                let rect = ui.available_rect_before_wrap();
                if self.stage.view.is_none() {
                    ui.painter().rect_filled(rect, 10.0, egui::Color32::from_rgb(0x12, 0x12, 0x15));
                    theme::empty_state(ui, rect, icon::CAR, "No car open", "Open a car ZIP of Forza, or a .glb, .fbx or .obj.", "Use only cars you made or may use.");
                } else {
                    self.stage.show(ui, rect, shared.gpu.as_ref());
                }
                return;
            }
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                let wide = vec2(ui.available_width() - 10.0, 30.0);
                if theme::sized_button(ui, icon::FILE_ZIP, "Open car", Kind::Standard, wide).clicked()
                    && let Some(path) = kit::pick("Cars", &["zip", "modelbin", "glb", "gltf", "fbx", "obj", "dff", "yft", "wft", "kn5"])
                {
                    self.read_car(ui.ctx(), path);
                }
                if theme::sized_button(ui, icon::FOLDER_OPEN, "Open car folder", Kind::Standard, wide).clicked()
                    && let Some(path) = rfd::FileDialog::new().pick_folder()
                {
                    self.read_car(ui.ctx(), path);
                }
                kit::heading(ui, "Name");
                kit::text_field(ui, &mut self.info.title, wide.x - 10.0, "Name for players");
                kit::text_field(ui, &mut self.info.id, wide.x - 10.0, "Short name");
                kit::heading(ui, "Place");
                ui.add(egui::Slider::new(&mut self.order.scale, 0.01..=10.0).logarithmic(true).text("Size"));
                ui.horizontal(|ui| {
                    ui.label("Turn");
                    for (i, name) in ["0°", "90°", "180°", "270°"].iter().enumerate() {
                        ui.selectable_value(&mut self.order.turn, i as u8, *name);
                    }
                });
                kit::heading(ui, "Detail");
                ui.add(egui::Slider::new(&mut self.order.most, 2_000..=400_000).logarithmic(true).text("Triangles at most"));
                egui::ComboBox::from_label("Largest texture").selected_text(format!("{} pixels", self.order.texture)).show_ui(ui, |ui| {
                    for size in [256, 512, 1024, 2048, 4096] {
                        ui.selectable_value(&mut self.order.texture, size, format!("{size} pixels"));
                    }
                });
                ui.add_space(8.0);
                let busy = self.reading.is_some() || self.working.is_some();
                ui.add_enabled_ui(!busy && self.loaded.is_some() && self.info.check().is_ok(), |ui| {
                    let auto = theme::sized_button(ui, icon::MAGIC_WAND, "Auto Car", Kind::Accent, vec2(wide.x, 36.0)).on_hover_text("Converts, repairs, checks, saves and packs in one go").clicked();
                    if auto {
                        self.auto = rfd::FileDialog::new().set_title("Where should the mod go? It gets a folder of its own").pick_folder();
                    }
                    let only = theme::sized_button(ui, icon::HAMMER, "Only convert", Kind::Standard, wide).on_hover_text("Puts the car into the open mod, to change it before saving").clicked();
                    if (only || self.auto.is_some() && auto) && let Some(loaded) = self.loaded.clone() {
                        let (game, info, order) = (self.game, self.info.clone(), self.order.clone());
                        self.working = Some(Job::start(ui.ctx(), move || {
                            let car = car_source::gather(&loaded, &order)?;
                            game.car(&car, &info).map_err(|e| e.to_string())
                        }));
                    }
                });
                if busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(if self.working.is_some() { "Converting" } else { "Reading the car" });
                    });
                }
                ui.label(RichText::new(self.game.about().car).size(12.0).color(palette(ui).secondary));
                self.told(ui);
            });
        });
    }

    /// The rest of Auto Car, once the car is converted
    fn finish(&mut self, shared: &mut Shared, folder: &Path) {
        let result = self.complete(folder);
        match result {
            Ok(target) => shared.saved(&target),
            Err(e) => {
                journal::errors(&folder.join(&self.info.id), &[journal::Entry::failure(&e, "")], true);
                shared.error(e);
            }
        }
    }

    fn complete(&mut self, folder: &Path) -> Result<PathBuf, String> {
        self.done = vec![format!("{} files made from the car", self.files.len())];
        self.mend();
        let root = folder.join(&self.info.id);
        self.store(&root)?;
        self.root = Some(root.clone());
        let (ending, data) = self.game.pack(&self.files, &self.info).map_err(|e| e.to_string())?;
        let target = folder.join(format!("{}.{ending}", self.info.id));
        kit::write_file(&target, &data)?;
        self.done.push(format!("Saved to {}", root.display()));
        self.done.push(format!("Packed as {}, {} KB", kit::file_name(&target), data.len().div_ceil(1024)));
        journal::update(&root, &self.done.iter().map(|d| format!("- Auto Car: {d}")).collect::<Vec<_>>());
        self.problems = Some(check::check(self.game, &self.files));
        self.tab = Tab::Check;
        Ok(target)
    }

    /// Repairs what can be repaired without a question.
    fn mend(&mut self) {
        let mut files = self.files.clone();
        let done = repair::repair(self.game, &self.info, &mut files);
        if done.is_empty() {
            return;
        }
        // One step for undo: what is gone, what is new, what is different
        let old: BTreeMap<String, Vec<u8>> = std::mem::take(&mut self.files).into_iter().collect();
        let mut step: Vec<(String, Option<Vec<u8>>)> = Vec::new();
        for (name, data) in &files {
            match old.get(name) {
                Some(d) if d == data => {}
                Some(d) => step.push((name.clone(), Some(d.clone()))),
                None => step.push((name.clone(), None)),
            }
        }
        step.extend(old.into_iter().filter(|o| !files.iter().any(|f| f.0 == o.0)).map(|(n, d)| (n, Some(d))));
        self.files = files;
        self.step(step);
        self.done.extend(done);
    }

    fn read_car(&mut self, ctx: &egui::Context, path: PathBuf) {
        if self.files.is_empty() {
            let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            (self.info.id, self.info.title) = (id_of(&name), name.replace('_', " "));
        }
        (self.car, self.loaded) = (Some(path.clone()), None);
        self.stage.clear();
        self.reading = Some(Job::start(ctx, move || {
            let read = || loader::load(&path, &|_| {}).map_err(|e| e.to_string());
            std::thread::scope(|s| {
                let other = s.spawn(read);
                let one = read();
                Ok((one?, other.join().map_err(|_| "The car could not be read".to_owned())??))
            })
        }));
    }

    fn choose(&mut self, kind: usize) {
        self.kind = kind;
        self.base = kinds::of(self.game)[kind].base.map_or(String::new(), |b| b.1[0].to_owned());
    }

    /// Models, characters, clothes, looks, weapons and items
    fn create(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let all = kinds::of(self.game);
        let Some(kind) = all.get(self.kind) else { return };
        if self.base.is_empty() && kind.base.is_some() {
            self.choose(self.kind);
        }
        kit::columns(ui, &[0.28, 0.42, 0.3], |ui, column| {
            if column == 1 {
                let rect = ui.available_rect_before_wrap();
                if kind.model {
                    if self.stage.view.is_none() {
                        ui.painter().rect_filled(rect, 10.0, egui::Color32::from_rgb(0x12, 0x12, 0x15));
                        theme::empty_state(ui, rect, icon::CUBE, "No model open", "Open a .glb, .fbx, .obj or a model of another game.", "Use only models you made or may use.");
                    } else {
                        self.stage.show(ui, rect, shared.gpu.as_ref());
                    }
                } else {
                    if self.shown.is_none() && let Ok(p) = self.look.image() {
                        self.shown = Some(texture(ui.ctx(), "look", &p));
                    }
                    if let Some(t) = &self.shown {
                        let size = t.resolution_vec2();
                        ui.add(egui::Image::new(t).fit_to_exact_size(size * ((rect.width() - 12.0) / size.x).min((rect.height() - 12.0) / size.y)));
                    }
                }
                return;
            }
            ScrollArea::vertical().id_salt(column).auto_shrink(false).show(ui, |ui| {
                if column == 0 {
                    for area in kinds::Area::ALL {
                        let list: Vec<_> = all.iter().enumerate().filter(|k| k.1.area == area).collect();
                        if !list.is_empty() {
                            kit::heading(ui, area.title());
                        }
                        for (i, k) in list {
                            if kit::list_row(ui, self.kind == i, k.title, k.about).on_hover_text(k.about).clicked() {
                                self.choose(i);
                            }
                        }
                    }
                    return;
                }
                let wide = vec2(ui.available_width() - 10.0, 30.0);
                ui.label(strong(kind.title, 15.0));
                kit::label(ui, kind.about);
                if kind.model {
                    kit::heading(ui, "Model");
                    if theme::sized_button(ui, icon::CUBE, "Open model", Kind::Standard, wide).clicked()
                        && let Some(path) = kit::pick("Models", &["glb", "gltf", "fbx", "obj", "zip", "modelbin", "dff", "yft", "wft", "kn5", "dae", "smd", "p3d"])
                    {
                        self.read_car(ui.ctx(), path);
                    }
                    ui.add(egui::Slider::new(&mut self.order.scale, 0.01..=10.0).logarithmic(true).text("Size"));
                    ui.horizontal(|ui| {
                        ui.label("Turn");
                        for (i, name) in ["0°", "90°", "180°", "270°"].iter().enumerate() {
                            ui.selectable_value(&mut self.order.turn, i as u8, *name);
                        }
                    });
                    ui.add(egui::Slider::new(&mut self.order.most, 500..=400_000).logarithmic(true).text("Triangles at most"));
                }
                if kind.picture {
                    kit::heading(ui, "Color, material or picture");
                    if self.look.show(ui, wide.x, true) {
                        self.shown = None;
                    }
                }
                if let Some((ask, answers)) = kind.base {
                    kit::heading(ui, ask);
                    kit::text_field(ui, &mut self.base, wide.x - 10.0, "Name in the game");
                    theme::menu(ui, icon::LIST, "Known ones", 28.0, |ui| {
                        for a in answers {
                            if theme::menu_item(ui, icon::DOT, a).clicked() {
                                self.base = (*a).to_owned();
                            }
                        }
                    });
                }
                kit::heading(ui, "Name");
                kit::text_field(ui, &mut self.info.title, wide.x - 10.0, "Name for players");
                kit::text_field(ui, &mut self.info.id, wide.x - 10.0, "Short name");
                ui.add_space(8.0);
                let busy = self.reading.is_some() || self.working.is_some();
                let ready = !busy && (!kind.model || self.loaded.is_some()) && self.info.check().is_ok();
                ui.add_enabled_ui(ready, |ui| {
                    if theme::sized_button(ui, icon::HAMMER, "Make it", Kind::Accent, vec2(wide.x, 36.0)).clicked() {
                        let (loaded, order, info, look, base) = (self.loaded.clone().filter(|_| kind.model), self.order.clone(), self.info.clone(), self.look.clone(), self.base.trim().to_owned());
                        self.working = Some(Job::start(ui.ctx(), move || {
                            let model = loaded.map(|l| car_source::gather(&l, &order)).transpose()?;
                            let picture = look.image()?;
                            kinds::make(kind, &kinds::Input { info: &info, model: model.as_ref(), picture: &picture, base: &base }).map_err(|e| e.to_string())
                        }));
                    }
                });
                if busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(if self.working.is_some() { "Working" } else { "Reading the model" });
                    });
                }
                kit::label(ui, "The files go into the open mod, so one mod can hold several things. Check and Pack work on all of them.");
                self.told(ui);
            });
        });
    }

    fn liveries(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let wide = 380.0;
            kit::heading(ui, "Vehicle");
            ui.horizontal(|ui| {
                kit::text_field(ui, &mut self.livery.vehicle, wide, "Name in the game");
                theme::menu(ui, icon::CAR, "Known ones", 28.0, |ui| {
                    for v in livery::vehicles(self.game) {
                        if theme::menu_item(ui, icon::CAR, v).clicked() {
                            self.livery.vehicle = (*v).to_owned();
                        }
                    }
                });
            });
            if self.game == Game::AssettoCorsa {
                kit::heading(ui, "Texture in the model");
                kit::text_field(ui, &mut self.livery.texture, wide, "Such as Skin_00.dds");
                kit::label(ui, "The name is in the other skins of the car, and in its .kn5.");
            }
            kit::heading(ui, "Picture");
            kit::label(ui, "Any picture, laid out like the template of the vehicle. It becomes a square with sides the game takes.");
            let texts = if self.game == Game::AcRally { &["Choose the paint", "Choose the window banner"][..] } else { &["Choose the picture"][..] };
            for (i, text) in texts.iter().enumerate() {
                let shown = self.images[i].as_ref().map_or_else(|| (*text).to_owned(), |p| kit::file_name(p));
                if theme::sized_button(ui, icon::IMAGE, &shown, Kind::Standard, vec2(wide, 30.0)).clicked()
                    && let Some(path) = kit::pick("Pictures", &["png", "jpg", "jpeg", "webp", "bmp", "tga", "dds", "swatchbin"])
                {
                    self.images[i] = Some(path);
                }
            }
            if self.images[0].is_none() {
                kit::label(ui, "Or without a picture, one color or material for the whole vehicle:");
                self.look.show(ui, wide, false);
            }
            kit::heading(ui, "Color");
            ui.horizontal(|ui| {
                ui.color_edit_button_rgb(&mut self.livery.color);
                kit::label(ui, "For the parts the picture does not cover");
            });
            if self.game == Game::AcRally {
                ui.checkbox(&mut self.livery.stickers, "The game adds names, numbers and plates");
            }
            kit::heading(ui, "Name");
            kit::text_field(ui, &mut self.info.title, wide, "Name for players");
            kit::text_field(ui, &mut self.info.id, wide, "Short name");
            ui.add_space(8.0);
            ui.add_enabled_ui(self.info.check().is_ok(), |ui| {
                if theme::sized_button(ui, icon::HAMMER, "Make the livery", Kind::Accent, vec2(wide, 36.0)).clicked() {
                    match self.make_livery() {
                        Ok(made) => {
                            self.take(made);
                            shared.status = "The livery is in the mod".into();
                        }
                        Err(e) => shared.error(e),
                    }
                }
            });
            self.told(ui);
        });
    }

    fn make_livery(&self) -> Result<Made, String> {
        let read = |p: &Option<PathBuf>| p.as_ref().map(|p| loader::read_logo(p, false)).transpose();
        let paint = match read(&self.images[0])? {
            Some(p) => p,
            None => Look { picture: None, ..self.look.clone() }.image()?,
        };
        livery::make(self.game, &self.info, &self.livery, &paint, read(&self.images[1])?.as_ref()).map_err(|e| e.to_string())
    }

    fn look(&mut self, ctx: &egui::Context) {
        let Some((name, data)) = self.chosen.as_ref().and_then(|c| self.files.iter().find(|f| f.0 == *c)) else { return };
        let end = name.rsplit('.').next().unwrap_or("").to_lowercase();
        self.preview = if PICTURES.contains(&end.as_str()) {
            seen(name, data).map_or(Preview::None, |p| Preview::Picture(texture(ctx, name, &p)))
        } else if end == "kn5" {
            Kn5::read(data).map_or(Preview::None, |k| Preview::Model(k.materials.iter().map(|m| format!("{}: {}", m.name, m.textures.iter().map(|t| t.2.as_str()).collect::<Vec<_>>().join(", "))).collect(), k.textures.iter().map(|t| (t.0.clone(), t.1.len())).collect()))
        } else if data.len() < 4 << 20 && !data.contains(&0) {
            String::from_utf8(data.clone()).map_or(Preview::None, Preview::Text)
        } else {
            Preview::None
        };
    }

    fn list(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.horizontal_wrapped(|ui| {
            if kit::command(ui, icon::PLUS, "Add files", "They go into the folder of the chosen file", true) {
                let folder = self.chosen.as_ref().and_then(|c| c.rsplit_once('/')).map_or(String::new(), |c| format!("{}/", c.0));
                let mut new = Vec::new();
                for path in rfd::FileDialog::new().pick_files().unwrap_or_default() {
                    match std::fs::read(&path) {
                        Ok(data) => new.push((format!("{folder}{}", kit::file_name(&path)), data)),
                        Err(e) => shared.error(format!("{}: {e}", path.display())),
                    }
                }
                if !new.is_empty() {
                    self.put(new);
                }
            }
            if kit::command(ui, icon::PENCIL_SIMPLE, "Move", "Another name or folder", self.chosen.is_some()) {
                self.rename.clone_from(&self.chosen);
            }
            if kit::command(ui, icon::TRASH, "Remove", "Takes the file out of the mod", self.chosen.is_some()) && let Some(name) = self.chosen.take() {
                self.remove(&name);
            }
            if kit::command(ui, icon::EXPORT, "Save as", "Saves the chosen file", self.chosen.is_some())
                && let Some((name, data)) = self.chosen.as_ref().and_then(|c| self.files.iter().find(|f| f.0 == *c))
                && let Some(folder) = rfd::FileDialog::new().pick_folder()
            {
                let target = folder.join(name.rsplit('/').next().unwrap_or(name));
                match kit::write_file(&target, data) {
                    Ok(()) => shared.saved(&target),
                    Err(e) => shared.error(e),
                }
            }
        });
        kit::search_field(ui, &mut self.search, "Search files");
        let words = self.search.to_lowercase();
        let found: Vec<&(String, Vec<u8>)> = self.files.iter().filter(|f| f.0.to_lowercase().contains(&words)).collect();
        let mut click = None;
        ScrollArea::vertical().id_salt("files").auto_shrink(false).show_rows(ui, 42.0, found.len(), |ui, range| {
            for (name, data) in &found[range] {
                let (folder, short) = name.rsplit_once('/').unwrap_or(("", name));
                let changed = if self.saved.get(name) == Some(data) { "" } else { "  ·  not saved" };
                if kit::list_row(ui, self.chosen.as_ref() == Some(name), short, &format!("{folder}  ·  {} KB{changed}", data.len().div_ceil(1024))).on_hover_text(name).clicked() {
                    click = Some(name.clone());
                }
            }
        });
        if let Some(name) = click {
            self.chosen = Some(name);
            self.preview = Preview::None;
            self.look(ui.ctx());
        }
    }

    fn editor(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let Some(name) = self.chosen.clone() else {
            let rect = ui.available_rect_before_wrap();
            return theme::empty_state(ui, rect, icon::FILE_CODE, "No file chosen", "Text files can be edited, pictures replaced.", "Models open in the 3D viewer.");
        };
        if matches!(self.preview, Preview::None) {
            self.look(ui.ctx());
        }
        ui.label(strong(name.rsplit('/').next().unwrap_or(&name), 14.0));
        let end = name.rsplit('.').next().unwrap_or("").to_lowercase();
        let mut new: Option<Vec<u8>> = None;
        match &mut self.preview {
            Preview::Text(text) => {
                let language = if ["json", "jbeam", "mcmeta", "xl", "yaml", "sii", "cpp", "reds", "py", "js"].contains(&end.as_str()) { Language::Plain } else { Language::of(&name) };
                if code::edit(ui, "game-file", text, language) && let Some(f) = self.files.iter_mut().find(|f| f.0 == name) {
                    // Typing in one file is one step.
                    let old = std::mem::replace(&mut f.1, text.clone().into_bytes());
                    if self.past.last().is_none_or(|s| s.len() != 1 || s[0].0 != name || s[0].1.is_none()) {
                        self.past.push(vec![(name.clone(), Some(old))]);
                    }
                    self.problems = None;
                }
            }
            Preview::Picture(texture) => {
                let writes = ["png", "dds", "paa", "vtf"].contains(&end.as_str());
                ui.horizontal(|ui| {
                    self.look.show(ui, 180.0, false);
                    if kit::command(ui, icon::PAINT_BUCKET, "Paint", "A color tints the picture, a material covers it", writes)
                        && let Some(old) = self.files.iter().find(|f| f.0 == name).and_then(|f| seen(&name, &f.1))
                    {
                        match packed(&end, &self.look.over(&old)) {
                            Ok(data) => new = Some(data),
                            Err(e) => shared.error(e),
                        }
                    }
                });
                if kit::command(ui, icon::IMAGE, "Replace", "Any picture", writes)
                    && let Some(path) = kit::pick("Pictures", &["png", "jpg", "jpeg", "webp", "bmp", "tga", "dds", "swatchbin"])
                {
                    let made = loader::read_logo(&path, false).and_then(|p| packed(&end, &p));
                    match made {
                        Ok(data) => new = Some(data),
                        Err(e) => shared.error(e),
                    }
                }
                let room = ui.available_size() - vec2(12.0, 12.0);
                let size = texture.resolution_vec2();
                ui.add(egui::Image::new(&*texture).fit_to_exact_size(size * (room.x / size.x).min(room.y / size.y).min(2.0)));
            }
            Preview::Model(materials, textures) => {
                ui.horizontal(|ui| {
                    for (page, symbol, text) in [(Page::AcStudio, icon::PAINT_BUCKET, "Open in the studio")] {
                        if kit::command(ui, symbol, text, "As it was saved last", self.root.is_some() && self.saved.contains_key(&name)) && let Some(root) = &self.root {
                            shared.open_in(page, root.join(&name));
                        }
                    }
                });
                ScrollArea::vertical().id_salt("model").auto_shrink(false).show(ui, |ui| {
                    kit::heading(ui, "Materials and their textures");
                    materials.iter().for_each(|m| { ui.label(RichText::new(m).size(12.0)); });
                    kit::heading(ui, "Textures");
                    textures.iter().for_each(|t| { ui.label(RichText::new(format!("{}, {} KB", t.0, t.1.div_ceil(1024))).size(12.0)); });
                });
            }
            Preview::None => {
                let rect = ui.available_rect_before_wrap();
                theme::empty_state(ui, rect, icon::FILE, "No preview for this file", "It stays in the mod as it is.", "Save it to open it in another program.");
            }
        }
        if let Some(data) = new {
            self.put(vec![(name, data)]);
        }
    }

    fn checks(&mut self, ui: &mut Ui) {
        if kit::command(ui, icon::MAGIC_WAND, "Repair automatically", "Puts right what needs no decision. Undo takes it back", !self.files.is_empty()) {
            self.done.clear();
            self.mend();
            if self.done.is_empty() {
                self.done.push("Nothing to repair by itself".into());
            }
        }
        for line in &self.done {
            ui.label(RichText::new(format!("{}  {line}", icon::CHECK)).size(12.0));
        }
        let (game, files) = (self.game, &self.files);
        let list = self.problems.get_or_insert_with(|| check::check(game, files));
        let errors = list.iter().filter(|p| p.error).count();
        ui.label(strong(if list.is_empty() { format!("{}  No problems found", icon::CHECK_CIRCLE) } else { format!("{errors} errors, {} warnings", list.len() - errors) }, 15.0));
        kit::label(ui, "With every save and every pack this list goes into Error.md beside the mod, and the changes into Update.md.");
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| problems(ui, list));
    }

    fn dialogs(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let Some(name) = &mut self.rename else { return };
        let taken = self.files.iter().any(|f| f.0 == *name);
        let Some(yes) = kit::dialog(ctx, "Move", "Move", safe(name).is_some() && !taken, |ui| {
            kit::text_field(ui, name, 520.0, "Folder and name");
        }) else { return };
        let (new, old) = (self.rename.take().and_then(|n| safe(&n)), self.chosen.clone());
        if let (true, Some(new), Some(i)) = (yes, new, old.and_then(|o| self.files.iter().position(|f| f.0 == o))) {
            let (before, data) = self.files.remove(i);
            self.files.push((new.clone(), data.clone()));
            self.step(vec![(before, Some(data)), (new.clone(), None)]);
            shared.status = format!("Now {new}");
            self.chosen = Some(new);
        }
    }
}

impl ToolPage for GamePage {
    fn open(&mut self, ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        let is = |ends: &[&str]| ends.iter().any(|e| kit::has_extension(&path, e));
        let forza = path.is_dir() && ["scene", "Scene"].iter().any(|s| path.join(s).is_dir()) || kit::has_extension(&path, "zip") && Archive::open(&path).is_ok_and(|a| a.entries.iter().any(|e| e.name.to_lowercase().ends_with(".carbin")));
        if forza || is(&["modelbin", "glb", "gltf", "fbx", "obj", "dff", "yft", "wft"]) {
            if self.game.about().car.is_empty() {
                return shared.error("This game takes liveries, but no new cars yet");
            }
            self.tab = Tab::Car;
            return self.read_car(ctx, path);
        }
        if !self.files.is_empty() && self.dirty() {
            return shared.error("Save the open mod first, or take the changes back");
        }
        self.open_mod(shared, &path);
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(result) = self.reading.as_ref().and_then(Job::poll) {
            self.reading = None;
            match result.and_then(|r| r) {
                Ok((shown, kept)) => {
                    self.stage.show_loaded(shown);
                    self.loaded = Some(Arc::new(kept));
                }
                Err(e) => shared.error(e),
            }
        }
        if let Some(result) = self.working.as_ref().and_then(Job::poll) {
            self.working = None;
            match result.and_then(|r| r) {
                Ok(made) => {
                    shared.status = format!("{} files made", made.files.len());
                    self.take(made);
                    if let Some(folder) = self.auto.take() {
                        self.finish(shared, &folder);
                    }
                }
                Err(e) => {
                    self.auto = None;
                    shared.error(e);
                }
            }
        }
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            theme::page_header(ui, self.game.about().title, "Templates, cars, liveries, files, checks and packing in one place.", |_| {});
            self.commands(ui, shared);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let count = self.problems.as_ref().map_or(0, Vec::len);
                for (tab, name) in [(Tab::Start, "Start".to_owned()), (Tab::Car, "Car".into()), (Tab::Create, "Create".into()), (Tab::Livery, "Livery".into()), (Tab::Files, format!("Files ({})", self.files.len())), (Tab::Check, if count > 0 { format!("Check ({count})") } else { "Check".into() }), (Tab::Tools, "Tools".into())] {
                    if (tab != Tab::Car || !self.game.about().car.is_empty()) && (tab != Tab::Livery || livery::can(self.game)) && (tab != Tab::Create || !kinds::of(self.game).is_empty()) && kit::pivot(ui, self.tab == tab, &name) {
                        self.tab = tab;
                    }
                }
            });
            ui.add_space(6.0);
            match self.tab {
                Tab::Start => self.start(ui, shared),
                Tab::Car => self.convert(ui, shared),
                Tab::Create => self.create(ui, shared),
                Tab::Livery => self.liveries(ui, shared),
                Tab::Tools => { ScrollArea::vertical().auto_shrink(false).show(ui, |ui| programs::list(ui, shared, tools::of(self.game), self.root.as_deref())); }
                Tab::Files => kit::columns(ui, &[0.36, 0.64], |ui, column| if column == 0 { self.list(ui, shared) } else { self.editor(ui, shared) }),
                Tab::Check => self.checks(ui),
            }
        });
        self.dialogs(ui.ctx(), shared);
    }

    #[cfg(test)]
    fn demo(&mut self, what: &str) {
        let folder = std::env::temp_dir().join(format!("torqsmith-demo-{}-{:?}", std::process::id(), self.game));
        let car = car_source::gather(&crate::studio::sa::load(&crate::studio::sa::sample(&folder)).unwrap(), &Order::default()).unwrap();
        self.info = Info { id: "box_car".into(), title: "Box Car".into(), ..Info::default() };
        let made = self.game.car(&car, &self.info).or_else(|_| (templates::of(self.game)[0].make)(&self.info)).unwrap();
        self.take(made);
        self.tab = match what { "car" => Tab::Car, "livery" => Tab::Livery, "create" => Tab::Create, "tools" => Tab::Tools, "files" => Tab::Files, "check" => Tab::Check, _ => Tab::Start };
        self.chosen = self.files.iter().map(|f| f.0.clone()).find(|n| ["lua", "json", "sii", "ini", "cpp", "yaml", "jbeam"].iter().any(|e| n.ends_with(e)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mod_is_saved_changed_and_opened_again() {
        let folder = std::env::temp_dir().join(format!("torqsmith-games-{}", std::process::id()));
        for game in Game::ALL.into_iter().filter(|g| !templates::of(*g).is_empty()) {
            let mut page = GamePage::new(game);
            page.info.id = "my_test".into();
            page.take((templates::of(game)[0].make)(&page.info).unwrap());
            assert!(page.problems.as_ref().unwrap().iter().all(|p| !p.error) && page.dirty());
            let root = folder.join(format!("{game:?}")).join("my_test");
            page.store(&root).unwrap();
            page.root = Some(root.clone());
            assert!(!page.dirty());
            let first = page.files[0].0.clone();
            page.remove(&first);
            page.store(&root).unwrap();
            assert!(!root.join(&first).exists());
            page.undo();
            page.store(&root).unwrap();
            assert_eq!(load(&root).unwrap(), page.files);
            let (ending, data) = game.pack(&page.files, &page.info).unwrap();
            let packed = folder.join(format!("{game:?}.{ending}"));
            std::fs::write(&packed, data).unwrap();
            assert!(!load(&packed).unwrap().is_empty(), "{game:?}");
        }
        // Every converted model can be looked at
        for game in Game::ALL.into_iter().filter(|g| !g.about().car.is_empty()) {
            let mut page = GamePage::new(game);
            page.demo("car");
            let (_, model) = page.model().unwrap();
            let root = folder.join(format!("{game:?}-car"));
            page.store(&root).unwrap();
            let loaded = loader::load(&root.join(&model), &|_| {}).unwrap_or_else(|e| panic!("{game:?}: {e}"));
            assert!(!loaded.scene.models.is_empty() && loaded.warnings.is_empty(), "{game:?} {:?}", loaded.warnings);
        }
        // Colors go onto the textures of every game
        for end in ["png", "dds", "paa", "vtf"] {
            let look = Look { color: [255, 0, 0], ..Look::default() };
            let white = Image { width: 32, height: 32, rgba: vec![255; 4096] };
            let again = seen(&format!("a.{end}"), &packed(end, &look.over(&white)).unwrap()).unwrap();
            assert!(again.rgba[0] > 240 && again.rgba[1] < 12, "{end}");
        }
        // Auto Car, from a converted car to the packed mod
        let mut page = GamePage::new(Game::BeamNg);
        page.demo("car");
        page.complete(&folder.join("auto")).unwrap();
        assert!(folder.join("auto/box_car.zip").is_file() && folder.join("auto/box_car/vehicles/box_car/box_car.jbeam").is_file());
        assert!(page.problems.as_ref().unwrap().iter().all(|p| !p.error) && page.tab == Tab::Check);
        std::fs::remove_dir_all(folder).unwrap();
        assert!(safe("../a").is_none() && safe("a/../b").is_none() && safe("C:/x").is_none());
        assert_eq!((safe("\\a\\b").unwrap(), id_of("911 Turbo S '23"), id_of("23")), ("a/b".into(), "turbo_s_23".into(), "my_mod".into()));
    }

    /// A real car through every converter: TORQSMITH_CAR=<file or folder> TORQSMITH_OUT=<folder>
    #[test]
    #[ignore = "needs a car"]
    fn a_real_car_for_every_game() {
        let (Some(path), Some(out)) = (std::env::var_os("TORQSMITH_CAR").map(PathBuf::from), std::env::var_os("TORQSMITH_OUT").map(PathBuf::from)) else { return };
        let start = std::time::Instant::now();
        let loaded = Arc::new(loader::load(&path, &|_| {}).unwrap());
        eprintln!("read in {:?}", start.elapsed());
        std::thread::scope(|s| {
            for game in Game::ALL.into_iter().filter(|g| !g.about().car.is_empty()) {
                let (loaded, out) = (loaded.clone(), &out);
                s.spawn(move || {
                    let start = std::time::Instant::now();
                    let mut page = GamePage::new(game);
                    page.info = Info { id: "p911".into(), title: "911 Turbo S".into(), ..Info::default() };
                    let car = car_source::gather(&loaded, &page.order).unwrap();
                    page.take(game.car(&car, &page.info).unwrap());
                    let folder = out.join(format!("{game:?}"));
                    std::fs::create_dir_all(&folder).unwrap();
                    page.complete(&folder).unwrap();
                    let errors: Vec<_> = page.problems.iter().flatten().filter(|p| p.error).collect();
                    let (_, model) = page.model().unwrap();
                    let again = loader::load(&folder.join("p911").join(&model), &|_| {}).unwrap();
                    let size: usize = page.files.iter().map(|f| f.1.len()).sum();
                    let count: usize = again.scene.models.iter().flat_map(|m| &m.model.meshes).map(|m| m.indices.len() / 3).sum();
                    eprintln!("{game:?}: {} files, {} MB, {} triangles, shown again {count}, errors {errors:?}, notes {:?}, warnings {:?}, {:?}", page.files.len(), size >> 20, car.triangles(), page.notes, again.warnings, start.elapsed());
                    assert!(errors.is_empty() && count > 0);
                });
            }
        });
    }
}
