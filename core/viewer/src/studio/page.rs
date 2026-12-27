//! The page of the studio: the car in the middle, its surfaces on the left and what can be done on the right.

use crate::journal;
use super::{
    AREAS, Area, Car, Design, Game, any, drive_ui,
    livery::{Layer, SIDES},
    patterns::{FINISHES, Finish},
    wheel::Wheel,
};
use crate::{
    app::Shared,
    car_stage,
    data::Page,
    kit::{self, History, Job, ToolPage},
    loader,
    render::Lamp,
    stage::Stage,
    theme::{self, Kind, palette, strong},
    view::SCENES,
};
use eframe::egui::{self, Color32, RichText, ScrollArea, Sense, Ui, vec2};
use egui_phosphor::regular as icon;
use torqsmith_formats::{games::drive, glam::Vec3, paints, texture::Image};
use std::{path::{Path, PathBuf}, sync::Arc};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Paint,
    Livery,
    Wheels,
    Textures,
    Drive,
    Lights,
    Mod,
}

pub struct StudioPage {
    page: Page,
    viewer: Page,
    game: &'static (dyn Game + Sync),
    /// The two ways of a game: paint a car it has, or make a new one
    games: Vec<&'static (dyn Game + Sync)>,
    found: drive_ui::Found,
    path: Option<PathBuf>,
    /// Texture files the user added
    extra: Vec<PathBuf>,
    car: Option<Arc<Car>>,
    design: Design,
    history: Option<History<Design>>,
    mode: Mode,
    area: Area,
    chosen: Option<usize>,
    /// All surfaces of the area change together.
    together: bool,
    layer: Option<usize>,
    texture: Option<String>,
    search: String,
    stage: Stage,
    reading: Option<Job<Result<Car, String>>>,
    wheel: Option<Job<Result<Wheel, String>>>,
    writing: Option<Job<Result<Vec<PathBuf>, String>>>,
    /// Opened in the viewer after it was written
    show_after: bool,
    pictures: std::collections::HashMap<String, egui::TextureHandle>,
    fresh: bool,
}

/// What a design changes, for Update.md
fn changes(car: &Car, design: &Design) -> Vec<String> {
    let mut out = vec![format!("- Painted, from `{}`", kit::file_name(&car.path))];
    let hex = |c: [u8; 3]| format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
    for (old, new) in car.surfaces.iter().zip(&design.surfaces).filter(|s| s.0 != s.1) {
        let mut what = Vec::new();
        if old.color != new.color {
            what.push(format!("color {} → {}", hex(old.color), hex(new.color)));
        }
        if old.finish != new.finish {
            what.push(format!("material {}", new.finish.name()));
        }
        if old.texture != new.texture {
            what.push(format!("picture {}", new.texture.as_deref().unwrap_or("none")));
        }
        if old.alpha != new.alpha {
            what.push(format!("cover {} → {}", old.alpha, new.alpha));
        }
        out.push(format!("  - {} ({}): {}", new.name, AREAS.iter().find(|a| a.0 == new.area).map_or("", |a| a.1), what.join(", ")));
    }
    out.extend(design.pictures.keys().map(|p| format!("  - Picture `{p}`")));
    if !design.layers.is_empty() {
        out.push(format!("  - {} layers of a livery", design.layers.len()));
    }
    if design.wheel.is_some() {
        out.push("  - Other rims".into());
    }
    let d = &design.drive;
    if *d != Default::default() {
        out.push(format!("  - Driving: {:.0} kg, {:.0} Nm, {:.0} rpm, {:.0} km/h, {}, {} gears", d.mass, d.torque, d.redline, d.speed, d.driven(), d.gears.len()));
        out.push(format!("  - Damage: dents {:.2}, parts {:.2}, engine {:.2}", d.dents, d.parts, d.wear));
        out.push(format!("  - Headlights {}{}", hex(d.lights.head), d.lights.neon.map(|n| format!(", neon {}", hex(n))).unwrap_or_default()));
    }
    out
}

impl StudioPage {
    pub fn new(page: Page, viewer: Page, game: &'static (dyn Game + Sync)) -> Self {
        let mut stage = Stage::default();
        stage.options.single_color = false;
        stage.options.choose_scene(SCENES.iter().position(|s| s.0 == "Studio").unwrap_or(0));
        Self {
            page, viewer, game, games: vec![game], found: Default::default(), path: None, extra: Vec::new(), car: None, design: Design::default(), history: None, mode: Mode::Paint, area: Area::Body, chosen: None, together: true,
            layer: None, texture: None, search: String::new(), stage, reading: None, wheel: None, writing: None, show_after: false, pictures: Default::default(), fresh: false,
        }
    }

