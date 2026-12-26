//! The window of Auto Carbin: reads all modelbins of a car and shows what was entered into its carbin.

use crate::{
    kit::{self, Job, Source},
    theme::{self, caption, strong},
};
use eframe::egui::{self, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    autocarbin::{self, File, Outcome},
    carbin::{GAMES, Scene, file_name},
    zip::Archive,
    zip_write,
};
use std::path::{Path, PathBuf};

/// Models and carbins of a car
pub struct Car {
    models: Vec<File>,
    carbins: Vec<(Source, Vec<u8>)>,
}

pub fn read(path: &Path) -> Result<Car, String> {
    let mut car = Car { models: Vec::new(), carbins: Vec::new() };
    let mut take = |name: &str, source: Source, data: &mut dyn FnMut() -> Result<Vec<u8>, String>| -> Result<(), String> {
        let lower = name.to_lowercase();
        if lower.ends_with(".modelbin") {
            car.models.push(File { path: name.into(), data: data()? });
        } else if lower.ends_with(".carbin") {
            car.carbins.push((source, data()?));
        }
        Ok(())
    };
    if path.is_dir() {
        let inside_scene = path.file_name().is_some_and(|n| n.eq_ignore_ascii_case("scene"));
        for (file, _) in zip_write::collect(&[path.to_owned()]).map_err(|e| e.to_string())? {
            let name = file.strip_prefix(path).unwrap_or(&file).to_string_lossy().replace('\\', "/");
            let name = if inside_scene { format!("scene/{name}") } else { name };
            take(&name, Source::File(file.clone()), &mut || std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display())))?;
        }
    } else {
        let archive = Archive::open(path).map_err(|e| e.to_string())?;
        for entry in &archive.entries {
            let source = Source::Zip(path.into(), entry.name.clone());
            take(&entry.name, source, &mut || archive.extract(entry).map_err(|e| format!("{}: {e}", entry.name)))?;
        }
    }
    if car.models.is_empty() {
        return Err("There are no modelbins in it.".into());
    }
    car.models.sort_by_key(|m| m.path.to_lowercase());
    Ok(car)
}

pub struct Auto {
    path: PathBuf,
    reading: Option<Job<Result<Car, String>>>,
    car: Option<Car>,
    /// Which carbin is filled; one more than there are makes a new one
    choice: usize,
    name: String,
    game: usize,
    result: Option<(Option<Scene>, Outcome)>,
}

/// What the user decided
pub enum Answer {
    Closed,
    Failed(String),
    /// Where it belongs, what was there, and the filled carbin
    Open(Source, Option<Box<Scene>>, Box<Scene>, String),
}

/// Folder names of cars have no spaces or other signs.
fn car_name(path: &Path) -> String {
    let mut path = path;
    if path.file_name().is_some_and(|n| n.eq_ignore_ascii_case("scene")) {
        path = path.parent().unwrap_or(path);
    }
    let name = if path.is_dir() { path.file_name() } else { path.file_stem() }.unwrap_or_default().to_string_lossy().into_owned();
    let name: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    if name.is_empty() { "New_Car".into() } else { name }
}

/// Short words about the result, for the status line and the log
pub fn summary(o: &Outcome) -> String {
    format!("{} models added, {} corrected, {} skipped", o.added.len(), o.updated.len(), o.skipped.len())
}

impl Auto {
    pub fn start(ctx: &egui::Context, path: PathBuf) -> Self {
        let from = path.clone();
        let game = GAMES.iter().position(|g| g.0.contains("Horizon 6")).unwrap_or(GAMES.len() - 1);
        Self { name: car_name(&path), path, reading: Some(Job::start(ctx, move || read(&from))), car: None, choice: 0, game, result: None }
    }

    /// Place for a new carbin; a ZIP cannot take one by itself.
    fn new_source(&self) -> Source {
        let file = format!("{}.carbin", self.name);
        if !self.path.is_dir() {
            return Source::New(file);
        }
        let scene = ["scene", "Scene"].iter().map(|s| self.path.join(s)).find(|p| p.is_dir());
        Source::File(scene.unwrap_or_else(|| self.path.clone()).join(file))
    }

