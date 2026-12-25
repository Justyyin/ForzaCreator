//! Physics Definition Creator: collision shapes and mass of a car.

use crate::{
    app::Shared,
    data::Page,
    kit::{self, ToolPage, command},
    theme::{self, Kind, strong},
};
use eframe::egui::{self, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    glam::Vec3,
    model,
    physics::{self, Definition, Mode, Physics, Shape, TYPES},
};
use std::path::{Path, PathBuf};

pub struct PhysicsPage {
    visible: bool,
    sources: Vec<PathBuf>,
    file: Option<Physics>,
    version: u32,
    kind: String,
    mode: String,
    points: usize,
    message: String,
}

impl Default for PhysicsPage {
    fn default() -> Self {
        Self {
            visible: false,
            sources: Vec::new(),
            file: None,
            version: 30,
            kind: "1".into(),
            mode: "PointCloud".into(),
            points: 200,
            message: String::new(),
        }
    }
}

/// All corner points of a model in the space of the car.
pub fn vertices(path: &Path) -> Result<Vec<Vec3>, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let model = model::parse(&data).map_err(|e| e.to_string())?;
    Ok(model.meshes.iter().flat_map(|m| m.positions.iter().copied()).collect())
}

impl ToolPage for PhysicsPage {
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        self.visible = true;
        if kit::has_extension(&path, "modelbin") {
            if !self.sources.contains(&path) {
                self.sources.push(path);
            }
            return;
        }
        let data = std::fs::read(&path).map_err(|e| e.to_string());
        match data.and_then(|d| Physics::parse(&d).map_err(|e| e.to_string())) {
            Ok(file) => {
                self.version = file.definitions.first().map_or(self.version, |d| d.version);
                self.message = format!("Loaded {}", kit::file_name(&path));
                self.file = Some(file);
            }
            Err(e) => shared.error(format!("{}: {e}", kit::file_name(&path))),
        }
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            self.commands(ui, shared);
            if !self.visible {
                let rect = ui.available_rect_before_wrap();
                let text = "Drag & drop a physicsdefinition.bin here, or use New / Open";
                theme::empty_state(ui, rect, icon::LIGHTNING, "No physics definition open", text, crate::pages::OPEN_HINT);
                return;
            }
            kit::columns(ui, &[1.0, 1.6], |ui, i| if i == 0 { self.settings(ui, shared) } else { self.preview(ui) });
        });
    }
}

