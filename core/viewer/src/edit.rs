//! Moving, turning and scaling parts in the 3D view, and writing the result back into the files.

use crate::{
    kit::Source,
    view::{MeshId, View},
};
use eframe::egui::{self, Color32, FontId, Rect, Stroke, Ui, vec2};
use forzacreator_formats::{
    bundle::OwnedBundle,
    carbin,
    glam::{Mat4, Vec2, Vec3},
    scene::{Location, placed_bounds},
    transform::{self, Edit},
    uv,
};
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

/// What a change applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    /// One placed part, stored in the car file (.carbin)
    Instance(usize),
    /// All meshes of a modelbin
    Model(usize),
    Mesh(usize, usize),
}

/// Everything that is not saved yet
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Edits {
    pub moves: BTreeMap<Target, Edit>,
    /// New texture layouts by model, mesh and channel
    pub uvs: BTreeMap<(usize, usize, usize), Arc<Vec<Vec2>>>,
    /// Other materials by model and mesh
    pub materials: BTreeMap<(usize, usize), usize>,
}

impl Edits {
    pub fn is_empty(&self) -> bool {
        self.moves.is_empty() && self.uvs.is_empty() && self.materials.is_empty()
    }
}

/// What the files have, for meshes that were changed
#[derive(Default)]
pub struct Originals {
    uvs: BTreeMap<(usize, usize, usize), Arc<Vec<Vec2>>>,
    materials: BTreeMap<(usize, usize), (Option<usize>, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Move,
    Turn,
    Scale,
}

/// Handle being dragged: axis, or 3 for all of them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grab {
    pub axis: usize,
    /// Makes every drag one step of the undo history.
    pub number: u32,
    /// The change without snapping
    pub free: Option<Edit>,
}

const AXES: [Vec3; 3] = [Vec3::X, Vec3::Y, Vec3::Z];
const COLORS: [Color32; 3] =
    [Color32::from_rgb(235, 87, 87), Color32::from_rgb(98, 190, 98), Color32::from_rgb(90, 140, 245)];

impl View {
    pub fn target(&self) -> Option<Target> {
        let (instance, mesh) = self.selected?;
        let placed = &self.loaded.scene.instances[instance];
        Some(match (self.whole_model, placed.entry) {
            (true, Some(_)) => Target::Instance(instance),
            (true, None) => Target::Model(placed.model),
            _ => Target::Mesh(placed.model, mesh),
        })
    }

    fn matrix_of(&self, target: Target) -> Mat4 {
        self.edits.moves.get(&target).map_or(Mat4::IDENTITY, Edit::matrix)
    }

    /// Change of one mesh inside its modelbin.
    fn inner(&self, model: usize, mesh: usize) -> Mat4 {
        self.matrix_of(Target::Model(model)) * self.matrix_of(Target::Mesh(model, mesh))
    }

    /// Placement as shown, pulled apart in the exploded view.
    pub fn transform(&self, id: MeshId) -> Mat4 {
        let mut place = self.placed(id);
        if let Some(moved) = self.moved.get(&id) {
            place *= *moved;
        }
        if self.explode == 0.0 {
            return place;
        }
        let scene = &self.loaded.scene;
        // Parts of a car move as a whole, a single model falls into its meshes.
        let single = scene.instances.len() == 1;
        let meshes = &scene.models[scene.instances[id.0].model].model.meshes;
        let middle = |min: Vec3, max: Vec3| (min + max) / 2.0;
        let own = if single {
            Some(middle(meshes[id.1].min, meshes[id.1].max))
        } else {
            meshes.iter().map(|m| (m.min, m.max)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).map(|b| middle(b.0, b.1))
        };
        let away = place.transform_point3(own.unwrap_or(Vec3::ZERO)) - Vec3::Y * 0.4;
        Mat4::from_translation(away * self.explode) * place
    }

