//! License Plate: lights around the plate, with their color and arrangement.

use crate::{
    app::Shared,
    car_stage::{CarStage, chips, color_field, columns, plane, screen},
    data::Page,
    kit::{self, History, ToolPage},
    loader::Loaded,
    neon_panel::written,
    theme::{self, Kind, caption, palette, strong},
    view::View,
};
use eframe::egui::{self, Color32, RichText, ScrollArea, Stroke, Ui};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    glam::Vec3,
    neon::{COLORS, Colors, Neon, Shape},
    scene::{file_name, placed_bounds},
};
use std::path::PathBuf;

const LIGHT: [(&str, [u8; 3]); 14] = [
    ("Warm white", [255, 214, 160]), ("White", [255, 255, 255]), ("Cold white", [200, 224, 255]), ("Ice blue", [120, 200, 255]), ("Blue", [40, 90, 255]),
    ("Purple", [140, 60, 255]), ("Pink", [255, 60, 200]), ("Red", [255, 30, 24]), ("Orange", [255, 120, 20]), ("Amber", [255, 176, 40]),
    ("Yellow", [255, 230, 50]), ("Lime", [160, 255, 60]), ("Green", [40, 230, 100]), ("Turquoise", [50, 240, 220]),
];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Arrangement {
    Above,
    Below,
    Sides,
    Frame,
    Corners,
    Own,
}

const ARRANGEMENTS: [(Arrangement, &str, &str); 6] = [
    (Arrangement::Above, "Above", "A row over the plate, as most cars have it"),
    (Arrangement::Below, "Below", "A row under the plate, shining up"),
    (Arrangement::Sides, "Left and right", "Columns beside the plate"),
    (Arrangement::Frame, "Frame", "All around the plate"),
    (Arrangement::Corners, "Corners", "One light in every corner"),
    (Arrangement::Own, "Own places", "Click on the car to add lights and drag them where you want"),
];

/// What happens to the light the car already has
#[derive(Debug, Clone, Copy, PartialEq)]
enum Original {
    Keep,
    SameColor,
    Off,
}

#[derive(Debug, Clone, PartialEq)]
struct Lights {
    arrangement: Arrangement,
    count: usize,
    /// Part of the plate the row covers
    spread: f32,
    /// Distance from the edge of the plate and from its surface, in metres
    gap: f32,
    out: f32,
    colors: Colors,
    color: [Vec3; 2],
    brightness: f32,
    reach: f32,
    bundle: f32,
    /// Small glowing dots, as of open LEDs
    dots: bool,
    /// Places the user chose
    own: Vec<Vec3>,
    original: Original,
}

impl Default for Lights {
    fn default() -> Self {
        Self {
            arrangement: Arrangement::Above,
            count: 2,
            spread: 0.6,
            gap: 0.03,
            out: 0.04,
            colors: Colors::One,
            color: [Vec3::new(1.0, 0.84, 0.63), Vec3::new(0.55, 0.24, 1.0)],
            brightness: 1.0,
            reach: 0.45,
            bundle: 0.2,
            dots: false,
            own: Vec::new(),
            original: Original::Keep,
        }
    }
}

/// The plate at the back of the car
#[derive(Debug, Clone, Copy, PartialEq)]
struct Plate {
    min: Vec3,
    max: Vec3,
    /// False when it was only guessed from the light of the plate
    exact: bool,
}

impl Plate {
    fn middle(&self) -> Vec3 {
        (self.min + self.max) / 2.0
    }

