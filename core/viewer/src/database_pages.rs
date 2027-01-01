//! The menu "Forza Mod Tool": car editor, database browser and merging mods into a new version.

use crate::{
    app::Shared,
    kit::{self, ToolPage},
    theme::{self, Kind, caption, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Sense, Ui, vec2};
use egui_phosphor::regular as icon;
use torqsmith_formats::strings::StringTable;
use torqsmith_gamedb::{
    upgrades::UpgradeId,
    Column, Database, PAGE_SIZE, Page, Request,
    cars::{Car, Engine, Fitment, Power},
    extras::{BODY_PARTS, Bucket, Drive, Geometry},
    handling::Suspension,
    names,
    browse::Object,
    Value, kind_of, parse_value, show,
};
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
};

pub(crate) const FILES: &[&str] = &["slt", "sqlite", "db"];

/// The open database; the car editor and the browser work on the same copy.
#[derive(Default)]
pub struct Shop {
    pub database: Option<Database>,
    /// Counts up with every change, so pages know when to read again
    version: u64,
}

impl Shop {
    pub(crate) fn version(&self) -> u64 {
        self.version
    }
    pub(crate) fn replace(&mut self, database: Database) {
        self.database = Some(database);
        self.version += 1;
    }
    /// Runs a change; a mistake is shown and changes nothing.
    pub(crate) fn change<T>(shared: &mut Shared, done: &str, work: impl FnOnce(&mut Database) -> torqsmith_gamedb::Result<T>) -> Option<T> {
        let database = shared.shop.database.as_mut()?;
        match work(database) {
            Ok(value) => {
                shared.shop.version += 1;
                if !done.is_empty() {
                    shared.status = done.into();
                }
                Some(value)
            }
            Err(e) => {
                shared.error(e.0);
                None
            }
        }
    }
}

/// Runs a change for several cars. A car it does not fit stays as it is, and the status names the reason.
fn each<T>(shared: &mut Shared, cars: &[i64], done: &str, work: impl Fn(&mut Database, i64) -> torqsmith_gamedb::Result<T>) -> bool {
    let Some(database) = shared.shop.database.as_mut() else { return false };
    let mut problems = Vec::new();
    for car in cars {
        if let Err(e) = work(database, *car) {
            problems.push(e.0);
        }
    }
    shared.shop.version += 1;
    let fine = cars.len() - problems.len();
    match problems.first() {
        None if cars.len() == 1 => shared.status = done.into(),
        None => shared.status = format!("{done} ({fine} cars)"),
        Some(e) if fine == 0 => shared.error(e.clone()),
        Some(e) => shared.status = format!("{done} ({fine} of {} cars; the others: {e})", cars.len()),
    }
    fine > 0
}

pub(crate) fn open(shared: &mut Shared, path: &Path) {
    match Database::open(path) {
        Ok(database) => {
            shared.shop.replace(database);
            shared.status = format!("Opened a working copy of {}. The original is not changed.", kit::file_name(path));
        }
        Err(e) => shared.error(e.0),
    }
}

/// Open, reference and export: the same on both pages
fn commands(ui: &mut Ui, shared: &mut Shared) {
    let keys = kit::file_keys(ui);
    if (theme::button(ui, icon::FOLDER_OPEN, "Open Database", Kind::Ghost).on_hover_text("gamedbRC as .sqlite, or the .slt of FH2").clicked() || keys.open)
        && let Some(path) = kit::pick("Database", FILES)
    {
        open(shared, &path);
    }
    let ready = shared.shop.database.is_some();
    if (kit::command(ui, icon::EXPORT, "Export", "Write the changed database to a new file", ready) || keys.save && ready)
        && let Some(database) = &mut shared.shop.database
    {
        let name = database.source.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        if let Some(path) = kit::pick_save(&format!("{name}_modified.sqlite"), "Database", "sqlite") {
            match database.export(&path) {
                Ok(()) => shared.saved(&path),
                Err(e) => shared.error(e.0),
            }
        }
    }
    let known = shared.shop.database.as_ref().is_some_and(Database::has_reference);
    let hint = "An untouched database of the same version, to restore cars from";
    if kit::command(ui, if known { icon::CHECK } else { icon::GIT_DIFF }, "Reference", hint, ready)
        && let Some(path) = kit::pick("Untouched database", FILES)
    {
        Shop::change(shared, "The reference is ready. Cars can be restored now.", |db| db.set_reference(&path));
    }
    if let Some(database) = &shared.shop.database {
        theme::separator(ui);
        let state = if database.changed { "Not exported yet" } else { "" };
        kit::status(ui, &kit::file_name(&database.source), state);
    }
}

pub(crate) fn nothing_open(ui: &mut Ui) {
    let area = ui.available_rect_before_wrap();
    theme::empty_state(
        ui,
        area,
        icon::DATABASE,
        "No database open",
        "Open a decrypted gamedbRC .sqlite, or the gamedbRC.slt of Forza Horizon 2",
        "The databases of FH5, FH6 and Forza Motorsport are encrypted. Decrypt a copy with the original Forza Mod Tool on Windows first.",
    );
}

// ---------------------------------------------------------------- cars

#[derive(Default)]
pub struct CarsPage {
    version: u64,
    cars: Vec<Car>,
    engines: Vec<Engine>,
    motors: Vec<Engine>,
    filter: String,
    drive: Option<Drive>,
    hidden_only: bool,
    kit_only: bool,
    changed_only: bool,
    selected: Option<i64>,
    /// Everything a change applies to, the selected car included
    chosen: BTreeSet<i64>,
    /// What each car was built with
    drives: HashMap<i64, Drive>,
    kits: BTreeSet<i64>,
    changed: Option<(u64, BTreeSet<i64>)>,
    buckets: Vec<Bucket>,
    bucket: Option<i64>,
    release: Option<String>,
    parts: [Option<i64>; 5],
    /// Numbers of these parts, as the carbin names them
    part_ids: [Vec<UpgradeId>; 5],
    geometry: Option<Geometry>,
    offsets: Option<[f64; 4]>,
    /// A file with cars that would change others, and what differs
    question: Option<(PathBuf, Vec<String>)>,
    engine_filter: String,
    make: String,
    kind: String,
    show_motors: bool,
    engine: Option<i64>,
    fitted: Vec<(i64, bool)>,
    bodies: Vec<i64>,
    body: usize,
    /// Texts of the eight lists of wheel choices
    fitment: [String; 8],
    power: Power,
    loaded: Option<(i64, usize, u64)>,
    price: i64,
    /// Steering angle for drifting, in degrees
    angle: f64,
}

const LISTS: [(&str, &str); 8] = [
    ("Rim sizes front", "inches"),
    ("Rim sizes rear", "inches"),
    ("Tire widths front", "mm"),
    ("Tire widths rear", "mm"),
    ("Tire profile front", "offset"),
    ("Tire profile rear", "offset"),
    ("Track width front", "mm per side"),
    ("Track width rear", "mm per side"),
];

fn numbers(text: &str) -> Result<Vec<f64>, String> {
    text.split([' ', ';', ',']).filter(|p| !p.is_empty()).map(|p| p.parse().map_err(|_| format!("\"{p}\" is not a number"))).collect()
}

