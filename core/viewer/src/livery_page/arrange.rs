//! Parts of the livery page: aligning, copying, snapping, guide pictures and the pipette.
//! This file is under the GNU Affero General Public License 3.0, see core/livery/LICENSE.

use super::*;
use forzacreator_livery::{sides, svg};

/// A picture to draw over. It only helps while drawing and is not part of the project.
pub(super) struct Guide {
    texture: egui::TextureHandle,
    size: [usize; 2],
    rgba: Vec<u8>,
    position: DVec2,
    /// Units for one pixel
    scale: f64,
    opacity: f32,
    above: bool,
}

/// Moving with the pointer: where the frame was, and what it was moved by
pub(super) struct Moving {
    start: [DVec2; 2],
    raw: DVec2,
    applied: DVec2,
    lines: [Vec<f64>; 2],
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Side {
    Low,
    Middle,
    High,
}

impl LiveryPage {
    fn frame_of(&self, spot: &Spot) -> Option<[DVec2; 2]> {
        self.extent(&self.project.root, |s| s.starts_with(spot)).map(|(low, high)| [low, high])
    }

    fn move_one(&mut self, spot: &Spot, by: DVec2) {
        let all = std::mem::replace(&mut self.selected, BTreeSet::from([spot.clone()]));
        self.transform_selected(DAffine2::from_translation(by));
        self.selected = all;
    }

    /// Lines the selected layers up along an axis (0: x, 1: y).
    pub(super) fn align(&mut self, axis: usize, side: Side) {
        let Some((low, high)) = self.bounds(true) else { return };
        let value = |low: DVec2, high: DVec2| match side {
            Side::Low => low[axis],
            Side::Middle => (low[axis] + high[axis]) / 2.0,
            Side::High => high[axis],
        };
        let target = value(low, high);
        for spot in self.selected.clone() {
            if let Some([low, high]) = self.frame_of(&spot) {
                let mut by = DVec2::ZERO;
                by[axis] = target - value(low, high);
                self.move_one(&spot, by);
            }
        }
        self.changed("");
    }

    /// Makes the gaps between the selected layers equal. The outer ones stay.
    pub(super) fn distribute(&mut self, axis: usize) {
        let mut frames: Vec<(Spot, [DVec2; 2])> = self.selected.iter().filter_map(|s| Some((s.clone(), self.frame_of(s)?))).collect();
        if frames.len() < 3 {
            return;
        }
        frames.sort_by(|a, b| (a.1[0][axis] + a.1[1][axis]).total_cmp(&(b.1[0][axis] + b.1[1][axis])));
        let whole = frames[frames.len() - 1].1[1][axis] - frames[0].1[0][axis];
        let filled: f64 = frames.iter().map(|f| f.1[1][axis] - f.1[0][axis]).sum();
        let gap = (whole - filled) / (frames.len() - 1) as f64;
        let mut at = frames[0].1[0][axis];
        for (spot, [low, high]) in frames {
            let mut by = DVec2::ZERO;
            by[axis] = at - low[axis];
            self.move_one(&spot, by);
            at += high[axis] - low[axis] + gap;
        }
        self.changed("");
    }

    /// Takes all groups inside the selected one apart.
    pub(super) fn flatten(&mut self) {
        let Some(spot) = self.selected.first().cloned() else { return };
        let Some(mut group) = at(&self.project.root, &spot).cloned() else { return };
        fn flat(layer: &Layer, parent: DAffine2, out: &mut Vec<Layer>) {
            let place = parent * layer.transform.matrix();
            if let Kind::Group(children) = &layer.kind {
                children.iter().for_each(|c| flat(c, place, out));
            } else {
                out.push(Layer { transform: Transform::from_matrix(place), ..layer.clone() });
            }
        }
        let mut all = Vec::new();
        group.children().iter().for_each(|c| flat(c, DAffine2::IDENTITY, &mut all));
        group.kind = Kind::Group(all);
        if let Some(layer) = at_mut(&mut self.project.root, &spot) {
            *layer = group;
            self.changed("");
        }
    }

