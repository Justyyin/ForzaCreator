//! Neon in the 3D view: placing lights on a car and writing them into its light files.

use crate::{
    kit::{self, Source},
    theme::{self, Kind, strong},
    view::View,
};
use eframe::egui::{self, RichText, Ui};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    glam::Vec3,
    lights::{Lights, Presets},
    lamps,
    neon::{self, COLORS, Colors, Neon, SHAPES, Shape},
    scene::placed_bounds,
};

#[derive(Default)]
pub struct NeonPanel {
    selected: usize,
    /// The next click on the car places the selected light.
    pub placing: bool,
    /// Light of the car the new ones are copied from
    pattern: usize,
}

pub const SHINE: [(&str, Vec3); 6] =
    [("Down", Vec3::NEG_Y), ("Up", Vec3::Y), ("Left", Vec3::NEG_X), ("Right", Vec3::X), ("Front", Vec3::Z), ("Back", Vec3::NEG_Z)];

pub const PALETTE: [[u8; 3]; 16] = [
    [255, 43, 214], [147, 51, 255], [64, 84, 255], [64, 160, 255], [64, 224, 255], [92, 255, 160], [150, 255, 64], [255, 236, 64],
    [255, 160, 48], [255, 80, 40], [255, 128, 176], [255, 255, 255], [190, 232, 255], [255, 220, 160], [190, 160, 255], [120, 255, 220],
];

pub type Files = ([Source; 2], [Vec<u8>; 2], usize);

/// The light files of the car with the placed lights in them
pub fn written(view: &View, pattern: usize) -> Result<Files, String> {
    let [Some(lights), Some(presets)] = &view.loaded.scene.extras.light_files else {
        return Err("The open car has no Lights.bin and LightPresets.bin. Open the car ZIP or its unpacked folder.".into());
    };
    let files = [Source::from(lights), Source::from(presets)];
    let mut lights = Lights::parse(&files[0].read()?).map_err(|e| e.to_string())?;
    let mut presets = Presets::parse(&files[1].read()?).map_err(|e| e.to_string())?;
    for (group, color) in &view.own_colors {
        if let Some(own) = view.loaded.scene.extras.own_lamps.get(*group) {
            neon::recolor(&mut presets, &own.presets, *color);
        }
    }
    let mut count = if view.neon.is_empty() {
        0
    } else {
        neon::add(&mut lights, &mut presets, pattern, &view.neon).map_err(|e| e.to_string())?
    };
    for set in &view.lamp_sets {
        count += lamps::add(&mut lights, &mut presets, &view.loaded.scene.extras.lamps, set).map_err(|e| e.to_string())?;
    }
    let bytes = [lights.write().map_err(|e| e.to_string())?, presets.write().map_err(|e| e.to_string())?];
    Ok((files, bytes, count))
}

pub enum Outcome {
    Changed,
    Saved(std::path::PathBuf, String),
    /// Written into the car, which has to be read again
    Written(String),
    Error(String),
}