impl CarsPage {
    fn refresh(&mut self, shared: &mut Shared) {
        if self.angle == 0.0 {
            self.angle = 50.0;
        }
        let Some(db) = &shared.shop.database else { return };
        if self.version != shared.shop.version || self.cars.is_empty() {
            self.version = shared.shop.version;
            match (db.cars(), db.engines(), db.motors()) {
                (Ok(cars), Ok(engines), Ok(motors)) => (self.cars, self.engines, self.motors) = (cars, engines, motors),
                (Err(e), ..) | (_, Err(e), _) | (.., Err(e)) => {
                    shared.shop.database = None;
                    return shared.error(format!("This database has another layout: {e}"));
                }
            }
            self.cars.retain(|c| !names::is_opening_drive(c.id, &c.media));
            self.drives = self.cars.iter().filter_map(|c| Some((c.id, db.drive(c.id, &c.media, c.electric).ok()?))).collect();
            self.kits = db.cars_with_kit().unwrap_or_default();
            self.buckets = db.buckets().unwrap_or_default();
            self.selected = self.selected.filter(|s| self.cars.iter().any(|c| c.id == *s)).or(self.cars.first().map(|c| c.id));
            self.chosen.retain(|s| self.cars.iter().any(|c| c.id == *s));
        }
        if self.changed_only
            && self.changed.as_ref().is_none_or(|c| c.0 != self.version)
            && let Some(db) = &mut shared.shop.database
        {
            self.changed = Some((self.version, db.changed_cars().unwrap_or_default()));
        }
        let Some(db) = &shared.shop.database else { return };
        let Some(car) = self.selected else { return };
        self.chosen.insert(car);
        if self.loaded == Some((car, self.body, self.version)) {
            return;
        }
        let electric = self.cars.iter().any(|c| c.id == car && c.electric);
        if self.loaded.is_none_or(|l| l.0 != car) {
            (self.body, self.show_motors) = (0, electric);
            self.price = self.cars.iter().find(|c| c.id == car).map_or(0, |c| c.price);
        }
        self.fitted = db.fitted(car, electric).unwrap_or_default();
        self.bodies = db.bodies(car).unwrap_or_default();
        let own = self.fitted.first().map(|f| f.0);
        let chosen = if electric { self.power.motor } else { self.power.engine };
        let chosen = chosen.filter(|c| self.fitted.iter().any(|f| f.0 == *c)).or(own);
        self.power = db.power(car, chosen.filter(|_| !electric), chosen.filter(|_| electric)).unwrap_or_default();
        if let Some(body) = self.bodies.get(self.body) {
            let mut fitment = db.fitment(car, *body).unwrap_or_default();
            let text = |l: &mut Vec<f64>| l.iter().map(f64::to_string).collect::<Vec<_>>().join("  ");
            self.fitment = fitment.lists().map(text);
            self.parts = db.body_parts(car, *body).unwrap_or_default();
            self.part_ids = ["FrontBumper", "RearBumper", "SideSkirts", "Hood", "RearWing"].map(|k| db.upgrade_ids(car, k).unwrap_or_default().into_iter().filter(|i| i.body == *body || i.body == 0).collect());
            self.geometry = db.geometry(car, *body).unwrap_or_default();
        }
        self.bucket = db.bucket(car).unwrap_or_default();
        self.release = db.release_date(car).unwrap_or_default();
        self.offsets = db.track_offsets(car).unwrap_or_default();
        self.loaded = Some((car, self.body, self.version));
    }

    fn list(&mut self, ui: &mut Ui) {
        kit::search_field(ui, &mut self.filter, "Search a car: Supra, NIS, 1998");
        ui.horizontal_wrapped(|ui| {
            let kinds = [
                (None, "All drives"), (Some(Drive::Combustion), "Combustion"), (Some(Drive::Electric), "Electric"),
                (Some(Drive::MadeElectric), "Made electric"), (Some(Drive::MadeCombustion), "Made combustion"),
            ];
            let shown = kinds.iter().find(|k| k.0 == self.drive).map_or("", |k| k.1);
            egui::ComboBox::from_id_salt("drive").selected_text(shown).show_ui(ui, |ui| {
                for (value, name) in kinds {
                    ui.selectable_value(&mut self.drive, value, name);
                }
            });
            ui.checkbox(&mut self.hidden_only, "Not in the Autoshow");
            ui.checkbox(&mut self.kit_only, "With kit").on_hover_text("Cars whose ready-made tune has a widebody kit");
            ui.checkbox(&mut self.changed_only, "Changed").on_hover_text("Cars that differ from the reference, or from the opened file");
        });
        let filter = self.filter.to_lowercase();
        let fits = |c: &&Car| {
            let text = format!("{} {} {} {}", c.media, names::friendly(&c.media), names::year(c.id, &c.media, c.year), c.engine).to_lowercase();
            filter.split_whitespace().all(|w| text.contains(w))
                && self.drive.is_none_or(|d| self.drives.get(&c.id) == Some(&d))
                && (!self.hidden_only || !c.autoshow)
                && (!self.kit_only || self.kits.contains(&c.id))
                && (!self.changed_only || self.changed.as_ref().is_some_and(|l| l.1.contains(&c.id)))
        };
        let shown: Vec<&Car> = self.cars.iter().filter(fits).collect();
        ui.horizontal(|ui| {
            let count = if self.chosen.len() > 1 { format!("{} of {} cars chosen", self.chosen.len(), shown.len()) } else { format!("{} cars", shown.len()) };
            ui.label(RichText::new(count).size(11.0));
            if theme::sized_button(ui, "", "All", Kind::Ghost, vec2(40.0, 20.0)).on_hover_text("Choose every car of the list, to change them together").clicked() {
                self.chosen = shown.iter().map(|c| c.id).collect();
                self.selected = self.selected.filter(|s| self.chosen.contains(s)).or(shown.first().map(|c| c.id));
            }
            if self.chosen.len() > 1 && theme::sized_button(ui, "", "One", Kind::Ghost, vec2(40.0, 20.0)).clicked() {
                self.chosen = self.selected.into_iter().collect();
            }
        });
        let (mut clicked, more) = (None, ui.input(|i| i.modifiers.command));
        ScrollArea::vertical().id_salt("cars").auto_shrink(false).show_rows(ui, 40.0, shown.len(), |ui, rows| {
            for car in &shown[rows] {
                let kind = match self.drives.get(&car.id) {
                    Some(Drive::Electric) => "  Electric",
                    Some(Drive::MadeElectric) => "  Made electric",
                    Some(Drive::MadeCombustion) => "  Made combustion",
                    _ => "",
                };
                let detail = format!("{}{kind}  {}", names::year(car.id, &car.media, car.year), car.engine);
                let response = kit::list_row(ui, self.chosen.contains(&car.id), &names::friendly(&car.media), &detail);
                if response.on_hover_text(format!("{} (ID {}). Hold Command or Ctrl to choose several", car.media, car.id)).clicked() {
                    clicked = Some(car.id);
                }
            }
        });
        match clicked {
            Some(id) if more && self.chosen.contains(&id) && self.chosen.len() > 1 => {
                self.chosen.remove(&id);
                self.selected = self.selected.filter(|s| *s != id).or(self.chosen.first().copied());
            }
            Some(id) => {
                if !more {
                    self.chosen.clear();
                }
                self.chosen.insert(id);
                self.selected = Some(id);
            }
            None => {}
        }
    }