    /// Placement with the changes, as it is saved and exported.
    pub fn placed(&self, (instance, mesh): MeshId) -> Mat4 {
        let placed = &self.loaded.scene.instances[instance];
        if let Some(wheel) = placed.wheel {
            return self.matrix_of(Target::Instance(wheel)) * placed.transform;
        }
        if self.edits.moves.is_empty() {
            return placed.transform;
        }
        self.matrix_of(Target::Instance(instance)) * placed.transform * self.inner(placed.model, mesh)
    }

    /// The change of the target, or an empty one around its middle.
    pub fn edit_of(&self, target: Target) -> Edit {
        if let Some(edit) = self.edits.moves.get(&target) {
            return *edit;
        }
        let scene = &self.loaded.scene;
        let bounds = match target {
            Target::Instance(i) => {
                let placed = &scene.instances[i];
                placed_bounds(scene.models[placed.model].model.meshes.iter().map(|m| (m, placed.transform)))
            }
            Target::Model(m) => placed_bounds(scene.models[m].model.meshes.iter().map(|m| (m, Mat4::IDENTITY))),
            Target::Mesh(m, k) => Some((scene.models[m].model.meshes[k].min, scene.models[m].model.meshes[k].max)),
        };
        Edit::at(bounds.map_or(Vec3::ZERO, |(min, max)| (min + max) / 2.0))
    }

    pub fn set_edit(&mut self, target: Target, edit: Edit, step: &str) {
        if edit.is_empty() {
            self.edits.moves.remove(&target);
        } else {
            self.edits.moves.insert(target, edit);
        }
        self.history.changed(&self.edits, step);
    }

    /// Undo and redo; the shown meshes follow.
    pub fn step(&mut self, back: bool) {
        if back { self.history.undo(&mut self.edits) } else { self.history.redo(&mut self.edits) }
        self.follow();
    }

    pub fn set_uvs(&mut self, model: usize, mesh: usize, channel: usize, uvs: Vec<Vec2>, step: &str) {
        self.edits.uvs.insert((model, mesh, channel), Arc::new(uvs));
        self.history.changed(&self.edits, step);
        self.follow();
    }
    pub fn set_material(&mut self, model: usize, mesh: usize, material: usize) {
        self.edits.materials.insert((model, mesh), material);
        self.history.changed(&self.edits, "");
        self.follow();
    }

    /// Brings the shown meshes in line with the changes.
    fn follow(&mut self) {
        let Self { edits, originals, loaded, .. } = self;
        for key in edits.uvs.keys() {
            let mesh = &loaded.scene.models[key.0].model.meshes[key.1];
            originals.uvs.entry(*key).or_insert_with(|| Arc::new(mesh.uvs.get(key.2).cloned().unwrap_or_default()));
        }
        for (key, before) in &originals.uvs {
            let new = edits.uvs.get(key).unwrap_or(before);
            if let Some(uvs) = loaded.scene.models[key.0].model.meshes[key.1].uvs.get_mut(key.2) {
                uvs.clone_from(new);
            }
        }
        for key in edits.materials.keys() {
            let mesh = &loaded.scene.models[key.0].model.meshes[key.1];
            originals.materials.entry(*key).or_insert_with(|| (mesh.material, mesh.material_name.clone()));
        }
        for (key, before) in &originals.materials {
            let model = &mut loaded.scene.models[key.0].model;
            let new = match edits.materials.get(key) {
                Some(m) => (Some(*m), model.materials.get(*m).map(|m| m.name.clone()).unwrap_or_default()),
                None => before.clone(),
            };
            (model.meshes[key.1].material, model.meshes[key.1].material_name) = new;
            loaded.looks[key.0][key.1] = loaded.scene.look(key.0, &loaded.scene.models[key.0].model.meshes[key.1]);
        }
        self.reshaped |= !(self.originals.uvs.is_empty() && self.originals.materials.is_empty());
    }

    /// Places the values of a target live in: the car, or the modelbin of the selected part.
    fn frame(&self, target: Target) -> Mat4 {
        match (target, self.selected) {
            (Target::Instance(_), _) | (_, None) => Mat4::IDENTITY,
            (Target::Model(_), Some(id)) => self.matrix_of(Target::Instance(id.0)) * self.loaded.scene.instances[id.0].transform,
            (Target::Mesh(m, _), Some(id)) => {
                self.matrix_of(Target::Instance(id.0)) * self.loaded.scene.instances[id.0].transform * self.matrix_of(Target::Model(m))
            }
        }
    }

