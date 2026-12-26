//! Texture Baker: normal map and shadows for a part, calculated from its shape or from a finer model.

use crate::{
    app::Shared,
    data::Page,
    kit::{self, Job, ToolPage, Watch, command},
    theme::{self, strong},
};
use eframe::egui::{self, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    bake::{self, Baked, Settings},
    codec::Guid,
    geometry::Geometry,
    glam::Vec2,
    import,
    scene::Scene,
    texture::Image,
    texture_write,
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};

/// One of the two models
#[derive(Default)]
struct Model {
    path: Option<PathBuf>,
    parts: Vec<(Geometry, bool)>,
    loading: Option<Job<Result<Vec<Geometry>, String>>>,
    watch: Option<Watch>,
}

struct Shown {
    baked: Baked,
    normals: Option<egui::TextureHandle>,
    shadows: egui::TextureHandle,
}

#[derive(Default)]
pub struct BakePage {
    low: Model,
    fine: Model,
    settings: Settings,
    search: String,
    progress: Arc<AtomicU32>,
    cancel: Arc<AtomicBool>,
    job: Option<Job<Result<Option<Baked>, String>>>,
    shown: Option<Shown>,
    message: String,
}

const EXTENSIONS: &[&str] = &["fbx", "obj", "glb", "gltf", "modelbin", "zip"];

/// The parts of a 3D file, or the most detailed level of game models where they stand on the car
fn parts(path: &Path) -> Result<Vec<Geometry>, String> {
    if import::EXTENSIONS.iter().any(|e| kit::has_extension(path, e)) {
        return import::load(path).map_err(|e| e.to_string());
    }
    let scene = Scene::open(path, &|_| {}).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for instance in scene.instances.iter().filter(|i| !i.helper && i.wheel.is_none()) {
        let model = &scene.models[instance.model];
        let normals = forzacreator_formats::glam::Mat3::from_mat4(instance.transform).inverse().transpose();
        for mesh in model.model.meshes.iter().filter(|m| !m.shadow && m.lod_flags & 1 != 0) {
            let file = forzacreator_formats::scene::file_name(&model.path).trim_end_matches(".modelbin");
            out.push(Geometry {
                name: format!("{file} / {}", mesh.name),
                material: mesh.material_name.clone(),
                positions: mesh.positions.iter().map(|p| instance.transform.transform_point3(*p)).collect(),
                normals: mesh.normals.iter().map(|n| (normals * *n).normalize_or_zero()).collect(),
                uvs: mesh.uvs.iter().map(|uv| uv.iter().map(|p| Vec2::new(p.x, 1.0 - p.y)).collect()).collect(),
                indices: mesh.indices.clone(),
                ..Geometry::default()
            });
        }
    }
    if out.is_empty() { Err("The file contains no models.".into()) } else { Ok(out) }
}

impl Model {
    fn load(&mut self, ctx: &egui::Context, path: PathBuf) {
        self.watch = Some(Watch::new(&path));
        self.path = Some(path.clone());
        self.loading = Some(Job::start(ctx, move || parts(&path)));
    }
    /// Takes over a finished file and follows changes. Returns an error to show.
    fn receive(&mut self, ctx: &egui::Context, live: bool) -> Option<String> {
        if let Some(result) = self.loading.as_ref().and_then(Job::poll) {
            self.loading = None;
            match result.and_then(|r| r) {
                Ok(list) => {
                    let old = std::mem::take(&mut self.parts);
                    let on = |g: &Geometry| old.iter().find(|o| o.0.name == g.name).is_none_or(|o| o.1);
                    self.parts = list.into_iter().map(|g| (on(&g), g)).map(|(on, g)| (g, on)).collect();
                }
                Err(e) => return Some(e),
            }
        } else if live && self.loading.is_none() && self.watch.as_mut().is_some_and(|w| w.changed(ctx))
            && let Some(path) = self.path.clone()
        {
            self.loading = Some(Job::start(ctx, move || parts(&path)));
        }
        None
    }
    fn chosen(&self) -> Vec<Geometry> {
        self.parts.iter().filter(|p| p.1).map(|p| p.0.clone()).collect()
    }

    fn list(&mut self, ui: &mut Ui, search: &str) {
        if self.loading.is_some() {
            ui.spinner();
        }
        if self.parts.is_empty() {
            return;
        }
        ui.horizontal(|ui| {
            for (text, on) in [("All", true), ("None", false)] {
                if theme::button(ui, "", text, Kind::Ghost).clicked() {
                    self.parts.iter_mut().for_each(|p| p.1 = on);
                }
            }
            let triangles: usize = self.parts.iter().filter(|p| p.1).map(|p| p.0.indices.len() / 3).sum();
            kit::label(ui, &format!("{} parts, {triangles} triangles", self.parts.iter().filter(|p| p.1).count()));
        });
        for (g, on) in self.parts.iter_mut().filter(|p| p.0.name.to_lowercase().contains(search)) {
            ui.checkbox(on, &g.name);
        }
    }
}
use theme::Kind;

