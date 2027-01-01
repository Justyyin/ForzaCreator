//! Torqsmith: window, 3D view and command line. The `mac`, `linux` and `windows` programs only add
//! what differs between the systems, see [`Platform`].

mod animation_page;
mod app;
mod auto_car;
mod assistant;
mod assistant_page;
mod backup_page;
mod bake_page;
mod batch_page;
mod blender;
mod bxml_page;
mod colors_page;
mod camera;
mod car_source;
mod car_stage;
mod display_page;
mod carbin_auto;
mod carbin_page;
mod cli;
mod compare;
mod compose;
mod convert_page;
mod creator_page;
mod data;
mod database_pages;
mod merge_page;
mod save_page;
mod edit;
mod neon_page;
mod motion_panel;
mod neon_panel;
mod forza_mods;
mod fxb_page;
mod glass_page;
mod gta6;
mod gtasa;
mod games;
mod gtaiv;
mod gtav;
mod journal;
mod kit;
mod logos;
mod layout_panel;
mod lights_page;
mod livery_car;
mod livery_page;
mod loader;
mod markdown;
mod materials_page;
mod modelbin_page;
mod pages;
mod physics_page;
mod interior_page;
mod plate_page;
mod project_page;
mod recovery;
mod render;
mod rim_pictures;
mod report;
mod scene_xml_page;
mod store;
mod studio;
mod stage;
mod strings_page;
mod swatch_page;
mod system;
mod graphics_page;
mod person_page;
mod placed;
mod plate_cars;
mod plate_design;
mod telemetry_page;
mod theme;
mod update;
mod validator_page;
mod wheel_page;
#[cfg(target_os = "macos")]
mod vibrancy;
mod thumbnails;
mod vault;
mod uv_panel;
mod view;
mod viewer_page;
mod zip_page;
#[cfg(test)]
mod page_tests;

use eframe::egui;
use std::{ffi::OsStr, path::Path, process::ExitCode};

pub const NAME: &str = "Torqsmith";

/// What the operating system does differently.
pub struct Platform {
    /// Text of the "show in file manager" button.
    pub reveal_label: &'static str,
    pub reveal: fn(&Path),
    /// Opens a folder or web address with the program the system uses for it.
    pub open: fn(&OsStr),
}

pub fn run(platform: Platform) -> ExitCode {
    system::use_console();
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let file = match cli::run(&arguments) {
        cli::Outcome::Exit(code) => return code,
        cli::Outcome::Window(file) => file,
    };
    store::take_over();
    let viewport = egui::ViewportBuilder::default()
        .with_title(NAME)
        .with_transparent(!cfg!(windows))
        .with_app_id("de.justyin-dev.torqsmith")
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([820.0, 520.0]);
    // The Mac's title bar is part of the app's own bar, as on Windows.
    let viewport = if cfg!(target_os = "macos") {
        viewport.with_fullsize_content_view(true).with_titlebar_shown(false).with_title_shown(false)
    } else if cfg!(windows) {
        // The app draws the title bar and its buttons itself, see `app::own_frame`.
        viewport.with_decorations(false)
    } else {
        viewport
    };
    let viewport = match eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        // An empty icon keeps the one of the app bundle; without it eframe puts its own logo into the Dock.
        Ok(_) if cfg!(target_os = "macos") => viewport.with_icon(egui::IconData::default()),
        Ok(icon) => viewport.with_icon(icon),
        _ => viewport,
    };
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    match eframe::run_native(NAME, options, Box::new(|cc| Ok(Box::new(app::App::new(cc, platform, file)?)))) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{NAME} could not start: {e}");
            ExitCode::FAILURE
        }
    }
}
