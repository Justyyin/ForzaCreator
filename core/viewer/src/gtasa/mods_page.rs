//! Mod Manager for San Andreas and MTA.

use super::mods::{self, Checked, Folders, Mod, Place};
use crate::{
    app::Shared,
    journal,
    kit::{self, Job, ToolPage},
    theme::{self, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use std::path::PathBuf;

type Files = Vec<(String, Vec<u8>)>;

enum Done {
    List(Vec<Mod>, String),
    Read(String, Files, Checked),
}

enum Ask {
    Install(String, Files, Checked),
    Remove(Mod),
}

#[derive(Default)]
pub struct ModsPage {
    folders: Option<Folders>,
    server: bool,
    rows: Vec<Mod>,
    listed: Option<Place>,
    search: String,
    job: Option<Job<Result<Done, String>>>,
    ask: Option<Ask>,
    waiting: Vec<PathBuf>,
}

impl ToolPage for ModsPage {
    fn open(&mut self, _ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        self.server = path.join("meta.xml").is_file();
        self.waiting = vec![path];
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(result) = self.job.as_ref().and_then(Job::poll) {
            self.job = None;
            match result.and_then(|r| r) {
                Ok(Done::List(rows, said)) => {
                    self.rows = rows;
                    if !said.is_empty() {
                        shared.status = said;
                    }
                }
                Ok(Done::Read(name, files, checked)) => self.ask = Some(Ask::Install(name, files, checked)),
                Err(e) => shared.error(e),
            }
        }
        if self.job.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
        }
        egui::Frame::new().inner_margin(16).show(ui, |ui| self.page(ui, shared));
        self.question(ui.ctx(), shared);
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        let game = PathBuf::from("/Games/GTA San Andreas");
        self.folders = Some(Folders { game: game.to_string_lossy().into_owned(), server: String::new() });
        self.listed = Some(Place::Game(game));
        let row = |name: &str, on: bool, files: usize, shared: &[&str]| Mod { name: name.into(), on, files: vec!["a".into(); files], shared: shared.iter().map(|s| (*s).to_owned()).collect(), folder: PathBuf::new() };
        self.rows = vec![row("Better Roads", true, 48, &[]), row("Porsche 911 Turbo S", true, 11, &["infernus.dff: Night Racer wins"]), row("Night Racer", true, 2, &["infernus.dff: Night Racer wins"]), row("Beach Skins", false, 24, &[])];
    }
}

impl ModsPage {
    fn place(&self) -> Option<Place> {
        let f = self.folders.as_ref()?;
        let text = if self.server { &f.server } else { &f.game };
        (!text.is_empty()).then(|| if self.server { Place::Server(text.into()) } else { Place::Game(text.into()) })
    }

    /// Does something with the mods and reads the list again.
    fn work(&mut self, ctx: &egui::Context, place: Place, work: impl FnOnce(&Place) -> Result<String, String> + Send + 'static) {
        self.listed = Some(place.clone());
        self.job = Some(Job::start(ctx, move || {
            let said = work(&place)?;
            Ok(Done::List(mods::list(&place)?, said))
        }));
    }

    fn read(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        let server = self.server;
        self.job = Some(Job::start(ctx, move || {
            let first = paths.first().ok_or("No file was chosen")?;
            let stem = if first.is_dir() { kit::file_name(first) } else { first.file_stem().unwrap_or_default().to_string_lossy().into_owned() };
            let good = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c) || !server && " .()+".contains(c);
            let name: String = stem.chars().map(|c| if good(c) { c } else { '_' }).take(60).collect();
            let files = mods::read(&paths)?;
            let checked = mods::check(&files, server);
            Ok(Done::Read(name.trim_matches(['.', '_', ' ']).to_owned(), files, checked))
        }));
    }

    fn page(&mut self, ui: &mut Ui, shared: &mut Shared) {
        theme::page_header(ui, "Mod Manager", "Check, install, order, switch off and remove mods of San Andreas and MTA.", |_| {});
        self.folders.get_or_insert_with(Folders::load);
        ui.horizontal(|ui| {
            for (server, name) in [(false, "San Andreas"), (true, "MTA server")] {
                if kit::pivot(ui, self.server == server, name) && self.job.is_none() {
                    self.server = server;
                    self.rows.clear();
                }
            }
        });
        let place = self.place();
        let free = self.job.is_none();
        let mut folder = None;
        ui.horizontal_wrapped(|ui| {
            if kit::command(ui, icon::FOLDER_OPEN, "Folder", if self.server { "The folder resources of your server: server/mods/deathmatch/resources" } else { "The folder of the game, with gta_sa.exe" }, free) {
                folder = rfd::FileDialog::new().pick_folder();
            }
            let ready = free && place.is_some();
            if kit::command(ui, icon::PLUS, "Install files", "A .zip, or the files of a mod together", ready) {
                let ends: &[&str] = if self.server { &["zip"] } else { &["zip", "dff", "txd", "col", "ifp", "cfg", "ide", "dat", "img", "lua", "wav"] };
                let files = kit::pick_many("Mods", ends);
                if !files.is_empty() {
                    self.read(ui.ctx(), files);
                }
            }
            if kit::command(ui, icon::FOLDER_PLUS, "Install folder", "An unpacked mod", ready)
                && let Some(folder) = rfd::FileDialog::new().pick_folder()
            {
                self.read(ui.ctx(), vec![folder]);
            }
            if kit::command(ui, icon::ARROWS_CLOCKWISE, "Refresh", "Reads the list again", ready) {
                self.listed = None;
            }
            if kit::command(ui, icon::TRASH, "Removed mods", "Mods that were taken out are kept here", mods::removed().is_dir()) {
                (shared.platform.open)(mods::removed().as_os_str());
            }
        });
        if let Some(path) = folder {
            let text = path.to_string_lossy().into_owned();
            let problem = if self.server { (!path.parent().is_some_and(|p| p.join("mtaserver.conf").is_file())).then(|| "This is not the folder resources of a server: mtaserver.conf is not next to it".to_owned()) } else { mods::game_problem(&text) };
            let f = self.folders.get_or_insert_default();
            match problem {
                Some(problem) => shared.error(problem),
                None => {
                    if self.server { f.server = text } else { f.game = text }
                    if let Err(e) = f.save() {
                        shared.error(e);
                    }
                }
            }
        }
        let place = self.place();
        let secondary = palette(ui).secondary;
        match &place {
            None => {
                let rect = ui.available_rect_before_wrap();
                let (what, hint) = if self.server { ("Choose the folder resources of your server.", "Resources are copied into it and switched on in mtaserver.conf.") } else { ("Choose the folder of San Andreas.", "Mods go into the folder modloader. The files of the game stay as they are.") };
                return theme::empty_state(ui, rect, icon::PACKAGE, "No folder chosen", what, hint);
            }
            Some(Place::Game(game)) => {
                let text = if mods::has_loader(game) { format!("{}", game.display()) } else { format!("{}   ·   The mod loader is missing (modloader.asi). Without it the game does not read the folder modloader.", game.display()) };
                ui.label(RichText::new(text).size(12.0).color(secondary));
            }
            Some(Place::Server(f)) => {
                ui.label(RichText::new(format!("{}   ·   Changes count after the server has started again, or after refresh in its console.", f.display())).size(12.0).color(secondary));
            }
        }
        if free && self.listed != place && let Some(place) = place.clone() {
            self.work(ui.ctx(), place, |_| Ok(String::new()));
        } else if free && !self.waiting.is_empty() {
            let paths = std::mem::take(&mut self.waiting);
            self.read(ui.ctx(), paths);
        }
        if !free {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(16.0));
                ui.label(RichText::new("Working").size(12.0).color(secondary));
            });
        }
        ui.add_space(6.0);
        self.list(ui, shared, free);
    }

    fn list(&mut self, ui: &mut Ui, shared: &mut Shared, free: bool) {
        let Some(place) = self.place() else { return };
        kit::search_field(ui, &mut self.search, "Search mods");
        if self.rows.is_empty() && free {
            ui.label(RichText::new("No mods are installed.").color(palette(ui).secondary));
        }
        let words = self.search.trim().to_lowercase();
        let (mut moved, mut switched, mut out) = (None, None, None);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let last = self.rows.len().saturating_sub(1);
            for (i, row) in self.rows.iter().enumerate().filter(|r| r.1.name.to_lowercase().contains(&words)) {
                ui.horizontal(|ui| {
                    let mut on = row.on;
                    if ui.add_enabled(free, egui::Checkbox::without_text(&mut on)).on_hover_text(if row.on { "On" } else { "Off" }).changed() {
                        switched = Some((row.name.clone(), on));
                    }
                    ui.label(strong(format!("{}", i + 1), 14.0));
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 290.0).max(120.0));
                        ui.label(strong(&row.name, 14.0));
                        ui.label(RichText::new(format!("{} files{}", row.files.len(), if row.on { "" } else { "  ·  off" })).size(11.0).color(palette(ui).secondary)).on_hover_text(row.files.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
                        if !row.shared.is_empty() {
                            ui.label(RichText::new(if let [_] = row.shared[..] { "A file is in another mod too".to_owned() } else { format!("{} files are in other mods too", row.shared.len()) }).size(11.0).color(palette(ui).critical)).on_hover_text(row.shared.iter().take(14).cloned().collect::<Vec<_>>().join("\n"));
                        }
                    });
                    if kit::command(ui, icon::ARROW_UP, "", "Earlier: others win over it", free && i > 0) {
                        moved = Some((row.name.clone(), false));
                    }
                    if kit::command(ui, icon::ARROW_DOWN, "", "Later: it wins over others", free && i < last) {
                        moved = Some((row.name.clone(), true));
                    }
                    if kit::command(ui, icon::FOLDER_OPEN, "", "Opens its folder", true) {
                        (shared.platform.open)(row.folder.as_os_str());
                    }
                    if kit::command(ui, icon::TRASH, "Remove", "Takes it out and keeps a copy", free) {
                        out = Some(row.clone());
                    }
                });
                ui.separator();
            }
        });
        if let Some(row) = out {
            self.ask = Some(Ask::Remove(row));
        }
        if let Some((name, on)) = switched {
            self.work(ui.ctx(), place, move |p| mods::set_on(p, &name, on).map(|()| format!("{name} is {}", if on { "on" } else { "off" })));
        } else if let Some((name, later)) = moved {
            self.work(ui.ctx(), place, move |p| mods::shift(p, &name, later).map(|()| format!("The order of {name} is changed")));
        }
    }

    fn question(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let Some(ask) = &mut self.ask else { return };
        let taken = |name: &str| self.rows.iter().any(|r| r.name.eq_ignore_ascii_case(name));
        let answer = match ask {
            Ask::Install(name, files, checked) => kit::dialog(ctx, "Install this mod?", "Install", checked.errors.is_empty() && mods::valid_name(name), |ui| {
                kit::text_field(ui, name, 320.0, "Name of the mod");
                ui.label(format!("{} files", files.len()));
                for line in checked.errors.iter().take(8) {
                    ui.label(RichText::new(format!("{} {line}", icon::X_CIRCLE)).color(palette(ui).critical));
                }
                for line in checked.warnings.iter().take(8) {
                    ui.label(format!("{} {line}", icon::WARNING));
                }
                if !checked.warnings.is_empty() {
                    ui.label("Only install what you trust.");
                }
                if taken(name) {
                    ui.label("A mod of this name is installed. It is moved to the removed mods.");
                }
            }),
            Ask::Remove(row) => kit::dialog(ctx, "Remove this mod?", "Remove", true, |ui| {
                ui.label(format!("{} is moved to the folder of removed mods. Nothing is deleted.", row.name));
            }),
        };
        let Some(yes) = answer else { return };
        let (ask, place) = (self.ask.take().expect("checked"), self.place());
        let Some(place) = place.filter(|_| yes) else { return };
        match ask {
            Ask::Install(name, files, checked) => self.work(ctx, place, move |p| {
                let folder = mods::install(p, &name, &files)?;
                if matches!(p, Place::Server(_)) {
                    mods::set_on(p, &name, true)?;
                }
                let notes: Vec<_> = checked.warnings.iter().map(|w| journal::Entry::new(false, w, "", "The Mod Manager found it before installing", "Install such files only from people you trust.")).collect();
                let note = folder.join("mod");
                journal::update(&note, &[format!("- Installed {} files with the Mod Manager", files.len())]);
                journal::errors(&note, &notes, false);
                Ok(format!("{name} is installed"))
            }),
            Ask::Remove(row) => self.work(ctx, place, move |p| mods::remove(p, &row).map(|to| format!("{} is out. A copy is in {}", row.name, to.display()))),
        }
        shared.status = "Working on the mods".into();
    }
}
