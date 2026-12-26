//! Lamps: working lights for a headlight or taillight model that was added to the car.

use super::*;
use forzacreator_formats::{
    lamps::{Donor, FRONT, REAR, Set, placed},
    scene::file_name,
};

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Pick {
    #[default]
    None,
    /// The next click chooses the receiver.
    Receiver,
    /// The next click moves the selected set.
    Place,
}

#[derive(Default)]
pub struct Lamps {
    rear: bool,
    /// Choices for the next set
    donor: Option<String>,
    receiver: Option<String>,
    selected: usize,
    pub pick: Pick,
}

/// Models of the car, lamps first
fn receivers(view: &View) -> Vec<(String, u16)> {
    let Some(car) = &view.loaded.scene.car else { return Vec::new() };
    let mut list: Vec<(String, u16)> = Vec::new();
    for m in &car.models {
        if !list.iter().any(|l| l.0 == m.path) {
            list.push((m.path.clone(), m.bone_id.max(0) as u16));
        }
    }
    let lamp = |path: &str| ["headlight", "taillight", "lamp", "light"].iter().any(|w| file_name(path).to_lowercase().contains(w));
    list.sort_by_key(|l| (!lamp(&l.0), file_name(&l.0).to_lowercase()));
    list
}

/// Space the model takes in the car
fn space(view: &View, path: &str) -> Option<(Vec3, Vec3)> {
    let scene = &view.loaded.scene;
    let wanted = file_name(path);
    let here = |i: &forzacreator_formats::scene::Instance| file_name(&scene.models[i.model].path).eq_ignore_ascii_case(wanted);
    let ids = scene.instances.iter().enumerate().filter(|(_, i)| here(i)).flat_map(|(n, i)| (0..scene.models[i.model].model.meshes.len()).map(move |m| (n, m)));
    forzacreator_formats::scene::placed_bounds(ids.map(|id| (view.mesh(id), view.transform(id))))
}

fn end(view: &View, path: &str, rear: bool) -> Option<Vec3> {
    let (low, high) = space(view, path)?;
    Some(((low + high) / 2.0).with_z(if rear { low.z } else { high.z }))
}

fn donor_box(ui: &mut Ui, id: &str, value: &mut Option<String>, donors: &[Donor], rear: bool) {
    let name = |d: &Donor| {
        let side = ["left", "middle", "right"][(d.side() + 1) as usize];
        format!("{} ({side}, {} lights)", d.name(), d.lights.len())
    };
    let shown = value.as_ref().and_then(|v| donors.iter().find(|d| d.path == *v)).map_or("Auto (same side)".into(), name);
    egui::ComboBox::from_id_salt(id.to_owned()).width(ui.available_width()).selected_text(shown).show_ui(ui, |ui| {
        ui.selectable_value(value, None, "Auto (same side)");
        for donor in donors.iter().filter(|d| d.rear == rear) {
            ui.selectable_value(value, Some(donor.path.clone()), name(donor));
        }
    });
}

impl NeonPage {
    fn add_set(&mut self, path: &str, at: Option<Vec3>) {
        let rear = self.lamps.rear;
        let Some(view) = &mut self.stage.view else { return };
        let bone = receivers(view).into_iter().find(|r| r.0 == path).map_or(0, |r| r.1);
        let at = at.or_else(|| end(view, path, rear)).unwrap_or(Vec3::new(0.0, 0.6, if rear { -2.0 } else { 2.0 }));
        view.lamp_sets.push(Set { donor: self.lamps.donor.clone(), ..Set::new(rear, path, bone, at) });
        self.lamps.selected = view.lamp_sets.len() - 1;
        self.changed("");
    }

