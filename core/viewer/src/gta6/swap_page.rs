//! Model Swap: puts another file, or an edited version of itself, in the place of a file of the game.

use super::{
    archive_page,
    engine::{self, Gta, Runner, Task, finished},
    extension, handed, is_model, last_name, mods,
};
use crate::{
    app::Shared,
    data::Page,
    kit::{self, ToolPage},
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Default, Debug)]
enum With {
    #[default]
    Entry,
    File,
    Gltf,
}

enum Done {
    Built(String, bool),
    Exported(PathBuf),
    Installed(String),
}

#[derive(Default)]
pub struct SwapPage {
    target: String,
    with: With,
    source: String,
    file: String,
    name: String,
    /// Near and far versions of a garment or head too
    all: bool,
    built: bool,
    log: Vec<String>,
    task: Option<Task<Done>>,
}

/// The same part for another distance: `shirt.zdd`, `shirt+hi.zdd`, `shirt+lo.zdd`
fn other(entry: &str, end: &str) -> String {
    let (stem, kind) = entry.rsplit_once('.').unwrap_or((entry, ""));
    let stem = stem.strip_suffix("+hi").or_else(|| stem.strip_suffix("+lo")).unwrap_or(stem);
    format!("{stem}{end}.{kind}")
}

fn find(run: &Runner, entry: &str) -> Result<Option<archive_page::Entry>, String> {
    let Some((archive, _)) = entry.to_lowercase().rfind(".rpf/").map(|i| entry.split_at(i + 4)) else { return Err(format!("{entry} is not a path inside an archive")) };
    Ok(archive_page::list(run, archive)?.into_iter().find(|e| e.path.eq_ignore_ascii_case(entry)))
}

/// A new folder in the work folder that goes when this is dropped
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        Self(Gta::now().work().join("swap").join(format!("{}-{}", std::process::id(), crate::view::next_id())))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn extract(run: &Runner, entry: &str, scratch: &Scratch) -> Result<PathBuf, String> {
    run.say(format!("Extracting {}", last_name(entry)));
    let said = run.archives(&["extract", &Gta::now().full(entry), "-o", &scratch.0.to_string_lossy()])?;
    let all = engine::files_in(&scratch.0);
    let named = all.iter().find(|f| kit::file_name(f).eq_ignore_ascii_case(last_name(entry)));
    named.or(all.first()).cloned().ok_or_else(|| format!("{} could not be extracted.\n\n{}", last_name(entry), engine::last_lines(&said.all())))
}

/// Writes the edited glTF into a copy of the model. Gives notes about it and whether parts lie far from the old mesh.
fn put_gltf(run: &Runner, target: &str, glb: &str, output: &Path) -> Result<bool, String> {
    let entry = find(run, target)?.filter(|e| e.virt > 0).ok_or_else(|| format!("{target} was not found as a model in its archive"))?;
    let scratch = Scratch::new();
    let raw = extract(run, target, &scratch)?;
    let edited = scratch.0.join("edited");
    run.say(format!("Writing the model into {}", last_name(target)));
    let answer = run.core(&["model-edit", &raw.to_string_lossy(), "--virt", &entry.virt.to_string(), "--gltf", glb, "--out", &edited.to_string_lossy()])?;
    let (lines, far) = report(&answer, target)?;
    lines.into_iter().for_each(|l| run.note(l));
    copy(&edited, output)?;
    Ok(far)
}

/// What the engine says about an edited model. An error when it did not go in.
fn report(answer: &Value, target: &str) -> Result<(Vec<String>, bool), String> {
    let r = &answer["report"];
    let n = |key: &str| r[key].as_u64().unwrap_or(0);
    if answer["rebuilt"] != true {
        if n("moved") == 0 {
            return Err("Nothing was changed: the .glb is the model as it was. Was the edited one exported under another name?".into());
        }
        return Ok((vec![format!("{} of {} points moved, at most {:.3} m", n("moved"), n("vertices"), r["maxMove"].as_f64().unwrap_or(0.0))], false));
    }
    let mut lines = vec![format!("The mesh was rebuilt: {} pieces, {} points, {} triangles", n("replaced"), n("vertices"), n("triangles"))];
    for (key, text) in [
        ("cleared", "Pieces that are not in the .glb any more and were taken off"),
        ("unnamed", "Pieces with a new material, which got the one of the nearest piece"),
        ("lowerLods", "Pieces for farther away, which keep their old shape"),
        ("lightened", "Points before the mesh was made lighter to fit"),
        ("far", "Points far from the old mesh, which follow its nearest bones"),
    ] {
        if n(key) > 0 {
            lines.push(format!("{text}: {}", n(key)));
        }
    }
    let refused: Vec<&str> = r["refused"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if let Some(first) = refused.first() {
        return Err(format!("The mesh did not go in. {first}"));
    }
    // A few points do no harm, and all of a head turns with the head.
    let far = !last_name(target).contains("head_") && n("far") > n("vertices") / 5;
    Ok((lines, far))
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to.parent().expect("has one")).map_err(|e| e.to_string())?;
    kit::write_file(to, &std::fs::read(from).map_err(|e| format!("{}: {e}", from.display()))?)
}

