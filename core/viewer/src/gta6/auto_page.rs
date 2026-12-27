//! Auto Car for GTA VI: a car of any kind becomes a finished mod with one press.

use super::{
    cars::{self, Donor, Material, Order, Report},
    engine::{Gta, Task, finished},
    hand_over,
    vehicle_page::{self, Vehicle},
};
use crate::{
    app::Shared,
    data::Page,
    kit::{self, ToolPage},
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Sense, Ui, vec2};
use egui_phosphor::regular as icon;
use std::{collections::BTreeMap, path::PathBuf};

enum Done {
    Read(PathBuf, Vec<String>, Vec<Material>, Vec<Donor>, Vec<Vehicle>),
    Built(Report),
}

const FITS: [(&str, &str, &str); 4] = [("wheels", "By the wheels", "The wheels meet those of the game's car"), ("uniform", "Same shape", "Larger or smaller, but nothing is stretched"), ("bounds", "By the size", "Stretched to the size of the game's car"), ("none", "As it is", "Not scaled")];

#[derive(Default)]
pub struct AutoPage {
    model: Option<PathBuf>,
    told: Vec<String>,
    name: String,
    materials: Vec<Material>,
    donors: Vec<Donor>,
    vehicles: Vec<Vehicle>,
    donor: Option<String>,
    fit: usize,
    turns: u8,
    finishes: BTreeMap<String, String>,
    install: bool,
    report: Option<Report>,
    task: Option<Task<Done>>,
}

impl AutoPage {
    fn read(&mut self, ctx: &egui::Context, path: PathBuf) {
        let name: String = path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        *self = Self { name, install: self.install, ..Self::default() };
        let ready = Gta::now().problem().is_none();
        self.task = Some(Task::start(ctx, "Reading the car", move |run| {
            let (model, told) = cars::to_gltf(run, &path)?;
            let materials = cars::materials(run, &model, 0)?;
            // Without the game the car can be looked at, but not put on one.
            let (donors, vehicles) = if ready { (cars::donors(run, &model)?, vehicle_page::all(run, false)?) } else { (Vec::new(), Vec::new()) };
            Ok(Done::Read(model, told, materials, donors, vehicles))
        }));
    }
}

impl ToolPage for AutoPage {
    fn open(&mut self, ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        self.read(ctx, path);
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        match finished(ui.ctx(), &mut self.task) {
            Some(Ok(Done::Read(model, told, materials, donors, vehicles))) => (self.model, self.told, self.materials, self.donors, self.vehicles) = (Some(model), told, materials, donors, vehicles),
            Some(Ok(Done::Built(report))) => {
                shared.status = format!("{} is finished", self.name);
                self.report = Some(report);
            }
            Some(Err(e)) => shared.error(e),
            None => {}
        }
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            theme::page_header(ui, "Auto Car", "Choose any car and press one button: it is fitted, sorted into parts, lit, built, checked and packed.", |_| {});
            self.commands(ui, shared);
            ui.add_space(6.0);
            if let Some(task) = &self.task {
                super::working(ui, task);
            }
            if self.model.is_none() {
                if self.task.is_none() {
                    let rect = ui.available_rect_before_wrap();
                    theme::empty_state(ui, rect, icon::MAGIC_WAND, "No car chosen", "Cars of Forza, FiveM and Need for Speed, and models from Blender.", "A folder, a .zip, .yft, .glb, .gltf or .obj. The files you choose stay as they are.");
                }
                return;
            }
            kit::columns(ui, &[0.36, 0.64], |ui, column| if column == 0 { self.choices(ui, shared) } else { self.right(ui, shared) });
        });
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        self.model = Some("car.glb".into());
        self.name = "my-car".into();
        self.told = vec!["A car of Forza, with 4 files changed by its mod".into()];
        self.materials = [("Paint", "paint"), ("Window", "glass"), ("Headlight", "headlight"), ("Seat", "leather")].map(|m| Material { name: m.0.into(), finish: m.1.into(), guess: m.1.into(), triangles: 1200, ..Material::default() }).to_vec();
        self.report = Some(Report { done: vec!["48 parts put on and 12 lamps placed".into()], problems: vec![("The doors do not match".into(), "Choose a vehicle with the same doors.".into())], folder: "x".into() });
    }
}

