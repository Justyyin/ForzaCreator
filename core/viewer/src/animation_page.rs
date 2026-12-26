//! Animation Swap: doors, hood, wing and suspension animations of a car, taken from another one or changed.

use crate::{
    app::Shared,
    kit::{self, History, Source, ToolPage, command},
    theme::{self, Kind, caption, strong},
};
use eframe::egui::{self, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    clipd::{Clips, Motion, SUSPENSION, Shift, id_of, label},
    glam::Vec3,
    skeld,
    zip::Archive,
    zip_write,
};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

struct Car {
    source: Source,
    clips: Clips,
}

/// The two ends of one animation
struct Ends {
    id: String,
    bones: Vec<u64>,
    duration: f32,
    track: usize,
    shift: Shift,
}

#[derive(Default)]
pub struct AnimationPage {
    car: Option<(Car, History<Clips>)>,
    donor: Option<Car>,
    chosen: BTreeSet<String>,
    donor_chosen: BTreeSet<String>,
    ends: Option<Ends>,
}

const FILES: &[&str] = &["zip", "clipd"];

fn load(path: &Path) -> Result<Car, String> {
    let zip = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    let source = if zip {
        let archive = Archive::open(path).map_err(|e| e.to_string())?;
        let mut found = archive.entries.iter().filter(|e| e.name.to_lowercase().ends_with(".clipd"));
        let entry = found.next().ok_or("This car has no animations (.clipd)")?.name.clone();
        if found.next().is_some() {
            return Err("This ZIP contains several .clipd files. Unpack it and open the one you want".into());
        }
        Source::Zip(path.into(), entry)
    } else {
        Source::File(path.into())
    };
    let clips = Clips::parse(&source.read()?).map_err(|e| e.to_string())?;
    Ok(Car { source, clips })
}

/// Writes a new file and reads it again. The opened one always stays as it is.
fn save(car: &Car, target: &Path) -> Result<(), String> {
    let data = car.clips.write();
    let from = match &car.source {
        Source::Zip(path, _) | Source::File(path) => path,
        Source::New(_) => return Err("Open a car first".into()),
    };
    let same = |a: &Path, b: &Path| a == b || a.canonicalize().ok().is_some_and(|a| b.canonicalize().is_ok_and(|b| a == b));
    if same(from, target) {
        return Err("Choose another name, so that the original stays".into());
    }
    match &car.source {
        Source::Zip(path, entry) => {
            // The copy gets its name when it is complete.
            let unfinished = target.with_extension("zip.part");
            let result = std::fs::copy(path, &unfinished)
                .map_err(|e| e.to_string())
                .and_then(|_| zip_write::replace(&unfinished, entry, &data).map_err(|e| e.to_string()))
                .and_then(|()| Source::Zip(unfinished.clone(), entry.clone()).read())
                .and_then(|again| if again == data { Ok(()) } else { Err("The new ZIP could not be verified".into()) })
                .and_then(|()| std::fs::rename(&unfinished, target).map_err(|e| e.to_string()));
            if result.is_err() {
                let _ = std::fs::remove_file(&unfinished);
            } else {
                let old = car.source.read().ok();
                crate::journal::made(target, &crate::journal::change(entry, old.as_deref(), Some(&data)));
            }
            result
        }
        _ => kit::write_file(target, &data),
    }
}

/// Rows to tick; the ones that are not in `other` are marked.
fn channels(ui: &mut Ui, id: &str, clips: &Clips, chosen: &mut BTreeSet<String>, other: Option<&Clips>) {
    ScrollArea::vertical().id_salt(id).auto_shrink(false).show(ui, |ui| {
        for channel in clips.channels() {
            let key = channel.id();
            let mut on = chosen.contains(&key);
            let mut detail = format!("{:.1} KB", channel.size() as f32 / 1024.0);
            if other.is_some_and(|o| o.find(&key).is_none()) {
                detail += ", not in the other car";
            }
            ui.horizontal(|ui| {
                if ui.checkbox(&mut on, label(&key)).changed() {
                    if on { chosen.insert(key.clone()) } else { chosen.remove(&key) };
                }
                caption(ui, detail, 11.0);
            });
        }
    });
}

