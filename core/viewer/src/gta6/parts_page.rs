//! Part Editor: moves, turns, resizes, hides and replaces the parts and lamps of a vehicle.

use super::{
    cars::{self, FINISHES, GROUPS, Part, Pose, Project, Source},
    engine::{Gta, Task, finished},
    handed,
    mod_bar::ModBar,
    vehicle_page::{self, Vehicle},
};
use crate::{
    app::Shared,
    car_stage,
    data::Page,
    kit::{self, History, ToolPage},
    loader::Loaded,
    stage::Stage,
    theme::{self, Kind, palette, strong},
    view::SCENES,
};
use eframe::egui::{self, RichText, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;
use torqsmith_formats::{geometry::Geometry, glam::{Mat3, Mat4, Vec3}, material::Look, scene::Scene, texture::Image};
use std::{collections::{BTreeMap, HashMap}, path::{Path, PathBuf}, sync::Arc};

/// A mesh of a file, with its look
type Shape = (String, Geometry, Look);

enum Done {
    List(Vec<Vehicle>),
    Opened(Box<Project>, Vec<Shape>, HashMap<String, Vec<Image>>, BTreeMap<String, Vec<Shape>>),
    Saved(Box<Project>, Vec<String>),
}

pub struct PartsPage {
    vehicles: Vec<Vehicle>,
    listed: bool,
    search: String,
    project: Option<Project>,
    history: Option<History<Vec<Part>>>,
    /// Meshes of the vehicle, by piece, and of files that were put on
    own: Vec<Shape>,
    files: BTreeMap<String, Vec<Shape>>,
    textures: Arc<HashMap<String, Vec<Image>>>,
    chosen: Option<usize>,
    group: Option<usize>,
    both: bool,
    notes: Vec<String>,
    task: Option<Task<Done>>,
    bar: ModBar,
    stage: Stage,
    fresh: bool,
}

impl Default for PartsPage {
    fn default() -> Self {
        let mut stage = Stage::default();
        stage.options.single_color = false;
        stage.options.choose_scene(SCENES.iter().position(|s| s.0 == "Studio").unwrap_or(0));
        Self { vehicles: Vec::new(), listed: false, search: String::new(), project: None, history: None, own: Vec::new(), files: BTreeMap::new(), textures: Arc::default(), chosen: None, group: None, both: true, notes: Vec::new(), task: None, bar: ModBar::default(), stage, fresh: true }
    }
}

/// Meshes in their places, with their looks and pictures
fn shapes(path: &Path) -> Result<(Vec<Shape>, HashMap<String, Vec<Image>>), String> {
    let loaded = super::load_gltf(path)?;
    let mut out = Vec::new();
    for i in &loaded.scene.instances {
        let normal = Mat3::from_mat4(i.transform).inverse().transpose();
        for (mesh, look) in loaded.scene.models[i.model].model.meshes.iter().zip(&loaded.looks[i.model]) {
            let g = Geometry {
                name: mesh.name.clone(),
                positions: mesh.positions.iter().map(|p| i.transform.transform_point3(*p)).collect(),
                normals: mesh.normals.iter().map(|n| (normal * *n).normalize_or_zero()).collect(),
                uvs: mesh.uvs.clone(),
                indices: mesh.indices.clone(),
                ..Geometry::default()
            };
            out.push((mesh.name.clone(), g, look.clone()));
        }
    }
    Ok((out, loaded.textures))
}

impl PartsPage {
    fn open_vehicle(&mut self, ctx: &egui::Context, vehicle: Vehicle, saved: Option<Project>) {
        self.task = Some(Task::start(ctx, "Opening the vehicle", move |run| {
            let (glb, mut project) = cars::open(run, &vehicle)?;
            let (own, textures) = shapes(&glb)?;
            if let Some(mut saved) = saved {
                // Pieces the vehicle has now, as they were changed
                for part in project.parts.iter_mut() {
                    if let Some(old) = saved.parts.iter().find(|p| p.source.is_none() && p.lamp == part.lamp && p.bone == part.bone) {
                        (part.hidden, part.pose) = (old.hidden, old.pose);
                    }
                }
                project.parts.extend(saved.parts.drain(..).filter(|p| p.source.is_some()));
                (project.files, project.picture, project.seats, project.clean) = (saved.files, saved.picture, saved.seats, saved.clean);
            }
            run.say("Opening the parts");
            let mut files = BTreeMap::new();
            for part in &project.parts {
                if let Some(s) = &part.source && !files.contains_key(&s.from) {
                    files.insert(s.from.clone(), shapes(Path::new(&s.from))?.0);
                }
            }
            Ok(Done::Opened(Box::new(project), own, textures, files))
        }));
    }

    fn open_saved(&mut self, ctx: &egui::Context) -> Result<(), String> {
        let now = Gta::now();
        let project = cars::saved(&now.mod_folder(&now.edit_mod)).ok_or_else(|| format!("{} changes no car yet", now.edit_mod))?;
        self.open_vehicle(ctx, project.vehicle.clone(), Some(project));
        Ok(())
    }

    fn done(&mut self, shared: &mut Shared, done: Done) {
        match done {
            Done::List(all) => self.vehicles = all,
            Done::Opened(project, own, textures, files) => {
                self.history = Some(History::new(&project.parts));
                (self.project, self.own, self.textures, self.files) = (Some(*project), own, Arc::new(textures), files);
                (self.chosen, self.fresh, self.notes) = (None, true, Vec::new());
                self.draw();
            }
            Done::Saved(project, notes) => {
                shared.status = "The car is saved".into();
                self.project = Some(*project);
                if let Some(h) = &mut self.history {
                    h.dirty = false;
                }
                self.notes = notes;
            }
        }
    }

    /// Puts the parts as they are now into the view.
    fn draw(&mut self) {
        let Some(project) = &self.project else { return };
        let (mut objects, mut looks) = (Vec::new(), Vec::new());
        let mut add = |shape: &Shape, place: Mat4, finish: Option<&str>, chosen: bool| {
            let mut g = shape.1.clone();
            let turn = Mat3::from_mat4(place).inverse().transpose();
            g.positions.iter_mut().for_each(|p| *p = place.transform_point3(*p));
            g.normals.iter_mut().for_each(|n| *n = (turn * *n).normalize_or_zero());
            let mut look = shape.2.clone();
            if let Some(f) = finish.and_then(|f| FINISHES.iter().find(|x| x.2 == f)).filter(|f| f.0 != "livery" && f.0 != "gauges") {
                look.color = Some(Vec3::from(f.3.map(|c| f32::from(c) / 255.0)));
                look.diffuse_texture = None;
                (look.transparent, look.alpha) = if f.0.starts_with("lamp") { (true, 0.5) } else { (false, 1.0) };
            } else if finish.is_some_and(|f| f.starts_with("window") || f.starts_with("windscreen")) {
                (look.color, look.transparent, look.alpha) = (Some(Vec3::splat(0.12)), true, 0.4);
            }
            if chosen {
                (look.color, look.diffuse_texture) = (Some(Vec3::new(0.35, 0.67, 1.0)), None);
            }
            g.material = format!("m{}", objects.len());
            objects.push(g);
            looks.push(look);
        };
        for shape in &self.own {
            // Wheels are no parts, and stay.
            match project.parts.iter().enumerate().find(|p| p.1.source.is_none() && !p.1.lamp && p.1.bone == shape.0) {
                Some((_, part)) if part.hidden => {}
                Some((i, part)) => add(shape, part.place(), None, self.chosen == Some(i)),
                None => add(shape, Mat4::IDENTITY, None, false),
            }
        }
        for (i, part) in project.parts.iter().enumerate().filter(|p| !p.1.hidden) {
            let chosen = self.chosen == Some(i);
            if part.lamp {
                // The lamp that is chosen is a small mark; all of them would hide the car.
                if chosen {
                    let look = self.own.first().map(|s| s.2.clone());
                    if let Some(look) = look {
                        add(&("lamp".into(), mark(), look), part.place() * Mat4::from_translation(Vec3::from(part.middle)), None, true);
                    }
                }
                continue;
            }
            for shape in part.source.iter().filter_map(|s| self.files.get(&s.from)).flatten() {
                add(shape, part.place(), part.finish.as_deref(), chosen);
            }
        }
        if objects.is_empty() {
            return self.stage.clear();
        }
        let camera = self.stage.view.as_ref().map(|v| v.camera.clone());
        let scene = Scene::from_objects(&project.vehicle.name, objects, Path::new("car.glb"));
        self.stage.show_loaded(Loaded { scene, looks: vec![looks], textures: (*self.textures).clone(), warnings: Vec::new(), own: Default::default(), shade: Default::default(), damaged: false });
        if let (Some(camera), Some(view), false) = (camera, &mut self.stage.view, self.fresh) {
            view.camera = camera;
            self.stage.keep_camera();
        }
        self.fresh = false;
    }

    fn changed(&mut self, key: &str) {
        if let (Some(h), Some(p)) = (&mut self.history, &self.project) {
            h.changed(&p.parts, key);
        }
        self.draw();
    }
}

/// A small double pyramid
fn mark() -> Geometry {
    let r = 0.06;
    let mut g = Geometry { positions: [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z].map(|p| p * r).to_vec(), indices: vec![0, 2, 4, 2, 1, 4, 1, 3, 4, 3, 0, 4, 2, 0, 5, 1, 2, 5, 3, 1, 5, 0, 3, 5], ..Geometry::default() };
    g.complete();
    g
}

impl ToolPage for PartsPage {
    fn open(&mut self, _ctx: &egui::Context, _shared: &mut Shared, _path: PathBuf) {}

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        match finished(ui.ctx(), &mut self.task) {
            Some(Ok(done)) => self.done(shared, done),
            Some(Err(e)) => shared.error(e),
            None => {}
        }
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            if self.project.is_none() && !super::ready(ui, shared) {
                return;
            }
            if !handed(Page::GtaParts).is_empty() && let Err(e) = self.open_saved(ui.ctx()) {
                shared.error(e);
            }
            if !self.listed && self.task.is_none() && Gta::now().problem().is_none() {
                self.listed = true;
                self.task = Some(Task::start(ui.ctx(), "Reading the vehicles", |run| vehicle_page::all(run, false).map(Done::List)));
            }
            let space = ui.available_size() - vec2(0.0, 44.0);
            ui.allocate_ui(space, |ui| {
                car_stage::columns(ui, "gta-parts", |ui, column| match column {
                    0 => self.list(ui, shared),
                    1 => self.middle(ui, shared),
                    _ => self.side(ui, shared),
                });
            });
            let dirty = self.history.as_ref().is_some_and(|h| h.dirty);
            let pressed = self.bar.show(ui, shared, dirty);
            if pressed.save && let Some(mut project) = self.project.clone() && self.task.is_none() {
                let now = Gta::now();
                let folder = now.mod_folder(&now.edit_mod);
                self.task = Some(Task::start(ui.ctx(), "Saving", move |run| cars::save(run, &mut project, &folder).map(|n| Done::Saved(Box::new(project), n))));
            }
        });
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        let part = |bone: &str, lamp| Part { bone: bone.into(), label: cars::friendly(bone), lamp, ..Part::default() };
        self.project = Some(Project { vehicle: Vehicle { name: "vitello".into(), ..Vehicle::default() }, parts: vec![part("bodyshell", false), part("bonnet", false), part("headlight_l", true)], ..Project::default() });
        self.history = self.project.as_ref().map(|p| History::new(&p.parts));
        self.own = ["bodyshell", "bonnet"].iter().enumerate().map(|(i, n)| {
            let mut g = mark();
            g.positions.iter_mut().for_each(|p| p.x += i as f32 * 0.2);
            let scene = Scene::from_objects("", vec![g.clone()], Path::new(""));
            let look = scene.look(0, &scene.models[0].model.meshes[0]);
            ((*n).to_owned(), g, look)
        }).collect();
        self.chosen = Some(1);
        self.draw();
    }
}

