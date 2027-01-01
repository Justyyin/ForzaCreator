//! Graphics Files: the libraries for upscaling and frame generation of a game, with your own versions in their place.

use crate::{
    app::Shared,
    kit::{self, Job, ToolPage},
    store,
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use std::path::{Path, PathBuf};
use torqsmith_formats::{graphics::{self, Library}, tuner::PROFILES};

#[derive(Default)]
pub struct GraphicsPage {
    root: Option<PathBuf>,
    found: Vec<Library>,
    guards: Vec<String>,
    job: Option<Job<Found>>,
    /// Games on this computer
    games: Option<Vec<(String, PathBuf)>>,
    alone: bool,
}

type Found = (PathBuf, Vec<Library>, Vec<String>);

/// Where the copies of a game are kept: one folder for each place
fn keep(root: &Path) -> PathBuf {
    store::folder().join("Graphics").join(format!("{}-{:08x}", kit::file_name(root), torqsmith_formats::rim::decal::path_hash(&root.to_string_lossy())))
}

fn version(v: Option<[u16; 4]>) -> String {
    v.map_or("unknown version".into(), |v| format!("{}.{}.{}.{}", v[0], v[1], v[2], v[3]))
}

impl GraphicsPage {
    fn look(&mut self, ctx: &egui::Context, root: PathBuf) {
        self.job = Some(Job::start(ctx, move || {
            let (found, guards) = graphics::find(&root);
            (root, found, guards)
        }));
    }

    fn put(&mut self, ctx: &egui::Context, shared: &mut Shared, folder: &Path, files: &[(String, Vec<u8>)]) {
        let Some(root) = self.root.clone() else { return };
        match graphics::put(folder, files, &keep(&root)) {
            Ok(n) => {
                let lines: Vec<String> = files.iter().map(|f| format!("Graphics: `{}`", f.0)).collect();
                crate::journal::update(&keep(&root), &lines);
                shared.status = format!("{n} files are in the game. Put back takes them out again");
                self.look(ctx, root);
            }
            Err(e) => shared.error(e.to_string()),
        }
    }

    fn swap(&mut self, ctx: &egui::Context, shared: &mut Shared, old: &Path) {
        let Some(path) = kit::pick("Library", &["dll"]) else { return };
        let data = match std::fs::read(&path) {
            Ok(d) => d,
            Err(e) => return shared.error(format!("{}: {e}", path.display())),
        };
        let name = kit::file_name(old);
        if !graphics::is_library(&data) {
            return shared.error(format!("{} is no library for 64-bit Windows.", kit::file_name(&path)));
        }
        if !kit::file_name(&path).eq_ignore_ascii_case(&name) {
            return shared.error(format!("The game looks for {name}, but this file is {}. Choose a file with the same name.", kit::file_name(&path)));
        }
        if let Some(folder) = old.parent() {
            self.put(ctx, shared, folder, &[(name, data)]);
        }
    }

    fn package(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let Some(path) = kit::pick("Package", &["zip"]) else { return };
        let Some(folder) = rfd::FileDialog::new().set_title("Folder with the .exe of the game").set_directory(self.root.clone().unwrap_or_default()).pick_folder() else { return };
        match graphics::package(&path) {
            Ok((files, left)) => {
                self.put(ctx, shared, &folder, &files);
                if !left.is_empty() {
                    shared.error(format!("Programs in a package are never copied. Left out: {}", left.join(", ")));
                }
            }
            Err(e) => shared.error(e.to_string()),
        }
    }
}

impl ToolPage for GraphicsPage {
    fn open(&mut self, ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        if path.is_dir() {
            self.look(ctx, path);
        }
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(result) = self.job.as_ref().and_then(Job::poll) {
            self.job = None;
            match result {
                Ok((root, found, guards)) => {
                    shared.status = format!("{} libraries found", found.len());
                    (self.root, self.found, self.guards) = (Some(root), found, guards);
                }
                Err(e) => shared.error(e),
            }
        }
        let games = self.games.get_or_insert_with(|| {
            let of = |p: &torqsmith_formats::tuner::Profile| store::places(p.folders).into_iter().find(|f| f.is_dir()).map(|f| (p.name.to_owned(), f));
            PROFILES.iter().filter_map(of).collect()
        }).clone();
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            let about = self.root.as_ref().map_or("See and change the libraries a game uses for upscaling and frame generation.".to_owned(), |r| r.display().to_string());
            let idle = self.job.is_none();
            let free = idle && self.root.is_some() && (self.guards.is_empty() || self.alone);
            let changed = self.root.as_ref().is_some_and(|r| keep(r).join("record.json").exists());
            theme::page_header(ui, "Graphics Files", &about, |ui| {
                if kit::command(ui, icon::FOLDER_OPEN, "Choose a game", "The folder of the game", idle)
                    && let Some(folder) = rfd::FileDialog::new().pick_folder()
                {
                    self.look(ui.ctx(), folder);
                }
                if kit::command(ui, icon::PACKAGE, "Add a package", "Your own ZIP with filters for the picture, copied next to the .exe", free) {
                    self.package(ui.ctx(), shared);
                }
                if kit::command(ui, icon::ARROW_COUNTER_CLOCKWISE, "Put back", "Everything as it was before the first change", idle && changed)
                    && let Some(root) = self.root.clone()
                {
                    match graphics::take_out(&keep(&root), 0) {
                        Ok(n) => shared.status = format!("{n} files are as they were"),
                        Err(e) => shared.error(e.to_string()),
                    }
                    self.look(ui.ctx(), root);
                }
            });
            let secondary = palette(ui).secondary;
            kit::columns(ui, &[0.28, 0.72], |ui, column| {
                ScrollArea::vertical().id_salt(("graphics", column)).auto_shrink(false).show(ui, |ui| {
                    if column == 0 {
                        kit::heading(ui, "Games on this computer");
                        if games.is_empty() {
                            kit::label(ui, "None was found. Choose the folder yourself.");
                        }
                        for (name, path) in &games {
                            if kit::list_row(ui, self.root.as_ref() == Some(path), name, &path.display().to_string()).clicked() {
                                self.look(ui.ctx(), path.clone());
                            }
                        }
                        return;
                    }
                    if !self.guards.is_empty() {
                        theme::card(ui, 14, |ui| {
                            ui.label(strong("This game has a protection against cheats", 14.0).color(palette(ui).critical));
                            ui.label(RichText::new(format!("Found: {}. Online, a changed library can get your account locked.", self.guards.join(", "))).size(12.0).color(secondary));
                            ui.checkbox(&mut self.alone, "I only play this game offline, with the protection off");
                        });
                        ui.add_space(8.0);
                    }
                    if self.root.is_none() || self.found.is_empty() {
                        let text = if self.root.is_some() { "No library for upscaling or frame generation is in this folder." } else { "Choose a game on the left, or its folder." };
                        kit::label(ui, text);
                        return;
                    }
                    let mut swap = None;
                    for l in &self.found {
                        theme::card(ui, 14, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.set_width((ui.available_width() - 190.0).max(120.0));
                                    ui.label(strong(l.what, 14.0));
                                    let place = self.root.as_ref().and_then(|r| l.path.strip_prefix(r).ok()).unwrap_or(&l.path);
                                    ui.label(RichText::new(format!("{}  ·  {}", place.display(), l.cards)).size(12.0).color(secondary));
                                });
                                ui.label(version(l.version));
                                ui.add_enabled_ui(free, |ui| {
                                    if theme::button(ui, icon::SWAP, "Change", Kind::Standard).clicked() {
                                        swap = Some(l.path.clone());
                                    }
                                });
                            });
                        });
                        ui.add_space(6.0);
                    }
                    if let Some(path) = swap {
                        self.swap(ui.ctx(), shared, &path);
                    }
                });
            });
        });
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        let l = |name: &str, what, cards, v| Library { path: Path::new("/Games/Example").join(name), what, cards, version: Some(v) };
        self.root = Some("/Games/Example".into());
        self.found = vec![l("nvngx_dlss.dll", "Upscaling", "NVIDIA RTX", [3, 7, 20, 0]), l("nvngx_dlssg.dll", "Frame generation", "NVIDIA RTX 40 and newer", [3, 7, 10, 0]), l("libxess.dll", "Upscaling", "Intel Arc and others", [1, 3, 1, 32])];
    }
}
