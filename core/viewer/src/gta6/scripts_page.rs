//! Scripts: small Lua programs of a mod that run in the game.

use super::{
    code::{self, Language},
    engine::{Gta, files_in},
    mod_bar::ModBar,
    mods,
    samples::{PARTS, SAMPLES},
};
use crate::{
    app::Shared,
    kit::{self, ToolPage},
    theme::{self, palette},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct ScriptsPage {
    /// Mod whose scripts are listed
    listed: Option<String>,
    scripts: Vec<String>,
    open: Option<String>,
    text: String,
    changed: bool,
    bar: ModBar,
    rename: Option<String>,
    delete: bool,
    log: Option<String>,
}

fn folder() -> PathBuf {
    let now = Gta::now();
    mods::scripts_folder(&now.mod_folder(&now.edit_mod))
}

/// A name no other script has
fn free_name(folder: &Path, wanted: &str) -> String {
    let stem = wanted.trim_end_matches(".lua");
    (1..).map(|n| if n == 1 { format!("{stem}.lua") } else { format!("{stem}-{n}.lua") }).find(|n| !folder.join(n).exists()).expect("endless")
}

impl ToolPage for ScriptsPage {
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        match std::fs::read_to_string(&path) {
            Ok(text) if kit::has_extension(&path, "lua") => self.add(shared, &kit::file_name(&path), &text),
            Ok(_) => shared.error("Only .lua files can be opened here."),
            Err(e) => shared.error(format!("{}: {e}", path.display())),
        }
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let now = Gta::now();
        if self.listed.as_ref() != Some(&now.edit_mod) {
            self.listed = Some(now.edit_mod.clone());
            self.read(None);
        }
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            theme::page_header(ui, "Scripts", "Lua programs that run in the game: start.lua by itself, the others from a button or another script.", |ui| self.commands(ui, shared));
            let below = 40.0;
            let area = ui.available_rect_before_wrap();
            let main = egui::Rect::from_min_max(area.min, egui::pos2(area.right(), area.bottom() - below));
            ui.scope_builder(egui::UiBuilder::new().max_rect(main), |ui| {
                kit::columns(ui, &[0.22, 0.78], |ui, column| if column == 0 { self.list(ui, shared) } else { self.editor(ui) });
            });
            ui.add_space(6.0);
            let pressed = self.bar.show(ui, shared, self.changed);
            if pressed.save {
                self.save(shared);
            }
        });
        self.dialogs(ui.ctx(), shared);
    }
}

impl ScriptsPage {
    fn read(&mut self, open: Option<String>) {
        let folder = folder();
        self.scripts = files_in(&folder).iter().filter(|f| kit::has_extension(f, "lua")).filter_map(|f| Some(f.strip_prefix(&folder).ok()?.to_string_lossy().into_owned())).collect();
        self.open = open.filter(|o| self.scripts.contains(o)).or_else(|| self.scripts.first().cloned());
        self.text = self.open.as_ref().and_then(|o| std::fs::read_to_string(folder.join(o)).ok()).unwrap_or_default().replace("\r\n", "\n");
        self.changed = false;
    }

    /// True when nothing is left to save.
    fn save(&mut self, shared: &mut Shared) -> bool {
        let Some(open) = self.open.as_ref().filter(|_| self.changed) else { return true };
        let file = folder().join(open);
        match kit::write_file(&file, self.text.as_bytes()) {
            Ok(()) => {
                self.changed = false;
                shared.saved(&file);
                true
            }
            Err(e) => {
                shared.error(e);
                false
            }
        }
    }