    /// Middle and ends of the three handles on the screen, with the length of the axes.
    fn handles(&self, rect: Rect) -> Option<(Target, egui::Pos2, [egui::Pos2; 3], [f32; 3])> {
        let target = self.target()?;
        let edit = self.edit_of(target);
        let frame = self.frame(target);
        let projection = self.camera.view_projection(rect.width() / rect.height());
        let screen = |p: Vec3| {
            let p = projection.project_point3(p);
            egui::pos2(egui::lerp(rect.x_range(), p.x * 0.5 + 0.5), egui::lerp(rect.y_range(), 0.5 - p.y * 0.5))
        };
        let length = self.camera.distance * (self.camera.field_of_view.to_radians() / 2.0).tan() * 0.32;
        let middle = edit.pivot + edit.position;
        let size = AXES.map(|a| frame.transform_vector3(a).length().max(1e-6));
        let ends = std::array::from_fn(|i| screen(frame.transform_point3(middle + AXES[i] * length / size[i])));
        let start = screen(frame.transform_point3(middle));
        start.is_finite().then_some((target, start, ends, size.map(|s| length / s)))
    }

    /// The handle under the pointer.
    pub fn handle_at(&self, rect: Rect, tool: Tool, pointer: egui::Pos2) -> Option<usize> {
        let (_, start, ends, _) = self.handles(rect)?;
        if tool == Tool::Scale && pointer.distance(start) < 9.0 {
            return Some(3);
        }
        let near = |end: egui::Pos2| {
            let line = end - start;
            let t = ((pointer - start).dot(line) / line.length_sq().max(1.0)).clamp(0.0, 1.0);
            pointer.distance(start + line * t)
        };
        let best = (0..3).min_by(|a, b| near(ends[*a]).total_cmp(&near(ends[*b])))?;
        (near(ends[best]) < 9.0).then_some(best)
    }

    pub fn drag_handle(&mut self, rect: Rect, tool: Tool, grab: &mut Grab, delta: egui::Vec2, snap: bool) {
        let Some((target, start, ends, length)) = self.handles(rect) else { return };
        let mut edit = grab.free.unwrap_or_else(|| self.edit_of(target));
        let along = |axis: usize| {
            let line = ends[axis] - start;
            delta.dot(line.normalized())
        };
        match (tool, grab.axis) {
            (Tool::Move, a @ 0..3) => {
                // An axis that points at the viewer has no length on the screen.
                let pixels = (ends[a] - start).length().max(12.0);
                edit.position[a] += along(a) / pixels * length[a];
            }
            (Tool::Turn, a @ 0..3) => edit.rotation[a] = wrap(edit.rotation[a] + along(a) * 0.5),
            (Tool::Scale, a @ 0..3) => edit.scale[a] = (edit.scale[a] * (along(a) * 0.01).exp()).clamp(0.001, 1000.0),
            (Tool::Scale, _) => edit.scale = (edit.scale * ((delta.x - delta.y) * 0.01).exp()).clamp(Vec3::splat(0.001), Vec3::splat(1000.0)),
            _ => return,
        }
        grab.free = Some(edit);
        if snap {
            let to = |v: Vec3, step: f32| (v / step).round() * step;
            match tool {
                Tool::Move => edit.position = to(edit.position, 0.01),
                Tool::Turn => edit.rotation = to(edit.rotation, 5.0),
                Tool::Scale => edit.scale = to(edit.scale, 0.05).max(Vec3::splat(0.05)),
            }
        }
        self.set_edit(target, edit, &format!("drag {}", grab.number));
    }

