//! Mod Manager: what is installed, in which order, and what goes in or out.

use super::{
    engine::{Gta, Runner, Task, finished, last_lines},
    mods,
};
use crate::{
    app::Shared,
    kit::{self, ToolPage},
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Default)]
struct Installed {
    name: String,
    detail: String,
    /// Files other mods change too, and what comes of each
    shared: Vec<String>,
    /// Its folder among the projects
    folder: Option<PathBuf>,
}

fn count(value: &Value, word: &str) -> Option<String> {
    let n = value.as_u64().or_else(|| value.as_array().map(|a| a.len() as u64))?;
    Some(format!("{n} {word}"))
}

/// The answer of `mod list` as rows; mods of scripts alone follow.
fn read(lines: &[Value], scripts: Vec<(String, usize)>) -> Vec<Installed> {
    let mut rows: Vec<Installed> = Vec::new();
    for line in lines {
        let Some(name) = line["name"].as_str() else { continue };
        let own = scripts.iter().find(|s| s.0 == name).map(|s| format!("{} scripts", s.1));
        let version = line["version"].as_str().map(|v| format!("v{v}"));
        let build = line["build"].as_str().map(|b| format!("for {b}"));
        let detail: Vec<String> = [version, count(&line["files"], "files"), count(&line["archives"], "archives"), own, build].into_iter().flatten().collect();
        let shared = lines.iter().filter(|l| l["mods"].as_array().is_some_and(|m| m.iter().any(|m| m == name)) && l["conflict"].is_string());
        let shared = shared.map(|l| format!("{}: {}", l["conflict"].as_str().unwrap_or(""), l["outcome"].as_str().unwrap_or("the last one wins"))).collect();
        rows.push(Installed { name: name.into(), detail: detail.join("  ·  "), shared, folder: None });
    }
    for (name, n) in scripts {
        if rows.iter().all(|r| r.name != name) {
            rows.push(Installed { name, detail: format!("{n} scripts"), ..Installed::default() });
        }
    }
    rows
}

fn installed(run: &Runner) -> Result<Vec<Installed>, String> {
    let now = Gta::now();
    let said = run.archives(&["--json", "mod", "list", "--game", &now.game, "--mods", &now.mods])?;
    let lines = said.lines();
    if !said.ok && lines.is_empty() {
        return Err(last_lines(&said.all()));
    }
    let folder = Path::new(&now.mods).join("vcs");
    let scripts = std::fs::read_dir(folder).into_iter().flatten().flatten().filter(|e| e.path().is_dir());
    let scripts = scripts.map(|e| (e.file_name().to_string_lossy().into_owned(), super::engine::files_in(&e.path().join("scripts")).len())).filter(|s| s.1 > 0).collect();
    let mut rows = read(&lines, scripts);
    let projects = mods::projects();
    for row in &mut rows {
        let found = projects.iter().map(|p| now.mod_folder(p)).find(|f| mods::name_of(f).eq_ignore_ascii_case(&row.name));
        row.folder = found;
    }
    Ok(rows)
}

enum Ask {
    Install(PathBuf, Vec<String>),
    Uninstall(String),
}

#[derive(Default)]
pub struct ModsPage {
    rows: Vec<Installed>,
    /// The mods folder the list is of
    listed: Option<String>,
    log: Vec<String>,
    task: Option<Task<(Vec<Installed>, String)>>,
    ask: Option<Ask>,
}

impl ToolPage for ModsPage {
    fn open(&mut self, _ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        if path.is_dir() {
            self.ask = Some(Ask::Install(path.clone(), mods::warnings(&path)));
        }
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(task) = &self.task {
            self.log.extend(task.news());
        }
        if let Some(result) = finished(ui.ctx(), &mut self.task) {
            match result {
                Ok((rows, said)) => {
                    self.rows = rows;
                    if !said.is_empty() {
                        self.log.push(said.clone());
                        shared.status = said;
                    }
                }
                Err(e) => {
                    self.log.push(e.clone());
                    shared.error(e);
                }
            }
        }
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            if !super::ready(ui, shared) {
                return;
            }
            self.page(ui, shared);
        });
        self.question(ui.ctx());
    }
}