    pub(super) fn select_all(&mut self) {
        let base: Spot = self.section().into_iter().collect();
        let count = at(&self.project.root, &base).map_or(0, |l| l.children().len());
        self.selected = (0..count).map(|i| base.iter().copied().chain([i]).collect()).collect();
    }

    pub(super) fn copy(&mut self, ctx: &egui::Context) {
        if self.selected.is_empty() {
            return;
        }
        let root = &self.project.root;
        let copies = self.selected.iter().filter_map(|spot| {
            let layer = at(root, spot)?;
            Some(Layer { transform: Transform::from_matrix(above(root, spot) * layer.transform.matrix()), ..layer.clone() })
        });
        self.copied = copies.collect();
        self.copied_pictures.clone_from(&self.project.pictures);
        // The system only reports a paste when there is something in the clipboard.
        ctx.copy_text(format!("{} ForzaCreator layers", self.copied.len()));
    }

    /// Puts copies where they were, also on another side or in another project.
    pub(super) fn paste(&mut self) {
        let base: Spot = self.section().into_iter().chain([0]).collect();
        let back = above(&self.project.root, &base).inverse();
        let parent = &base[..base.len() - 1];
        let Some(Layer { kind: Kind::Group(children), .. }) = at_mut(&mut self.project.root, parent) else { return };
        let first = children.len();
        for layer in &self.copied {
            children.push(Layer { transform: Transform::from_matrix(back * layer.transform.matrix()), ..layer.clone() });
        }
        self.selected = (first..children.len()).map(|i| parent.iter().copied().chain([i]).collect()).collect();
        if !self.copied.is_empty() {
            self.project.pictures.extend(self.copied_pictures.iter().map(|(id, own)| (*id, own.clone())));
            self.own_pictures();
            self.changed("");
        }
    }

    // ------------------------------------------------------------ snapping

    pub(super) fn start_moving(&mut self) {
        let Some((low, high)) = self.bounds(true) else { return };
        let mut lines = [vec![0.0], vec![0.0]];
        let base: Spot = self.section().into_iter().collect();
        let count = at(&self.project.root, &base).map_or(0, |l| l.children().len());
        // Many layers would make every move jump.
        for i in 0..count.min(400) {
            let spot: Spot = base.iter().copied().chain([i]).collect();
            if self.selected.iter().any(|s| s.starts_with(&spot)) {
                continue;
            }
            if let Some([low, high]) = self.frame_of(&spot) {
                for (axis, list) in lines.iter_mut().enumerate() {
                    list.extend([low[axis], (low[axis] + high[axis]) / 2.0, high[axis]]);
                }
            }
        }
        for line in self.help_lines().iter().filter(|_| self.show_lines) {
            lines[line.axis].push(line.at);
        }
        self.moving = Some(Moving { start: [low, high], raw: DVec2::ZERO, applied: DVec2::ZERO, lines });
    }

    /// The step to make for a movement of the pointer
    pub(super) fn snapped(&mut self, step: DVec2) -> DVec2 {
        let (near, snap) = (6.0 / self.zoom, self.snap);
        let Some(moving) = &mut self.moving else { return step };
        moving.raw += step;
        let mut wanted = moving.raw;
        if snap {
            for axis in 0..2 {
                let [low, high] = moving.start.map(|p| p[axis] + moving.raw[axis]);
                let own = [low, (low + high) / 2.0, high];
                let ways = moving.lines[axis].iter().flat_map(|l| own.map(|o| l - o));
                if let Some(way) = ways.min_by(|a, b| a.abs().total_cmp(&b.abs())).filter(|w| w.abs() < near) {
                    wanted[axis] += way;
                }
            }
        }
        let step = wanted - moving.applied;
        moving.applied = wanted;
        step
    }

    // ------------------------------------------------------------ guide

