//! Lamp Glass: colors of the glass over headlights, reverse lights and taillights, and of the lamps behind it.

use crate::{
    app::Shared,
    car_stage::{CarStage, chips, color_field, columns, plane, screen},
    data::Page,
    kit::{self, History, Source, ToolPage},
    loader::Loaded,
    theme::{self, Kind, caption, palette, strong},
};
use eframe::egui::{self, Color32, RichText, ScrollArea, Sense, Stroke, Ui, vec2};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    bundle::OwnedBundle,
    glam::Vec3,
    lamp_glass::{self, Change, LAMPS, Lamp, Piece, linear, opacity, shown},
    material::Look,
    model::{Mesh, bounds},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

/// New colors as on the screen, by the number of the piece
type Paint = BTreeMap<usize, Vec3>;

const GLASS: [(&str, [u8; 3]); 14] = [
    ("Clear", [255, 255, 255]), ("Light smoke", [150, 150, 154]), ("Smoke", [92, 92, 96]), ("Dark smoke", [44, 44, 48]), ("Black", [14, 14, 16]),
    ("Yellow", [255, 214, 40]), ("Amber", [255, 140, 20]), ("Red", [200, 24, 20]), ("Dark red", [96, 8, 10]), ("Pink", [255, 110, 170]),
    ("Purple", [140, 70, 230]), ("Blue", [50, 110, 255]), ("Ice blue", [170, 220, 255]), ("Green", [60, 200, 110]),
];

#[derive(Default)]
pub struct GlassPage {
    car: CarStage,
    pieces: Vec<Piece>,
    /// Where each piece is in the shown car, and how it looked at first
    shown: Vec<((usize, usize), Look)>,
    paint: Paint,
    history: Option<History<Paint>>,
    selected: BTreeSet<usize>,
    /// A click takes one piece instead of the whole kind of lamp
    single: bool,
    /// Pieces on the other side of the car go along
    one_side: bool,
}

/// Gives every piece a mesh of its own in the shown car.
fn divide(loaded: &mut Loaded, pieces: &[Piece]) -> Vec<((usize, usize), Look)> {
    let mut out = Vec::new();
    for piece in pieces {
        let look = loaded.looks[piece.model][piece.mesh].clone();
        let meshes = &mut loaded.scene.models[piece.model].model.meshes;
        let source = &meshes[piece.mesh];
        let indices: Vec<u32> = piece.triangles.iter().flat_map(|t| source.indices[t * 3..t * 3 + 3].iter().copied()).collect();
        let corners: Vec<Vec3> = indices.iter().map(|i| source.positions[*i as usize]).collect();
        let (min, max) = bounds(&corners);
        meshes.push(Mesh { indices, min, max, ..source.clone() });
        out.push(((piece.model, meshes.len() - 1), look.clone()));
        loaded.looks[piece.model].push(look);
    }
    for piece in pieces {
        loaded.scene.models[piece.model].model.meshes[piece.mesh].indices.clear();
    }
    out
}

/// The same place on the car, also in another model or on the other side
fn close(a: &Piece, b: &Piece, mirrored: bool) -> bool {
    let turn = |p: &Piece| if mirrored { (Vec3::new(-p.max.x, p.min.y, p.min.z), Vec3::new(-p.min.x, p.max.y, p.max.z)) } else { (p.min, p.max) };
    let (min, max) = turn(b);
    a.glass == b.glass && a.min.distance(min) < 0.02 && a.max.distance(max) < 0.02
}

impl GlassPage {
    fn show_car(&mut self, mut loaded: Loaded) {
        self.pieces = lamp_glass::find(&loaded.scene);
        self.shown = divide(&mut loaded, &self.pieces);
        self.car.show_car(loaded);
        (self.paint, self.selected) = Default::default();
        self.history = Some(History::new(&self.paint));
    }

