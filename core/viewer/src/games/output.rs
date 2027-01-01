//! How finished mods of the makers are saved, and the fields for name and author they share.

use crate::{app::Shared, journal, kit, theme::palette};
use eframe::egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use std::path::{Component, Path, PathBuf};
use torqsmith_formats::{games::{Game, Info, Made, zip}, recipes::Target};

pub fn game_of(target: Target) -> Option<Game> {
    Some(match target {
        Target::Corsa => Game::AssettoCorsa,
        Target::Beam => Game::BeamNg,
        Target::Truck => Game::Truck,
        Target::Minecraft => Game::Minecraft,
        Target::Gmod => Game::GarrysMod,
        Target::Arma => Game::Arma,
        Target::DayZ => Game::DayZ,
        Target::Cyberpunk => Game::Cyberpunk,
        _ => return None,
    })
}

pub fn info_fields(ui: &mut Ui, info: &mut Info) -> bool {
    let wide = ui.available_width() - 12.0;
    let mut changed = false;
    for (name, value, hint) in [("Name", &mut info.title, "My Mod"), ("Short name", &mut info.id, "my_mod"), ("Author", &mut info.author, "Your name"), ("Version", &mut info.version, "1.0")] {
        kit::label(ui, name);
        changed |= kit::text_field(ui, value, wide, hint);
    }
    if let Err(e) = info.check() {
        ui.label(RichText::new(format!("{}  {e}", icon::WARNING)).size(12.0).color(palette(ui).critical));
    }
    changed
}

fn write(root: &Path, made: &Made) -> Result<(), String> {
    for (name, data) in &made.files {
        if !Path::new(name).components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(format!("{name} is no place for a file"));
        }
        let target = root.join(name);
        std::fs::create_dir_all(target.parent().unwrap_or(root)).map_err(|e| format!("{}: {e}", target.display()))?;
        journal::quiet(|| kit::write_file(&target, data))?;
    }
    Ok(())
}

fn lines(kind: &str, game: &str, made: &Made) -> Vec<String> {
    let mut out = vec![format!("- {kind} for {game}: {} files", made.files.len())];
    out.extend(made.files.iter().take(60).map(|f| format!("  - `{}`, {} bytes", f.0, f.1.len())));
    out.extend(made.notes.iter().map(|n| format!("- To do: {n}")));
    out
}

/// Writes the mod into a folder of its own inside one the user chooses.
pub fn to_folder(shared: &mut Shared, made: &Made, info: &Info, kind: &str, game: &str) {
    let Some(folder) = rfd::FileDialog::new().set_title("Where should the mod go? It gets a folder of its own").pick_folder() else { return };
    let mut root: PathBuf = folder.join(format!("{}_mod", info.id));
    // an older mod with the same name stays as it is
    for n in 2..1000 {
        if !root.exists() { break; }
        root = folder.join(format!("{}_mod_{n}", info.id));
    }
    match write(&root, made) {
        Ok(()) => {
            journal::made(&root, &lines(kind, game, made));
            shared.saved(&root);
        }
        Err(e) => {
            journal::errors(&root, &[journal::Entry::failure(&e, "")], true);
            shared.error(e);
        }
    }
}

/// Writes one file to share, in the form the game wants.
pub fn to_file(shared: &mut Shared, made: &Made, info: &Info, kind: &str, target: Target, game: &str) {
    let packed = match game_of(target) { Some(g) => g.pack(&strip(target, made, info).files, info), None => zip(&made.files).map(|d| ("zip".to_owned(), d)) };
    let (ending, data) = match packed { Ok(p) => p, Err(e) => return shared.error(e.to_string()) };
    let Some(to) = kit::pick_save(&format!("{}.{ending}", info.id), "Mod", &ending) else { return };
    match kit::write_file(&to, &data) {
        Ok(()) => {
            journal::made(&to, &lines(kind, game, made));
            shared.saved(&to);
        }
        Err(e) => shared.error(e),
    }
}

/// A packed addon of Garry's Mod starts inside its folder.
fn strip(target: Target, made: &Made, info: &Info) -> Made {
    let front = format!("{}/", info.id);
    let cut = target == Target::Gmod && made.files.iter().all(|f| f.0.starts_with(&front));
    Made { files: made.files.iter().filter(|f| !cut || !f.0.ends_with("/addon.json")).map(|f| (if cut { f.0[front.len()..].to_owned() } else { f.0.clone() }, f.1.clone())).collect(), notes: made.notes.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use torqsmith_formats::recipes;

    #[test]
    fn every_mod_can_be_packed() {
        let info = Info::default();
        for (t, name) in recipes::TARGETS {
            let Some(game) = game_of(t) else { continue };
            for r in recipes::of(t).into_iter().filter(|r| !matches!(r.need, recipes::Need::Files { free: false, .. })) {
                // one that needs a file or an address of the user
                let Ok(made) = r.make(&info, &r.usual(), None, &[("song.mp3".into(), vec![1])]).or_else(|_| r.make(&info, &r.usual(), None, &[])) else { continue };
                game.pack(&strip(t, &made, &info).files, &info).unwrap_or_else(|e| panic!("{name}, {}: {e}", r.title));
            }
        }
    }
}