    pub(super) fn lamps_left(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 6.0;
        let old = self.lamps.rear;
        ui.horizontal(|ui| {
            let half = vec2((ui.available_width() - 6.0) / 2.0, 28.0);
            for (rear, name) in [(false, "Headlights"), (true, "Taillights")] {
                if sized_button(ui, "", name, if self.lamps.rear == rear { Kind::Accent } else { Kind::Standard }, half).clicked() {
                    self.lamps.rear = rear;
                }
            }
        });
        let rear = self.lamps.rear;
        if rear != old {
            (self.lamps.donor, self.lamps.receiver) = (None, None);
        }
        let text = if rear {
            "Adds working rear lights to a taillight model you added to the car. They are copies of the car's own lights and switch with them."
        } else {
            "Adds working beams to a headlight model you added to the car. They are copies of the car's own beams and switch with them."
        };
        caption(ui, text, 11.0);
        let Some(view) = &self.stage.view else { return };
        let donors = &view.loaded.scene.extras.lamps;
        let some = donors.iter().any(|d| d.rear == rear);
        theme::line(ui);
        title(ui, "1  DONOR");
        caption(ui, "The car's own lamp the lights are copied from.", 11.0);
        if some {
            donor_box(ui, "lamp-donor", &mut self.lamps.donor, donors, rear);
        } else {
            let text = if rear { "This car has no rear lamp with lights to copy." } else { "This car has no headlight with lights to copy." };
            ui.label(RichText::new(text).size(12.0).color(palette(ui).critical));
        }
        title(ui, "2  RECEIVER");
        caption(ui, "Your new lamp model the copies go on.", 11.0);
        let list = receivers(view);
        let shown = self.lamps.receiver.as_deref().map_or("Choose a model", file_name);
        egui::ComboBox::from_id_salt("lamp-receiver").width(ui.available_width()).selected_text(shown).show_ui(ui, |ui| {
            for (path, _) in &list {
                ui.selectable_value(&mut self.lamps.receiver, Some(path.clone()), file_name(path));
            }
        });
        let full = vec2(ui.available_width(), 27.0);
        let kind = if self.lamps.pick == Pick::Receiver { Kind::Accent } else { Kind::Standard };
        if sized_button(ui, icon::CROSSHAIR, "Pick on the car", kind, full).on_hover_text("Click the model in the view. Esc cancels.").clicked() {
            self.lamps.pick = if self.lamps.pick == Pick::Receiver { Pick::None } else { Pick::Receiver };
        }
        title(ui, "3  ADD");
        let ready = some && self.lamps.receiver.is_some();
        let name = if rear { "Add lights" } else { "Add beams" };
        if ui.add_enabled_ui(ready, |ui| sized_button(ui, icon::PLUS, name, Kind::Accent, full).clicked()).inner
            && let Some(path) = self.lamps.receiver.clone()
        {
            self.add_set(&path, None);
        }
        theme::line(ui);
        let text = "What a light does is not written in the car files. It is recognized by names, color and reach, so check the ticks on the right and try it in the game. \
                    Real beams are heavier for the game than small lights: a few sets are enough.";
        caption(ui, text, 11.0);
    }