impl NeonPanel {
    /// Puts the selected light where the user clicked.
    pub fn place(&mut self, view: &mut View, point: Vec3, normal: Vec3) {
        self.placing = false;
        if let Some(neon) = view.neon.get_mut(self.selected) {
            neon.center = point + normal * 0.03;
            if neon.shape != Shape::Underglow {
                neon.shine = normal;
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui, view: &mut View) -> Option<Outcome> {
        let before = (view.neon.clone(), view.own_colors.clone());
        let mut outcome = None;
        ui.label(strong("Neon and lights", 13.0));
        ui.horizontal_wrapped(|ui| {
            for (shape, name) in SHAPES.into_iter().take(3) {
                if theme::button(ui, icon::PLUS, name, Kind::Standard).clicked() {
                    let mut new = Neon::new(shape, format!("{name} {}", view.neon.len() + 1));
                    let scene = &view.loaded.scene;
                    let all = view.visible().map(|id| (view.mesh(id), view.placed(id)));
                    if let Some((min, max)) = placed_bounds(all).filter(|_| !scene.models.is_empty()) {
                        let (middle, size) = ((min + max) / 2.0, max - min);
                        new.center = match shape {
                            Shape::Underglow => Vec3::new(middle.x, min.y + 0.16, middle.z),
                            _ => Vec3::new(max.x + 0.05, middle.y, middle.z),
                        };
                        if shape == Shape::Underglow {
                            (new.length, new.width) = (size.z * 0.66, size.x * 0.84);
                        }
                        if shape == Shape::Single {
                            new.shine = Vec3::X;
                        }
                    }
                    view.neon.push(new);
                    self.selected = view.neon.len() - 1;
                }
            }
        });
        let used: usize = view.neon.iter().filter(|n| n.on).map(|n| n.points().len()).sum();
        if used > crate::render::MAX_LAMPS {
            let text = format!("{used} lights: the preview shows the first {}. All are written into the car.", crate::render::MAX_LAMPS);
            theme::caption(ui, text, 11.0);
        }
        for (i, neon) in view.neon.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.checkbox(&mut neon.on, "");
                if ui.selectable_label(self.selected == i, &neon.name).clicked() {
                    self.selected = i;
                }
            });
        }
        let mut action = None;
        if let Some(n) = view.neon.get_mut(self.selected) {
            theme::line(ui);
            let width = ui.available_width();
            kit::text_field(ui, &mut n.name, width, "Name");
            ui.horizontal_wrapped(|ui| {
                let kind = if self.placing { Kind::Accent } else { Kind::Standard };
                if theme::button(ui, icon::CROSSHAIR, "Place by click", kind).on_hover_text("Click on the car next").clicked() {
                    self.placing = !self.placing;
                }
                for (symbol, hint, what) in
                    [(icon::COPY, "Duplicate", 0), (icon::FLIP_HORIZONTAL, "Mirror to the other side", 1), (icon::TRASH, "Delete", 2)]
                {
                    if theme::button(ui, symbol, "", Kind::Ghost).on_hover_text(hint).clicked() {
                        action = Some(what);
                    }
                }
            });
            ui.horizontal(|ui| {
                for (i, label) in ["X", "Y", "Z"].iter().enumerate() {
                    ui.label(RichText::new(*label).size(11.0));
                    ui.add(egui::DragValue::new(&mut n.center[i]).speed(0.005).max_decimals(3));
                }
            });
            if n.shape != Shape::Single {
                slider(ui, "Length (m)", &mut n.length, 0.05..=6.0);
                if n.shape == Shape::Underglow {
                    slider(ui, "Width (m)", &mut n.width, 0.05..=3.0);
                } else {
                    slider(ui, "Tilt (°)", &mut n.tilt, -90.0..=90.0);
                }
                slider(ui, "Turn (°)", &mut n.turn, -180.0..=180.0);
                ui.label(RichText::new("Number of lights").size(12.0));
                ui.add(egui::Slider::new(&mut n.count, 1..=64));
            }
            theme::line(ui);
            ui.horizontal_wrapped(|ui| {
                for (colors, name) in COLORS {
                    if n.shape != Shape::Single || colors == Colors::One {
                        ui.radio_value(&mut n.colors, colors, name);
                    }
                }
            });
            ui.horizontal(|ui| {
                for (i, color) in n.color.iter_mut().enumerate() {
                    if i == 0 || n.colors != Colors::One {
                        kit::color(ui, color);
                    }
                }
            });
            let mut picked = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for color in PALETTE {
                    let (rect, response) = ui.allocate_exact_size(egui::vec2(22.0, 18.0), egui::Sense::click());
                    let [r, g, b] = color;
                    ui.painter().rect_filled(rect, 5.0, egui::Color32::from_rgb(r, g, b));
                    if response.hovered() {
                        ui.painter().rect_stroke(rect, 5.0, egui::Stroke::new(2.0, egui::Color32::WHITE), egui::StrokeKind::Outside);
                    }
                    if response.on_hover_text("Shift: second color").clicked() {
                        picked = Some((Vec3::from(color.map(|c| f32::from(c) / 255.0)), ui.input(|i| i.modifiers.shift)));
                    }
                }
            });
            if let Some((color, second)) = picked {
                n.color[usize::from(second)] = color;
            }
            slider(ui, "Brightness", &mut n.brightness, 0.0..=5.0);
            slider(ui, "Reach (m)", &mut n.reach, 0.1..=8.0);
            slider(ui, "Beam: wide to narrow", &mut n.bundle, 0.0..=1.0);
            ui.label(RichText::new("Shines").size(12.0));
            ui.horizontal_wrapped(|ui| {
                for (name, direction) in SHINE {
                    if ui.selectable_label(n.shine.distance(direction) < 0.01, name).clicked() {
                        n.shine = direction;
                    }
                }
            });
        }
        match action {
            Some(0) => {
                let mut copy = view.neon[self.selected].clone();
                copy.name.push_str(" (copy)");
                view.neon.push(copy);
                self.selected = view.neon.len() - 1;
            }
            Some(1) => {
                view.neon.push(view.neon[self.selected].mirrored());
                self.selected = view.neon.len() - 1;
            }
            Some(_) => {
                view.neon.remove(self.selected);
                self.selected = self.selected.saturating_sub(1);
            }
            None => {}
        }

        if !view.loaded.scene.extras.own_lamps.is_empty() {
            theme::line(ui);
            egui::CollapsingHeader::new("Car's own lights").show(ui, |ui| {
                theme::caption(ui, "Changes the color of the light the car's own lamps give. Glass and bulbs keep their look.", 11.0);
                let mut last = None;
                for (i, own) in view.loaded.scene.extras.own_lamps.iter().enumerate() {
                    if last != Some(own.front) {
                        ui.label(RichText::new(if own.front { "FRONT" } else { "REAR" }).size(10.0));
                        last = Some(own.front);
                    }
                    ui.horizontal(|ui| {
                        let mut color = view.own_colors.get(&i).copied().unwrap_or(own.color);
                        if kit::color(ui, &mut color) {
                            view.own_colors.insert(i, color);
                        }
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.add(egui::Label::new(&own.name).wrap());
                            ui.label(RichText::new(format!("{} lights", own.count)).size(10.0));
                        });
                        if view.own_colors.contains_key(&i) && theme::button(ui, "", "Reset", Kind::Ghost).clicked() {
                            view.own_colors.remove(&i);
                        }
                    });
                }
            });
        }

        theme::line(ui);
        ui.horizontal_wrapped(|ui| {
            if theme::button(ui, icon::FOLDER_OPEN, "Load layout", Kind::Standard).clicked()
                && let Some(path) = kit::pick("Light layout", &["json"])
            {
                match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| neon::from_json(&t).map_err(|e| e.to_string())) {
                    Ok(list) => (view.neon, self.selected) = (list, 0),
                    Err(e) => outcome = Some(Outcome::Error(e)),
                }
            }
            ui.add_enabled_ui(!view.neon.is_empty(), |ui| {
                if theme::button(ui, icon::FLOPPY_DISK, "Save layout", Kind::Standard).clicked()
                    && let Some(path) = kit::pick_save("lights.json", "Light layout", "json")
                {
                    outcome = Some(match kit::write_file(&path, neon::to_json(&view.neon).as_bytes()) {
                        Ok(()) => Outcome::Saved(path, "The layout was saved.".into()),
                        Err(e) => Outcome::Error(e),
                    });
                }
            });
        });
        let car = view.loaded.scene.extras.lights.len();
        let ready = car > 0 && view.loaded.scene.extras.light_files.iter().all(Option::is_some);
        ui.add_enabled_ui(ready && !(view.neon.is_empty() && view.own_colors.is_empty()), |ui| {
            ui.label(RichText::new("Turns on with").size(12.0));
            let groups = &view.loaded.scene.extras.own_lamps;
            let name = groups.iter().find(|g| g.example == self.pattern).map_or("Light", |g| g.name.as_str());
            egui::ComboBox::from_id_salt("neon-pattern").width(ui.available_width()).selected_text(name).show_ui(ui, |ui| {
                for group in groups {
                    ui.selectable_value(&mut self.pattern, group.example, &group.name);
                }
            });
            if theme::button(ui, icon::CAR, "Write into the car", Kind::Accent)
                .on_hover_text("Adds the lights to Lights.bin and LightPresets.bin, after a backup")
                .clicked()
            {
                let done = written(view, self.pattern).and_then(|(files, bytes, count)| {
                    files.iter().zip(&bytes).try_for_each(|(f, b)| f.write(b))?;
                    Ok(count)
                });
                outcome = Some(match done {
                    Ok(count) => {
                        view.neon.clear();
                        let own = std::mem::take(&mut view.own_colors).len();
                        Outcome::Written(format!("{count} lights were added, {own} groups of the car have another color."))
                    }
                    Err(e) => Outcome::Error(e),
                });
            }
        });
        let hint = if ready {
            "The view is an approximation. How a light looks in the game also depends on the copied light, so test it there."
        } else {
            "To write lights into a car, open its ZIP or folder with Lights.bin and LightPresets.bin."
        };
        theme::caption(ui, hint, 11.0);
        outcome.or(((&view.neon, &view.own_colors) != (&before.0, &before.1)).then_some(Outcome::Changed))
    }
}

fn slider(ui: &mut Ui, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>) {
    ui.label(RichText::new(label).size(12.0));
    ui.add(egui::Slider::new(value, range).max_decimals(2));
}
