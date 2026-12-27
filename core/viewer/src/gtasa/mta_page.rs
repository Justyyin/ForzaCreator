//! Resources for MTA San Andreas: models, handling, colors, lights and scripts in one folder or ZIP.

use crate::{
    app::Shared,
    gta6::code::{self, Language},
    kit::{self, ToolPage},
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use torqsmith_formats::{
    gtasa::{data::{self, Text}, mta::{self, Model, Resource}},
    zip_write,
};
use std::path::{Path, PathBuf};

const SAMPLES: &[(&str, bool, &str)] = &[
    ("Give yourself the car", true, "-- /car gives you the vehicle of this resource\naddCommandHandler(\"car\", function(player)\n    local x, y, z = getElementPosition(player)\n    local _, _, turn = getElementRotation(player)\n    local vehicle = createVehicle(MODEL, x + 3, y, z + 0.5, 0, 0, turn)\n    if vehicle then\n        warpPedIntoVehicle(player, vehicle)\n    end\nend)\n"),
    ("Colors and headlights", true, "-- /paint r g b colors the body, /lights r g b the headlights\nlocal function numbers(...)\n    local out = {}\n    for i, value in ipairs({...}) do\n        out[i] = math.max(0, math.min(255, tonumber(value) or 0))\n    end\n    return out[1] or 255, out[2] or 255, out[3] or 255\nend\n\naddCommandHandler(\"paint\", function(player, _, ...)\n    local vehicle = getPedOccupiedVehicle(player)\n    if vehicle then\n        setVehicleColor(vehicle, numbers(...))\n    end\nend)\n\naddCommandHandler(\"lights\", function(player, _, ...)\n    local vehicle = getPedOccupiedVehicle(player)\n    if vehicle then\n        setVehicleHeadLightColor(vehicle, numbers(...))\n        setVehicleOverrideLights(vehicle, 2)\n    end\nend)\n"),
    ("License plate", true, "-- /plate TEXT writes on the plate, 8 letters at most\naddCommandHandler(\"plate\", function(player, _, ...)\n    local vehicle = getPedOccupiedVehicle(player)\n    if vehicle then\n        setVehiclePlateText(vehicle, table.concat({...}, \" \"):sub(1, 8))\n    end\nend)\n"),
    ("Doors, hood and trunk", true, "-- /door 0 to 5 opens and closes: hood, trunk, and the four doors\naddCommandHandler(\"door\", function(player, _, door)\n    local vehicle = getPedOccupiedVehicle(player)\n    door = tonumber(door)\n    if vehicle and door and door >= 0 and door <= 5 then\n        local open = getVehicleDoorOpenRatio(vehicle, door) > 0\n        setVehicleDoorOpenRatio(vehicle, door, open and 0 or 1, 500)\n    end\nend)\n"),
    ("Speedometer", false, "-- Shows the speed while driving\nlocal width, height = guiGetScreenSize()\n\naddEventHandler(\"onClientRender\", root, function()\n    local vehicle = getPedOccupiedVehicle(localPlayer)\n    if not vehicle then\n        return\n    end\n    local x, y, z = getElementVelocity(vehicle)\n    local speed = math.floor(math.sqrt(x * x + y * y + z * z) * 180)\n    dxDrawText(speed .. \" km/h\", width - 260, height - 90, width - 30, height - 30, tocolor(255, 255, 255), 2, \"default-bold\", \"right\")\nend)\n"),
    ("Marker that repairs", true, "-- Repairs a vehicle that drives into the marker\nlocal marker = createMarker(0, 0, 2, \"cylinder\", 4, 255, 200, 0, 120)\n\naddEventHandler(\"onMarkerHit\", marker, function(element, same)\n    if same and getElementType(element) == \"vehicle\" then\n        fixVehicle(element)\n    end\nend)\n"),
];

#[derive(Clone, Default)]
struct Script {
    name: String,
    server: bool,
    text: String,
}

#[derive(Default)]
pub struct MtaPage {
    resource: Resource,
    scripts: Vec<Script>,
    chosen: usize,
    script: Option<usize>,
}

/// The resource with its scripts, ready to be written
fn files(resource: &Resource, scripts: &[Script]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut files = if resource.models.is_empty() && !scripts.is_empty() {
        if !mta::valid_name(&resource.name) {
            return Err("The name of a resource has letters, digits, - and _ only".into());
        }
        let meta = format!("<meta>\n    <info name=\"{}\" version=\"1.0.0\" type=\"script\" />\n</meta>\n", resource.name);
        vec![("meta.xml".to_owned(), meta.into_bytes())]
    } else {
        resource.files().map_err(|e| e.to_string())?
    };
    let mut lines = String::new();
    for (i, script) in scripts.iter().enumerate() {
        let path = format!("scripts/{}.lua", script.name);
        if !mta::valid_name(&script.name) || scripts[..i].iter().any(|s| s.name.eq_ignore_ascii_case(&script.name)) {
            return Err(format!("\"{}\" is taken or is no name for a script", script.name));
        }
        lines += &format!("    <script src=\"{path}\" type=\"{}\" />\n", if script.server { "server" } else { "client" });
        files.push((path, script.text.clone().into_bytes()));
    }
    let meta = String::from_utf8_lossy(&files[0].1).replace("</meta>", &format!("{lines}</meta>"));
    files[0].1 = meta.into_bytes();
    Ok(files)
}

impl ToolPage for MtaPage {
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        self.add(shared, &path);
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            theme::page_header(ui, "MTA Resource", "Models, handling and scripts for your MTA server, ready to start.", |_| {});
            self.commands(ui, shared);
            ui.add_space(6.0);
            kit::columns(ui, &[0.3, 0.7], |ui, column| if column == 0 { self.left(ui, shared) } else { self.right(ui, shared) });
        });
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        if let Some(model) = self.resource.models.first_mut() {
            model.handling = [("maxVelocity", "240.0"), ("engineAcceleration", "14.5"), ("driveType", "\"awd\""), ("brakeDeceleration", "11.0")].map(|h| (h.0.to_owned(), h.1.to_owned())).to_vec();
        }
        self.scripts.push(Script { name: "car".into(), server: true, text: SAMPLES[0].2.replace("MODEL", "411") });
    }
}

