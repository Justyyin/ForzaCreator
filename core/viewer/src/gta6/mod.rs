//! GTA VI: the pages of Vice City Studio 0.7.1, rebuilt for this app. The work is done by its engine (`core/gta6`),
//! which this program starts as a process of its own.

mod archive_page;
mod auto_page;
pub mod cars;
mod character_page;
pub mod code;
pub mod engine;
mod files_page;
mod glb;
mod maker_page;
mod mod_bar;
mod mods;
mod mods_page;
mod parts_page;
mod samples;
mod scripts_page;
mod setup_page;
mod swap_page;
mod vehicle_page;

pub use glb::load as load_gltf;
pub use archive_page::ArchivePage;
pub use auto_page::AutoPage;
pub use character_page::CharacterPage;
pub use files_page::FilesPage;
pub use maker_page::MakerPage;
pub use mods_page::ModsPage;
pub use parts_page::PartsPage;
pub use scripts_page::ScriptsPage;
pub use setup_page::SetupPage;
pub use swap_page::SwapPage;
pub use vehicle_page::VehiclePage;

use crate::{
    data::Page,
    theme::{self, palette},
};
use eframe::egui::{self, Rect, Ui};
use egui_phosphor::regular as icon;
pub use engine::Gta;
use std::sync::Mutex;

/// Something a page gives to another one, such as an entry to edit
static HANDED: Mutex<Vec<(Page, String)>> = Mutex::new(Vec::new());

/// Shows a page and gives it a path of the game or a word it knows.
pub fn hand_over(shared: &mut crate::app::Shared, page: Page, text: impl Into<String>) {
    HANDED.lock().unwrap().push((page, text.into()));
    shared.go(page);
}

fn handed(page: Page) -> Vec<String> {
    let mut all = HANDED.lock().unwrap();
    let mine = all.iter().filter(|h| h.0 == page).map(|h| h.1.clone()).collect();
    all.retain(|h| h.0 != page);
    mine
}

/// Tells to set up the game while it is not. True when it is ready.
fn ready(ui: &mut Ui, shared: &mut crate::app::Shared) -> bool {
    if Gta::now().problem().is_none() {
        return true;
    }
    let rect = ui.available_rect_before_wrap();
    theme::empty_state(ui, rect, icon::FOLDER_OPEN, "GTA VI is not set up yet", "Choose the folder of your own copy of the game first.", "The folder holds game_scarlett_master.exe and the .rpf archives.");
    let place = Rect::from_center_size(rect.center() + egui::vec2(0.0, 92.0), egui::vec2(170.0, 32.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(place), |ui| {
        if theme::sized_button(ui, icon::GEAR, "Open Game Setup", theme::Kind::Accent, place.size()).clicked() {
            shared.go(Page::GtaSetup);
        }
    });
    false
}

/// A line with a turning wheel, what is being done and a button to stop it
fn working<T: Send + 'static>(ui: &mut Ui, task: &engine::Task<T>) {
    ui.horizontal(|ui| {
        ui.add(egui::Spinner::new().size(16.0));
        ui.label(egui::RichText::new(task.said()).size(12.0).color(palette(ui).secondary));
        if theme::button(ui, icon::STOP, "Stop", theme::Kind::Ghost).clicked() {
            task.stop();
        }
    });
}

/// Size of a file as people read it
fn size_text(bytes: u64) -> String {
    let (mut value, mut unit) = (bytes as f64, 0);
    while value >= 1024.0 && unit < 3 {
        value /= 1024.0;
        unit += 1;
    }
    let unit_name = ["B", "KB", "MB", "GB"][unit];
    if unit == 0 { format!("{bytes} B") } else { format!("{value:.1} {unit_name}") }
}

/// The part of a path behind the last dot, in small letters
fn extension(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').map(|n| n.1.to_lowercase()).unwrap_or_default()
}

fn last_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Models that can be looked at
fn is_model(path: &str) -> bool {
    matches!(extension(path).as_str(), "zdr" | "zdd" | "zft" | "pdr" | "pdd" | "pft" | "ydr" | "ydd" | "yft")
}