    /// Also makes new cars for the game.
    pub fn or(mut self, other: &'static (dyn Game + Sync)) -> Self {
        self.games.push(other);
        self
    }

    fn choose(&mut self, number: usize) {
        self.game = self.games[number];
        self.extra.clear();
        if !self.modes().iter().any(|m| m.0 == self.mode) {
            self.mode = Mode::Paint;
        }
    }

    fn modes(&self) -> Vec<(Mode, &'static str)> {
        let mut out = vec![(Mode::Paint, "Paint"), (Mode::Livery, "Livery"), (Mode::Wheels, "Wheels"), (Mode::Textures, "Textures")];
        if !self.game.drives().is_empty() {
            out.push((Mode::Drive, "Physics & sound"));
        }
        if self.game.moves() {
            out.push((Mode::Lights, "Lights"));
        }
        if self.game.makes_mods() {
            out.push((Mode::Mod, "Mod"));
        }
        out
    }

    /// Headlights and neon as lamps of the view
    fn lamps(&self, car: &Car) -> Vec<Lamp> {
        let l = &self.design.drive.lights;
        if !self.game.moves() {
            return Vec::new();
        }
        let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
        for part in car.parts.iter().filter(|p| !p.hidden) {
            for p in &part.geometry.positions {
                let p = part.place.transform_point3(*p);
                (low, high) = (low.min(p), high.max(p));
            }
        }
        if low.x > high.x {
            return Vec::new();
        }
        let color = |c: [u8; 3]| c.map(|v| (f32::from(v) / 255.0).powf(2.2));
        let plain = torqsmith_formats::car::Car { low, high, radius: (high.y - low.y) * 0.24, ..Default::default() };
        // The sizes of San Andreas and the other games lie around the middle, not on the ground.
        let mut out: Vec<Lamp> = drive::spots(&plain)[..2].iter().map(|s| Lamp { place: [s.place.x, low.y + (high.y - low.y) * 0.5, high.z + 0.05], reach: 7.0, color: color(l.head), strength: l.strength, direction: [0.0, -0.12, 1.0], bundle: 0.75 }).collect();
        if let Some(neon) = l.neon {
            for z in [-0.32, 0.0, 0.32] {
                for x in [-0.3, 0.3] {
                    out.push(Lamp { place: [(low.x + high.x) / 2.0 + (high.x - low.x) * x, low.y + 0.12, (low.z + high.z) / 2.0 + (high.z - low.z) * z], reach: 1.5, color: color(neon), strength: 1.6, direction: [0.0, -1.0, 0.0], bundle: 0.0 });
                }
            }
        }
        out
    }

    fn read(&mut self, ctx: &egui::Context) {
        let Some(path) = self.path.clone() else { return };
        let (game, extra) = (self.game, self.extra.clone());
        self.reading = Some(Job::start(ctx, move || game.read(&path, &extra)));
    }

    fn draw(&mut self) {
        let Some(car) = &self.car else { return };
        let loaded = self.design.preview(car, None);
        let camera = self.stage.view.as_ref().filter(|_| !self.fresh).map(|v| v.camera.clone());
        self.stage.show_loaded(loaded);
        if let (Some(camera), Some(view)) = (camera, &mut self.stage.view) {
            view.camera = camera;
            self.stage.keep_camera();
        }
        let lamps = self.lamps(car);
        if let Some(view) = &mut self.stage.view {
            view.more_lamps = lamps;
        }
        self.fresh = false;
    }

    fn changed(&mut self, key: &str) {
        if let Some(history) = &mut self.history {
            history.changed(&self.design, key);
        }
        self.draw();
    }