    fn engine_list(&mut self, ui: &mut Ui, shared: &mut Shared, car: &Car) {
        let cars: Vec<i64> = self.chosen.iter().copied().collect();
        ui.label(strong("Engines and motors", 15.0));
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.show_motors, false, "Engines");
            ui.selectable_value(&mut self.show_motors, true, "Electric motors");
        });
        kit::search_field(ui, &mut self.engine_filter, "V10, Porsche, 2JZ");
        let all = if self.show_motors { &self.motors } else { &self.engines };
        let mut makes: Vec<&str> = all.iter().filter_map(|e| e.media.split('_').next()).collect();
        makes.sort_unstable();
        makes.dedup();
        let mut kinds: Vec<&str> = all.iter().map(|e| e.kind.as_str()).collect();
        kinds.sort_unstable();
        kinds.dedup();
        ui.horizontal(|ui| {
            for (id, value, list, any) in [("make", &mut self.make, makes, "All makes"), ("kind", &mut self.kind, kinds, "All types")] {
                let shown = if value.is_empty() { any.to_owned() } else { value.clone() };
                egui::ComboBox::from_id_salt(id).selected_text(shown).show_ui(ui, |ui| {
                    ui.selectable_value(value, String::new(), any);
                    for entry in list {
                        ui.selectable_value(value, entry.to_owned(), entry);
                    }
                });
            }
        });
        let filter = self.engine_filter.to_lowercase();
        let fits = |e: &&Engine| {
            let text = format!("{} {} {}", e.media, e.name, e.kind).to_lowercase();
            filter.split_whitespace().all(|w| text.contains(w))
                && (self.make.is_empty() || e.media.split('_').next() == Some(&self.make))
                && (self.kind.is_empty() || e.kind == self.kind)
        };
        let shown: Vec<&Engine> = all.iter().filter(fits).collect();
        let ids: Vec<i64> = shown.iter().map(|e| e.id).collect();
        let height = (ui.available_height() - 280.0).max(120.0);
        let mut chosen = None;
        ScrollArea::vertical().id_salt("engines").max_height(height).auto_shrink(false).show_rows(ui, 40.0, shown.len(), |ui, rows| {
            for e in &shown[rows] {
                let there = self.fitted.iter().any(|f| f.0 == e.id) && self.show_motors == car.electric;
                let name = if e.name.is_empty() { &e.media } else { &e.name };
                let detail = format!("{}  {}  {:.0}{}", e.kind, e.media, e.power, if there { "  on this car" } else { "" });
                if kit::list_row(ui, self.engine == Some(e.id), name, &detail).clicked() {
                    chosen = Some(e.id);
                }
            }
        });
        if chosen.is_some() {
            self.engine = chosen;
        }
        let motors = self.show_motors;
        let engine = self.engine.filter(|e| ids.contains(e));
        ui.add_enabled_ui(engine.is_some(), |ui| {
            ui.horizontal_wrapped(|ui| {
                if theme::button(ui, icon::STAR, if motors { "Convert to electric" } else { "Set as stock" }, Kind::Accent).clicked()
                    && let Some(e) = engine
                {
                    if motors {
                        each(shared, &cars, "The car is electric now.", |db, car| db.convert_to_electric(car, e));
                    } else if cars.len() > 1 {
                        each(shared, &cars, "The stock engine was changed.", |db, car| db.set_stock_engine(car, e));
                    } else if let Some(text) = Shop::change(shared, "", |db| db.set_stock_engine(car.id, e)) {
                        shared.status = text;
                    }
                }
                if theme::button(ui, icon::PLUS, "Add as swap", Kind::Standard).clicked()
                    && let Some(e) = engine
                {
                    each(shared, &cars, "The swap was added.", |db, car| db.add_swaps(car, motors, &[e]));
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            let hint = "Choose a make or a type above to add only those";
            if theme::button(ui, icon::PLUS_CIRCLE, &format!("Add all {} shown", ids.len()), Kind::Standard).on_hover_text(hint).clicked() {
                each(shared, &cars, "The swaps were added.", |db, car| db.add_swaps(car, motors, &ids));
            }
        });
        ui.horizontal(|ui| {
            if !motors {
                let hint = "Writes the car an engine comes from in front of its name, so swaps are easy to tell apart in the game";
                if kit::command(ui, icon::TAG, "Name by car", hint, true)
                    && let Some(count) = Shop::change(shared, "", |db| db.name_stock_engines(false))
                {
                    shared.status = format!("{count} engines have the name of their car now.");
                }
                if kit::command(ui, icon::ARROW_COUNTER_CLOCKWISE, "Original names", "Takes the names of the cars away again", true)
                    && let Some(count) = Shop::change(shared, "", |db| db.name_stock_engines(true))
                {
                    shared.status = format!("{count} engines have their original name.");
                }
            }
        });
        ui.label(strong("On this car", 13.0));
        let mut remove = None;
        ScrollArea::vertical().id_salt("fitted").auto_shrink(false).show(ui, |ui| {
            for (id, stock) in &self.fitted {
                let list = if car.electric { &self.motors } else { &self.engines };
                let name = list.iter().find(|e| e.id == *id).map_or("?", |e| if e.name.is_empty() { &e.media } else { &e.name });
                ui.horizontal(|ui| {
                    if !stock && theme::sized_button(ui, icon::X, "", Kind::Ghost, vec2(22.0, 20.0)).on_hover_text("Remove").clicked() {
                        remove = Some(*id);
                    }
                    ui.label(format!("{name}{}", if *stock { "  (stock)" } else { "" }));
                });
            }
        });
        if let Some(id) = remove {
            Shop::change(shared, "The swap was removed.", |db| db.remove_swap(car.id, car.electric, id));
        }
    }

    /// Reads cars from a file. Rows that other cars use as well are only replaced after a question.
    fn take(&mut self, shared: &mut Shared, path: &Path, replace: bool) {
        let Some(done) = Shop::change(shared, "", |db| db.import_cars(path, replace)) else { return };
        if done.conflicts.is_empty() {
            shared.status = format!("{} cars were taken over: {} rows removed, {} added.", done.cars, done.removed, done.added);
            self.question = None;
        } else {
            self.question = Some((path.to_owned(), done.conflicts));
        }
    }

    fn ask(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let Some((path, conflicts)) = self.question.clone() else { return };
        ui.label(strong(format!("{} shared values differ", conflicts.len()), 15.0));
        caption(ui, "Other cars use these as well, for example an engine. Nothing was changed yet.", 12.0);
        ui.label(RichText::new(conflicts.iter().take(12).cloned().collect::<Vec<_>>().join(", ")).size(11.0));
        ui.horizontal(|ui| {
            if theme::button(ui, icon::CHECK, "Replace them for all cars", Kind::Accent).clicked() {
                self.take(shared, &path, true);
            }
            if theme::button(ui, "", "Cancel", Kind::Standard).clicked() {
                self.question = None;
            }
        });
        theme::line(ui);
    }

    fn details(&mut self, ui: &mut Ui, shared: &mut Shared, car: &Car) {
        let cars: Vec<i64> = self.chosen.iter().copied().collect();
        ScrollArea::vertical().id_salt("details").auto_shrink(false).show(ui, |ui| {
            self.ask(ui, shared);
            ui.horizontal(|ui| {
                ui.label(strong(names::friendly(&car.media), 17.0));
                let hint = "Choose a folder or the game folder with pictures of the cars. Without it, the folder of the game from the settings is used";
                if theme::button(ui, icon::IMAGE, "", Kind::Ghost).on_hover_text(hint).clicked()
                    && let Some(folder) = rfd::FileDialog::new().set_title("Folder with pictures of the cars").pick_folder()
                {
                    shared.settings.thumbnails = folder.display().to_string();
                }
                if !shared.settings.thumbnails.is_empty() && theme::button(ui, icon::X, "", Kind::Ghost).on_hover_text("Use the game folder again").clicked() {
                    shared.settings.thumbnails.clear();
                }
            });
            let folder = shared.settings.thumbnail_folder();
            if let Some(picture) = shared.thumbnails.get(ui.ctx(), folder, car.id, &car.media) {
                ui.add(egui::Image::new(&picture).max_size(vec2(ui.available_width().min(420.0), 200.0)).corner_radius(8.0));
            }
            caption(ui, format!("{}, ID {}", car.media, car.id), 11.0);
            if cars.len() > 1 {
                ui.label(RichText::new(format!("Changes apply to all {} chosen cars. This one is the template.", cars.len())).color(palette(ui).text));
            }
            ui.horizontal_wrapped(|ui| {
                let mut available = car.autoshow;
                if ui.checkbox(&mut available, "Available in the Autoshow").changed() {
                    Shop::change(shared, "Changed.", |db| db.set_autoshow(&cars, available));
                }
                ui.label("Price");
                kit::integer(ui, &mut self.price, 90.0);
                if theme::button(ui, "", "Set", Kind::Standard).clicked() {
                    let price = self.price;
                    Shop::change(shared, "The price was changed.", |db| db.set_price(Some(&cars), price));
                }
            });
            if !self.buckets.is_empty() {
                kit::row(ui, 150.0, "Category", |ui| {
                    let name = |id: Option<i64>| self.buckets.iter().find(|b| Some(b.id) == id).map_or("None", |b| &b.name);
                    let mut new = self.bucket;
                    ui.add_enabled_ui(self.bucket.is_some(), |ui| {
                        egui::ComboBox::from_id_salt("bucket").width(200.0).selected_text(name(new)).show_ui(ui, |ui| {
                            for bucket in self.buckets.iter().filter(|b| !b.group) {
                                ui.selectable_value(&mut new, Some(bucket.id), &bucket.name).on_hover_text(format!("ID {}", bucket.id));
                            }
                        });
                    });
                    if new != self.bucket
                        && let Some(bucket) = new
                    {
                        Shop::change(shared, "The category was changed.", |db| db.set_bucket(&cars, bucket));
                    }
                });
            }
            if let Some(date) = self.release.clone() {
                kit::row(ui, 150.0, "Release date", |ui| {
                    ui.label(if date.is_empty() { "None, the car is there already" } else { &date });
                    if !date.is_empty() && theme::button(ui, icon::X, "Remove", Kind::Ghost).on_hover_text("Only changes the date in this file. Cars you do not own stay locked").clicked() {
                        Shop::change(shared, "The release date was removed.", |db| db.set_released(&cars, true));
                    }
                    if date.is_empty() && theme::button(ui, icon::ARROW_COUNTER_CLOCKWISE, "", Kind::Ghost).on_hover_text("Puts the date of the opened file back").clicked()
                        && let Some(count) = Shop::change(shared, "", |db| db.set_released(&cars, false))
                    {
                        shared.status = if count == 0 { "There was no date in the opened file.".into() } else { "The release date is back.".into() };
                    }
                });
            }
            ui.horizontal_wrapped(|ui| {
                let known = shared.shop.database.as_ref().is_some_and(Database::has_reference);
                if kit::command(ui, icon::ARROW_COUNTER_CLOCKWISE, "Restore", if known { "Puts everything of the chosen cars back to the reference" } else { "Puts everything of the chosen cars back to how it was in the opened file. With Reference it goes back to the game" }, true) {
                    each(shared, &cars, "Restored.", |db, car| db.restore(car));
                }
                if theme::button(ui, icon::SHARE_NETWORK, "Share", Kind::Ghost).on_hover_text("A small file with the chosen cars and everything they need, for other people").clicked()
                    && let Some(path) = kit::pick_save(&format!("{}.sqlite", car.media), "Cars", "sqlite")
                    && let Some(done) = Shop::change(shared, "", |db| db.export_cars(&cars, &path))
                {
                    shared.saved(&path);
                    shared.status = format!("{} cars with {} rows were written.", done.cars, done.added);
                }
                if theme::button(ui, icon::DOWNLOAD_SIMPLE, "Get cars", Kind::Ghost).on_hover_text("Puts the cars of such a file into this database").clicked()
                    && let Some(path) = kit::pick("Cars", FILES)
                {
                    self.take(shared, &path, false);
                }
            });
            ui.collapsing("All cars", |ui| {
                ui.horizontal_wrapped(|ui| {
                    if theme::button(ui, "", "All cars 1 CR", Kind::Standard).clicked() {
                        Shop::change(shared, "Every car costs 1 CR.", |db| db.set_price(None, 1));
                    }
                    if theme::button(ui, "", "Original prices", Kind::Standard).on_hover_text("Those of the opened file").clicked()
                        && let Some(count) = Shop::change(shared, "", Database::revert_prices)
                    {
                        shared.status = format!("{count} prices are back.");
                    }
                    for (show, name) in [(true, "Show Forza Editions"), (false, "Hide Forza Editions")] {
                        if theme::button(ui, "", name, Kind::Standard).on_hover_text("In the Autoshow").clicked()
                            && let Some(count) = Shop::change(shared, "", |db| db.set_editions_available(show))
                        {
                            shared.status = format!("{count} Forza Edition cars were changed.");
                        }
                    }
                });
            });
            theme::line(ui);

            ui.label(strong("Power", 15.0));
            let list = if car.electric { &self.motors } else { &self.engines };
            let name = |id: Option<i64>| list.iter().find(|e| Some(e.id) == id).map_or("None", |e| if e.name.is_empty() { &e.media } else { &e.name });
            let mut chosen = if car.electric { self.power.motor } else { self.power.engine };
            let before = chosen;
            egui::ComboBox::from_id_salt("power-engine").width(240.0).selected_text(name(chosen)).show_ui(ui, |ui| {
                for (id, _) in &self.fitted {
                    ui.selectable_value(&mut chosen, Some(*id), name(Some(*id)));
                }
            });
            if chosen != before {
                let (engine, motor) = if car.electric { (None, chosen) } else { (chosen, None) };
                self.power = Power { engine, motor, ..Power::default() };
                self.loaded = None;
            }
            let power = &mut self.power;
            for (label, value, step, hint) in [
                ("Redline RPM", &mut power.redline, 50.0, "Every camshaft, up to the end of its torque curve"),
                ("Engine mass (kg)", &mut power.engine_mass, 1.0, "Shared by every car with this engine"),
                ("Boost drop-off scale", &mut power.boost_drop, 0.01, "Largest turbo; the second value keeps its ratio"),
                ("EV torque scale", &mut power.motor_torque, 0.01, "Largest motor upgrade; smaller ones are spread evenly"),
                ("Weight at the front", &mut power.weight_balance, 0.005, "Level 2 weight reduction of this car"),
            ] {
                if let Some(value) = value {
                    kit::row(ui, 150.0, label, |ui| ui.add(egui::DragValue::new(value).speed(step).max_decimals(4)).on_hover_text(hint));
                }
            }
            if theme::button(ui, icon::LIGHTNING, "Apply power", Kind::Standard).clicked() {
                let power = self.power.clone();
                Shop::change(shared, "The power settings were written.", |db| db.set_power(car.id, &power));
            }
            theme::line(ui);

            ui.label(strong("Wheels and fitment", 15.0));
            if self.bodies.len() > 1 {
                ui.horizontal_wrapped(|ui| {
                    for i in 0..self.bodies.len() {
                        let name = if i == 0 { "Stock body".into() } else { format!("Widebody {i}") };
                        ui.selectable_value(&mut self.body, i, name);
                    }
                });
            }
            caption(ui, "Choices in the upgrade menu, separated by spaces. The size from the factory is always offered.", 11.0);
            for ((label, unit), text) in LISTS.iter().zip(&mut self.fitment) {
                kit::row(ui, 150.0, label, |ui| {
                    let width = (ui.available_width() - 80.0).max(80.0);
                    kit::text_field(ui, text, width, "none");
                    ui.label(RichText::new(*unit).size(11.0).color(palette(ui).secondary));
                });
            }
            if theme::button(ui, icon::TIRE, "Apply fitment", Kind::Standard).clicked()
                && let Some(body) = self.bodies.get(self.body).copied()
            {
                let mut fitment = Fitment::default();
                let read = fitment.lists().into_iter().zip(&self.fitment).try_for_each(|(list, text)| numbers(text).map(|n| *list = n));
                match read {
                    Ok(()) if cars.len() > 1 => {
                        each(shared, &cars, "The choices were added.", |db, car| {
                            let Some(body) = db.bodies(car)?.first().copied() else { return db.fitment(car, car * 1000).map(|_| 0) };
                            let (mut new, mut all) = (fitment.clone(), db.fitment(car, body)?);
                            all.lists().into_iter().zip(new.lists()).for_each(|(own, more)| own.append(more));
                            db.set_fitment(car, body, all)
                        });
                    }
                    Ok(()) => {
                        if let Some(count) = Shop::change(shared, "", |db| db.set_fitment(car.id, body, fitment)) {
                            shared.status = format!("{count} lists were changed.");
                        }
                    }
                    Err(e) => shared.error(e),
                }
            }
            if cars.len() > 1 {
                caption(ui, "With several cars, these choices are added to the stock body of each; its own stay.", 11.0);
            }
            ui.horizontal_wrapped(|ui| {
                if theme::button(ui, icon::ARROW_COUNTER_CLOCKWISE, "Reset fitment", Kind::Ghost).on_hover_text("Rims, tires and track widths of the reference, or of the opened file").clicked() {
                    let body = self.body;
                    each(shared, &cars, "The fitment is back.", |db, car| {
                        let bodies = db.bodies(car)?;
                        db.reset_fitment(car, *bodies.get(body).or(bodies.first()).unwrap_or(&(car * 1000)))
                    });
                }
                let hint = "Gives every track width its own entry with its size. Then add the names to Upgrades.str of the game, in each language you need";
                if theme::button(ui, icon::TEXT_AA, "Name track widths", Kind::Ghost).on_hover_text(hint).clicked()
                    && let Some(texts) = Shop::change(shared, "", |db| db.name_track_widths(&cars))
                {
                    name_widths(shared, &texts);
                }
            });
            if let Some(offsets) = self.offsets.as_mut().filter(|_| cars.len() == 1) {
                ui.label("Direct track offsets (mm)");
                ui.horizontal_wrapped(|ui| {
                    for (value, hint) in offsets.iter_mut().zip(["Front", "Rear", "Front with the upgrade", "Rear with the upgrade"]) {
                        ui.add(egui::DragValue::new(value).range(-1000.0..=1000.0).speed(0.5).max_decimals(3)).on_hover_text(hint);
                    }
                    let values = *offsets;
                    if theme::button(ui, "", "Set", Kind::Standard).clicked() {
                        Shop::change(shared, "The offsets were written.", |db| db.set_track_offsets(car.id, values));
                    }
                });
            }
            let body = self.bodies.get(self.body).copied().unwrap_or(car.id * 1000);
            if let Some(geometry) = self.geometry.as_mut().filter(|_| cars.len() == 1) {
                ui.collapsing("Wheelbase", |ui| {
                    let field = |ui: &mut Ui, name: &str, value: &mut f64, hint: &str| {
                        kit::row(ui, 150.0, name, |ui| ui.add(egui::DragValue::new(value).speed(0.001).max_decimals(6).suffix(" m")).on_hover_text(hint));
                    };
                    field(ui, "Wheelbase", &mut geometry.wheelbase, "Distance between the axles");
                    field(ui, "Position along the car", &mut geometry.position, "Middle of the wheelbase, seen from the middle of the model");
                    if let Some([front, rear]) = &mut geometry.track {
                        field(ui, "Model track front", front, "Only for this added kit");
                        field(ui, "Model track rear", rear, "Only for this added kit");
                    }
                    let new = *geometry;
                    if theme::button(ui, "", "Set", Kind::Standard).clicked() {
                        Shop::change(shared, "The wheelbase was written.", |db| db.set_geometry(car.id, body, &new));
                    }
                });
            }
            if cars.len() == 1 && self.parts.iter().any(Option::is_some) {
                ui.collapsing("Body parts", |ui| {
                    caption(ui, "Places for more parts in the upgrade menu. The models have to be in the car's files, with the upgrade ID shown here in the carbin. Click an ID to copy it.", 11.0);
                    for (kind, count) in self.parts.iter().enumerate() {
                        let Some(count) = count else { continue };
                        kit::row(ui, 150.0, BODY_PARTS[kind].2, |ui| {
                            ui.label(count.to_string());
                            if theme::sized_button(ui, icon::PLUS, "", Kind::Ghost, vec2(24.0, 22.0)).on_hover_text("Add one").clicked() {
                                Shop::change(shared, "A part was added.", |db| db.add_body_part(car.id, body, kind));
                            }
                            if theme::sized_button(ui, icon::MINUS, "", Kind::Ghost, vec2(24.0, 22.0)).on_hover_text("Remove the last one that was added").clicked() {
                                Shop::change(shared, "The part was removed.", |db| db.remove_body_part(car.id, body, kind));
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            for i in &self.part_ids[kind] {
                                let name = if i.stock { "Stock".to_owned() } else { format!("Level {}", i.level) };
                                if ui.small_button(format!("{name}  {}", i.id)).on_hover_text("Copy this upgrade ID").clicked() {
                                    ui.ctx().copy_text(i.id.to_string());
                                    shared.status = format!("Copied {}.", i.id);
                                }
                            }
                        });
                    }
                });
            }
            theme::line(ui);

            ui.label(strong("Drivetrain", 15.0));
            ui.horizontal_wrapped(|ui| {
                for (front, name) in [(false, "Add RWD option"), (true, "Add FWD option")] {
                    if theme::button(ui, icon::PLUS, name, Kind::Standard).clicked() {
                        each(shared, &cars, "The drivetrain can be bought now.", |db, car| db.add_drive(car, front));
                    }
                }
                if theme::button(ui, icon::GEAR_SIX, "Six gears for an electric car", Kind::Standard).on_hover_text("The gearbox of a combustion car with its upgrades; the car stays electric").clicked() {
                    each(shared, &cars, "The car has six gears now.", |db, car| db.fit_manual(car));
                }
            });
            theme::line(ui);
            ui.label(strong("Tires and stance", 15.0));
            caption(ui, "Each button changes the chosen cars only. Restore puts everything back to the reference, or to the file as you opened it.", 11.0);
            ui.horizontal_wrapped(|ui| {
                if theme::button(ui, icon::TIRE, "Whitewalls and vintage set", Kind::Standard).on_hover_text("Replaces the tires of this car").clicked() {
                    each(shared, &cars, "The vintage tires can be chosen now.", |db, car| db.add_whitewalls(car));
                }
                if theme::button(ui, icon::TIRE, "Forza Edition tire set", Kind::Standard).on_hover_text("Adds the tires of the special editions").clicked() {
                    each(shared, &cars, "The tires were added.", |db, car| db.add_edition_tires(car));
                }
                if theme::button(ui, icon::ARROW_LINE_UP, "Lift kit", Kind::Standard).on_hover_text("The rally suspension can go 20 inches higher").clicked() {
                    each(shared, &cars, "The rally suspension goes higher now.", |db, car| db.lift(car));
                }
                if theme::button(ui, icon::GAUGE, "Enhanced handling", Kind::Standard).on_hover_text("Race grip, springs and downforce, scaled to the weight of the car. FH6 only").clicked() {
                    each(shared, &cars, "The handling was improved.", |db, car| db.improve_handling(car));
                }
                if theme::button(ui, icon::ARROW_COUNTER_CLOCKWISE, "Undo handling", Kind::Ghost).on_hover_text("Grip, suspension, bars and tires of the opened file").clicked() {
                    each(shared, &cars, "The handling is back.", |db, car| db.revert_handling(car));
                }
            });
            ui.label("Remove the suspension limit");
            ui.horizontal_wrapped(|ui| {
                if theme::button(ui, icon::ARROW_LINE_DOWN, "Race", Kind::Standard).on_hover_text("The race suspension can go down to the ground").clicked() {
                    each(shared, &cars, "The race suspension has no limit now.", |db, car| db.remove_height_limit(car, Suspension::Race, None));
                }
                if theme::button(ui, icon::ARROW_LINE_DOWN, "Drift", Kind::Standard).on_hover_text("The same for the drift suspension, with this steering angle").clicked() {
                    let angle = self.angle;
                    each(shared, &cars, "The drift suspension has no limit now.", |db, car| db.remove_height_limit(car, Suspension::Drift, Some(angle)));
                }
                ui.add(egui::DragValue::new(&mut self.angle).range(0.0..=180.0).speed(0.5).suffix("° steering"));
            });
            ui.label("Widebody");
            ui.horizontal_wrapped(|ui| {
                if theme::button(ui, icon::PLUS, "Add a widebody kit", Kind::Standard).on_hover_text("A second body with parts of its own, made from the one of the factory").clicked()
                    && Shop::change(shared, "The kit was added. Choose it above to set its wheels.", |db| db.add_widebody(car.id)).is_some()
                {
                    self.body = self.bodies.len();
                }
                let kit = self.bodies.get(self.body).copied().filter(|_| self.body > 0);
                if kit::command(ui, icon::TRASH, "Remove the chosen kit", "Only kits that were added", kit.is_some())
                    && let Some(kit) = kit
                    && Shop::change(shared, "The kit was removed.", |db| db.remove_widebody(car.id, kit)).is_some()
                {
                    self.body = 0;
                }
            });
        });
    }
}

/// Adds the names of track widths to a text table of the game.
fn name_widths(shared: &mut Shared, texts: &std::collections::BTreeMap<String, String>) {
    if texts.is_empty() {
        shared.status = "These cars have no track widths to choose from yet.".into();
        return;
    }
    let work = || -> Result<Option<PathBuf>, String> {
        let Some(path) = kit::pick("Upgrades.str of the game", &["str"]) else { return Ok(None) };
        let mut table = StringTable::parse(&std::fs::read(&path).map_err(|e| e.to_string())?).map_err(|e| e.0)?;
        if table.name != "Upgrades" {
            return Err(format!("This is the table {}, but the names belong into Upgrades", table.name));
        }
        table.put(texts);
        let Some(output) = kit::pick_save("Upgrades.str", "Texts", "str") else { return Ok(None) };
        std::fs::write(&output, table.write()).map_err(|e| e.to_string())?;
        Ok(Some(output))
    };
    match work() {
        Ok(Some(path)) => shared.saved(&path),
        Ok(None) => shared.status = "The entries were made, but no text table was written. The game shows no names without it.".into(),
        Err(e) => shared.error(e),
    }
}

impl ToolPage for CarsPage {
    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            let text = "Prices, engine swaps, power, wheels and drivetrain of every car. Based on the Forza Mod Tool by JXRDN and Draff.";
            theme::page_header(ui, "Car Editor", text, |ui| commands(ui, shared));
            self.refresh(shared);
            if shared.shop.database.is_none() {
                return nothing_open(ui);
            }
            let car = self.cars.iter().find(|c| Some(c.id) == self.selected).cloned();
            kit::columns(ui, &[1.0, 1.25, 1.6], |ui, i| match (i, &car) {
                (0, _) => self.list(ui),
                (1, Some(car)) => self.engine_list(ui, shared, car),
                (_, Some(car)) => self.details(ui, shared, car),
                _ => {}
            });
        });
    }
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        open(shared, &path);
    }
}

