//! The tools for every game by what they do, with what is built in here, and a button to start programs the user has.

use crate::{app::Shared, kit::{self, ToolPage}, theme::{self, palette, strong}};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use torqsmith_formats::games::tools::{self, Tool};
use std::{path::{Path, PathBuf}, process::{Command, Stdio}};

#[derive(Default)]
pub struct ToolsPage {
    game: usize,
    file: Option<PathBuf>,
}

/// Starts a program the user chose, with a file or folder, and leaves it running.
fn start(program: &Path, file: Option<&Path>) -> Result<(), String> {
    let mut command = if cfg!(target_os = "macos") && kit::has_extension(program, "app") {
        let mut c = Command::new("/usr/bin/open");
        c.arg("-a").arg(program);
        c
    } else {
        Command::new(program)
    };
    if let Some(file) = file {
        command.arg(file);
    }
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| format!("{} could not be started: {e}", program.display()))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

pub fn list(ui: &mut Ui, shared: &mut Shared, all: &[Tool], file: Option<&Path>) {
    let secondary = palette(ui).secondary;
    for t in all {
        ui.add_space(6.0);
        ui.label(strong(t.name, 14.0));
        ui.label(RichText::new(t.about).size(12.0).color(secondary));
        if t.here.is_empty() {
            ui.label(RichText::new(format!("{}  Needs another program", icon::ARROW_SQUARE_OUT)).size(12.0));
        } else {
            ui.label(RichText::new(format!("{}  Built in: {}", icon::CHECK, t.here)).size(12.0));
        }
        let known = shared.settings.tools.get(t.name).map(PathBuf::from);
        ui.horizontal(|ui| {
            if !t.url.is_empty() && theme::link(ui, "Get it", 12.0).clicked() {
                shared.open_url(t.url);
            }
            if theme::link(ui, if known.is_some() { "Choose another program" } else { "Choose the program" }, 12.0).on_hover_text("If it is on this computer").clicked()
                && let Some(path) = rfd::FileDialog::new().set_title(t.name).pick_file()
            {
                shared.settings.tools.insert(t.name.into(), path.to_string_lossy().into_owned());
            }
            if let Some(program) = &known
                && theme::link(ui, if file.is_some() { "Start with the mod" } else { "Start" }, 12.0).on_hover_text(program.display().to_string()).clicked()
            {
                match start(program, file) {
                    Ok(()) => shared.status = format!("{} started", t.name),
                    Err(e) => shared.error(e),
                }
            }
        });
        ui.separator();
    }
}

impl ToolPage for ToolsPage {
    fn open(&mut self, _ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        self.file = Some(path);
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            theme::page_header(ui, "Modding Tools", "Every kind of work for every game: what is built in here, and what still needs another program.", |_| {});
            kit::columns(ui, &[0.3, 0.7], |ui, column| {
                ScrollArea::vertical().id_salt(column).auto_shrink(false).show(ui, |ui| {
                    if column == 0 {
                        for (i, (game, all)) in tools::ALL.iter().enumerate() {
                            if kit::list_row(ui, self.game == i, game, &format!("{} tools", all.len())).clicked() {
                                self.game = i;
                            }
                        }
                    } else {
                        list(ui, shared, tools::ALL[self.game].1, self.file.as_deref());
                    }
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[cfg(unix)]
    fn a_program_that_is_missing_is_named() {
        assert!(super::start(std::path::Path::new("/nowhere/tool"), None).unwrap_err().contains("/nowhere/tool"));
        super::start(std::path::Path::new("/usr/bin/true"), None).unwrap();
    }
}
