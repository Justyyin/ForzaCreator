//! Vehicle Browser: all vehicles of the game, whole and painted.

use super::{
    engine::{self, Gta, Runner, Task, finished},
    hand_over, last_name,
};
use crate::{
    app::Shared,
    car_stage,
    data::Page,
    kit::{self, ToolPage},
    stage::Stage,
    theme::{self, Kind, palette, strong},
    view::SCENES,
};
use eframe::egui::{self, Color32, RichText, ScrollArea, Sense, Ui, vec2};
use egui_phosphor::regular as icon;
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Clone, Default, Deserialize, serde::Serialize, PartialEq, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Vehicle {
    pub name: String,
    pub class: String,
    pub high: Option<String>,
    pub medium: Option<String>,
    pub low: Option<String>,
    pub parts: Vec<String>,
}

pub const GROUPS: [&str; 7] = ["Cars", "Bikes and quads", "Boats", "Aircraft", "Vans, trucks, buses, trailers", "Emergency and military", "Other"];

impl Vehicle {
    pub fn group(&self) -> &'static str {
        match self.class.as_str() {
            c if c.starts_with("cars_") => GROUPS[0],
            c if c.starts_with("boats_") => GROUPS[2],
            "motorbikes" | "quads" | "bicycles-scooters-mobility" => GROUPS[1],
            "flyers" => GROUPS[3],
            "vans" | "trucks" | "bus" | "trailers" => GROUPS[4],
            "police" | "ambulance" | "fire" | "military" | "security" | "coastguard" => GROUPS[5],
            _ => GROUPS[6],
        }
    }

    /// `cars_sport-classic` becomes "Sport classic".
    pub fn class_label(&self) -> String {
        let text = match self.class.as_str() {
            "flyers" => "aircraft".into(),
            "bicycles-scooters-mobility" => "bicycles and scooters".into(),
            "no_category" => "other".into(),
            c => match (c.strip_prefix("cars_"), c.strip_prefix("boats_")) {
                (Some(rest), _) => rest.to_owned(),
                (_, Some(rest)) => format!("boat, {rest}"),
                _ => c.to_owned(),
            },
        };
        let text = text.replace(['-', '_'], " ");
        let mut letters = text.chars();
        letters.next().map(|c| c.to_uppercase().chain(letters).collect()).unwrap_or_default()
    }

    /// Models with their names, the finest first
    fn details(&self) -> Vec<(&'static str, &String)> {
        let all = [("High", &self.high), ("Medium", &self.medium), ("Low", &self.low)];
        all.into_iter().filter_map(|(n, e)| Some((n, e.as_ref()?))).collect()
    }
}

/// All vehicles, kept in the work folder until the game changes
pub fn all(run: &Runner, again: bool) -> Result<Vec<Vehicle>, String> {
    let now = Gta::now();
    let kept = now.work().join("vehicles/list.json");
    let read = |text: &str| serde_json::from_str::<serde_json::Value>(text).ok().and_then(|v| serde_json::from_value::<Vec<Vehicle>>(v["vehicles"].clone()).ok());
    if !again && engine::fresh(&kept, "levels.rpf") && let Some(all) = std::fs::read_to_string(&kept).ok().and_then(|t| read(&t)) {
        return Ok(all);
    }
    let answer = run.core(&["vehicles", "--game", &now.game])?.to_string();
    let mut all = read(&answer).ok_or("The list of vehicles could not be read")?;
    if all.is_empty() {
        return Err("No vehicles were found. Update the name list in the GTA 6 Setup, then press Reload.".into());
    }
    all.sort_by(|a, b| a.name.cmp(&b.name));
    // Without this file the list is only read again next time.
    let _ = std::fs::create_dir_all(kept.parent().expect("has one")).and_then(|()| std::fs::write(&kept, answer));
    Ok(all)
}

