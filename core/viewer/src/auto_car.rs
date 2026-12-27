//! Auto Car for GTA V and GTA IV: any car becomes a finished mod with one press. A car that is already one of the
//! game is checked, completed and packed.

use crate::{
    app::Shared,
    car_source::{self, Order},
    data::Page,
    journal,
    kit::{self, Job, ToolPage},
    loader,
    stage::Stage,
    studio,
    theme::{self, Kind, palette, strong},
    view::SCENES,
};
use eframe::egui::{self, RichText, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;
use torqsmith_formats::{
    donor,
    games::{self, check::Problem},
    gtaiv, gtav::{self, auto, fivem},
};
use std::{collections::BTreeSet, path::{Path, PathBuf}, sync::Arc};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Five,
    Four,
}

impl Target {
    fn end(self) -> &'static str {
        if self == Self::Five { "yft" } else { "wft" }
    }
    fn title(self) -> &'static str {
        if self == Self::Five { "GTA 5 Auto Car" } else { "GTA 4 Auto Car" }
    }
}

#[derive(Clone)]
struct Choice {
    car: PathBuf,
    base: Option<PathBuf>,
    name: String,
    title: String,
    order: Order,
    folder: PathBuf,
    /// A car that is read and painted already
    ready: Option<Arc<torqsmith_formats::car::Car>>,
}

#[derive(Default)]
struct Report {
    done: Vec<String>,
    problems: Vec<Problem>,
    folder: PathBuf,
    /// The model, to look at
    model: Option<PathBuf>,
}

pub struct AutoCar {
    target: Target,
    car: Option<PathBuf>,
    base: Option<PathBuf>,
    name: String,
    title: String,
    order: Order,
    stage: Stage,
    reading: Option<Job<Result<loader::Loaded, String>>>,
    working: Option<Job<Result<Report, String>>>,
    report: Option<Report>,
}

fn of_game(path: &Path, target: Target) -> Option<PathBuf> {
    if kit::has_extension(path, target.end()) {
        return Some(path.into());
    }
    if !path.is_dir() {
        return None;
    }
    let mut found: Vec<PathBuf> = files(path).into_iter().filter(|p| kit::has_extension(p, target.end()) && !kit::file_name(p).to_lowercase().ends_with("_hi.yft")).collect();
    found.sort();
    found.into_iter().next()
}

fn files(folder: &Path) -> Vec<PathBuf> {
    let (mut out, mut folders) = (Vec::new(), vec![(folder.to_owned(), 0)]);
    while let Some((folder, depth)) = folders.pop() {
        for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() && depth < 6 => folders.push((e.path(), depth + 1)),
                Ok(t) if t.is_file() => out.push(e.path()),
                _ => {}
            }
        }
    }
    out
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn made(c: &Choice, target: Target) -> Result<Report, String> {
    let own = of_game(&c.car, target);
    let mut report = if target == Target::Five { five(c, own)? } else { four(c, own)? };
    let mut lines: Vec<String> = report.done.iter().map(|d| format!("- {d}")).collect();
    lines.insert(0, format!("- Built with Auto Car from {}", kit::file_name(&c.car)));
    let entries: Vec<journal::Entry> = report.problems.iter().map(|p| journal::Entry::new(p.error, &p.title, &p.file, &p.cause, &p.solution)).collect();
    journal::update(&report.folder, &lines);
    journal::errors(&report.folder, &entries, false);
    report.done.push(format!("Saved to {}", report.folder.display()));
    Ok(report)
}

/// Puts a car from the studio onto one of the game and gives the model of the finished mod.
pub fn build(target: Target, car: torqsmith_formats::car::Car, base: &Path, name: &str, title: &str, folder: &Path) -> Result<Vec<PathBuf>, String> {
    let c = Choice { car: base.into(), base: Some(base.into()), name: name.into(), title: title.into(), order: Order::default(), folder: folder.into(), ready: Some(Arc::new(car)) };
    let report = if target == Target::Five { five(&c, None)? } else { four(&c, None)? };
    let mut out = files(&report.folder);
    let model = report.model.ok_or("No model was made")?;
    out.retain(|f| *f != model);
    out.insert(0, model);
    Ok(out)
}