    /// Brings the shown car in line with the colors.
    fn refresh(&mut self) {
        let Some(view) = &mut self.car.stage.view else { return };
        for (i, ((model, mesh), before)) in self.shown.iter().enumerate() {
            let look = match self.paint.get(&i) {
                None => before.clone(),
                Some(color) => {
                    let color = linear(*color);
                    let alpha = if self.pieces[i].glass { opacity(color) } else { before.alpha };
                    Look { color: Some(color), alpha, diffuse_texture: if self.pieces[i].glass { before.diffuse_texture.clone() } else { None }, ..before.clone() }
                }
            };
            view.loaded.looks[*model][*mesh] = look;
        }
        self.car.stage.redraw();
    }

    fn changed(&mut self, step: &str) {
        if let Some(history) = &mut self.history {
            history.changed(&self.paint, step);
        }
        self.refresh();
    }

    fn color_of(&self, i: usize) -> Vec3 {
        self.paint.get(&i).copied().unwrap_or_else(|| shown(self.pieces[i].color))
    }

    fn set(&mut self, color: Option<Vec3>, step: &str) {
        for i in &self.selected {
            match color {
                Some(color) => drop(self.paint.insert(*i, color)),
                None => drop(self.paint.remove(i)),
            }
        }
        self.changed(step);
    }

    /// One piece with its copies in other models, and the one on the other side
    fn with_copies(&self, i: usize) -> BTreeSet<usize> {
        let own = &self.pieces[i];
        let along = |p: &Piece| close(own, p, false) || !self.one_side && close(own, p, true);
        self.pieces.iter().enumerate().filter(|(_, p)| along(p)).map(|p| p.0).collect()
    }

    fn of_lamp(&self, lamp: Lamp, glass: bool) -> BTreeSet<usize> {
        self.pieces.iter().enumerate().filter(|(_, p)| p.lamp == lamp && p.glass == glass).map(|p| p.0).collect()
    }

