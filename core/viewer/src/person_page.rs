//! Forza Characters: an own person in the place of an outfit or a driver of Forza Horizon 6.

use crate::{
    app::Shared,
    car_stage, journal,
    kit::{self, Job, ToolPage},
    placed::{self, Placed},
    stage::Stage,
    theme::{self, Kind, palette, strong},
    view::SCENES,
};
use eframe::egui::{self, RichText, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;
use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};
use torqsmith_formats::{geometry::Geometry, glam::{Vec2, Vec3}, mesh::Skeleton, tuner, zip::Archive};
use torqsmith_gta6::forza_character::{self as maker, Figure, Fitted, Native, POSES, Pose, Target};

enum Done {
    Game(PathBuf, Vec<Target>),
    Read(PathBuf, Box<Figure>),
    Bones(String, Box<Skeleton>),
    /// Files that were written, and where
    Made(Vec<PathBuf>, bool),
}

pub struct PersonPage {
    root: Option<PathBuf>,
    searched: bool,
    targets: Vec<Target>,
    find: String,
    target: Option<Target>,
    /// Of the chosen target; without a game a plain one
    skeleton: Skeleton,
    of: String,
    path: Option<PathBuf>,
    turn: u32,
    figure: Option<Arc<Figure>>,
    /// Bones the user named: the game's, then the model's
    own: BTreeMap<String, String>,
    fitted: Option<Fitted>,
    lost: Vec<&'static str>,
    pose: Pose,
    most: usize,
    job: Option<Job<Result<Done, String>>>,
    stage: Stage,
}

impl Default for PersonPage {
    fn default() -> Self {
        let mut stage = Stage::default();
        stage.options.single_color = false;
        stage.options.choose_scene(SCENES.iter().position(|s| s.0 == "Studio").unwrap_or(0));
        Self {
            root: None, searched: false, targets: Vec::new(), find: String::new(), target: None, skeleton: maker::plain_skeleton(), of: String::new(), path: None, turn: 0,
            figure: None, own: BTreeMap::new(), fitted: None, lost: Vec::new(), pose: Pose::Standing, most: 60_000, job: None, stage,
        }
    }
}