fn converted(c: &Choice) -> Result<Arc<torqsmith_formats::car::Car>, String> {
    if let Some(ready) = &c.ready {
        return Ok(ready.clone());
    }
    let loaded = loader::load(&c.car, &|_| {}).map_err(|e| e.to_string())?;
    car_source::gather(&loaded, &c.order).map(Arc::new)
}

fn put(folder: &Path, name: &str, data: &[u8]) -> Result<(), String> {
    let target = folder.join(name);
    std::fs::create_dir_all(target.parent().unwrap_or(folder)).map_err(|e| e.to_string())?;
    journal::quiet(|| kit::write_file(&target, data))
}

fn five(c: &Choice, own: Option<PathBuf>) -> Result<Report, String> {
    let mut report = Report { folder: c.folder.join(&c.name), ..Report::default() };
    let mut all: Vec<(String, Vec<u8>)> = Vec::new();
    let mut lights = None;
    if let Some(own) = &own {
        let list = if c.car.is_dir() { files(&c.car) } else {
            // Beside a single model there can be other cars, so only what carries its name comes along.
            let stem = own.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
            files_beside(own).into_iter().filter(|p| { let n = kit::file_name(p).to_lowercase(); n.starts_with(&format!("{stem}.")) || n.starts_with(&format!("{stem}_hi.")) || n.starts_with(&format!("{stem}+hi.")) || n.ends_with(".meta") }).collect()
        };
        let mut seen = BTreeSet::new();
        for path in list {
            let name = kit::file_name(&path);
            let end = name.rsplit('.').next().unwrap_or("").to_lowercase();
            if fivem::STREAMED.contains(&end.as_str()) || end == "meta" {
                if seen.insert(name.to_lowercase()) {
                    all.push((name, read(&path)?));
                } else {
                    report.problems.push(Problem { error: false, title: "Two files with one name".into(), file: name, cause: "A server can load one of them only".into(), solution: "The first one was taken. Remove the other if it is an old one".into() });
                }
            }
        }
        report.done.push(format!("{} files of the car sorted into the resource", all.len()));
    } else {
        let base = c.base.as_ref().ok_or("Choose a car of GTA V as the base first: a .yft from a FiveM car, or one you saved from your own game")?;
        let car = converted(c)?;
        let mut file = gtav::rsc::Resource::read(&read(base)?).map_err(|e| e.to_string())?;
        let fitted = donor::fit(&mut file, &car, &c.name, 2048).map_err(|e| e.to_string())?;
        let data = file.write().map_err(|e| e.to_string())?;
        let old: Vec<(gtav::rsc::Resource, Vec<gtav::textures::Entry>)> = studio::v::own(base);
        let mut list: Vec<gtav::textures::New> = fitted.pictures.iter().map(|(n, p)| gtav::textures::New::Picture(n.clone(), p)).collect();
        list.extend(old.iter().flat_map(|(r, all)| all.iter().map(move |e| gtav::textures::New::Same(r, e))));
        let textures = gtav::textures::build(&list).and_then(|r| r.write()).map_err(|e| e.to_string())?;
        all.push((format!("{}.yft", c.name), data.clone()));
        all.push((format!("{}_hi.yft", c.name), data));
        all.push((format!("{}.ytd", c.name), textures));
        lights = car.drive.as_ref().map(|d| d.lights.clone());
        all.extend(auto::metas(&c.name, &c.title, &games::guess(&car)));
        report.done.push(format!("{} triangles put onto {}", car.triangles(), kit::file_name(base)));
        report.done.push(format!("Size {:.0} % of the original, so that the wheels meet those of the base", fitted.scale * 100.0));
        report.problems.extend(notes(car.notes.iter().chain(&fitted.notes)));
    }
    let (done, problems) = auto::repair(&mut all);
    report.done.extend(done);
    report.problems.extend(problems);
    let model = all.iter().map(|f| f.0.clone()).find(|n| n.to_lowercase().ends_with(".yft") && !n.to_lowercase().ends_with("_hi.yft")).ok_or("There is no car in these files")?;
    let spawn = model.rsplit_once('.').map_or(model.as_str(), |m| m.0).to_lowercase();
    let script = format!("-- /{0} puts the car next to you\nRegisterCommand('{0}', function()\n    local model = GetHashKey('{0}')\n    RequestModel(model)\n    while not HasModelLoaded(model) do Wait(0) end\n    local ped = PlayerPedId()\n    local place = GetOffsetFromEntityInWorldCoords(ped, 0.0, 4.0, 0.5)\n    local vehicle = CreateVehicle(model, place.x, place.y, place.z, GetEntityHeading(ped), true, false)\n    SetPedIntoVehicle(ped, vehicle, -1)\n    SetModelAsNoLongerNeeded(model)\nend, false)\n", spawn.replace(|c: char| !c.is_ascii_alphanumeric() && c != '_', "_"));
    let mut scripts = vec![("spawn".to_owned(), false, script)];
    if let Some(l) = lights {
        let look = fivem::Look { headlights: Some(l.head), neon: l.neon.map(|n| (n, l.changing)), ..fivem::Look::default() };
        scripts.push(("lights".into(), false, fivem::paint_script(&spawn, &look)));
        report.done.push("Headlights and neon are set by lights.lua when a player gets in".into());
    }
    let resource = fivem::Resource { name: c.name.clone(), author: String::new(), description: c.title.clone(), version: "1.0".into(), files: all, scripts };
    let out = resource.build().map_err(|e| e.to_string())?;
    for (name, data) in &out {
        put(&report.folder, name, data)?;
    }
    report.model = out.iter().map(|f| &f.0).find(|n| n.ends_with(&model)).map(|n| report.folder.join(n));
    report.done.push(format!("fxmanifest.lua and a script written: /{spawn} puts the car next to you"));
    report.done.push(format!("Put the folder {0} into resources of the server and add: ensure {0}", c.name));
    Ok(report)
}

