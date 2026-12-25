//! Mod Validator: checks a mod before it is shared.

use crate::{
    app::Shared,
    data::Page,
    kit::{self, Job, ToolPage, command},
    materials_page::all_games,
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, Color32, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    builder::Game,
    validate::{self, Finding, Found, RULES, Report, Severity},
    zip::Archive,
    zip_write,
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Default)]
struct Progress {
    done: usize,
    total: usize,
    file: String,
}

pub struct ValidatorPage {
    inputs: Vec<PathBuf>,
    reports: Vec<Report>,
    active: usize,
    target: Option<Game>,
    use_game: bool,
    show: [bool; 3],
    tree: bool,
    search: String,
    selected: Option<usize>,
    progress: Arc<Mutex<Progress>>,
    stop: Arc<AtomicBool>,
    job: Option<Job<Vec<Report>>>,
    confirm_fix: bool,
    message: String,
}

impl Default for ValidatorPage {
    fn default() -> Self {
        Self {
            inputs: Vec::new(),
            reports: Vec::new(),
            active: 0,
            target: None,
            use_game: true,
            show: [true; 3],
            tree: false,
            search: String::new(),
            selected: None,
            progress: Arc::default(),
            stop: Arc::default(),
            job: None,
            confirm_fix: false,
            message: String::new(),
        }
    }
}

fn rule(id: &str) -> Option<&'static (&'static str, &'static str, &'static str, &'static str)> {
    RULES.iter().find(|r| r.0 == id)
}

fn look(ui: &Ui, severity: Severity) -> (&'static str, Color32) {
    let p = palette(ui);
    match severity {
        Severity::Error => (icon::X_CIRCLE, p.critical),
        Severity::Warning => (icon::WARNING, Color32::from_rgb(0xFF, 0xB0, 0x20)),
        Severity::Info => (icon::INFO, p.accent),
    }
}

impl ToolPage for ValidatorPage {
    fn open(&mut self, ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        if self.job.is_some() {
            return;
        }
        self.inputs = vec![path];
        self.start(ctx, shared);
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(result) = self.job.as_ref().and_then(Job::poll) {
            self.job = None;
            match result {
                Ok(reports) => {
                    (self.reports, self.active, self.selected) = (reports, 0, None);
                    self.message = if self.stop.load(Ordering::Relaxed) {
                        "Validation cancelled. Partial results are shown. No files were changed.".into()
                    } else {
                        "Validation finished. No files were changed.".into()
                    };
                }
                Err(e) => shared.error(e),
            }
        }
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            self.commands(ui, shared);
            if self.inputs.is_empty() {
                let rect = ui.available_rect_before_wrap();
                let text = "Open or drop a ZIP, folder, carbin or modelbin. It is checked at once and never changed.";
                theme::empty_state(ui, rect, icon::PULSE, "No mod selected", text, crate::pages::OPEN_HINT);
                return;
            }
            if self.job.is_some() {
                let p = self.progress.lock().expect("progress");
                let share = p.done as f32 / p.total.max(1) as f32;
                ui.add(egui::ProgressBar::new(share).text(format!("{} / {}   {}", p.done, p.total, p.file)));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                return;
            }
            if self.inputs.len() > 1 {
                self.overview(ui);
            }
            self.summary(ui);
            kit::columns(ui, &[1.5, 1.0], |ui, i| match i {
                0 if self.tree => self.links(ui),
                0 => self.findings(ui),
                _ => self.details(ui),
            });
        });
        self.fix_dialog(ui, shared);
    }
}