fn say(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

/// The whole game: who can be replaced. Only the files in media count, they are never changed here.
fn look(root: &Path) -> Result<Vec<Target>, String> {
    let media = tuner::inside(root, "media");
    let list = tuner::inside(&media, maker::LIST);
    let list = std::fs::read_to_string(&list).map_err(|e| format!("{}: {e}. This page needs Forza Horizon 6", list.display()))?;
    let names = |folder: &str| -> Vec<String> { std::fs::read_dir(tuner::inside(&media, folder)).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect() };
    let out = maker::targets(&list, &names(maker::OUTFITS), &names(maker::DRIVERS));
    if out.is_empty() { Err("No outfit or driver was found in this game".into()) } else { Ok(out) }
}

fn entries(path: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let a = Archive::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    a.entries.iter().filter(|e| !e.name.ends_with('/')).map(|e| Ok((e.name.clone(), a.extract(e).map_err(|e| format!("{}: {e}", path.display()))?))).collect()
}

/// The main model in an archive
fn model(root: &Path, folder: &str, stem: &str) -> Result<Vec<u8>, String> {
    let path = tuner::inside(root, &format!("media/{folder}/{stem}.zip"));
    entries(&path)?.into_iter().find(|e| e.0.eq_ignore_ascii_case(&format!("{stem}.modelbin"))).map(|e| e.1).ok_or_else(|| format!("{stem}.modelbin is not in {}", path.display()))
}

/// Makes all files for a target and hands them over as path below `mediapc` and data.
fn make(root: &Path, t: &Target, f: &Figure, own: &BTreeMap<String, String>, most: usize) -> Result<Vec<(String, Vec<u8>)>, String> {
    let material = model(root, maker::OUTFITS, maker::MATERIAL)?;
    let virtual_folder = format!("Media\\{}", t.folder().replace('/', "\\"));
    let mut out = Vec::new();
    for end in maker::ENDS {
        let stem = format!("{}{end}", t.stem);
        let files = entries(&tuner::inside(root, &format!("media/{}/{stem}.zip", t.folder())))?;
        let vertices = t.body().map(|_| model(root, maker::OUTFITS, &format!("{}{end}", maker::VERTICES))).transpose()?;
        let n = Native { stem: &stem, folder: &virtual_folder, entries: &files, vertices: vertices.as_deref(), material: &material, body: t.body() };
        let most = if end == "_AI" { most / 4 } else { most };
        out.push((format!("{}/{stem}.zip", t.folder()), maker::archive(&n, f, own, most).map_err(say)?));
    }
    if t.body().is_some() {
        // another mod may have changed the list already
        let of = |place: &str| std::fs::read_to_string(tuner::inside(root, &format!("{place}/{}", maker::LIST)));
        let list = of("mediapc").or_else(|_| of("media")).map_err(say)?;
        out.push((maker::LIST.into(), maker::bare(&list, &t.id, t.skeleton).map_err(say)?.into_bytes()));
    }
    Ok(out)
}

impl ToolPage for PersonPage {
    fn open(&mut self, ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        self.choose_model(ctx, shared, path);
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(result) = self.job.as_ref().and_then(Job::poll) {
            self.job = None;
            match result.and_then(|r| r) {
                Ok(done) => self.done(ui.ctx(), shared, done),
                Err(e) => shared.error(e),
            }
        }
        if self.job.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
        }
        if self.job.is_none() && !std::mem::replace(&mut self.searched, true)
            && let Some((_, root)) = shared.settings.connected_game()
            && tuner::inside(&root, &format!("media/{}", maker::LIST)).is_file()
        {
            self.game(ui.ctx(), root);
        }
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            car_stage::columns(ui, "forza-people", |ui, column| match column {
                0 => self.choose(ui, shared),
                1 => self.middle(ui, shared),
                _ => self.side(ui, shared),
            });
        });
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        self.searched = true;
        self.root = Some("/Games/ForzaHorizon6".into());
        let t = |stem: &str, label: &str, kind| Target { kind, stem: stem.into(), id: stem.into(), skeleton: "female", label: label.into() };
        self.targets = vec![t("Outfit_Race_F", "Race Suit (Female)", maker::Kind::Outfit), t("Outfit_Winter_M", "Winter (Male)", maker::Kind::Outfit), t("Driver_Angelo_M", "Angelo (Male)", maker::Kind::Driver)];
        self.target = Some(self.targets[0].clone());
        {
            let path = std::env::temp_dir().join(format!("torqsmith-demo-{}.glb", std::process::id()));
            std::fs::write(&path, maker::samples::person(&|n| format!("mixamorig:{n}"), true, 0.5, 1.0)).unwrap();
            let path = std::env::var("TORQSMITH_PERSON").map_or(path, PathBuf::from);
            self.figure = Some(Arc::new(maker::read(&path, 0).unwrap()));
            self.path = Some("person.glb".into());
            self.pose = Pose::Driving;
            self.fit(true);
        }
    }
}

impl PersonPage {
    fn game(&mut self, ctx: &egui::Context, root: PathBuf) {
        self.job = Some(Job::start(ctx, move || {
            let list = look(&root)?;
            Ok(Done::Game(root, list))
        }));
    }

    fn choose_model(&mut self, ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        if let Err(e) = maker::readable(&path) {
            return shared.error(say(e));
        }
        if self.path.as_ref() != Some(&path) {
            (self.turn, self.own) = (0, BTreeMap::new());
        }
        let turn = self.turn;
        self.job = Some(Job::start(ctx, move || Ok(Done::Read(path.clone(), Box::new(maker::read(&path, turn).map_err(say)?)))));
    }

    fn done(&mut self, ctx: &egui::Context, shared: &mut Shared, done: Done) {
        match done {
            Done::Game(root, list) => {
                (self.root, self.targets, self.target) = (Some(root), list, None);
            }
            Done::Read(path, figure) => {
                self.path = Some(path);
                self.figure = Some(Arc::new(*figure));
                self.fit(true);
            }
            Done::Bones(stem, skeleton) => {
                (self.of, self.skeleton) = (stem, *skeleton);
                self.fit(false);
            }
            Done::Made(files, in_game) => {
                let (Some(t), Some(first)) = (&self.target, files.first()) else { return };
                let text = [format!("- Own character in the place of {} (`{}`)", t.label, t.stem), format!("- Model: {}", self.path.as_deref().map(kit::file_name).unwrap_or_default())];
                // The notes stay out of the folder of the game.
                let beside = if in_game { crate::store::folder().join("Characters").join(&t.stem) } else { first.clone() };
                journal::made(&beside, &text);
                shared.status = if in_game { format!("{} files are in mediapc. Start the game again, then choose {}.", files.len(), t.label) } else { format!("{} files were exported", files.len()) };
            }
        }
        let _ = ctx;
    }

