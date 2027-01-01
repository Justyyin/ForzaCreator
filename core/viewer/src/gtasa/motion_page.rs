//! Animation Maker: packages of animations for San Andreas and MTA, changed or made from a model file.

use crate::{
    app::Shared,
    car_stage,
    games::output,
    journal,
    kit::{self, History, Job, ToolPage},
    stage::Stage,
    theme::{self, Kind, palette, strong},
    view::SCENES,
};
use eframe::egui::{self, RichText, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;
use std::{collections::HashMap, path::PathBuf};
use torqsmith_formats::{games::Info, glam::Vec3, gtasa::{dff::Dff, ifp::{Clip, Package}}, recipes::{self, Target}};
use torqsmith_gta6::sa_motion::{self, Body};

pub struct MotionPage {
    package: Package,
    path: Option<PathBuf>,
    chosen: usize,
    find: String,
    body: Option<(String, Body)>,
    /// The root is written as its place, not as the way from where it stands
    place: bool,
    source: Option<(PathBuf, Vec<(String, f32)>)>,
    job: Option<Job<Result<Clip, String>>>,
    time: f32,
    runs: bool,
    speed: f32,
    from: f32,
    to: f32,
    info: Info,
    history: History<Package>,
    shown: Option<(usize, u32)>,
    stage: Stage,
}

impl Default for MotionPage {
    fn default() -> Self {
        let mut stage = Stage::default();
        stage.options.choose_scene(SCENES.iter().position(|s| s.0 == "Studio").unwrap_or(0));
        let package = Package { name: "own".into(), clips: Vec::new() };
        Self { history: History::new(&package), package, path: None, chosen: 0, find: String::new(), body: None, place: false, source: None, job: None, time: 0.0, runs: true, speed: 1.0, from: 0.0, to: 0.0, info: Info { title: "My Animations".into(), id: "my_animations".into(), ..Info::default() }, shown: None, stage }
    }
}

impl MotionPage {
    fn changed(&mut self) {
        self.history.changed(&self.package, "");
        self.shown = None;
        self.choose(self.chosen);
    }

    fn choose(&mut self, k: usize) {
        self.chosen = k.min(self.package.clips.len().saturating_sub(1));
        self.time = 0.0;
        (self.from, self.to) = (0.0, self.package.clips.get(self.chosen).map_or(0.0, Clip::seconds));
    }

    fn take(&mut self, path: PathBuf) -> Result<String, String> {
        let name = kit::file_name(&path);
        let fail = |e: &dyn std::fmt::Display| format!("{name}: {e}");
        let end = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        Ok(match end.as_str() {
            "ifp" => {
                self.package = Package::read(&std::fs::read(&path).map_err(|e| fail(&e))?).map_err(|e| fail(&e))?;
                self.path = Some(path.clone());
                self.history = History::new(&self.package);
                self.shown = None;
                self.choose(0);
                if let Some(p) = self.body.as_ref().and_then(|b| b.1.written_as_place(&self.package.clips)) {
                    self.place = p;
                }
                format!("{} animations", self.package.clips.len())
            }
            "dff" => {
                let dff = Dff::read(&std::fs::read(&path).map_err(|e| fail(&e))?).map_err(|e| fail(&e))?;
                let body = Body::of(&dff).map_err(|e| fail(&e))?;
                if let Some(p) = body.written_as_place(&self.package.clips) {
                    self.place = p;
                }
                self.body = Some((name.clone(), body));
                self.shown = None;
                format!("{name} is the person now")
            }
            "glb" | "gltf" | "fbx" => {
                let list = sa_motion::animations(&path).map_err(|e| format!("{name}: {e:#}"))?;
                let text = format!("{name}: {} animations. Press the one you want", list.len());
                self.source = Some((path, list));
                text
            }
            _ => return Err(format!("{name}: open an .ifp, a person as .dff, or an animation as .glb or .fbx")),
        })
    }

    fn pick(&mut self, shared: &mut Shared, label: &str, ends: &[&str]) {
        if let Some(p) = kit::pick(label, ends) {
            match self.take(p) {
                Ok(t) => shared.status = t,
                Err(e) => shared.error(e),
            }
        }
    }

    fn left(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let wide = vec2(ui.available_width() - 8.0, 30.0);
        if theme::sized_button(ui, icon::FOLDER_OPEN, "Open an .ifp", Kind::Standard, wide).clicked() {
            self.pick(shared, "Animations", &["ifp"]);
        }
        ui.add_space(4.0);
        let person = self.body.as_ref().map_or("Choose a person (.dff)".to_owned(), |b| format!("Person: {}", b.0));
        if theme::sized_button(ui, icon::PERSON, &person, Kind::Standard, wide).on_hover_text("Take one out of gta3.img under IMG Archives. Its bones are needed to show and to make animations").clicked() {
            self.pick(shared, "People", &["dff"]);
        }
        ui.add_space(4.0);
        if ui.add_enabled_ui(self.body.is_some() && self.job.is_none(), |ui| theme::sized_button(ui, icon::PLUS, "Add from .glb or .fbx", Kind::Accent, wide)).inner.on_disabled_hover_text("Choose a person first").clicked() {
            self.pick(shared, "Animations", &["glb", "gltf", "fbx"]);
        }
        if let Some((path, list)) = self.source.clone() {
            kit::heading(ui, "In the file");
            ScrollArea::vertical().id_salt("motion source").max_height(150.0).show(ui, |ui| {
                for (k, (name, seconds)) in list.iter().enumerate() {
                    if kit::list_row(ui, false, if name.is_empty() { "Animation" } else { name }, &format!("{seconds:.1} s, press to add")).clicked() && self.job.is_none() {
                        self.add(ui.ctx(), &path, k, name);
                    }
                }
            });
        }
        kit::heading(ui, &format!("Animations ({})", self.package.clips.len()));
        kit::search_field(ui, &mut self.find, "Search");
        let find = self.find.to_lowercase();
        let rows: Vec<usize> = (0..self.package.clips.len()).filter(|k| self.package.clips[*k].name.to_lowercase().contains(&find)).collect();
        let height = 46.0;
        ScrollArea::vertical().id_salt("motion list").auto_shrink(false).show_rows(ui, height, rows.len(), |ui, range| {
            for k in range {
                let k = rows[k];
                let c = &self.package.clips[k];
                let detail = format!("{:.1} s, {} bones", c.seconds(), c.tracks.len());
                if kit::list_row(ui, k == self.chosen, &c.name.clone(), &detail).clicked() {
                    self.choose(k);
                }
            }
        });
    }

    fn add(&mut self, ctx: &egui::Context, path: &std::path::Path, animation: usize, name: &str) {
        let base: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
        let base = base.trim_matches('_').chars().take(20).collect::<String>();
        let mut clip = if base.is_empty() { "own".to_owned() } else { base };
        while self.package.clips.iter().any(|c| c.name.eq_ignore_ascii_case(&clip)) {
            clip = format!("{}_{}", clip.chars().take(18).collect::<String>(), self.package.clips.len());
        }
        let Some(body) = self.body.as_ref().map(|b| b.1.clone()) else { return };
        let (path, place) = (path.to_owned(), self.place);
        self.job = Some(Job::start(ctx, move || sa_motion::convert(&path, Some(&animation.to_string()), &body, &HashMap::new(), &clip, place).map_err(|e| format!("{}: {e:#}", kit::file_name(&path)))));
    }

    fn middle(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let clip = self.package.clips.get(self.chosen);
        let seconds = clip.map_or(0.0, Clip::seconds);
        let rect = ui.available_rect_before_wrap();
        let picture = egui::Rect::from_min_max(rect.min, rect.max - vec2(0.0, 44.0));
        let Some((_, body)) = &self.body else {
            theme::empty_state(ui, rect, icon::PERSON_SIMPLE_RUN, "Animations for San Andreas and MTA", "Choose a person of the game as .dff, then open an .ifp or add an animation from .glb or .fbx.", "You find people in models/gta3.img, for example with IMG Archives");
            return;
        };
        if self.runs && seconds > 0.0 {
            self.time = (self.time + ui.input(|i| i.stable_dt).min(0.1)) % seconds;
            ui.ctx().request_repaint();
        }
        let frame = (self.time * 30.0) as u32;
        if self.shown != Some((self.chosen, frame)) {
            let first = self.shown.is_none() && self.stage.view.is_none();
            let mut sticks = body.sticks(clip, self.time, self.place);
            sticks.name = "Person".into();
            sticks.material = "person".into();
            let low = body.sticks(None, 0.0, self.place).positions.iter().map(|p| p.y).fold(f32::MAX, f32::min);
            sticks.positions.iter_mut().for_each(|p| p.y -= low);
            self.stage.set(vec![sticks], vec![], first);
            if first {
                self.stage.look_from(Vec3::new(0.5, 0.15, -1.0));
            }
            self.shown = Some((self.chosen, frame));
        }
        self.stage.show(ui, picture, shared.gpu.as_ref());
        let bar = egui::Rect::from_min_max(picture.left_bottom() + vec2(0.0, 8.0), rect.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(bar), |ui| ui.horizontal(|ui| {
            if theme::button(ui, if self.runs { icon::PAUSE } else { icon::PLAY }, "", Kind::Standard).clicked() {
                self.runs = !self.runs;
            }
            ui.spacing_mut().slider_width = (ui.available_width() - 90.0).max(80.0);
            if ui.add(egui::Slider::new(&mut self.time, 0.0..=seconds.max(0.01)).suffix(" s").fixed_decimals(2)).changed() {
                self.runs = false;
            }
        }));
    }

    fn right(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ScrollArea::vertical().id_salt("motion right").auto_shrink(false).show(ui, |ui| {
            let wide = ui.available_width() - 8.0;
            if let Some(c) = self.package.clips.get_mut(self.chosen) {
                kit::heading(ui, "This animation");
                let mut done = false;
                if let Some(name) = kit::text_when_done(ui, ("clip name", self.chosen), &c.name, wide, "Name").filter(|n| !n.is_empty() && n.len() < 24 && n.is_ascii()) {
                    c.name = name;
                    done = true;
                }
                kit::row(ui, 90.0, "Speed", |ui| ui.add(egui::DragValue::new(&mut self.speed).range(0.05..=20.0).speed(0.01)));
                let button = |ui: &mut Ui, text: &str, hint: &str| theme::sized_button(ui, "", text, Kind::Standard, vec2(wide, 28.0)).on_hover_text(hint).clicked();
                if button(ui, "Change the speed", "2 is twice as fast") { c.faster(self.speed); self.speed = 1.0; done = true; }
                kit::row(ui, 90.0, "From", |ui| ui.add(egui::DragValue::new(&mut self.from).range(0.0..=self.to).speed(0.01).suffix(" s")));
                let end = c.seconds();
                kit::row(ui, 90.0, "To", |ui| ui.add(egui::DragValue::new(&mut self.to).range(self.from..=end).speed(0.01).suffix(" s")));
                if button(ui, "Keep only this part", "Cuts off what lies before and after") && self.to > self.from + 0.02 { c.cut(self.from, self.to); done = true; }
                if button(ui, "Make it go round", "The end goes over into the start, so it can play again and again") { c.round(0.25); done = true; }
                if button(ui, "Stay in place", "The person does not move away") { c.in_place(); done = true; }
                if button(ui, "Backwards", "") { c.backwards(); done = true; }
                if button(ui, "Take it out", "Undo brings it back") { self.package.clips.remove(self.chosen); done = true; }
                if done { self.changed(); }
            }
            ui.horizontal(|ui| {
                if self.history.buttons(ui, &mut self.package) {
                    self.shown = None;
                    self.choose(self.chosen);
                }
            });
            kit::heading(ui, "Height of the body");
            if ui.checkbox(&mut self.place, "Written as its place").on_hover_text("There are two ways to write it. The app finds out which one fits when you open an .ifp of the game together with a person. If the person sinks into the ground or floats, change this before you add an animation").changed() {
                self.shown = None;
            }
            kit::heading(ui, "Save");
            let some = !self.package.clips.is_empty();
            kit::label(ui, "Name inside the file");
            kit::text_field(ui, &mut self.package.name, wide, "own");
            if ui.add_enabled_ui(some, |ui| theme::sized_button(ui, icon::FLOPPY_DISK, "Save the .ifp", Kind::Accent, vec2(wide, 34.0))).inner.clicked() {
                self.save(shared);
            }
            kit::heading(ui, "For players of MTA");
            output::info_fields(ui, &mut self.info);
            ui.add_space(6.0);
            if ui.add_enabled_ui(some, |ui| theme::sized_button(ui, icon::PACKAGE, "Save a resource", Kind::Standard, vec2(wide, 34.0))).inner.on_hover_text("Each animation is a command with its name").clicked() {
                self.resource(shared);
            }
            ui.add_space(6.0);
            ui.label(strong("Plain game", 13.0));
            ui.label(RichText::new("Put the .ifp into modloader in place of anim/ped.ifp or another package. The animations of the package have to keep their names. Not tried in the game yet.").size(12.0).color(palette(ui).secondary));
        });
    }

    fn save(&mut self, shared: &mut Shared) {
        let data = match self.package.write() { Ok(d) => d, Err(e) => return shared.error(e.to_string()) };
        let name = self.path.as_ref().map_or_else(|| format!("{}.ifp", self.package.name), |p| kit::file_name(p));
        let Some(to) = kit::pick_save(&name, "Animations", "ifp") else { return };
        match kit::write_file(&to, &data) {
            Ok(()) => {
                journal::made(&to, &[format!("- Animations: {}", self.package.clips.iter().take(60).map(|c| c.name.as_str()).collect::<Vec<_>>().join(", "))]);
                shared.saved(&to);
            }
            Err(e) => shared.error(e),
        }
    }

    fn resource(&mut self, shared: &mut Shared) {
        let recipe = recipes::of(Target::Mta).into_iter().find(|r| r.title == "Animations");
        let (Some(recipe), Ok(data)) = (recipe, self.package.write()) else { return shared.error("The animations could not be written") };
        // names with spaces cannot be commands
        let list: Vec<String> = self.package.clips.iter().take(200).filter(|c| c.name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')).map(|c| format!("{}, {0}, loop", c.name)).collect();
        let mut values = recipe.usual();
        values.insert("list".into(), list.join("\n"));
        match recipe.make(&self.info, &values, None, &[("own.ifp".into(), data)]) {
            Ok(made) => output::to_folder(shared, &made, &self.info, "Animations", "MTA San Andreas"),
            Err(e) => shared.error(e.to_string()),
        }
    }
}

impl ToolPage for MotionPage {
    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(done) = self.job.as_ref().and_then(Job::poll) {
            self.job = None;
            match done.and_then(|d| d) {
                Ok(c) => {
                    shared.status = format!("{} was added", c.name);
                    self.package.clips.push(c);
                    self.chosen = self.package.clips.len() - 1;
                    self.changed();
                }
                Err(e) => shared.error(e),
            }
        }
        car_stage::columns(ui, "motion", |ui, column| match column {
            0 => self.left(ui, shared),
            1 => self.middle(ui, shared),
            _ => self.right(ui, shared),
        });
    }

    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        match self.take(path) {
            Ok(t) => shared.status = t,
            Err(e) => shared.error(e),
        }
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        self.body = Some(("sample.dff".into(), sa_motion::samples::body()));
        self.package.clips.push(sa_motion::samples::wave());
        self.changed();
        (self.runs, self.time) = (false, 0.4);
    }
}