    fn find(view: &View) -> Option<Self> {
        let scene = &view.loaded.scene;
        let mut best: Option<(Vec3, Vec3)> = None;
        for instance in scene.instances.iter().filter(|i| !i.helper) {
            let model = &scene.models[instance.model];
            let name = file_name(&model.path).to_lowercase();
            if !name.contains("plate") || name.contains("light") || name.contains("skid") || name.contains("wing") {
                continue;
            }
            let meshes = model.model.meshes.iter().filter(|m| !m.shadow).map(|m| (m, instance.transform));
            if let Some((min, max)) = placed_bounds(meshes).filter(|b| (b.0.z + b.1.z) / 2.0 < 0.0)
                && best.is_none_or(|b| min.z + max.z < b.0.z + b.1.z)
            {
                best = Some((min, max));
            }
        }
        if let Some((min, max)) = best {
            return Some(Self { min, max, exact: true });
        }
        let lamp = scene.extras.own_lamps.iter().find(|g| g.name.contains("Plate"))?;
        let places: Vec<Vec3> = lamp.members.iter().filter_map(|i| Some(scene.extras.lights.get(*i)?.position.truncate())).collect();
        let middle = places.iter().copied().sum::<Vec3>() / places.len().max(1) as f32 - Vec3::Y * 0.09;
        Some(Self { min: middle - Vec3::new(0.16, 0.08, 0.005), max: middle + Vec3::new(0.16, 0.08, 0.005), exact: false })
    }
}

impl Lights {
    /// Places of all lights around the plate
    fn places(&self, plate: &Plate) -> Vec<Vec3> {
        let (middle, half) = (plate.middle(), (plate.max - plate.min) / 2.0);
        let z = plate.min.z - self.out;
        let along = |i: usize, n: usize| if n < 2 { 0.0 } else { i as f32 / (n - 1) as f32 * 2.0 - 1.0 };
        let at = |x: f32, y: f32| Vec3::new(middle.x + x, middle.y + y, z);
        let (w, h) = (half.x * self.spread, half.y + self.gap);
        let n = self.count.max(1);
        match self.arrangement {
            Arrangement::Above => (0..n).map(|i| at(along(i, n) * w, h)).collect(),
            Arrangement::Below => (0..n).map(|i| at(along(i, n) * w, -h)).collect(),
            Arrangement::Sides => {
                let each = n.div_ceil(2);
                let column = |x: f32| (0..each).map(move |i| at(x, along(i, each) * half.y * self.spread));
                column(-half.x - self.gap).chain(column(half.x + self.gap)).collect()
            }
            Arrangement::Corners => [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)].map(|(x, y)| at(x * (half.x + self.gap), y * h)).to_vec(),
            Arrangement::Frame => {
                let (a, b) = (half.x + self.gap, h);
                let whole = 4.0 * (a + b);
                (0..n).map(|i| {
                    let d = (i as f32 + 0.5) / n as f32 * whole;
                    if d < 2.0 * a { at(d - a, b) }
                    else if d < 2.0 * (a + b) { at(a, b - (d - 2.0 * a)) }
                    else if d < 2.0 * (2.0 * a + b) { at(a - (d - 2.0 * (a + b)), -b) }
                    else { at(-a, d - 2.0 * (2.0 * a + b) - b) }
                }).collect()
            }
            Arrangement::Own => self.own.clone(),
        }
    }

    /// The lights as the car gets them: each shines at the plate.
    fn build(&self, plate: &Plate) -> Vec<Neon> {
        let places = self.places(plate);
        let count = places.len();
        places.into_iter().enumerate().map(|(i, center)| {
            let color = match self.colors {
                Colors::One => self.color[0],
                Colors::Alternating => self.color[i % 2],
                Colors::Gradient => self.color[0].lerp(self.color[1], i as f32 / (count.max(2) - 1) as f32),
            };
            // At the closest point of the inner half of the plate, not all at its middle.
            let (middle, half) = (plate.middle(), (plate.max - plate.min) / 4.0);
            let target = Vec3::new(center.x.clamp(middle.x - half.x, middle.x + half.x), center.y.clamp(middle.y - half.y, middle.y + half.y), plate.min.z);
            Neon {
                center,
                shine: (target - center).normalize_or(Vec3::Z),
                bundle: self.bundle,
                color: [color; 2],
                brightness: self.brightness,
                reach: self.reach,
                dots: self.dots,
                ..Neon::new(Shape::Single, format!("Plate light {}", i + 1))
            }
        }).collect()
    }
}