    /// Puts the figure on the skeleton and shows it.
    fn fit(&mut self, frame: bool) {
        let Some(f) = &self.figure else { return };
        let names: HashSet<&str> = self.skeleton.bones.iter().map(|b| b.name.as_str()).collect();
        self.lost = maker::missing(&maker::told(&f.bones, &names, &BTreeMap::new()));
        self.fitted = maker::fit(f, &self.skeleton, &self.own).ok();
        self.draw(frame);
    }

    fn draw(&mut self, frame: bool) {
        let Some(figure) = &self.figure else { return self.stage.clear() };
        let places: Vec<(Vec<Vec3>, Vec<Vec3>)> = match &self.fitted {
            Some(f) => maker::posed(f, &self.skeleton, self.pose),
            // as the file has it, until all bones are known
            None => figure.groups.iter().map(|g| (g.pos.clone(), g.nrm.clone())).collect(),
        };
        let groups = self.fitted.as_ref().map_or(&figure.groups, |f| &f.groups);
        // feet on the ground
        let low = places.iter().flat_map(|p| &p.0).map(|p| p.y).fold(f32::MAX, f32::min);
        let low = if self.pose == Pose::Driving && self.fitted.is_some() { low - 0.25 } else { low };
        let objects = groups.iter().zip(places).enumerate().map(|(i, (g, (pos, normals)))| Geometry {
            name: g.name.clone(),
            material: format!("own{i}"),
            positions: pos.into_iter().map(|p| p - Vec3::Y * low).collect(),
            normals,
            uvs: vec![g.uv.iter().map(|u| Vec2::new(u.x, 1.0 - u.y)).collect()],
            indices: g.idx.clone(),
            ..Geometry::default()
        });
        let pictures = groups.iter().enumerate().map(|(i, g)| (format!("own{i}"), (*g.picture).clone())).collect();
        self.stage.set(objects.collect(), pictures, frame);
        if frame {
            self.stage.look_from(Vec3::new(0.45, 0.12, if self.fitted.is_some() { -1.0 } else { 1.0 }));
        }
    }