// ---------------------------------------------------------------- browser

type Answer = (Vec<String>, Vec<Vec<String>>);

/// The panel on the right
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Side {
    #[default]
    Closed,
    Sql,
    Cell,
    Structure,
    Notes,
}
const SIDES: [(Side, &str, &str, &str); 4] = [
    (Side::Sql, icon::TERMINAL, "SQL", "Run statements"),
    (Side::Cell, icon::TEXTBOX, "Cell", "Long texts and binary data of the selected cell"),
    (Side::Structure, icon::TREE_STRUCTURE, "Structure", "Tables, views, indexes and triggers with their statements"),
    (Side::Notes, icon::NOTE_PENCIL, "Notes", "A place for numbers and notes. They are never run"),
];

#[derive(Default)]
pub struct BrowserPage {
    version: u64,
    tables: Vec<(String, i64)>,
    table_filter: String,
    request: Request,
    page: Option<(Request, u64, Page)>,
    selected: Option<i64>,
    /// Cell being edited: row, column and text
    edit: Option<(i64, usize, String)>,
    side: Side,
    sql: String,
    /// What ran, the latest last
    log: Vec<String>,
    objects: Vec<Object>,
    object: usize,
    /// Text of the selected cell while it is edited in the panel
    cell: Option<(i64, usize, String, &'static str)>,
    notes: String,
    answer: Option<Answer>,
}

impl BrowserPage {
    fn table(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.horizontal_wrapped(|ui| {
            ui.label(strong(&self.request.table, 15.0));
            ui.add(egui::TextEdit::singleline(&mut self.request.search).hint_text("Search everywhere").desired_width(180.0));
            let row = self.selected;
            if kit::command(ui, icon::COPY, "Copy Row", "A new row with the same values", row.is_some())
                && let Some(new) = Shop::change(shared, "The row was copied.", |db| db.add_row(&self.request.table, row))
            {
                self.selected = Some(new);
            }
            if theme::button(ui, icon::PLUS, "Add Row", Kind::Ghost).clicked() {
                Shop::change(shared, "An empty row was added.", |db| db.add_row(&self.request.table, None));
            }
            if kit::command(ui, icon::TRASH, "Delete Row", "Removes the selected row", row.is_some())
                && let Some(row) = row
            {
                Shop::change(shared, "The row was deleted.", |db| db.delete_row(&self.request.table, row));
                self.selected = None;
            }
            if theme::button(ui, icon::EXPORT, "CSV", Kind::Ghost).on_hover_text("Export this table").clicked()
                && let (Some(path), Some(db)) = (kit::pick_save(&format!("{}.csv", self.request.table), "CSV", "csv"), &shared.shop.database)
            {
                match db.export_csv(&self.request.table, &path) {
                    Ok(_) => shared.saved(&path),
                    Err(e) => shared.error(e.0),
                }
            }
        });
        let stale = self.page.as_ref().is_none_or(|p| p.0 != self.request || p.1 != shared.shop.version);
        if stale && let Some(db) = &shared.shop.database {
            match db.page(&self.request) {
                Ok(page) => self.page = Some((self.request.clone(), shared.shop.version, page)),
                Err(e) => {
                    self.page = None;
                    ui.label(RichText::new(e.0).color(palette(ui).critical));
                    return;
                }
            }
        }
        let Some((_, _, page)) = &self.page else { return };
        let pages = (page.total + PAGE_SIZE - 1) / PAGE_SIZE;
        ui.horizontal(|ui| {
            let now = self.request.page;
            if kit::command(ui, icon::CARET_LEFT, "", "Previous page", now > 0) {
                self.request.page -= 1;
            }
            ui.label(format!("Page {} of {}, {} rows", now + 1, pages.max(1), page.total));
            if kit::command(ui, icon::CARET_RIGHT, "", "Next page", now + 1 < pages) {
                self.request.page += 1;
            }
            if !page.editable {
                caption(ui, "This table can only be changed with SQL.", 11.0);
            }
        });
        let width = |c: &Column| (c.name.len() as f32 * 7.5 + 26.0).clamp(80.0, 220.0);
        let widths: Vec<f32> = page.columns.iter().map(width).collect();
        let p = palette(ui);
        let mut write = None;
        ScrollArea::horizontal().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
            ui.horizontal(|ui| {
                for (c, w) in page.columns.iter().zip(&widths) {
                    let down = self.request.sort.as_ref().filter(|s| s.0 == c.name).map(|s| s.1);
                    let mark = match down {
                        Some(false) => icon::CARET_UP,
                        Some(true) => icon::CARET_DOWN,
                        None => "",
                    };
                    let label = egui::Label::new(RichText::new(format!("{} {mark}", c.name)).size(11.0).strong()).truncate().sense(Sense::click());
                    if ui.add_sized([*w, 20.0], label).on_hover_text(format!("{} {}", c.name, c.kind)).clicked() {
                        self.request.sort = match down {
                            None => Some((c.name.clone(), false)),
                            Some(false) => Some((c.name.clone(), true)),
                            Some(true) => None,
                        };
                    }
                }
            });
            ui.horizontal(|ui| {
                for (c, w) in page.columns.iter().zip(&widths) {
                    let place = self.request.filters.iter().position(|f| f.0 == c.name);
                    let mut text = place.map_or(String::new(), |i| self.request.filters[i].1.clone());
                    let field = egui::TextEdit::singleline(&mut text).hint_text("filter").font(egui::TextStyle::Small);
                    if ui.add_sized([*w, 20.0], field).on_hover_text("Text, >10, <=0.5, =7, NULL").changed() {
                        self.request.page = 0;
                        match place {
                            Some(i) => self.request.filters[i].1 = text,
                            None => self.request.filters.push((c.name.clone(), text)),
                        }
                    }
                }
            });
            ScrollArea::vertical().auto_shrink(false).show_rows(ui, 22.0, page.rows.len(), |ui, rows| {
                for (row, values) in &page.rows[rows] {
                    ui.horizontal(|ui| {
                        for (i, ((c, w), value)) in page.columns.iter().zip(&widths).zip(values).enumerate() {
                            if let Some((_, _, text)) = self.edit.as_mut().filter(|e| e.0 == *row && e.1 == i) {
                                let response = ui.add_sized([*w, 22.0], egui::TextEdit::singleline(text));
                                if response.lost_focus() {
                                    if !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                        write = Some((*row, Column { kind: kind_of(value, &c.kind).into(), ..c.clone() }, text.clone(), show(value)));
                                    }
                                    self.edit = None;
                                } else {
                                    response.request_focus();
                                }
                                continue;
                            }
                            let (rect, response) = ui.allocate_exact_size(vec2(*w, 22.0), Sense::click());
                            if self.selected == Some(*row) {
                                ui.painter().rect_filled(rect, 3.0, p.control_hover);
                            } else if response.hovered() {
                                ui.painter().rect_filled(rect, 3.0, p.subtle);
                            }
                            let text = show(value);
                            let color = if text == "NULL" { p.tertiary } else { p.text };
                            let clip = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                            clip.text(rect.left_center() + vec2(4.0, 0.0), egui::Align2::LEFT_CENTER, &text, egui::FontId::proportional(12.0), color);
                            if response.double_clicked() && page.editable && !matches!(value, Value::Blob(_)) {
                                self.edit = Some((*row, i, text));
                            } else if response.clicked() && page.editable {
                                self.selected = Some(*row);
                                let kind = kind_of(value, "");
                                self.cell = Some((*row, i, if kind == "BLOB" { hex(value) } else { text }, kind));
                            }
                        }
                    });
                }
            });
        });
        if let Some((row, column, text, _)) = write.filter(|w| w.2 != w.3) {
            let table = self.request.table.clone();
            Shop::change(shared, "The cell was changed.", |db| db.set_cell(&table, row, &column.name, &parse_value(&text, &column.kind)?));
        }
    }

    fn statements(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.label(strong("SQL", 15.0));
        let edit = egui::TextEdit::multiline(&mut self.sql).code_editor().desired_rows(6).desired_width(f32::INFINITY);
        ui.add(edit.hint_text("SELECT Id, MediaName, BaseCost FROM Data_Car WHERE Year > 2020"));
        let run = theme::button(ui, icon::PLAY, "Run", Kind::Accent).on_hover_text("A mistake undoes the whole run").clicked();
        let key = ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter));
        if (run || key) && !self.sql.trim().is_empty() {
            let first = self.sql.trim().lines().next().unwrap_or_default().to_owned();
            match Shop::change(shared, "", |db| db.run(&self.sql)) {
                Some((names, rows, changes)) => {
                    shared.status = format!("{changes} rows changed, {} rows in the result.", rows.len());
                    self.log.push(format!("{first}: {}", shared.status));
                    self.answer = Some((names, rows));
                }
                None => self.log.push(format!("{first}: failed, nothing was changed")),
            }
        }
        ui.horizontal(|ui| {
            if theme::button(ui, icon::FOLDER_OPEN, "Open .sql", Kind::Ghost).clicked()
                && let Some(path) = kit::pick("SQL", &["sql", "txt"])
            {
                match std::fs::read_to_string(&path) {
                    Ok(text) => self.sql = text,
                    Err(e) => shared.error(e.to_string()),
                }
            }
            if kit::command(ui, icon::FLOPPY_DISK, "Save .sql", "Write the statements to a file", !self.sql.is_empty())
                && let Some(path) = kit::pick_save("script.sql", "SQL", "sql")
            {
                match kit::write_file(&path, self.sql.as_bytes()) {
                    Ok(()) => shared.saved(&path),
                    Err(e) => shared.error(e),
                }
            }
        });
        if !self.log.is_empty() {
            egui::CollapsingHeader::new(format!("Log ({})", self.log.len())).show(ui, |ui| {
                ScrollArea::vertical().id_salt("log").max_height(120.0).show(ui, |ui| {
                    for line in self.log.iter().rev().take(200) {
                        ui.add(egui::Label::new(RichText::new(line).size(11.0)).truncate());
                    }
                });
            });
        }
        let Some((names, rows)) = self.answer.as_ref().filter(|a| !a.0.is_empty()) else { return };
        ScrollArea::both().auto_shrink(false).show_rows(ui, 20.0, rows.len() + 1, |ui, shown| {
            for i in shown {
                ui.horizontal(|ui| {
                    let cells = if i == 0 { names } else { &rows[i - 1] };
                    for cell in cells {
                        let text = RichText::new(cell).size(12.0);
                        ui.add_sized([130.0, 20.0], egui::Label::new(if i == 0 { text.strong() } else { text }).truncate());
                    }
                });
            }
        });
    }
}

