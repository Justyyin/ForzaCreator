//! Character Browser for San Andreas and MTA: every person of the game in 3D, and new skins as a mod.

use super::mods::{self, Folders};
use crate::{
    app::Shared,
    car_stage,
    data::Page,
    journal,
    kit::{self, Job, ToolPage},
    stage::Stage,
    theme::{self, Kind, palette, strong},
    view::SCENES,
};
use eframe::egui::{self, RichText, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;
use std::path::{Path, PathBuf};
use torqsmith_formats::gtasa::{data::{self, Ped, Text}, img::Img, mta::{Model, Resource}};

/// A person, and where the files are
#[derive(Clone, Debug, PartialEq)]
struct Person {
    ped: Ped,
    /// The model beside its textures; None: in the archive of the game
    file: Option<PathBuf>,
}

enum Done {
    List(Vec<Person>, String),
    Shown(Box<crate::loader::Loaded>, PathBuf),
}

pub struct CharactersPage {
    folders: Option<Folders>,
    all: Vec<Person>,
    /// What the list is of
    from: String,
    search: String,
    kind: String,
    current: Option<Person>,
    /// The copy that is shown and becomes the mod
    shown: Option<PathBuf>,
    name: String,
    job: Option<Job<Result<Done, String>>>,
    stage: Stage,
}

impl Default for CharactersPage {
    fn default() -> Self {
        let mut stage = Stage::default();
        stage.options.single_color = false;
        stage.options.choose_scene(SCENES.iter().position(|s| s.0 == "Studio").unwrap_or(0));
        Self { folders: None, all: Vec::new(), from: String::new(), search: String::new(), kind: String::new(), current: None, shown: None, name: String::new(), job: None, stage }
    }
}

fn say(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// People of the game whose models are in its archive
fn of_game(game: &Path) -> Result<Vec<Person>, String> {
    let text = Text::read(&std::fs::read(game.join("data/peds.ide")).map_err(|e| format!("peds.ide: {e}"))?);
    let img = Img::open(&game.join("models/gta3.img")).map_err(say)?;
    let there = |name: &str| img.find(&format!("{name}.dff")).is_some();
    Ok(data::peds(&text).into_iter().filter(|p| there(&p.model)).map(|ped| Person { ped, file: None }).collect())
}

/// Skins in a folder, such as a mod or a resource
fn of_folder(folder: &Path) -> Vec<Person> {
    let mut out: Vec<Person> = walkdir(folder, 0).into_iter().filter(|p| kit::has_extension(p, "dff")).map(|p| {
        let stem = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        Person { ped: Ped { id: 0, textures: stem.clone(), kind: "SKIN".into(), model: stem }, file: Some(p) }
    }).collect();
    out.sort_by_key(|p| p.ped.model.to_lowercase());
    out
}

fn walkdir(folder: &Path, deep: usize) -> Vec<PathBuf> {
    let all = std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|e| Some((e.file_type().ok()?, e.path())));
    all.flat_map(|(kind, p)| if kind.is_dir() && deep < 6 { walkdir(&p, deep + 1) } else if kind.is_file() { vec![p] } else { Vec::new() }).collect()
}

/// Copies the files of a person into the work folder, where they can be changed.
fn take_out(person: &Person, game: &Path) -> Result<PathBuf, String> {
    let model = &person.ped.model;
    if !torqsmith_formats::gtasa::img::valid_name(&format!("{model}.dff")) {
        return Err(format!("\"{model}\" is no name for a model"));
    }
    let folder = super::work().join("characters").join(model.to_lowercase());
    std::fs::create_dir_all(&folder).map_err(say)?;
    let target = folder.join(format!("{model}.dff"));
    let (dff, txd) = match &person.file {
        Some(file) => (std::fs::read(file).map_err(say)?, crate::studio::sa::beside(file).first().map(std::fs::read).transpose().map_err(say)?),
        None => {
            let img = Img::open(&game.join("models/gta3.img")).map_err(say)?;
            (img.read(&format!("{model}.dff")).map_err(say)?, img.read(&format!("{}.txd", person.ped.textures)).ok())
        }
    };
    kit::write_file(&target, &dff)?;
    // The textures get the name of the model, so that both belong together.
    let textures = target.with_extension("txd");
    match txd {
        Some(txd) => kit::write_file(&textures, &txd)?,
        None => drop(std::fs::remove_file(&textures)),
    }
    Ok(target)
}

/// The files of a mod for the loader of the game
fn write_mod(person: &Ped, model: &Path, folder: &Path) -> Result<Vec<PathBuf>, String> {
    std::fs::create_dir_all(folder).map_err(say)?;
    let mut out = Vec::new();
    for (end, name) in [("dff", &person.model), ("txd", &person.textures)] {
        let from = model.with_extension(end);
        if from.is_file() {
            let to = folder.join(format!("{name}.{end}"));
            kit::write_file(&to, &std::fs::read(from).map_err(say)?)?;
            out.push(to);
        }
    }
    Ok(out)
}

fn write_resource(name: &str, id: u32, model: &Path, folder: &Path) -> Result<Vec<PathBuf>, String> {
    let read = |end: &str| std::fs::read(model.with_extension(end)).ok();
    let one = Model { file: "skin".into(), id, dff: read("dff"), txd: read("txd"), ..Model::default() };
    let files = Resource { name: name.into(), models: vec![one], ..Resource::default() }.files().map_err(say)?;
    files.into_iter().map(|(path, data)| {
        let to = folder.join(path);
        std::fs::create_dir_all(to.parent().unwrap_or(folder)).map_err(say)?;
        kit::write_file(&to, &data)?;
        Ok(to)
    }).collect()
}

impl ToolPage for CharactersPage {
    fn open(&mut self, _ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        let folder = if path.is_dir() { path } else { path.parent().unwrap_or(&path).to_owned() };
        self.all = of_folder(&folder);
        self.from = folder.to_string_lossy().into_owned();
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(result) = self.job.as_ref().and_then(Job::poll) {
            self.job = None;
            match result.and_then(|r| r) {
                Ok(Done::List(all, from)) => (self.all, self.from) = (all, from),
                Ok(Done::Shown(loaded, path)) => {
                    if let Some(note) = loaded.warnings.first() {
                        shared.status.clone_from(note);
                    }
                    self.stage.show_loaded(*loaded);
                    self.shown = Some(path);
                }
                Err(e) => shared.error(e),
            }
        }
        if self.job.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
        }
        let game = self.folders.get_or_insert_with(Folders::load).game.clone();
        if self.from.is_empty() && self.job.is_none() && mods::game_problem(&game).is_none() {
            self.list(ui.ctx(), game);
        }
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            car_stage::columns(ui, "sa-characters", |ui, column| match column {
                0 => self.choose(ui, shared),
                1 => self.middle(ui, shared),
                _ => self.side(ui, shared),
            });
        });
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        let ped = |id, model: &str, kind: &str| Person { ped: Ped { id, model: model.into(), textures: model.into(), kind: kind.into() }, file: None };
        self.all = vec![ped(7, "male01", "CIVMALE"), ped(9, "bfori", "CIVFEMALE"), ped(280, "lapd1", "COP"), ped(105, "fam1", "GANG2")];
        self.from = "demo".into();
        self.current = Some(self.all[0].clone());
        self.name = "my_skin".into();
    }
}