impl ModsPage {
    /// Does something with the installed mods and reads the list again.
    fn work(&mut self, ctx: &egui::Context, said: &str, work: impl FnOnce(&Runner) -> Result<String, String> + Send + 'static) {
        self.task = Some(Task::start(ctx, said, move |run| {
            let text = work(run)?;
            Ok((installed(run)?, text))
        }));
    }

    fn page(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let now = Gta::now();
        let problem = now.mods_problem();
        theme::page_header(ui, "Mod Manager", "Installed mods. When two change the same thing, the later one wins.", |_| {});
        if self.task.is_none() && problem.is_none() && self.listed.as_ref() != Some(&now.mods) {
            self.listed = Some(now.mods.clone());
            self.work(ui.ctx(), "Reading the installed mods", |_| Ok(String::new()));
        }
        let text = match &problem {
            Some(problem) => problem.clone(),
            None if now.loader_installed() => format!("Mods folder: {}", now.mods),
            None => "The mod loader is missing. Without it the game does not start with changed archives. See the GTA 6 Setup.".into(),
        };
        ui.label(RichText::new(text).size(12.0).color(palette(ui).secondary));
        let free = self.task.is_none() && problem.is_none();
        ui.horizontal_wrapped(|ui| {
            if kit::command(ui, icon::PLUS, "Install mod folder", "Checks a mod and installs it", free)
                && let Some(folder) = rfd::FileDialog::new().set_directory(&now.projects).pick_folder()
            {
                self.ask = Some(Ask::Install(folder.clone(), mods::warnings(&folder)));
            }
            if kit::command(ui, icon::HAMMER, "Redeploy", "Builds all mods again, needed after an update of the game", free) {
                let now = now.clone();
                self.work(ui.ctx(), "Building every installed mod again", move |run| {
                    let said = run.archives(&["mod", "redeploy", &now.game, "--mods", &now.mods])?;
                    if said.ok { Ok("All mods were built again".into()) } else { Err(last_lines(&said.all())) }
                });
            }
            if kit::command(ui, icon::LIST_MAGNIFYING_GLASS, "Last run", "Which changes the game read when it ran last", free) {
                let now = now.clone();
                self.work(ui.ctx(), "Reading the log of the loader", move |run| {
                    let said = run.archives(&["mod", "reads", &now.game, "--mods", &now.mods])?;
                    let text = said.all();
                    Ok(if text.is_empty() { "The game has read no mod yet".into() } else { text })
                });
            }
            if kit::command(ui, icon::ARROWS_CLOCKWISE, "Refresh", "Reads the list again", free) {
                self.listed = None;
            }
            if kit::command(ui, icon::FOLDER_OPEN, "Projects", "Opens the folder with your mods", Path::new(&now.projects).is_dir()) {
                (shared.platform.open)(now.projects.as_ref());
            }
        });
        if let Some(task) = &self.task {
            super::working(ui, task);
        }
        ui.add_space(6.0);
        kit::columns(ui, &[0.62, 0.38], |ui, column| if column == 0 { self.list(ui, free) } else { self.output(ui) });
    }

