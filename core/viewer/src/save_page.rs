//! The Save Editor: values, garage, unlocks, Journal and playlists of a decrypted FH6 save, and the career of FH2 saves.
//! The functions follow the Forza Mod Tool by JXRDN and Draff.

use crate::{
    app::Shared,
    database_pages::open,
    kit::{self, ToolPage},
    theme::{self, Kind, caption, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;
use forzacreator_formats::profile::{
    Balance, Profile, Property,
    early::{self, Won},
    journal::{Completed, WRISTBANDS},
    playlist::SEASONS,
    unlocks::{Items, driver_level, driver_points, online_level},
};
use forzacreator_gamedb::{Database, fh2, garage, names};
use std::{collections::BTreeSet, path::PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    Values,
    Progress,
    Garage,
    Things(Items),
    Badges,
    Journal,
    Playlist,
    Career,
    Settings,
}
const VIEWS: [(View, &str); 11] = [
    (View::Values, "Values"),
    (View::Progress, "Progress"),
    (View::Garage, "Garage"),
    (View::Journal, "Journal"),
    (View::Playlist, "Playlist"),
    (View::Badges, "Badges"),
    (View::Things(Items::Horns), "Horns"),
    (View::Things(Items::Emotes), "Emotes"),
    (View::Things(Items::Clothing), "Clothing"),
    (View::Things(Items::Phrases), "Phrases"),
    (View::Settings, "Settings"),
];
const EARLY_VIEWS: [(View, &str); 4] = [(View::Values, "Values"), (View::Career, "Career"), (View::Garage, "Garage"), (View::Settings, "Settings")];

/// A line of a list with things to unlock
struct Line {
    id: u64,
    title: String,
    detail: String,
    group: String,
    /// `None`: not in this save
    done: Option<bool>,
    can_change: bool,
}

struct Garage {
    database: Database,
    cars: Vec<garage::Entry>,
    /// Cars of the open game database that can be added
    offers: Vec<garage::Offer>,
    /// The game database they come from
    offers_of: Option<PathBuf>,
}

pub struct SavePage {
    file: Option<PathBuf>,
    save: Option<Profile>,
    /// The save before the last change
    before: Option<Box<Profile>>,
    view: View,
    filter: String,
    group: String,
    only_open: bool,
    chosen: BTreeSet<u64>,
    /// Lines of the shown view, read again after a change
    lines: Option<Result<Vec<Line>, String>>,
    garage: Option<Garage>,
    adding: bool,
    owner: String,
    distance: String,
    date: String,
    /// Setting being edited, with its new text
    edit: Option<(String, String)>,
    /// The garage is open in the DB Browser
    lent: bool,
}

impl Default for SavePage {
    fn default() -> Self {
        let view = View::Values;
        // Pictures show another view on request.
        #[cfg(test)]
        let view = std::env::var("FORZACREATOR_SAVE_VIEW").ok().and_then(|v| VIEWS.iter().chain(&EARLY_VIEWS).find(|w| w.1 == v)).map_or(view, |v| v.0);
        Self {
            file: None,
            save: None,
            before: None,
            view,
            filter: String::new(),
            group: String::new(),
            only_open: false,
            chosen: BTreeSet::new(),
            lines: None,
            garage: None,
            adding: false,
            owner: String::new(),
            distance: String::new(),
            date: String::new(),
            edit: None,
            lent: false,
        }
    }
}

const DAY: u64 = 86_400_000_000;

/// "2026-12-24" as microseconds since 1970, at noon
fn read_date(text: &str) -> Option<u64> {
    let [year, month, day] = text.trim().split('-').map(|p| p.parse::<u64>().ok()).collect::<Option<Vec<_>>>()?.try_into().ok()?;
    let days = (1970..=9999).contains(&year).then(|| days_before(year, month))? + day.checked_sub(1)?;
    let micros = days * DAY + DAY / 2;
    // Dates such as February 30 come back as others.
    (show_date(micros) == format!("{year:04}-{month:02}-{day:02}")).then_some(micros)
}
fn leap(year: u64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}
fn days_in(year: u64, month: u64) -> u64 {
    match month {
        2 => 28 + u64::from(leap(year)),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
fn days_before(year: u64, month: u64) -> u64 {
    let years: u64 = (1970..year).map(|y| 365 + u64::from(leap(y))).sum();
    years + (1..month.min(13)).map(|m| days_in(year, m)).sum::<u64>()
}
fn show_date(micros: u64) -> String {
    let (mut days, mut year, mut month) = (micros / DAY, 1970, 1);
    while days >= 365 + u64::from(leap(year)) {
        days -= 365 + u64::from(leap(year));
        year += 1;
    }
    while days >= days_in(year, month) {
        days -= days_in(year, month);
        month += 1;
    }
    format!("{year:04}-{month:02}-{:02}", days + 1)
}

fn car_name(offers: &[garage::Offer], car: i64) -> String {
    let known = offers.iter().find(|o| o.car == car).map(|o| (o.name.as_str(), Some(o.year)));
    match known.or_else(|| names::by_number(car)) {
        Some((name, Some(year))) => format!("{year} {name}"),
        Some((name, None)) => name.into(),
        None => format!("Car {car}"),
    }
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
            Ok((path, save)) => {
                let view = if save.is_folder() && !EARLY_VIEWS.iter().any(|v| v.0 == self.view) { View::Values } else { self.view };
                *self = Self { file: Some(path), save: Some(save), view, ..Self::default() };
            }
            Err(e) => shared.error(e.0),
        }
    }

    /// Runs a change that is kept completely or not at all.
    fn change<T>(&mut self, shared: &mut Shared, work: impl FnOnce(&mut Profile) -> Result<T, String>) -> Option<T> {
        let save = self.save.as_mut()?;
        let before = save.clone();
        self.lines = None;
        match work(save) {
            Ok(value) => {
                if *save != before {
                    self.before = Some(Box::new(before));
                }
                Some(value)
            }
            Err(e) => {
                *save = before;
                shared.error(e);
                None
            }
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
        ui.label(strong("Database", 15.0));
        caption(ui, "The save holds a database with cars, parts and more. The page Garage changes the cars. For everything else open it in the DB Browser and take it back here.", 12.0);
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
                Ok(()) => {
                    self.garage = None;
                    shared.status = "The garage was taken over.".into();
                }
                Err(e) => shared.error(e),
            }
            let _ = std::fs::remove_file(&file);
        }
        let career = save.career();
        if !career.is_empty() {
            theme::line(ui);
            ui.label(strong(format!("Career ({} parts)", career.len()), 15.0));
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

    fn progress(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let Some(save) = &self.save else { return };
        let (driver, online, band, roads, decals) = (save.driver_xp(), save.online_xp(), save.wristband(), save.roads(), save.reward_decals());
        ui.label(strong("Driver level", 15.0));
        if let Some(points) = driver {
            let mut value = points;
            let level = driver_level(points);
            if kit::row(ui, 150.0, "Experience", |ui| ui.add(egui::DragValue::new(&mut value).speed(1000)).changed()) {
                self.change(shared, |s| s.set_driver_xp(value).map_err(|e| e.0));
            }
            let (mut number, mut prestige) = (level.number, level.prestige);
            let changed = kit::row(ui, 150.0, "Level and prestige", |ui| {
                let a = ui.add(egui::DragValue::new(&mut number).range(1..=2999)).changed();
                a | ui.add(egui::DragValue::new(&mut prestige).range(0..=10).prefix("P")).changed()
            });
            if changed {
                self.change(shared, |s| s.set_driver_xp(driver_points(prestige, number)).map_err(|e| e.0));
            }
        }
        if let Some(points) = online {
            let mut value = points;
            let level = online_level(points);
            if kit::row(ui, 150.0, "Online experience", |ui| {
                let changed = ui.add(egui::DragValue::new(&mut value).range(0..=i32::MAX).speed(1000)).changed();
                caption(ui, format!("Level {}", level.number), 12.0);
                changed
            }) {
                self.change(shared, |s| s.set_online_xp(value).map_err(|e| e.0));
            }
            caption(ui, "Online experience counts for the driver level as well.", 12.0);
        }
        if driver.is_none() {
            caption(ui, "This save does not store the experience in a known way.", 12.0);
        }
        theme::line(ui);
        ui.label(strong("Wristband", 15.0));
        match band {
            Some(band) => {
                let mut value = if band == 0 { "None yet".into() } else { band.to_string() };
                let options: Vec<(String, &str)> = WRISTBANDS.iter().enumerate().skip(1).map(|(i, n)| (i.to_string(), *n)).collect();
                let options: Vec<(&str, &str)> = options.iter().map(|o| (o.0.as_str(), o.1)).collect();
                if theme::combo(ui, "wristband", 160.0, &mut value, &options)
                    && let Ok(band) = value.parse()
                {
                    self.change(shared, |s| s.set_wristband(band).map_err(|e| e.0));
                }
                caption(ui, "Festival points and festival sites follow the wristband.", 12.0);
            }
            None => drop(caption(ui, "This save does not store the wristband in a known way.", 12.0)),
        }
        theme::line(ui);
        ui.label(strong("Map and decals", 15.0));
        match roads {
            Some((found, all, number)) => {
                caption(ui, format!("{number} roads, {} % of the road network discovered", found * 100 / all), 12.0);
                if kit::command(ui, icon::PATH, "Discover all roads", "All 671 roads", found < all) && self.change(shared, |s| s.discover_roads().map_err(|e| e.0)).is_some() {
                    shared.status = "All roads are discovered.".into();
                }
            }
            None => drop(caption(ui, "This save does not store the roads in a known way.", 12.0)),
        }
        if let Some((owned, all)) = decals {
            caption(ui, format!("{owned} of {all} known reward decals"), 12.0);
            if kit::command(ui, icon::STICKER, "Unlock reward decals", "Decals the livery editor gives as a reward", owned < all) {
                self.change(shared, |s| s.unlock_reward_decals().map_err(|e| e.0));
            }
        }
    }

    /// Enters completed photos into the database of the save.
    fn photos(save: &mut Profile, done: &Completed) -> Result<(), String> {
        if done.photos.is_empty() {
            return Ok(());
        }
        let mut database = Database::from_bytes(save.database()).map_err(|e| e.0)?;
        database.photograph(&done.photos).map_err(|e| e.0)?;
        save.set_database(database.to_bytes().map_err(|e| e.0)?).map_err(|e| e.0)
    }

    fn read_lines(&self) -> Result<Vec<Line>, String> {
        let Some(save) = &self.save else { return Ok(Vec::new()) };
        Ok(match self.view {
            View::Things(kind) => {
                let list = save.items(kind).ok_or("This save stores the list in a way this program does not know. It stays as it is.")?;
                let line = |i: forzacreator_formats::profile::unlocks::Item| Line { id: i.id, title: i.name, detail: String::new(), group: i.group, done: Some(i.unlocked), can_change: true };
                list.into_iter().map(line).collect()
            }
            View::Badges => {
                let list = save.badges().ok_or("This save stores the badges in a way this program does not know. They stay as they are.")?;
                let line = |b: forzacreator_formats::profile::unlocks::BadgeState| {
                    let earned = b.earned.filter(|_| b.unlocked).map(|d| format!("Earned {}. ", show_date(d))).unwrap_or_default();
                    Line { id: b.number.into(), title: b.name, detail: format!("{earned}{}", b.description), group: b.category, done: Some(b.unlocked), can_change: b.known }
                };
                list.into_iter().map(line).collect()
            }
            View::Journal => {
                let line = |r: forzacreator_formats::profile::journal::Row| {
                    let bonus = if r.automatic { "Bonus, completes itself. " } else { "" };
                    let group = format!("{}: {}", if r.festival { "Festival" } else { "Japan" }, r.category);
                    Line { id: r.id, title: r.name, detail: format!("{} points. {bonus}{}", r.points, r.description), group, done: r.completed, can_change: r.can_change && !r.automatic }
                };
                save.journal().map_err(|e| e.0)?.0.into_iter().map(line).collect()
            }
            _ => Vec::new(),
        })
    }

    /// Horns, clothing, badges and the Journal: a list with a filter and a choice
    fn choose(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if self.lines.is_none() {
            self.lines = Some(self.read_lines());
        }
        let lines = match self.lines.as_ref() {
            Some(Ok(lines)) => lines,
            Some(Err(e)) => {
                caption(ui, e.clone(), 13.0);
                return;
            }
            None => return,
        };
        let groups: BTreeSet<&str> = lines.iter().map(|l| l.group.as_str()).filter(|g| !g.is_empty()).collect();
        ui.horizontal(|ui| {
            ui.scope(|ui| {
                ui.set_max_width(320.0);
                kit::search_field(ui, &mut self.filter, "Search");
            });
            if groups.len() > 1 {
                let options: Vec<(&str, &str)> = std::iter::once(("", "All")).chain(groups.iter().map(|g| (*g, *g))).collect();
                theme::combo(ui, "group", 240.0, &mut self.group, &options);
            }
            ui.checkbox(&mut self.only_open, "Only locked ones");
        });
        let wanted = self.filter.to_lowercase();
        let shown: Vec<&Line> = lines
            .iter()
            .filter(|l| (self.group.is_empty() || l.group == self.group) && !(self.only_open && l.done == Some(true)))
            .filter(|l| wanted.is_empty() || l.title.to_lowercase().contains(&wanted) || l.detail.to_lowercase().contains(&wanted))
            .collect();
        let done = lines.iter().filter(|l| l.done == Some(true)).count();
        let (mut unlock, mut date) = (false, None);
        ui.horizontal(|ui| {
            caption(ui, format!("{done} of {} unlocked, {} chosen", lines.len(), self.chosen.len()), 12.0);
            if theme::button(ui, "", "Choose all shown", Kind::Ghost).clicked() {
                self.chosen.extend(shown.iter().filter(|l| l.can_change && l.done == Some(false)).map(|l| l.id));
            }
            if theme::button(ui, "", "None", Kind::Ghost).clicked() {
                self.chosen.clear();
            }
            unlock = kit::command(ui, icon::LOCK_OPEN, if self.view == View::Journal { "Complete" } else { "Unlock" }, "Changes the chosen entries", !self.chosen.is_empty());
            if self.view == View::Badges {
                kit::text_field(ui, &mut self.date, 110.0, "2026-06-30");
                if kit::command(ui, icon::CALENDAR, "Set date", "Unlocks the chosen badges with this date, or changes the date of unlocked ones", !self.chosen.is_empty() && !self.date.is_empty()) {
                    date = Some(self.date.clone());
                }
            }
        });
        if self.view == View::Journal {
            caption(ui, "Completing an entry also updates race results, stunts, boards, stories, points and the wristband. Cars of extensions are left out.", 12.0);
        } else if matches!(self.view, View::Things(Items::Horns | Items::Phrases)) {
            caption(ui, "Rewards of the Journal need its points. The entries they need are completed as well.", 12.0);
        }
        let p = palette(ui);
        ScrollArea::vertical().id_salt("lines").auto_shrink(false).show_rows(ui, 42.0, shown.len(), |ui, rows| {
            for line in &shown[rows] {
                ui.horizontal(|ui| {
                    ui.set_height(42.0);
                    let mark = match line.done {
                        Some(true) => icon::CHECK_CIRCLE,
                        Some(false) => icon::CIRCLE,
                        None => icon::MINUS_CIRCLE,
                    };
                    ui.label(RichText::new(mark).size(16.0).color(if line.done == Some(true) { p.text } else { p.secondary }));
                    let detail = match (line.done, line.can_change) {
                        (None, _) => format!("Not in this save. {}", line.detail),
                        (_, false) if !line.detail.contains("Bonus") => format!("Another version, stays as it is. {}", line.detail),
                        _ => line.detail.clone(),
                    };
                    let detail = if detail.is_empty() { line.group.clone() } else { detail };
                    if kit::list_row(ui, self.chosen.contains(&line.id), &line.title, &detail).clicked() && line.can_change && !self.chosen.remove(&line.id) {
                        self.chosen.insert(line.id);
                    }
                });
            }
        });
        if let Some(text) = date {
            match read_date(&text) {
                Some(micros) => self.unlock(shared, Some(micros)),
                None => shared.error("Enter the date as year-month-day, for example 2026-06-30"),
            }
        } else if unlock {
            self.unlock(shared, None);
        }
    }

    fn unlock(&mut self, shared: &mut Shared, date: Option<u64>) {
        let ids: Vec<u64> = self.chosen.iter().copied().collect();
        let done = match self.view {
            View::Things(kind) => self.change(shared, |s| {
                let (count, journal) = s.unlock(kind, &ids).map_err(|e| e.0)?;
                Self::photos(s, &journal)?;
                let extra = if journal.entries > 0 { format!(", and {} entries of the Journal they need", journal.entries + journal.bonus) } else { String::new() };
                Ok(format!("{count} unlocked{extra}."))
            }),
            View::Badges => {
                let numbers: Vec<u32> = ids.iter().map(|id| *id as u32).collect();
                self.change(shared, |s| Ok(format!("{} badges changed.", s.set_badges(&numbers, date).map_err(|e| e.0)?)))
            }
            _ => self.change(shared, |s| {
                let done = s.complete(&ids).map_err(|e| e.0)?;
                Self::photos(s, &done)?;
                Ok(format!("{} entries and {} bonus entries completed, with {} races, {} stunts and {} places.", done.entries, done.bonus, done.races, done.stunts, done.places))
            }),
        };
        if let Some(text) = done {
            shared.status = text;
            self.chosen.clear();
            self.garage = None;
        }
    }

    fn playlists(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let Some(save) = &self.save else { return };
        let list = match save.playlists() {
            Ok(list) => list,
            Err(e) => return drop(caption(ui, e.0, 13.0)),
        };
        caption(ui, "Completes the activities and points of a series. Rewards such as cars are given by the game itself.", 12.0);
        let mut points = None;
        let mut complete = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for series in &list {
                theme::line(ui);
                ui.horizontal(|ui| {
                    ui.label(strong(format!("Series {}: {}", series.series, series.name), 15.0));
                    caption(ui, format!("{} of {} points", series.points, series.maximum), 12.0);
                    let hint = series.problem.unwrap_or("Completes all activities of the four seasons");
                    if kit::command(ui, icon::CHECKS, "Complete", hint, series.problem.is_none()) {
                        complete = Some(series.series);
                    }
                });
                if let Some(problem) = series.problem {
                    caption(ui, problem, 12.0);
                }
                ui.horizontal_wrapped(|ui| {
                    for (season, old) in &series.seasons {
                        let mut value = *old;
                        kit::label(ui, SEASONS[*season as usize & 3]);
                        if ui.add(egui::DragValue::new(&mut value).range(0..=100_000)).changed() {
                            points = Some((series.series, *season, value));
                        }
                    }
                });
            }
        });
        if let Some((series, season, value)) = points {
            self.change(shared, |s| s.set_season_points(series, season, value).map_err(|e| e.0));
        }
        if let Some(series) = complete
            && let Some(count) = self.change(shared, |s| s.complete_playlist(series).map_err(|e| e.0))
        {
            shared.status = format!("{count} activities of series {series} completed.");
        }
    }

    // ------------------------------------------------------------ garage

    /// The numbers of the cars the settings refer to: the current one and the next one
    fn used_cars(save: &mut Profile) -> Vec<i64> {
        ["Main/CareerCar", "Main/CareerCarNext"].iter().filter_map(|p| save.setting(p)?.value().parse().ok()).filter(|id| *id > 0).collect()
    }

    fn read_garage(&mut self, shared: &Shared) -> Result<(), String> {
        let source = shared.shop.database.as_ref().filter(|d| d.has("List_UpgradeCarBody", "IsStock"));
        if let Some(garage) = &mut self.garage {
            let path = source.map(|d| d.source.clone());
            if garage.offers_of != path {
                garage.offers = source.map(|d| d.offers()).transpose().map_err(|e| e.0)?.unwrap_or_default();
                garage.offers_of = path;
            }
            return Ok(());
        }
        let Some(save) = &self.save else { return Ok(()) };
        let database = Database::from_bytes(save.database()).map_err(|e| e.0)?;
        if !database.is_garage() {
            return Err("The database of this save has no garage this program knows.".into());
        }
        let cars = database.garage().map_err(|e| e.0)?;
        let offers = source.map(|d| d.offers()).transpose().map_err(|e| e.0)?.unwrap_or_default();
        self.garage = Some(Garage { database, cars, offers, offers_of: source.map(|d| d.source.clone()) });
        Ok(())
    }

    /// Changes the garage and takes its database into the save. `more` runs on the save as well.
    fn change_garage<T>(
        &mut self,
        shared: &mut Shared,
        work: impl FnOnce(&mut Database, &[i64]) -> forzacreator_gamedb::Result<T>,
        more: impl FnOnce(&mut Profile, &T) -> Result<(), String>,
    ) -> Option<T> {
        let mut garage = self.garage.take()?;
        let result = self.change(shared, |save| {
            let used = Self::used_cars(save);
            let value = work(&mut garage.database, &used).map_err(|e| e.0)?;
            save.set_database(garage.database.to_bytes().map_err(|e| e.0)?).map_err(|e| e.0)?;
            more(save, &value)?;
            Ok(value)
        });
        // Read again from the save, so that both always agree.
        self.garage = None;
        self.chosen.clear();
        result
    }

    fn cars(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Err(e) = self.read_garage(shared) {
            caption(ui, e, 13.0);
            return;
        }
        let Some(save) = &mut self.save else { return };
        let used = Self::used_cars(save);
        let Some(garage) = &self.garage else { return };
        let known = !garage.offers.is_empty();
        let ids: Vec<i64> = self.chosen.iter().map(|id| *id as i64).collect();
        #[derive(PartialEq)]
        enum Do {
            Copy,
            Remove,
            Drive,
            History,
            Add,
        }
        let mut what = None;
        ui.horizontal(|ui| {
            ui.scope(|ui| {
                ui.set_max_width(320.0);
                kit::search_field(ui, &mut self.filter, "Search a car");
            });
            let mut adding = self.adding;
            let hint = "Shows all cars of the database that is open in the Car Editor";
            if ui.add_enabled(known || adding, egui::Checkbox::new(&mut adding, "Add new cars")).on_hover_text(hint).on_disabled_hover_text("Open the database of the same game in the Car Editor first").changed() {
                self.adding = adding;
                self.chosen.clear();
            }
            let hint = "Folder CacheThumbnails of the game (AppData/Local/ForzaHorizon6/LocalStorage_Cache) with the photos of your cars. Without it, the pictures of the game are shown.";
            if theme::button(ui, icon::IMAGE, "Photos", Kind::Ghost).on_hover_text(hint).clicked()
                && let Some(folder) = rfd::FileDialog::new().set_title("Folder CacheThumbnails with .manifest").pick_folder()
            {
                if folder.join(".manifest").is_file() {
                    shared.settings.garage_photos = folder.display().to_string();
                } else {
                    shared.error("The folder has no file .manifest. Choose the folder CacheThumbnails of the game.");
                }
            }
        });
        let adding = self.adding && known;
        ui.horizontal_wrapped(|ui| {
            caption(ui, format!("{} cars in the garage, {} chosen", garage.cars.len(), ids.len()), 12.0);
            if adding {
                if kit::command(ui, icon::PLUS, "Add to the garage", "With stock parts, as if just bought", !ids.is_empty()) {
                    what = Some(Do::Add);
                }
                return;
            }
            let some = !ids.is_empty();
            if kit::command(ui, icon::COPY, "Copy", "Another one with the same parts and tuning", some) {
                what = Some(Do::Copy);
            }
            if kit::command(ui, icon::STEERING_WHEEL, "Drive", "Makes it the current car", ids.len() == 1) {
                what = Some(Do::Drive);
            }
            if kit::command(ui, icon::TRASH, "Remove", "The current car stays", some) {
                what = Some(Do::Remove);
            }
            kit::text_field(ui, &mut self.owner, 150.0, "First owner");
            kit::text_field(ui, &mut self.distance, 110.0, "Distance");
            let hint = "Enters the first owner and the driven distance of the chosen cars. Empty fields stay as they are.";
            if kit::command(ui, icon::CHECK, "Set history", hint, some && !(self.owner.is_empty() && self.distance.is_empty())) {
                what = Some(Do::History);
            }
        });
        if !known {
            caption(ui, "To add new cars, open the database of the same game in the Car Editor. Their stock parts come from there.", 12.0);
        }
        let wanted = self.filter.to_lowercase();
        let lines: Vec<(u64, String, String, i64, String)> = if adding {
            let count = |car: i64| garage.cars.iter().filter(|c| c.car == car).count();
            garage.offers.iter().map(|o| (o.car as u64, format!("{} {}", o.year, o.name), format!("{} in the garage", count(o.car)), o.car, String::new())).collect()
        } else {
            let line = |c: &garage::Entry| {
                let mut detail = format!("PI {:.0}", c.index);
                if !c.owner.is_empty() {
                    detail += &format!(", first owner {}", c.owner);
                }
                detail += &format!(", distance {}", c.distance);
                detail += if used.first() == Some(&c.id) { ", current car" } else if c.barn_find { ", barn find" } else { "" };
                (c.id as u64, car_name(&garage.offers, c.car), detail, c.car, c.picture.clone())
            };
            garage.cars.iter().map(line).collect()
        };
        let shown: Vec<_> = lines.iter().filter(|l| wanted.split_whitespace().all(|w| l.1.to_lowercase().contains(w))).collect();
        ScrollArea::vertical().id_salt(("garage", adding)).auto_shrink(false).show_rows(ui, 42.0, shown.len(), |ui, rows| {
            for (id, title, detail, car, photo) in &shown[rows] {
                let row = kit::list_row(ui, self.chosen.contains(id), title, detail);
                // The photo of this very car, or else the picture of the model
                let folder = Some(PathBuf::from(&shared.settings.garage_photos)).filter(|f| !f.as_os_str().is_empty());
                let own = folder.and_then(|f| shared.photos.photo(ui.ctx(), &f, photo));
                let picture = own.or_else(|| shared.thumbnails.get(ui.ctx(), shared.settings.thumbnail_folder(), *car, ""));
                if let Some(picture) = picture {
                    let size = picture.resolution_vec2();
                    let size = size * (76.0 / size.x).min(38.0 / size.y);
                    let place = egui::Rect::from_center_size(egui::pos2(row.rect.right() - 48.0, row.rect.center().y), size);
                    egui::Image::new(&picture).corner_radius(4.0).paint_at(ui, place);
                }
                if row.clicked() && !self.chosen.remove(id) {
                    self.chosen.insert(*id);
                }
            }
        });
        let Some(what) = what else { return };
        match what {
            Do::Copy => {
                let cars: Vec<i64> = garage.cars.iter().filter(|c| ids.contains(&c.id)).map(|c| c.car).collect();
                if self.change_garage(shared, |db, used| ids.iter().try_for_each(|id| db.copy_entry(*id, used).map(|_| ())), |_, ()| Ok(())).is_some() {
                    shared.status = format!("{} cars copied.", cars.len());
                }
            }
            Do::Remove => {
                if self.change_garage(shared, |db, used| db.remove_entries(&ids, used), |_, ()| Ok(())).is_some() {
                    shared.status = format!("{} cars removed.", ids.len());
                }
            }
            Do::Drive => {
                let work = |s: &mut Profile| s.setting("Main/CareerCar").ok_or("The save does not name the current car".to_owned())?.set(&ids[0].to_string()).map_err(|e| e.0);
                if self.change(shared, work).is_some() {
                    self.chosen.clear();
                }
            }
            Do::History => {
                let owner = Some(self.owner.clone()).filter(|o| !o.is_empty());
                let distance = match self.distance.trim() {
                    "" => None,
                    text => match text.parse::<i64>() {
                        Ok(v) => Some(v),
                        Err(_) => return shared.error("Enter the distance as a whole number"),
                    },
                };
                self.change_garage(shared, |db, _| db.set_history(&ids, owner.as_deref(), distance, None), |_, ()| Ok(()));
            }
            Do::Add => {
                let Some(game) = shared.shop.database.take() else { return };
                let mut journal = String::new();
                let added = self.change_garage(
                    shared,
                    |db, used| db.add_cars(&game, &ids, used),
                    |save, _| {
                        if !save.is_folder() {
                            journal = match save.own_cars(&ids) {
                                Ok(done) => format!(" {} entries of the Journal completed.", done.entries + done.bonus),
                                Err(_) => " The Journal of this save is not known, it stays as it is.".into(),
                            };
                        }
                        Ok(())
                    },
                );
                shared.shop.database = Some(game);
                if let Some(added) = added {
                    shared.status = format!("{} cars added.{journal}", added.len());
                }
            }
        }
    }

    // ------------------------------------------------------------ FH2

    fn career(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Err(e) = self.read_garage(shared) {
            caption(ui, e, 13.0);
            return;
        }
        let Some(save) = &self.save else { return };
        ui.label(strong("Driver level", 15.0));
        match save.early_xp() {
            Some(points) => {
                let (number, band, _) = early::level(points);
                let (mut value, mut level) = (points, number);
                let a = kit::row(ui, 150.0, "Experience", |ui| ui.add(egui::DragValue::new(&mut value).range(0..=early::most_points()).speed(1000)).changed());
                let b = kit::row(ui, 150.0, "Level", |ui| {
                    let changed = ui.add(egui::DragValue::new(&mut level).range(1..=1000)).changed();
                    caption(ui, format!("Wristband {band}"), 12.0);
                    changed
                });
                if a || b {
                    let points = if a { value } else { early::level_points(level) };
                    self.change(shared, |s| s.set_early_xp(points).map_err(|e| e.0));
                }
            }
            None => drop(caption(ui, "The places that hold the experience do not agree. It stays as it is.", 12.0)),
        }
        theme::line(ui);
        let Some(garage) = &self.garage else { return };
        ui.label(strong("Championships", 15.0));
        let mut win: Option<Option<i64>> = None;
        for (id, name) in fh2::DESTINATIONS {
            let progress = garage.database.championships(id);
            ui.horizontal(|ui| {
                kit::label(ui, name);
                match progress {
                    Ok(p) => {
                        caption(ui, format!("{} of {} won, {} of {} races", p.won, p.total, p.races_won, p.races), 12.0);
                        if kit::command(ui, icon::TROPHY, "Win", "Wins the open championships here", p.won < p.total || p.races_won < p.races) {
                            win = Some(Some(id));
                        }
                    }
                    Err(e) => drop(caption(ui, e.0, 12.0)),
                }
            });
        }
        let hint = "Wins all championships of the mainland and the finale, and opens the free road trips after the story";
        if theme::button(ui, icon::TROPHY, "Finish the mainland story", Kind::Standard).on_hover_text(hint).clicked() {
            win = Some(None);
        }
        if let Some(destination) = win {
            let (island, story) = (destination == Some(fh2::ISLAND), destination.is_none());
            let state = self.save.as_ref().map(|s| s.early_career(island, story));
            match state {
                Some(Ok((current, finals))) => {
                    let won = self.change_garage(
                        shared,
                        |db, _| db.win_championships(destination, current, finals),
                        |s, won| s.early_won(island, story, Won { championships: won.championships, races: won.races, finales: won.finales }).map_err(|e| e.0),
                    );
                    if let Some(won) = won {
                        shared.status = format!("{} championships and {} races won.", won.championships, won.races);
                    }
                }
                Some(Err(e)) => shared.error(e.0),
                None => {}
            }
            return;
        }
        theme::line(ui);
        ui.label(strong("Map", 15.0));
        for (island, place) in [(false, "Mainland"), (true, "Storm Island")] {
            let Some(save) = &self.save else { return };
            let (boards, cameras, roads) = (save.boards(island), save.cameras(island), save.early_roads(island));
            ui.horizontal_wrapped(|ui| {
                kit::label(ui, place);
                let open = |v: &forzacreator_formats::Result<(usize, usize)>| v.as_ref().is_ok_and(|v| v.0 < v.1);
                let text = |v: &forzacreator_formats::Result<(usize, usize)>| v.as_ref().map_or_else(|e| e.0.clone(), |v| format!("{} of {}", v.0, v.1));
                if kit::command(ui, icon::SIGNPOST, "Boards", &text(&boards), open(&boards)) {
                    self.change(shared, |s| s.collect_boards(island).map_err(|e| e.0));
                }
                if kit::command(ui, icon::SPEEDOMETER, "Speed cameras", &text(&cameras), open(&cameras)) {
                    self.change(shared, |s| s.show_cameras(island).map_err(|e| e.0));
                }
                let hint = roads.map_or("Not in this save".into(), |r| format!("{r} % discovered"));
                if kit::command(ui, icon::PATH, "Roads", &hint, roads.is_some_and(|r| r < 100)) {
                    self.change(shared, |s| s.discover_early_roads(island).map_err(|e| e.0));
                }
            });
        }
        theme::line(ui);
        ui.label(strong("Perks and photos", 15.0));
        let perks = self.garage.as_ref().map(|g| g.database.perks());
        ui.horizontal(|ui| {
            let hint = match &perks {
                Some(Ok(n)) => format!("{n} of {} unlocked", fh2::PERKS),
                Some(Err(e)) => e.0.clone(),
                None => String::new(),
            };
            if kit::command(ui, icon::STAR, "Unlock all perks", &hint, matches!(perks, Some(Ok(n)) if (n as i64) < fh2::PERKS)) {
                self.change_garage(shared, |db, _| db.unlock_perks(), |s, ()| s.set_early_count(true, fh2::PERKS as u32).map_err(|e| e.0));
            }
            if kit::command(ui, icon::CAMERA, "Photograph own cars", "Enters all cars of the garage as photographed", true)
                && let Some(count) = self.change_garage(shared, |db, _| db.photograph_owned(), |s, n| s.set_early_count(false, *n as u32).map_err(|e| e.0))
            {
                shared.status = format!("{count} cars are photographed.");
            }
        });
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
                if kit::command(ui, icon::ARROW_COUNTER_CLOCKWISE, "Undo", "Takes back the last change of progress or garage", self.before.is_some())
                    && let Some(before) = self.before.take()
                {
                    self.save = Some(*before);
                    (self.garage, self.lines) = (None, None);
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
            let views: &[(View, &str)] = if self.save.as_ref().is_some_and(Profile::is_folder) { &EARLY_VIEWS } else { &VIEWS };
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (view, name) in views {
                    if kit::pivot(ui, self.view == *view, name) && self.view != *view {
                        (self.view, self.lines, self.adding) = (*view, None, false);
                        self.filter.clear();
                        self.group.clear();
                        self.chosen.clear();
                    }
                }
            });
            kit::columns(ui, &[1.0], |ui, _| match self.view {
                View::Values => self.values(ui, shared),
                View::Progress => drop(ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.progress(ui, shared))),
                View::Garage => self.cars(ui, shared),
                View::Things(_) | View::Badges | View::Journal => self.choose(ui, shared),
                View::Playlist => self.playlists(ui, shared),
                View::Career => drop(ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.career(ui, shared))),
                View::Settings => self.list(ui, shared),
            });
        });
    }
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        self.load(shared, path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_read() {
        assert_eq!(read_date("1970-01-02"), Some(DAY + DAY / 2));
        for text in ["2024-02-29", "2026-12-31", "2000-03-01"] {
            assert_eq!(show_date(read_date(text).unwrap()), text);
        }
        assert!(["2023-02-29", "2026-13-01", "2026-1", "x", "2026-04-31", "1969-01-01"].iter().all(|t| read_date(t).is_none()));
    }
}
