//! Pages for GTA San Andreas and MTA. Everything is read and written here; no program of others is needed.

mod archive_page;
mod characters_page;
mod convert_page;
mod handling_page;
mod mods;
mod mods_page;
mod motion_page;
mod mta_page;
mod textures_page;

pub use archive_page::ArchivePage;
pub use characters_page::CharactersPage;
pub use convert_page::ConvertPage;
pub use handling_page::HandlingPage;
pub use mods_page::ModsPage;
pub use motion_page::MotionPage;
pub use mta_page::MtaPage;
pub use textures_page::TexturesPage;

use torqsmith_formats::texture::Image;
use eframe::egui;
use std::path::PathBuf;

/// Folder for files taken out of an archive to be looked at
fn work() -> PathBuf {
    crate::store::folder().join("GTA San Andreas")
}

fn thumbnail(ctx: &egui::Context, name: &str, image: &Image) -> egui::TextureHandle {
    let small = crate::loader::limited(Image { width: image.width, height: image.height, rgba: image.rgba.clone() }, 256).remove(0);
    ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied([small.width as usize, small.height as usize], &small.rgba), Default::default())
}

fn save_png(image: &Image, path: &std::path::Path) -> Result<(), String> {
    image::RgbaImage::from_raw(image.width, image.height, image.rgba.clone()).ok_or("The picture is damaged")?.save(path).map_err(|e| e.to_string())
}

const PICTURES: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "tga", "dds"];
