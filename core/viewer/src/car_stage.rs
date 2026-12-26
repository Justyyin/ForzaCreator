//! A car in a 3D view of its own, opened and saved the same way on several pages.

use crate::{
    app::Shared,
    data::Page,
    kit::{self, Job, Source},
    loader::{self, Loaded},
    stage::Stage,
    theme::{self, Kind, palette, strong},
    view::{SCENES, View},
};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Ui, vec2};
use egui_phosphor::regular as icon;
use forzacreator_formats::glam::{Vec2, Vec3};
use std::path::PathBuf;

pub struct CarStage {
    pub stage: Stage,
    pub path: Option<PathBuf>,
    loading: Option<Job<Result<Loaded, String>>>,
    /// The point of view stays when a file is read again.
    keep: bool,
}

impl Default for CarStage {
    fn default() -> Self {
        let mut stage = Stage::default();
        stage.options.choose_scene(SCENES.iter().position(|s| s.0 == "Studio").unwrap_or(0));
        Self { stage, path: None, loading: None, keep: false }
    }
}

/// Place in the view from -1 to 1
pub fn plane(rect: Rect, p: Pos2) -> Vec2 {
    Vec2::new((p.x - rect.left()) / rect.width() * 2.0 - 1.0, 1.0 - (p.y - rect.top()) / rect.height() * 2.0)
}

pub fn screen(view: &View, rect: Rect, point: Vec3) -> Option<Pos2> {
    let clip = view.camera.view_projection(rect.width() / rect.height()) * point.extend(1.0);
    (clip.w > 0.0).then(|| {
        let p = clip.truncate() / clip.w;
        rect.min + vec2((p.x * 0.5 + 0.5) * rect.width(), (0.5 - p.y * 0.5) * rect.height())
    })
}

/// What the user pressed in the bar on top
#[derive(Default)]
pub struct Pressed {
    pub save: bool,
    pub undo: bool,
    pub redo: bool,
}

impl CarStage {
    pub fn load(&mut self, ctx: &egui::Context, path: PathBuf) {
        self.keep = self.path.as_ref() == Some(&path) && self.stage.view.is_some();
        self.path = Some(path.clone());
        self.loading = Some(Job::start(ctx, move || loader::load(&path, &|_| {}).map_err(|e| e.to_string())));
    }

    /// A car that was just read. It has to be shown with [`CarStage::show_car`].
    pub fn receive(&mut self, shared: &mut Shared) -> Option<Loaded> {
        let result = self.loading.as_ref().and_then(Job::poll)?;
        self.loading = None;
        match result.and_then(|r| r) {
            Ok(loaded) if loaded.scene.models.is_empty() => shared.error("The file contains no models."),
            Ok(loaded) => return Some(loaded),
            Err(e) => shared.error(e),
        }
        None
    }

    pub fn show_car(&mut self, loaded: Loaded) {
        let camera = self.stage.view.as_ref().filter(|_| self.keep).map(|v| v.camera.clone());
        self.stage.show_loaded(loaded);
        if let (Some(camera), Some(view)) = (camera, &mut self.stage.view) {
            view.camera = camera;
            self.stage.keep_camera();
        }
    }

    /// Turns the camera to a box, from outside of the car.
    pub fn look_at(&mut self, min: Vec3, max: Vec3) {
        let Some(view) = &mut self.stage.view else { return };
        let middle = (min + max) / 2.0;
        let camera = &mut view.camera;
        let front = middle.z > 0.0;
        camera.yaw = if front { 0.35f32 } else { std::f32::consts::PI - 0.35 };
        camera.pitch = 0.14;
        camera.target = middle;
        camera.distance = ((max - min).length() * 1.25).clamp(0.6, 4.0);
        self.stage.keep_camera();
        self.stage.redraw();
    }