/// The whole vehicle as glTF: painted, with rims and tires
pub fn assemble(run: &Runner, entry: &str, paint: Option<&str>) -> Result<PathBuf, String> {
    let now = Gta::now();
    let raw = engine::model(run, entry)?;
    let stem = last_name(entry).rsplit_once('.').map_or(entry, |n| n.0);
    let out = now.work().join("vehicles/whole").join(format!("{stem}{}.glb", paint.map(|p| format!("-{p}")).unwrap_or_default()));
    std::fs::create_dir_all(out.parent().expect("has one")).map_err(|e| e.to_string())?;
    run.say(format!("Assembling {stem}"));
    let (raw, target) = (raw.to_string_lossy(), out.to_string_lossy());
    let mut arguments = vec!["vehicle-finish", "--game", &now.game, &raw, "--entry", entry, "--out", &target];
    if let Some(paint) = paint {
        arguments.extend(["--paint", paint]);
    }
    run.core(&arguments)?;
    Ok(out)
}

/// The game gives paints in linear light.
pub fn shown_color(hex: &str) -> Color32 {
    let value = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    let [_, r, g, b] = value.to_be_bytes();
    let light = |v: u8| egui::ecolor::gamma_u8_from_linear_f32(v as f32 / 255.0);
    Color32::from_rgb(light(r), light(g), light(b))
}

fn paint_of(color: [u8; 3]) -> String {
    let dark = |v: u8| (egui::ecolor::linear_f32_from_gamma_u8(v) * 255.0).round() as u8;
    color.map(|c| format!("{:02X}", dark(c))).concat()
}

enum Done {
    List(Vec<Vehicle>),
    Paints(String, Vec<String>),
    /// A model for the picture here
    Shown(Box<crate::loader::Loaded>, PathBuf),
    Exported(PathBuf),
}

pub struct VehiclePage {
    all: Vec<Vehicle>,
    listed: String,
    search: String,
    group: String,
    current: Option<Vehicle>,
    detail: usize,
    paints: Vec<String>,
    paint: Option<String>,
    own: [u8; 3],
    part: Option<String>,
    task: Option<Task<Done>>,
    colors: Option<Task<Done>>,
    stage: Stage,
    /// The file that is shown
    shown: Option<PathBuf>,
}

impl Default for VehiclePage {
    fn default() -> Self {
        let mut stage = Stage::default();
        stage.options.single_color = false;
        stage.options.choose_scene(SCENES.iter().position(|s| s.0 == "Studio").unwrap_or(0));
        Self { all: Vec::new(), listed: String::new(), search: String::new(), group: "All".into(), current: None, detail: 0, paints: Vec::new(), paint: None, own: [180, 20, 30], part: None, task: None, colors: None, stage, shown: None }
    }
}

impl ToolPage for VehiclePage {
    fn open(&mut self, _ctx: &egui::Context, _shared: &mut Shared, _path: PathBuf) {}

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        for result in [finished(ui.ctx(), &mut self.task), finished(ui.ctx(), &mut self.colors)].into_iter().flatten() {
            match result {
                Ok(done) => self.done(shared, done),
                Err(e) => shared.error(e),
            }
        }
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            if !super::ready(ui, shared) {
                return;
            }
            let game = Gta::now().game;
            if self.listed != game && self.task.is_none() {
                self.listed = game;
                self.list(ui.ctx(), false);
            }
            car_stage::columns(ui, "gta-vehicles", |ui, column| match column {
                0 => self.choose(ui),
                1 => self.middle(ui, shared),
                _ => self.side(ui, shared),
            });
        });
    }
}

impl VehiclePage {
    fn done(&mut self, shared: &mut Shared, done: Done) {
        match done {
            Done::List(all) => {
                shared.status = format!("{} vehicles", all.len());
                self.all = all;
            }
            Done::Paints(name, paints) if self.current.as_ref().is_some_and(|c| c.name == name) => self.paints = paints,
            Done::Paints(..) => {}
            Done::Shown(loaded, path) => {
                let frame = self.shown.as_ref().is_none_or(|s| s.file_name() != path.file_name());
                self.stage.show_loaded(*loaded);
                if !frame {
                    self.stage.keep_camera();
                }
                self.shown = Some(path);
            }
            Done::Exported(path) => shared.saved(&path),
        }
    }

