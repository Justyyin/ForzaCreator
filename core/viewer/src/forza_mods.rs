//! Forza Mods: every kind of mod with the way to it, and a finished mod with its files, changes and problems.

use crate::{
    app::Shared,
    data::{Page, tools_for},
    journal,
    kit::{self, Job, ToolPage},
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, Color32, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use std::{collections::BTreeMap, path::{Path, PathBuf}};
use torqsmith_formats::{validate::{self, Finding, RULES, Severity}, zip::Archive};

/// A kind of mod
struct Make {
    group: &'static str,
    title: &'static str,
    about: &'static str,
    steps: &'static [&'static str],
    pages: &'static [Page],
}

const fn make(group: &'static str, title: &'static str, about: &'static str, steps: &'static [&'static str], pages: &'static [Page]) -> Make {
    Make { group, title, about, steps, pages }
}

const MAKES: [Make; 24] = [
    make("Car", "Body parts", "Bumpers, hoods, spoilers and whole body kits from a 3D program", &["Open the car ZIP in the 3D Viewer and export the part you want to change.", "Change it in your 3D program and export it as FBX or GLB at scale 1.00.", "Make a project with the car and drop the model on it.", "Build Mod turns it into a modelbin, enters it into the carbin and checks the result."], &[Page::Viewer, Page::Project, Page::ModelbinCreator, Page::Carbin]),
    make("Car", "Parts from another car", "Models of the same or another Forza game on your car", &["Convert the model to the game of your car. Missing materials can be copied along.", "Add it to the car in the Carbin Editor, or let Auto Carbin do it.", "Check the mod."], &[Page::Conversion, Page::Carbin, Page::ModValidator]),
    make("Car", "Rims", "Your own rim, or one of another Forza game, in the place of a stock rim", &["Open a model of a wheel or a rim of the game.", "Set zones, finishes, logos and the menu picture.", "Export it as the ZIP of the rim it replaces."], &[Page::WheelMaker]),
    make("Car", "Collision shapes", "What the car hits, for a body with another shape", &["Open the car or its modelbins.", "Build the shapes and save physicsdefinition.bin."], &[Page::Physics]),
    make("Car", "Animations", "Doors, hoods, wings and suspension of another car", &["Look at the animations of the car in the 3D Viewer.", "Choose the car to take them from. The change is written into the car database."], &[Page::Viewer, Page::AnimationSwap]),
    make("Paint and livery", "Livery", "Vinyl groups and liveries of whole cars, with your own pictures", &["Open a C_livery or C_group, or start a new one.", "Draw, or place a picture on the car.", "Save it, or export it for the game."], &[Page::Livery]),
    make("Paint and livery", "Factory colors", "The paints a manufacturer offers", &["Open manufacturercolors.bin or the car ZIP.", "Change, add and sort paints, then save."], &[Page::ManufacturerColors]),
    make("Paint and livery", "Rim paint", "Any paint of the game for the rims", &["Open the car.", "Choose a paint. You see it in 3D at once.", "Save the car."], &[Page::RimPaint]),
    make("Paint and livery", "Interior", "Leather, Alcantara, fabric, carbon, wood or the paint of the hood in the cabin", &["Open the car.", "Choose what each surface is made of.", "Save the car."], &[Page::InteriorPaint]),
    make("Lights", "Cockpit lights and strips", "Lights in the cabin and star skies", &["Open the car.", "Place lights and strips, choose colors and patterns.", "Save. You get a new ZIP."], &[Page::Neon]),
    make("Lights", "Headlights and taillights", "Color of glass and lamps, and beams for lamps you built", &["Open the car.", "Change the glass and the color, or the values of each lamp.", "Save the car."], &[Page::LampGlass, Page::Lights, Page::Neon]),
    make("The whole game", "Own character", "Your own person as a driver or an outfit", &["Choose a person with a skeleton (.glb).", "Choose who of the game is replaced, and look at all poses.", "Put it into the game, or export the files."], &[Page::PersonConverter]),
    make("Lights", "Own license plate", "Texts, colors and pressed letters on your plate", &["Choose a kind of plate and write your text.", "Put it on a copy of the car."], &[Page::PlateDesigner]),
    make("Lights", "License plate and displays", "Lights around the plate, shift lights and displays", &["Open the car.", "Set arrangement, colors and brightness.", "Save the car."], &[Page::LicensePlate, Page::DisplayLights]),
    make("The whole game", "Effects, cameras and menus", "Rain, smoke, fire, lamps, views, sounds, map and start of the game", &["Let the app find the game.", "Move the sliders and look at before and after.", "Put it into the game."], &[Page::ForzaTuner]),
    make("Look", "Textures", "Pictures of the car: leather, badges, tires, decals", &["Open the car or a swatchbin and find the texture.", "Replace it with your picture. The format and the size are kept or can be chosen.", "Save, and look at the car in the 3D Viewer."], &[Page::Swatchbin, Page::Batch, Page::Viewer]),
    make("Look", "Normal maps from fine models", "Small details of a fine model as a texture for a light one", &["Choose the fine and the light model.", "Bake the maps and put them into the project."], &[Page::Bake, Page::Project]),
    make("Look", "Materials and effects", "Values of paint, glass and metal, and effect files", &["Open the modelbin and change its materials.", "Take materials of other cars with the extractor."], &[Page::ModelbinEditor, Page::MaterialExtractor, Page::MaterialsShaders, Page::Fxb]),
    make("Game data", "Handling, engines and prices", "Power, engine swaps, tires, suspension and prices in the car database", &["Open the decrypted database of the game.", "Change the values of the car.", "Save. After an update of the game, Merge Database carries your changes over."], &[Page::DbCars, Page::DbBrowser, Page::DbMerge]),
    make("Game data", "Saves", "Credits, garage and settings of a decrypted save", &["Make a copy of your save.", "Open it, change it and save. Changed saves can lead to a ban online."], &[Page::DbSave]),
    make("Game data", "Texts", "Names and texts shown in the game", &["Open the .str file or the ZIP it lies in.", "Change the texts and save."], &[Page::StringTables]),
    make("Game data", "Settings in XML", "Binary XML of the game and the scenes of a car", &["Open the .bxml or .xml.", "Edit it as text. It is written back in the form of the game."], &[Page::Bxml, Page::CarSceneXml]),
    make("Finish", "Check and pack", "Find mistakes before the game does, and build the ZIP", &["Open the mod under Files on this page and choose the original car to see what changed.", "Look at the problems and their solutions.", "Pack a folder in the Zip Viewer."], &[Page::ModValidator, Page::Zip, Page::Backups]),
    make("Finish", "For another game", "A car of Forza as a mod for GTA, Assetto Corsa, BeamNG.drive and more", &["Choose the car and the game.", "The car is simplified, converted, checked and packed."], &[Page::CarConverter]),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Tab {
    #[default]
    Make,
    Files,
    Check,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    /// No original to compare with
    Plain,
    Same,
    New,
    Changed,
    Gone,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            Self::Plain => "",
            Self::Same => "as in the original",
            Self::New => "new",
            Self::Changed => "changed",
            Self::Gone => "missing in the mod",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Row {
    name: String,
    size: u64,
    state: State,
}

/// A ZIP or an unpacked folder
enum Source {
    Zip(Archive),
    Folder(PathBuf),
}

impl Source {
    fn open(path: &Path) -> Result<Self, String> {
        if path.is_dir() { Ok(Self::Folder(path.into())) } else { Archive::open(path).map(Self::Zip).map_err(|e| format!("{}: {e}", kit::file_name(path))) }
    }
    /// Name in small letters, name, size and check sum
    fn files(&self) -> BTreeMap<String, (String, u64, Option<u32>)> {
        match self {
            Self::Zip(a) => a.entries.iter().filter(|e| !e.name.ends_with('/')).map(|e| (e.name.to_lowercase(), (e.name.clone(), u64::from(e.size), Some(e.crc)))).collect(),
            Self::Folder(root) => {
                let (mut out, mut open) = (BTreeMap::new(), vec![(root.clone(), 0)]);
                while let Some((folder, deep)) = open.pop() {
                    for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                        let (Ok(kind), path) = (e.file_type(), e.path()) else { continue };
                        if kind.is_dir() && deep < 16 {
                            open.push((path, deep + 1));
                        } else if kind.is_file() && !kit::file_name(&path).starts_with('.') {
                            let name = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
                            out.insert(name.to_lowercase(), (name, e.metadata().map_or(0, |m| m.len()), None));
                        }
                    }
                }
                out
            }
        }
    }
    fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        match self {
            Self::Zip(a) => a.find(name).ok_or("not there".to_owned()).and_then(|e| a.extract(e).map_err(|e| e.to_string())),
            Self::Folder(root) => std::fs::read(root.join(name)).map_err(|e| e.to_string()),
        }
    }
}

/// The files of a mod, and what is different from the original
fn compare(path: &Path, original: Option<&Path>) -> Result<Vec<Row>, String> {
    let source = Source::open(path)?;
    let files = source.files();
    let Some(original) = original else {
        return Ok(files.into_values().map(|(name, size, _)| Row { name, size, state: State::Plain }).collect());
    };
    let before = Source::open(original)?;
    let old = before.files();
    let mut rows: Vec<Row> = files.iter().map(|(key, (name, size, sum))| {
        let state = match old.get(key) {
            None => State::New,
            Some((_, s, _)) if s != size => State::Changed,
            Some((_, _, o)) if o.is_some() && sum.is_some() => if o == sum { State::Same } else { State::Changed },
            Some((n, ..)) => if source.read(name).is_ok_and(|a| before.read(n).is_ok_and(|b| a == b)) { State::Same } else { State::Changed },
        };
        Row { name: name.clone(), size: *size, state }
    }).collect();
    rows.extend(old.into_iter().filter(|(k, _)| !files.contains_key(k)).map(|(_, (name, size, _))| Row { name, size, state: State::Gone }));
    Ok(rows)
}

/// Lines for Update.md about everything that is different
fn lines(path: &Path, original: &Path, rows: &[Row]) -> Result<Vec<String>, String> {
    let (new, old) = (Source::open(path)?, Source::open(original)?);
    Ok(rows.iter().flat_map(|r| match r.state {
        State::New => journal::change(&r.name, None, new.read(&r.name).ok().as_deref()),
        State::Gone => journal::change(&r.name, old.read(&r.name).ok().as_deref(), None),
        State::Changed => {
            // The original may write the name in other letters.
            let name = old.files().get(&r.name.to_lowercase()).map_or(r.name.clone(), |f| f.0.clone());
            journal::change(&r.name, old.read(&name).ok().as_deref(), new.read(&r.name).ok().as_deref())
        }
        _ => Vec::new(),
    }).collect())
}

enum Done {
    Rows(Vec<Row>),
    Findings(Vec<Finding>),
    Notes,
}

#[derive(Default)]
pub struct ForzaMods {
    tab: Tab,
    kind: usize,
    path: Option<PathBuf>,
    original: Option<PathBuf>,
    rows: Vec<Row>,
    /// Only what is different
    different: bool,
    chosen: Option<usize>,
    search: String,
    findings: Option<Vec<Finding>>,
    job: Option<Job<Result<Done, String>>>,
}

fn size(n: u64) -> String {
    crate::backup_page::size_text(n)
}

fn color(ui: &Ui, state: State) -> Color32 {
    let p = palette(ui);
    match state {
        State::New | State::Changed => p.text,
        State::Gone => p.critical,
        _ => p.secondary,
    }
}

impl ToolPage for ForzaMods {
    fn open(&mut self, ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        (self.path, self.original, self.chosen, self.findings, self.different, self.tab) = (Some(path), None, None, None, false, Tab::Files);
        self.read(ctx);
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(result) = self.job.as_ref().and_then(Job::poll) {
            self.job = None;
            match result.and_then(|r| r) {
                Ok(Done::Rows(rows)) => self.rows = rows,
                Ok(Done::Findings(all)) => (self.findings, self.tab) = (Some(all), Tab::Check),
                Ok(Done::Notes) => shared.status = "Update.md and Error.md are written next to the mod".into(),
                Err(e) => shared.error(e),
            }
        }
        if self.job.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
        }
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            theme::page_header(ui, "Forza Mods", "Every kind of mod for Forza Horizon and Forza Motorsport, step by step, and a look into finished ones.", |_| {});
            self.commands(ui, shared);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                for (tab, name) in [(Tab::Make, "Make"), (Tab::Files, "Files"), (Tab::Check, "Check")] {
                    if kit::pivot(ui, self.tab == tab, name) {
                        self.tab = tab;
                    }
                }
            });
            ui.add_space(6.0);
            match self.tab {
                Tab::Make => kit::columns(ui, &[0.32, 0.68], |ui, column| if column == 0 { self.kinds(ui) } else { self.way(ui, shared) }),
                Tab::Files => self.files(ui, shared),
                Tab::Check => self.check(ui, shared),
            }
        });
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        let row = |name: &str, size, state| Row { name: name.into(), size, state };
        self.rows = vec![row("scene/exterior/bumperF/bumperf_a.modelbin", 1_840_000, State::Changed), row("scene/exterior/wing/wing_race.modelbin", 912_000, State::New), row("textures/badge.swatchbin", 88_000, State::New), row("car.carbin", 61_000, State::Changed), row("scene/interior/dash_a.modelbin", 2_400_000, State::Same)];
        if std::env::var("TORQSMITH_DEMO").is_ok_and(|d| d == "files") {
            (self.tab, self.path, self.original) = (Tab::Files, Some("my_mod.zip".into()), Some("original.zip".into()));
        }
    }
}

