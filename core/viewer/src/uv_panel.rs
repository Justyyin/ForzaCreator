//! Texture layout of the selected mesh: showing it on its texture, and moving, turning and scaling parts of it.

use crate::{
    theme::{self, Kind, palette},
    view::{MeshId, View},
};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use forzacreator_formats::{glam::Vec2, model::Mesh};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct UvPanel {
    channel: usize,
    of: Option<MeshId>,
    /// Points that move
    picked: HashSet<u32>,
    /// Where a rectangle was started
    from: Option<Pos2>,
    /// How far the picked points were dragged, in the layout
    shift: Vec2,
    turn: f32,
    scale: f32,
    texture: bool,
    picture: Option<(String, Option<egui::TextureHandle>)>,
}

/// Points of all faces connected with a face, over their shared points.
fn island(mesh: &Mesh, start: usize) -> HashSet<u32> {
    let triangles = mesh.indices.as_chunks::<3>().0;
    let mut root: Vec<u32> = (0..mesh.positions.len() as u32).collect();
    fn find(root: &mut [u32], mut i: u32) -> u32 {
        while root[i as usize] != i {
            root[i as usize] = root[root[i as usize] as usize];
            i = root[i as usize];
        }
        i
    }
    for t in triangles {
        let a = find(&mut root, t[0]);
        for other in &t[1..] {
            let b = find(&mut root, *other);
            root[b as usize] = a;
        }
    }
    let wanted = find(&mut root, triangles[start][0]);
    (0..root.len() as u32).filter(|i| find(&mut root, *i) == wanted).collect()
}

fn inside(p: Vec2, [a, b, c]: [Vec2; 3]) -> bool {
    let side = |a: Vec2, b: Vec2| (b - a).perp_dot(p - a);
    let (x, y, z) = (side(a, b), side(b, c), side(c, a));
    (x >= 0.0 && y >= 0.0 && z >= 0.0) || (x <= 0.0 && y <= 0.0 && z <= 0.0)
}

/// Turns and scales the picked points around their middle, then moves them.
fn changed(uvs: &[Vec2], picked: &HashSet<u32>, shift: Vec2, degrees: f32, scale: Vec2) -> Vec<Vec2> {
    let points = || picked.iter().filter_map(|i| uvs.get(*i as usize)).copied();
    let low = points().reduce(Vec2::min).unwrap_or_default();
    let high = points().reduce(Vec2::max).unwrap_or_default();
    let middle = (low + high) / 2.0;
    let turn = Vec2::from_angle(degrees.to_radians());
    let mut new = uvs.to_vec();
    for i in picked {
        if let Some(p) = new.get_mut(*i as usize) {
            *p = middle + turn.rotate((*p - middle) * scale) + shift;
        }
    }
    new
}