    pub fn paint_handles(&self, ui: &Ui, rect: Rect, tool: Tool, active: Option<usize>) {
        let Some((_, start, ends, _)) = self.handles(rect) else { return };
        let painter = ui.painter().with_clip_rect(rect);
        for (i, end) in ends.into_iter().enumerate() {
            let color = if active == Some(i) { Color32::from_rgb(255, 221, 87) } else { COLORS[i] };
            let stroke = Stroke::new(if active == Some(i) { 4.0 } else { 3.0 }, color);
            painter.line_segment([start, end], stroke);
            match tool {
                Tool::Move => {
                    let d = (end - start).normalized() * 11.0;
                    let side = vec2(-d.y, d.x) * 0.5;
                    painter.add(egui::Shape::convex_polygon(vec![end + d, end + side, end - side], color, Stroke::NONE));
                }
                Tool::Turn => {
                    painter.circle(end, 7.0, Color32::from_black_alpha(90), stroke);
                }
                Tool::Scale => {
                    painter.rect_filled(Rect::from_center_size(end, vec2(11.0, 11.0)), 2.0, color);
                }
            }
            let away = (end - start).normalized() * 20.0;
            painter.text(end + away, egui::Align2::CENTER_CENTER, ["X", "Y", "Z"][i], FontId::proportional(12.0), color);
        }
        let middle = if active == Some(3) { Color32::from_rgb(255, 221, 87) } else { Color32::WHITE };
        painter.circle_filled(start, 5.0, middle);
    }

    /// Every file that the changes belong to, with its new content.
    pub fn changed_files(&self) -> Result<Vec<(Source, Vec<u8>)>, String> {
        let scene = &self.loaded.scene;
        let mut meshes: BTreeMap<usize, HashMap<usize, Mat4>> = BTreeMap::new();
        for target in self.edits.moves.keys() {
            let (Target::Model(m) | Target::Mesh(m, _)) = *target else { continue };
            let all = meshes.entry(m).or_default();
            for (k, mesh) in scene.models[m].model.meshes.iter().enumerate() {
                let change = self.inner(m, k);
                if change != Mat4::IDENTITY {
                    all.insert(mesh.number, change);
                }
            }
        }
        for m in self.edits.uvs.keys().map(|k| k.0).chain(self.edits.materials.keys().map(|k| k.0)) {
            meshes.entry(m).or_default();
        }
        let mut files = Vec::new();
        for (m, changes) in meshes {
            let number = |k: usize| scene.models[m].model.meshes[k].number;
            let source = source(&scene.models[m].location);
            if !source.name().to_lowercase().ends_with(".modelbin") {
                return Err("Models from 3D programs are saved with Export: choose FBX, GLB or OBJ there.".into());
            }
            let result = OwnedBundle::parse(&source.read()?).and_then(|mut bundle| {
                if !changes.is_empty() {
                    transform::apply(&mut bundle, &changes)?;
                }
                for ((_, k, channel), uvs) in self.edits.uvs.iter().filter(|e| e.0.0 == m) {
                    uv::write(&mut bundle, number(*k), *channel, uvs)?;
                }
                for ((_, k), material) in self.edits.materials.iter().filter(|e| e.0.0 == m) {
                    uv::set_material(&mut bundle, number(*k), *material)?;
                }
                bundle.write()
            });
            files.push((source.clone(), result.map_err(|e| format!("{}: {e}", source.name()))?));
        }
        let placed: Vec<usize> = self.edits.moves.keys().filter_map(|t| if let Target::Instance(i) = t { Some(*i) } else { None }).collect();
        if !placed.is_empty() {
            let location = scene.car_location.as_ref().ok_or("The car file (.carbin) is missing")?;
            let source = source(location);
            let mut car = carbin::Scene::parse(&source.read()?).map_err(|e| format!("{}: {e}", source.name()))?;
            for i in placed {
                let instance = &scene.instances[i];
                let entry = instance.entry.and_then(|e| car.placed_mut(e));
                let entry = entry.ok_or("The car file was changed by another program. Reload it first.")?;
                entry.transform = self.matrix_of(Target::Instance(i)) * instance.base;
            }
            files.push((source, car.write().map_err(|e| e.to_string())?));
        }
        Ok(files)
    }
}