impl ForzaMods {
    fn read(&mut self, ctx: &egui::Context) {
        let Some(path) = self.path.clone() else { return };
        let original = self.original.clone();
        self.rows.clear();
        self.job = Some(Job::start(ctx, move || compare(&path, original.as_deref()).map(Done::Rows)));
    }

    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let (free, open) = (self.job.is_none(), self.path.is_some());
        ui.horizontal_wrapped(|ui| {
            if kit::command(ui, icon::FOLDER_OPEN, "Open mod", "The ZIP of a car or rim", free)
                && let Some(path) = kit::pick("Mods", &["zip"])
            {
                self.open(ui.ctx(), shared, path);
            }
            if kit::command(ui, icon::FOLDER, "Open folder", "An unpacked mod", free)
                && let Some(path) = rfd::FileDialog::new().pick_folder()
            {
                self.open(ui.ctx(), shared, path);
            }
            if kit::command(ui, icon::GIT_DIFF, "Compare with original", "Shows what the mod changes, adds and leaves out", free && open)
                && let Some(path) = kit::pick("Original", &["zip"])
            {
                (self.original, self.different, self.tab) = (Some(path), true, Tab::Files);
                self.read(ui.ctx());
            }
            if kit::command(ui, icon::CHECK_CIRCLE, "Check", "Finds mistakes and tells how to solve them", free && open)
                && let Some(path) = self.path.clone()
            {
                self.job = Some(Job::start(ui.ctx(), move || Ok(Done::Findings(validate::run(&path, None, None, &mut |_, _, _| true).findings))));
            }
            if kit::command(ui, icon::NOTE_PENCIL, "Write notes", "Update.md with the changes and Error.md with the problems, next to the mod", free && open && (self.original.is_some() || self.findings.is_some()))
                && let Some(path) = self.path.clone()
            {
                let (original, rows, findings) = (self.original.clone(), self.rows.clone(), self.findings.clone());
                self.job = Some(Job::start(ui.ctx(), move || {
                    if let Some(original) = original {
                        journal::update(&path, &lines(&path, &original, &rows)?);
                    }
                    if let Some(findings) = findings {
                        journal::errors(&path, &findings.iter().filter_map(journal::Entry::finding).collect::<Vec<_>>(), false);
                    }
                    Ok(Done::Notes)
                }));
            }
            if kit::command(ui, icon::BRIEFCASE, "New project", "Keeps models, textures and the car together and builds the mod", true) {
                shared.go(Page::Project);
            }
        });
        if let Some(path) = &self.path {
            let mut text = kit::file_name(path);
            if let Some(original) = &self.original {
                text += &format!("  ·  compared with {}", kit::file_name(original));
            }
            if !free {
                text += "  ·  working";
            }
            ui.label(RichText::new(text).size(12.0).color(palette(ui).secondary));
        }
    }

    fn kinds(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("kinds").auto_shrink(false).show(ui, |ui| {
            let mut group = "";
            for (i, m) in MAKES.iter().enumerate() {
                if m.group != group {
                    group = m.group;
                    kit::heading(ui, group);
                }
                if kit::list_row(ui, self.kind == i, m.title, "").clicked() {
                    self.kind = i;
                }
            }
        });
    }

    fn way(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let m = &MAKES[self.kind.min(MAKES.len() - 1)];
        let secondary = palette(ui).secondary;
        ScrollArea::vertical().id_salt("way").auto_shrink(false).show(ui, |ui| {
            ui.label(strong(m.title, 20.0));
            ui.label(RichText::new(m.about).color(secondary));
            ui.add_space(10.0);
            for (i, step) in m.steps.iter().enumerate() {
                ui.horizontal_top(|ui| {
                    ui.label(strong(format!("{}", i + 1), 14.0));
                    ui.add(egui::Label::new(*step).wrap());
                });
                ui.add_space(4.0);
            }
            ui.add_space(8.0);
            kit::heading(ui, "Tools");
            ui.horizontal_wrapped(|ui| {
                for page in m.pages {
                    let tool = page.tool();
                    // A tool that takes the open mod gets it at once.
                    let takes = self.path.as_ref().filter(|p| tools_for(p).contains(page));
                    let hint = if takes.is_some() { format!("{}. Opens the mod in it", tool.description) } else { tool.description.to_owned() };
                    if theme::button(ui, tool.icon, tool.title, Kind::Standard).on_hover_text(hint).clicked() {
                        match takes {
                            Some(path) => shared.open_in(*page, path.clone()),
                            None => shared.go(*page),
                        }
                    }
                }
            });
        });
    }

    fn files(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if self.path.is_none() {
            let rect = ui.available_rect_before_wrap();
            return theme::empty_state(ui, rect, icon::PACKAGE, "No mod open", "Open the ZIP or the folder of a mod.", "With the original car beside it you see what the mod changes.");
        }
        let count = |s| self.rows.iter().filter(|r| r.state == s).count();
        let mut text = format!("{} files, {}", self.rows.len() - count(State::Gone), size(self.rows.iter().filter(|r| r.state != State::Gone).map(|r| r.size).sum()));
        if self.original.is_some() {
            text += &format!("  ·  {} new, {} changed, {} missing", count(State::New), count(State::Changed), count(State::Gone));
        }
        ui.horizontal(|ui| {
            ui.label(text);
            if self.original.is_some() {
                ui.checkbox(&mut self.different, "Only differences");
            }
        });
        kit::search_field(ui, &mut self.search, "Search files");
        let words = self.search.trim().to_lowercase();
        let found: Vec<usize> = (0..self.rows.len()).filter(|i| { let r = &self.rows[*i]; (!self.different || !matches!(r.state, State::Same)) && r.name.to_lowercase().contains(&words) }).collect();
        if let Some(row) = self.chosen.and_then(|i| self.rows.get(i)).filter(|r| r.state != State::Gone) {
            let path = self.path.clone().expect("checked");
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Open in").color(palette(ui).secondary));
                for page in tools_for(Path::new(&row.name)).iter().take(5) {
                    // A tool gets the file itself, or the ZIP it lies in when it can read one.
                    let target = if path.is_dir() { path.join(&row.name) } else { path.clone() };
                    if !tools_for(&target).contains(page) {
                        continue;
                    }
                    if theme::button(ui, page.tool().icon, page.tool().title, Kind::Standard).clicked() {
                        shared.open_in(*page, target);
                    }
                }
            });
        }
        ScrollArea::vertical().id_salt("files").auto_shrink(false).show_rows(ui, 42.0, found.len(), |ui, range| {
            for &i in &found[range] {
                let row = &self.rows[i];
                let detail = if row.state == State::Plain { size(row.size) } else { format!("{}  ·  {}", size(row.size), row.state.name()) };
                let response = kit::list_row(ui, self.chosen == Some(i), &row.name, &detail);
                let dot = response.rect.right_center() - egui::vec2(14.0, 0.0);
                if matches!(row.state, State::New | State::Changed | State::Gone) {
                    ui.painter().circle_filled(dot, 3.5, color(ui, row.state));
                }
                if response.clicked() {
                    self.chosen = Some(i);
                }
            }
        });
    }

    fn check(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let Some(findings) = &self.findings else {
            let rect = ui.available_rect_before_wrap();
            return theme::empty_state(ui, rect, icon::CHECK_CIRCLE, "Not checked yet", "Open a mod and press Check.", "Each problem comes with its cause and a solution.");
        };
        let count = |s| findings.iter().filter(|f| f.severity == s).count();
        let mut go = false;
        ui.horizontal(|ui| {
            ui.label(strong(format!("{} errors, {} warnings", count(Severity::Error), count(Severity::Warning)), 14.0));
            go = kit::command(ui, icon::ARROW_SQUARE_OUT, "Mod Validator", "The full check with the tree of files, for a certain game", true);
        });
        let p = palette(ui);
        ScrollArea::vertical().id_salt("check").auto_shrink(false).show(ui, |ui| {
            if findings.iter().all(|f| f.severity == Severity::Info) {
                ui.label("Nothing is wrong with the files. Whether it looks right shows only the game.");
            }
            for f in findings.iter().filter(|f| f.severity != Severity::Info).take(400) {
                let (cause, fix) = RULES.iter().find(|r| r.0 == f.rule).map_or(("", ""), |r| (r.2, r.3));
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(if f.severity == Severity::Error { icon::X_CIRCLE } else { icon::WARNING }).color(if f.severity == Severity::Error { p.critical } else { p.text }));
                    ui.label(strong(&f.message, 13.0));
                });
                for text in [f.file.as_str(), cause] {
                    if !text.is_empty() {
                        ui.label(RichText::new(text).size(11.0).color(p.secondary));
                    }
                }
                if !fix.is_empty() {
                    ui.label(RichText::new(format!("Solution: {fix}")).size(12.0));
                }
                ui.separator();
            }
        });
        if go && let Some(path) = self.path.clone() {
            shared.open_in(Page::ModValidator, path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn differences_are_found() {
        let folder = std::env::temp_dir().join(format!("torqsmith-forza-mods-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("mod/Scene")).unwrap();
        for (name, data) in [("Scene/a.txt", "one"), ("b.txt", "two"), ("c.txt", "new")] {
            std::fs::write(folder.join("mod").join(name), data).unwrap();
        }
        let zip = |name: &str, files: &[(&str, &str)]| {
            let path = folder.join(name);
            torqsmith_formats::zip_write::create_from(&path, files.iter().map(|f| (f.0.to_owned(), f.1.as_bytes().to_vec())).collect()).unwrap();
            path
        };
        let original = zip("original.zip", &[("scene/A.txt", "one"), ("b.txt", "too"), ("gone.txt", "x")]);
        let modded = zip("mod.zip", &[("Scene/a.txt", "one"), ("b.txt", "two"), ("c.txt", "new")]);
        for path in [folder.join("mod"), modded] {
            let rows = compare(&path, Some(&original)).unwrap();
            let states: Vec<_> = rows.iter().map(|r| (r.name.as_str(), r.state)).collect();
            assert_eq!(states, [("b.txt", State::Changed), ("c.txt", State::New), ("Scene/a.txt", State::Same), ("gone.txt", State::Gone)]);
            let text = lines(&path, &original, &rows).unwrap().join("\n");
            assert!(text.contains("Changed `b.txt`") && text.contains("Added `c.txt`") && text.contains("Removed `gone.txt`") && !text.contains("a.txt"), "{text}");
        }
        assert!(compare(&original, None).unwrap().iter().all(|r| r.state == State::Plain));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn every_kind_has_a_way() {
        assert!(MAKES.iter().all(|m| !m.steps.is_empty() && !m.pages.is_empty() && m.pages.iter().all(|p| p.tool().ready)));
    }
}
