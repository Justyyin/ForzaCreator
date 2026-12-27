//! Resources for a FiveM server: models, data files and scripts with the right fxmanifest.lua.

use crate::{
    app::Shared,
    gta6::code::{self, Language},
    kit::{self, ToolPage},
    studio,
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use torqsmith_formats::{gtav::fivem::{Resource, STREAMED, data_kind}, zip_write};
use std::path::{Path, PathBuf};

const SAMPLES: &[(&str, bool, &str)] = &[
    ("Spawn the car", false, "-- /mycar puts the car next to you\nRegisterCommand('mycar', function()\n    local model = GetHashKey('MODEL')\n    if not IsModelInCdimage(model) then\n        print('The model MODEL is not on this server')\n        return\n    end\n    RequestModel(model)\n    while not HasModelLoaded(model) do\n        Wait(0)\n    end\n    local ped = PlayerPedId()\n    local place = GetOffsetFromEntityInWorldCoords(ped, 0.0, 4.0, 0.5)\n    local vehicle = CreateVehicle(model, place.x, place.y, place.z, GetEntityHeading(ped), true, false)\n    SetPedIntoVehicle(ped, vehicle, -1)\n    SetModelAsNoLongerNeeded(model)\nend, false)\n"),
    ("Headlight color", false, "-- /lights r g b colors the headlights\nRegisterCommand('lights', function(_, args)\n    local vehicle = GetVehiclePedIsIn(PlayerPedId(), false)\n    if vehicle ~= 0 then\n        ToggleVehicleMod(vehicle, 22, true)\n        SetVehicleXenonLightsCustomColor(vehicle, tonumber(args[1]) or 255, tonumber(args[2]) or 255, tonumber(args[3]) or 255)\n    end\nend, false)\n"),
    ("License plate", false, "-- /plate TEXT writes on the plate, 8 letters at most\nRegisterCommand('plate', function(_, args)\n    local vehicle = GetVehiclePedIsIn(PlayerPedId(), false)\n    if vehicle ~= 0 then\n        SetVehicleNumberPlateText(vehicle, string.sub(table.concat(args, ' '), 1, 8))\n    end\nend, false)\n"),
    ("Doors", false, "-- /door 0 to 5 opens and closes: four doors, hood and trunk\nRegisterCommand('door', function(_, args)\n    local vehicle = GetVehiclePedIsIn(PlayerPedId(), false)\n    local door = tonumber(args[1])\n    if vehicle ~= 0 and door then\n        if GetVehicleDoorAngleRatio(vehicle, door) > 0.0 then\n            SetVehicleDoorShut(vehicle, door, false)\n        else\n            SetVehicleDoorOpen(vehicle, door, false, false)\n        end\n    end\nend, false)\n"),
    ("Speedometer", false, "-- Shows the speed while driving\nCreateThread(function()\n    while true do\n        local vehicle = GetVehiclePedIsIn(PlayerPedId(), false)\n        if vehicle ~= 0 then\n            SetTextFont(4)\n            SetTextScale(0.0, 0.8)\n            SetTextOutline()\n            BeginTextCommandDisplayText('STRING')\n            AddTextComponentSubstringPlayerName(math.floor(GetEntitySpeed(vehicle) * 3.6) .. ' km/h')\n            EndTextCommandDisplayText(0.88, 0.9)\n            Wait(0)\n        else\n            Wait(500)\n        end\n    end\nend)\n"),
    ("Server message", true, "-- Greets everyone who joins\nAddEventHandler('playerJoining', function()\n    print(GetPlayerName(source) .. ' joined')\nend)\n"),
];

#[derive(Default)]
pub struct FiveMPage {
    resource: Resource,
    script: Option<usize>,
}

impl FiveMPage {
    fn add(&mut self, path: &Path) -> Result<(), String> {
        let name = kit::file_name(path);
        let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if kit::has_extension(path, "lua") {
            // The manifest is made new, with all files in it.
            if name != "fxmanifest.lua" && name != "__resource.lua" {
                let stem = name.trim_end_matches(".lua").to_owned();
                self.resource.scripts.retain(|s| s.0 != stem);
                self.resource.scripts.push((stem, false, String::from_utf8_lossy(&data).into_owned()));
            }
            return Ok(());
        }
        self.resource.files.retain(|f| !f.0.eq_ignore_ascii_case(&name));
        self.resource.files.push((name, data));
        if self.resource.name.is_empty() && let Some(model) = self.model() {
            self.resource.name = model.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
        }
        Ok(())
    }

    /// Name of the first car
    fn model(&self) -> Option<String> {
        let file = self.resource.files.iter().map(|f| f.0.to_lowercase()).find(|f| f.ends_with(".yft"))?;
        Some(file.trim_end_matches(".yft").trim_end_matches("_hi").to_owned())
    }

    fn add_all(&mut self, shared: &mut Shared, paths: &[PathBuf]) {
        for path in paths {
            if let Err(e) = self.add(path) {
                shared.error(e);
            }
        }
    }
}

/// Files of a folder that belong into a resource
fn collect(folder: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut folders = vec![(folder.to_owned(), 0)];
    while let Some((folder, depth)) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) && depth < 8 {
                folders.push((path, depth + 1));
            } else if STREAMED.iter().chain(&["meta", "lua", "awc", "rel", "nametable", "xml"]).any(|e| kit::has_extension(&path, e)) {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

impl ToolPage for FiveMPage {
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        let files = if path.is_dir() {
            collect(&path)
        } else {
            // What belongs to a car comes with it: textures, the finer model, data and the script of the studio
            let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
            let mut all = vec![path.clone()];
            for p in path.parent().map(|f| std::fs::read_dir(f).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>()).unwrap_or_default() {
                let name = kit::file_name(&p).to_lowercase();
                let own = [format!("{stem}.ytd"), format!("{stem}+hi.ytd"), format!("{stem}_hi.yft"), studio::v::SCRIPT.to_owned()].contains(&name);
                if kit::has_extension(&path, "yft") && p != path && (own || name.ends_with(".meta")) {
                    all.push(p);
                }
            }
            all
        };
        self.add_all(shared, &files);
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            theme::page_header(ui, "FiveM Resource", "Cars, clothes, objects, data files and scripts for your FiveM server, ready to start.", |_| {});
            self.commands(ui, shared);
            ui.add_space(6.0);
            kit::columns(ui, &[0.34, 0.66], |ui, column| if column == 0 { self.left(ui) } else { self.right(ui) });
        });
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        self.resource = Resource { name: "my-car".into(), files: ["mycar.yft", "mycar_hi.yft", "mycar.ytd", "handling.meta", "vehicles.meta"].map(|n| (n.to_owned(), vec![0])).to_vec(), scripts: vec![("spawn".into(), false, SAMPLES[0].2.replace("MODEL", "mycar"))], ..Resource::default() };
        self.script = Some(0);
    }
}