    fn choose(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let free = self.job.is_none();
        ui.label(strong("Who is replaced", 14.0));
        if kit::command(ui, icon::GAME_CONTROLLER, "Folder of the game", "The folder of Forza Horizon 6, with media in it", free)
            && let Some(folder) = rfd::FileDialog::new().pick_folder()
        {
            match tuner::forza_root(&folder) {
                Some((root, _)) => self.game(ui.ctx(), root),
                None => shared.error("This is not the folder of the game: neither media nor mediapc is in it."),
            }
        }
        let secondary = palette(ui).secondary;
        if self.targets.is_empty() {
            ui.label(RichText::new("The list is read from your own game. You can look at your model without it.").size(12.0).color(secondary));
            return;
        }
        kit::search_field(ui, &mut self.find, "Search characters");
        let words = self.find.trim().to_lowercase();
        let found: Vec<&Target> = self.targets.iter().filter(|t| t.label.to_lowercase().contains(&words)).collect();
        let mut chosen = None;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, found.len(), |ui, rows| {
            for t in &found[rows] {
                let detail = if t.kind == maker::Kind::Outfit { "Outfit" } else { "Driver" };
                if kit::list_row(ui, self.target.as_ref() == Some(*t), &t.label, detail).clicked() && free {
                    chosen = Some((*t).clone());
                }
            }
        });
        if let (Some(t), Some(root)) = (chosen, self.root.clone()) {
            self.target = Some(t.clone());
            self.job = Some(Job::start(ui.ctx(), move || {
                let data = model(&root, t.folder(), &t.stem)?;
                Ok(Done::Bones(t.stem, Box::new(maker::skeleton(&data).map_err(say)?)))
            }));
        }
    }

    fn middle(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let mut new = None;
        ui.horizontal_wrapped(|ui| {
            for (pose, name) in POSES {
                if ui.add_enabled(self.fitted.is_some(), egui::Button::selectable(self.pose == pose, name)).clicked() {
                    new = Some(pose);
                }
            }
        });
        if let Some(pose) = new {
            self.pose = pose;
            self.draw(false);
        }
        let rect = ui.available_rect_before_wrap();
        if self.figure.is_none() {
            theme::empty_state(ui, rect, icon::USER_SWITCH, "No model yet", "Choose a person on the right. A .glb with a skeleton works best.", "You see it standing, driving and with bent arms before anything is written.");
        } else {
            self.stage.show(ui, rect, shared.gpu.as_ref());
        }
    }

    fn side(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let free = self.job.is_none();
        let width = vec2(ui.available_width(), 30.0);
        let secondary = palette(ui).secondary;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            kit::heading(ui, "Your model");
            ui.add_enabled_ui(free, |ui| {
                if theme::sized_button(ui, icon::FOLDER_OPEN, "Choose a model", if self.figure.is_none() { Kind::Accent } else { Kind::Standard }, width).on_hover_text(".glb, .gltf, .obj, .zip, .ydd").clicked()
                    && let Some(path) = kit::pick("Models", &["glb", "gltf", "obj", "zip", "ydd"])
                {
                    self.choose_model(ui.ctx(), shared, path);
                }
            });
            if !free {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Working...");
                });
            }
            let Some(figure) = self.figure.clone() else { return };
            ui.label(RichText::new(format!("{}  ·  {} triangles  ·  {} materials", self.path.as_deref().map(kit::file_name).unwrap_or_default(), figure.triangles(), figure.groups.len())).size(11.0).color(secondary));
            if self.fitted.is_none() || figure.guessed {
                ui.add_enabled_ui(free, |ui| {
                    if theme::sized_button(ui, icon::ARROW_CLOCKWISE, "Turn", Kind::Standard, width).on_hover_text("If the person does not look at you").clicked()
                        && let Some(path) = self.path.clone()
                    {
                        self.turn = (self.turn + 1) % 4;
                        self.choose_model(ui.ctx(), shared, path);
                    }
                });
            }
            for note in figure.notes.iter().take(5) {
                theme::caption(ui, note, 11.0);
            }
            if !self.lost.is_empty() {
                kit::heading(ui, "Bones to name");
                theme::caption(ui, "These were not found by their names. Choose which bone of your model it is.", 11.0);
                let choices: Vec<(&str, &str)> = std::iter::once(("", "Choose...")).chain(figure.bones.iter().map(|b| (b.name.as_str(), b.name.as_str()))).collect();
                let mut changed = false;
                for lost in self.lost.clone() {
                    let mut now = self.own.get(lost).cloned().unwrap_or_default();
                    ui.label(RichText::new(lost).size(12.0));
                    if theme::combo(ui, lost, ui.available_width(), &mut now, &choices) {
                        if now.is_empty() { self.own.remove(lost); } else { self.own.insert(lost.into(), now); }
                        changed = true;
                    }
                }
                if changed {
                    self.fit(false);
                }
            }
            kit::heading(ui, "Size");
            ui.horizontal(|ui| {
                ui.label("Most triangles");
                ui.add(egui::DragValue::new(&mut self.most).range(5_000..=200_000).speed(500));
            });
            if figure.triangles() > self.most {
                theme::caption(ui, "The model is made lighter when it is written.", 11.0);
            }

            kit::heading(ui, "Use it");
            let ready = free && self.fitted.is_some() && self.target.is_some() && self.target.as_ref().is_some_and(|t| t.stem == self.of);
            match &self.target {
                Some(t) => drop(ui.label(format!("In the place of {}", t.label))),
                None => drop(theme::caption(ui, "Choose on the left who is replaced.", 12.0)),
            }
            let mut go: Option<Option<PathBuf>> = None;
            ui.add_enabled_ui(ready, |ui| {
                if theme::sized_button(ui, icon::DOWNLOAD_SIMPLE, "Put into the game", Kind::Accent, width).on_hover_text("Into the folder mediapc. The files in media stay").clicked() {
                    go = Some(None);
                }
                if theme::sized_button(ui, icon::EXPORT, "Export", Kind::Standard, width).on_hover_text("A folder mediapc with the same files").clicked()
                    && let Some(folder) = rfd::FileDialog::new().pick_folder()
                {
                    go = Some(Some(folder));
                }
            });
            if let (Some(to), Some(root), Some(t)) = (go, self.root.clone(), self.target.clone()) {
                let (own, most) = (self.own.clone(), self.most);
                self.job = Some(Job::start(ui.ctx(), move || write(&root, &t, &figure, &own, most, to)));
            }
            if let Some(root) = &self.root {
                let mut placed = Placed::of("Characters");
                if free && placed.any(root) && theme::sized_button(ui, icon::ARROW_COUNTER_CLOCKWISE, "Take out", Kind::Ghost, width).on_hover_text("Removes all characters of this page and puts replaced files back").clicked() {
                    match placed.take_out(root) {
                        Ok(_) => shared.status = "The characters of the game are as before.".into(),
                        Err(e) => shared.error(e),
                    }
                }
            }
            theme::caption(ui, "Not tried in the game yet. Movement of the face, glass and bumps do not come along.", 11.0);
            theme::caption(ui, placed::RULES, 11.0);
        });
    }
}