#[derive(Default)]
pub struct PlatePage {
    car: CarStage,
    plate: Option<Plate>,
    lights: Lights,
    history: Option<History<Lights>>,
    /// Place being dragged, and the chosen one
    drag: Option<usize>,
    drags: u32,
    chosen: Option<usize>,
}

impl PlatePage {
    fn show_car(&mut self, loaded: Loaded) {
        self.car.show_car(loaded);
        self.plate = self.car.stage.view.as_ref().and_then(Plate::find);
        (self.chosen, self.drag) = (None, None);
        self.lights = Lights::default();
        if let Some(plate) = self.plate {
            self.car.look_at(plate.min - 0.12, plate.max + 0.12);
            if let Some(view) = &mut self.car.stage.view {
                view.camera.yaw = std::f32::consts::PI - 0.12;
            }
        }
        self.history = Some(History::new(&self.lights));
        self.refresh();
    }

    /// Group of the car's own plate light, if it shares its setting with no other lamp
    fn own(&self) -> Option<(usize, bool)> {
        let lamps = &self.car.stage.view.as_ref()?.loaded.scene.extras.own_lamps;
        let i = lamps.iter().position(|g| g.name.contains("Plate"))?;
        Some((i, lamps[i].name == "Plate light"))
    }

    fn refresh(&mut self) {
        let own = self.own();
        let (Some(view), Some(plate)) = (&mut self.car.stage.view, &self.plate) else { return };
        view.neon = self.lights.build(plate);
        view.own_colors.clear();
        if let Some((group, true)) = own {
            match self.lights.original {
                Original::Keep => {}
                Original::SameColor => drop(view.own_colors.insert(group, self.lights.color[0])),
                Original::Off => drop(view.own_colors.insert(group, Vec3::ZERO)),
            }
        }
        self.car.stage.redraw();
    }

    fn changed(&mut self, step: &str) {
        if let Some(history) = &mut self.history {
            history.changed(&self.lights, step);
        }
        self.refresh();
    }

    /// Lamp whose switch the new ones share
    fn pattern(&self) -> Option<(usize, String)> {
        let lamps = &self.car.stage.view.as_ref()?.loaded.scene.extras.own_lamps;
        let wanted = ["Plate", "Taillight", "Headlight"];
        let found = wanted.iter().find_map(|w| lamps.iter().find(|g| g.name.contains(w))).or(lamps.first())?;
        Some((found.example, found.name.clone()))
    }