impl PartsPage {
    fn list(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let free = self.task.is_none() && self.history.as_ref().is_none_or(|h| !h.dirty);
        ui.horizontal(|ui| {
            if kit::command(ui, icon::CAR, "Vehicle", "Choose another vehicle", free) {
                self.project = None;
                self.stage.clear();
            }
            if kit::command(ui, icon::FOLDER_OPEN, "Open saved", "The car of the mod chosen below", free) && let Err(e) = self.open_saved(ui.ctx()) {
                shared.error(e);
            }
        });
        kit::search_field(ui, &mut self.search, "Search");
        let words = self.search.trim().to_lowercase();
        let Some(project) = &self.project else {
            let found: Vec<Vehicle> = self.vehicles.iter().filter(|v| v.name.to_lowercase().contains(&words)).cloned().collect();
            let mut chosen = None;
            ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, found.len(), |ui, range| {
                for v in &found[range] {
                    if kit::list_row(ui, false, &v.name, &v.class_label()).clicked() {
                        chosen = Some(v.clone());
                    }
                }
            });
            if let Some(v) = chosen.filter(|_| self.task.is_none()) {
                self.search.clear();
                self.open_vehicle(ui.ctx(), v, None);
            }
            return;
        };
        egui::ComboBox::from_id_salt("part-group").width(ui.available_width() - 8.0).selected_text(self.group.map_or("All parts", |g| GROUPS[g])).show_ui(ui, |ui| {
            ui.selectable_value(&mut self.group, None, "All parts");
            for (i, g) in GROUPS.iter().enumerate() {
                ui.selectable_value(&mut self.group, Some(i), *g);
            }
        });
        let found: Vec<usize> = project.parts.iter().enumerate().filter(|(_, p)| self.group.is_none_or(|g| cars::group(p) == g) && (p.label.to_lowercase().contains(&words) || p.bone.contains(&words))).map(|p| p.0).collect();
        let mut chosen = None;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, found.len(), |ui, range| {
            for &i in &found[range] {
                let p = &project.parts[i];
                let state = if p.hidden { if p.lamp { "off" } else { "taken off" } } else if p.source.is_some() { "new" } else if p.changed() { "changed" } else { &p.bone };
                if kit::list_row(ui, self.chosen == Some(i), &p.label, state).clicked() {
                    chosen = Some(i);
                }
            }
        });
        if let Some(i) = chosen {
            self.chosen = Some(i);
            self.draw();
        }
    }

    fn middle(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(task) = &self.task {
            super::working(ui, task);
        }
        let rect = ui.available_rect_before_wrap();
        if self.stage.view.is_none() {
            theme::empty_state(ui, rect, icon::WRENCH, "Pick a vehicle", "Its parts can be moved, turned, resized, taken off and replaced.", "A car from outside the game is put on with Auto Car.");
        } else {
            self.stage.show(ui, rect, shared.gpu.as_ref());
        }
    }

    fn side(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let (Some(project), Some(history)) = (&mut self.project, &mut self.history) else { return };
        let mut key = None;
        ui.horizontal(|ui| {
            if history.buttons(ui, &mut project.parts) {
                self.chosen = self.chosen.filter(|i| *i < project.parts.len());
                key = Some("");
            }
        });
        let mut add = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.label(strong(&project.vehicle.name, 16.0));
            for note in &self.notes {
                ui.label(RichText::new(note).size(11.0).color(palette(ui).secondary));
            }
            ui.horizontal(|ui| {
                if theme::button(ui, icon::PLUS, "Add part", Kind::Standard).on_hover_text("A .glb, .gltf or .obj").clicked() {
                    add = Some(false);
                }
            });
            let Some(i) = self.chosen else {
                ui.label(RichText::new("Pick a part on the left.").color(palette(ui).secondary));
                return;
            };
            let old = project.parts[i].clone();
            let mut part = old.clone();
            ui.label(strong(&part.label, 14.0));
            ui.horizontal_wrapped(|ui| {
                let hide = match (part.lamp, part.hidden) { (true, false) => "Switch off", (true, true) => "Switch on", (_, false) => "Take off", _ => "Put back" };
                if kit::command(ui, if part.hidden { icon::EYE } else { icon::EYE_SLASH }, hide, "", true) {
                    part.hidden = !part.hidden;
                }
                if !part.lamp && kit::command(ui, icon::SWAP, "Replace", "Puts a model of yours in its place", true) {
                    add = Some(true);
                }
                if kit::command(ui, icon::ARROW_COUNTER_CLOCKWISE, "Reset", "Back to its own place", part.pose != Pose::default()) {
                    part.pose = Pose::default();
                }
            });
            for (title, values, speed) in [("Move (m)", &mut part.pose.shift, 0.005), ("Turn (°)", &mut part.pose.turn, 0.5), ("Size", &mut part.pose.size, 0.01)] {
                if part.lamp && title == "Size" {
                    continue;
                }
                kit::label(ui, title);
                ui.horizontal(|ui| {
                    for (v, axis) in values.iter_mut().zip(["x ", "y ", "z "]) {
                        let limit = if title == "Size" { 0.01..=100.0 } else { -360.0..=360.0 };
                        ui.add(egui::DragValue::new(v).speed(speed).range(limit).prefix(axis).max_decimals(3));
                    }
                });
            }
            if cars::other_side(&part.bone).is_some() {
                ui.checkbox(&mut self.both, "Change both sides");
            }
            if part.source.is_some() {
                kit::heading(ui, "Finish");
                let now = part.finish.clone().unwrap_or_default();
                egui::ComboBox::from_id_salt("part-finish").width(ui.available_width() - 8.0).selected_text(cars::finish_name(&now).to_owned()).show_ui(ui, |ui| {
                    for f in FINISHES {
                        if ui.selectable_label(now == f.2, f.1).clicked() {
                            part.finish = Some(f.2.into());
                        }
                    }
                });
            }
            if part != old {
                if self.both && let Some(other) = cars::other_side(&part.bone).and_then(|b| project.parts.iter().position(|p| p.bone == b && p.lamp == part.lamp && p.source.is_none() == part.source.is_none())) {
                    (project.parts[other].pose, project.parts[other].hidden) = (part.pose.mirrored(), part.hidden);
                }
                project.parts[i] = part;
                key = Some("part");
            }
            kit::heading(ui, "Whole car");
            if ui.checkbox(&mut project.clean, "Clean paint").on_hover_text("Keeps rust and dirt of the game car off new parts").changed() {
                history.dirty = true;
            }
            ui.horizontal(|ui| {
                ui.label("Seats lower by");
                if ui.add(egui::DragValue::new(&mut project.seats).speed(0.005).range(0.0..=0.5).suffix(" m")).changed() {
                    history.dirty = true;
                }
            });
        });
        if let Some(replace) = add && let Some(path) = kit::pick("Models", &["glb", "gltf", "obj"]) {
            match self.put(ui.ctx(), path, replace) {
                Ok(()) => key = Some(""),
                Err(e) => shared.error(e),
            }
        }
        if let Some(key) = key {
            self.changed(key);
        }
    }

    /// Puts a file on the car, in the place of the chosen part or in the middle.
    fn put(&mut self, _ctx: &egui::Context, path: PathBuf, replace: bool) -> Result<(), String> {
        let path = if kit::has_extension(&path, "obj") {
            // Seen and built from the same file
            let objects = torqsmith_formats::import::load(&path).map_err(|e| e.to_string())?;
            let out = Gta::now().work().join("parts/models").join(format!("{}.glb", kit::file_name(&path)));
            std::fs::create_dir_all(out.parent().expect("has one")).map_err(|e| e.to_string())?;
            let made = torqsmith_formats::gltf::export(&objects, &[], &[], &|_| None).map_err(|e| e.to_string())?;
            kit::write_file(&out, &made)?;
            out
        } else {
            path
        };
        let (made, _) = shapes(&path)?;
        let project = self.project.as_mut().ok_or("Pick a vehicle first")?;
        let points = || made.iter().flat_map(|s| s.1.positions.iter());
        let (low, high) = points().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
        let old = self.chosen.filter(|_| replace).map(|i| project.parts[i].clone());
        let to = old.as_ref().map_or(Vec3::new(0.0, 0.6, 0.0), |p| Vec3::from(p.middle));
        let bone = old.as_ref().map_or_else(|| ["bodyshell", "chassis", "body"].into_iter().find(|b| project.parts.iter().any(|p| p.bone == *b)).unwrap_or("bodyshell").into(), |p| p.bone.clone());
        let fit = Mat4::from_translation(to - (low + high) / 2.0);
        let from = path.to_string_lossy().into_owned();
        if let Some(i) = self.chosen.filter(|_| replace) {
            project.parts[i].hidden = true;
        }
        project.parts.push(Part { bone, label: kit::file_name(&path), source: Some(Source { from: from.clone(), pieces: Vec::new() }), finish: Some("#00".into()), middle: to.to_array(), fit: fit.to_cols_array(), ..Part::default() });
        self.chosen = Some(project.parts.len() - 1);
        self.files.insert(from, made);
        Ok(())
    }
}