impl AutoPage {
    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let free = self.task.is_none();
        ui.horizontal_wrapped(|ui| {
            if kit::command(ui, icon::FILE_PLUS, "Choose a file", "A .zip, .yft, .glb, .gltf or .obj", free)
                && let Some(path) = kit::pick("Cars", &["zip", "yft", "glb", "gltf", "obj"])
            {
                self.read(ui.ctx(), path);
            }
            if kit::command(ui, icon::FOLDER_OPEN, "Choose a folder", "An unpacked car of Forza, or a FiveM car", free)
                && let Some(path) = rfd::FileDialog::new().pick_folder()
            {
                self.read(ui.ctx(), path);
            }
            if kit::command(ui, icon::CUBE, "View in 3D", "The car as it was read", self.model.is_some()) {
                shared.open_in(Page::GtaViewer, self.model.clone().expect("checked"));
            }
        });
    }

    fn choices(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ScrollArea::vertical().id_salt("choices").auto_shrink(false).show(ui, |ui| {
            for line in &self.told {
                ui.label(RichText::new(line).size(12.0).color(palette(ui).secondary));
            }
            kit::heading(ui, "Mod");
            kit::text_field(ui, &mut self.name, ui.available_width(), "Name");
            kit::heading(ui, "Goes on");
            let shown = self.donor.clone().unwrap_or_else(|| self.donors.first().map_or("The most similar car".into(), |d| format!("{}, the most similar", d.name)));
            egui::ComboBox::from_id_salt("donor").width(ui.available_width() - 8.0).selected_text(shown).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.donor, None, "The most similar car");
                let near: Vec<&String> = self.donors.iter().take(12).map(|d| &d.name).collect();
                for name in near.iter().copied().chain(self.vehicles.iter().map(|v| &v.name).filter(|n| !near.contains(n))) {
                    ui.selectable_value(&mut self.donor, Some(name.clone()), name);
                }
            });
            kit::heading(ui, "How it fits");
            for (i, (_, name, hint)) in FITS.iter().enumerate() {
                ui.radio_value(&mut self.fit, i, *name).on_hover_text(*hint);
            }
            ui.horizontal(|ui| {
                ui.label("Turn");
                for n in 0..4u8 {
                    ui.selectable_value(&mut self.turns, n, format!("{}°", u16::from(n) * 90));
                }
            });
            ui.add_space(6.0);
            ui.checkbox(&mut self.install, "Install in the game when it is ready");
            ui.add_space(8.0);
            let problem = Gta::now().problem();
            let free = self.task.is_none() && problem.is_none();
            ui.add_enabled_ui(free, |ui| {
                if theme::sized_button(ui, icon::MAGIC_WAND, "Build the mod", Kind::Accent, vec2(ui.available_width(), 34.0)).clicked() {
                    let order = Order { path: self.model.clone().expect("read"), name: self.name.clone(), donor: self.donor.clone(), fit: FITS[self.fit].0.into(), turns: self.turns, finishes: self.finishes.clone(), install: self.install };
                    self.report = None;
                    self.task = Some(Task::start(ui.ctx(), "Building", move |run| cars::auto(run, &order).map(Done::Built)));
                }
            });
            if let Some(problem) = problem {
                ui.label(RichText::new(format!("Your own copy of GTA VI is needed to build: {problem}.")).size(12.0).color(palette(ui).secondary));
                if theme::button(ui, icon::GEAR, "Open Game Setup", Kind::Standard).clicked() {
                    shared.go(Page::GtaSetup);
                }
            }
        });
    }

    fn right(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(report) = &self.report {
            let mut edit = false;
            ui.horizontal(|ui| {
                ui.label(strong("Result", 14.0));
                edit = kit::command(ui, icon::WRENCH, "Open in the Part Editor", "Move, change and take off parts", true);
                if kit::command(ui, icon::FOLDER_OPEN, "Folder", "Update.md and Error.md are in it too", true) {
                    (shared.platform.open)(report.folder.as_os_str());
                }
            });
            report_lines(ui, &report.done, &report.problems);
            if edit {
                match Gta::change(|g| g.edit_mod = self.name.clone()) {
                    Ok(()) => hand_over(shared, Page::GtaParts, "saved"),
                    Err(e) => shared.error(e),
                }
            }
            ui.separator();
        }
        ui.label(strong("Materials", 14.0));
        ui.label(RichText::new("The finish of each was recognized. Change one where it is wrong.").size(12.0).color(palette(ui).secondary));
        ScrollArea::vertical().id_salt("materials").auto_shrink(false).show_rows(ui, 30.0, self.materials.len(), |ui, range| {
            for m in &self.materials[range] {
                ui.horizontal(|ui| {
                    ui.set_height(28.0);
                    let (dot, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                    let c = m.colour.as_ref().map_or([0.4; 3], |c| std::array::from_fn(|i| c.get(i).copied().unwrap_or(0.4)));
                    ui.painter().rect_filled(dot, 4.0, egui::Color32::from(egui::Rgba::from_rgb(c[0], c[1], c[2])));
                    let (rect, _) = ui.allocate_exact_size(vec2(230.0, 22.0), Sense::hover());
                    ui.painter().with_clip_rect(rect).text(rect.left_center(), egui::Align2::LEFT_CENTER, &m.name, egui::FontId::proportional(12.0), palette(ui).text);
                    if m.wheel {
                        ui.label(RichText::new("Wheel; the game's own is used").size(12.0).color(palette(ui).secondary));
                        return;
                    }
                    let now = self.finishes.get(&m.name).unwrap_or(&m.finish).clone();
                    let mut new = now.clone();
                    egui::ComboBox::from_id_salt(("finish", &m.name)).width(170.0).selected_text(name_of(&now)).show_ui(ui, |ui| {
                        for f in NAMES {
                            ui.selectable_value(&mut new, f.0.to_owned(), f.1);
                        }
                    });
                    if new != now {
                        if new == m.guess { self.finishes.remove(&m.name) } else { self.finishes.insert(m.name.clone(), new) };
                    }
                    ui.label(RichText::new(format!("{} triangles", m.triangles)).size(11.0).color(palette(ui).secondary));
                });
            }
        });
    }
}

