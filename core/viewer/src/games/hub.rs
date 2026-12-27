//! Forza Car Converter: one car, every game.

use crate::{
    app::Shared,
    data::Page,
    kit::{self, Job, ToolPage},
    loader,
    stage::Stage,
    theme::{self, palette, strong},
    view::SCENES,
};
use eframe::egui::{self, RichText, ScrollArea, Sense, Ui, vec2};
use egui_phosphor::regular as icon;
use std::path::PathBuf;

/// Page, game, what comes out
const TARGETS: [(Page, &str, &str); 13] = [
    (Page::GtaAuto, "GTA 6", "A finished mod, built on a car of your own copy of the game"),
    (Page::VAuto, "GTA 5 and FiveM", "A resource with model, textures, data files and script. Needs a .yft as the base"),
    (Page::IvAuto, "GTA 4", "Model and textures for the PC version. Needs a .wft as the base"),
    (Page::SaConvert, "GTA San Andreas and MTA", "Model, textures and collision, complete"),
    (Page::AcMods, "Assetto Corsa", "A complete car with physics to start from"),
    (Page::AcEvo, "Assetto Corsa EVO", "The car for the LSP Converter or the SDK of the game"),
    (Page::BeamMods, "BeamNG.drive", "A car that drives and bends"),
    (Page::TruckMods, "ETS 2 and ATS", "The model for the conversion tools of SCS"),
    (Page::MinecraftMods, "Minecraft", "A car to ride for Bedrock, a building for Java"),
    (Page::GmodMods, "Garry's Mod", "A car in the spawn menu"),
    (Page::ArmaMods, "Arma 3", "A car as an addon"),
    (Page::DayzMods, "DayZ", "The car as an object to place"),
    (Page::CyberMods, "Cyberpunk 2077", "The car prepared for WolvenKit"),
];

pub struct Hub {
    path: Option<PathBuf>,
    stage: Stage,
    reading: Option<Job<Result<loader::Loaded, String>>>,
}

impl Default for Hub {
    fn default() -> Self {
        let mut stage = Stage::default();
        stage.options.single_color = false;
        stage.options.choose_scene(SCENES.iter().position(|s| s.0 == "Studio").unwrap_or(0));
        Self { path: None, stage, reading: None }
    }
}

impl ToolPage for Hub {
    fn open(&mut self, ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        self.path = Some(path.clone());
        self.stage.clear();
        self.reading = Some(Job::start(ctx, move || loader::load(&path, &|_| {}).map_err(|e| e.to_string())));
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(result) = self.reading.as_ref().and_then(Job::poll) {
            self.reading = None;
            match result.and_then(|r| r) {
                Ok(loaded) => self.stage.show_loaded(loaded),
                Err(e) => shared.error(e),
            }
        }
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            theme::page_header(ui, "Forza Car Converter", "One car mod of Forza Horizon for every other game. Choose the car, then the game.", |_| {});
            ui.horizontal(|ui| {
                if kit::command(ui, icon::FILE_ZIP, "Choose a car", "A car ZIP of Forza, or a model", true)
                    && let Some(path) = kit::pick("Cars", &["zip", "modelbin", "glb", "gltf", "fbx", "obj"])
                {
                    self.open(ui.ctx(), shared, path);
                }
                if kit::command(ui, icon::FOLDER_OPEN, "Choose a folder", "An unpacked car", true)
                    && let Some(path) = rfd::FileDialog::new().pick_folder()
                {
                    self.open(ui.ctx(), shared, path);
                }
                if self.reading.is_some() {
                    ui.spinner();
                }
            });
            ui.add_space(6.0);
            kit::columns(ui, &[0.56, 0.44], |ui, column| {
                if column == 0 {
                    let rect = ui.available_rect_before_wrap();
                    if self.stage.view.is_none() {
                        ui.painter().rect_filled(rect, 10.0, egui::Color32::from_rgb(0x12, 0x12, 0x15));
                        theme::empty_state(ui, rect, icon::ARROWS_LEFT_RIGHT, "No car chosen", "Cars of Forza Horizon and Motorsport, and models from Blender.", "Use only cars you made or may use.");
                    } else {
                        self.stage.show(ui, rect, shared.gpu.as_ref());
                    }
                    return;
                }
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    for (page, title, text) in TARGETS {
                        let p = palette(ui);
                        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width() - 8.0, 52.0), Sense::click());
                        if response.hovered() {
                            ui.painter().rect_filled(rect, 8.0, p.subtle);
                        }
                        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(10.0, 6.0))));
                        inside.label(strong(title, 14.0));
                        inside.add(egui::Label::new(RichText::new(text).size(11.0).color(p.secondary)).truncate().selectable(false));
                        ui.painter().text(rect.right_center() - vec2(14.0, 0.0), egui::Align2::CENTER_CENTER, icon::CARET_RIGHT, egui::FontId::proportional(14.0), p.secondary);
                        if response.clicked() {
                            match &self.path {
                                Some(path) => shared.open_in(page, path.clone()),
                                None => shared.go(page),
                            }
                        }
                    }
                });
            });
        });
    }
}