impl AnimationPage {
    fn change(&mut self, shared: &mut Shared, done: &str, action: impl FnOnce(&mut Clips, Option<&Clips>) -> Result<usize, String>) {
        let Some((car, history)) = &mut self.car else { return };
        let mut clips = car.clips.clone();
        let result = action(&mut clips, self.donor.as_ref().map(|d| &d.clips));
        // Only what can be read again is kept.
        let result = result.and_then(|n| Clips::parse(&clips.write()).map(|_| n).map_err(|e| e.to_string()));
        match result {
            Ok(0) => shared.status = "Nothing to change.".into(),
            Ok(n) => {
                car.clips = clips;
                history.changed(&car.clips, "");
                self.chosen.retain(|id| car.clips.find(id).is_some());
                shared.status = format!("{n} animations {done}. Save As writes a new file; test the motion in the game.");
            }
            Err(e) => shared.error(e),
        }
    }

    fn own(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let Some((car, _)) = &self.car else { return };
        ui.label(strong("This car", 15.0));
        caption(ui, car.source.label(), 12.0);
        let stance: Vec<String> = SUSPENSION.iter().filter(|s| car.clips.find(s.0).is_some()).map(|s| s.0.to_owned()).collect();
        let chosen: Vec<String> = self.chosen.iter().cloned().collect();
        ui.horizontal_wrapped(|ui| {
            if command(ui, icon::TRASH, "Remove", "Takes the ticked animations out of the car", !chosen.is_empty()) {
                self.change(shared, "removed", |c, _| c.remove(&chosen).map_err(|e| e.0));
            }
            if command(ui, icon::ARROWS_OUT_LINE_HORIZONTAL, "Edit ends", "Moves and turns one ticked animation at its start and end", chosen.len() == 1) {
                let found = self.car.as_ref().and_then(|c| c.0.clips.find(&chosen[0]));
                match found.map(Motion::read) {
                    Some(Ok(m)) => {
                        self.ends = Some(Ends { id: chosen[0].clone(), bones: m.bones, duration: m.duration, track: 0, shift: Shift::default() });
                    }
                    Some(Err(e)) => shared.error(e.0),
                    None => {}
                }
            }
            let hint = "Some cars ignore the ride height and track width of the database, because their suspension is animated. \
                        This removes these animations. The suspension and the steering of the wheels no longer move visibly";
            if command(ui, icon::ARROWS_DOWN_UP, "Fix ride height", hint, !stance.is_empty()) {
                self.change(shared, "of the suspension removed", |c, _| c.remove(&stance).map_err(|e| e.0));
            }
        });
        if let Some((car, _)) = &self.car {
            channels(ui, "own", &car.clips, &mut self.chosen, self.donor.as_ref().map(|d| &d.clips));
        }
    }

