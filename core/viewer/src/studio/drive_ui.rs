//! How a car drives, breaks, sounds and shines, for all games in one form.

use crate::{app::Shared, kit, theme::{self, Kind, palette}};
use eframe::egui::{self, Color32, RichText, Sense, Stroke, Ui, pos2, vec2};
use egui_phosphor::regular as icon;
use std::path::{Path, PathBuf};
use torqsmith_formats::games::{Files, drive::{self, Drive, Engine}};

/// Cars found in the files the user chose
#[derive(Default)]
pub struct Found {
    files: Files,
    names: Vec<String>,
    search: String,
}

/// Files that can say how a car drives
fn gather(path: &Path) -> Files {
    let (mut out, mut folders): (Files, Vec<(PathBuf, u8)>) = (Vec::new(), vec![(path.to_owned(), 0)]);
    if path.is_file() {
        return std::fs::read(path).map(|d| vec![(kit::file_name(path), d)]).unwrap_or_default();
    }
    while let Some((folder, depth)) = folders.pop() {
        for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let (p, Ok(kind)) = (e.path(), e.file_type()) else { continue };
            if kind.is_dir() && depth < 4 {
                folders.push((p, depth + 1));
            } else if kind.is_file() {
                let sound = p.parent().is_some_and(|f| kit::file_name(f).eq_ignore_ascii_case("sfx"));
                let known = ["ini", "lut", "meta", "cfg", "dat", "jbeam", "cpp"].iter().any(|x| kit::has_extension(&p, x)) || sound || kit::has_extension(&p, "txt") && p.to_string_lossy().contains("vehicles");
                let most = if sound { 200 << 20 } else { 8 << 20 };
                if known && e.metadata().is_ok_and(|m| m.len() < most) && out.len() < 4000
                    && let Ok(data) = std::fs::read(&p)
                {
                    out.push((p.strip_prefix(path).unwrap_or(&p).to_string_lossy().replace('\\', "/"), data));
                }
            }
        }
    }
    out
}

fn number(ui: &mut Ui, name: &str, hint: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, step: f64) -> bool {
    ui.add(egui::Slider::new(value, range).step_by(step).text(name)).on_hover_text(hint).changed()
}

fn curve(ui: &mut Ui, d: &Drive) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width() - 10.0, 84.0), Sense::hover());
    let paint = ui.painter();
    paint.rect_filled(rect, 6.0, Color32::from_rgb(0x12, 0x12, 0x15));
    let list = d.curve();
    let most = list.iter().fold((1.0f32, 1.0f32, 1.0f32), |m, (r, t)| (m.0.max(*r), m.1.max(*t), m.2.max(r * t)));
    let at = |r: f32, share: f32| pos2(rect.left() + 6.0 + r / most.0 * (rect.width() - 12.0), rect.bottom() - 6.0 - share * (rect.height() - 26.0));
    let secondary = palette(ui).secondary;
    ui.painter().add(egui::Shape::line(list.iter().map(|(r, t)| at(*r, t / most.1)).collect(), Stroke::new(1.8, Color32::WHITE)));
    ui.painter().add(egui::Shape::line(list.iter().map(|(r, t)| at(*r, r * t / most.2)).collect(), Stroke::new(1.8, secondary)));
    ui.painter().text(rect.left_top() + vec2(8.0, 5.0), egui::Align2::LEFT_TOP, format!("{:.0} Nm   {:.0} kW / {:.0} hp", d.torque, d.power(), d.power() * 1.36), egui::FontId::proportional(11.0), secondary);
}

