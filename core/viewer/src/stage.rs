//! The 3D view of the viewer as a part of other pages.

use crate::{
    camera::Camera,
    loader::{Loaded, mip_chain},
    render::Renderer,
    view::{Options, View},
};
use eframe::{
    egui::{self, Color32, Rect, Sense, Ui, pos2},
    egui_wgpu, wgpu,
};
use forzacreator_formats::{geometry::Geometry, glam::Vec2, material::Look, scene::Scene, texture::Image};
use std::{collections::HashMap, path::Path};

pub struct Stage {
    renderer: Option<Renderer>,
    picture: Option<egui::TextureId>,
    pub view: Option<View>,
    /// The camera does not follow the pointer.
    pub hold: bool,
    pub options: Options,
    upload: bool,
    /// Pictures that have changed
    changed: Vec<String>,
    redraw: bool,
    frame: bool,
}

impl Default for Stage {
    fn default() -> Self {
        let options = Options { paint: [0.62; 3], ..Options::default() };
        Self { renderer: None, picture: None, view: None, hold: false, options, upload: false, changed: Vec::new(), redraw: false, frame: false }
    }
}

/// Texture names that start like this are cut out by their transparency.
pub const DECAL: &str = "decal:";

impl Stage {
    /// Shows objects; a material named like one of the pictures, with [`DECAL`] in front, wears it.
    /// The point of view stays unless `frame` is set.
    pub fn set(&mut self, objects: Vec<Geometry>, pictures: Vec<(String, Image)>, frame: bool) {
        let scene = Scene::from_objects("", objects, Path::new(""));
        let model = &scene.models[0].model;
        let looks = model.meshes.iter().map(|m| {
            let look = scene.look(0, m);
            if pictures.iter().any(|p| p.0 == m.material_name) {
                Look { diffuse_texture: Some(m.material_name.clone()), transparent: false, alpha: 1.0, ..look }
            } else {
                look
            }
        });
        let looks = vec![looks.collect()];
        let textures: HashMap<_, _> = pictures.into_iter().map(|(n, i)| (n.to_lowercase(), mip_chain(i))).collect();
        let camera = self.view.take().map(|v| v.camera);
        let mut view = View::new(Loaded { scene, looks, textures, warnings: Vec::new(), own: Default::default(), shade: Default::default(), damaged: false }, self.options.clone());
        self.frame |= frame || camera.is_none();
        view.camera = camera.unwrap_or_else(|| {
            let mut camera = Camera::default();
            camera.yaw = -1.1;
            camera
        });
        self.view = Some(view);
        self.upload = true;
    }

    /// Shows an opened file.
    pub fn show_loaded(&mut self, loaded: Loaded) {
        let view = View::new(loaded, self.options.clone());
        self.options.lod = view.options.lod;
        self.view = Some(view);
        (self.upload, self.frame) = (true, true);
    }

    /// Replaces a picture of the shown file.
    pub fn set_picture(&mut self, name: &str, image: Image) {
        if let Some(view) = &mut self.view {
            view.loaded.textures.insert(name.to_owned(), mip_chain(image));
            self.changed.push(name.to_owned());
        }
    }

    pub fn redraw(&mut self) {
        self.redraw = true;
    }

    /// Sends all textures of the shown file again.
    pub fn reload(&mut self) {
        self.upload = true;
    }

    pub fn frame_all(&mut self) {
        self.frame = true;
    }

    /// Leaves the camera where it was put.
    pub fn keep_camera(&mut self) {
        self.frame = false;
    }

    pub fn clear(&mut self) {
        self.view = None;
    }

    /// Looks from the front of a rim.
    pub fn look_from(&mut self, direction: forzacreator_formats::glam::Vec3) {
        if let Some(view) = &mut self.view {
            view.camera.look_from(direction);
            self.redraw = true;
        }
    }

    /// Picture of the current view without a window, for menu pictures.
    pub fn snapshot(&mut self, size: u32) -> Result<Image, String> {
        let (Some(renderer), Some(view)) = (&mut self.renderer, &mut self.view) else { return Err("Nothing is shown".into()) };
        view.draw(renderer, [size, size]);
        self.redraw = true;
        renderer.read_image()
    }

    pub fn show(&mut self, ui: &mut Ui, rect: Rect, gpu: Option<&egui_wgpu::RenderState>) -> Option<egui::Response> {
        let response = ui.interact(rect, ui.scope_id().with("stage"), Sense::click_and_drag());
        ui.painter().rect_filled(rect, 10.0, Color32::from_gray(0x1F));
        let (Some(gpu), Some(view)) = (gpu, &mut self.view) else { return None };
        let renderer = self.renderer.get_or_insert_with(|| Renderer::new(&gpu.device, &gpu.queue));
        let size = rect.size();
        if size.x < 2.0 || size.y < 2.0 {
            return None;
        }
        let drag = response.drag_delta();
        if drag != egui::Vec2::ZERO && !self.hold {
            let drag = Vec2::new(drag.x, drag.y);
            let pan = response.dragged_by(egui::PointerButton::Middle) || ui.input(|i| i.modifiers.shift);
            if pan { view.camera.pan(drag / size.y) } else { view.camera.orbit(drag) }
            self.redraw = true;
        }
        if response.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let amount = scroll * 0.004 + pinch.ln();
            if amount != 0.0 {
                view.camera.zoom(amount);
                self.redraw = true;
            }
        }
        if self.options.weather != [0.0; 3] {
            self.options.time = ui.input(|i| i.time) as f32 % 3600.0;
            ui.ctx().request_repaint();
        }
        if view.options != self.options {
            view.options = self.options.clone();
            self.redraw = true;
        }
        if std::mem::take(&mut self.upload) {
            renderer.set_scene(&view.loaded);
            self.changed.clear();
            self.redraw = true;
        }
        for name in self.changed.drain(..) {
            renderer.set_texture(&view.loaded, &name);
            self.redraw = true;
        }
        if std::mem::take(&mut self.frame) {
            view.frame_all(size.x / size.y);
            self.redraw = true;
        }
        let pixels = size * ui.ctx().pixels_per_point();
        let pixels = self.options.pixels([pixels.x.round() as u32, pixels.y.round() as u32]);
        if self.redraw || renderer.size() != Some(pixels) {
            view.draw(renderer, pixels);
            self.redraw = false;
            if let Some(result) = renderer.result() {
                let mut painter = gpu.renderer.write();
                let filter = wgpu::FilterMode::Linear;
                match self.picture {
                    Some(id) => painter.update_egui_texture_from_wgpu_texture(&gpu.device, result, filter, id),
                    None => self.picture = Some(painter.register_native_texture(&gpu.device, result, filter)),
                }
            }
        }
        if let Some(texture) = self.picture {
            let shape = egui::epaint::RectShape::filled(rect, 10.0, Color32::WHITE)
                .with_texture(texture, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)));
            ui.painter().add(shape);
        }
        Some(response)
    }
}