fn files_beside(path: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(path.parent().unwrap_or(path)).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect()
}

fn notes<'a>(all: impl Iterator<Item = &'a String>) -> Vec<Problem> {
    all.map(|n| Problem { error: false, title: n.clone(), file: String::new(), cause: "It comes from putting one car onto another".into(), solution: "Look at the car in the 3D viewer and in the game. If it matters, choose another base or change the model".into() }).collect()
}

fn four(c: &Choice, own: Option<PathBuf>) -> Result<Report, String> {
    let mut report = Report { folder: c.folder.join(&c.name), ..Report::default() };
    if let Some(own) = &own {
        let (car, stem) = (studio::iv::read(own, &[])?, own.file_stem().unwrap_or_default().to_string_lossy().into_owned());
        report.problems.extend(car.notes.iter().map(|n| Problem { error: false, title: "Textures or files are missing".into(), file: kit::file_name(own), cause: n.clone(), solution: "Add what is missing to the .wtd, unless it comes with the game".into() }));
        for path in files_beside(own).into_iter().filter(|p| p.file_stem().is_some_and(|s| s.eq_ignore_ascii_case(&stem))) {
            let end = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
            if ["wft", "wtd"].contains(&end.as_str()) {
                put(&report.folder, &format!("{}.{end}", c.name), &read(&path)?)?;
            }
        }
        if !report.folder.join(format!("{}.wtd", c.name)).is_file() {
            report.problems.push(Problem { error: true, title: "No textures".into(), file: format!("{stem}.wtd"), cause: "The game needs a .wtd with the name of the car".into(), solution: "Add it beside the model and build again".into() });
        }
        report.done.push("Model and textures checked and copied under one name".into());
    } else {
        let base = c.base.as_ref().ok_or("Choose a car of GTA IV as the base first: a .wft you saved from your own game, with its .wtd beside it")?;
        let car = converted(c)?;
        let mut file = gtaiv::rsc::Resource::read(&read(base)?).map_err(|e| e.to_string())?;
        let fitted = donor::fit(&mut file, &car, &c.name, 1024).map_err(|e| e.to_string())?;
        put(&report.folder, &format!("{}.wft", c.name), &file.write().map_err(|e| e.to_string())?)?;
        let old = studio::iv::own(base);
        let mut list: Vec<gtaiv::textures::New> = fitted.pictures.iter().map(|(n, p)| gtaiv::textures::New::Picture(n.clone(), p)).collect();
        list.extend(old.iter().flat_map(|(r, all)| all.iter().map(move |e| gtaiv::textures::New::Same(r, e))));
        put(&report.folder, &format!("{}.wtd", c.name), &gtaiv::textures::build(&list).and_then(|r| r.write()).map_err(|e| e.to_string())?)?;
        report.done.push(format!("{} triangles put onto {}", car.triangles(), kit::file_name(base)));
        report.done.push(format!("Size {:.0} % of the original, so that the wheels meet those of the base", fitted.scale * 100.0));
        report.problems.extend(notes(car.notes.iter().chain(&fitted.notes)));
    }
    if let Some(line) = c.ready.as_ref().and_then(|r| r.drive.as_ref()).and_then(|d| games::drive::line_iv(&c.name, d)) {
        put(&report.folder, "handling.txt", format!("{line}\r\n").as_bytes())?;
        report.done.push("handling.txt has the line for common/data/handling.dat".into());
    }
    let text = format!("{0} for GTA IV\r\n\r\nTo replace a car of the game:\r\n1. Rename {1}.wft and {1}.wtd to the name of that car, for example infernus.\r\n2. Put both into pc/models/cdimages/vehicles.img, for example an open archive in the GTA 4 Archives page.\r\n\r\nAs a new car:\r\n1. Copy the line of a similar car in common/data/vehicles.ide and in handling.dat, and name the copies {1}. The page GTA 4 Handling & Data does this with one press.\r\n2. Copy its line in the section car4 of carcols.dat in the same way.\r\n3. Put the two files into vehicles.img.\r\n", c.title, c.name);
    put(&report.folder, "INSTALL.txt", text.as_bytes())?;
    report.done.push("INSTALL.txt says where the files go".into());
    report.model = Some(report.folder.join(format!("{}.wft", c.name)));
    Ok(report)
}