impl FiveMPage {
    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.horizontal_wrapped(|ui| {
            if kit::command(ui, icon::PLUS, "Add files", "Models, textures, data files and scripts", true) {
                let ends: Vec<&str> = STREAMED.iter().copied().chain(["meta", "lua", "awc", "rel", "nametable", "xml"]).collect();
                let files = kit::pick_many("Files for FiveM", &ends);
                self.add_all(shared, &files);
            }
            if kit::command(ui, icon::FOLDER_OPEN, "Add folder", "Everything in a folder that belongs into a resource", true)
                && let Some(folder) = rfd::FileDialog::new().pick_folder()
            {
                let files = collect(&folder);
                self.add_all(shared, &files);
            }
            let model = self.model().unwrap_or_else(|| "adder".into());
            theme::menu(ui, icon::CODE, "Add script", 28.0, |ui| {
                for (title, server, text) in SAMPLES {
                    if theme::menu_item(ui, icon::FILE_CODE, title).clicked() {
                        let scripts = &mut self.resource.scripts;
                        let name = (1..).map(|n| format!("script{n}")).find(|n| scripts.iter().all(|s| s.0 != *n)).expect("endless");
                        scripts.push((name, *server, text.replace("MODEL", &model)));
                        self.script = Some(scripts.len() - 1);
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
            match self.save(zip) {
                Ok(Some(path)) => shared.saved(&path),
                Ok(None) => {}
                Err(e) => shared.error(e),
            }
        });
    }

    fn save(&self, zip: bool) -> Result<Option<PathBuf>, String> {
        let files = self.resource.build().map_err(|e| e.to_string())?;
        if zip {
            let Some(target) = kit::pick_save(&format!("{}.zip", self.resource.name), "ZIP", "zip") else { return Ok(None) };
            let files = files.into_iter().map(|f| (format!("{}/{}", self.resource.name, f.0), f.1)).collect();
            return zip_write::create_from(&target, files).map(|()| Some(target)).map_err(|e| e.to_string());
        }
        let Some(folder) = rfd::FileDialog::new().set_title("The resources folder of your server").pick_folder() else { return Ok(None) };
        let folder = folder.join(&self.resource.name);
        if folder.exists() && !folder.join("fxmanifest.lua").is_file() {
            return Err(format!("{} is there already and is no resource.", folder.display()));
        }
        for (name, data) in files {
            let path = folder.join(name);
            std::fs::create_dir_all(path.parent().expect("has one")).map_err(|e| e.to_string())?;
            kit::write_file(&path, &data)?;
        }
        Ok(Some(folder.join("fxmanifest.lua")))
    }

    fn left(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        for (name, value) in [("Name", &mut self.resource.name), ("Author", &mut self.resource.author), ("Version", &mut self.resource.version), ("Description", &mut self.resource.description)] {
            kit::label(ui, name);
            kit::text_field(ui, value, width, "");
        }
        let mut gone = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            kit::heading(ui, "Files");
            for (i, (name, data)) in self.resource.files.iter().enumerate() {
                let end = name.rsplit('.').next().unwrap_or("").to_lowercase();
                let kind = if STREAMED.contains(&end.as_str()) { "streamed" } else { data_kind(name).unwrap_or("not known to the game, only copied") };
                ui.horizontal(|ui| {
                    if kit::command(ui, icon::X, "", "Takes it out", true) {
                        gone = Some(i);
                    }
                    kit::list_row(ui, false, name, &format!("{} KB, {kind}", data.len().div_ceil(1024)));
                });
            }
            kit::heading(ui, "Scripts");
            for (i, (name, server, _)) in self.resource.scripts.iter().enumerate() {
                if kit::list_row(ui, self.script == Some(i), name, if *server { "Server" } else { "Client" }).clicked() {
                    self.script = Some(i);
                }
            }
        });
        if let Some(i) = gone {
            self.resource.files.remove(i);
        }
    }

    fn right(&mut self, ui: &mut Ui) {
        if let Some(i) = self.script.filter(|i| *i < self.resource.scripts.len()) {
            let (name, server, text) = &mut self.resource.scripts[i];
            let mut gone = false;
            ui.horizontal(|ui| {
                kit::text_field(ui, name, 180.0, "Name");
                ui.selectable_value(server, false, "Client");
                ui.selectable_value(server, true, "Server");
                gone = kit::command(ui, icon::TRASH, "Remove", "Takes the script out", true);
            });
            code::edit(ui, &format!("fivem{i}"), text, Language::Lua);
            if gone {
                self.resource.scripts.remove(i);
                self.script = None;
            }
            return;
        }
        if self.resource.files.is_empty() {
            let rect = ui.available_rect_before_wrap();
            return theme::empty_state(ui, rect, icon::PACKAGE, "Nothing in the resource yet", "Add the files of a car, or drop its folder here.", "Put the finished folder into the resources of your server and write ensure with its name into server.cfg.");
        }
        ui.label(strong("fxmanifest.lua", 14.0));
        match self.resource.build() {
            Ok(files) => {
                ScrollArea::both().auto_shrink(false).show(ui, |ui| ui.label(RichText::new(String::from_utf8_lossy(&files[0].1)).monospace().size(12.0)));
            }
            Err(e) => {
                ui.label(RichText::new(e.to_string()).color(palette(ui).critical));
            }
        }
    }
}