impl MtaPage {
    /// Takes a model with the files of the same name beside it.
    fn add(&mut self, shared: &mut Shared, path: &Path) {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let clean: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
        let read = |end: &str| {
            let folder = path.parent()?;
            let all = std::fs::read_dir(folder).ok()?.flatten().map(|e| e.path());
            let found = all.into_iter().find(|p| kit::has_extension(p, end) && p.file_stem().is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(&stem)))?;
            std::fs::read(found).ok()
        };
        let model = Model { file: clean, id: 411, dff: read("dff"), txd: read("txd"), col: read("col"), ..Model::default() };
        if model.dff.is_none() && model.txd.is_none() && model.col.is_none() {
            return shared.error("Choose a .dff, .txd or .col file.");
        }
        if self.resource.name.is_empty() {
            self.resource.name.clone_from(&model.file);
        }
        self.resource.models.push(model);
        (self.chosen, self.script) = (self.resource.models.len() - 1, None);
    }

    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.horizontal_wrapped(|ui| {
            if kit::command(ui, icon::PLUS, "Add model", "A .dff; the .txd and .col of the same name come with it", true) {
                for path in kit::pick_many("Models", &["dff", "txd", "col"]) {
                    self.add(shared, &path);
                }
            }
            let model = self.resource.models.first().map_or(411, |m| m.id);
            theme::menu(ui, icon::CODE, "Add script", 28.0, |ui| {
                for (title, server, text) in SAMPLES {
                    if theme::menu_item(ui, icon::FILE_CODE, title).clicked() {
                        let name = (1..).map(|n| format!("script{n}")).find(|n| self.scripts.iter().all(|s| s.name != *n)).expect("endless");
                        self.scripts.push(Script { name, server: *server, text: text.replace("MODEL", &model.to_string()) });
                        self.script = Some(self.scripts.len() - 1);
                        ui.close();
                    }
                }
            });
            let mut save = None;
            if theme::button(ui, icon::FOLDER, "Save as folder", Kind::Accent).clicked() {
                save = Some(false);
            }
            if theme::button(ui, icon::FILE_ZIP, "Save as ZIP", Kind::Standard).clicked() {
                save = Some(true);
            }
            let Some(zip) = save else { return };
            let result = files(&self.resource, &self.scripts).and_then(|files| {
                if zip {
                    let Some(target) = kit::pick_save(&format!("{}.zip", self.resource.name), "ZIP", "zip") else { return Ok(None) };
                    zip_write::create_from(&target, files).map_err(|e| e.to_string())?;
                    return Ok(Some(target));
                }
                let Some(folder) = rfd::FileDialog::new().set_title("The resources folder of your server").pick_folder() else { return Ok(None) };
                let folder = folder.join(&self.resource.name);
                if folder.exists() && !folder.join("meta.xml").is_file() {
                    return Err(format!("{} is there already and is no resource.", folder.display()));
                }
                for (name, data) in files {
                    let path = folder.join(name);
                    std::fs::create_dir_all(path.parent().expect("has one")).map_err(|e| e.to_string())?;
                    kit::write_file(&path, &data)?;
                }
                Ok(Some(folder.join("meta.xml")))
            });
            match result {
                Ok(Some(path)) => shared.saved(&path),
                Ok(None) => {}
                Err(e) => shared.error(e),
            }
        });
    }

    fn left(&mut self, ui: &mut Ui, _shared: &mut Shared) {
        let width = ui.available_width();
        for (name, value) in [("Name", &mut self.resource.name), ("Author", &mut self.resource.author), ("Version", &mut self.resource.version), ("Description", &mut self.resource.description)] {
            kit::label(ui, name);
            kit::text_field(ui, value, width, "");
        }
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            kit::heading(ui, "Models");
            for (i, model) in self.resource.models.iter().enumerate() {
                let parts: Vec<&str> = [(&model.dff, "dff"), (&model.txd, "txd"), (&model.col, "col")].iter().filter(|p| p.0.is_some()).map(|p| p.1).collect();
                if kit::list_row(ui, self.script.is_none() && self.chosen == i, &model.file, &format!("{} {}, {}", if model.new { "New, like" } else { "Replaces" }, model.id, parts.join(" + "))).clicked() {
                    (self.chosen, self.script) = (i, None);
                }
            }
            kit::heading(ui, "Scripts");
            for (i, script) in self.scripts.iter().enumerate() {
                if kit::list_row(ui, self.script == Some(i), &script.name, if script.server { "Server" } else { "Client" }).clicked() {
                    self.script = Some(i);
                }
            }
        });
    }

    fn right(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(i) = self.script.filter(|i| *i < self.scripts.len()) {
            let script = &mut self.scripts[i];
            let mut gone = false;
            ui.horizontal(|ui| {
                kit::text_field(ui, &mut script.name, 180.0, "Name");
                ui.selectable_value(&mut script.server, true, "Server");
                ui.selectable_value(&mut script.server, false, "Client");
                gone = kit::command(ui, icon::TRASH, "Remove", "Takes the script out", true);
            });
            code::edit(ui, &format!("mta{i}"), &mut script.text, Language::Lua);
            if gone {
                self.scripts.remove(i);
                self.script = None;
            }
            return;
        }
        let Some(model) = self.resource.models.get_mut(self.chosen) else {
            let rect = ui.available_rect_before_wrap();
            return theme::empty_state(ui, rect, icon::PACKAGE, "Nothing in the resource yet", "Add a model or a script.", "The resource goes into the resources folder of your server; then type start and its name in the console.");
        };
        let mut gone = false;
        ui.horizontal(|ui| {
            ui.label(strong(&model.file, 16.0));
            gone = kit::command(ui, icon::TRASH, "Remove", "Takes the model out", true);
        });
        kit::row(ui, 150.0, "Name of the files", |ui| kit::text_field(ui, &mut model.file, 200.0, ""));
        kit::row(ui, 150.0, "Model number", |ui| ui.add(egui::DragValue::new(&mut model.id).range(0..=20000)));
        let kind = mta::kind(model.id);
        ui.label(RichText::new(kind.map_or("MTA replaces no model with this number".into(), |k| format!("This is a {k}. Vehicles are 400 to 611, people 0 to 312, everything else above 320."))).size(11.0).color(palette(ui).secondary));
        ui.checkbox(&mut model.new, "A new model next to the ones of the game").on_hover_text("MTA gives it a free number when the resource starts; scripts ask for it with getModel");
        kit::heading(ui, "Handling");
        if model.new {
            model.handling.clear();
            kit::label(ui, "A new model drives like the one it is made after.");
        } else if kind == Some("vehicle") {
            ui.horizontal(|ui| {
                if kit::command(ui, icon::FOLDER_OPEN, "From handling.cfg", "Takes the values of a vehicle; choose which one below", true)
                    && let Some(path) = kit::pick("handling.cfg", &["cfg"])
                {
                    let cars = std::fs::read(&path).map(|d| data::handling(&Text::read(&d))).unwrap_or_default();
                    let own = cars.iter().find(|c| c.1[0].eq_ignore_ascii_case(&model.file)).or(cars.first());
                    match own {
                        Some(car) => {
                            model.handling = mta::handling(&car.1);
                            shared.status = format!("Values of {}", car.1[0]);
                        }
                        None => shared.error("There is no vehicle in this file."),
                    }
                }
                if kit::command(ui, icon::PLUS, "Value", "Adds one value", true) {
                    model.handling.push(("maxVelocity".into(), "200.0".into()));
                }
            });
            let mut out = None;
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                for (i, (name, value)) in model.handling.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.push_id(i, |ui| {
                            kit::text_field(ui, name, 210.0, "");
                            kit::text_field(ui, value, 170.0, "");
                            if kit::command(ui, icon::X, "", "Takes it out", true) {
                                out = Some(i);
                            }
                        });
                    });
                }
            });
            if let Some(i) = out {
                model.handling.remove(i);
            }
        } else {
            kit::label(ui, "Only vehicles have handling.");
        }
        if gone {
            self.resource.models.remove(self.chosen);
            self.chosen = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_stand_in_the_meta_file() {
        let script = |name: &str| Script { name: name.into(), server: true, text: "x".into() };
        let resource = Resource { name: "a".into(), ..Resource::default() };
        let made = files(&resource, &[script("one"), Script { server: false, ..script("two") }]).unwrap();
        let meta = String::from_utf8(made[0].1.clone()).unwrap();
        assert!(meta.contains("<script src=\"scripts/one.lua\" type=\"server\" />") && meta.contains("two.lua\" type=\"client\""));
        assert_eq!(made.len(), 3);
        assert!(files(&resource, &[script("one"), script("ONE")]).is_err() && files(&resource, &[]).is_err());
    }
}