impl AutoCar {
    pub fn new(target: Target) -> Self {
        let mut stage = Stage::default();
        stage.options.single_color = false;
        stage.options.choose_scene(SCENES.iter().position(|s| s.0 == "Studio").unwrap_or(0));
        let order = Order { most: if target == Target::Five { 150_000 } else { 60_000 }, ..Order::default() };
        Self { target, car: None, base: None, name: String::new(), title: String::new(), order, stage, reading: None, working: None, report: None }
    }

    fn side(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let (target, wide) = (self.target, vec2(ui.available_width() - 10.0, 30.0));
        let own = self.car.as_ref().is_some_and(|c| of_game(c, target).is_some());
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            kit::heading(ui, "1. The car");
            if theme::sized_button(ui, icon::FILE_PLUS, "Choose a file", Kind::Standard, wide).clicked()
                && let Some(path) = kit::pick("Cars", &["zip", "modelbin", "glb", "gltf", "fbx", "obj", "dff", "kn5", "yft", "wft"])
            {
                self.open(ui.ctx(), shared, path);
            }
            if theme::sized_button(ui, icon::FOLDER_OPEN, "Choose a folder", Kind::Standard, wide).clicked()
                && let Some(path) = rfd::FileDialog::new().pick_folder()
            {
                self.open(ui.ctx(), shared, path);
            }
            let Some(car) = self.car.clone() else { return };
            kit::label(ui, &if own { format!("{} is a car of this game. It is checked, completed and packed.", kit::file_name(&car)) } else { format!("{} is put onto a car of this game.", kit::file_name(&car)) });
            if !own {
                kit::heading(ui, "2. The base");
                kit::label(ui, &format!("A .{} with its textures beside it. It gives skeleton, collision, doors and lamps. Best is one with the same number of doors.", target.end()));
                let text = self.base.as_ref().map_or_else(|| "Choose the base car".into(), |b| kit::file_name(b));
                if theme::sized_button(ui, icon::CAR, &text, Kind::Standard, wide).clicked()
                    && let Some(path) = kit::pick("Base car", &[target.end()])
                {
                    self.base = Some(path);
                }
                ui.add(egui::Slider::new(&mut self.order.most, 5_000..=400_000).logarithmic(true).text("Triangles at most"));
                ui.horizontal(|ui| {
                    ui.label("Turn");
                    for (i, name) in ["0°", "90°", "180°", "270°"].iter().enumerate() {
                        ui.selectable_value(&mut self.order.turn, i as u8, *name);
                    }
                });
            }
            kit::heading(ui, if own { "2. Name" } else { "3. Name" });
            kit::text_field(ui, &mut self.name, wide.x - 10.0, "Short name, such as p911");
            kit::text_field(ui, &mut self.title, wide.x - 10.0, "Name for players");
            ui.add_space(8.0);
            let busy = self.working.is_some() || self.reading.is_some();
            let ready = !busy && fivem::valid_name(&self.name) && (own || self.base.is_some());
            ui.add_enabled_ui(ready, |ui| {
                if theme::sized_button(ui, icon::MAGIC_WAND, "Build the mod", Kind::Accent, vec2(wide.x, 36.0)).clicked()
                    && let Some(folder) = rfd::FileDialog::new().set_title("Where should the mod go?").pick_folder()
                {
                    let choice = Choice { car, base: self.base.clone(), name: self.name.clone(), title: if self.title.trim().is_empty() { self.name.clone() } else { self.title.clone() }, order: self.order.clone(), folder, ready: None };
                    self.report = None;
                    self.working = Some(Job::start(ui.ctx(), move || made(&choice, target)));
                }
            });
            if busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(if self.working.is_some() { "Building" } else { "Reading the car" });
                });
            }
            self.result(ui, shared);
        });
    }

    fn result(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let Some(report) = &self.report else { return };
        ui.separator();
        ui.label(strong("Result", 14.0));
        ui.horizontal_wrapped(|ui| {
            if let Some(model) = &report.model && kit::command(ui, icon::CUBE, "View in 3D", "The finished car", true) {
                shared.open_in(if self.target == Target::Five { Page::VViewer } else { Page::IvViewer }, model.clone());
            }
            if let Some(model) = &report.model && kit::command(ui, icon::PAINT_BUCKET, "Studio", "Paint, rims, cabin and pictures", true) {
                shared.open_in(if self.target == Target::Five { Page::VStudio } else { Page::IvStudio }, model.clone());
            }
            if kit::command(ui, icon::FOLDER_OPEN, "Folder", "Update.md and Error.md lie beside the mod", true) {
                (shared.platform.open)(report.folder.as_os_str());
            }
        });
        for line in &report.done {
            ui.label(RichText::new(format!("{}  {line}", icon::CHECK)).size(12.0));
        }
        problems(ui, &report.problems);
    }
}