impl ValidatorPage {
    fn start(&mut self, ctx: &egui::Context, shared: &Shared) {
        let folder = self.target.filter(|_| self.use_game).and_then(|g| shared.settings.game_paths.get(g.id())).map(PathBuf::from);
        let folder = folder.filter(|f| f.is_dir());
        self.stop.store(false, Ordering::Relaxed);
        let (inputs, target) = (self.inputs.clone(), self.target);
        let (progress, stop, repaint) = (self.progress.clone(), self.stop.clone(), ctx.clone());
        self.job = Some(Job::start(ctx, move || {
            let check = |path: &PathBuf| {
                validate::run(path, target, folder.as_deref(), &mut |done, total, file| {
                    *progress.lock().expect("progress") = Progress { done, total, file: file.into() };
                    repaint.request_repaint_after(std::time::Duration::from_millis(100));
                    !stop.load(Ordering::Relaxed)
                })
            };
            inputs.iter().map(check).collect()
        }));
    }

    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let keys = kit::file_keys(ui);
        let text = "Check a whole mod (ZIP, folder, carbin or modelbin) before you share it: missing files, broken paths, wrong versions and damaged files. Nothing is changed unless you press Fix.";
        theme::page_header(ui, "Mod Validator", text, |ui| {
            let idle = self.job.is_none();
            let mut chosen = Vec::new();
            if command(ui, icon::FILE_ZIP, "Open File", "Check a mod ZIP, .carbin or .modelbin", idle) || keys.open && idle {
                chosen.extend(kit::pick("Mods", &["zip", "carbin", "modelbin"]));
            }
            if command(ui, icon::FOLDER, "Open Folder", "Check an extracted mod folder", idle) {
                chosen.extend(rfd::FileDialog::new().pick_folder());
            }
            if command(ui, icon::LIST_CHECKS, "Check several mods", "Pick several mod ZIPs and check them one after another", idle) {
                chosen = kit::pick_many("Mods", &["zip"]);
            }
            if !chosen.is_empty() {
                shared.remember(&chosen[0], Page::ModValidator);
                self.inputs = chosen;
                self.start(ui.ctx(), shared);
            }
            theme::separator(ui);
            kit::label(ui, "Target game");
            let title = self.target.map_or("Auto (no target check)", Game::title);
            egui::ComboBox::from_id_salt("validator-target").width(200.0).selected_text(title).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.target, None, "Auto (no target check)");
                for game in all_games() {
                    ui.selectable_value(&mut self.target, Some(game), game.title());
                }
            });
            let known = self.target.is_some_and(|g| shared.settings.game_paths.contains_key(g.id()));
            ui.add_enabled_ui(known, |ui| {
                ui.checkbox(&mut self.use_game, "Check references against installed game")
                    .on_disabled_hover_text("Choose a target game whose folder is set in Game Setup");
            });
            let ready = idle && !self.inputs.is_empty();
            if command(ui, icon::PLAY, "Validate", "Run all checks on the selected input", ready) {
                self.start(ui.ctx(), shared);
            }
            if !idle && command(ui, icon::STOP, "Cancel", "Stop the running check", true) {
                self.stop.store(true, Ordering::Relaxed);
            }
            let report = self.reports.get(self.active);
            if command(ui, icon::EXPORT, "Save Report", "Save the findings as a text file", ready && report.is_some())
                && let (Some(report), Some(path)) = (report, kit::pick_save("report.txt", "Text File", "txt"))
            {
                let text = validate::to_text(report, &kit::file_name(&self.inputs[self.active]));
                match kit::write_file(&path, text.as_bytes()) {
                    Ok(()) => shared.saved(&path),
                    Err(e) => shared.error(e),
                }
            }
            let folder = self.inputs.get(self.active).filter(|p| p.is_dir()).cloned();
            if command(ui, icon::PACKAGE, "Build mod ZIP", "Pack the checked mod folder into a Forza ZIP, ready to share", ready && folder.is_some())
                && let Some(folder) = folder
            {
                pack(&folder, shared);
            }
            if command(ui, icon::TRASH, "Clear", "Clear the selected input and the results", ready) {
                let (target, use_game) = (self.target, self.use_game);
                *self = Self { target, use_game, ..Self::default() };
            }
            let name = self.inputs.get(self.active).map(|p| kit::file_name(p)).unwrap_or_default();
            kit::status(ui, &name, &self.message);
        });
    }

    fn overview(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("overview").max_height(130.0).show(ui, |ui| {
            for (i, (path, report)) in self.inputs.iter().zip(&self.reports).enumerate() {
                let detail = format!("{} errors, {} warnings", report.count(Severity::Error), report.count(Severity::Warning));
                if kit::list_row(ui, self.active == i, &kit::file_name(path), &detail).clicked() {
                    (self.active, self.selected) = (i, None);
                }
            }
        });
    }

    fn summary(&mut self, ui: &mut Ui) {
        let Some(report) = self.reports.get(self.active) else { return };
        let counts = [Severity::Error, Severity::Warning, Severity::Info].map(|s| (s, report.count(s)));
        let (state, severity) = if counts[0].1 > 0 {
            ("Errors: the mod will very likely fail to load or render correctly.", Severity::Error)
        } else if counts[1].1 > 0 {
            ("Warnings: no errors, but some points should be reviewed.", Severity::Warning)
        } else {
            ("Clean: no errors or warnings.", Severity::Info)
        };
        let fixable = report.findings.iter().any(|f| f.rule == "PATH-004");
        ui.horizontal_wrapped(|ui| {
            let (symbol, color) = look(ui, severity);
            let (symbol, color) = if severity == Severity::Info { (icon::CHECK_CIRCLE, palette(ui).success) } else { (symbol, color) };
            ui.label(RichText::new(symbol).size(20.0).color(color));
            ui.label(strong(state, 14.0));
            kit::label(ui, &format!("{} files, {} parsed", report.files, report.parsed));
            for (i, (s, n)) in counts.into_iter().enumerate() {
                let (symbol, color) = look(ui, s);
                let text = RichText::new(format!("{symbol} {n}")).color(if self.show[i] { color } else { palette(ui).tertiary });
                if ui.add(egui::Button::new(text)).on_hover_text("Show or hide these findings").clicked() {
                    self.show[i] = !self.show[i];
                }
            }
            for (value, title) in [(false, "Findings"), (true, "Dependencies")] {
                if kit::pivot(ui, self.tree == value, title) {
                    self.tree = value;
                }
            }
            if fixable && theme::button(ui, icon::WRENCH, "Fix paths", Kind::Standard).clicked() {
                self.confirm_fix = true;
            }
        });
    }

    fn findings(&mut self, ui: &mut Ui) {
        kit::search_field(ui, &mut self.search, "Search rule, message, asset, location…");
        let Some(report) = self.reports.get(self.active) else { return };
        let term = self.search.trim().to_lowercase();
        let fits = |f: &Finding| {
            self.show[f.severity as usize]
                && (term.is_empty() || format!("{} {} {} {}", f.rule, f.message, f.file, f.items.join(" ")).to_lowercase().contains(&term))
        };
        let shown: Vec<usize> = (0..report.findings.len()).filter(|i| fits(&report.findings[*i])).collect();
        if shown.is_empty() {
            ui.label(if report.findings.is_empty() { "No findings. Every check passed." } else { "No findings match the current filters." });
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, shown.len(), |ui, rows| {
            for i in &shown[rows] {
                let f = &report.findings[*i];
                let file = if f.file.is_empty() { "(whole mod)" } else { &f.file };
                ui.horizontal(|ui| {
                    let (symbol, color) = look(ui, f.severity);
                    ui.label(RichText::new(symbol).size(16.0).color(color));
                    if kit::list_row(ui, self.selected == Some(*i), &f.message, &format!("{}  ·  {file}", f.rule)).clicked() {
                        self.selected = Some(*i);
                    }
                });
            }
        });
    }

    fn links(&mut self, ui: &mut Ui) {
        let Some(report) = self.reports.get(self.active) else { return };
        let mut users: BTreeMap<&str, Vec<&validate::Link>> = BTreeMap::new();
        report.links.iter().for_each(|l| users.entry(&l.from).or_default().push(l));
        let count = |s: Found| report.links.iter().filter(|l| l.state == s).count();
        kit::label(
            ui,
            &format!("{} references  ·  {} missing  ·  {} not checked", report.links.len(), count(Found::Missing), count(Found::Unknown)),
        );
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (user, links) in users {
                egui::CollapsingHeader::new(user).id_salt(user).show(ui, |ui| {
                    for link in links {
                        let (text, color) = match link.state {
                            Found::InMod => ("In mod", palette(ui).success),
                            Found::ByName => ("Other folder", Color32::from_rgb(0xFF, 0xB0, 0x20)),
                            Found::InGame => ("In game", palette(ui).success),
                            Found::Missing => ("Missing", palette(ui).critical),
                            Found::Unknown => ("Not checked", palette(ui).secondary),
                        };
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(text).size(11.0).color(color));
                            ui.add(egui::Label::new(&link.to).truncate());
                        });
                    }
                });
            }
        });
    }

    fn details(&mut self, ui: &mut Ui) {
        let finding = self.selected.and_then(|i| self.reports.get(self.active)?.findings.get(i));
        let Some(f) = finding else {
            ui.label("Select a finding to see its details.");
            return;
        };
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.label(strong("Finding Details", 16.0));
            let category = rule(f.rule).map_or("", |r| r.1);
            ui.label(format!("{}  ·  {:?}  ·  {category}", f.rule, f.severity));
            ui.add(egui::Label::new(strong(f.message.clone(), 14.0)).wrap().selectable(true));
            if !f.file.is_empty() {
                kit::label(ui, "File");
                ui.add(egui::Label::new(&f.file).wrap().selectable(true));
            }
            if let Some((_, _, meaning, fix)) = rule(f.rule) {
                kit::heading(ui, "What it means");
                ui.add(egui::Label::new(*meaning).wrap());
                kit::heading(ui, "How to fix");
                ui.add(egui::Label::new(*fix).wrap());
            }
            if !f.items.is_empty() {
                kit::heading(ui, &format!("Affected ({})", f.items.len()));
                for item in f.items.iter().take(500) {
                    ui.add(egui::Label::new(RichText::new(item).size(12.0)).wrap().selectable(true));
                }
            }
        });
    }

    fn fix_dialog(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if !self.confirm_fix {
            return;
        }
        let Some(input) = self.inputs.get(self.active).cloned() else { return };
        let zip = kit::has_extension(&input, "zip");
        let answer = kit::dialog(&ui.ctx().clone(), "Fix these paths?", "Fix", true, |ui| {
            ui.label(if zip {
                "A fixed copy is written next to the original ZIP; the original stays as it is."
            } else {
                "The files are changed in place after a backup. Every '/' in these paths becomes '\\'; the files keep their size and nothing else changes."
            });
        });
        let Some(accepted) = answer else { return };
        self.confirm_fix = false;
        if !accepted {
            return;
        }
        let Some(report) = self.reports.get(self.active) else { return };
        let mut files: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for f in report.findings.iter().filter(|f| f.rule == "PATH-004") {
            files.entry(f.file.clone()).or_default().extend(f.items.clone());
        }
        match fix(&input, &files) {
            Ok((path, count)) => {
                self.inputs[self.active] = path;
                self.start(ui.ctx(), shared);
                self.message = format!("Fixed {count} paths. Validating again.");
            }
            Err(e) => shared.error(e),
        }
    }
}