    fn fill(&mut self) -> Result<(), String> {
        let Some(car) = &self.car else { return Ok(()) };
        let base = car.carbins.get(self.choice).map(|c| Scene::parse(&c.1).map_err(|e| e.to_string())).transpose()?;
        let outcome = autocarbin::build(base.clone(), &self.name, self.game, &car.models).map_err(|e| e.to_string())?;
        self.result = Some((base, outcome));
        Ok(())
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<Answer> {
        if let Some(done) = self.reading.as_ref().and_then(Job::poll) {
            self.reading = None;
            match done.and_then(|r| r) {
                Ok(car) => self.car = Some(car),
                Err(e) => return Some(Answer::Failed(format!("{}: {e}", kit::file_name(&self.path)))),
            }
        }
        let title = if self.result.is_some() { "Auto Carbin: result" } else { "Auto Carbin" };
        let accept = if self.result.is_some() { "Open in the editor" } else { "Fill the carbin" };
        let ready = self.car.is_some() && !self.name.trim().is_empty();
        let answer = kit::dialog(ctx, title, accept, ready, |ui| match (&self.car, &self.result) {
            (None, _) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Reading the modelbins…");
                });
            }
            (Some(_), Some((_, outcome))) => show_result(ui, outcome),
            (Some(_), None) => self.ask(ui),
        })?;
        if !answer {
            return Some(Answer::Closed);
        }
        if self.result.is_none() {
            return self.fill().err().map(Answer::Failed);
        }
        let (base, outcome) = self.result.take()?;
        let known = self.car.as_ref().and_then(|c| c.carbins.get(self.choice)).map(|c| c.0.clone());
        let text = summary(&outcome);
        Some(Answer::Open(known.unwrap_or_else(|| self.new_source()), base.map(Box::new), Box::new(outcome.scene), text))
    }

    fn ask(&mut self, ui: &mut Ui) {
        let Some(car) = &self.car else { return };
        ui.label(format!("{} modelbins were found in {}.", car.models.len(), kit::file_name(&self.path)));
        let new = car.carbins.len();
        for (i, (source, _)) in car.carbins.iter().enumerate() {
            ui.radio_value(&mut self.choice, i, format!("Fill {}", source.name()));
        }
        ui.radio_value(&mut self.choice, new, "Make a new carbin");
        if self.choice < new {
            caption(ui, "New models are added, material lists and wrong paths are corrected. Your settings of known models stay.", 12.0);
            return;
        }
        kit::row(ui, 90.0, "Car", |ui| kit::text_field(ui, &mut self.name, 260.0, "Folder name of the car"));
        kit::row(ui, 90.0, "Game", |ui| {
            egui::ComboBox::from_id_salt("auto-game").width(260.0).selected_text(GAMES[self.game].0).show_ui(ui, |ui| {
                for (i, game) in GAMES.iter().enumerate() {
                    ui.selectable_value(&mut self.game, i, game.0);
                }
            });
        });
        caption(ui, "A new carbin knows no upgrades, bones or drop parts. Starting from the carbin of the original car is safer.", 12.0);
    }

    #[cfg(test)]
    pub fn demo(path: PathBuf) -> Self {
        let mut auto = Self { car: Some(read(&path).unwrap()), ..Self::start(&egui::Context::default(), path) };
        auto.reading = None;
        auto.fill().unwrap();
        auto
    }
}

fn show_result(ui: &mut Ui, o: &Outcome) {
    ui.label(strong(summary(o), 14.0));
    ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
        for (name, part) in &o.added {
            ui.label(format!("{}  {name}  in {part}", icon::PLUS));
        }
        for (name, what) in &o.updated {
            ui.label(format!("{}  {name}: {what}", icon::PENCIL_SIMPLE));
        }
        for (name, why) in &o.skipped {
            ui.label(format!("{}  {name}: {why}", icon::WARNING));
        }
        if !o.elsewhere.is_empty() {
            theme::line(ui);
            ui.label(strong(format!("{} models are not among these files", o.elsewhere.len()), 13.0));
            caption(ui, "They stay in the carbin, because they may lie in the game.", 12.0);
            for path in &o.elsewhere {
                ui.label(file_name(path));
            }
        }
    });
    caption(ui, "The part comes from the file name, so check it. Nothing is written before you press Save.", 12.0);
}

/// Buttons to choose the car
pub fn buttons(ui: &mut Ui) -> Option<PathBuf> {
    let mut path = None;
    theme::menu(ui, icon::MAGIC_WAND, "Auto Carbin", 32.0, |ui| {
        if theme::menu_item(ui, icon::FOLDER, "From a car folder").clicked() {
            path = rfd::FileDialog::new().set_title("Folder of the car with its modelbins").pick_folder();
            ui.close();
        }
        if theme::menu_item(ui, icon::FILE_ZIP, "From a car ZIP").clicked() {
            path = kit::pick("Car", &["zip"]);
            ui.close();
        }
    });
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cars_are_read_from_folders_and_zips() {
        let folder = std::env::temp_dir().join(format!("fc-auto-{}", std::process::id()));
        let car = folder.join("My Car");
        std::fs::create_dir_all(car.join("scene")).unwrap();
        let data = |n: &str| std::fs::read(format!("{}/../formats/tests/data/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        std::fs::write(car.join("scene/hood_a.modelbin"), data("ref_fh6.modelbin")).unwrap();
        let mut auto = Auto::demo(car.clone());
        assert_eq!((auto.name.as_str(), auto.new_source()), ("My_Car", Source::File(car.join("scene/My_Car.carbin"))));
        assert_eq!(auto.result.take().unwrap().1.added.len(), 1);
        std::fs::write(car.join("scene/car.carbin"), data("scene_fh6.carbin")).unwrap();
        let zip = folder.join("car.zip");
        zip_write::create(&zip, &zip_write::collect(std::slice::from_ref(&car)).unwrap()).unwrap();
        for path in [car.join("scene"), zip] {
            let auto = Auto::demo(path);
            let (base, outcome) = auto.result.unwrap();
            assert_eq!(outcome.scene.models().count(), base.unwrap().models().count() + 1);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