impl ToolPage for BakePage {
    fn open(&mut self, ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        // The first file is the part for the game, the second one the finer model.
        let model = if self.low.path.is_some() && self.fine.path.is_none() && self.low.path.as_ref() != Some(&path) { &mut self.fine } else { &mut self.low };
        model.load(ctx, path);
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let ctx = ui.ctx().clone();
        for error in [self.low.receive(&ctx, shared.settings.live), self.fine.receive(&ctx, shared.settings.live)].into_iter().flatten() {
            shared.error(error);
        }
        if let Some(result) = self.job.as_ref().and_then(Job::poll) {
            self.job = None;
            match result.and_then(|r| r) {
                Ok(Some(baked)) => {
                    let limit = ctx.input(|i| i.max_texture_side);
                    let load = |name: &str, i: &Image| {
                        let mut size = [i.width as usize, i.height as usize];
                        let mut rgba = i.rgba.clone();
                        while size[0] > limit.min(2048) {
                            rgba = (0..size[1] / 2).flat_map(|y| (0..size[0] / 2).map(move |x| (y * 2 * size[0] + x * 2) * 4)).flat_map(|at| rgba[at..at + 4].to_vec()).collect();
                            size = size.map(|s| s / 2);
                        }
                        ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied(size, &rgba), egui::TextureOptions::LINEAR)
                    };
                    self.message = if baked.normals.is_some() {
                        format!("The finer model covers {:.0} % of the part", baked.found * 100.0)
                    } else {
                        "Finished".into()
                    };
                    let normals = baked.normals.as_ref().map(|i| load("bake-normals", i));
                    self.shown = Some(Shown { normals, shadows: load("bake-shadows", &baked.shadows), baked });
                }
                Ok(None) => self.message = "Cancelled".into(),
                Err(e) => shared.error(e),
            }
        }
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            self.commands(ui, shared);
            if self.low.path.is_none() {
                let rect = ui.available_rect_before_wrap();
                let text = "Open the part for the game first (modelbin, car ZIP, FBX, OBJ, GLB or glTF), then a finer model of it if you have one";
                return theme::empty_state(ui, rect, icon::CUBE_FOCUS, "No model loaded", text, crate::pages::OPEN_HINT);
            }
            kit::columns(ui, &[1.2, 1.0, 1.8], |ui, i| match i {
                0 => self.models(ui),
                1 => self.options(ui),
                _ => self.pictures(ui),
            });
        });
    }
}