    fn list(&mut self, ui: &mut Ui, free: bool) {
        if self.rows.is_empty() && self.task.is_none() {
            ui.label(RichText::new("No mods are installed.").color(palette(ui).secondary));
        }
        let (mut moved, mut out) = (None, None);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let last = self.rows.len().saturating_sub(1);
            for (i, row) in self.rows.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(strong(format!("{}", i + 1), 14.0));
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 210.0).max(120.0));
                        ui.label(strong(&row.name, 14.0));
                        ui.label(RichText::new(&row.detail).size(11.0).color(palette(ui).secondary));
                        if !row.shared.is_empty() {
                            let text = format!("{} files are changed by other mods too", row.shared.len());
                            ui.label(RichText::new(text).size(11.0).color(palette(ui).secondary)).on_hover_text(row.shared.iter().take(14).cloned().collect::<Vec<_>>().join("\n"));
                        }
                    });
                    if kit::command(ui, icon::ARROW_UP, "", "Earlier: others win over it", free && i > 0) {
                        moved = Some((row.name.clone(), i));
                    }
                    if kit::command(ui, icon::ARROW_DOWN, "", "Later: it wins over others", free && i < last) {
                        moved = Some((row.name.clone(), i + 2));
                    }
                    if kit::command(ui, icon::TRASH, "Uninstall", "Its project folder stays", free) {
                        out = Some(row.name.clone());
                    }
                });
                theme::separator(ui);
            }
        });
        if let Some(name) = out {
            self.ask = Some(Ask::Uninstall(name));
        }
        if let Some((name, place)) = moved {
            let now = Gta::now();
            self.work(ui.ctx(), "Changing the order", move |run| {
                let said = run.archives(&["mod", "order", &now.game, &name, &place.to_string(), "--mods", &now.mods])?;
                if said.ok { Ok(format!("{name} is number {place} now")) } else { Err(last_lines(&said.all())) }
            });
        }
    }

    fn output(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(strong("Output", 14.0));
            if theme::button(ui, icon::ERASER, "Clear", Kind::Ghost).clicked() {
                self.log.clear();
            }
        });
        ScrollArea::both().auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
            for line in self.log.iter().rev().take(400).rev() {
                ui.label(RichText::new(line).size(11.0).monospace());
            }
        });
    }

    fn question(&mut self, ctx: &egui::Context) {
        let Some(ask) = &self.ask else { return };
        let answer = match ask {
            Ask::Install(folder, warnings) => kit::dialog(ctx, "Install this mod?", "Install", true, |ui| {
                ui.label(format!("{}", folder.display()));
                for warning in warnings {
                    ui.label(format!("{} {warning}", icon::WARNING));
                }
                if !warnings.is_empty() {
                    ui.label("Only install what you trust.");
                }
                ui.label("Close the game first. When something fails, everything stays as it was.");
            }),
            Ask::Uninstall(name) => kit::dialog(ctx, "Uninstall this mod?", "Uninstall", true, |ui| {
                ui.label(format!("{name} is taken out and the archives of the other mods are built again. Its project folder stays."));
                ui.label("If the mod adds a car and one of your saves has it parked, move it out in the game first.");
            }),
        };
        let Some(yes) = answer else { return };
        let ask = self.ask.take().expect("checked");
        if !yes {
            return;
        }
        let now = Gta::now();
        match ask {
            Ask::Install(folder, _) => self.work(ctx, "Installing", move |run| mods::install(run, &folder).map(|n| format!("{n} is installed"))),
            Ask::Uninstall(name) => self.work(ctx, "Uninstalling", move |run| {
                let listed = run.archives(&["--json", "mod", "list", "--game", &now.game, "--mods", &now.mods])?;
                if listed.lines().iter().any(|l| l["name"] == *name) {
                    let said = run.archives(&["mod", "uninstall", &now.game, &name, "--mods", &now.mods])?;
                    if !said.ok {
                        return Err(last_lines(&said.all()));
                    }
                }
                let scripts = Path::new(&now.mods).join("vcs").join(&name);
                if mods::valid_name(&name) && scripts.is_dir() {
                    std::fs::remove_dir_all(scripts).map_err(|e| format!("The scripts of {name} could not be removed: {e}"))?;
                }
                Ok(format!("{name} was removed"))
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_names_shared_files_and_mods_of_scripts() {
        let lines = [
            serde_json::json!({"name": "a", "version": "1.0", "files": 3, "archives": ["x.rpf"]}),
            serde_json::json!({"name": "b", "files": 1}),
            serde_json::json!({"conflict": "x.rpf/a.zmt", "mods": ["a", "b"], "outcome": "b wins"}),
        ];
        let rows = read(&lines, vec![("a".into(), 2), ("c".into(), 1)]);
        assert_eq!(rows[0].detail, "v1.0  ·  3 files  ·  1 archives  ·  2 scripts");
        assert_eq!(rows[0].shared, ["x.rpf/a.zmt: b wins"]);
        assert_eq!((rows.len(), rows[2].name.as_str()), (3, "c"));
    }
}