    pub(super) fn lamps_right(&mut self, ui: &mut Ui) {
        title(ui, "YOUR LAMPS");
        let Some(view) = &mut self.stage.view else { return };
        if view.lamp_sets.is_empty() {
            caption(ui, "No sets yet. Choose donor and receiver on the left and add them.", 11.0);
            return;
        }
        self.lamps.selected = self.lamps.selected.min(view.lamp_sets.len() - 1);
        for (i, set) in view.lamp_sets.iter().enumerate() {
            let from = set.donor(&view.loaded.scene.extras.lamps).map_or("nothing", Donor::name);
            if kit::list_row(ui, i == self.lamps.selected, file_name(&set.receiver), &format!("from {from}")).clicked() {
                self.lamps.selected = i;
            }
        }
        theme::line(ui);
        let before = view.lamp_sets[self.lamps.selected].clone();
        let mut set = before.clone();
        let list = receivers(view);
        let mut action = None;
        ScrollArea::vertical().id_salt("lamp-values").auto_shrink(false).show(ui, |ui| {
            let donors = &view.loaded.scene.extras.lamps;
            theme::card(ui, 10, |ui| {
                ui.label(strong("Donor", 13.0));
                donor_box(ui, "set-donor", &mut set.donor, donors, set.rear);
                ui.label(strong("Receiver", 13.0));
                egui::ComboBox::from_id_salt("set-receiver").width(ui.available_width()).selected_text(file_name(&set.receiver)).show_ui(ui, |ui| {
                    for (path, bone) in &list {
                        if ui.selectable_label(set.receiver == *path, file_name(path)).clicked() {
                            (set.receiver, set.bone) = (path.clone(), *bone);
                        }
                    }
                });
            });
            theme::card(ui, 10, |ui| {
                ui.label(strong("What to add", 13.0));
                let donor = set.donor(donors);
                for (kind, name) in if set.rear { &REAR[..] } else { &FRONT[..] } {
                    let count = donor.map_or(0, |d| d.count(*kind));
                    let mut on = set.kinds.contains(kind) && count > 0;
                    ui.add_enabled_ui(count > 0, |ui| {
                        if ui.checkbox(&mut on, format!("{name} ({count})")).changed() {
                            set.kinds.retain(|k| k != kind);
                            if on {
                                set.kinds.push(*kind);
                            }
                        }
                    });
                }
            });
            theme::card(ui, 10, |ui| {
                ui.label(strong("Locator on the receiver (cm)", 13.0));
                ui.horizontal(|ui| {
                    for (i, label) in ["X", "Y", "Z"].iter().enumerate() {
                        ui.label(RichText::new(*label).size(11.0));
                        let mut v = set.at[i] * 100.0;
                        if ui.add(egui::DragValue::new(&mut v).speed(0.5).max_decimals(1)).changed() {
                            set.at[i] = v / 100.0;
                        }
                    }
                });
                let full = vec2(ui.available_width(), 26.0);
                let kind = if self.lamps.pick == Pick::Place { Kind::Accent } else { Kind::Standard };
                if sized_button(ui, icon::CROSSHAIR, "Place on the car", kind, full).on_hover_text("Then click the outer face of your lamp").clicked() {
                    self.lamps.pick = if self.lamps.pick == Pick::Place { Pick::None } else { Pick::Place };
                }
                ui.horizontal(|ui| {
                    let half = vec2((ui.available_width() - 6.0) / 2.0, 26.0);
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (back, name) in [(false, "Front of model"), (true, "Back of model")] {
                        if sized_button(ui, "", name, Kind::Standard, half).clicked() {
                            action = Some(i32::from(back));
                        }
                    }
                });
                let text = format!("{:.0}°", set.aim[0]);
                slider(ui, "Aim left / right", &mut set.aim[0], -45.0..=45.0, text);
                let text = format!("{:.0}°", set.aim[1]);
                slider(ui, "Aim down / up", &mut set.aim[1], -30.0..=30.0, text);
            });
            theme::card(ui, 10, |ui| {
                let mut same = set.color.is_none();
                let text = if set.rear { "Same color as the car's rear lights" } else { "Same color as the car's headlights" };
                if ui.checkbox(&mut same, text).changed() {
                    set.color = (!same).then_some(Vec3::ONE);
                }
                if let Some(color) = &mut set.color {
                    kit::color(ui, color);
                }
                let text = format!("{:.0}%", set.strength * 100.0);
                slider(ui, "Strength", &mut set.strength, 0.0..=3.0, text);
            });
            ui.horizontal(|ui| {
                let half = vec2((ui.available_width() - 6.0) / 2.0, 27.0);
                ui.spacing_mut().item_spacing.x = 6.0;
                for (what, name) in [(2, "Mirror"), (3, "Delete")] {
                    if sized_button(ui, "", name, Kind::Standard, half).clicked() {
                        action = Some(what);
                    }
                }
            });
        });
        match action {
            Some(back @ (0 | 1)) => set.at = end(view, &set.receiver, back == 1).unwrap_or(set.at),
            Some(2) => {
                let models: Vec<String> = list.into_iter().map(|l| l.0).collect();
                view.lamp_sets.push(set.mirrored(&models));
                self.lamps.selected = view.lamp_sets.len() - 1;
                return self.changed("");
            }
            Some(_) => {
                view.lamp_sets.remove(self.lamps.selected);
                self.lamps.selected = self.lamps.selected.saturating_sub(1);
                return self.changed("");
            }
            None => {}
        }
        if set != before {
            view.lamp_sets[self.lamps.selected] = set;
            self.changed("lamp values");
        }
    }