    /// Looks at the steering wheel and the dashboard from the driver's eyes. `steering` is the model of the steering wheel, if there is one.
    pub fn inside(&mut self, steering: Option<usize>) {
        let Some(view) = &mut self.stage.view else { return };
        let scene = &view.loaded.scene;
        let boxes = scene.instances.iter().filter(|i| Some(i.model) == steering).filter_map(|i| {
            forzacreator_formats::scene::placed_bounds(scene.models[i.model].model.meshes.iter().filter(|m| !m.shadow).map(|m| (m, i.transform)))
        });
        let wheel = boxes.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).map(|b| (b.0 + b.1) / 2.0);
        let whole = view.bounds().map(|b| (b.0 + b.1) / 2.0 + Vec3::Y * (b.1.y - b.0.y) * 0.15);
        let Some(place) = wheel.or(whole) else { return };
        let camera = &mut view.camera;
        camera.target = Vec3::new(place.x * 0.8, place.y, place.z + 0.1);
        (camera.yaw, camera.pitch, camera.distance) = (std::f32::consts::PI, 0.4, 0.62);
        camera.field_of_view = 62.0;
        camera.clip = Some([0.02, 60.0]);
        camera.limits = Some([0.05, 12.0]);
        self.stage.keep_camera();
        self.stage.redraw();
    }

    /// Looks at a wheel from its side of the car.
    pub fn look_from_side(&mut self, min: Vec3, max: Vec3) {
        self.look_at(min, max);
        if let Some(view) = &mut self.stage.view {
            let side = (min.x + max.x).signum();
            view.camera.yaw = side * 1.2;
            view.camera.distance = ((max - min).length() * 1.5).clamp(0.5, 3.0);
            view.camera.target.x = if side > 0.0 { max.x } else { min.x };
        }
    }

    pub fn outside(&mut self) {
        if let Some(view) = &mut self.stage.view {
            (view.camera.clip, view.camera.limits, view.camera.field_of_view) = (None, None, 45.0);
            (view.camera.yaw, view.camera.pitch) = (0.6, 0.2);
        }
        self.stage.frame_all();
        self.stage.redraw();
    }

    pub fn header(&mut self, ui: &mut Ui, shared: &mut Shared, page: Page, title: &str, changed: bool, steps: [bool; 2]) -> Pressed {
        let keys = kit::file_keys(ui);
        let mut pressed = Pressed::default();
        ui.horizontal(|ui| {
            ui.label(strong(title, 18.0));
            if let Some(path) = &self.path {
                ui.label(RichText::new(kit::file_name(path)).size(12.0).color(palette(ui).secondary));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let hint = "A car ZIP is saved as a new copy. Files in a folder are backed up first.";
                ui.add_enabled_ui(changed, |ui| {
                    pressed.save = theme::button(ui, icon::FLOPPY_DISK, "Save car", Kind::Accent).on_hover_text(hint).clicked() || changed && keys.save;
                });
                if theme::button(ui, icon::FOLDER_OPEN, "Open folder", Kind::Ghost).on_hover_text("Unpacked car folder").clicked()
                    && let Some(path) = rfd::FileDialog::new().pick_folder()
                {
                    shared.remember(&path, page);
                    self.load(ui.ctx(), path);
                }
                if (theme::button(ui, icon::FOLDER_OPEN, "Open car", Kind::Standard).clicked() || keys.open)
                    && let Some(path) = rfd::FileDialog::new().add_filter("Cars and models", &["zip", "carbin", "modelbin"]).pick_file()
                {
                    shared.remember(&path, page);
                    self.load(ui.ctx(), path);
                }
                let options = &mut self.stage.options;
                egui::ComboBox::from_id_salt("car-scene").width(110.0).selected_text(if options.scene.is_empty() { "Plain" } else { options.scene }).show_ui(ui, |ui| {
                    for (i, scene) in SCENES.iter().enumerate() {
                        if ui.selectable_label(options.scene == scene.0, scene.0).clicked() {
                            options.choose_scene(i);
                        }
                    }
                });
                let (command, shift) = (egui::Modifiers::COMMAND, egui::Modifiers::SHIFT);
                let redo = kit::shortcut(ui, command | shift, egui::Key::Z) || kit::shortcut(ui, command, egui::Key::Y);
                let undo = kit::shortcut(ui, command, egui::Key::Z);
                pressed.redo = (kit::command(ui, icon::ARROW_CLOCKWISE, "", "Redo", steps[1]) || redo) && steps[1];
                pressed.undo = (kit::command(ui, icon::ARROW_COUNTER_CLOCKWISE, "", "Undo", steps[0]) || undo) && steps[0];
            });
        });
        ui.add_space(4.0);
        pressed
    }

    /// The view in the middle. Nothing while no car is open.
    pub fn canvas(&mut self, ui: &mut Ui, shared: &Shared, symbol: &str, hint: &str) -> Option<(Rect, egui::Response)> {
        let rect = ui.available_rect_before_wrap();
        if self.stage.view.is_none() || self.loading.is_some() && !self.keep {
            ui.painter().rect_filled(rect, 10.0, Color32::from_rgb(0x12, 0x12, 0x15));
            if self.loading.is_some() {
                ui.put(Rect::from_center_size(rect.center(), vec2(36.0, 36.0)), egui::Spinner::new().size(36.0));
            } else {
                theme::empty_state(ui, rect, symbol, "No car open", "Drop a car ZIP here, or use Open car", hint);
            }
            return None;
        }
        Some((rect, self.stage.show(ui, rect, shared.gpu.as_ref())?))
    }

    /// Writes files of the car: into a copy of the ZIP, or into the folder. Returns the written car.
    pub fn write(&self, shared: &mut Shared, mut files: Vec<(Source, Vec<u8>)>) -> Option<PathBuf> {
        let path = self.path.as_ref()?;
        let mut target = path.clone();
        if kit::has_extension(path, "zip") {
            let copy = kit::pick_save(&kit::file_name(path), "Car", "zip")?;
            if copy == *path {
                shared.error("Choose another name or folder. The original stays as it is.");
                return None;
            }
            if let Err(e) = std::fs::copy(path, &copy) {
                shared.error(format!("{}: {e}", copy.display()));
                return None;
            }
            for (file, _) in &mut files {
                if let Source::Zip(archive, _) = file && archive == path {
                    archive.clone_from(&copy);
                }
            }
            target = copy;
        }
        if let Err(e) = files.iter().try_for_each(|(f, b)| f.write(b)) {
            // An unfinished copy is of no use; the original was not touched.
            if target != *path {
                let _ = std::fs::remove_file(&target);
            }
            shared.error(e);
            return None;
        }
        shared.saved(&target);
        Some(target)
    }

    /// For pictures and tests: reads a car at once.
    #[cfg(test)]
    pub fn wait(&mut self, shared: Option<&mut Shared>, path: PathBuf) -> Loaded {
        let _ = shared;
        self.path = Some(path.clone());
        loader::load(&path, &|_| {}).unwrap()
    }
}

