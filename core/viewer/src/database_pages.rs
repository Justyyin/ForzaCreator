//! The menu "Forza Mod Tool": car editor, database browser and merging mods into a new version.

use crate::{
    app::Shared,
    kit::{self, Job, ToolPage},
    theme::{self, Kind, caption, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Sense, Ui, vec2};
use egui_phosphor::regular as icon;
use forzacreator_formats::profile::{Balance, Profile, Property};
use forzacreator_gamedb::{
    Column, Database, PAGE_SIZE, Page, Request,
    cars::{Car, Engine, Fitment, Power},
    handling::Suspension,
    merge::{Report, merge},
    parse_value, show,
};
use std::path::{Path, PathBuf};

const FILES: &[&str] = &["slt", "sqlite", "db"];

/// The open database; the car editor and the browser work on the same copy.
#[derive(Default)]
pub struct Shop {
    pub database: Option<Database>,
    /// Counts up with every change, so pages know when to read again
    version: u64,
}

impl Shop {
    /// Runs a change; a mistake is shown and changes nothing.
    fn change<T>(shared: &mut Shared, done: &str, work: impl FnOnce(&mut Database) -> forzacreator_gamedb::Result<T>) -> Option<T> {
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

fn open(shared: &mut Shared, path: &Path) {
    match Database::open(path) {
        Ok(database) => {
            shared.shop.database = Some(database);
            shared.shop.version += 1;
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

fn nothing_open(ui: &mut Ui) {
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
    electric_only: bool,
    hidden_only: bool,
    selected: Option<i64>,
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
            self.selected = self.selected.filter(|s| self.cars.iter().any(|c| c.id == *s)).or(self.cars.first().map(|c| c.id));
        }
        let Some(car) = self.selected else { return };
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
        }
        self.loaded = Some((car, self.body, self.version));
    }

    fn list(&mut self, ui: &mut Ui) {
        kit::search_field(ui, &mut self.filter, "Search a car: Supra, NIS, 1998");
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.electric_only, "Electric");
            ui.checkbox(&mut self.hidden_only, "Not in the Autoshow");
        });
        let filter = self.filter.to_lowercase();
        let fits = |c: &&Car| {
            let text = format!("{} {} {}", c.media, c.year, c.engine).to_lowercase();
            filter.split_whitespace().all(|w| text.contains(w)) && (!self.electric_only || c.electric) && (!self.hidden_only || !c.autoshow)
        };
        let shown: Vec<&Car> = self.cars.iter().filter(fits).collect();
        ui.label(RichText::new(format!("{} cars", shown.len())).size(11.0));
        let mut chosen = None;
        ScrollArea::vertical().id_salt("cars").auto_shrink(false).show_rows(ui, 40.0, shown.len(), |ui, rows| {
            for car in &shown[rows] {
                let detail = format!("{}{}  {}", car.year, if car.electric { "  Electric" } else { "" }, car.engine);
                if kit::list_row(ui, self.selected == Some(car.id), &car.media, &detail).clicked() {
                    chosen = Some(car.id);
                }
            }
        });
        if chosen.is_some() {
            self.selected = chosen;
        }
    }

    fn engine_list(&mut self, ui: &mut Ui, shared: &mut Shared, car: &Car) {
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
        let height = (ui.available_height() - 200.0).max(120.0);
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
                        Shop::change(shared, "The car is electric now.", |db| db.convert_to_electric(car.id, e));
                    } else if let Some(text) = Shop::change(shared, "", |db| db.set_stock_engine(car.id, e)) {
                        shared.status = text;
                    }
                }
                if theme::button(ui, icon::PLUS, "Add as swap", Kind::Standard).clicked()
                    && let Some(e) = engine
                {
                    Shop::change(shared, "The swap was added.", |db| db.add_swaps(car.id, motors, &[e]));
                }
            });
        });
        if theme::button(ui, icon::PLUS_CIRCLE, &format!("Add all {} shown", ids.len()), Kind::Standard).clicked()
            && let Some(count) = Shop::change(shared, "", |db| db.add_swaps(car.id, motors, &ids))
        {
            shared.status = format!("{count} swaps were added.");
        }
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

    fn details(&mut self, ui: &mut Ui, shared: &mut Shared, car: &Car) {
        ScrollArea::vertical().id_salt("details").auto_shrink(false).show(ui, |ui| {
            ui.label(strong(&car.media, 17.0));
            ui.horizontal_wrapped(|ui| {
                let mut available = car.autoshow;
                if ui.checkbox(&mut available, "Available in the Autoshow").changed() {
                    Shop::change(shared, "Changed.", |db| db.set_autoshow(&[car.id], available));
                }
                ui.label("Price");
                kit::integer(ui, &mut self.price, 90.0);
                if theme::button(ui, "", "Set", Kind::Standard).clicked() {
                    let price = self.price;
                    Shop::change(shared, "The price was changed.", |db| db.set_price(Some(&[car.id]), price));
                }
                if theme::button(ui, "", "All cars 1 CR", Kind::Ghost).clicked() {
                    Shop::change(shared, "Every car costs 1 CR.", |db| db.set_price(None, 1));
                }
            });
            let known = shared.shop.database.as_ref().is_some_and(Database::has_reference);
            if kit::command(ui, icon::ARROW_COUNTER_CLOCKWISE, "Restore this car", "Puts everything of this car back to the reference", known)
                && let Some(count) = Shop::change(shared, "", |db| db.restore(car.id))
            {
                shared.status = format!("{count} tables of {} were restored.", car.media);
            }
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
                    Ok(()) => {
                        if let Some(count) = Shop::change(shared, "", |db| db.set_fitment(car.id, body, fitment)) {
                            shared.status = format!("{count} lists were changed.");
                        }
                    }
                    Err(e) => shared.error(e),
                }
            }
            theme::line(ui);

            ui.label(strong("Drivetrain", 15.0));
            ui.horizontal(|ui| {
                for (front, name) in [(false, "Add RWD option"), (true, "Add FWD option")] {
                    if theme::button(ui, icon::PLUS, name, Kind::Standard).clicked() {
                        Shop::change(shared, "The drivetrain can be bought now.", |db| db.add_drive(car.id, front));
                    }
                }
            });
            theme::line(ui);
            ui.label(strong("Tires and stance", 15.0));
            caption(ui, "Each button changes this car only. Restore puts everything back to the reference.", 11.0);
            ui.horizontal_wrapped(|ui| {
                if theme::button(ui, icon::TIRE, "Whitewalls and vintage set", Kind::Standard).on_hover_text("Replaces the tires of this car").clicked()
                    && let Some(count) = Shop::change(shared, "", |db| db.add_whitewalls(car.id))
                {
                    shared.status = format!("The car now has {count} vintage tires to choose from.");
                }
                if theme::button(ui, icon::TIRE, "Forza Edition tire set", Kind::Standard).on_hover_text("Adds the tires of the special editions").clicked()
                    && let Some(count) = Shop::change(shared, "", |db| db.add_edition_tires(car.id))
                {
                    shared.status = format!("{count} tires were added.");
                }
                if theme::button(ui, icon::ARROW_LINE_UP, "Lift kit", Kind::Standard).on_hover_text("The rally suspension can go 20 inches higher").clicked()
                    && let Some([front, rear]) = Shop::change(shared, "", |db| db.lift(car.id))
                {
                    shared.status = format!("Highest ride height: {front:.2} m in front, {rear:.2} m at the rear.");
                }
                if theme::button(ui, icon::GAUGE, "Enhanced handling", Kind::Standard).on_hover_text("Race grip, springs and downforce, scaled to the weight of the car. FH6 only").clicked() {
                    Shop::change(shared, "The handling was improved.", |db| db.improve_handling(car.id));
                }
            });
            ui.label("Remove the suspension limit");
            ui.horizontal_wrapped(|ui| {
                if theme::button(ui, icon::ARROW_LINE_DOWN, "Race", Kind::Standard).on_hover_text("The race suspension can go down to the ground").clicked() {
                    Shop::change(shared, "The race suspension has no limit now.", |db| db.remove_height_limit(car.id, Suspension::Race, None));
                }
                if theme::button(ui, icon::ARROW_LINE_DOWN, "Drift", Kind::Standard).on_hover_text("The same for the drift suspension, with this steering angle").clicked() {
                    let angle = self.angle;
                    Shop::change(shared, "The drift suspension has no limit now.", |db| db.remove_height_limit(car.id, Suspension::Drift, Some(angle)));
                }
                ui.add(egui::DragValue::new(&mut self.angle).range(20.0..=90.0).speed(0.5).suffix("° steering"));
            });
            ui.label("Widebody");
            ui.horizontal_wrapped(|ui| {
                if theme::button(ui, icon::PLUS, "Add a widebody kit", Kind::Standard).on_hover_text("A second body with parts of its own, made from the one of the factory. Needs the reference").clicked()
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
    sql_open: bool,
    sql: String,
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
                                        write = Some((*row, c.clone(), text.clone(), show(value)));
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
                            if response.double_clicked() && page.editable {
                                self.edit = Some((*row, i, text));
                            } else if response.clicked() && page.editable {
                                self.selected = Some(*row);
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
        if (run || key)
            && !self.sql.trim().is_empty()
            && let Some((names, rows, changes)) = Shop::change(shared, "", |db| db.run(&self.sql))
        {
            shared.status = format!("{changes} rows changed, {} rows in the result.", rows.len());
            self.answer = Some((names, rows));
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

impl ToolPage for BrowserPage {
    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            theme::page_header(ui, "DB Browser", "Look at every table of a car database, change cells and run SQL on a working copy.", |ui| {
                let kind = if self.sql_open { Kind::Standard } else { Kind::Ghost };
                if theme::button(ui, icon::TERMINAL, "SQL", kind).clicked() {
                    self.sql_open = !self.sql_open;
                }
                // Ends with the name of the file, which takes the rest of the line.
                commands(ui, shared);
            });
            let Some(db) = &shared.shop.database else { return nothing_open(ui) };
            if self.version != shared.shop.version || self.tables.is_empty() {
                self.version = shared.shop.version;
                self.tables = db.tables().unwrap_or_default();
                if !self.tables.iter().any(|t| t.0 == self.request.table) {
                    let first = self.tables.iter().find(|t| t.0 == "Data_Car").or(self.tables.first());
                    self.request = Request { table: first.map(|t| t.0.clone()).unwrap_or_default(), ..Request::default() };
                }
            }
            let shares: &[f32] = if self.sql_open { &[1.0, 2.6, 1.8] } else { &[1.0, 4.2] };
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
                        (self.selected, self.edit) = (None, None);
                    }
                }
                1 => self.table(ui, shared),
                _ => self.statements(ui, shared),
            });
        });
    }
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        open(shared, &path);
    }
}

