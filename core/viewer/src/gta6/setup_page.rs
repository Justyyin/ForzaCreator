//! Folders of GTA VI, and the list of file names.

use super::engine::{self, Gta, Task, finished};
use crate::{
    app::Shared,
    kit::{self, ToolPage},
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use std::path::PathBuf;

#[derive(Default)]
pub struct SetupPage {
    names: Option<Task<String>>,
}

impl ToolPage for SetupPage {
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        set_game(shared, path);
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(result) = finished(ui.ctx(), &mut self.names) {
            match result {
                Ok(text) => shared.status = text,
                Err(e) => shared.error(e),
            }
        }
        egui::Frame::new().inner_margin(20).show(ui, |ui| {
            theme::page_header(ui, "GTA 6 Setup", "Where your own copy of GTA VI, its mods and your projects are.", |_| {});
            ScrollArea::vertical().show(ui, |ui| self.content(ui, shared));
        });
    }
}

fn set_game(shared: &mut Shared, path: PathBuf) {
    // The program or an archive of the game may be chosen too.
    let folder = if path.is_file() { path.parent().map(PathBuf::from).unwrap_or(path) } else { path };
    change(shared, |g| g.game = folder.to_string_lossy().into_owned());
}

fn change(shared: &mut Shared, edit: impl FnOnce(&mut Gta)) {
    if let Err(e) = Gta::change(edit) {
        shared.error(e);
    }
}

/// Path with a button. True when a new folder was chosen.
fn folder_row(ui: &mut Ui, title: &str, hint: &str, path: &str, problem: Option<&str>) -> Option<PathBuf> {
    let mut chosen = None;
    kit::panel(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - 130.0).max(200.0));
                ui.label(strong(title, 14.0));
                ui.label(RichText::new(hint).size(12.0).color(palette(ui).secondary));
                ui.label(RichText::new(if path.is_empty() { "Not chosen" } else { path }).size(13.0));
                if let Some(problem) = problem.filter(|_| !path.is_empty()) {
                    ui.label(RichText::new(format!("{} {problem}", icon::WARNING)).size(12.0).color(palette(ui).secondary));
                }
            });
            if theme::button(ui, icon::FOLDER_OPEN, "Choose", Kind::Standard).clicked() {
                chosen = rfd::FileDialog::new().set_title(title).pick_folder();
            }
        });
    });
    ui.add_space(8.0);
    chosen
}

impl SetupPage {
    fn content(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let now = Gta::now();
        let problem = now.problem();
        if let Some(path) = folder_row(ui, "Game folder", "Holds game_scarlett_master.exe and the .rpf archives. It is only read, never changed.", &now.game, problem.as_deref()) {
            set_game(shared, path);
        }
        let hint = "The folder named mods of the program you start the game with, such as Darner, VIctory or VODKA. Rebuilt archives go into its folder rpf.";
        if let Some(path) = folder_row(ui, "Mods folder", hint, &now.mods, now.mods_problem().as_deref()) {
            change(shared, |g| g.mods = path.to_string_lossy().into_owned());
        }
        if !now.mods.is_empty() {
            self.loader(ui, shared, &now);
        }
        if let Some(path) = folder_row(ui, "Mod projects folder", "Your own mods, one folder each. Keep this one.", &now.projects, None) {
            change(shared, |g| g.projects = path.to_string_lossy().into_owned());
        }
        if let Some(path) = folder_row(ui, "Work folder", "Converted models and previews. It can be deleted at any time and fills again.", &now.work, None) {
            change(shared, |g| g.work = path.to_string_lossy().into_owned());
        }
        kit::panel(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(strong("File names", 14.0));
            let hint = "The archives hold numbers instead of names. A list with most names comes with the app. After an update of the game this reads your copy for new ones; it takes 15 to 20 minutes and needs much memory.";
            ui.label(RichText::new(hint).size(12.0).color(palette(ui).secondary));
            ui.add_space(4.0);
            match &self.names {
                Some(task) => super::working(ui, task),
                None => {
                    if kit::command(ui, icon::ARROWS_CLOCKWISE, "Update name list", "Reads the names from the game", problem.is_none()) {
                        self.names = Some(Task::start(ui.ctx(), "Reading names from the game", move |run| {
                            let said = run.archives(&["names", "build", &now.game])?;
                            if said.ok { Ok("The list of file names is up to date".into()) } else { Err(engine::last_lines(&said.all())) }
                        }));
                    }
                }
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new("The keys of the archives are read from the program of your own copy of the game while the app runs. Torqsmith contains no keys and no files of the game.").size(12.0).color(palette(ui).secondary));
    }

    fn loader(&mut self, ui: &mut Ui, shared: &mut Shared, now: &Gta) {
        kit::panel(ui, |ui| {
            ui.set_width(ui.available_width());
            let there = now.loader_installed();
            ui.label(strong(if there { "Mod loader found" } else { "Mod loader missing" }, 14.0));
            let hint = "The game refuses changed archives without the mod loader vicerpf_mods.dll of Vice City Studio. It is a Windows file and does not come with this app: choose it from your installation of Vice City Studio.";
            ui.label(RichText::new(hint).size(12.0).color(palette(ui).secondary));
            ui.add_space(4.0);
            let text = if there { "Replace mod loader" } else { "Choose vicerpf_mods.dll" };
            if theme::button(ui, icon::DOWNLOAD_SIMPLE, text, Kind::Standard).clicked()
                && let Some(file) = kit::pick("Mod loader", &["dll"])
            {
                match copy_loader(&file, now) {
                    Ok(path) => shared.saved(&path),
                    Err(e) => shared.error(e),
                }
            }
        });
        ui.add_space(8.0);
    }
}

fn copy_loader(file: &std::path::Path, now: &Gta) -> Result<PathBuf, String> {
    if let Some(problem) = now.mods_problem() {
        return Err(problem);
    }
    if !file.file_name().is_some_and(|n| n.eq_ignore_ascii_case(engine::LOADER)) {
        return Err(format!("Choose the file {}. Other libraries are not installed.", engine::LOADER));
    }
    let target = std::path::Path::new(&now.mods).join(engine::LOADER);
    kit::write_file(&target, &std::fs::read(file).map_err(|e| e.to_string())?)?;
    Ok(target)
}