fn hex(value: &Value) -> String {
    if let Value::Blob(bytes) = value { bytes.iter().map(|b| format!("{b:02X}")).collect() } else { show(value) }
}

impl BrowserPage {
    fn files(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let ready = shared.shop.database.is_some();
        theme::menu(ui, icon::FILES, "Files", 32.0, |ui| {
            if theme::menu_item(ui, icon::PLUS, "New empty database").clicked() {
                match Database::empty() {
                    Ok(db) => {
                        shared.shop.replace(db);
                        shared.status = "An empty database is open. Add tables with SQL or an SQL file.".into();
                    }
                    Err(e) => shared.error(e.0),
                }
                ui.close();
            }
            ui.add_enabled_ui(ready, |ui| {
                if theme::menu_item(ui, icon::TABLE, "Add rows of a CSV file to this table").clicked() {
                    if let Some(path) = kit::pick("CSV", &["csv"]) {
                        let table = self.request.table.clone();
                        if let Some(count) = Shop::change(shared, "", |db| db.import_csv(&table, &path)) {
                            shared.status = format!("{count} rows were added to {table}.");
                        }
                    }
                    ui.close();
                }
                if theme::menu_item(ui, icon::FILE_SQL, "Run an SQL file").clicked() {
                    if let Some(path) = kit::pick("SQL", &["sql", "txt"])
                        && let Some(count) = Shop::change(shared, "", |db| db.import_sql(&path))
                    {
                        shared.status = format!("{count} rows were changed by {}.", kit::file_name(&path));
                    }
                    ui.close();
                }
                if theme::menu_item(ui, icon::EXPORT, "Write everything as SQL").clicked() {
                    if let (Some(path), Some(db)) = (kit::pick_save("database.sql", "SQL", "sql"), &shared.shop.database) {
                        match db.export_sql(&path) {
                            Ok(_) => shared.saved(&path),
                            Err(e) => shared.error(e.0),
                        }
                    }
                    ui.close();
                }
            });
        });
        if kit::command(ui, icon::FLAG, "Keep State", "Remembers the database as it is now, so that you can go back to it", ready) {
            Shop::change(shared, "This state is kept until you keep another one or close the app.", Database::keep);
        }
        let kept = shared.shop.database.as_ref().is_some_and(Database::has_kept);
        if kit::command(ui, icon::ARROW_COUNTER_CLOCKWISE, "Go Back", "Returns to the kept state and drops all changes since then", kept) {
            Shop::change(shared, "The kept state is back.", Database::go_back);
            self.page = None;
        }
    }

