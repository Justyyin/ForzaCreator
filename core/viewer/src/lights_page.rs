//! Lights Editor: lights.bin and lightpresets.bin of a car.

use crate::{
    app::Shared,
    data::Page,
    kit::{self, History, Source, ToolPage, command},
    theme::{self, Kind, strong},
};
use eframe::egui::{self, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    codec::Guid,
    glam::Vec3,
    lights::{self, Attachment, FLAGS, Light, Lights, Placement, Preset, Presets},
};
use std::path::PathBuf;

struct Open<T> {
    source: Source,
    data: T,
    history: History<T>,
}

#[derive(Default)]
pub struct LightsPage {
    lights: Option<Open<Lights>>,
    presets: Option<Open<Presets>>,
    show_presets: bool,
    light: usize,
    attachment: usize,
    preset: usize,
    id_source: String,
    copied: Option<Placement>,
    message: String,
}

const HASHES: [&str; 2] = [include_str!("../assets/lights_fh5.txt"), include_str!("../assets/lights_fh6.txt")];

fn known_ids(game: usize) -> impl Iterator<Item = (u32, &'static str)> {
    HASHES[game].lines().filter_map(|l| {
        let (hash, name) = l.split_once(' ')?;
        Some((u32::from_str_radix(hash.trim_start_matches("0x"), 16).ok()?, name))
    })
}

fn preset_name(preset: &Preset, index: usize) -> String {
    preset.texture().unwrap_or_else(|| {
        if preset.id != 0 { format!("Preset 0x{:08X}", preset.id) } else { format!("Preset [{index}]") }
    })
}

impl ToolPage for LightsPage {
    fn unsaved(&self) -> Vec<kit::Unsaved> {
        let lights = self.lights.iter().flat_map(|f| kit::unsaved([(&f.source, &f.history, &(|| f.data.write().map_err(|e| e.to_string())) as _)]));
        let presets = self.presets.iter().flat_map(|f| kit::unsaved([(&f.source, &f.history, &(|| f.data.write().map_err(|e| e.to_string())) as _)]));
        lights.chain(presets).collect()
    }

    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        let sources = match kit::sources(&path, |n| n.ends_with("lights.bin") || n.ends_with("lightpresets.bin")) {
            Ok(sources) => sources,
            Err(e) => return shared.error(e),
        };
        if sources.is_empty() {
            return shared.error("Neither lights.bin nor lightpresets.bin found in archive.");
        }
        let (mut seen_lights, mut seen_presets) = (false, false);
        for source in sources {
            let data = match source.read() {
                Ok(data) => data,
                Err(e) => return shared.error(e),
            };
            let result = if data.starts_with(b"LDFB") {
                Presets::parse(&data).map(|data| {
                    if !std::mem::replace(&mut seen_presets, true) {
                        self.presets = Some(Open { source: source.clone(), history: History::new(&data), data });
                        self.preset = 0;
                    }
                })
            } else {
                Lights::parse(&data).map(|data| {
                    if !std::mem::replace(&mut seen_lights, true) {
                        self.lights = Some(Open { source: source.clone(), history: History::new(&data), data });
                        (self.light, self.attachment) = (0, 0);
                    }
                })
            };
            if let Err(e) = result {
                return shared.error(format!("{}: {e}", source.name()));
            }
        }
        self.show_presets = seen_presets && !seen_lights;
        let lights = self.lights.as_ref().map_or(0, |l| l.data.lights.len());
        let presets = self.presets.as_ref().map_or(0, |p| p.data.presets.len());
        self.message = format!("Loaded from {} - {lights} lights, {presets} presets.", kit::file_name(&path));
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            self.commands(ui, shared);
            if self.lights.is_none() && self.presets.is_none() {
                let rect = ui.available_rect_before_wrap();
                let text = "Drag & drop zip, lights.bin or lightpresets.bin files here, or use Open";
                theme::empty_state(ui, rect, icon::LIGHTBULB, "No lights file open", text, crate::pages::OPEN_HINT);
                return;
            }
            ui.horizontal(|ui| {
                for (value, title) in [(false, "Lights"), (true, "Presets")] {
                    if kit::pivot(ui, self.show_presets == value, title) {
                        self.show_presets = value;
                    }
                }
            });
            if self.show_presets {
                kit::columns(ui, &[1.0, 2.0], |ui, i| if i == 0 { self.preset_list(ui) } else { self.preset_form(ui) });
            } else {
                kit::columns(ui, &[1.0, 1.6, 1.4], |ui, i| match i {
                    0 => self.light_list(ui),
                    1 => self.light_form(ui),
                    _ => self.attachments(ui),
                });
            }
        });
    }
}