    fn receive(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        if let Some(result) = self.reading.as_ref().and_then(Job::poll) {
            self.reading = None;
            match result.and_then(|r| r) {
                Ok(car) => {
                    shared.status = car.notes.first().cloned().unwrap_or_else(|| format!("{} opened", car.title));
                    // Textures that were added later do not undo what was changed.
                    let same = self.car.as_ref().is_some_and(|c| c.path == car.path && c.surfaces.len() == car.surfaces.len());
                    if !same {
                        self.design = car.design();
                        self.design.info = any::names(&car.path);
                        if self.game.makes_mods() {
                            self.design.drive = any::usual(&car);
                        }
                        self.found = Default::default();
                        self.history = Some(History::new(&self.design));
                        (self.chosen, self.layer, self.texture, self.fresh) = (None, None, None, true);
                        self.area = AREAS.iter().map(|a| a.0).find(|a| car.surfaces.iter().any(|s| s.area == *a)).unwrap_or(Area::Other);
                    }
                    self.pictures.clear();
                    self.car = Some(Arc::new(car));
                    self.draw();
                }
                Err(e) => shared.error(e),
            }
        }
        if let Some(result) = self.wheel.as_ref().and_then(Job::poll) {
            self.wheel = None;
            match result.and_then(|r| r) {
                Ok(wheel) => {
                    if wheel.simplified {
                        shared.status = format!("{} was made lighter for the game", wheel.name);
                    }
                    self.design.wheel = Some(Arc::new(wheel));
                    self.changed("");
                }
                Err(e) => shared.error(e),
            }
        }
        if let Some(result) = self.writing.as_ref().and_then(Job::poll) {
            self.writing = None;
            match result.and_then(|r| r) {
                Ok(files) => {
                    if let Some(history) = &mut self.history {
                        history.dirty = false;
                    }
                    if let Some(first) = files.first() {
                        shared.saved(first);
                        if self.show_after {
                            shared.open_in(self.viewer, first.clone());
                        }
                    }
                }
                Err(e) => shared.error(e),
            }
        }
        if self.reading.is_some() || self.wheel.is_some() || self.writing.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        }
    }

    fn save(&mut self, ctx: &egui::Context, shared: &mut Shared, view: bool) {
        let Some(car) = self.car.clone() else { return };
        let Some(folder) = rfd::FileDialog::new().set_title("Folder for the finished car").pick_folder() else { return };
        // The opened files stay as they are.
        if car.path.parent() == Some(folder.as_path()) {
            return shared.error("Choose another folder than the one of the opened car, so that the original stays.");
        }
        let (game, design, extra) = (self.game, self.design.clone(), self.extra.clone());
        self.show_after = view;
        self.writing = Some(Job::start(ctx, move || {
            let lines = changes(&car, &design);
            match journal::quiet(|| game.write(&car, &design, &extra, &folder)) {
                Ok(files) => {
                    if let Some(first) = files.first() {
                        journal::update(first, &lines);
                        journal::errors(first, &[], false);
                    }
                    Ok(files)
                }
                Err(e) => {
                    let name = kit::file_name(&car.path);
                    journal::errors(&folder.join(&name), &[journal::Entry::failure(&e, &name)], true);
                    Err(e)
                }
            }
        }));
    }

    fn surfaces_to_change(&self) -> Vec<usize> {
        match self.chosen {
            Some(i) if !self.together => vec![i],
            _ => (0..self.design.surfaces.len()).filter(|i| self.design.surfaces[*i].area == self.area).collect(),
        }
    }
}

impl ToolPage for StudioPage {
    fn open(&mut self, ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        if let Some(i) = self.games.iter().position(|g| g.extensions().iter().any(|e| kit::has_extension(&path, e))) {
            self.choose(i);
            self.extra.clear();
            self.path = Some(path);
            self.read(ctx);
        } else {
            shared.error(self.game.hint());
        }
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        self.receive(ui.ctx(), shared);
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            self.header(ui, shared);
            ui.add_space(8.0);
            car_stage::columns(ui, "studio", |ui, column| match column {
                0 => self.left(ui),
                1 => self.middle(ui, shared),
                _ => self.right(ui, shared),
            });
        });
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        let what = std::env::var("TORQSMITH_DEMO").unwrap_or_default();
        self.mode = match what.as_str() { "drive" => Mode::Drive, "lights" => Mode::Lights, "livery" => Mode::Livery, "mod" => Mode::Mod, "wheels" => Mode::Wheels, "textures" => Mode::Textures, _ => Mode::Paint };
        self.design.drive.lights.neon = Some([40, 120, 255]);
        for surface in &mut self.design.surfaces {
            match surface.area {
                Area::Rims => (surface.color, surface.finish) = ([215, 170, 80], Finish::Metallic),
                Area::Interior => (surface.color, surface.finish) = ([170, 30, 30], Finish::Leather),
                _ => {}
            }
        }
        let logo = image::load_from_memory(include_bytes!("../../assets/logo.png")).unwrap().into_rgba8();
        let logo = Arc::new(Image { width: logo.width(), height: logo.height(), rgba: logo.into_raw() });
        if self.game.can_reshape() {
            self.design.layers = [0, 1, 2].map(|side| Layer { name: "logo.png".into(), picture: logo.clone(), side, at: [0.45, 0.72], size: 0.14, turn: 0.0, mirror: false, strength: 1.0 }).to_vec();
        }
        self.changed("");
    }
}

