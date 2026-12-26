//! Two open files side by side, with a list of what differs.

use crate::{render::Renderer, theme::palette, view::View};
use eframe::{
    egui::{self, Color32, Rect, RichText, ScrollArea, Ui, pos2},
    egui_wgpu, wgpu,
};
use forzacreator_formats::{model::Mesh, scene::Scene};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct ComparePanel {
    pub open: bool,
    /// File shown next to the open one
    pub with: Option<PathBuf>,
    pub redraw: bool,
    all: bool,
    renderer: Option<(Renderer, usize)>,
    rows: Option<([usize; 2], Vec<Row>)>,
    picture: Option<egui::TextureId>,
}

/// One mesh in both files. `None` where a file does not have it.
#[derive(Debug, PartialEq)]
pub struct Row {
    pub model: String,
    pub mesh: String,
    pub sides: [Option<Facts>; 2],
}

#[derive(Debug, PartialEq, Clone)]
pub struct Facts {
    pub vertices: usize,
    pub triangles: usize,
    pub material: String,
    pub channels: usize,
    /// Sum over the shape, which changes with every moved corner
    shape: u64,
}

impl Facts {
    fn of(mesh: &Mesh) -> Self {
        let shape = mesh.positions.iter().flat_map(|p| p.to_array()).fold(0xcbf2_9ce4_8422_2325, |h: u64, v| {
            // Rounded to a tenth of a millimeter, so another way of storing it does not count.
            (h ^ ((v * 10_000.0).round() as i64 as u64)).wrapping_mul(0x0100_0000_01b3)
        });
        Self { vertices: mesh.positions.len(), triangles: mesh.indices.len() / 3, material: mesh.material_name.clone(), channels: mesh.uvs.len(), shape }
    }
}

impl Row {
    pub fn text(&self) -> &'static str {
        match &self.sides {
            [Some(_), None] => "Only in this file",
            [None, _] => "Only in the other file",
            [Some(a), Some(b)] if a == b => "Same",
            [Some(a), Some(b)] if (a.vertices, a.triangles) != (b.vertices, b.triangles) => "Other mesh",
            [Some(a), Some(b)] if a.shape != b.shape => "Other shape",
            [Some(a), Some(b)] if a.material != b.material => "Other material",
            _ => "Other UV channels",
        }
    }
    fn same(&self) -> bool {
        self.sides[0] == self.sides[1]
    }
}

/// All meshes of both files. Two single models are compared even when their files have different names.
pub fn rows(a: &Scene, b: &Scene) -> Vec<Row> {
    // Tires are added by the viewer.
    let own = |s: &Scene| (0..s.models.len()).filter(|m| !s.instances.iter().any(|i| i.model == *m && i.wheel.is_some())).collect::<Vec<_>>();
    let single = own(a).len() == 1 && own(b).len() == 1;
    let mut found: BTreeMap<(String, String, usize), [Option<Facts>; 2]> = BTreeMap::new();
    for (side, scene) in [a, b].into_iter().enumerate() {
        for model in own(scene).into_iter().map(|m| &scene.models[m]) {
            let file = forzacreator_formats::scene::file_name(&model.path);
            let name = if single { String::new() } else { file.to_lowercase() };
            let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
            for mesh in &model.model.meshes {
                let number = seen.entry(&mesh.name).or_default();
                let entry = found.entry((name.clone(), mesh.name.clone(), *number)).or_default();
                // The same file name in two folders: the first free place counts.
                if entry[side].is_none() {
                    entry[side] = Some(Facts::of(mesh));
                }
                *number += 1;
            }
        }
    }
    found.into_iter().map(|((model, mesh, _), sides)| Row { model, mesh, sides }).collect()
}