fn save<T: Clone>(file: &mut Open<T>, name: &str, choose: bool, data: Result<Vec<u8>, String>) -> Option<Result<String, String>> {
    let mut source = file.source.clone();
    if choose || source.is_new() {
        source = Source::File(kit::pick_save(name, "Binary", "bin")?);
    }
    Some(data.and_then(|d| source.write(&d)).map(|()| {
        let text = format!("Saved: {}", source.label());
        file.source = source;
        file.history.dirty = false;
        text
    }))
}

impl LightsPage {
    fn save(&mut self, shared: &mut Shared, presets: bool, choose: bool) {
        let result = if presets {
            self.presets.as_mut().and_then(|f| {
                let data = f.data.write().map_err(|e| e.to_string());
                save(f, "lightpresets.bin", choose, data)
            })
        } else {
            self.lights.as_mut().and_then(|f| {
                let data = f.data.write().map_err(|e| e.to_string());
                save(f, "lights.bin", choose, data)
            })
        };
        match result {
            Some(Ok(message)) => self.message = message,
            Some(Err(e)) => shared.error(e),
            None => {}
        }
    }

    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let keys = kit::file_keys(ui);
        let text = "Edit where the lights of a car sit (lights.bin) and how they shine (lightpresets.bin).";
        theme::page_header(ui, "Lights Editor", text, |ui| {
            if (command(ui, icon::FILE_ARROW_UP, "Open", "Open a lights.bin file, lightpresets.bin or a car ZIP", true) || keys.open)
                && let Some(path) = kit::pick("Lights", &["bin", "zip"])
            {
                shared.remember(&path, Page::Lights);
                self.open(&ui.ctx().clone(), shared, path);
            }
            let has = [self.lights.is_some(), self.presets.is_some()];
            let mut write = None;
            for (choose, title, symbol) in [(false, "Save", icon::FLOPPY_DISK), (true, "Save As", icon::FLOPPY_DISK_BACK)] {
                ui.add_enabled_ui(has[0] || has[1], |ui| {
                    ui.menu_button(egui::RichText::new(format!("{symbol}  {title}")), |ui| {
                        for (i, name) in ["lights.bin", "lightpresets.bin"].into_iter().enumerate() {
                            let label = if choose { format!("Save {name} as...") } else { format!("Save {name}") };
                            if ui.add_enabled(has[i], egui::Button::new(label)).clicked() {
                                write = Some((i == 1, choose));
                                ui.close();
                            }
                        }
                    });
                });
            }
            if keys.save || keys.save_as {
                write = Some((self.show_presets, keys.save_as));
            }
            if let Some((presets, choose)) = write {
                self.save(shared, presets, choose);
            }
            theme::separator(ui);
            // Undo works on the file that is shown.
            if self.show_presets {
                if let Some(f) = &mut self.presets {
                    f.history.buttons(ui, &mut f.data);
                }
            } else if let Some(f) = &mut self.lights {
                f.history.buttons(ui, &mut f.data);
            }
            if command(ui, icon::X, "Close", "Close", has[0] || has[1]) || keys.close {
                *self = Self::default();
            }
            let name = if self.show_presets {
                self.presets.as_ref().map(|f| f.source.label())
            } else {
                self.lights.as_ref().map(|f| f.source.label())
            };
            kit::status(ui, &name.unwrap_or_default(), &self.message);
        });
    }

    fn light_list(&mut self, ui: &mut Ui) {
        let file = self.lights.as_mut();
        let count = file.as_ref().map_or(0, |f| f.data.lights.len());
        ui.label(strong(format!("Lights ({count})"), 16.0));
        if let Some(f) = &file {
            let d = &f.data;
            let text = format!("v{} · {count} lights · {} attachments · {} LOD overrides", d.version, d.attachments.len(), d.lod_overrides.len());
            kit::label(ui, &text);
        }
        let mut add = false;
        ui.horizontal(|ui| {
            add = command(ui, icon::PLUS, "Add", "Add new light", true);
            if command(ui, icon::TRASH, "Remove", "Remove selected light", self.light < count)
                && let Some(f) = &mut self.lights
            {
                f.data.lights.remove(self.light);
                self.light = self.light.min(f.data.lights.len().saturating_sub(1));
                f.history.changed(&f.data, "");
            }
        });
        if add {
            let f = self.lights.get_or_insert_with(|| {
                let data = Lights { version: 2, ..Lights::default() };
                Open { source: Source::New("lights.bin".into()), history: History::new(&data), data }
            });
            f.data.lights.push(Light { flags: 1, ..Light::default() });
            self.light = f.data.lights.len() - 1;
            f.history.changed(&f.data, "");
        }
        let Some(f) = &self.lights else { return };
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, f.data.lights.len(), |ui, rows| {
            for i in rows {
                let light = &f.data.lights[i];
                let path = f.data.model_path(light);
                let name = forzacreator_formats::carbin::file_name(path);
                let id = format!("0x{:08X}", light.id);
                let mut flags: Vec<&str> = FLAGS.iter().filter(|x| light.flags & x.0 != 0 && !x.2.is_empty()).map(|x| x.2).collect();
                if flags.is_empty() {
                    flags.push("no flags");
                }
                let title = format!("{i}   {}", if name.is_empty() { &id } else { name });
                if kit::list_row(ui, i == self.light, &title, &format!("{id}  ·  {}", flags.join(" | "))).clicked() {
                    self.light = i;
                }
            }
        });
    }

    fn light_form(&mut self, ui: &mut Ui) {
        let Some(f) = &mut self.lights else { return };
        let version = f.data.version;
        let Some(mut light) = f.data.lights.get(self.light).cloned() else {
            ui.label("Select a light to inspect its properties");
            return;
        };
        let before = light.clone();
        let mut path = f.data.model_path(&light).to_owned();
        let mut jump = false;
        ScrollArea::vertical().id_salt("light").auto_shrink(false).show(ui, |ui| {
            const W: f32 = 130.0;
            ui.push_id(self.light, |ui| {
                ui.label(strong("Identity", 16.0));
                if self.id_source.is_empty() {
                    let known = (0..2).find(|g| known_ids(*g).any(|k| k.0 == light.id));
                    self.id_source = ["FH5", "FH6"].get(known.unwrap_or(9)).unwrap_or(&"FH4").to_string();
                }
                let options = ["FH3", "FH4", "FH5", "FH6"].map(|g| (g, g));
                kit::row(ui, W, "ID Source", |ui| theme::combo(ui, "id-source", 120.0, &mut self.id_source, &options));
                kit::row(ui, W, "Light ID", |ui| {
                    let mut id = light.id.into();
                    if kit::hex(ui, "light-id", &mut id, 8, 130.0) {
                        light.id = id as u32;
                    }
                    let Some(game) = ["FH5", "FH6"].iter().position(|g| *g == self.id_source) else { return };
                    let name = known_ids(game).find(|k| k.0 == light.id).map_or("(choose)", |k| k.1);
                    egui::ComboBox::from_id_salt("light-hash").width(ui.available_width() - 8.0).selected_text(name).show_ui(ui, |ui| {
                        for (hash, name) in known_ids(game) {
                            ui.selectable_value(&mut light.id, hash, format!("0x{hash:08X} - {name}"));
                        }
                    });
                });
                kit::row(ui, W, "Attachment Index", |ui| kit::integer(ui, &mut light.attachment, 130.0));
                kit::row(ui, W, "Model Path", |ui| {
                    let width = ui.available_width();
                    let known = (light.attachment as usize) < f.data.attachments.len();
                    ui.add_enabled_ui(known, |ui| kit::text_field(ui, &mut path, width, "e.g. /cars/mycar/headlightl_a.modelbin"))
                        .response
                        .on_hover_text("The path belongs to the attachment. All lights with this attachment index use it.");
                });
                if version >= 2 {
                    kit::row(ui, W, "Preset Name", |ui| {
                        let width = ui.available_width();
                        kit::text_field(ui, &mut light.preset, width, "(none)")
                    });
                }
                kit::row(ui, W, "Flags", |ui| {
                    let mut flags = light.flags.into();
                    if kit::hex(ui, "light-flags", &mut flags, 8, 130.0) {
                        light.flags = flags as u32;
                    }
                });
                if version >= 3 {
                    kit::row(ui, W, "V3 GUID", |ui| {
                        let width = ui.available_width();
                        let typed = kit::text_when_done(ui, "light-guid", &light.guid.to_string(), width, "00000000-0000-0000-0000-000000000000");
                        if let Some(guid) = typed.and_then(|t| Guid::parse(&t)) {
                            light.guid = guid;
                        }
                    });
                }
                kit::heading(ui, "Flags");
                egui::Grid::new("flags").num_columns(2).show(ui, |ui| {
                    for (i, (mask, name, _)) in FLAGS.iter().enumerate() {
                        kit::bit(ui, &mut light.flags, *mask, name);
                        if i % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
                kit::heading(ui, "Transform");
                ui.horizontal(|ui| {
                    if command(ui, icon::COPY, "Copy", "Copy position, rotation, damage position and damage rotation of this light", true) {
                        ui.ctx().copy_text(light.placement.to_text());
                        self.copied = Some(light.placement);
                        self.message = "Copied the transform.".into();
                    }
                    if command(ui, icon::CLIPBOARD, "Paste", "Paste the copied transform into this light", self.copied.is_some())
                        && let Some(copied) = self.copied
                    {
                        light.placement = copied;
                    }
                    let hint = "Move this light to the other side of the car: X position and damage X change sign, rotations are mirrored \
                                so the light still points outward. Copy the left light, select the right one, paste, then mirror.";
                    if command(ui, icon::FLIP_HORIZONTAL, "Mirror X", hint, true) {
                        light.placement = light.placement.mirrored();
                    }
                });
                for (title, value) in ["POSITION", "ROTATION", "DAMAGE POSITION", "DAMAGE ROTATION"].into_iter().zip(light.placement.rows()) {
                    kit::label(ui, title);
                    ui.push_id(title, |ui| {
                        ui.horizontal(|ui| {
                            let width = (ui.available_width() - 130.0) / 4.0;
                            for (name, v) in ["X", "Y", "Z", "W"].into_iter().zip(value.as_mut()) {
                                kit::label(ui, name);
                                kit::number32(ui, v, width.max(50.0));
                            }
                        })
                    });
                }
                if self.presets.is_some() {
                    ui.add_space(6.0);
                    jump = theme::button(ui, icon::ARROW_RIGHT, "Jump to Linked Preset", Kind::Standard)
                        .on_hover_text("Select the preset this light is linked to")
                        .clicked();
                }
            });
        });
        // Text copied from the Windows version or another light can be pasted too.
        if !ui.ctx().egui_wants_keyboard_input() {
            let pasted = ui.input(|i| i.events.iter().find_map(|e| if let egui::Event::Paste(t) = e { Placement::from_text(t) } else { None }));
            if let Some(placement) = pasted {
                light.placement = placement;
            }
        }
        let id = light.id;
        let mut changed = light != before;
        if changed {
            f.data.lights[self.light] = light.clone();
        }
        if let Some(a) = f.data.attachments.get_mut(before.attachment as usize)
            && a.path != path
            && light.attachment == before.attachment
        {
            a.path = path;
            changed = true;
        }
        if changed {
            f.history.changed(&f.data, &format!("light{}", self.light));
        }
        if jump && let Some(p) = &self.presets {
            let found = p.data.presets.iter().position(|x| id != 0 && p.data.version >= 2 && x.id == id).or_else(|| {
                let named = |(i, x): (usize, &Preset)| preset_name(x, i).eq_ignore_ascii_case(&light.preset);
                p.data.presets.iter().enumerate().position(named)
            });
            match found {
                Some(i) => (self.preset, self.show_presets) = (i, true),
                None => self.message = "No matching preset found for this light.".into(),
            }
        }
    }

    fn attachments(&mut self, ui: &mut Ui) {
        let Some(f) = &mut self.lights else { return };
        ui.label(strong(format!("Attachments ({})", f.data.attachments.len()), 16.0));
        let mut change = None;
        ui.horizontal(|ui| {
            if command(ui, icon::PLUS, "Add", "Add new attachment", true) {
                f.data.attachments.push(Attachment::default());
                self.attachment = f.data.attachments.len() - 1;
                change = Some(String::new());
            }
            let exists = self.attachment < f.data.attachments.len();
            let hint = "Remove selected attachment. Lights that point behind it are moved along.";
            if command(ui, icon::TRASH, "Remove", hint, exists) {
                let gone = self.attachment as u32;
                f.data.attachments.remove(self.attachment);
                f.data.lights.iter_mut().filter(|l| l.attachment > gone).for_each(|l| l.attachment -= 1);
                self.attachment = self.attachment.min(f.data.attachments.len().saturating_sub(1));
                change = Some(String::new());
            }
        });
        ScrollArea::vertical().id_salt("attachments").auto_shrink(false).show(ui, |ui| {
            for (i, a) in f.data.attachments.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        if ui.selectable_label(self.attachment == i, i.to_string()).clicked() {
                            self.attachment = i;
                        }
                        let width = ui.available_width() - 78.0;
                        if kit::text_field(ui, &mut a.path, width, "Model Path") {
                            change = Some(format!("path{i}"));
                        }
                        if kit::integer(ui, &mut a.bone, 60.0) {
                            change = Some(format!("bone{i}"));
                        }
                    });
                });
            }
        });
        if let Some(key) = change {
            f.history.changed(&f.data, &key);
        }
    }

    fn preset_list(&mut self, ui: &mut Ui) {
        let count = self.presets.as_ref().map_or(0, |f| f.data.presets.len());
        ui.label(strong(format!("Presets ({count})"), 16.0));
        ui.horizontal(|ui| {
            if command(ui, icon::PLUS, "Add", "Add new preset", true) {
                let f = self.presets.get_or_insert_with(|| {
                    let data = Presets { version: 2, ..Presets::default() };
                    Open { source: Source::New("lightpresets.bin".into()), history: History::new(&data), data }
                });
                // A copy of the selected preset is a better start than one without values.
                let new = f.data.presets.get(self.preset).cloned().unwrap_or_default();
                f.data.presets.push(Preset { id: 0, ..new });
                self.preset = f.data.presets.len() - 1;
                f.history.changed(&f.data, "");
            }
            if command(ui, icon::TRASH, "Remove", "Remove selected preset", self.preset < count)
                && let Some(f) = &mut self.presets
            {
                f.data.presets.remove(self.preset);
                self.preset = self.preset.min(f.data.presets.len().saturating_sub(1));
                f.history.changed(&f.data, "");
            }
        });
        let Some(f) = &self.presets else { return };
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, f.data.presets.len(), |ui, rows| {
            for i in rows {
                let preset = &f.data.presets[i];
                let id = if f.data.version >= 2 { format!("0x{:08X}", preset.id) } else { "V1".into() };
                let detail = format!("{} params  ·  {id}", preset.parameters.len());
                if kit::list_row(ui, i == self.preset, &format!("{i}   {}", preset_name(preset, i)), &detail).clicked() {
                    self.preset = i;
                }
            }
        });
    }

    fn preset_form(&mut self, ui: &mut Ui) {
        let Some(f) = &mut self.presets else { return };
        let version = f.data.version;
        let Some(preset) = f.data.presets.get_mut(self.preset) else {
            ui.label("Select a preset to inspect its parameters");
            return;
        };
        let mut change = None;
        ui.push_id(self.preset, |ui| {
            ui.label(strong("Preset Identity", 16.0));
            if version >= 2 {
                kit::row(ui, 110.0, "Hash / ID", |ui| {
                    let mut id = preset.id.into();
                    if kit::hex(ui, "preset-id", &mut id, 8, 140.0) {
                        preset.id = id as u32;
                        change = Some(String::new());
                    }
                });
            }
            let size: usize = 8 + preset.trailing.len() + preset.parameters.iter().map(|p| 2 + p.1.len()).sum::<usize>();
            kit::row(ui, 110.0, "Block Size", |ui| ui.label(size.to_string()));
            ui.label(strong(format!("Parameters ({})", preset.parameters.len()), 14.0));
            ScrollArea::vertical().id_salt("parameters").auto_shrink(false).show(ui, |ui| {
                for (i, (id, value)) in preset.parameters.iter_mut().enumerate() {
                    ui.push_id(i, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_sized([44.0, 28.0], egui::Label::new(egui::RichText::new(format!("0x{id:02X}")).monospace()));
                            let hint = lights::PARAMETERS.get(*id as usize).map_or("Unknown parameter", |p| p.1);
                            kit::row(ui, 230.0, &lights::parameter_name(*id), |ui| {
                                if parameter(ui, *id, value) {
                                    change = Some(format!("parameter{i}"));
                                }
                            });
                            let color = theme::palette(ui).secondary;
                            ui.add(egui::Label::new(egui::RichText::new(hint).size(12.0).color(color)).truncate());
                        });
                    });
                }
            });
        });
        if let Some(key) = change {
            f.history.changed(&f.data, &key);
        }
    }
}