// ---------------------------------------------------------------- merge

#[derive(Default)]
pub struct MergePage {
    /// New version, modded database and the version the mod was made for
    files: [Option<PathBuf>; 3],
    job: Option<(PathBuf, Job<Result<Report, String>>)>,
    report: Option<Report>,
}

impl ToolPage for MergePage {
    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(done) = self.job.as_ref().and_then(|j| j.1.poll()) {
            let path = self.job.take().map(|j| j.0).unwrap_or_default();
            match done.and_then(|r| r) {
                Ok(report) => {
                    shared.saved(&path);
                    self.report = Some(report);
                }
                Err(e) => shared.error(e),
            }
        }
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            theme::page_header(ui, "Merge Database", "Keep your mods after a game update: carries your changes over to the new database.", |_| {});
            kit::columns(ui, &[1.0, 1.2], |ui, i| {
                if i == 0 {
                    for ((title, text), file) in [
                        ("1. New database of the game", "The untouched, decrypted database after the update"),
                        ("2. Your modded database", "The one with your changes"),
                        ("3. Old untouched database", "The version your mod was made for. Without it only new rows are added"),
                    ]
                    .iter()
                    .zip(&mut self.files)
                    {
                        ui.label(strong(*title, 14.0));
                        caption(ui, *text, 12.0);
                        ui.horizontal(|ui| {
                            if theme::button(ui, icon::FOLDER_OPEN, "Choose", Kind::Standard).clicked()
                                && let Some(path) = kit::pick("Database", FILES)
                            {
                                *file = Some(path);
                            }
                            let name = file.as_deref().map_or("Not chosen".into(), kit::file_name);
                            ui.add(egui::Label::new(name).truncate());
                        });
                        ui.add_space(8.0);
                    }
                    let ready = self.files[0].is_some() && self.files[1].is_some() && self.job.is_none();
                    ui.add_enabled_ui(ready, |ui| {
                        if theme::button(ui, icon::GIT_MERGE, "Merge", Kind::Accent).clicked()
                            && let ([Some(new), Some(modded), old], Some(output)) =
                                (self.files.clone(), kit::pick_save("gamedbRC_merged.sqlite", "Database", "sqlite"))
                        {
                            let target = output.clone();
                            let work = move || merge(&new, &modded, old.as_deref(), &target).map_err(|e| e.0);
                            (self.job, self.report) = (Some((output, Job::start(ui.ctx(), work))), None);
                        }
                    });
                    if self.job.is_some() {
                        ui.spinner();
                    }
                    return;
                }
                let Some(report) = &self.report else {
                    ui.label("The result appears here.");
                    return;
                };
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.label(strong(format!("{} tables changed", report.tables.len()), 15.0));
                    for (table, [added, changed, removed]) in &report.tables {
                        ui.label(format!("{table}: {added} added, {changed} changed, {removed} removed"));
                    }
                    if !report.conflicts.is_empty() {
                        ui.add_space(8.0);
                        ui.label(strong(format!("{} values were changed by both; yours were kept", report.conflicts.len()), 15.0));
                        for text in report.conflicts.iter().take(500) {
                            ui.add(egui::Label::new(RichText::new(text).size(12.0)).wrap());
                        }
                    }
                    for text in &report.skipped {
                        ui.add(egui::Label::new(RichText::new(text).size(12.0).color(palette(ui).critical)).wrap());
                    }
                });
            });
        });
    }
    fn open(&mut self, _ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        if let Some(free) = self.files.iter_mut().find(|f| f.is_none()) {
            *free = Some(path);
        }
    }
}