/// Everything about driving, damage and sound. True when a value changed.
pub fn drive(ui: &mut Ui, shared: &mut Shared, d: &mut Drive, found: &mut Found, about: &str) -> bool {
    let mut changed = false;
    kit::label(ui, about);
    kit::heading(ui, "From a car of a game");
    kit::label(ui, "Data folder, handling file, .jbeam, config or vehicle script. What fits the same game is taken over unchanged.");
    ui.horizontal(|ui| {
        let mut path = None;
        if kit::command(ui, icon::FILE, "File", "handling.meta, handling.cfg, handling.dat, .jbeam, config.cpp or a vehicle script", true) {
            path = kit::pick("Driving values", &["meta", "cfg", "dat", "jbeam", "cpp", "txt"]);
        }
        if kit::command(ui, icon::FOLDER_OPEN, "Folder", "The folder of a car, with data and sfx for Assetto Corsa", true) {
            path = rfd::FileDialog::new().pick_folder();
        }
        if let Some(path) = path {
            let files = gather(&path);
            let names = drive::names(&files);
            match names.len() {
                0 => shared.error("No car was found there. Packed data has to be unpacked first."),
                1 => match drive::take(&files, &names[0]) {
                    Ok(new) => {
                        shared.status = format!("Values of {}", names[0]);
                        (*d, changed) = (Drive { lights: d.lights.clone(), ..new }, true);
                    }
                    Err(e) => shared.error(e.to_string()),
                },
                _ => *found = Found { files, names, search: String::new() },
            }
        }
    });
    if !found.names.is_empty() {
        kit::search_field(ui, &mut found.search, "Search cars");
        let search = found.search.to_lowercase();
        let mut chosen = None;
        for name in found.names.iter().filter(|n| n.to_lowercase().contains(&search)).take(12) {
            if kit::list_row(ui, false, name, "").clicked() {
                chosen = Some(name.clone());
            }
        }
        if let Some(name) = chosen {
            match drive::take(&found.files, &name) {
                Ok(new) => {
                    shared.status = format!("Values of {name}");
                    (*d, changed) = (Drive { lights: d.lights.clone(), ..new }, true);
                    *found = Found::default();
                }
                Err(e) => shared.error(e.to_string()),
            }
        }
    }
    if !d.own.is_empty() {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} parts of it are used unchanged", d.own.len())).size(11.0).color(palette(ui).secondary));
            if theme::link(ui, "Do not use them", 11.0).clicked() {
                (d.own, changed) = (Vec::new(), true);
            }
        });
    }
    kit::heading(ui, "Engine");
    curve(ui, d);
    ui.horizontal_wrapped(|ui| {
        for e in Engine::ALL {
            if ui.selectable_label(d.engine == e, e.name()).clicked() {
                (d.engine, changed) = (e, true);
            }
        }
    });
    changed |= number(ui, "Torque, Nm", "The most the engine gives", &mut d.torque, 20.0..=2500.0, 5.0);
    changed |= number(ui, "Idle, rpm", "Turns while it stands", &mut d.idle, 0.0..=2000.0, 10.0);
    changed |= number(ui, "Redline, rpm", "Most turns", &mut d.redline, 2500.0..=20_000.0, 50.0);
    changed |= number(ui, "Top speed, km/h", "Reached in the longest gear at the redline", &mut d.speed, 40.0..=500.0, 1.0);
    changed |= number(ui, "Exhaust smoke", "0 is none", &mut d.smoke, 0.0..=3.0, 0.05);
    kit::heading(ui, "Gears");
    ui.horizontal_wrapped(|ui| {
        for g in &mut d.gears {
            changed |= ui.add(egui::DragValue::new(g).speed(0.01).range(0.2..=12.0)).changed();
        }
        if kit::command(ui, icon::PLUS, "", "One gear more", d.gears.len() < 10) {
            let next = d.gears.last().map_or(1.0, |g| (g * 0.85 * 100.0).round() / 100.0);
            d.gears.push(next.max(0.2));
            changed = true;
        }
        if kit::command(ui, icon::MINUS, "", "One gear less", d.gears.len() > 1) {
            d.gears.pop();
            changed = true;
        }
    });
    kit::heading(ui, "Driving");
    ui.horizontal(|ui| {
        for (name, front) in [("Rear drive", 0.0), ("All wheels", 0.4), ("Front drive", 1.0)] {
            if ui.selectable_label(d.driven() == if front == 0.0 { "RWD" } else if front == 1.0 { "FWD" } else { "AWD" }, name).clicked() {
                (d.front, changed) = (front, true);
            }
        }
    });
    if d.driven() == "AWD" {
        changed |= number(ui, "To the front", "Share of the front wheels", &mut d.front, 0.06..=0.94, 0.01);
    }
    changed |= number(ui, "Weight, kg", "Without driver", &mut d.mass, 300.0..=6000.0, 5.0);
    changed |= number(ui, "Grip", "1 is usual", &mut d.grip, 0.3..=2.5, 0.01);
    changed |= number(ui, "Brakes", "1 is usual", &mut d.brakes, 0.2..=3.0, 0.01);
    changed |= number(ui, "Springs", "1 is usual, more is stiffer", &mut d.springs, 0.3..=3.0, 0.01);
    changed |= number(ui, "Steering, degrees", "Largest angle of the wheels", &mut d.steering, 15.0..=65.0, 1.0);
    changed |= number(ui, "Tank, liters", "", &mut d.tank, 5.0..=200.0, 1.0);
    kit::heading(ui, "Damage");
    changed |= number(ui, "Dents", "How easily the body bends; 0 is hardly at all", &mut d.dents, 0.0..=4.0, 0.05);
    changed |= number(ui, "Parts", "How easily parts break and come off", &mut d.parts, 0.0..=4.0, 0.05);
    changed |= number(ui, "Engine", "How easily the engine is damaged", &mut d.wear, 0.0..=4.0, 0.05);
    ui.add_space(6.0);
    if theme::sized_button(ui, icon::SPEAKER_HIGH, "Save the engine sound", Kind::Standard, vec2(ui.available_width() - 10.0, 28.0)).on_hover_text("A loop made for this engine, as .wav").clicked()
        && let Some(path) = kit::pick_save("engine.wav", "Sound", "wav")
    {
        match kit::write_file(&path, &torqsmith_formats::games::sound::engine(d)) {
            Ok(()) => shared.saved(&path),
            Err(e) => shared.error(e),
        }
    }
    changed
}