    fn arrangement(&mut self, ui: &mut Ui) {
        let before = self.lights.clone();
        let l = &mut self.lights;
        ui.label(strong("Arrangement", 15.0));
        let mut turned = None;
        for (kind, name, hint) in ARRANGEMENTS {
            if ui.radio(l.arrangement == kind, name).on_hover_text(hint).clicked() && l.arrangement != kind {
                turned = Some(kind);
            }
        }
        if let (Some(kind), Some(plate)) = (turned, &self.plate) {
            if kind == Arrangement::Own && l.own.is_empty() {
                // Starts with what is shown.
                l.own = l.places(plate);
            }
            l.arrangement = kind;
        }
        theme::line(ui);
        ui.spacing_mut().slider_width = (ui.available_width() - 60.0).max(80.0);
        let slider = |ui: &mut Ui, name: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, shown: f64, unit: &str| {
            ui.label(RichText::new(name).size(12.0));
            ui.add(egui::Slider::new(value, range).custom_formatter(move |v, _| format!("{:.0}{unit}", v * shown)));
        };
        if ![Arrangement::Own, Arrangement::Corners].contains(&l.arrangement) {
            ui.label(RichText::new("Number of lights").size(12.0));
            ui.add(egui::Slider::new(&mut l.count, 1..=24));
        }
        if ![Arrangement::Own, Arrangement::Corners, Arrangement::Frame].contains(&l.arrangement) {
            slider(ui, "Width of the row", &mut l.spread, 0.0..=1.4, 100.0, " %");
        }
        if l.arrangement != Arrangement::Own {
            slider(ui, "Distance from the edge", &mut l.gap, 0.0..=0.15, 1000.0, " mm");
            slider(ui, "Distance from the plate", &mut l.out, 0.005..=0.15, 1000.0, " mm");
        } else {
            caption(ui, "Click on the car to add a light. Drag a light to move it, Delete removes the chosen one.", 11.0);
            let mut gone = None;
            ScrollArea::vertical().max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
                for (i, place) in l.own.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.selectable_label(self.chosen == Some(i), format!("{}", i + 1)).clicked() {
                            self.chosen = Some(i);
                        }
                        for axis in 0..3 {
                            ui.add_sized([54.0, 22.0], egui::DragValue::new(&mut place[axis]).speed(0.002).max_decimals(3));
                        }
                        if theme::sized_button(ui, icon::X, "", Kind::Ghost, egui::vec2(22.0, 22.0)).clicked() {
                            gone = Some(i);
                        }
                    });
                }
            });
            if let Some(i) = gone {
                l.own.remove(i);
                self.chosen = None;
            }
        }
        theme::line(ui);
        let own = self.own();
        ui.label(strong("Light the car already has", 13.0));
        match own {
            None => drop(caption(ui, "The car has no plate light of its own.", 11.0)),
            Some((_, false)) => drop(caption(ui, "It shares its setting with other lamps, so it stays as it is.", 11.0)),
            Some(_) => {
                for (kind, name) in [(Original::Keep, "Keep"), (Original::SameColor, "Give it the new color"), (Original::Off, "Switch it off")] {
                    ui.radio_value(&mut self.lights.original, kind, name);
                }
            }
        };
        if self.lights != before {
            self.changed("arrangement");
        }
    }

    fn light(&mut self, ui: &mut Ui) {
        let before = self.lights.clone();
        let l = &mut self.lights;
        ui.label(strong("Light", 15.0));
        ui.horizontal(|ui| {
            for (kind, name) in COLORS {
                ui.selectable_value(&mut l.colors, kind, name);
            }
        });
        ui.horizontal(|ui| {
            ui.label("Color");
            color_field(ui, &mut l.color[0]);
            if l.colors != Colors::One {
                color_field(ui, &mut l.color[1]);
            }
        });
        if let Some(color) = chips(ui, &LIGHT) {
            let second = l.colors != Colors::One && ui.input(|i| i.modifiers.shift);
            l.color[usize::from(second)] = color;
        }
        if l.colors != Colors::One {
            caption(ui, "Shift-click sets the second color.", 11.0);
        }
        theme::line(ui);
        ui.spacing_mut().slider_width = (ui.available_width() - 60.0).max(80.0);
        for (name, value, range) in [("Brightness", &mut l.brightness, 0.05..=6.0), ("Reach in metres", &mut l.reach, 0.05..=2.0), ("Beam: 0 wide, 1 narrow", &mut l.bundle, 0.0..=1.0)] {
            ui.label(RichText::new(name).size(12.0));
            ui.add(egui::Slider::new(value, range).max_decimals(2));
        }
        ui.checkbox(&mut l.dots, "Visible LEDs").on_hover_text("Every light also shows as a small glowing dot");
        if ui.button("Default Values").clicked() {
            *l = Lights { own: Vec::new(), ..Lights::default() };
        }
        theme::line(ui);
        if let Some((_, name)) = self.pattern() {
            caption(ui, &format!("The new lights switch on together with: {name}."), 11.0);
        } else if self.car.stage.view.is_some() {
            caption(ui, "This file has no Lights.bin with lamps, so lights cannot be saved into it.", 11.0);
        }
        if self.plate.is_some_and(|p| !p.exact) {
            caption(ui, "The car has no plate model. Its place was estimated from the plate light.", 11.0);
        }
        if self.lights != before {
            self.changed("light");
        }
    }

    fn canvas(&mut self, ui: &mut Ui, shared: &Shared) {
        let hint = "Lights can only be written into a car that contains Lights.bin and LightPresets.bin.";
        // While a light is dragged the camera stands still.
        self.car.stage.hold = self.drag.is_some();
        let Some((rect, response)) = self.car.canvas(ui, shared, icon::IDENTIFICATION_CARD, hint) else { return };
        let (Some(view), Some(plate)) = (&self.car.stage.view, self.plate) else {
            ui.painter().text(rect.center_top() + egui::vec2(0.0, 24.0), egui::Align2::CENTER_CENTER, "No license plate was found on this car", egui::FontId::proportional(13.0), Color32::WHITE);
            return;
        };
        let places = self.lights.places(&plate);
        let near = |p: egui::Pos2| (0..places.len()).filter_map(|i| Some((i, screen(view, rect, places[i])?.distance(p)))).filter(|d| d.1 < 11.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|d| d.0);
        let aspect = rect.width() / rect.height();
        let (mut moved, mut added) = (None, None);
        if self.lights.arrangement == Arrangement::Own {
            if ui.input(|i| i.pointer.primary_pressed()) && self.drag.is_none() {
                self.drag = ui.input(|i| i.pointer.interact_pos()).filter(|p| rect.contains(*p)).and_then(near);
                self.drags += 1;
                self.chosen = self.drag.or(self.chosen);
            }
            if let (Some(i), Some(p)) = (self.drag, response.interact_pointer_pos().filter(|_| response.dragged())) {
                // On the plane parallel to the plate through the light
                let (origin, direction) = view.camera.ray(plane(rect, p), aspect);
                let t = (places[i].z - origin.z) / direction.z;
                if t.is_finite() && t > 0.0 {
                    let new = origin + direction * t;
                    moved = Some((i, new));
                }
            }
            if !ui.input(|i| i.pointer.primary_down()) {
                self.drag = None;
            }
            if let Some(p) = response.interact_pointer_pos().filter(|p| response.clicked() && near(*p).is_none()) {
                added = view.surface(plane(rect, p), aspect).map(|(at, normal)| at + normal * 0.015);
            }
        }
        let hovered = response.hover_pos().and_then(near);
        for (i, (place, light)) in places.iter().zip(&view.neon).enumerate() {
            let Some(p) = screen(view, rect, *place).filter(|p| rect.contains(*p)) else { continue };
            let [r, g, b] = light.color[0].to_array().map(|c| (c * 255.0) as u8);
            let on = self.chosen == Some(i) && self.lights.arrangement == Arrangement::Own;
            let edge = if on || hovered == Some(i) { palette(ui).accent_text } else { Color32::from_black_alpha(200) };
            ui.painter().circle(p, if on { 6.0 } else { 4.5 }, Color32::from_rgb(r, g, b), Stroke::new(1.5, edge));
        }
        if let Some((i, new)) = moved {
            self.lights.own[i] = new;
            self.changed(&format!("drag {}", self.drags));
        }
        if let Some(new) = added {
            self.lights.own.push(new);
            self.chosen = Some(self.lights.own.len() - 1);
            self.changed("");
        }
        let remove = !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace));
        if remove && self.lights.arrangement == Arrangement::Own
            && let Some(i) = self.chosen.take().filter(|i| *i < self.lights.own.len())
        {
            self.lights.own.remove(i);
            self.changed("");
        }
    }

    fn save(&mut self, shared: &mut Shared) {
        let (Some(view), Some((pattern, _))) = (&self.car.stage.view, self.pattern()) else {
            return shared.error("The open car has no lamps in Lights.bin. Open the car ZIP or its unpacked folder.");
        };
        let (files, bytes, count) = match written(view, pattern) {
            Ok(files) => files,
            Err(e) => return shared.error(e),
        };
        if let Some(target) = self.car.write(shared, files.into_iter().zip(bytes).collect()) {
            crate::journal::made(&target, &[format!("- {count} lights at the license plate")]);
            shared.status = format!("Saved {} with {count} plate lights.", target.display());
            // The lights are in the car now. Saving them once more would add them twice.
            self.lights = Lights { arrangement: Arrangement::Own, own: Vec::new(), ..self.lights.clone() };
            self.lights.original = Original::Keep;
            self.history = Some(History::new(&self.lights));
            self.refresh();
        }
    }
}