// ---------------------------------------------------------------- save of the player

#[derive(Default)]
pub struct SavePage {
    file: Option<PathBuf>,
    save: Option<Profile>,
    filter: String,
    /// Setting being edited, with its new text
    edit: Option<(String, String)>,
    /// The garage is open in the DB Browser
    lent: bool,
}

fn settings(list: &[Property], above: &str, filter: &str, out: &mut Vec<(String, String, &'static str, bool)>) {
    for property in list {
        let path = if above.is_empty() { property.name.clone() } else { format!("{above}/{}", property.name) };
        if property.is_group() {
            settings(&property.children, &path, filter, out);
        } else if path.to_lowercase().contains(filter) {
            out.push((path, property.value(), property.kind(), property.can_change()));
        }
    }
}

impl SavePage {
    fn load(&mut self, shared: &mut Shared, path: PathBuf) {
        match Profile::open(&path) {
            Ok((path, save)) => *self = Self { file: Some(path), save: Some(save), ..Self::default() },
            Err(e) => shared.error(e.0),
        }
    }

    fn values(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let Some(save) = &mut self.save else { return };
        ui.label(strong("Everyday values", 15.0));
        let mut error = None;
        let credits = save.setting("Main/Credits").and_then(|p| p.value().parse::<u32>().ok());
        if let Some(mut value) = credits {
            let changed = kit::row(ui, 150.0, "Credits", |ui| ui.add(egui::DragValue::new(&mut value).range(0..=999_999_999).speed(1000)).changed());
            if changed && let Some(Err(e)) = save.setting("Main/Credits").map(|p| p.set(&value.to_string())) {
                error = Some(e);
            }
        }
        let mut known = credits.is_some();
        for (name, kind) in [("Skill points", Balance::SkillPoints), ("Wheelspins", Balance::Wheelspins), ("Super Wheelspins", Balance::SuperWheelspins)] {
            let Some(mut value) = save.balance(kind) else { continue };
            known = true;
            if kit::row(ui, 150.0, name, |ui| ui.add(egui::DragValue::new(&mut value).range(0..=999_999).speed(1)).changed())
                && let Err(e) = save.set_balance(kind, value)
            {
                error = Some(e);
            }
        }
        if !known {
            caption(ui, "This save does not store these values in a known way.", 12.0);
        }
        theme::line(ui);
        ui.label(strong("Garage and progress", 15.0));
        caption(ui, "The save holds a database with cars, parts and more. Open it in the DB Browser, change it there and take it back here.", 12.0);
        if theme::button(ui, icon::DATABASE, "Open in the DB Browser", Kind::Standard).clicked() {
            let file = std::env::temp_dir().join(format!("forzacreator-garage-{}.sqlite", std::process::id()));
            match std::fs::write(&file, save.database()) {
                Ok(()) => {
                    open(shared, &file);
                    let _ = std::fs::remove_file(&file);
                    self.lent = shared.shop.database.is_some();
                    shared.status = "The garage is open in the DB Browser.".into();
                }
                Err(e) => shared.error(e.to_string()),
            }
        }
        if kit::command(ui, icon::ARROW_LINE_DOWN, "Take over the changes", "Puts the database of the DB Browser into this save", self.lent)
            && let Some(database) = &mut shared.shop.database
        {
            let file = std::env::temp_dir().join(format!("forzacreator-garage-back-{}.sqlite", std::process::id()));
            let _ = std::fs::remove_file(&file);
            let result = match database.has("Career_Garage", "Id") || database.tables().is_ok_and(|t| t.iter().any(|t| t.0 == "Career_Garage")) {
                true => database.export(&file).map_err(|e| e.0),
                false => Err("The DB Browser shows another database now, not the garage of a save".into()),
            };
            match result.and_then(|_| std::fs::read(&file).map_err(|e| e.to_string())).and_then(|d| save.set_database(d).map_err(|e| e.0)) {
                Ok(()) => shared.status = "The garage was taken over.".into(),
                Err(e) => shared.error(e),
            }
            let _ = std::fs::remove_file(&file);
        }
        let career = save.career();
        if !career.is_empty() {
            theme::line(ui);
            ui.label(strong(format!("Career ({} parts, kept as they are)", career.len()), 15.0));
            ScrollArea::vertical().id_salt("career").auto_shrink(false).show_rows(ui, 20.0, career.len(), |ui, rows| {
                for (name, size) in &career[rows] {
                    ui.label(RichText::new(format!("{name}: {size} bytes")).size(12.0));
                }
            });
        }
        if let Some(e) = error {
            shared.error(e.0);
        }
    }

    fn list(&mut self, ui: &mut Ui, shared: &mut Shared) {
        kit::search_field(ui, &mut self.filter, "Search a setting");
        let Some(save) = &mut self.save else { return };
        let mut rows = Vec::new();
        settings(save.properties.as_deref().unwrap_or_default(), "", &self.filter.to_lowercase(), &mut rows);
        if save.properties.is_none() {
            caption(ui, "The settings of this save have a layout this program does not know. They are kept as they are.", 12.0);
        }
        let mut done = None;
        ScrollArea::vertical().id_salt("settings").auto_shrink(false).show_rows(ui, 28.0, rows.len(), |ui, shown| {
            for (path, value, kind, can) in &rows[shown] {
                ui.horizontal(|ui| {
                    ui.set_height(28.0);
                    let width = ui.available_width() * 0.6;
                    ui.allocate_ui(vec2(width, 28.0), |ui| {
                        ui.set_min_width(width);
                        ui.add(egui::Label::new(path).truncate()).on_hover_text(*kind);
                    });
                    let editing = self.edit.as_ref().is_some_and(|e| e.0 == *path);
                    if editing && let Some((_, text)) = &mut self.edit {
                        let field = ui.add(egui::TextEdit::singleline(text).desired_width(ui.available_width()));
                        if field.lost_focus() {
                            done = Some(ui.input(|i| i.key_pressed(egui::Key::Enter)));
                        } else {
                            field.request_focus();
                        }
                    } else if ui.add_enabled(*can, egui::Button::selectable(false, value).truncate()).clicked() {
                        self.edit = Some((path.clone(), value.clone()));
                    }
                });
            }
        });
        if let Some(accept) = done
            && let Some((path, text)) = self.edit.take().filter(|_| accept)
            && let Some(Err(e)) = save.setting(&path).map(|p| p.set(&text))
        {
            shared.error(e.0);
        }
    }
}

impl ToolPage for SavePage {
    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            let text = "Change a decrypted save of FH6 or an FH2 save of Azimuth. Online play with changed saves can lead to a ban; keep a copy of the original.";
            theme::page_header(ui, "Save Editor", text, |ui| {
                if theme::button(ui, icon::FOLDER_OPEN, "Open save", Kind::Accent).clicked()
                    && let Some(path) = rfd::FileDialog::new().add_filter("All files", &["*"]).pick_file()
                {
                    self.load(shared, path);
                }
                if theme::button(ui, icon::FOLDER, "Open FH2 save", Kind::Ghost).on_hover_text("The User_ folder, or one of its revisions").clicked()
                    && let Some(path) = rfd::FileDialog::new().pick_folder()
                {
                    self.load(shared, path);
                }
                let (hint, name) = match &self.save {
                    Some(s) if s.is_folder() => ("Writes a new folder with commit and data", "FH2 save edited"),
                    _ => ("Writes a new decrypted save", "C_ProfileData.decrypted"),
                };
                if kit::command(ui, icon::EXPORT, "Save a copy", hint, self.save.is_some())
                    && let Some(save) = &self.save
                    && let Some(path) = rfd::FileDialog::new().set_file_name(name).save_file()
                {
                    if self.file.as_ref() == Some(&path) {
                        shared.error("Choose another name, so that the original stays");
                    } else {
                        match save.save(&path) {
                            Ok(()) => shared.saved(&path),
                            Err(e) => shared.error(e.0),
                        }
                    }
                }
            });
            if self.save.is_none() {
                let hint = "Decrypt a copy of C_ProfileData with the original Forza Mod Tool on Windows first, and encrypt the result there again. FH2 saves of Azimuth open directly.";
                let rect = ui.available_rect_before_wrap();
                return theme::empty_state(ui, rect, icon::GAME_CONTROLLER, "No save open", "Open a decrypted C_ProfileData", hint);
            }
            kit::columns(ui, &[1.0, 1.7], |ui, i| if i == 0 { self.values(ui, shared) } else { self.list(ui, shared) });
        });
    }
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        self.load(shared, path);
    }
}