    fn cell(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.label(strong("Cell", 15.0));
        let Some((_, _, page)) = &self.page else { return };
        let Some((row, column, text, kind)) = &mut self.cell else {
            caption(ui, "Click a cell to see and change its whole content here.", 12.0);
            return;
        };
        let Some(info) = page.columns.get(*column) else { return };
        caption(ui, format!("{}, row {row}, {}", info.name, if info.kind.is_empty() { "any type" } else { &info.kind }), 12.0);
        let kind = if *kind == "BLOB" || info.kind.is_empty() { *kind } else { &info.kind };
        ScrollArea::vertical().max_height(ui.available_height() - 80.0).show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(text).code_editor().desired_rows(12).desired_width(f32::INFINITY));
        });
        let mut new = None;
        ui.horizontal(|ui| {
            if kit::command(ui, icon::CHECK, "Apply", "Writes the text into the cell", page.editable) {
                new = Some(parse_value(text, kind));
            }
            if kit::command(ui, icon::PROHIBIT, "Set NULL", "Empties the cell", page.editable) {
                *text = "NULL".into();
                new = Some(Ok(Value::Null));
            }
        });
        caption(ui, "Binary data is shown and entered as hexadecimal digits.", 11.0);
        let (table, row, name) = (self.request.table.clone(), *row, info.name.clone());
        match new {
            Some(Ok(value)) => drop(Shop::change(shared, "The cell was changed.", |db| db.set_cell(&table, row, &name, &value))),
            Some(Err(e)) => shared.error(e.0),
            None => {}
        }
    }

    fn structure(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.label(strong(format!("Structure ({} objects)", self.objects.len()), 15.0));
        if let Some(Ok([version, application])) = shared.shop.database.as_ref().map(Database::numbers) {
            caption(ui, format!("user_version {version}, application_id {application}"), 11.0);
        }
        let filter = self.table_filter.to_lowercase();
        let shown: Vec<usize> = (0..self.objects.len()).filter(|i| self.objects[*i].name.to_lowercase().contains(&filter)).collect();
        ScrollArea::vertical().id_salt("objects").max_height(ui.available_height() * 0.5).auto_shrink(false).show_rows(ui, 42.0, shown.len(), |ui, rows| {
            for i in &shown[rows] {
                let o = &self.objects[*i];
                let detail = if o.kind == "table" { o.kind.clone() } else { format!("{} of {}", o.kind, o.table) };
                if kit::list_row(ui, self.object == *i, &o.name, &detail).clicked() {
                    self.object = *i;
                }
            }
        });
        let Some(object) = self.objects.get(self.object) else { return };
        ui.horizontal(|ui| {
            if theme::button(ui, icon::TERMINAL, "Use in SQL", Kind::Ghost).on_hover_text("Puts the statement into the SQL panel").clicked() {
                self.sql = format!("{};", object.sql);
                self.side = Side::Sql;
            }
            if theme::button(ui, icon::TRASH, "Prepare delete", Kind::Ghost).on_hover_text("Writes the statement that deletes it. Nothing is deleted until you run it").clicked() {
                self.sql = format!("DROP {} \"{}\";", object.kind.to_uppercase(), object.name.replace('"', "\"\""));
                self.side = Side::Sql;
            }
        });
        ScrollArea::vertical().id_salt("statement").auto_shrink(false).show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(&object.sql).monospace().size(12.0)).wrap().selectable(true));
        });
    }

    fn notes(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.label(strong("Notes", 15.0));
        ui.horizontal(|ui| {
            if theme::button(ui, icon::FOLDER_OPEN, "Open", Kind::Ghost).clicked()
                && let Some(path) = kit::pick("Text", &["txt", "md"])
            {
                match std::fs::read_to_string(&path) {
                    Ok(text) => self.notes = text,
                    Err(e) => shared.error(e.to_string()),
                }
            }
            if kit::command(ui, icon::FLOPPY_DISK, "Save", "Write the notes to a text file", !self.notes.is_empty())
                && let Some(path) = kit::pick_save("notes.txt", "Text", "txt")
            {
                match kit::write_file(&path, self.notes.as_bytes()) {
                    Ok(()) => shared.saved(&path),
                    Err(e) => shared.error(e),
                }
            }
        });
        let height = ui.available_height() - 24.0;
        ScrollArea::vertical().show(ui, |ui| {
            let edit = egui::TextEdit::multiline(&mut self.notes).hint_text("Numbers, names, ideas. Gone when the app closes, unless you save them.");
            ui.add_sized([ui.available_width(), height], edit);
        });
    }
}

