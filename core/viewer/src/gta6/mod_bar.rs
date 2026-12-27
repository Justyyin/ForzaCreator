//! The line at the bottom of the editors: the mod they save into, and Save and Install.

use super::{
    engine::{Gta, Task, finished},
    mods,
};
use crate::{
    app::Shared,
    kit,
    theme::{self, Kind, palette},
};
use eframe::egui::{self, RichText, Ui};
use egui_phosphor::regular as icon;

#[derive(Default)]
pub struct ModBar {
    /// Name that is being typed
    name: Option<String>,
    task: Option<Task<String>>,
}

#[derive(PartialEq, Default)]
pub struct Pressed {
    pub save: bool,
    /// Another mod was chosen: open files have to be read again.
    pub other: bool,
}

impl ModBar {
    pub fn show(&mut self, ui: &mut Ui, shared: &mut Shared, unsaved: bool) -> Pressed {
        if let Some(result) = finished(ui.ctx(), &mut self.task) {
            match result {
                Ok(text) => shared.status = text,
                Err(e) => shared.error(e),
            }
        }
        let now = Gta::now();
        let mut pressed = Pressed { save: unsaved && kit::shortcut(ui, egui::Modifiers::COMMAND, egui::Key::S), other: false };
        ui.horizontal(|ui| {
            ui.label(RichText::new("Mod").size(12.0).color(palette(ui).secondary));
            let mut name = now.edit_mod.clone();
            egui::ComboBox::from_id_salt("gta-mod").width(190.0).selected_text(&name).show_ui(ui, |ui| {
                for project in mods::projects() {
                    ui.selectable_value(&mut name, project.clone(), project);
                }
            });
            if kit::command(ui, icon::PLUS, "New mod", "Starts an empty mod", !unsaved) {
                self.name = Some(String::new());
            }
            if name != now.edit_mod && !unsaved {
                pressed.other = choose(shared, name);
            }
            if theme::button(ui, icon::FLOPPY_DISK, "Save", if unsaved { Kind::Accent } else { Kind::Standard }).clicked() && unsaved {
                pressed.save = true;
            }
            let folder = now.mod_folder(&now.edit_mod);
            let free = self.task.is_none() && !unsaved && folder.is_dir();
            if kit::command(ui, icon::SEAL_CHECK, "Check", "Checks the mod without installing it", free) {
                let (folder, name) = (folder.clone(), now.edit_mod.clone());
                self.task = Some(Task::start(ui.ctx(), "Checking", move |run| mods::package(run, &folder, &name).map(|()| format!("{name} passes the check"))));
            }
            if kit::command(ui, icon::DOWNLOAD_SIMPLE, "Install", "Checks the mod and puts it into the mods folder", free) {
                let folder = folder.clone();
                self.task = Some(Task::start(ui.ctx(), "Installing", move |run| mods::install(run, &folder).map(|n| format!("{n} is installed"))));
            }
            if kit::command(ui, icon::FOLDER_OPEN, "", "Opens the folder of the mod", folder.is_dir()) {
                (shared.platform.open)(folder.as_os_str());
            }
            if unsaved {
                ui.label(RichText::new("Not saved yet").size(12.0).color(palette(ui).secondary));
            }
            if let Some(task) = &self.task {
                super::working(ui, task);
            }
        });
        if let Some(name) = &mut self.name {
            let good = mods::valid_name(name) && !now.mod_folder(name).exists();
            let answer = kit::dialog(ui.ctx(), "New mod", "Create", good, |ui| {
                kit::text_field(ui, name, 300.0, "Name");
                kit::label(ui, "Letters, digits, - and _ only, and no name that is taken.");
            });
            if let Some(yes) = answer {
                let name = self.name.take().expect("checked");
                if yes {
                    match std::fs::create_dir_all(now.mod_folder(&name)) {
                        Ok(()) => pressed.other = choose(shared, name),
                        Err(e) => shared.error(format!("The mod could not be created: {e}")),
                    }
                }
            }
        }
        pressed
    }
}

fn choose(shared: &mut Shared, name: String) -> bool {
    let changed = Gta::change(|g| g.edit_mod = name);
    if let Err(e) = &changed {
        shared.error(e.clone());
    }
    changed.is_ok()
}