impl ToolPage for PlatePage {
    fn unsaved(&self) -> Vec<kit::Unsaved> {
        Vec::new()
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(loaded) = self.car.receive(shared) {
            shared.status = format!("Opened {}.", loaded.scene.title);
            self.show_car(loaded);
        }
        egui::Frame::new().inner_margin(10).show(ui, |ui| {
            let steps = self.history.as_ref().map_or([false; 2], |h| [h.can_undo(), h.can_redo()]);
            let ready = self.plate.is_some() && (!self.lights.places(&self.plate.expect("checked")).is_empty() || self.lights.original != Original::Keep);
            let pressed = self.car.header(ui, shared, Page::LicensePlate, "License Plate", ready, steps);
            if let Some(history) = &mut self.history
                && (pressed.undo || pressed.redo)
            {
                if pressed.redo { history.redo(&mut self.lights) } else { history.undo(&mut self.lights) }
                self.refresh();
            }
            if pressed.save {
                self.save(shared);
            }
            columns(ui, "plate", |ui, i| match i {
                0 => drop(ScrollArea::vertical().id_salt("plate-left").auto_shrink(false).show(ui, |ui| self.arrangement(ui))),
                2 => drop(ScrollArea::vertical().id_salt("plate-right").auto_shrink(false).show(ui, |ui| self.light(ui))),
                _ => self.canvas(ui, shared),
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
        self.car.stage.options.choose_scene(crate::view::SCENES.iter().position(|s| s.0 == "Night").unwrap());
        self.show_car(loaded);
        println!("{:?} {:?} {:?}", self.plate, self.own(), self.pattern());
        self.lights = Lights { arrangement: Arrangement::Frame, count: 14, colors: Colors::Gradient, color: [Vec3::new(0.2, 0.5, 1.0), Vec3::new(1.0, 0.2, 0.8)], dots: true, ..Lights::default() };
        self.changed("");
        let (_, bytes, count) = written(self.car.stage.view.as_ref().unwrap(), self.pattern().unwrap().0).unwrap();
        println!("{count} lights, {} and {} bytes", bytes[0].len(), bytes[1].len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lights_lie_around_the_plate_and_shine_at_it() {
        let plate = Plate { min: Vec3::new(-0.15, 0.4, -2.21), max: Vec3::new(0.15, 0.55, -2.20), exact: true };
        for (arrangement, count) in [(Arrangement::Above, 3), (Arrangement::Below, 3), (Arrangement::Sides, 4), (Arrangement::Frame, 10), (Arrangement::Corners, 4)] {
            let lights = Lights { arrangement, count, ..Lights::default() };
            let built = lights.build(&plate);
            assert_eq!(built.len(), count, "{arrangement:?}");
            for light in &built {
                let p = light.center;
                let beside = p.x < plate.min.x || p.x > plate.max.x || p.y < plate.min.y || p.y > plate.max.y;
                assert!(beside && p.z < plate.min.z, "{arrangement:?} {p}");
                // The beam meets the plate.
                let hit = p + light.shine * ((plate.min.z - p.z) / light.shine.z);
                assert!(hit.x.abs() < 0.151 && (0.399..0.551).contains(&hit.y), "{arrangement:?} {hit}");
            }
            let middle = built.iter().map(|l| l.center.x).sum::<f32>() / count as f32;
            assert!(middle.abs() < 0.01, "{arrangement:?} {middle}");
        }
    }
}