impl BakePage {
    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let text = "Calculate a normal map from a finer model and the soft shadows (AO) in corners and gaps of any part.";
        theme::page_header(ui, "Texture Baker", text, |ui| {
            let idle = self.job.is_none();
            if command(ui, icon::CUBE, "Open Part", "The model that gets the textures", idle)
                && let Some(path) = kit::pick("3D models", EXTENSIONS)
            {
                shared.remember(&path, Page::Bake);
                self.low.load(ui.ctx(), path);
            }
            if command(ui, icon::CUBE_TRANSPARENT, "Open Finer Model", "Its details become the normal map. It has to lie in the same place", idle)
                && let Some(path) = kit::pick("3D models", EXTENSIONS)
            {
                self.fine.load(ui.ctx(), path);
            }
            theme::separator(ui);
            let ready = idle && self.low.parts.iter().any(|p| p.1);
            if command(ui, icon::PLAY, "Bake", "Calculate the pictures", ready) {
                self.start(ui.ctx());
            }
            if !idle && command(ui, icon::STOP, "Cancel", "Stop the calculation", true) {
                self.cancel.store(true, Ordering::Relaxed);
            }
            ui.add_enabled_ui(self.shown.is_some(), |ui| {
                theme::menu(ui, icon::FLOPPY_DISK, "Save", 28.0, |ui| {
                    for (extension, label) in [("png", "Save as PNG"), ("swatchbin", "Save as swatchbin")] {
                        if theme::menu_item(ui, icon::IMAGE, label).clicked() {
                            self.save(shared, extension);
                            ui.close();
                        }
                    }
                });
            });
            if command(ui, icon::X, "Close", "Close both models", idle) {
                *self = Self::default();
            }
            if !idle {
                self.message = format!("{} %", self.progress.load(Ordering::Relaxed));
                ui.spinner();
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
            }
            let name = self.low.path.as_deref().map(kit::file_name).unwrap_or_default();
            kit::status(ui, &name, &self.message);
        });
    }

    fn start(&mut self, ctx: &egui::Context) {
        let low = self.low.chosen();
        let fine = Some(self.fine.chosen()).filter(|f| !f.is_empty());
        let s = &self.settings;
        let settings = Settings { size: s.size, channel: s.channel, distance: s.distance, reach: s.reach, samples: s.samples, green_down: s.green_down };
        self.cancel = Arc::default();
        self.progress.store(0, Ordering::Relaxed);
        let (progress, cancel) = (self.progress.clone(), self.cancel.clone());
        self.job = Some(Job::start(ctx, move || {
            let step = |p: f32| progress.store((p * 100.0) as u32, Ordering::Relaxed);
            bake::bake(&low, fine.as_deref(), &settings, &step, &cancel).map_err(|e| e.to_string())
        }));
    }

    fn save(&mut self, shared: &mut Shared, extension: &str) {
        let Some(shown) = &self.shown else { return };
        let stem = self.low.path.as_ref().and_then(|p| p.file_stem()).map_or("part".into(), |s| s.to_string_lossy());
        let Some(path) = kit::pick_save(&format!("{stem}.{extension}"), "Textures", extension) else { return };
        let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        // BC5 for normals, BC4 for one channel
        let pictures = [("nrml", shown.baked.normals.as_ref(), 83), ("AO", Some(&shown.baked.shadows), 80)];
        for (suffix, image, format) in pictures.iter().filter_map(|p| Some((p.0, p.1?, p.2))) {
            let target = path.with_file_name(format!("{stem}_{suffix}.{extension}"));
            let data = if extension == "png" {
                image.to_png()
            } else {
                texture_write::encode(image, format, true).and_then(|t| texture_write::swatchbin(&t, Guid::random()))
            };
            match data.map_err(|e| e.to_string()).and_then(|d| kit::write_file(&target, &d)) {
                Ok(()) => shared.saved(&target),
                Err(e) => return shared.error(e),
            }
        }
    }

    fn models(&mut self, ui: &mut Ui) {
        kit::search_field(ui, &mut self.search, "Search parts");
        let term = self.search.trim().to_lowercase();
        ScrollArea::vertical().id_salt("bake-parts").auto_shrink(false).show(ui, |ui| {
            for (title, model, empty) in [
                ("Part for the game", &mut self.low, ""),
                ("Finer model", &mut self.fine, "None: only the shadows of the part itself are calculated."),
            ] {
                ui.push_id(title, |ui| {
                    ui.label(strong(title, 16.0));
                    match &model.path {
                        Some(path) => theme::caption(ui, kit::file_name(path), 12.0),
                        None => theme::caption(ui, empty, 12.0),
                    };
                    model.list(ui, &term);
                    ui.add_space(10.0);
                });
            }
        });
    }

    fn options(&mut self, ui: &mut Ui) {
        const W: f32 = 120.0;
        let s = &mut self.settings;
        ui.label(strong("Settings", 16.0));
        kit::row(ui, W, "Size", |ui| {
            egui::ComboBox::from_id_salt("bake-size").selected_text(format!("{0} x {0}", s.size)).show_ui(ui, |ui| {
                for size in [256, 512, 1024, 2048, 4096] {
                    ui.selectable_value(&mut s.size, size, format!("{size} x {size}"));
                }
            });
        });
        kit::row(ui, W, "UV channel", |ui| {
            egui::ComboBox::from_id_salt("bake-channel").selected_text(s.channel.to_string()).show_ui(ui, |ui| {
                for channel in 0..self.low.parts.iter().map(|p| p.0.uvs.len()).max().unwrap_or(1) {
                    ui.selectable_value(&mut s.channel, channel, channel.to_string());
                }
            });
        });
        theme::caption(ui, "Every point of the part needs its own place in this channel. Mirrored or repeated parts share their pixels.", 12.0);
        kit::heading(ui, "Normal map");
        let centimetres = |ui: &mut Ui, value: &mut f32| {
            let mut cm = *value * 100.0;
            if kit::number32(ui, &mut cm, 80.0) {
                *value = (cm / 100.0).clamp(0.0001, 10.0);
            }
        };
        kit::row(ui, W, "Distance (cm)", |ui| centimetres(ui, &mut s.distance));
        theme::caption(ui, "How far the finer model may lie away from the part.", 12.0);
        ui.checkbox(&mut s.green_down, "Green points down (DirectX)").on_hover_text("As the games have it. Switch it off for Blender and OpenGL.");
        kit::heading(ui, "Shadows");
        kit::row(ui, W, "Reach (cm)", |ui| centimetres(ui, &mut s.reach));
        kit::row(ui, W, "Quality", |ui| {
            let options = [(16, "Draft"), (64, "Normal"), (256, "High")];
            let text = options.iter().find(|o| o.0 == s.samples).map_or("", |o| o.1);
            egui::ComboBox::from_id_salt("bake-quality").selected_text(text).show_ui(ui, |ui| {
                for (samples, name) in options {
                    ui.selectable_value(&mut s.samples, samples, name);
                }
            });
        });
    }

    fn pictures(&mut self, ui: &mut Ui) {
        ui.label(strong("Result", 16.0));
        let Some(shown) = &self.shown else {
            theme::caption(ui, "Press Bake to calculate the pictures.", 12.0);
            return;
        };
        let side = ui.available_width().min((ui.available_height() - 60.0) / if shown.normals.is_some() { 2.0 } else { 1.0 } - 10.0).max(80.0);
        for (title, picture) in [("Normal map", shown.normals.as_ref()), ("Shadows (AO)", Some(&shown.shadows))] {
            if let Some(picture) = picture {
                kit::label(ui, title);
                ui.add(egui::Image::new(picture).fit_to_exact_size(vec2(side, side)));
            }
        }
        kit::label(ui, &format!("{:.0} % of the texture is used", shown.baked.used * 100.0));
    }
}