fn fix(input: &Path, files: &BTreeMap<String, Vec<String>>) -> Result<(PathBuf, usize), String> {
    let mut count = 0;
    if kit::has_extension(input, "zip") {
        let stem = input.file_stem().unwrap_or_default().to_string_lossy();
        let target = input.with_file_name(format!("{stem}_fixed.zip"));
        if target.exists() {
            return Err(format!("{} already exists. Move it away first.", target.display()));
        }
        std::fs::copy(input, &target).map_err(|e| e.to_string())?;
        for (name, paths) in files {
            let archive = Archive::open(&target).map_err(|e| e.to_string())?;
            let entry = archive.find(name).ok_or("The archive has changed")?;
            let mut data = archive.extract(entry).map_err(|e| e.to_string())?;
            count += validate::fix_separators(&mut data, paths);
            drop(archive);
            zip_write::replace(&target, name, &data).map_err(|e| e.to_string())?;
        }
        return Ok((target, count));
    }
    let base = if input.is_dir() { input } else { input.parent().unwrap_or(input) };
    for (name, paths) in files {
        let path = base.join(name);
        let mut data = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        count += validate::fix_separators(&mut data, paths);
        kit::write_file(&path, &data)?;
    }
    Ok((input.to_owned(), count))
}

fn pack(folder: &Path, shared: &mut Shared) {
    let Some(target) = kit::pick_save(&format!("{}.zip", kit::file_name(folder)), "ZIP Archive", "zip") else { return };
    let inside = std::fs::read_dir(folder).map_err(|e| e.to_string());
    let result = inside.and_then(|list| {
        let entries: Vec<PathBuf> = list.flatten().map(|e| e.path()).filter(|p| *p != target).collect();
        let files = zip_write::collect(&entries).map_err(|e| e.to_string())?;
        zip_write::create(&target, &files).map_err(|e| e.to_string())
    });
    match result {
        Ok(_) => shared.saved(&target),
        Err(e) => shared.error(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_mod_gives_the_right_findings() {
        let folder = std::env::temp_dir().join(format!("forzacreator-validate-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("scene/exterior")).unwrap();
        let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../formats/tests/data/");
        std::fs::copy(format!("{data}scene_fh6.carbin"), folder.join("car.carbin")).unwrap();
        std::fs::copy(format!("{data}ref_fh5.modelbin"), folder.join("scene/exterior/body.modelbin")).unwrap();
        std::fs::write(folder.join("empty.modelbin"), b"").unwrap();
        std::fs::write(folder.join("broken.swatchbin"), b"nothing useful").unwrap();
        std::fs::write(folder.join("old.bak"), b"x").unwrap();
        let report = validate::run(&folder, Some(Game::Fh6), None, &mut |_, _, _| true);
        let has = |rule: &str| report.findings.iter().any(|f| f.rule == rule);
        for rule in ["COR-001", "COR-002", "WRN-001", "VER-001", "VER-004", "REF-008"] {
            assert!(has(rule), "{rule} is missing: {:#?}", report.findings);
        }
        assert!(!has("REF-001"), "without a game folder a model may still be part of the game");
        assert!(report.links.iter().any(|l| l.state == Found::InMod && l.to.ends_with("body.modelbin")));
        assert!(report.findings.iter().all(|f| super::rule(f.rule).is_some()));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn separators_are_fixed_without_changing_the_size() {
        let mut data = b"..game:\\a/b/c.. a/b".to_vec();
        assert_eq!(validate::fix_separators(&mut data, &["game:\\a/b/c".into()]), 1);
        assert_eq!(data, b"..game:\\a\\b\\c.. a/b");
    }
}