    fn list(&mut self, ui: &mut Ui) {
        ui.label(strong("Lamps of the car", 15.0));
        if self.pieces.is_empty() {
            let text = if self.car.stage.view.is_some() { "This file has no glass over lamps that can be told apart." } else { "Open a car to see its lamps." };
            caption(ui, text, 12.0);
            return;
        }
        let mut chosen = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (lamp, name) in LAMPS {
                let groups = [true, false].map(|glass| (glass, self.of_lamp(lamp, glass)));
                if groups.iter().all(|g| g.1.is_empty()) {
                    continue;
                }
                ui.add_space(6.0);
                ui.label(strong(name, 13.0));
                for (glass, group) in groups.into_iter().filter(|g| !g.1.is_empty()) {
                    let p = palette(ui);
                    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
                    let on = group.iter().any(|i| self.selected.contains(i));
                    ui.painter().rect_filled(rect, 6.0, if on || response.hovered() { p.control_hover } else { p.control });
                    let first = *group.iter().next().expect("not empty");
                    let [r, g, b] = self.color_of(first).to_array().map(|c| (c * 255.0).round() as u8);
                    let chip = egui::Rect::from_center_size(rect.left_center() + vec2(20.0, 0.0), vec2(22.0, 16.0));
                    ui.painter().rect(chip, 4.0, Color32::from_rgb(r, g, b), Stroke::new(1.0, p.card_stroke), egui::StrokeKind::Inside);
                    let text = |ui: &Ui, x: f32, align, t: String, color| ui.painter().text(egui::pos2(x, rect.center().y), align, t, egui::FontId::proportional(12.0), color);
                    text(ui, rect.left() + 40.0, egui::Align2::LEFT_CENTER, if glass { "Glass".into() } else { "Lamp behind it".into() }, p.text);
                    if group.iter().any(|i| self.paint.contains_key(i)) {
                        text(ui, rect.right() - 10.0, egui::Align2::RIGHT_CENTER, "changed".into(), p.secondary);
                    }
                    if response.clicked() {
                        chosen = Some(group);
                    }
                }
            }
        });
        if let Some(group) = chosen {
            let boxes = group.iter().map(|i| (self.pieces[*i].min, self.pieces[*i].max));
            if let Some((min, max)) = boxes.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))) {
                self.car.look_at(min, max);
            }
            self.selected = group;
        }
    }

    fn values(&mut self, ui: &mut Ui) {
        ui.label(strong("Color", 15.0));
        ui.checkbox(&mut self.single, "Click takes a single piece").on_hover_text("Otherwise a click in the picture takes all glass of that kind of lamp");
        ui.add_enabled_ui(self.single, |ui| ui.checkbox(&mut self.one_side, "Only this side of the car"));
        theme::line(ui);
        let Some(first) = self.selected.first().copied() else {
            caption(ui, "Choose a lamp on the left, or click glass in the picture.", 12.0);
            return;
        };
        let glass = self.pieces[first].glass;
        let mut color = self.color_of(first);
        ui.horizontal(|ui| {
            ui.label(if glass { "Color of the glass" } else { "Color of the lamp" });
            if color_field(ui, &mut color) {
                self.set(Some(color), "color");
            }
        });
        if let Some(color) = chips(ui, &GLASS) {
            self.set(Some(color), "");
        }
        let text = if glass { "White is clear glass. Darker colors let less light through." } else { "The color the lamp itself glows in. The beam on the road is changed in the Light Editor." };
        caption(ui, text, 11.0);
        let own = self.selected.iter().any(|i| self.paint.contains_key(i));
        ui.add_enabled_ui(own, |ui| {
            if theme::button(ui, icon::ARROW_COUNTER_CLOCKWISE, "Original color", Kind::Standard).clicked() {
                self.set(None, "");
            }
        });
        theme::line(ui);
        let names: BTreeSet<&str> = self.selected.iter().map(|i| self.pieces[*i].model).filter_map(|m| {
            let path = &self.car.stage.view.as_ref()?.loaded.scene.models[m].path;
            path.rsplit(['/', '\\']).next()
        }).collect();
        for name in names {
            ui.label(RichText::new(name).size(11.0).color(palette(ui).secondary));
        }
    }

    /// Every changed modelbin with its new content
    fn files(&self) -> Result<Vec<(Source, Vec<u8>)>, String> {
        let Some(view) = &self.car.stage.view else { return Ok(Vec::new()) };
        let mut models: BTreeMap<usize, Vec<Change>> = BTreeMap::new();
        for (i, color) in &self.paint {
            let piece = &self.pieces[*i];
            let mesh = view.loaded.scene.models[piece.model].model.meshes[piece.mesh].number;
            let list = models.entry(piece.model).or_default();
            let part = (piece.triangles.clone(), linear(*color));
            match list.iter_mut().find(|c| c.mesh == mesh) {
                Some(change) => change.parts.push(part),
                None => list.push(Change { mesh, glass: piece.glass, parts: vec![part] }),
            }
        }
        let write = |(model, changes): (&usize, &Vec<Change>)| {
            let source = Source::from(&view.loaded.scene.models[*model].location);
            let result = OwnedBundle::parse(&source.read()?).and_then(|mut b| lamp_glass::paint(&mut b, changes).and_then(|()| b.write()));
            Ok((source.clone(), result.map_err(|e| format!("{}: {e}", source.name()))?))
        };
        models.iter().map(write).collect()
    }

    fn save(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let files = match self.files() {
            Ok(files) => files,
            Err(e) => return shared.error(e),
        };
        let count = files.len();
        if let Some(target) = self.car.write(shared, files) {
            crate::journal::made(&target, &[format!("- New colors for lamp glass in {count} model(s)")]);
            shared.status = format!("Saved {} with new lamp colors in {count} model(s).", target.display());
            if let Some(history) = &mut self.history {
                history.dirty = false;
            }
            self.car.load(ctx, target);
        }
    }
}