    pub(super) fn load_guide(&mut self, ctx: &egui::Context, shared: &mut Shared, path: &Path) {
        let picture = match image::open(path) {
            Ok(picture) => picture.into_rgba8(),
            Err(e) => return shared.error(e.to_string()),
        };
        let most = 2048.0 / picture.width().max(picture.height()) as f32;
        let picture = if most < 1.0 {
            let size = [picture.width(), picture.height()].map(|v| ((v as f32 * most) as u32).max(1));
            image::imageops::thumbnail(&picture, size[0], size[1])
        } else {
            picture
        };
        let size = [picture.width() as usize, picture.height() as usize];
        let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &picture);
        let scale = 400.0 / self.zoom / size[0].max(size[1]) as f64;
        self.guide = Some(Guide {
            texture: ctx.load_texture("livery-guide", pixels, egui::TextureOptions::LINEAR),
            size,
            rgba: picture.into_raw(),
            position: self.center,
            scale,
            opacity: 0.5,
            above: false,
        });
    }

    pub(super) fn draw_guide(&self, painter: &egui::Painter, above: bool, to_screen: &impl Fn(DVec2) -> Pos2) {
        let Some(guide) = self.guide.as_ref().filter(|g| g.above == above) else { return };
        let half = DVec2::new(guide.size[0] as f64, guide.size[1] as f64) * guide.scale / 2.0;
        let rect = Rect::from_two_pos(to_screen(guide.position - half), to_screen(guide.position + half));
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(guide.texture.id(), rect, whole, Color32::WHITE.gamma_multiply(guide.opacity));
    }

    pub(super) fn guide_settings(&mut self, ui: &mut Ui) {
        let Some(guide) = &mut self.guide else { return };
        let mut keep = true;
        ui.horizontal(|ui| {
            ui.label(strong("Guide picture", 15.0));
            keep = !theme::button(ui, icon::X, "", Look::Ghost).on_hover_text("Remove the guide").clicked();
        });
        caption(ui, "Only for drawing over. It is not saved in the project.", 11.0);
        kit::row(ui, 90.0, "Opacity", |ui| ui.add(egui::Slider::new(&mut guide.opacity, 0.05..=1.0).show_value(false)));
        kit::row(ui, 90.0, "X", |ui| ui.add(egui::DragValue::new(&mut guide.position.x)));
        kit::row(ui, 90.0, "Y", |ui| ui.add(egui::DragValue::new(&mut guide.position.y)));
        kit::row(ui, 90.0, "Size", |ui| ui.add(egui::DragValue::new(&mut guide.scale).speed(0.002).range(0.001..=100.0).max_decimals(4)));
        ui.checkbox(&mut guide.above, "Above the layers");
        theme::line(ui);
        if !keep {
            self.guide = None;
        }
    }

    // ------------------------------------------------------------ pipette and SVG

    /// The visible color at a place: of the layers, otherwise of the guide
    pub(super) fn color_at(&self, at: DVec2) -> Option<[u8; 4]> {
        let half = DVec2::splat(0.5 / self.zoom);
        let layers = if self.is_car() { self.on_side(self.side) } else { self.project.root.children().to_vec() };
        let pixel = sides::view(&layers, &self.library, at - half, at + half, [1, 1], [0; 4]);
        if pixel[3] > 127 {
            return Some([pixel[0], pixel[1], pixel[2], 255]);
        }
        let guide = self.guide.as_ref()?;
        let place = (at - guide.position) / guide.scale;
        let (x, y) = (place.x + guide.size[0] as f64 / 2.0, guide.size[1] as f64 / 2.0 - place.y);
        if x < 0.0 || y < 0.0 || x >= guide.size[0] as f64 || y >= guide.size[1] as f64 {
            return None;
        }
        let i = (y as usize * guide.size[0] + x as usize) * 4;
        Some([guide.rgba[i], guide.rgba[i + 1], guide.rgba[i + 2], 255])
    }

    pub(super) fn export_svg(&self, shared: &mut Shared) {
        let layers = if self.is_car() { self.on_side(self.side) } else { self.project.root.children().to_vec() };
        match svg::write(&layers, &self.library) {
            Ok(text) => {
                let Some(path) = kit::pick_save(&format!("{}.svg", self.project.name), "SVG picture", "svg") else { return };
                match kit::write_file(&path, text.as_bytes()) {
                    Ok(()) => shared.saved(&path),
                    Err(e) => shared.error(e),
                }
            }
            Err(e) => shared.error(e.0),
        }
    }
}