    fn list(&mut self, ctx: &egui::Context, again: bool) {
        self.task = Some(Task::start(ctx, "Reading the vehicles", move |run| all(run, again).map(Done::List)));
    }

    fn choose(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(strong("Vehicles", 14.0));
            if kit::command(ui, icon::ARROWS_CLOCKWISE, "", "Read the list again", self.task.is_none()) {
                self.list(ui.ctx(), true);
            }
        });
        kit::search_field(ui, &mut self.search, "Search vehicles");
        egui::ComboBox::from_id_salt("gta-group").width(ui.available_width()).selected_text(&self.group).show_ui(ui, |ui| {
            for name in ["All"].into_iter().chain(GROUPS) {
                ui.selectable_value(&mut self.group, name.to_owned(), name);
            }
        });
        let words = self.search.trim().to_lowercase();
        let fits = |v: &&Vehicle| (self.group == "All" || v.group() == self.group) && (v.name.to_lowercase().contains(&words) || v.class_label().to_lowercase().contains(&words));
        let found: Vec<&Vehicle> = self.all.iter().filter(fits).collect();
        ui.label(RichText::new(format!("{} of {}", found.len(), self.all.len())).size(11.0).color(palette(ui).secondary));
        let mut chosen = None;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, found.len(), |ui, range| {
            for vehicle in &found[range] {
                let now = self.current.as_ref().is_some_and(|c| c.name == vehicle.name);
                if kit::list_row(ui, now, &vehicle.name, &vehicle.class_label()).clicked() && !now {
                    chosen = Some((*vehicle).clone());
                }
            }
        });
        if let Some(vehicle) = chosen {
            self.pick(ui.ctx(), vehicle);
        }
    }

    fn pick(&mut self, ctx: &egui::Context, vehicle: Vehicle) {
        let name = vehicle.name.clone();
        self.current = Some(vehicle);
        (self.detail, self.paint, self.part) = (0, None, None);
        self.paints.clear();
        self.colors = Some(Task::start(ctx, "Reading the paints", move |run| {
            let answer = run.core(&["vehicle-paints", "--game", &Gta::now().game, &name])?;
            let paints = answer["paints"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(str::to_owned)).collect();
            Ok(Done::Paints(name, paints))
        }));
        self.show_vehicle(ctx, None);
    }

    fn entry(&self) -> Option<String> {
        let details = self.current.as_ref()?.details();
        details.get(self.detail).or(details.first()).map(|d| d.1.clone())
    }

    /// Makes the model and shows it here, or saves it to a file.
    fn show_vehicle(&mut self, ctx: &egui::Context, save: Option<PathBuf>) {
        let Some(entry) = self.entry() else { return };
        let paint = self.paint.clone();
        self.task = Some(Task::start(ctx, "Assembling", move |run| {
            let made = assemble(run, &entry, paint.as_deref())?;
            match save {
                Some(target) => {
                    kit::write_file(&target, &std::fs::read(&made).map_err(|e| e.to_string())?)?;
                    Ok(Done::Exported(target))
                }
                None => show(run, made),
            }
        }));
    }

    fn middle(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(task) = &self.task {
            super::working(ui, task);
        }
        let rect = ui.available_rect_before_wrap();
        if self.stage.view.is_none() {
            theme::empty_state(ui, rect, icon::CAR, "Pick a vehicle", "It is shown here whole, with its paint, rims and tires.", "The first look at a vehicle takes a moment; after that it opens at once.");
        } else {
            self.stage.show(ui, rect, shared.gpu.as_ref());
        }
    }

    fn side(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let Some(vehicle) = self.current.clone() else {
            ui.label(RichText::new("No vehicle chosen").color(palette(ui).secondary));
            return;
        };
        let free = self.task.is_none();
        ui.label(strong(&vehicle.name, 16.0));
        ui.label(RichText::new(vehicle.class_label()).size(12.0).color(palette(ui).secondary));
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            kit::heading(ui, "Detail");
            ui.horizontal(|ui| {
                for (i, (name, _)) in vehicle.details().iter().enumerate() {
                    if ui.add_enabled(free, egui::Button::new(*name).selected(self.detail == i)).clicked() && self.detail != i {
                        self.detail = i;
                        self.show_vehicle(ui.ctx(), None);
                    }
                }
            });
            kit::heading(ui, "Paint");
            let mut new = None;
            ui.horizontal_wrapped(|ui| {
                for paint in &self.paints {
                    let (rect, response) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                    ui.painter().rect_filled(rect.shrink(2.0), 5.0, shown_color(paint));
                    if self.paint.as_ref() == Some(paint) {
                        ui.painter().rect_stroke(rect, 6.0, egui::Stroke::new(1.5, palette(ui).text), egui::StrokeKind::Inside);
                    }
                    if response.on_hover_text(format!("Paint of the game, {paint}")).clicked() {
                        new = Some(paint.clone());
                    }
                }
            });
            if self.paints.is_empty() && self.colors.is_none() {
                ui.label(RichText::new("The game gives this one no paint of its own.").size(12.0).color(palette(ui).secondary));
            }
            ui.horizontal(|ui| {
                ui.color_edit_button_srgb(&mut self.own);
                if ui.add_enabled(free, egui::Button::new("Use this color")).clicked() {
                    new = Some(paint_of(self.own));
                }
            });
            if new.is_some() && free {
                self.paint = new;
                self.show_vehicle(ui.ctx(), None);
            }
            ui.add_space(8.0);
            let width = vec2(ui.available_width(), 30.0);
            ui.add_enabled_ui(free && self.shown.is_some(), |ui| {
                if theme::sized_button(ui, icon::CUBE, "Open in the 3D viewer", Kind::Accent, width).clicked()
                    && let Some(path) = self.shown.clone()
                {
                    shared.open_in(Page::GtaViewer, path);
                }
            });
            ui.add_enabled_ui(free, |ui| {
                if theme::sized_button(ui, icon::EXPORT, "Export GLB", Kind::Standard, width).clicked()
                    && let Some(path) = kit::pick_save(&format!("{}.glb", vehicle.name), "glTF", "glb")
                {
                    self.show_vehicle(ui.ctx(), Some(path));
                }
                if theme::sized_button(ui, icon::ARCHIVE, "Show in the archive", Kind::Standard, width).clicked()
                    && let Some(folder) = self.entry().and_then(|e| e.rsplit_once('/').map(|p| p.0.to_owned()))
                {
                    hand_over(shared, Page::GtaArchives, folder);
                }
            });
            kit::heading(ui, &format!("Add-on parts ({})", vehicle.parts.len()));
            for part in &vehicle.parts {
                let name = last_name(part).split('.').next().unwrap_or(part).trim_start_matches(&vehicle.name).trim_matches('_').replace('_', " ");
                if kit::list_row(ui, self.part.as_ref() == Some(part), &name, "").on_hover_text(part).clicked() && free {
                    self.part = Some(part.clone());
                    let entry = part.clone();
                    self.task = Some(Task::start(ui.ctx(), "Converting", move |run| show(run, engine::model(run, &entry)?)));
                }
            }
        });
    }
}

fn show(run: &Runner, path: PathBuf) -> Result<Done, String> {
    run.say("Opening the model");
    Ok(Done::Shown(Box::new(super::load_gltf(&path)?), path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_and_paints_read_well() {
        let of = |class: &str| Vehicle { class: class.into(), ..Vehicle::default() };
        assert_eq!((of("cars_sport-classic").class_label().as_str(), of("cars_sport-classic").group()), ("Sport classic", "Cars"));
        assert_eq!((of("boats_speed").class_label().as_str(), of("flyers").group()), ("Boat, speed", "Aircraft"));
        assert_eq!(shown_color("FF0000"), Color32::from_rgb(255, 0, 0));
        // A color goes to the game and back.
        let back = shown_color(&paint_of([200, 120, 60]));
        assert!(back.r().abs_diff(200) < 3 && back.g().abs_diff(120) < 3 && back.b().abs_diff(60) < 6, "{back:?}");
    }
}