struct Plan {
    target: String,
    with: With,
    source: String,
    file: String,
    name: String,
    all: bool,
}

impl Plan {
    fn put(&self, run: &Runner, target: &str, source: &str, folder: &Path) -> Result<bool, String> {
        let output = folder.join(target);
        match self.with {
            With::Gltf => put_gltf(run, target, &self.file, &output),
            With::File => copy(Path::new(&self.file), &output).map(|()| false),
            With::Entry => {
                let scratch = Scratch::new();
                copy(&extract(run, source, &scratch)?, &output).map(|()| false)
            }
        }
    }

    fn build(&self, run: &Runner) -> Result<Done, String> {
        let folder = Gta::now().mod_folder(&self.name);
        let mut far = self.put(run, &self.target, &self.source, &folder)?;
        run.note(format!("{} is in the mod", last_name(&self.target)));
        if self.all && self.with != With::File {
            for end in ["", "+hi", "+lo"] {
                let (target, source) = (other(&self.target, end), other(&self.source, end));
                if target.eq_ignore_ascii_case(&self.target) {
                    continue;
                }
                let there = find(run, &target)?.is_some() && (self.with == With::Gltf || find(run, &source)?.is_some());
                if there {
                    far |= self.put(run, &target, &source, &folder)?;
                    run.note(format!("{} is in the mod", last_name(&target)));
                } else {
                    run.note(format!("{} stays: there is no such file for both", last_name(&target)));
                }
            }
        }
        mods::package(run, &folder, &self.name)?;
        Ok(Done::Built(self.name.clone(), far))
    }
}

impl ToolPage for SwapPage {
    fn open(&mut self, _ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        self.with = if kit::has_extension(&path, "glb") { With::Gltf } else { With::File };
        self.file = path.to_string_lossy().into_owned();
        self.built = false;
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        for text in handed(Page::GtaSwap) {
            if let Some(target) = text.strip_prefix("target:") {
                self.target = target.into();
                if self.name.is_empty() {
                    let stem = last_name(target).split('.').next().unwrap_or("mod");
                    self.name = format!("swap-{stem}").chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '-' }).collect();
                }
            } else if let Some(source) = text.strip_prefix("source:") {
                (self.source, self.with) = (source.into(), With::Entry);
            }
            self.built = false;
        }
        if let Some(task) = &self.task {
            self.log.extend(task.news());
        }
        if let Some(result) = finished(ui.ctx(), &mut self.task) {
            match result {
                Ok(Done::Built(name, far)) => {
                    self.built = true;
                    shared.status = format!("{name} is built and checked");
                    self.log.push(if far { "Built, but parts of it may bend wrongly: they lie far from the old mesh." } else { "Built and checked." }.into());
                }
                Ok(Done::Exported(path)) => {
                    self.log.push(format!("Exported {}. Edit it in Blender, export it as .glb under another name and choose that file here.", path.display()));
                    self.with = With::Gltf;
                    (shared.platform.reveal)(&path);
                }
                Ok(Done::Installed(name)) => {
                    shared.status = format!("{name} is installed");
                    self.log.push(shared.status.clone());
                }
                Err(e) => {
                    self.log.push(e.clone());
                    shared.error(e);
                }
            }
        }
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            if super::ready(ui, shared) {
                theme::page_header(ui, "Model Swap", "Replaces one file of the game with another, or with an edited version of itself.", |_| {});
                kit::columns(ui, &[0.6, 0.4], |ui, column| if column == 0 { self.form(ui) } else { self.output(ui) });
            }
        });
    }
}