/// Headlights and neon. True when a value changed.
pub fn lights(ui: &mut Ui, d: &mut Drive) -> bool {
    let l = &mut d.lights;
    let mut changed = false;
    kit::heading(ui, "Headlights");
    ui.horizontal_wrapped(|ui| {
        changed |= ui.color_edit_button_srgb(&mut l.head).changed();
        for (name, color) in [("Halogen", [255, 214, 160]), ("White", [255, 247, 230]), ("Xenon", [214, 230, 255]), ("Yellow", [255, 205, 60])] {
            if ui.selectable_label(l.head == color, name).clicked() {
                (l.head, changed) = (color, true);
            }
        }
    });
    changed |= number(ui, "Brightness", "1 is usual", &mut l.strength, 0.1..=4.0, 0.05);
    kit::label(ui, "The color of the glass in front of the lamps is under Paint, Lamps and Glass.");
    kit::heading(ui, "Neon");
    let mut on = l.neon.is_some();
    if ui.checkbox(&mut on, "Light under the car").changed() {
        (l.neon, changed) = (on.then_some([40, 120, 255]), true);
    }
    if let Some(color) = &mut l.neon {
        ui.horizontal_wrapped(|ui| {
            changed |= ui.color_edit_button_srgb(color).changed();
            for (name, new) in [("Blue", [40, 120, 255]), ("Red", [255, 30, 30]), ("Green", [40, 255, 90]), ("Violet", [170, 50, 255]), ("White", [240, 245, 255])] {
                if ui.selectable_label(*color == new, name).clicked() {
                    (*color, changed) = (new, true);
                }
            }
        });
        changed |= ui.checkbox(&mut l.changing, "Goes through all colors").on_hover_text("In Garry's Mod, Arma 3, FiveM and MTA; other games keep the one color").changed();
    }
    changed
}