impl PhysicsPage {
    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let keys = kit::file_keys(ui);
        let text = "Create the physicsdefinition.bin with the collision shape of a car from its modelbins.";
        theme::page_header(ui, "Physics Definition Creator", text, |ui| {
            if command(ui, icon::PLUS, "New", "Start a new physics definition", true) || keys.new {
                *self = Self { visible: true, ..Self::default() };
            }
            if (command(ui, icon::FILE_ARROW_UP, "Open", "Open an existing physics definition", true) || keys.open)
                && let Some(path) = kit::pick("Physics definition", &["bin"])
            {
                shared.remember(&path, Page::Physics);
                self.open(&ui.ctx().clone(), shared, path);
            }
            let loaded = self.file.is_some();
            let save = command(ui, icon::FLOPPY_DISK_BACK, "Save As", "Save the physics definition to a file", loaded);
            if save || keys.save_as || keys.save {
                self.save(shared);
            }
            if command(ui, icon::X, "Close", "Close the current physics definition", self.visible) || keys.close {
                *self = Self::default();
            }
            kit::status(ui, "", &self.message);
        });
    }

    fn save(&mut self, shared: &mut Shared) {
        let Some(file) = &mut self.file else { return };
        let Some(path) = kit::pick_save("physicsdefinition.bin", "Binary File", "bin") else { return };
        file.definitions.iter_mut().for_each(|d| d.version = self.version);
        match file.write().map_err(|e| e.to_string()).and_then(|d| kit::write_file(&path, &d)) {
            Ok(()) => self.message = format!("Saved to {}", kit::file_name(&path)),
            Err(e) => shared.error(e),
        }
    }

    fn settings(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.label(strong("Generation Settings", 16.0));
        kit::row(ui, 160.0, "Model Version", |ui| kit::integer(ui, &mut self.version, 140.0));
        kit::heading(ui, "Source Modelbins");
        let mut remove = None;
        ScrollArea::vertical().id_salt("sources").max_height(180.0).show(ui, |ui| {
            for (i, path) in self.sources.iter().enumerate() {
                ui.horizontal(|ui| {
                    if theme::button(ui, icon::X, "", Kind::Ghost).on_hover_text("Remove this modelbin from the list").clicked() {
                        remove = Some(i);
                    }
                    ui.label(kit::file_name(path)).on_hover_text(path.display().to_string());
                });
            }
        });
        if let Some(i) = remove {
            self.sources.remove(i);
        }
        if theme::button(ui, icon::PLUS, "Add Modelbins", Kind::Standard)
            .on_hover_text("Add modelbins to generate physics for")
            .clicked()
        {
            for path in kit::pick_many("Modelbin", &["modelbin"]) {
                if !self.sources.contains(&path) {
                    self.sources.push(path);
                }
            }
        }
        ui.add_space(6.0);
        let types: Vec<(String, &str)> = TYPES.iter().enumerate().map(|(i, t)| (i.to_string(), *t)).collect();
        let types: Vec<(&str, &str)> = types.iter().map(|(i, t)| (i.as_str(), *t)).collect();
        kit::row(ui, 160.0, "Definition Type", |ui| theme::combo(ui, "physics-type", 180.0, &mut self.kind, &types));
        let modes = ["PointCloud", "Box", "ConvexHull"].map(|m| (m, m));
        kit::row(ui, 160.0, "Generation Mode", |ui| theme::combo(ui, "physics-mode", 180.0, &mut self.mode, &modes));
        if self.mode != "Box" {
            let label = if self.mode == "PointCloud" { "Point Cloud Count" } else { "Convex Hull Vertices" };
            kit::row(ui, 160.0, label, |ui| kit::integer(ui, &mut self.points, 140.0));
        }
        ui.add_space(6.0);
        ui.add_enabled_ui(!self.sources.is_empty(), |ui| {
            if theme::button(ui, icon::LIGHTNING, "Generate Physics", Kind::Accent)
                .on_hover_text("Generate the physics data from the listed modelbins")
                .clicked()
            {
                self.generate(shared);
            }
        });
    }

    fn generate(&mut self, shared: &mut Shared) {
        let mut all = Vec::new();
        for path in &self.sources {
            match vertices(path) {
                Ok(points) => all.extend(points),
                // A missing model would make the shape too small without anyone noticing.
                Err(e) => return shared.error(format!("{}: {e}", kit::file_name(path))),
            }
        }
        let mode = match self.mode.as_str() {
            "Box" => Mode::Box,
            "ConvexHull" => Mode::ConvexHull,
            _ => Mode::PointCloud,
        };
        match physics::generate(&all, self.version, self.kind.parse().unwrap_or(1), mode, self.points) {
            Ok(definition) => {
                self.file = Some(Physics { definitions: vec![definition], ..Physics::default() });
                self.message = "Generation complete.".into();
            }
            Err(e) => shared.error(e.to_string()),
        }
    }

    fn preview(&mut self, ui: &mut Ui) {
        ui.label(strong("Binary Preview", 16.0));
        let Some(file) = &self.file else {
            ui.label("No physics definition loaded");
            return;
        };
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (i, definition) in file.definitions.iter().enumerate() {
                ui.push_id(i, |ui| theme::card(ui, 10, |ui| show_definition(ui, definition)));
            }
        });
    }
}

fn show_definition(ui: &mut Ui, d: &Definition) {
    let triple = |v: Vec3| format!("{:.4}, {:.4}, {:.4}", v.x, v.y, v.z);
    ui.label(strong("Physics Definition", 14.0));
    let kind = TYPES.get(d.kind as usize).map_or_else(|| d.kind.to_string(), |t| (*t).to_owned());
    for (name, value) in [
        ("Version:", d.version.to_string()),
        ("Type:", kind),
        ("Mass:", d.mass.to_string()),
        ("AABB Center:", triple(d.centre)),
        ("Half Extents:", triple(d.half_extents)),
        ("Radius:", d.radius.to_string()),
    ] {
        kit::row(ui, 130.0, name, |ui| ui.label(value));
    }
    ui.label(strong("Collision Shapes", 13.0));
    for shape in &d.shapes {
        ui.label(match shape {
            Shape::Sphere(radius) => format!("Sphere - Radius: {radius}"),
            Shape::Box(extents) => format!("Box - Extents: {}", triple(*extents)),
            Shape::ConvexHull(points) => format!("ConvexHull - {} vertices", points.len()),
            Shape::PointCloud(points) => format!("PointCloud - {} points", points.len()),
        });
    }
    if !d.children.is_empty() {
        ui.label(format!("Children: {}", d.children.len()));
    }
}