impl UvPanel {
    pub fn show(&mut self, ui: &mut Ui, view: &mut View) {
        let Some(id) = view.selected else {
            ui.label("Select a mesh to see its texture layout.");
            return;
        };
        if self.of != Some(id) {
            *self = Self { channel: self.channel, texture: self.texture, of: Some(id), ..Self::default() };
        }
        if self.scale == 0.0 {
            (self.scale, self.turn) = (100.0, 90.0);
        }
        let instance = &view.loaded.scene.instances[id.0];
        let (model, tire) = (instance.model, instance.wheel.is_some());
        let editable = !tire && view.loaded.scene.models[model].path.to_lowercase().ends_with(".modelbin");
        let mesh = view.mesh(id);
        ui.horizontal(|ui| {
            for channel in 0..mesh.uvs.len() {
                if ui.selectable_value(&mut self.channel, channel, format!("UV{channel}")).clicked() {
                    self.picked.clear();
                }
            }
            ui.checkbox(&mut self.texture, "Texture");
            ui.label(RichText::new(&mesh.name).color(palette(ui).secondary));
        });
        let Some(uvs) = mesh.uvs.get(self.channel).filter(|uv| uv.len() == mesh.positions.len()) else {
            ui.label("This mesh does not have this channel.");
            return;
        };
        let mut new = None;
        if editable {
            ui.horizontal_wrapped(|ui| {
                if theme::button(ui, "", "Select All", Kind::Ghost).clicked() {
                    self.picked = (0..uvs.len() as u32).collect();
                }
                ui.add_enabled_ui(!self.picked.is_empty(), |ui| {
                    if theme::button(ui, "", "Select None", Kind::Ghost).clicked() {
                        self.picked.clear();
                    }
                    let mut apply = |degrees: f32, scale: Vec2| new = Some(changed(uvs, &self.picked, Vec2::ZERO, degrees, scale));
                    if theme::button(ui, "", "Mirror X", Kind::Ghost).clicked() {
                        apply(0.0, Vec2::new(-1.0, 1.0));
                    }
                    if theme::button(ui, "", "Mirror Y", Kind::Ghost).clicked() {
                        apply(0.0, Vec2::new(1.0, -1.0));
                    }
                    ui.add(egui::DragValue::new(&mut self.turn).suffix("°").range(-360.0..=360.0));
                    if theme::button(ui, "", "Turn", Kind::Ghost).clicked() {
                        apply(self.turn, Vec2::ONE);
                    }
                    ui.add(egui::DragValue::new(&mut self.scale).suffix(" %").range(1.0..=10_000.0));
                    if theme::button(ui, "", "Scale", Kind::Ghost).clicked() {
                        apply(0.0, Vec2::splat(self.scale / 100.0));
                    }
                });
            });
            let hint = "Click a piece to select it, Shift adds more. Drag a frame to select faces, drag the selection to move it.";
            ui.label(RichText::new(hint).size(11.0).color(palette(ui).secondary));
        } else {
            ui.label(RichText::new("Only layouts of modelbin files can be changed.").size(11.0).color(palette(ui).secondary));
        }

        let side = ui.available_width().min(ui.available_height().max(200.0));
        let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::click_and_drag());
        ui.painter().rect_filled(rect, 4.0, Color32::from_black_alpha(120));
        // Layouts outside of 0 to 1 are shown completely.
        let (low, high) = uvs.iter().fold((Vec2::ZERO, Vec2::ONE), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let size = (high - low).max_element();
        let at = |p: Vec2| rect.min + vec2(p.x - low.x, p.y - low.y) / size * side;
        let back = |p: Pos2| Vec2::new(p.x - rect.min.x, p.y - rect.min.y) / side * size + low;
        let square = Rect::from_min_max(at(Vec2::ZERO), at(Vec2::ONE));
        if self.texture {
            let path = view.loaded.looks[model][id.1].diffuse_texture.clone().unwrap_or_default();
            if self.picture.as_ref().is_none_or(|p| p.0 != path) {
                let image = view.loaded.scene.load_texture(&path).and_then(|t| t.decode()).ok();
                let handle = image.map(|i| {
                    let pixels = egui::ColorImage::from_rgba_unmultiplied([i.width as usize, i.height as usize], &i.rgba);
                    ui.ctx().load_texture("uv-texture", pixels, egui::TextureOptions::LINEAR)
                });
                self.picture = Some((path, handle));
            }
            match self.picture.as_ref().and_then(|p| p.1.as_ref()) {
                Some(texture) => {
                    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                    ui.painter().image(texture.id(), square, whole, Color32::from_gray(150));
                }
                None => {
                    let text = "No color texture was found for this mesh";
                    ui.painter().text(rect.center_top(), egui::Align2::CENTER_TOP, text, egui::FontId::proportional(12.0), Color32::GRAY);
                }
            }
        }
        ui.painter().rect_stroke(square, 0.0, Stroke::new(1.0, Color32::from_gray(120)), egui::StrokeKind::Inside);

        let triangles = mesh.indices.as_chunks::<3>().0;
        if editable {
            let face = |p: Pos2| {
                let p = back(p);
                triangles.iter().position(|t| inside(p, t.map(|i| uvs[i as usize])))
            };
            let add = ui.input(|i| i.modifiers.shift);
            if response.clicked()
                && let Some(p) = response.interact_pointer_pos()
            {
                if !add {
                    self.picked.clear();
                }
                if let Some(face) = face(p) {
                    self.picked.extend(island(mesh, face));
                }
            }
            if response.drag_started()
                && let Some(p) = ui.input(|i| i.pointer.press_origin())
            {
                let on_picked = face(p).is_some_and(|f| triangles[f].iter().all(|i| self.picked.contains(i)));
                self.from = (!on_picked).then_some(p);
                self.shift = Vec2::ZERO;
            }
            if response.dragged() && self.from.is_none() {
                let delta = response.drag_delta();
                self.shift += Vec2::new(delta.x, delta.y) / side * size;
            }
            if response.drag_stopped() {
                match (self.from.take(), response.interact_pointer_pos()) {
                    (Some(from), Some(to)) => {
                        let (a, b) = (back(from), back(to));
                        let (low, high) = (a.min(b), a.max(b));
                        if !add {
                            self.picked.clear();
                        }
                        let within = |i: &u32| uvs[*i as usize].cmpge(low).all() && uvs[*i as usize].cmple(high).all();
                        self.picked.extend(triangles.iter().filter(|t| t.iter().all(within)).flatten());
                    }
                    (None, _) if self.shift != Vec2::ZERO => new = Some(changed(uvs, &self.picked, self.shift, 0.0, Vec2::ONE)),
                    _ => {}
                }
                self.shift = Vec2::ZERO;
            }
            if let (Some(from), Some(to)) = (self.from, response.interact_pointer_pos()) {
                let frame = Rect::from_two_pos(from, to).intersect(rect);
                ui.painter().rect_stroke(frame, 0.0, Stroke::new(1.0, Color32::WHITE), egui::StrokeKind::Inside);
            }
        }
        const MOST: usize = 20_000;
        let plain = Stroke::new(0.6, Color32::from_rgb(150, 205, 255));
        let strong = Stroke::new(1.2, Color32::from_rgb(255, 205, 90));
        let shapes = triangles.iter().step_by(triangles.len() / MOST + 1).map(|t| {
            let picked = t.iter().all(|i| self.picked.contains(i));
            let points = t.map(|i| at(uvs[i as usize] + if self.picked.contains(&i) { self.shift } else { Vec2::ZERO }));
            egui::Shape::closed_line(points.to_vec(), if picked { strong } else { plain })
        });
        ui.painter().with_clip_rect(rect).extend(shapes);
        if let Some(new) = new {
            view.set_uvs(model, id.1, self.channel, new, "");
        }
    }
}

/// Names of materials with their place, for lists
pub fn materials(view: &View, model: usize) -> Vec<(usize, String)> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    let list = &view.loaded.scene.models[model].model.materials;
    list.iter()
        .enumerate()
        .map(|(i, m)| {
            let count = seen.entry(&m.name).or_default();
            *count += 1;
            (i, if *count > 1 { format!("{} ({count})", m.name) } else { m.name.clone() })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_picked_points_change() {
        let uvs = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::splat(5.0)];
        let picked = HashSet::from([0, 1, 2]);
        let new = changed(&uvs, &picked, Vec2::new(0.0, 1.0), 180.0, Vec2::ONE);
        for (a, b) in new.iter().zip([Vec2::new(1.0, 2.0), Vec2::new(0.0, 2.0), Vec2::Y, Vec2::splat(5.0)]) {
            assert!(a.distance(b) < 1e-5, "{a} {b}");
        }
        assert!(inside(Vec2::new(0.7, 0.3), [uvs[0], uvs[1], uvs[2]]) && !inside(Vec2::new(0.3, 0.7), [uvs[0], uvs[1], uvs[2]]));
    }
}