    fn other(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.label(strong("Other car", 15.0));
        ui.horizontal(|ui| {
            if theme::button(ui, icon::FOLDER_OPEN, "Choose", Kind::Standard).clicked()
                && let Some(path) = kit::pick("Car ZIP or animations", FILES)
            {
                match load(&path) {
                    Ok(car) => {
                        self.donor_chosen.clear();
                        self.donor = Some(car);
                    }
                    Err(e) => shared.error(e),
                }
            }
            caption(ui, self.donor.as_ref().map_or("The car whose animations you want".into(), |d| d.source.label()), 12.0);
        });
        let Some(donor) = &self.donor else { return };
        let has = |clips: Option<&Clips>, name: &str| clips.is_some_and(|c| c.find(&id_of(name)).is_some());
        let mine = self.car.as_ref().map(|c| &c.0.clips);
        let front = has(mine, "doorlf_open") && has(Some(&donor.clips), "doorlf_open");
        let rear = has(mine, "doorlr_open") && (has(Some(&donor.clips), "doorlr_open") || has(Some(&donor.clips), "doorlf_open"));
        let ids: Vec<String> = self.donor_chosen.iter().cloned().collect();
        let pair = (self.chosen.len() == 1 && ids.len() == 1).then(|| (self.chosen.first().cloned().unwrap_or_default(), ids[0].clone()));
        ui.horizontal_wrapped(|ui| {
            if command(ui, icon::DOOR_OPEN, "Front doors", "This car opens its front doors like the other one", front) {
                self.change(shared, "of the front doors taken", |c, d| c.swap_doors(d.ok_or("Choose another car")?, false).map_err(|e| e.0));
            }
            let hint = "This car opens its rear doors like the other one. If that has none, its front doors are used";
            if command(ui, icon::DOOR, "Rear doors", hint, rear) {
                self.change(shared, "of the rear doors taken", |c, d| c.swap_doors(d.ok_or("Choose another car")?, true).map_err(|e| e.0));
            }
            let hint = "The ticked animation of this car gets the motion of the ticked one of the other car";
            if command(ui, icon::SWAP, "Swap ticked", hint, pair.is_some())
                && let Some((own, from)) = pair
            {
                self.change(shared, "swapped", |c, d| {
                    let donor = d.and_then(|d| d.find(&from)).ok_or("Choose another car")?;
                    c.swap(&own, donor).map(|()| 1).map_err(|e| e.0)
                });
            }
            if command(ui, icon::PLUS, "Add", "Adds ticked animations this car does not have. Its skeleton needs the same bones", !ids.is_empty()) {
                self.change(shared, "added", |c, d| Ok(c.add(d.ok_or("Choose another car")?, &ids)));
            }
        });
        if let Some(donor) = &self.donor {
            channels(ui, "other", &donor.clips, &mut self.donor_chosen, self.car.as_ref().map(|c| &c.0.clips));
        }
    }

    fn ends_window(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let Some(ends) = &mut self.ends else { return };
        let mut apply = false;
        let mut open = true;
        let title = format!("Ends of {}", label(&ends.id));
        egui::Window::new(title).id(egui::Id::unique("animation-ends")).open(&mut open).resizable(false).default_width(380.0).show(ctx, |ui| {
            caption(ui, format!("{} bones, {:.2} seconds", ends.bones.len(), ends.duration), 12.0);
            kit::row(ui, 90.0, "Bone", |ui| {
                let name = |i: usize| format!("{}: 0x{:X}", i + 1, ends.bones[i]);
                egui::ComboBox::from_id_salt("track").width(240.0).selected_text(name(ends.track)).show_ui(ui, |ui| {
                    for i in 0..ends.bones.len() {
                        ui.selectable_value(&mut ends.track, i, name(i));
                    }
                });
            });
            let fields = |ui: &mut Ui, v: &mut Vec3, speed: f64, unit: &str| {
                for i in 0..3 {
                    ui.add(egui::DragValue::new(&mut v[i]).speed(speed).prefix(["X ", "Y ", "Z "][i]).suffix(unit).max_decimals(3));
                }
            };
            for (i, title) in ["Start", "End"].into_iter().enumerate() {
                ui.label(strong(title, 13.0));
                kit::row(ui, 90.0, "Move", |ui| fields(ui, &mut ends.shift.position[i], 0.005, " m"));
                kit::row(ui, 90.0, "Turn", |ui| fields(ui, &mut ends.shift.rotation[i], 0.5, "°"));
            }
            caption(ui, "Everything between start and end follows evenly. The other animations stay as they are.", 12.0);
            apply = theme::button(ui, icon::CHECK, "Apply", Kind::Accent).clicked();
        });
        if apply {
            let (id, track, shift) = (ends.id.clone(), ends.track, ends.shift.clone());
            self.ends = None;
            self.change(shared, "changed", |c, _| c.shift(&id, track, &shift).map(|()| 1).map_err(|e| e.0));
        } else if !open {
            self.ends = None;
        }
    }
}