    fn add(&mut self, shared: &mut Shared, name: &str, text: &str) {
        if !self.save(shared) {
            return;
        }
        let folder = folder();
        let name = free_name(&folder, name);
        if let Err(e) = std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(folder.join(&name), text)) {
            shared.error(format!("The script could not be written: {e}"));
        }
        self.read(Some(name));
    }

    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let mut new = None;
        theme::menu(ui, icon::PLUS, "New script", 28.0, |ui| {
            for (title, file, text) in SAMPLES {
                if theme::menu_item(ui, icon::FILE_CODE, title).clicked() {
                    new = Some((*file, *text));
                    ui.close();
                }
            }
        });
        if let Some((file, text)) = new {
            self.add(shared, file, text);
        }
        let there = self.open.is_some();
        ui.add_enabled_ui(there, |ui| {
            theme::flyout(ui, icon::TEXT_INDENT, "Insert", 28.0, |ui| {
                ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
                    for (group, items) in PARTS {
                        kit::heading(ui, group);
                        for (title, text) in *items {
                            if ui.button(*title).on_hover_text(text.trim_end()).clicked() {
                                code::insert(ui.ctx(), "gta-script", &mut self.text, text);
                                self.changed = true;
                            }
                        }
                    }
                });
            });
        });
        if kit::command(ui, icon::PENCIL_SIMPLE, "Rename", "Buttons that run it go along", there) {
            self.rename = self.open.as_ref().map(|o| o.trim_end_matches(".lua").to_owned());
        }
        if kit::command(ui, icon::TRASH, "Delete", "Deletes the script", there) {
            self.delete = true;
        }
        let now = Gta::now();
        let log = Path::new(&now.mods).join("vicerpf_mods.log");
        if kit::command(ui, icon::LIST_MAGNIFYING_GLASS, "Log", "What the scripts said in the last run of the game", !now.mods.is_empty()) {
            let text = std::fs::read(&log).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
            let lines: Vec<&str> = text.lines().filter(|l| ["script", "button", "menu event"].iter().any(|w| l.contains(w))).collect();
            self.log = Some(if lines.is_empty() { "Nothing yet. Start the game with the mod installed.".into() } else { lines.join("\n") });
        }
    }

    fn list(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if self.scripts.is_empty() {
            ui.label(RichText::new("This mod has no scripts yet.").color(palette(ui).secondary));
        }
        let mut open = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for script in &self.scripts {
                let now = self.open.as_ref() == Some(script);
                if kit::list_row(ui, now, &format!("{}{script}", if now && self.changed { "● " } else { "" }), "").clicked() && !now {
                    open = Some(script.clone());
                }
            }
        });
        if open.is_some() && self.save(shared) {
            self.read(open);
        }
    }

    fn editor(&mut self, ui: &mut Ui) {
        if self.open.is_none() {
            let rect = ui.available_rect_before_wrap();
            theme::empty_state(ui, rect, icon::CODE, "No script open", "New script has some that work.", "A loop needs a wait, or the game stands still.");
        } else if code::edit(ui, "gta-script", &mut self.text, Language::Lua) {
            self.changed = true;
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        if let Some(name) = &mut self.rename {
            let good = !name.trim().is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_ ".contains(c));
            let answer = kit::dialog(ctx, "Rename the script", "Rename", good, |ui| {
                kit::text_field(ui, name, 300.0, "Name");
                kit::label(ui, "Letters, digits, - and _ only.");
            });
            if let Some(yes) = answer {
                let new = format!("{}.lua", self.rename.take().expect("checked").trim());
                if yes && self.save(shared) {
                    self.renamed(shared, new);
                }
            }
        }
        if self.delete {
            let name = self.open.clone().unwrap_or_default();
            let answer = kit::dialog(ctx, "Delete this script?", "Delete", true, |ui| {
                ui.label(format!("{name} is deleted. A copy stays in the backups."));
            });
            if let Some(yes) = answer {
                self.delete = false;
                if yes {
                    let file = folder().join(&name);
                    match crate::store::backup(&file).and_then(|()| std::fs::remove_file(&file).map_err(|e| e.to_string())) {
                        Ok(()) => self.read(None),
                        Err(e) => shared.error(e),
                    }
                }
            }
        }
        if let Some(text) = &self.log
            && kit::dialog(ctx, "Log of the scripts", "Close", true, |ui| {
                ui.label(RichText::new(text).monospace().size(11.0));
            })
            .is_some()
        {
            self.log = None;
        }
    }

    fn renamed(&mut self, shared: &mut Shared, new: String) {
        let Some(old) = self.open.clone().filter(|o| *o != new) else { return };
        let folder = folder();
        if folder.join(&new).exists() && !old.eq_ignore_ascii_case(&new) {
            return shared.error(format!("There is a {new} already."));
        }
        if let Err(e) = std::fs::rename(folder.join(&old), folder.join(&new)) {
            return shared.error(format!("The script could not be renamed: {e}"));
        }
        // Buttons that run it go along.
        let list = folder.with_file_name("actions.txt");
        if let Ok(text) = std::fs::read_to_string(&list) {
            let lines: Vec<String> = text.lines().map(|l| if l.ends_with(&format!("\tlua\t{old}")) { l.replace(&format!("\tlua\t{old}"), &format!("\tlua\t{new}")) } else { l.to_owned() }).collect();
            if let Err(e) = kit::write_file(&list, format!("{}\n", lines.join("\n")).as_bytes()) {
                shared.error(e);
            }
        }
        self.read(Some(new));
    }
}