impl CharactersPage {
    fn list(&mut self, ctx: &egui::Context, game: String) {
        self.from.clone_from(&game);
        self.job = Some(Job::start(ctx, move || Ok(Done::List(of_game(Path::new(&game))?, game))));
    }

    fn load(&mut self, ctx: &egui::Context, person: Person) {
        let game = self.folders.clone().unwrap_or_default().game;
        self.name = person.ped.model.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect::<String>() + "_skin";
        self.current = Some(person.clone());
        self.shown = None;
        self.job = Some(Job::start(ctx, move || {
            let path = take_out(&person, Path::new(&game))?;
            Ok(Done::Shown(Box::new(crate::studio::sa::load(&path)?), path))
        }));
    }

    fn choose(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let free = self.job.is_none();
        ui.label(strong("Characters", 14.0));
        ui.horizontal_wrapped(|ui| {
            if kit::command(ui, icon::GAME_CONTROLLER, "Game", "The folder of San Andreas, with models and data", free) {
                let known = self.folders.clone().unwrap_or_default().game;
                let folder = rfd::FileDialog::new().set_directory(&known).pick_folder().map(|f| f.to_string_lossy().into_owned());
                match folder.as_deref().map(|f| (f, mods::game_problem(f))) {
                    Some((_, Some(problem))) => shared.error(problem),
                    Some((folder, None)) => {
                        let f = self.folders.get_or_insert_default();
                        f.game = folder.into();
                        if let Err(e) = f.save() {
                            shared.error(e);
                        }
                        self.list(ui.ctx(), folder.into());
                    }
                    None => {}
                }
            }
            if kit::command(ui, icon::FOLDER_OPEN, "Folder", "Skins in a folder, such as a mod or a resource of MTA", free)
                && let Some(folder) = rfd::FileDialog::new().pick_folder()
            {
                self.open(ui.ctx(), shared, folder);
            }
        });
        kit::search_field(ui, &mut self.search, "Search name or number");
        let mut kinds: Vec<&str> = self.all.iter().map(|p| p.ped.kind.as_str()).collect();
        kinds.sort_unstable();
        kinds.dedup();
        let choices: Vec<(&str, &str)> = std::iter::once(("", "All")).chain(kinds.iter().map(|k| (*k, *k))).collect();
        theme::combo(ui, "sa-kind", ui.available_width(), &mut self.kind, &choices);
        let words = self.search.trim().to_lowercase();
        let found: Vec<&Person> = self.all.iter().filter(|p| (self.kind.is_empty() || p.ped.kind == self.kind) && (p.ped.model.to_lowercase().contains(&words) || p.ped.id.to_string() == words)).collect();
        ui.label(RichText::new(format!("{} of {}", found.len(), self.all.len())).size(11.0).color(palette(ui).secondary));
        let mut chosen = None;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, found.len(), |ui, range| {
            for person in &found[range] {
                let now = self.current.as_ref() == Some(*person);
                let detail = if person.file.is_some() { "Skin from a folder".into() } else { format!("{}  ·  {}", person.ped.id, person.ped.kind) };
                if kit::list_row(ui, now, &person.ped.model, &detail).clicked() && free {
                    chosen = Some((*person).clone());
                }
            }
        });
        if let Some(person) = chosen {
            self.load(ui.ctx(), person);
        }
    }

    fn middle(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let rect = ui.available_rect_before_wrap();
        if self.stage.view.is_none() {
            let what = if self.all.is_empty() { "Choose the folder of the game, or a folder with skins." } else { "Pick a character on the left." };
            theme::empty_state(ui, rect, icon::USER, "No character shown", what, "They stand in the pose they are modelled in.");
        } else {
            self.stage.show(ui, rect, shared.gpu.as_ref());
        }
    }

    fn side(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let secondary = palette(ui).secondary;
        let Some(person) = self.current.clone() else {
            ui.label(RichText::new("No character chosen").color(secondary));
            return;
        };
        ui.label(strong(&person.ped.model, 16.0));
        ui.label(RichText::new(if person.file.is_some() { "Skin from a folder".into() } else { format!("Number {}  ·  {}  ·  textures {}", person.ped.id, person.ped.kind, person.ped.textures) }).size(11.0).color(secondary));
        let ready = self.job.is_none() && self.shown.is_some();
        let path = self.shown.clone().unwrap_or_default();
        let width = vec2(ui.available_width(), 30.0);
        let mut saved = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            kit::heading(ui, "Look");
            ui.add_enabled_ui(ready, |ui| {
                if theme::sized_button(ui, icon::CUBE, "Open in the 3D viewer", Kind::Accent, width).clicked() {
                    shared.open_in(Page::SaViewer, path.clone());
                }
                if theme::sized_button(ui, icon::IMAGES, "Edit textures", Kind::Standard, width).on_hover_text("Works on a copy. Save there, then press Show again here").clicked() {
                    shared.open_in(Page::SaTextures, path.with_extension("txd"));
                }
                if theme::sized_button(ui, icon::ARROWS_CLOCKWISE, "Show again", Kind::Standard, width).on_hover_text("After the textures were changed").clicked() {
                    let path = path.clone();
                    self.job = Some(Job::start(ui.ctx(), move || Ok(Done::Shown(Box::new(crate::studio::sa::load(&path)?), path))));
                }
                if theme::sized_button(ui, icon::SWAP, "Use another model", Kind::Standard, width).on_hover_text("A .dff of a person with its .txd beside it").clicked()
                    && let Some(new) = kit::pick("Skins", &["dff"])
                {
                    let target = person.clone();
                    let new = Person { file: Some(new), ped: target.ped };
                    self.job = Some(Job::start(ui.ctx(), move || {
                        let path = take_out(&new, Path::new(""))?;
                        Ok(Done::Shown(Box::new(crate::studio::sa::load(&path)?), path))
                    }));
                }
                if theme::sized_button(ui, icon::CLOCK_COUNTER_CLOCKWISE, "Original", Kind::Standard, width).on_hover_text("Takes the files out again; changes to the copy are lost").clicked() {
                    self.load(ui.ctx(), person.clone());
                }
            });
            kit::heading(ui, "Make a mod");
            kit::text_field(ui, &mut self.name, ui.available_width(), "Name");
            let good = ready && torqsmith_formats::gtasa::mta::valid_name(&self.name);
            ui.add_enabled_ui(good, |ui| {
                if theme::sized_button(ui, icon::PACKAGE, "Save for San Andreas", Kind::Standard, width).on_hover_text("A folder for the Mod Manager. It takes the place of this character").clicked()
                    && let Some(folder) = rfd::FileDialog::new().pick_folder()
                {
                    let folder = folder.join(&self.name);
                    saved = Some((folder.clone(), write_mod(&person.ped, &path, &folder), "San Andreas"));
                }
            });
            ui.add_enabled_ui(good && person.file.is_none(), |ui| {
                if theme::sized_button(ui, icon::GLOBE, "Save as MTA resource", Kind::Standard, width).on_hover_text("Replaces this skin for everybody on your server").clicked()
                    && let Some(folder) = rfd::FileDialog::new().pick_folder()
                {
                    let folder = folder.join(&self.name);
                    saved = Some((folder.clone(), write_resource(&self.name, person.ped.id, &path, &folder), "MTA"));
                }
            });
            kit::label(ui, "A model from Blender needs the skeleton of the game's people. The Model Converter makes models without one, for objects and cars.");
        });
        match saved {
            Some((_, Ok(files), what)) if !files.is_empty() => {
                journal::made(&files[0], &[format!("- Skin for {what}: takes the place of `{}` ({})", person.ped.model, person.ped.id)]);
                shared.saved(&files[0]);
            }
            Some((folder, Ok(_), _)) => shared.error(format!("Nothing was written to {}", folder.display())),
            Some((_, Err(e), _)) => shared.error(e),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_becomes_a_mod() {
        let home = std::env::temp_dir().join(format!("torqsmith-sachar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let car = crate::studio::sa::sample(&home.join("in"));
        let game = home.join("game");
        std::fs::create_dir_all(game.join("models")).unwrap();
        std::fs::create_dir_all(game.join("data")).unwrap();
        let read = |e: &str| std::fs::read(car.with_extension(e)).unwrap();
        torqsmith_formats::gtasa::img::create(&[("tqtest1.dff".into(), read("dff")), ("tqtex.txd".into(), read("txd"))], &game.join("models/gta3.img")).unwrap();
        std::fs::write(game.join("data/peds.ide"), "peds\r\n7, tqtest1, tqtex, CIVMALE, STAT_STREET_GUY, man, 0, 0, null, 7,8,PED_TYPE_GEN,VOICE\r\n8, missing, missing, COP\r\nend\r\n").unwrap();
        assert!(mods::game_problem(&game.to_string_lossy()).is_none());
        let all = of_game(&game).unwrap();
        assert!(all.len() == 1 && all[0].ped.id == 7 && all[0].ped.kind == "CIVMALE");
        let copy = take_out(&all[0], &game).unwrap();
        assert!(!crate::studio::sa::load(&copy).unwrap().textures.is_empty());
        let made = write_mod(&all[0].ped, &copy, &home.join("mod")).unwrap();
        assert!(made[0].ends_with("tqtest1.dff") && made[1].ends_with("tqtex.txd"));
        let made = write_resource("skin", 7, &copy, &home.join("skin")).unwrap();
        assert!(made.iter().any(|f| f.ends_with("models/skin.dff")) && mods::check(&mods::read(&[home.join("skin")]).unwrap(), true).errors.is_empty());
        assert_eq!(of_folder(&home.join("mod"))[0].ped.model, "tqtest1");
        std::fs::remove_dir_all(copy.parent().unwrap()).unwrap();
        std::fs::remove_dir_all(home).unwrap();
    }
}