/// Three columns: values left and right, the car in the middle
pub fn columns(ui: &mut Ui, id: &str, mut show: impl FnMut(&mut Ui, usize)) {
    let area = ui.available_rect_before_wrap();
    let (left, right) = (area.left() + 262.0, area.right() - 274.0);
    for (i, rect) in [
        Rect::from_min_max(area.min, egui::pos2(left, area.bottom())),
        Rect::from_min_max(egui::pos2(left + 8.0, area.top()), egui::pos2(right - 8.0, area.bottom())),
        Rect::from_min_max(egui::pos2(right, area.top()), area.max),
    ]
    .into_iter()
    .enumerate()
    {
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect).id_salt((id, i)), |ui| match i {
            1 => show(ui, 1),
            _ => kit::panel(ui, |ui| {
                ui.set_height(ui.available_height());
                show(ui, i);
            }),
        });
    }
}

/// Color field for a color of the screen. True when it was changed.
pub fn color_field(ui: &mut Ui, color: &mut Vec3) -> bool {
    let mut bytes = color.to_array().map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
    let changed = ui.color_edit_button_srgb(&mut bytes).changed();
    if changed {
        *color = Vec3::from(bytes.map(|c| f32::from(c) / 255.0));
    }
    changed
}

/// Rows of named colors to pick from
pub fn chips(ui: &mut Ui, list: &[(&str, [u8; 3])]) -> Option<Vec3> {
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for (name, [r, g, b]) in list {
            let (rect, response) = ui.allocate_exact_size(vec2(34.0, 26.0), egui::Sense::click());
            let edge = if response.hovered() { palette(ui).accent_text } else { palette(ui).card_stroke };
            ui.painter().rect(rect, 6.0, Color32::from_rgb(*r, *g, *b), egui::Stroke::new(1.0, edge), egui::StrokeKind::Inside);
            if response.on_hover_text(*name).clicked() {
                picked = Some(Vec3::new(f32::from(*r), f32::from(*g), f32::from(*b)) / 255.0);
            }
        }
    });
    picked
}