/// Field for the value of a preset parameter. An empty value means the default of the game.
fn parameter(ui: &mut Ui, id: u8, data: &mut Vec<u8>) -> bool {
    use lights::Kind;
    let four = |data: &[u8]| data.get(..4).map_or([0; 4], |b| b.try_into().expect("four bytes"));
    if data.is_empty() {
        kit::label(ui, "<default>");
    }
    match lights::parameter_kind(id) {
        Kind::Bool => {
            let mut on = data.first().is_some_and(|b| *b != 0);
            let changed = theme::switch(ui, &mut on).changed();
            if changed {
                *data = vec![on.into()];
            }
            changed
        }
        Kind::Float => {
            let mut value = f32::from_le_bytes(four(data));
            let changed = kit::number32(ui, &mut value, 120.0);
            if changed {
                *data = value.to_le_bytes().to_vec();
            }
            changed
        }
        Kind::UInt32 => {
            let mut value = u32::from_le_bytes(four(data));
            let names: &[&str] = match id {
                0x01 => &["None (0)", "Spot (1)", "PointAmbient (2)", "SpotSimple (3)"],
                _ => &[],
            };
            let before = value;
            if names.is_empty() {
                kit::integer(ui, &mut value, 120.0);
            } else {
                let text = names.get(value as usize).map_or_else(|| value.to_string(), |n| (*n).to_owned());
                egui::ComboBox::from_id_salt("value").selected_text(text).show_ui(ui, |ui| {
                    for (i, name) in names.iter().enumerate() {
                        ui.selectable_value(&mut value, i as u32, *name);
                    }
                });
            }
            if value != before {
                *data = value.to_le_bytes().to_vec();
            }
            value != before
        }
        Kind::Vec3 => {
            let part = |i: usize| data.get(i * 4..).map_or(0.0, |d| f32::from_le_bytes(four(d)));
            let mut value = Vec3::new(part(0), part(1), part(2));
            let changed = kit::color(ui, &mut value);
            if changed {
                *data = value.to_array().iter().flat_map(|v| v.to_le_bytes()).collect();
            }
            changed
        }
        Kind::String => {
            let mut text = String::from_utf8_lossy(data.split(|b| *b == 0).next().unwrap_or(&[])).into_owned();
            // One byte of the 255 is the terminator.
            let changed = kit::text_field(ui, &mut text, 300.0, "Texture path") && text.len() < 255;
            if changed {
                *data = [text.as_bytes(), &[0]].concat();
            }
            changed
        }
        Kind::Raw => {
            let text: Vec<String> = data.iter().map(|b| format!("{b:02X}")).collect();
            ui.label(egui::RichText::new(text.join(" ")).monospace());
            false
        }
    }
}
