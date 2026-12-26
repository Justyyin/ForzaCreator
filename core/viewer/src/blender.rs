//! Models straight from Blender: the add-on leaves a request in the data folder, and the app picks it up.

use crate::{data::Page, store};
use std::path::{Path, PathBuf};

pub const ADDON: &str = include_str!("../../../tools/blender/forzacreator.py");

fn folder() -> PathBuf {
    store::folder().join("Blender")
}

/// Looks for requests without keeping the window busy.
pub fn listen(ctx: &eframe::egui::Context) {
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        loop {
            if folder().join("request.json").exists() {
                ctx.request_repaint();
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    });
}

/// The model Blender wants to show, once. Only files the add-on wrote into its own folder are accepted.
pub fn request() -> Option<(Page, PathBuf)> {
    let file = folder().join("request.json");
    let text = std::fs::read_to_string(&file).ok()?;
    let _ = std::fs::remove_file(file);
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let name = value["file"].as_str()?;
    let path = folder().join(Path::new(name).file_name()?);
    let page = match value["page"].as_str() {
        Some("viewer") => Page::Viewer,
        Some("wheel") => Page::WheelMaker,
        Some("bake") => Page::Bake,
        _ => Page::ModelbinCreator,
    };
    path.is_file().then_some((page, path))
}