/// Finishes the converter knows
const NAMES: [(&str, &str); 25] = [
    ("paint", "Body paint"), ("glass", "Glass"), ("headlight", "Headlight"), ("taillight", "Tail light"), ("brakelight", "Brake light"), ("indicator", "Indicator"), ("marker", "Side marker"), ("reverselight", "Reversing light"), ("foglight", "Fog light"), ("platelight", "Plate light"),
    ("metal", "Metal"), ("chrome", "Chrome"), ("darkmetal", "Dark metal"), ("enginemetal", "Engine metal"), ("enginepaint", "Engine paint"), ("rubber", "Rubber"), ("plastic", "Plastic"), ("softtrim", "Soft plastic"), ("leather", "Leather"), ("fabric", "Fabric"), ("carpet", "Carpet"),
    ("cabin", "Leather in its own color"), ("livery", "Its own picture"), ("gauges", "Working gauges"), ("none", "Left out"),
];

fn name_of(finish: &str) -> &str {
    NAMES.iter().find(|n| n.0 == finish).map_or(finish, |n| n.1)
}

/// What was done, then what is wrong with its solution
pub fn report_lines(ui: &mut Ui, done: &[String], problems: &[(String, String)]) {
    let p = palette(ui);
    ScrollArea::vertical().id_salt("report").max_height(260.0).show(ui, |ui| {
        for line in done {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(icon::CHECK).color(p.text));
                ui.label(RichText::new(line).size(12.0));
            });
        }
        for (what, help) in problems {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(icon::WARNING).color(p.critical));
                ui.label(RichText::new(what).size(12.0));
            });
            ui.label(RichText::new(format!("Solution: {help}")).size(11.0).color(p.secondary));
        }
    });
}