fn source(location: &Location) -> Source {
    match location {
        Location::File(path) => Source::File(path.clone()),
        Location::Zip(path, entry) => Source::Zip(path.clone(), entry.clone()),
    }
}

/// Keeps angles between -180 and 180 degrees.
fn wrap(degrees: f32) -> f32 {
    (degrees + 180.0).rem_euclid(360.0) - 180.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{loader, view::Options};

    /// A car of two parts with the reference car file, as an unpacked folder.
    #[test]
    fn parts_of_a_car_are_saved_where_they_were_put() {
        let folder = std::env::temp_dir().join(format!("forzacreator-edit-{}", std::process::id()));
        let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../formats/tests/data");
        std::fs::create_dir_all(folder.join("scene/exterior")).unwrap();
        std::fs::copy(format!("{data}/scene_fh6.carbin"), folder.join("car.carbin")).unwrap();
        std::fs::copy(format!("{data}/ref_fh6.modelbin"), folder.join("scene/exterior/body.modelbin")).unwrap();
        std::fs::copy(format!("{data}/ref_fh6.modelbin"), folder.join("scene/door.modelbin")).unwrap();
        let load = || View::new(loader::load(&folder, &|_| {}).unwrap(), Options::default());

        let mut view = load();
        let placed = view.loaded.scene.instances.iter().position(|i| i.entry.is_some()).expect("a part with its own place");
        view.selected = Some((placed, 0));
        view.whole_model = true;
        assert_eq!(view.target(), Some(Target::Instance(placed)));
        let mut edit = view.edit_of(Target::Instance(placed));
        (edit.position, edit.rotation) = (Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.0, 90.0, 0.0));
        view.set_edit(Target::Instance(placed), edit, "");
        // A single mesh of the same model moves in its own file.
        let model = view.loaded.scene.instances[placed].model;
        let mut inner = view.edit_of(Target::Mesh(model, 1));
        inner.position.x = 0.25;
        view.set_edit(Target::Mesh(model, 1), inner, "");
        let wanted: Vec<Mat4> = vec![view.transform((placed, 0)), view.transform((placed, 1))];
        let points = [0, 1].map(|k| wanted[k].transform_point3(view.mesh((placed, k)).positions[0]));
        let files = view.changed_files().unwrap();
        assert_eq!(files.len(), 2);
        for (source, bytes) in &files {
            let Source::File(path) = source else { panic!() };
            std::fs::write(path, bytes).unwrap();
        }
        let after = load();
        for (k, point) in points.iter().enumerate() {
            let now = after.transform((placed, k)).transform_point3(after.mesh((placed, k)).positions[0]);
            assert!(now.distance(*point) < 1e-3, "mesh {k}: {now} instead of {point}");
        }
        view.step(true);
        view.step(true);
        assert!(view.edits.is_empty());
        // Texture layouts and materials: shown at once, taken back by undo, and in the saved file.
        let mut view = load();
        let before = view.mesh((placed, 0)).uvs[0].clone();
        let moved: Vec<Vec2> = before.iter().map(|v| *v + Vec2::splat(0.25)).collect();
        view.set_uvs(model, 0, 0, moved.clone(), "");
        let other = view.loaded.scene.models[model].model.materials.len() - 1;
        view.set_material(model, 0, other);
        assert_eq!((&view.mesh((placed, 0)).uvs[0], view.mesh((placed, 0)).material), (&moved, Some(other)));
        let files = view.changed_files().unwrap();
        assert_eq!(files.len(), 1);
        view.step(true);
        view.step(true);
        assert_eq!(view.mesh((placed, 0)).uvs[0], before);
        let Source::File(path) = &files[0].0 else { panic!() };
        std::fs::write(path, &files[0].1).unwrap();
        let after = load();
        assert_eq!(after.mesh((placed, 0)).material, Some(other));
        assert!(after.mesh((placed, 0)).uvs[0].iter().zip(&moved).all(|(a, b)| a.distance(*b) < 1e-3));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