/// Problems with what helps, the way all games show them
pub fn problems(ui: &mut Ui, all: &[Problem]) {
    let p = palette(ui);
    for x in all {
        ui.add_space(6.0);
        ui.label(strong(format!("{}  {}", if x.error { icon::X_CIRCLE } else { icon::WARNING }, x.title), 13.0));
        if !x.file.is_empty() {
            ui.label(RichText::new(&x.file).size(11.0).color(p.secondary));
        }
        ui.label(RichText::new(&x.cause).size(12.0).color(p.secondary));
        ui.label(RichText::new(format!("{}  {}", icon::WRENCH, x.solution)).size(12.0));
    }
}

impl ToolPage for AutoCar {
    fn open(&mut self, ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        let name: String = path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(20).collect();
        self.name = name.trim_matches('_').to_owned();
        self.title = path.file_stem().unwrap_or_default().to_string_lossy().replace('_', " ");
        let shown = of_game(&path, self.target).unwrap_or_else(|| path.clone());
        (self.report, self.car) = (None, Some(path));
        self.stage.clear();
        self.reading = Some(Job::start(ctx, move || loader::load(&shown, &|_| {}).map_err(|e| e.to_string())));
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(result) = self.reading.as_ref().and_then(Job::poll) {
            self.reading = None;
            match result.and_then(|r| r) {
                Ok(loaded) => self.stage.show_loaded(loaded),
                Err(e) => shared.error(e),
            }
        }
        if let Some(result) = self.working.as_ref().and_then(Job::poll) {
            self.working = None;
            match result.and_then(|r| r) {
                Ok(report) => {
                    shared.saved(&report.folder);
                    self.report = Some(report);
                }
                Err(e) => shared.error(e),
            }
        }
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            theme::page_header(ui, self.target.title(), "Choose a car and press one button: it is fitted, sorted into parts, completed, checked and packed.", |_| {});
            kit::columns(ui, &[0.64, 0.36], |ui, column| {
                if column == 1 {
                    return self.side(ui, shared);
                }
                let rect = ui.available_rect_before_wrap();
                if self.stage.view.is_none() {
                    ui.painter().rect_filled(rect, 10.0, egui::Color32::from_rgb(0x12, 0x12, 0x15));
                    theme::empty_state(ui, rect, icon::MAGIC_WAND, "No car chosen", "Cars of Forza, other games and Blender, or a finished car of this game.", "The files you choose stay as they are. Use only models you made or may use.");
                } else {
                    self.stage.show(ui, rect, shared.gpu.as_ref());
                }
            });
        });
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        (self.car, self.name) = (Some("car.zip".into()), "p911".into());
        self.report = Some(Report { done: vec!["150000 triangles put onto the base".into()], problems: vec![Problem { error: false, title: "No finer model".into(), file: "car.yft".into(), cause: "car_hi.yft is missing".into(), solution: "Add it".into() }], ..Report::default() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cars_become_mods_for_both_games() {
        let folder = std::env::temp_dir().join(format!("torqsmith-auto-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("base")).unwrap();
        let car = studio::sa::sample(&folder);
        std::fs::write(folder.join("base/base.yft"), include_bytes!("../../formats/tests/data/base.yft")).unwrap();
        std::fs::write(folder.join("base/base.wft"), include_bytes!("../../formats/tests/data/base.wft")).unwrap();
        for target in [Target::Five, Target::Four] {
            let choice = Choice { car: car.clone(), base: Some(folder.join(format!("base/base.{}", target.end()))), name: "newcar".into(), title: "New Car".into(), order: Order::default(), folder: folder.join(target.end()), ready: None };
            let report = made(&choice, target).unwrap();
            assert!(report.problems.iter().all(|p| !p.error), "{:?}", report.problems);
            let loaded = loader::load(report.model.as_ref().unwrap(), &|_| {}).unwrap();
            assert!(!loaded.scene.models.is_empty());
            // What came out is a car of the game and passes on its own.
            let again = made(&Choice { car: report.model.unwrap(), base: None, folder: folder.join(format!("{}2", target.end())), ..choice.clone() }, target).unwrap();
            assert!(again.problems.iter().all(|p| !p.error), "{:?}", again.problems);
            assert!(made(&Choice { base: None, ..choice }, target).is_err());
        }
        assert!(folder.join("yft/newcar/fxmanifest.lua").is_file() && folder.join("wft/newcar/INSTALL.txt").is_file());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