    pub(super) fn lamps_pointer(&mut self, ui: &Ui, rect: Rect, response: Option<&egui::Response>) {
        self.stage.hold = false;
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.lamps.pick = Pick::None;
        }
        let Some(pointer) = response.filter(|r| r.clicked()).and_then(|r| r.interact_pointer_pos()) else { return };
        let Some(view) = &mut self.stage.view else { return };
        let (point, aspect) = (plane(rect, pointer), rect.width() / rect.height());
        match std::mem::take(&mut self.lamps.pick) {
            Pick::Receiver => {
                let Some(id) = view.pick(point, aspect) else { return };
                let scene = &view.loaded.scene;
                let leaf = file_name(&scene.models[scene.instances[id.0].model].path);
                self.lamps.receiver = receivers(view).into_iter().map(|r| r.0).find(|r| file_name(r).eq_ignore_ascii_case(leaf));
            }
            Pick::Place => {
                if let Some((at, _)) = view.surface(point, aspect)
                    && let Some(set) = view.lamp_sets.get_mut(self.lamps.selected)
                {
                    set.at = at;
                    self.changed("");
                }
            }
            Pick::None => {
                let near = |set: &Set| screen(view, rect, set.at).map(|s| s.distance(pointer)).filter(|d| *d < 14.0);
                let hit = view.lamp_sets.iter().enumerate().filter_map(|(i, s)| Some((near(s)?, i))).min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((_, i)) = hit {
                    self.lamps.selected = i;
                }
            }
        }
    }

    /// Dots and beams of the new lights, and for the selected set where they come from
    pub(super) fn lamp_markers(&self, ui: &Ui, rect: Rect) {
        let Some(view) = &self.stage.view else { return };
        let painter = ui.painter().with_clip_rect(rect);
        let extras = &view.loaded.scene.extras;
        let line = |a: Vec3, b: Vec3, color: Color32| {
            if let (Some(a), Some(b)) = (screen(view, rect, a), screen(view, rect, b)) {
                painter.line_segment([a, b], Stroke::new(1.5, color));
            }
        };
        for (i, set) in view.lamp_sets.iter().enumerate() {
            let Some(donor) = set.donor(&extras.lamps) else { continue };
            let selected = i == self.lamps.selected;
            for (light, kind, place) in placed(set, donor, &extras.lights) {
                let [r, g, b] = (set.color.unwrap_or(crate::view::lamp_color(kind)) * 255.0).to_array().map(|c| c as u8);
                let color = Color32::from_rgb(r, g, b);
                let at = place.position.truncate();
                let forward = forzacreator_formats::glam::Quat::from_vec4(place.rotation) * Vec3::Z;
                line(at, at + forward * if set.rear { 0.3 } else { 0.8 }, color);
                if let Some(p) = screen(view, rect, at) {
                    painter.circle(p, if selected { 5.0 } else { 3.5 }, color, Stroke::new(1.0, Color32::BLACK));
                }
                if selected && let Some(p) = extras.lights.get(light).and_then(|l| screen(view, rect, l.position.truncate())) {
                    painter.circle_filled(p, 4.0, Color32::from_rgb(255, 158, 38));
                }
            }
            if selected {
                line(donor.anchor, set.at, Color32::from_rgb(255, 158, 38));
            }
            if let Some(p) = screen(view, rect, set.at) {
                painter.circle_stroke(p, 9.0, Stroke::new(if selected { 2.0 } else { 1.0 }, Color32::WHITE));
            }
        }
    }

    #[cfg(test)]
    pub(super) fn lamps_demo(&mut self, path: &str, at: Vec3) {
        self.enter(Mode::Lamps);
        self.add_set(path, Some(at));
    }
}