impl SwapPage {
    /// Why it cannot be built yet
    fn missing(&self) -> Option<&'static str> {
        if !self.target.to_lowercase().contains(".rpf/") {
            return Some("Choose the file to replace in the Archive Browser with \"Swap: replace this\"");
        }
        match self.with {
            With::Entry if !self.source.to_lowercase().contains(".rpf/") => return Some("Choose the replacement in the Archive Browser with \"Swap: use this\""),
            With::Entry if extension(&self.source) != extension(&self.target) => return Some("Both files have to be of the same kind"),
            With::File | With::Gltf if !Path::new(&self.file).is_file() => return Some("Choose the file"),
            With::Gltf if !is_model(&self.target) => return Some("Only models can be edited as glTF"),
            _ => {}
        }
        (!mods::valid_name(&self.name)).then_some("The name of the mod: letters, digits, - and _ only")
    }

    fn form(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let width = ui.available_width();
            let before = (self.target.clone(), self.source.clone(), self.file.clone(), self.name.clone(), self.with, self.all);
            kit::heading(ui, "File to replace");
            kit::text_field(ui, &mut self.target, width, "levels.rpf/...");
            kit::heading(ui, "Replacement");
            ui.horizontal(|ui| {
                for (with, text) in [(With::Entry, "Another file of the game"), (With::File, "A file on this computer"), (With::Gltf, "This model, edited as glTF")] {
                    ui.selectable_value(&mut self.with, with, text);
                }
            });
            if self.with == With::Entry {
                kit::text_field(ui, &mut self.source, width, "levels.rpf/...");
            } else {
                ui.horizontal(|ui| {
                    kit::text_field(ui, &mut self.file, width - 110.0, if self.with == With::Gltf { "The edited .glb of this model" } else { "A file of the same kind" });
                    if theme::button(ui, icon::FOLDER_OPEN, "Choose", Kind::Standard).clicked() {
                        let file = if self.with == With::Gltf { kit::pick("glTF", &["glb"]) } else { rfd::FileDialog::new().pick_file() };
                        if let Some(file) = file {
                            self.file = file.to_string_lossy().into_owned();
                        }
                    }
                });
            }
            if extension(&self.target) == "zdd" && self.with != With::File {
                ui.checkbox(&mut self.all, "Near and far files too").on_hover_text("Clothes and heads have a file for near (+hi), one for far (+lo) and one without");
            }
            kit::heading(ui, "Name of the mod");
            kit::text_field(ui, &mut self.name, 300.0, "swap-something");
            kit::label(ui, "Several swaps can go into one mod: use the same name. What else is in the mod stays.");
            if before != (self.target.clone(), self.source.clone(), self.file.clone(), self.name.clone(), self.with, self.all) {
                self.built = false;
            }
            ui.add_space(8.0);
            let (missing, free) = (self.missing(), self.task.is_none());
            if let Some(task) = &self.task {
                super::working(ui, task);
            }
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(free && missing.is_none(), |ui| {
                    if theme::sized_button(ui, icon::HAMMER, "Build and check", Kind::Accent, vec2(0.0, 32.0)).clicked() {
                        self.log.clear();
                        let clean = |t: &str| t.trim().trim_matches('/').to_owned();
                        let plan = Plan { target: clean(&self.target), with: self.with, source: clean(&self.source), file: self.file.clone(), name: self.name.clone(), all: self.all && extension(&self.target) == "zdd" };
                        self.task = Some(Task::start(ui.ctx(), "Building", move |run| plan.build(run)));
                    }
                });
                if kit::command(ui, icon::DOWNLOAD_SIMPLE, "Install", "Puts the mod into the mods folder", free && self.built) {
                    let folder = Gta::now().mod_folder(&self.name);
                    self.task = Some(Task::start(ui.ctx(), "Installing", move |run| mods::install(run, &folder).map(Done::Installed)));
                }
                if kit::command(ui, icon::EXPORT, "Export glTF to edit", "For Blender. Change it, but leave it in its place", free && is_model(&self.target)) {
                    let target = self.target.trim().trim_matches('/').to_owned();
                    self.task = Some(Task::start(ui.ctx(), "Converting", move |run| {
                        let made = engine::model(run, &target)?;
                        let out = Path::new(&Gta::now().projects).join("_gltf").join(format!("{}.glb", last_name(&target)));
                        copy(&made, &out).map(|()| Done::Exported(out))
                    }));
                }
            });
            if let Some(missing) = missing {
                ui.label(RichText::new(missing).size(12.0).color(palette(ui).secondary));
            }
        });
    }

    fn output(&mut self, ui: &mut Ui) {
        ui.label(strong("Output", 14.0));
        ScrollArea::both().auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
            for line in self.log.iter().rev().take(300).rev() {
                ui.label(RichText::new(line).size(11.0).monospace());
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_and_far_files_and_reports() {
        assert_eq!((other("a/shirt+hi.zdd", ""), other("a/shirt.zdd", "+lo")), ("a/shirt.zdd".into(), "a/shirt+lo.zdd".into()));
        let same = serde_json::json!({"rebuilt": false, "report": {"moved": 0, "vertices": 9}});
        assert!(report(&same, "a.zdr").unwrap_err().contains("Nothing was changed"));
        let new = serde_json::json!({"rebuilt": true, "report": {"replaced": 2, "vertices": 100, "triangles": 50, "far": 40}});
        assert!(report(&new, "a/coat.zdd").unwrap().1 && !report(&new, "a/head_01.zdd").unwrap().1);
        let no = serde_json::json!({"rebuilt": true, "report": {"refused": ["too many points"]}});
        assert!(report(&no, "a.zdr").unwrap_err().contains("too many points"));
    }
}