impl ToolPage for BrowserPage {
    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            theme::page_header(ui, "DB Browser", "Look at every table of a car database, change cells and run SQL on a working copy.", |ui| {
                for (side, symbol, name, hint) in SIDES {
                    let kind = if self.side == side { Kind::Standard } else { Kind::Ghost };
                    if theme::button(ui, symbol, name, kind).on_hover_text(hint).clicked() {
                        self.side = if self.side == side { Side::Closed } else { side };
                    }
                }
                self.files(ui, shared);
                // Ends with the name of the file, which takes the rest of the line.
                commands(ui, shared);
            });
            let Some(db) = &shared.shop.database else { return nothing_open(ui) };
            if self.version != shared.shop.version || self.tables.is_empty() {
                self.version = shared.shop.version;
                self.tables = db.tables().unwrap_or_default();
                self.objects = db.objects().unwrap_or_default();
                if !self.tables.iter().any(|t| t.0 == self.request.table) {
                    let first = self.tables.iter().find(|t| t.0 == "Data_Car").or(self.tables.first());
                    self.request = Request { table: first.map(|t| t.0.clone()).unwrap_or_default(), ..Request::default() };
                }
            }
            let shares: &[f32] = if self.side != Side::Closed { &[1.0, 2.6, 1.8] } else { &[1.0, 4.2] };
            kit::columns(ui, shares, |ui, i| match i {
                0 => {
                    kit::search_field(ui, &mut self.table_filter, "Search a table");
                    let filter = self.table_filter.to_lowercase();
                    let shown: Vec<_> = self.tables.iter().filter(|t| t.0.to_lowercase().contains(&filter)).collect();
                    let mut chosen = None;
                    ScrollArea::vertical().id_salt("tables").auto_shrink(false).show_rows(ui, 26.0, shown.len(), |ui, rows| {
                        for (name, count) in shown[rows].iter().copied() {
                            if ui.selectable_label(self.request.table == *name, format!("{name}  ({count})")).clicked() {
                                chosen = Some(name.clone());
                            }
                        }
                    });
                    if let Some(table) = chosen {
                        self.request = Request { table, ..Request::default() };
                        (self.selected, self.edit, self.cell) = (None, None, None);
                    }
                }
                1 => self.table(ui, shared),
                _ => match self.side {
                    Side::Cell => self.cell(ui, shared),
                    Side::Structure => self.structure(ui, shared),
                    Side::Notes => self.notes(ui, shared),
                    _ => self.statements(ui, shared),
                },
            });
        });
    }
    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        self.side = Side::Structure;
    }
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        open(shared, &path);
    }
}