impl StudioPage {
    fn header(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(strong(self.page.tool().title, 20.0));
                let name = self.car.as_ref().map_or(self.game.title().to_owned(), |c| c.title.clone());
                ui.label(RichText::new(name).size(12.0).color(palette(ui).secondary));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let free = self.car.is_some() && self.writing.is_none();
                ui.add_enabled_ui(free, |ui| {
                    if theme::button(ui, icon::FLOPPY_DISK, "Save car", Kind::Accent).clicked() {
                        self.save(ui.ctx(), shared, false);
                    }
                });
                if kit::command(ui, icon::CUBE, "Save and view", "Saves the car and opens it in the full 3D viewer", free) {
                    self.save(ui.ctx(), shared, true);
                }
                let mut step = false;
                if let Some(history) = &mut self.history {
                    step = history.buttons(ui, &mut self.design);
                }
                if step {
                    self.draw();
                }
                let extra = self.game.extra();
                if !extra.ends.is_empty() && kit::command(ui, icon::IMAGES, extra.name, extra.hint, self.car.is_some()) {
                    if self.game.makes_mods() {
                        self.extra = kit::pick(extra.name, extra.ends).into_iter().collect();
                    } else {
                        self.extra.extend(kit::pick_many("Textures", extra.ends));
                        self.read(ui.ctx());
                    }
                }
                let mut ends: Vec<&str> = Vec::new();
                self.games.iter().flat_map(|g| g.extensions()).for_each(|e| if !ends.contains(e) { ends.push(e) });
                if kit::command(ui, icon::FOLDER_OPEN, "Open car", self.game.hint(), self.reading.is_none())
                    && let Some(path) = kit::pick(self.game.title(), &ends)
                {
                    self.open(ui.ctx(), shared, path);
                }
                if self.games.len() > 1 && self.reading.is_none() && self.writing.is_none() {
                    let now = usize::from(self.game.makes_mods());
                    for (i, (name, hint)) in [("Paint", "Changes the files of a car of this game"), ("New mod", "Makes a new car for this game out of any car")].into_iter().enumerate().rev() {
                        if ui.selectable_label(now == i, name).on_hover_text(hint).clicked() && now != i {
                            let fits = self.path.as_ref().is_some_and(|p| self.games[i].extensions().iter().any(|e| kit::has_extension(p, e)));
                            self.choose(i);
                            self.car = None;
                            self.stage.clear();
                            if fits {
                                self.read(ui.ctx());
                            } else {
                                self.path = None;
                            }
                        }
                    }
                }
                if self.reading.is_some() || self.writing.is_some() || self.wheel.is_some() {
                    ui.spinner();
                }
            });
        });
    }

    fn middle(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let rect = ui.available_rect_before_wrap();
        if self.stage.view.is_none() {
            ui.painter().rect_filled(rect, 10.0, Color32::from_rgb(0x12, 0x12, 0x15));
            theme::empty_state(ui, rect, icon::CAR_PROFILE, "No car open", self.game.hint(), "Paint, rims, cabin, glass, lamps, pictures and wheels are changed here. The opened files stay as they are.");
        } else {
            self.stage.show(ui, rect, shared.gpu.as_ref());
        }
    }

    fn left(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            for (mode, name) in self.modes() {
                if kit::pivot(ui, self.mode == mode, name) {
                    self.mode = mode;
                }
            }
        });
        ui.add_space(6.0);
        let Some(car) = self.car.clone() else { return };
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match self.mode {
            Mode::Paint => {
                for (area, name) in AREAS {
                    let count = self.design.surfaces.iter().filter(|s| s.area == area).count();
                    if count == 0 {
                        continue;
                    }
                    if kit::list_row(ui, self.area == area && self.chosen.is_none(), name, &if count == 1 { "1 surface".to_owned() } else { format!("{count} surfaces") }).clicked() {
                        (self.area, self.chosen) = (area, None);
                    }
                    if self.area != area {
                        continue;
                    }
                    for (i, surface) in self.design.surfaces.iter().enumerate().filter(|s| s.1.area == area) {
                        let detail = surface.slot.map_or_else(|| surface.finish.name(), |s| format!("{s}, chosen in the game"));
                        ui.indent(i, |ui| {
                            let response = kit::list_row(ui, self.chosen == Some(i), &surface.name, &detail);
                            if response.clicked() {
                                (self.chosen, self.together) = (Some(i), false);
                            }
                        });
                    }
                }
            }
            Mode::Livery => self.layers(ui, &car),
            Mode::Wheels => {
                kit::label(ui, "Any model of a wheel: a rim of FH5 or FH6, one from the Wheel Maker, or a file from Blender. It gets the size and the place of the old one.");
            }
            Mode::Drive => {
                kit::label(ui, "Power, gears, grip, damage and the sound of the engine. They are saved with the car.");
            }
            Mode::Lights => {
                kit::label(ui, "Headlights and the light under the car. A dark scene shows them best.");
            }
            Mode::Mod => {
                kit::label(ui, "Everything goes into one folder and one file ready for the game, with Update.md and Error.md beside it.");
            }
            Mode::Textures => {
                let names: std::collections::BTreeSet<&String> = car.pictures.keys().chain(self.design.pictures.keys()).collect();
                kit::search_field(ui, &mut self.search, "Search textures");
                let search = self.search.to_lowercase();
                let mut chosen = None;
                for name in names.into_iter().filter(|n| n.contains(&search)) {
                    let detail = if self.design.pictures.contains_key(name) { "Replaced" } else { "" };
                    if kit::list_row(ui, self.texture.as_ref() == Some(name), name, detail).clicked() {
                        chosen = Some(name.clone());
                    }
                }
                if chosen.is_some() {
                    self.texture = chosen;
                }
            }
        });
    }

    fn right(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let Some(car) = self.car.clone() else { return };
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            match self.mode {
                Mode::Paint => self.paint(ui, &car, shared),
                Mode::Livery => self.layer_settings(ui),
                Mode::Wheels => self.wheels(ui, &car),
                Mode::Textures => self.texture_settings(ui, &car, shared),
                Mode::Drive if !self.game.moves() => {
                    kit::label(ui, self.game.drives());
                }
                Mode::Drive => {
                    if drive_ui::drive(ui, shared, &mut self.design.drive, &mut self.found, self.game.drives()) {
                        self.changed("drive");
                    }
                }
                Mode::Lights => {
                    if drive_ui::lights(ui, &mut self.design.drive) {
                        self.changed("lights");
                    }
                }
                Mode::Mod => self.names(ui),
            }
            if !car.notes.is_empty() {
                kit::heading(ui, "Notes");
                for note in &car.notes {
                    ui.label(RichText::new(note).size(11.0).color(palette(ui).secondary));
                }
            }
        });
    }

    fn names(&mut self, ui: &mut Ui) {
        let wide = ui.available_width() - 12.0;
        ui.label(strong(self.game.title(), 15.0));
        kit::heading(ui, "Short name");
        kit::text_field(ui, &mut self.design.info.id, wide, "Small letters, digits and _");
        kit::heading(ui, "Name for players");
        kit::text_field(ui, &mut self.design.info.title, wide, "911 Turbo S");
        kit::heading(ui, "Author");
        kit::text_field(ui, &mut self.design.info.author, wide, "Your name");
        if let Err(e) = self.design.info.check() {
            kit::label(ui, &e.to_string());
        }
        let extra = self.game.extra();
        if !extra.ends.is_empty() {
            kit::heading(ui, extra.name);
            kit::label(ui, extra.hint);
            let text = self.extra.first().map_or_else(|| "Choose".to_owned(), |p| kit::file_name(p));
            if theme::sized_button(ui, icon::CAR, &text, Kind::Standard, vec2(wide, 30.0)).clicked() {
                self.extra = kit::pick(extra.name, extra.ends).into_iter().collect();
            }
        }
    }

    fn paint(&mut self, ui: &mut Ui, car: &Car, shared: &mut Shared) {
        let area = AREAS.iter().find(|a| a.0 == self.area).map_or("", |a| a.1);
        let list = self.surfaces_to_change();
        let Some(&first) = list.first() else { return };
        ui.label(strong(self.chosen.filter(|_| !self.together).map_or(area, |i| self.design.surfaces[i].name.as_str()), 15.0));
        if self.chosen.is_some() {
            ui.checkbox(&mut self.together, format!("All of {area}"));
        }
        let mut change: Option<(&str, Box<dyn Fn(&mut super::Surface)>)> = None;
        let now = self.design.surfaces[first].clone();
        kit::heading(ui, "Color");
        ui.horizontal(|ui| {
            let mut color = now.color;
            if ui.color_edit_button_srgb(&mut color).changed() {
                change = Some(("color", Box::new(move |s| (s.color, s.slot) = (color, None))));
            }
            ui.label(RichText::new(format!("#{:02X}{:02X}{:02X}", now.color[0], now.color[1], now.color[2])).monospace());
        });
        if let Some(slot) = now.slot {
            kit::label(ui, &format!("{slot} is chosen by the game. A color from here makes it fixed."));
        } else if list.iter().any(|i| car.surfaces[*i].slot.is_some()) && kit::command(ui, icon::CLOCK_COUNTER_CLOCKWISE, "Let the game choose", "Takes the fixed color back", true) {
            for i in &list {
                self.design.surfaces[*i] = car.surfaces[*i].clone();
            }
            return self.changed("");
        }
        kit::heading(ui, "Finish");
        ui.horizontal_wrapped(|ui| {
            for (finish, name) in FINISHES {
                if ui.selectable_label(now.finish == finish, name).clicked() {
                    change = Some(("", Box::new(move |s| s.finish = finish)));
                }
            }
        });
        if self.area == Area::Glass || now.alpha < 250 {
            kit::heading(ui, "Tint");
            let mut dark = 100.0 * f32::from(now.alpha) / 255.0;
            if ui.add(egui::Slider::new(&mut dark, 5.0..=100.0).suffix(" %")).on_hover_text("How much the glass hides").changed() {
                let alpha = (dark * 2.55) as u8;
                change = Some(("tint", Box::new(move |s| s.alpha = alpha)));
            }
        }
        if self.area == Area::Lamps {
            kit::label(ui, "The color tints the glass. A lamp with a fixed color is no longer switched on by the game; to keep it working, replace its picture under Textures.");
        }
        if self.area == Area::Plate {
            kit::label(ui, "The game writes a random number on its own plate textures. Give the plate a picture of yours to fix it.");
        }
        kit::heading(ui, "Picture");
        ui.horizontal(|ui| {
            if kit::command(ui, icon::IMAGE, "Own picture", "Puts a picture on this surface, as its texture lies", true)
                && let Some(path) = kit::pick("Pictures", &["png", "jpg", "jpeg", "webp", "bmp", "tga", "dds"])
            {
                match loader::read_logo(&path, false) {
                    Ok(image) => {
                        let name = free_name(&path, &self.design, car);
                        self.design.pictures.insert(name.clone(), Arc::new(image));
                        change = Some(("", Box::new(move |s| (s.texture, s.finish, s.color, s.slot) = (Some(name.clone()), Finish::Stock, [255; 3], None))));
                    }
                    Err(e) => shared.error(e),
                }
            }
            if kit::command(ui, icon::X, "None", "Takes the picture off", now.texture.is_some()) {
                change = Some(("", Box::new(|s| s.texture = None)));
            }
        });
        if let Some(texture) = &now.texture {
            kit::label(ui, texture);
        }
        kit::heading(ui, "Paints of Forza");
        kit::search_field(ui, &mut self.search, "Search 1000 paints");
        let search = self.search.to_lowercase();
        let found: Vec<usize> = paints::all().iter().enumerate().filter(|(_, p)| search.is_empty() && p.shop || !search.is_empty() && p.name.to_lowercase().contains(&search)).map(|p| p.0).take(240).collect();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            for i in found {
                let paint = &paints::all()[i];
                let (rect, response) = ui.allocate_exact_size(vec2(26.0, 22.0), Sense::click());
                let [r, g, b] = paint.color;
                ui.painter().rect_filled(rect, 5.0, Color32::from_rgb(r, g, b));
                if response.on_hover_text(format!("{}, {}", paint.name, Finish::of(i).name())).clicked() {
                    let (color, finish) = (paint.color, Finish::of(i));
                    // Camouflage brings its own colors.
                    let color = if matches!(finish, Finish::Camouflage(_)) { [255; 3] } else { color };
                    change = Some(("", Box::new(move |s| (s.color, s.finish, s.slot) = (color, finish, None))));
                }
            }
        });
        if let Some((key, work)) = change {
            for i in list {
                work(&mut self.design.surfaces[i]);
            }
            self.changed(key);
        }
    }

    fn layers(&mut self, ui: &mut Ui, car: &Car) {
        if !self.game.can_reshape() {
            kit::label(ui, "This game keeps the layout of the body in a file that is not written here. Replace the texture of the livery under Textures, or give a surface your own picture under Paint.");
            return;
        }
        let there = car.parts.iter().any(|p| car.wears_livery(p));
        if theme::sized_button(ui, icon::IMAGE, "Add picture", Kind::Accent, vec2(ui.available_width(), 30.0)).clicked() && there {
            for path in kit::pick_many("Pictures", &["png", "jpg", "jpeg", "webp", "bmp", "tga", "dds"]) {
                if let Ok(image) = loader::read_logo(&path, false) {
                    self.design.layers.push(Layer { name: kit::file_name(&path), picture: Arc::new(image), side: 0, at: [0.5; 2], size: 0.35, turn: 0.0, mirror: false, strength: 1.0 });
                    self.layer = Some(self.design.layers.len() - 1);
                }
            }
            self.changed("");
        }
        if !there {
            kit::label(ui, "This car has no painted body to put pictures on.");
        }
        ui.add_space(6.0);
        let mut chosen = None;
        for (i, layer) in self.design.layers.iter().enumerate().rev() {
            if kit::list_row(ui, self.layer == Some(i), &layer.name, SIDES[layer.side]).clicked() {
                chosen = Some(i);
            }
        }
        if chosen.is_some() {
            self.layer = chosen;
        }
    }

    fn layer_settings(&mut self, ui: &mut Ui) {
        let count = self.design.layers.len();
        let Some(i) = self.layer.filter(|i| *i < count) else {
            kit::label(ui, "Add a picture, then place it on a side of the car.");
            return;
        };
        let layer = &mut self.design.layers[i];
        ui.label(strong(&layer.name, 14.0));
        let (mut key, mut act) = (None, None);
        kit::heading(ui, "Side");
        ui.horizontal_wrapped(|ui| {
            for (side, name) in SIDES.iter().enumerate() {
                if ui.selectable_label(layer.side == side, *name).clicked() {
                    layer.side = side;
                    key = Some("");
                }
            }
        });
        kit::heading(ui, "Place");
        let [along, down] = &mut layer.at;
        for (value, name, range) in [(along, "Along", 0.0..=1.0), (down, "Down", 0.0..=1.0), (&mut layer.size, "Size", 0.02..=1.5), (&mut layer.turn, "Turn", -180.0..=180.0), (&mut layer.strength, "Strength", 0.0..=1.0)] {
            if ui.add(egui::Slider::new(value, range).text(name)).changed() {
                key = Some(name);
            }
        }
        if ui.checkbox(&mut layer.mirror, "Mirrored").changed() {
            key = Some("");
        }
        ui.horizontal_wrapped(|ui| {
            if kit::command(ui, icon::ARROW_UP, "", "In front", i + 1 < count) {
                act = Some(0);
            }
            if kit::command(ui, icon::ARROW_DOWN, "", "Behind", i > 0) {
                act = Some(1);
            }
            if kit::command(ui, icon::COPY, "Other side", "Puts a copy on the opposite side", layer.side < 2 || layer.side > 2) {
                act = Some(2);
            }
            if kit::command(ui, icon::TRASH, "Remove", "Takes the picture off", true) {
                act = Some(3);
            }
        });
        match act {
            Some(0) => {
                self.design.layers.swap(i, i + 1);
                self.layer = Some(i + 1);
            }
            Some(1) => {
                self.design.layers.swap(i, i - 1);
                self.layer = Some(i - 1);
            }
            Some(2) => {
                let mut copy = self.design.layers[i].clone();
                copy.side = [1, 0, 2, 4, 3][copy.side];
                (copy.at[0], copy.turn) = (1.0 - copy.at[0], -copy.turn);
                self.design.layers.push(copy);
                self.layer = Some(count);
            }
            Some(_) => {
                self.design.layers.remove(i);
                self.layer = None;
            }
            None => {}
        }
        if act.is_some() || key.is_some() {
            self.changed(key.unwrap_or(""));
        }
    }

    fn wheels(&mut self, ui: &mut Ui, car: &Car) {
        ui.label(strong("Wheels", 15.0));
        if !self.game.can_reshape() || !car.parts.iter().any(|p| p.wheel) {
            kit::label(ui, "The wheels of this file cannot be exchanged. Their paint is under Paint, Rims.");
            return;
        }
        if theme::sized_button(ui, icon::TIRE, "Choose a wheel", Kind::Accent, vec2(ui.available_width(), 30.0)).clicked()
            && let Some(path) = kit::pick("Wheel", &["modelbin", "zip", "glb", "gltf", "fbx", "obj", "dff"])
        {
            self.wheel = Some(Job::start(ui.ctx(), move || Wheel::open(&path)));
        }
        let Some(wheel) = self.design.wheel.clone() else {
            kit::label(ui, "The car has its own wheels.");
            return;
        };
        kit::label(ui, &format!("{}, {} surfaces", wheel.name, wheel.surfaces.len()));
        let mut new: Option<Wheel> = None;
        let copy = || Wheel { name: wheel.name.clone(), pieces: wheel.pieces.clone(), surfaces: wheel.surfaces.clone(), pictures: wheel.pictures.clone(), simplified: wheel.simplified };
        ui.horizontal(|ui| {
            if kit::command(ui, icon::SWAP, "Turn around", "Shows the other face", true) {
                new = Some(wheel.flipped());
            }
            if kit::command(ui, icon::CLOCK_COUNTER_CLOCKWISE, "Own wheels", "Back to the wheels of the car", true) {
                self.design.wheel = None;
                self.changed("");
            }
        });
        for (i, surface) in wheel.surfaces.iter().enumerate() {
            ui.horizontal(|ui| {
                let mut color = surface.color;
                if ui.color_edit_button_srgb(&mut color).changed() {
                    let mut wheel = copy();
                    wheel.surfaces[i].color = color;
                    new = Some(wheel);
                }
                let mut finish = surface.finish;
                egui::ComboBox::from_id_salt(("wheel", i)).selected_text(finish.name()).show_ui(ui, |ui| {
                    for (f, name) in FINISHES {
                        ui.selectable_value(&mut finish, f, name);
                    }
                });
                if finish != surface.finish {
                    let mut wheel = copy();
                    wheel.surfaces[i].finish = finish;
                    new = Some(wheel);
                }
                ui.label(RichText::new(&surface.name).size(11.0));
            });
        }
        if let Some(wheel) = new {
            self.design.wheel = Some(Arc::new(wheel));
            self.changed("wheel");
        }
    }

    fn texture_settings(&mut self, ui: &mut Ui, car: &Car, shared: &mut Shared) {
        let Some(name) = self.texture.clone() else {
            kit::label(ui, "Choose a texture on the left.");
            return;
        };
        let Some(image) = self.design.picture(car, &name).cloned() else { return };
        ui.label(strong(&name, 14.0));
        kit::label(ui, &format!("{} x {}", image.width, image.height));
        let key = format!("{name}{:p}", Arc::as_ptr(&image));
        let handle = self.pictures.entry(key).or_insert_with(|| {
            let small = loader::limited(Image { width: image.width, height: image.height, rgba: image.rgba.clone() }, 512).remove(0);
            ui.ctx().load_texture(&name, egui::ColorImage::from_rgba_unmultiplied([small.width as usize, small.height as usize], &small.rgba), Default::default())
        });
        let size = handle.resolution_vec2();
        ui.image((handle.id(), size * (ui.available_width() / size.x).min(1.0)));
        if kit::command(ui, icon::IMAGE, "Replace", "Any picture", true)
            && let Some(path) = kit::pick("Pictures", &["png", "jpg", "jpeg", "webp", "bmp", "tga", "dds"])
        {
            match loader::read_logo(&path, false) {
                Ok(new) => {
                    self.design.pictures.insert(name.clone(), Arc::new(new));
                    self.changed("");
                }
                Err(e) => shared.error(e),
            }
        }
        if kit::command(ui, icon::EXPORT, "Export PNG", "Saves the picture", true)
            && let Some(path) = kit::pick_save(&format!("{name}.png"), "Picture", "png")
        {
            let saved = image::RgbaImage::from_raw(image.width, image.height, image.rgba.clone()).ok_or("damaged".to_owned()).and_then(|i| i.save(&path).map_err(|e| e.to_string()));
            match saved {
                Ok(()) => shared.saved(&path),
                Err(e) => shared.error(e),
            }
        }
        if kit::command(ui, icon::CLOCK_COUNTER_CLOCKWISE, "Original", "The picture of the car", self.design.pictures.contains_key(&name) && car.pictures.contains_key(&name)) {
            self.design.pictures.remove(&name);
            self.changed("");
        }
    }
}

/// A short name for a new texture that nothing else has
fn free_name(path: &Path, design: &Design, car: &Car) -> String {
    let stem: String = path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).take(18).collect();
    let stem = if stem.is_empty() { "picture".into() } else { stem };
    (1..).map(|n| format!("tq_{stem}{n}")).find(|n| design.picture(car, n).is_none()).expect("endless")
}