impl ComparePanel {
    /// Number of the file to show next to the open one
    pub fn choose<'a>(&mut self, active: usize, files: impl Iterator<Item = &'a Path>) -> Option<usize> {
        let files: Vec<&Path> = files.collect();
        let chosen = files.iter().position(|f| self.with.as_deref() == Some(*f)).filter(|i| *i != active);
        chosen.or_else(|| (0..files.len()).rev().find(|i| *i != active))
    }

    pub fn picture(&mut self, ui: &Ui, gpu: &egui_wgpu::RenderState, view: &View, pane: Rect, size: [u32; 2]) {
        if self.renderer.as_ref().is_none_or(|r| r.1 != view.id) {
            let mut renderer = self.renderer.take().map_or_else(|| Renderer::new(&gpu.device, &gpu.queue), |r| r.0);
            renderer.set_scene(&view.loaded);
            self.renderer = Some((renderer, view.id));
            self.redraw = true;
        }
        let Some((renderer, _)) = &mut self.renderer else { return };
        if self.redraw || renderer.size() != Some(size) {
            view.draw(renderer, size);
            self.redraw = false;
            if let Some(result) = renderer.result() {
                let (mut painter, filter) = (gpu.renderer.write(), wgpu::FilterMode::Linear);
                match self.picture {
                    Some(id) => painter.update_egui_texture_from_wgpu_texture(&gpu.device, result, filter, id),
                    None => self.picture = Some(painter.register_native_texture(&gpu.device, result, filter)),
                }
            }
        }
        if let Some(id) = self.picture {
            ui.painter().image(id, pane, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
    }

    /// List of the differences. Returns another file the user wants to see.
    pub fn window(&mut self, ctx: &egui::Context, own: &View, other: &View, pane: Rect, now: usize, files: &[(usize, String)]) -> Option<usize> {
        let mut picked = now;
        let mut open = self.open;
        egui::Window::new("Differences").open(&mut open).default_pos(pane.min + egui::vec2(12.0, 90.0)).default_width(520.0).default_height(240.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Compare with");
                let name = files.iter().find(|f| f.0 == now).map_or("", |f| f.1.as_str());
                egui::ComboBox::from_id_salt("compare-file").width(240.0).selected_text(name).show_ui(ui, |ui| {
                    for (i, name) in files {
                        ui.selectable_value(&mut picked, *i, name);
                    }
                });
                ui.checkbox(&mut self.all, "Also equal meshes");
            });
            let ids = [own.id, other.id];
            if self.rows.as_ref().is_none_or(|r| r.0 != ids) {
                self.rows = Some((ids, rows(&own.loaded.scene, &other.loaded.scene)));
            }
            let rows = self.rows.as_ref().map_or(&[][..], |r| &r.1);
            let same = rows.iter().filter(|r| r.same()).count();
            let secondary = palette(ui).secondary;
            ui.label(RichText::new(format!("{same} meshes are the same, {} differ. Left the other file, right this one.", rows.len() - same)).color(secondary));
            let shown: Vec<&Row> = rows.iter().filter(|r| self.all || !r.same()).collect();
            ScrollArea::both().auto_shrink(false).show_rows(ui, 18.0, shown.len(), |ui, range| {
                egui::Grid::new("differences").num_columns(4).striped(true).spacing([14.0, 2.0]).show(ui, |ui| {
                    for row in &shown[range] {
                        let facts = |f: &Option<Facts>| f.as_ref().map_or("-".into(), |f| format!("{} triangles", f.triangles));
                        let name = if row.model.is_empty() { row.mesh.clone() } else { format!("{} / {}", row.model, row.mesh) };
                        let hint = |f: &Option<Facts>| f.as_ref().map_or("missing".into(), |f| format!("{} vertices, {} UV channels, {}", f.vertices, f.channels, f.material));
                        ui.label(RichText::new(name).size(12.0));
                        ui.label(RichText::new(row.text()).size(12.0).color(secondary));
                        ui.label(RichText::new(facts(&row.sides[1])).size(12.0)).on_hover_text(hint(&row.sides[1]));
                        ui.label(RichText::new(facts(&row.sides[0])).size(12.0)).on_hover_text(hint(&row.sides[0]));
                        ui.end_row();
                    }
                });
            });
        });
        self.open = open;
        (picked != now).then_some(picked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_difference_is_named() {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../formats/tests/data/ref_fh6.modelbin");
        let load = || crate::loader::load(Path::new(file), &|_| {}).unwrap().scene;
        let (a, mut b) = (load(), load());
        assert!(rows(&a, &b).iter().all(Row::same));
        let meshes = &mut b.models[0].model.meshes;
        meshes[0].positions[0].x += 0.01;
        meshes[1].material_name = "other".into();
        let (moved, painted) = (meshes[0].name.clone(), meshes[1].name.clone());
        let found = rows(&a, &b);
        let text = |name: &str| found.iter().filter(|r| r.mesh == name && !r.same()).map(Row::text).collect::<Vec<_>>();
        assert!(text(&moved).contains(&"Other shape") && text(&painted).contains(&"Other material"));
        b.models[0].model.meshes.remove(0);
        assert!(rows(&a, &b).iter().any(|r| r.text() == "Only in this file"));
    }
}