fn write(root: &Path, t: &Target, f: &Figure, own: &BTreeMap<String, String>, most: usize, to: Option<PathBuf>) -> Result<Done, String> {
    let files = make(root, t, f, own, most)?;
    let mut placed = Placed::of("Characters");
    let mut out = Vec::new();
    for (path, data) in files {
        let target = tuner::inside(to.as_deref().unwrap_or(root), &format!("mediapc/{path}"));
        if to.is_some() {
            std::fs::create_dir_all(target.parent().unwrap_or(&target)).map_err(say)?;
            kit::write_file(&target, &data)?;
        } else {
            placed.put(&target, |new| kit::write_file(new, &data))?;
        }
        out.push(target);
    }
    Ok(Done::Made(out, to.is_none()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use torqsmith_formats::zip_write;

    #[test]
    fn a_person_comes_into_the_game_and_out_again() {
        let home = std::env::temp_dir().join(format!("torqsmith-people-{}", std::process::id()));
        let game = home.join("game");
        let media = game.join("media");
        for f in [maker::OUTFITS, maker::DRIVERS, "CharacterCustomisation"] {
            std::fs::create_dir_all(media.join(f)).unwrap();
        }
        let zip = |folder: &str, stem: &str, body: &str| {
            for end in maker::ENDS {
                let name = format!("{stem}{end}");
                zip_write::create_from(&media.join(folder).join(format!("{name}.zip")), vec![(format!("{name}.modelbin"), maker::samples::native(body))]).unwrap();
            }
        };
        zip(maker::OUTFITS, maker::VERTICES, "Body");
        zip(maker::OUTFITS, maker::MATERIAL, "Body");
        zip(maker::DRIVERS, "Driver_Angelo_M", "Male_Body");
        let d = maker::VERTICES;
        let list = format!("<Assets><Asset id=\"Outfit_Dinosaur\"><variant skeleton=\"female\" foreground=\"{d}\\{d}.modelbin\" player=\"{d}_Driver\\{d}_Driver.modelbin\" nonplayer=\"{d}_AI\\{d}_AI.modelbin\"/></Asset><Asset id=\"Driver_Angelo\"><variant skeleton=\"male\"></variant></Asset></Assets>");
        std::fs::write(media.join(maker::LIST), &list).unwrap();
        let all = look(&game).unwrap();
        assert_eq!(all.iter().map(|t| t.label.as_str()).collect::<Vec<_>>(), ["Dinosaur (Female)", "Angelo (Male)"]);
        let path = home.join("p.glb");
        std::fs::write(&path, maker::samples::person(&|n| n.to_owned(), true, 0.0, 1.0)).unwrap();
        let f = maker::read(&path, 0).unwrap();
        for (t, count) in all.iter().zip([3, 4]) {
            let Done::Made(files, false) = write(&game, t, &f, &BTreeMap::new(), 1000, Some(home.join("out"))).unwrap() else { panic!() };
            assert!(files.len() == count && files.iter().all(|f| f.is_file() && f.starts_with(home.join("out/mediapc"))));
            assert!(entries(&files[0]).unwrap().iter().any(|e| e.0 == "own_0_diff.swatchbin"));
        }
        assert!(std::fs::read_to_string(home.join("out/mediapc").join(maker::LIST)).unwrap().contains("cullslots"));
        assert_eq!(std::fs::read_to_string(media.join(maker::LIST)).unwrap(), list, "media stays");

        // into the game: what was there comes back
        let mut placed = Placed::at(home.join("keep"));
        let target = game.join("mediapc/x/list.xml");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(&target, "old").unwrap();
        for text in ["new", "newer"] {
            placed.put(&target, |p| kit::write_file(p, text.as_bytes())).unwrap();
        }
        placed.put(&game.join("mediapc/y.zip"), |p| kit::write_file(p, b"y")).unwrap();
        assert!(placed.any(&game) && std::fs::read_to_string(&target).unwrap() == "newer");
        assert_eq!(Placed::at(home.join("keep")).take_out(&game), Ok(2));
        assert!(std::fs::read_to_string(&target).unwrap() == "old" && !game.join("mediapc/y.zip").exists());
        std::fs::remove_dir_all(home).unwrap();
    }
}