impl ToolPage for GlassPage {
    fn unsaved(&self) -> Vec<kit::Unsaved> {
        // Written files are only made on request, so this names the change without a recovery copy.
        Vec::new()
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(loaded) = self.car.receive(shared) {
            shared.status = format!("Opened {}.", loaded.scene.title);
            self.show_car(loaded);
        }
        egui::Frame::new().inner_margin(10).show(ui, |ui| {
            let steps = self.history.as_ref().map_or([false; 2], |h| [h.can_undo(), h.can_redo()]);
            let pressed = self.car.header(ui, shared, Page::LampGlass, "Lamp Glass", !self.paint.is_empty(), steps);
            if let Some(history) = &mut self.history
                && (pressed.undo || pressed.redo)
            {
                if pressed.redo { history.redo(&mut self.paint) } else { history.undo(&mut self.paint) }
                self.refresh();
            }
            if pressed.save {
                self.save(&ui.ctx().clone(), shared);
            }
            columns(ui, "glass", |ui, i| match i {
                0 => self.list(ui),
                2 => self.values(ui),
                _ => {
                    let hint = "Headlights, reverse lights, taillights and all other lamps get glass in any color.";
                    let Some((rect, response)) = self.car.canvas(ui, shared, icon::HEADLIGHTS, hint) else { return };
                    let Some(view) = &self.car.stage.view else { return };
                    if let Some(p) = response.interact_pointer_pos().filter(|_| response.clicked()) {
                        let hit = view.pick(plane(rect, p), rect.width() / rect.height());
                        let hit = hit.map(|id| (view.loaded.scene.instances[id.0].model, id.1));
                        let piece = self.shown.iter().position(|s| Some(s.0) == hit);
                        self.selected = match piece {
                            Some(i) if self.single => self.with_copies(i),
                            Some(i) => self.of_lamp(self.pieces[i].lamp, self.pieces[i].glass),
                            None => BTreeSet::new(),
                        };
                    }
                    // A dot on every chosen piece; the glass itself keeps its color.
                    let few = self.selected.len() <= 40;
                    for i in self.selected.iter().filter(|_| few) {
                        let piece = &self.pieces[*i];
                        if let Some(p) = screen(view, rect, (piece.min + piece.max) / 2.0).filter(|p| rect.contains(*p)) {
                            ui.painter().circle(p, 4.0, Color32::WHITE, Stroke::new(1.5, Color32::BLACK));
                        }
                    }
                }
            });
        });
    }

    fn open(&mut self, ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        self.car.load(ctx, path);
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        let Ok(car) = std::env::var("FORZACREATOR_CAR") else { return };
        let loaded = self.car.wait(None, car.into());
        self.show_car(loaded);
        for (i, p) in self.pieces.iter().enumerate() {
            println!("{i} model {} mesh {} {:?} glass {} {:.2} {:.2} {:.2?}", p.model, p.mesh, p.lamp, p.glass, p.min, p.max, p.color);
        }
        let front = std::env::var("FORZACREATOR_DEMO").as_deref() == Ok("front");
        self.selected = self.of_lamp(if front { Lamp::Headlight } else { Lamp::Tail }, true);
        self.set(Some(if front { Vec3::new(1.0, 0.8, 0.1) } else { Vec3::splat(0.2) }), "");
        let boxes = self.selected.iter().map(|i| (self.pieces[*i].min, self.pieces[*i].max));
        let (min, max) = boxes.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).unwrap();
        self.car.look_at(min, max);
        for (source, bytes) in self.files().unwrap() {
            let before = source.read().unwrap().len();
            let after = forzacreator_formats::model::parse(&bytes).unwrap();
            println!("{} {before} -> {} bytes, {} meshes, {} materials, {:?}", source.name(), bytes.len(), after.meshes.len(), after.materials.len(), after.warnings);
            if let Ok(folder) = std::env::var("FORZACREATOR_OUT") {
                std::fs::write(std::path::Path::new(&folder).join(kit::file_name(std::path::Path::new(&source.name()))), bytes).unwrap();
            }
        }
    }
}