fn to_json(shared: &mut Shared) {
    let Some(path) = kit::pick("Skeleton", &["skeld"]) else { return };
    let text = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|d| skeld::to_json(&d).map_err(|e| e.0));
    match text {
        Ok(text) => {
            let name = format!("{}.json", kit::file_name(&path));
            if let Some(target) = kit::pick_save(&name, "JSON File", "json") {
                match kit::write_file(&target, text.as_bytes()) {
                    Ok(()) => shared.saved(&target),
                    Err(e) => shared.error(e),
                }
            }
        }
        Err(e) => shared.error(e),
    }
}

fn from_json(shared: &mut Shared) {
    let Some(path) = kit::pick("JSON File", &["json"]) else { return };
    let data = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| skeld::from_json(&t).map_err(|e| e.0));
    match data {
        Ok(data) => {
            if let Some(target) = kit::pick_save("carskeleton.skeld", "Skeleton", "skeld") {
                match kit::write_file(&target, &data) {
                    Ok(()) => shared.saved(&target),
                    Err(e) => shared.error(e),
                }
            }
        }
        Err(e) => shared.error(e),
    }
}

impl ToolPage for AnimationPage {
    fn unsaved(&self) -> Vec<kit::Unsaved> {
        let Some((car, history)) = &self.car else { return Vec::new() };
        // The recovered copy holds the animations, not the whole ZIP.
        let source = match &car.source {
            Source::Zip(_, entry) => Source::New(forzacreator_formats::scene::file_name(entry).into()),
            other => other.clone(),
        };
        kit::unsaved([(&source, history, &(|| Ok(car.clips.write())) as _)])
    }

    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        match load(&path) {
            Ok(car) => {
                let history = History::new(&car.clips);
                shared.status = format!("{} animations found.", car.clips.channels().len());
                self.car = Some((car, history));
                (self.chosen, self.ends) = (BTreeSet::new(), None);
            }
            Err(e) => shared.error(e),
        }
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            let text = "Doors, hood, wing and suspension of a car: take their motion from another car or change it. Based on the Forza Mod Tool by JXRDN and Draff.";
            theme::page_header(ui, "Animation Swap", text, |ui| {
                if command(ui, icon::FOLDER_OPEN, "Open", "A car ZIP or a carclips_*.clipd", true)
                    && let Some(path) = kit::pick("Car ZIP or animations", FILES)
                {
                    self.open(&ui.ctx().clone(), shared, path);
                }
                if command(ui, icon::FLOPPY_DISK_BACK, "Save As", "Writes a new file. The opened one stays", self.car.is_some())
                    && let Some((car, history)) = &mut self.car
                {
                    let (name, kind) = match &car.source {
                        Source::Zip(path, _) => (kit::file_name(path), "zip"),
                        other => (other.name(), "clipd"),
                    };
                    if let Some(path) = kit::pick_save(&name, "Car", kind) {
                        match save(car, &path) {
                            Ok(()) => {
                                history.dirty = false;
                                shared.saved(&path);
                            }
                            Err(e) => shared.error(e),
                        }
                    }
                }
                if let Some((car, history)) = &mut self.car {
                    history.buttons(ui, &mut car.clips);
                }
                theme::separator(ui);
                if command(ui, icon::EXPORT, "Skeleton to JSON", "Writes the bones of a .skeld file as text", true) {
                    to_json(shared);
                }
                if command(ui, icon::FILE_ARROW_UP, "JSON to skeleton", "Makes a .skeld file of an exported and edited text", true) {
                    from_json(shared);
                }
            });
            if self.car.is_none() {
                let rect = ui.available_rect_before_wrap();
                let hint = "Animations of other cars are not included: open their ZIP as the other car.";
                return theme::empty_state(ui, rect, icon::FILM_STRIP, "No car open", "Open a car ZIP or a .clipd file", hint);
            }
            kit::columns(ui, &[1.0, 1.0], |ui, i| if i == 0 { self.own(ui, shared) } else { self.other(ui, shared) });
        });
        self.ends_window(&ui.ctx().clone(), shared);
    }
}
