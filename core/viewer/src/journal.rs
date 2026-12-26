//! Update.md and Error.md: what was changed in a mod, and what is wrong with it together with the way to solve it.
//! Both lie next to the mod, not inside, so they never get into the game.

use crate::{
    kit,
    store::{self, Settings},
    vault::local_time,
};
use forzacreator_formats::{
    carbin::Scene,
    lights::Lights,
    model,
    texture::Texture,
    validate::{Finding, RULES, Severity},
    zip::Archive,
};
use sha2::{Digest, Sha256};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, atomic::{AtomicU64, Ordering}},
};

/// Files that are made with the app, but are no part of a mod
const OTHER: [&str; 17] =
    ["md", "json", "txt", "png", "jpg", "jpeg", "obj", "mtl", "fbx", "glb", "gltf", "csv", "svg", "fcproject", "3so", "dds", "sql"];

static WRITING: Mutex<()> = Mutex::new(());
static PROBLEM: Mutex<Option<String>> = Mutex::new(None);
thread_local!(static QUIET: Cell<bool> = const { Cell::new(false) });

/// The last failure to write a note, once
pub fn problem() -> Option<String> {
    PROBLEM.lock().ok()?.take()
}

/// Runs work whose files are noted by the caller.
pub fn quiet<T>(work: impl FnOnce() -> T) -> T {
    let before = QUIET.replace(true);
    let result = work();
    QUIET.set(before);
    result
}

fn on() -> bool {
    !cfg!(test) && !QUIET.get() && Settings::load().mod_notes
}

fn has_carbin(folder: &Path) -> bool {
    fs::read_dir(folder).into_iter().flatten().flatten().any(|e| kit::has_extension(&e.path(), "carbin"))
}

/// The unpacked car a file belongs to
fn car_folder(file: &Path) -> Option<PathBuf> {
    file.ancestors().skip(1).take(6).find_map(|a| {
        if a.file_name().is_some_and(|n| n.eq_ignore_ascii_case("scene")) {
            return has_carbin(a).then(|| a.parent().map(Path::to_owned))?;
        }
        ["", "scene", "Scene"].iter().any(|s| has_carbin(&a.join(s))).then(|| a.to_owned())
    })
}

/// Folder of the notes for a mod (a ZIP or folder), and the name of the mod
fn place(target: &Path, games: &BTreeMap<String, String>) -> (PathBuf, String) {
    let folder = target.parent().unwrap_or(Path::new(".")).to_owned();
    let name = if kit::has_extension(target, "zip") { target.file_stem() } else { target.file_name() };
    let name = name.unwrap_or_default().to_string_lossy().into_owned();
    // Nothing is left behind in the folder of a game.
    if games.values().any(|g| !g.is_empty() && folder.starts_with(g)) {
        return (store::folder().join("Mod Notes"), name);
    }
    (folder, name)
}

/// The two notes of a mod
pub fn files(target: &Path) -> [PathBuf; 2] {
    let (folder, _) = place(target, &Settings::load().game_paths);
    [folder.join("Update.md"), folder.join("Error.md")]
}

fn save(path: &Path, text: &str) -> std::io::Result<()> {
    fs::create_dir_all(path.parent().unwrap_or(path))?;
    let temporary = path.with_extension("md.tmp");
    fs::write(&temporary, text)?;
    fs::rename(temporary, path)
}

/// An unreadable file is not taken for an empty one: that would erase it.
fn old_text(path: &Path) -> std::io::Result<String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        other => other,
    }
}

fn keep(result: std::io::Result<()>, path: &Path) {
    if let (Err(e), Ok(mut problem)) = (result, PROBLEM.lock()) {
        *problem = Some(format!("{} could not be written: {e}", path.display()));
    }
}

// ---------------------------------------------------------------- what changed

/// A few words about the content of a file
fn facts(name: &str, data: &[u8]) -> Option<String> {
    let lower = name.to_lowercase();
    let extension = lower.rsplit('.').next()?;
    Some(match extension {
        "modelbin" => {
            let m = model::parse(data).ok()?;
            let vertices: usize = m.meshes.iter().map(|m| m.positions.len()).sum();
            let triangles: usize = m.meshes.iter().map(|m| m.indices.len() / 3).sum();
            format!("{} meshes, {vertices} vertices, {triangles} triangles, {} materials", m.meshes.len(), m.materials.len())
        }
        "swatchbin" => {
            let t = Texture::parse(data).ok()?;
            let format = t.details.as_ref().map_or("", |d| d.encoding);
            format!("{} x {} {format}", t.width, t.height).trim_end().to_owned()
        }
        "carbin" => format!("{} models", Scene::parse(data).ok()?.models().count()),
        "bin" if lower.ends_with("lights.bin") => format!("{} lights", Lights::parse(data).ok()?.lights.len()),
        _ => return None,
    })
}

/// Models that came, went or were changed in a carbin
fn carbin_changes(old: &[u8], new: &[u8]) -> Vec<String> {
    let (Ok(old), Ok(new)) = (Scene::parse(old), Scene::parse(new)) else { return Vec::new() };
    let list = |s: &Scene| -> BTreeMap<String, Vec<forzacreator_formats::carbin::Model>> {
        let mut all: BTreeMap<String, Vec<_>> = BTreeMap::new();
        s.models().for_each(|m| all.entry(m.path.to_lowercase()).or_default().push(m.clone()));
        all
    };
    let (old, new) = (list(&old), list(&new));
    let mut out = Vec::new();
    for (path, models) in &new {
        match old.get(path) {
            None => out.push(format!("  - Model added: `{}`", models[0].path)),
            Some(before) if before != models => out.push(format!("  - Model settings changed: `{}`", models[0].path)),
            _ => {}
        }
    }
    out.extend(old.iter().filter(|o| !new.contains_key(o.0)).map(|o| format!("  - Model removed: `{}`", o.1[0].path)));
    const MOST: usize = 40;
    if out.len() > MOST {
        let more = out.len() - MOST;
        out.truncate(MOST);
        out.push(format!("  - and {more} more"));
    }
    out
}

/// Lines about one file. Empty when nothing changed.
pub fn change(name: &str, old: Option<&[u8]>, new: Option<&[u8]>) -> Vec<String> {
    let size = |d: &[u8]| crate::backup_page::size_text(d.len() as u64);
    match (old, new) {
        (Some(old), Some(new)) if old == new => Vec::new(),
        (None, None) => Vec::new(),
        (Some(_), None) => vec![format!("- Removed `{name}`")],
        (None, Some(new)) => vec![format!("- Added `{name}`: {}", facts(name, new).unwrap_or_else(|| size(new)))],
        (Some(old), Some(new)) => {
            let (before, after) = (facts(name, old), facts(name, new));
            let text = match (before, after) {
                (Some(a), Some(b)) if a != b => format!("{a} → {b}"),
                (_, Some(b)) => b,
                _ if old.len() != new.len() => format!("{} → {}", size(old), size(new)),
                _ => size(new),
            };
            let mut out = vec![format!("- Changed `{name}`: {text}")];
            if name.to_lowercase().ends_with(".carbin") {
                out.extend(carbin_changes(old, new));
            }
            out
        }
    }
}

fn add_update(folder: &Path, name: &str, time: u64, lines: &[String]) -> std::io::Result<()> {
    let path = folder.join("Update.md");
    let mut text = old_text(&path)?;
    if text.is_empty() {
        text = "# Update\n\nEvery change to the mods in this folder, written by ForzaCreator. The newest is at the end.\n".into();
    }
    let (date, clock) = local_time(time);
    let heading = format!("## {name} · {date} {clock}");
    if text.lines().rfind(|l| l.starts_with("## ")) != Some(&heading) {
        text = format!("{}\n\n{heading}\n\n", text.trim_end());
    }
    if !text.ends_with('\n') {
        text.push('\n');
    }
    lines.iter().for_each(|l| text += &format!("{l}\n"));
    save(&path, &text)
}

/// Notes changes to a mod, which is a ZIP or folder.
pub fn update(target: &Path, lines: &[String]) {
    if lines.is_empty() || !on() {
        return;
    }
    let (folder, name) = place(target, &Settings::load().game_paths);
    let _guard = WRITING.lock();
    keep(add_update(&folder, &name, store::now(), lines), &folder.join("Update.md"));
}

// ---------------------------------------------------------------- errors

/// One problem with its cause and solution
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    severity: &'static str,
    title: String,
    file: String,
    items: Vec<String>,
    cause: String,
    solution: String,
}

/// Words in an error, why it happens and what helps
const ADVICE: [(&[&str], &str, &str); 9] = [
    (&["method 21", "lzx"], "The game packs this file with LZX compression, which cannot be written into the ZIP.", "Unpack the car ZIP in the Zip Viewer, change the unpacked file and build a new ZIP there."),
    (&["permission denied", "operation not permitted", "read-only"], "The system does not allow writing here.", "Choose a folder of your own, for example in Documents, or check the rights of this folder."),
    (&["no space"], "The drive is full.", "Free some space, then try again."),
    (&["no such file", "not found", "no longer"], "A file was moved, renamed or deleted.", "Put the file back, or choose it again in the project."),
    (&["its own name in the mod"], "Two files of the project have the same name in the mod, or one has none.", "Give each file its own name in the mod, or switch one of them off."),
    (&["has no files"], "There is nothing to build yet.", "Add models, textures or other files to the project."),
    (&["choose first where"], "The project does not know where the mod belongs.", "Choose the ZIP or folder for the mod in the project."),
    (&["would replace the car zip"], "The mod has the same name and place as the original car.", "Choose another name or folder for the mod, so that the original stays."),
    (&["vertices", "triangle", "mesh", "fbx", "gltf", "glb"], "The model could not be used as it is.", "Open it in the Modelbin Creator: the check there names the mesh. Repair it in your 3D program and export it again."),
];

impl Entry {
    /// An error of the app itself
    pub fn failure(text: &str, file: &str) -> Self {
        let lower = text.to_lowercase();
        let known = ADVICE.iter().find(|a| a.0.iter().any(|w| lower.contains(w)));
        let (cause, solution) = known.map_or(
            ("The message above names the reason. There is no ready explanation for it.", "Try the step again with the original file. If it fails again, create a bug report on the Support page."),
            |a| (a.1, a.2),
        );
        let title = text.lines().next().unwrap_or("Unknown error").to_owned();
        Self { severity: "Error", title, file: file.into(), items: Vec::new(), cause: cause.into(), solution: solution.into() }
    }

    pub fn finding(f: &Finding) -> Option<Self> {
        let severity = match f.severity {
            Severity::Error => "Error",
            Severity::Warning => "Warning",
            Severity::Info => return None,
        };
        let (cause, solution) = RULES.iter().find(|r| r.0 == f.rule).map_or(("Unknown", "Check the file in its editor."), |r| (r.2, r.3));
        let mut solution = solution.to_owned();
        if f.rule == "PATH-004" {
            solution += " Automatic: open the mod in the Mod Validator and press Fix.";
        }
        Some(Self { severity, title: format!("{} ({})", f.message, f.rule), file: f.file.clone(), items: f.items.clone(), cause: cause.into(), solution })
    }

    fn id(&self) -> String {
        let hash = Sha256::digest(format!("{}\n{}\n{}", self.title, self.file, self.items.join("\n")));
        hash[..6].iter().map(|b| format!("{b:02x}")).collect()
    }

    fn text(&self, time: u64) -> String {
        const MOST: usize = 12;
        let (date, clock) = local_time(time);
        let mut out = format!("### {}: {}\n\n", self.severity, self.title);
        if !self.file.is_empty() {
            out += &format!("- File: `{}`\n", self.file);
        }
        out += &format!("- Found: {date} {clock}\n");
        self.items.iter().take(MOST).for_each(|i| out += &format!("- Affected: `{i}`\n"));
        if self.items.len() > MOST {
            out += &format!("- and {} more\n", self.items.len() - MOST);
        }
        out + &format!("\n**Cause:** {}\n\n**Solution:** {}\n", self.cause, self.solution)
    }
}

/// Entries of an older note: identifier and text with its first line
fn entries(text: &str, mark: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if let Some(id) = line.strip_prefix(mark).and_then(|l| l.strip_suffix(" -->")) {
            out.push((id.to_owned(), String::new()));
            inside = true;
        } else if line.starts_with("<!--") || line.starts_with("## ") {
            inside = false;
        } else if let Some(last) = out.last_mut().filter(|_| inside) {
            last.1 += &format!("{line}\n");
        }
    }
    out
}

fn write_errors(folder: &Path, name: &str, time: u64, now: &[Entry], more: bool) -> std::io::Result<()> {
    const SOLVED: usize = 100;
    let path = folder.join("Error.md");
    let old = old_text(&path)?;
    let marks = [format!("<!-- mod: {name} -->"), format!("<!-- end of mod: {name} -->")];
    let part = old.find(&marks[0]).and_then(|a| Some((a, a + old[a..].find(&marks[1])? + marks[1].len())));
    let before = part.map_or("", |(a, b)| &old[a..b]);
    let known = entries(before, "<!-- open: ");
    let mut solved = entries(before, "<!-- solved: ");
    let mut open: Vec<(String, String)> = if more { known.clone() } else { Vec::new() };
    let mut seen: BTreeSet<String> = open.iter().map(|o| o.0.clone()).collect();
    for entry in now {
        let id = entry.id();
        if seen.insert(id.clone()) {
            // The first date stays.
            let text = known.iter().find(|k| k.0 == id).map_or_else(|| entry.text(time), |k| k.1.clone());
            open.push((id, text));
        }
    }
    let (date, clock) = local_time(time);
    for (id, text) in known {
        if !seen.contains(&id) {
            solved.insert(0, (id, format!("{}\n\n**Solved:** {date} {clock}\n", text.trim_end())));
        }
    }
    solved.truncate(SOLVED);
    let mut block = format!("{}\n## {name}\n\nLast check: {date} {clock}. ", marks[0]);
    block += &if open.is_empty() { "No open problems.\n".into() } else { format!("Open problems: {}\n", open.len()) };
    for (id, text) in &open {
        block += &format!("\n<!-- open: {id} -->\n{}\n", text.trim());
    }
    if !solved.is_empty() {
        block += &format!("\n## {name}: solved\n");
        for (id, text) in &solved {
            block += &format!("\n<!-- solved: {id} -->\n{}\n", text.trim());
        }
    }
    block += &format!("\n{}", marks[1]);
    let text = match part {
        Some((a, b)) => format!("{}{block}{}", &old[..a], &old[b..]),
        None if old.is_empty() => {
            format!("# Error\n\nProblems of the mods in this folder and how to solve them, written by ForzaCreator. Solved ones move to the end of their mod by themselves.\n\n{block}\n")
        }
        None => format!("{}\n\n{block}\n", old.trim_end()),
    };
    save(&path, &text)
}

/// Notes the problems of a mod. With `more`, the ones known before stay open.
pub fn errors(target: &Path, now: &[Entry], more: bool) {
    if !on() {
        return;
    }
    let (folder, name) = place(target, &Settings::load().game_paths);
    let _guard = WRITING.lock();
    keep(write_errors(&folder, &name, store::now(), now, more), &folder.join("Error.md"));
}

/// Checks a mod in the background and notes what is wrong. Only the last of several quick calls works.
fn check(target: PathBuf) {
    static LAST: AtomicU64 = AtomicU64::new(0);
    static CHECKING: Mutex<()> = Mutex::new(());
    let number = LAST.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(600));
        let _guard = CHECKING.lock();
        if LAST.load(Ordering::SeqCst) != number {
            return;
        }
        let report = forzacreator_formats::validate::run(&target, None, None, &mut |_, _, _| LAST.load(Ordering::SeqCst) == number);
        if LAST.load(Ordering::SeqCst) == number {
            let list: Vec<Entry> = report.findings.iter().filter_map(Entry::finding).collect();
            errors(&target, &list, false);
        }
    });
}

// ---------------------------------------------------------------- hooks of the editors

/// A file on its way into a mod: remembers what was there.
pub struct Before {
    target: PathBuf,
    name: String,
    old: Option<Vec<u8>>,
}

/// A file on the disk; `None` if it belongs to no car.
pub fn before_file(path: &Path) -> Option<Before> {
    let extension = path.extension()?.to_string_lossy().to_lowercase();
    if OTHER.contains(&extension.as_str()) || extension == "zip" || !on() {
        return None;
    }
    let target = car_folder(path)?;
    let name = path.strip_prefix(&target).ok()?.to_string_lossy().into_owned();
    Some(Before { target, name, old: fs::read(path).ok() })
}

pub fn before_entry(archive: &Path, entry: &str) -> Option<Before> {
    if !on() {
        return None;
    }
    let old = Archive::open(archive).ok().and_then(|a| a.extract(a.find(entry)?).ok());
    Some(Before { target: archive.into(), name: entry.into(), old })
}

impl Before {
    pub fn done(self, new: &[u8], result: &Result<(), String>) {
        match result {
            Ok(()) => {
                update(&self.target, &change(&self.name, self.old.as_deref(), Some(new)));
                check(self.target);
            }
            Err(e) => errors(&self.target, &[Entry::failure(e, &self.name)], true),
        }
    }
}

/// A finished mod that another part of the app has written as a whole
pub fn made(target: &Path, lines: &[String]) {
    if on() {
        update(target, lines);
        check(target.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("fc-journal-{}-{name}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn changes_are_described_and_added() {
        let data = |name: &str| fs::read(format!("{}/../formats/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let old = data("scene_fh6.carbin");
        let mut scene = Scene::parse(&old).unwrap();
        scene.parts[0].models[0].path = "game:\\media\\new.modelbin".into();
        let lines = change("Scene/a.carbin", Some(&old), Some(&scene.write().unwrap()));
        assert!(lines[0].starts_with("- Changed `Scene/a.carbin`: "), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("added: `game:\\media\\new.modelbin`")) && lines.iter().any(|l| l.contains("removed")), "{lines:?}");
        assert!(change("a", Some(&old), Some(&old)).is_empty());
        assert!(change("a.modelbin", None, Some(&data("ref_fh6.modelbin")))[0].contains("triangles"));
        assert!(change("a.swatchbin", None, Some(&data("tex.swatchbin")))[0].contains(" x "));

        let folder = folder("update");
        add_update(&folder, "car", 0, &["- One".into()]).unwrap();
        add_update(&folder, "car", 1, &["- Two".into()]).unwrap();
        add_update(&folder, "car", 600, &["- Three".into()]).unwrap();
        let text = fs::read_to_string(folder.join("Update.md")).unwrap();
        assert!(text.contains("- One\n- Two\n\n## car") && text.matches("## car").count() == 2, "{text}");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn errors_are_kept_until_they_are_solved() {
        let folder = folder("errors");
        let read = || fs::read_to_string(folder.join("Error.md")).unwrap();
        let finding = Finding { severity: Severity::Error, rule: "ARC-006", message: "Twice".into(), file: "a.zip".into(), items: vec!["x".into()] };
        let first = Entry::finding(&finding).unwrap();
        assert!(!first.solution.is_empty() && first.cause != "Unknown");
        let second = Entry::failure("a: No space left on device", "b");
        assert_eq!(second.cause, "The drive is full.");
        write_errors(&folder, "car", 0, std::slice::from_ref(&first), false).unwrap();
        write_errors(&folder, "other", 0, &[], false).unwrap();
        write_errors(&folder, "car", 60, std::slice::from_ref(&second), true).unwrap();
        assert!(read().contains("Open problems: 2") && read().contains("**Solution:**"), "{}", read());
        fs::write(folder.join("Error.md"), format!("{}\nMy own words\n", read())).unwrap();
        write_errors(&folder, "car", 120, std::slice::from_ref(&first), false).unwrap();
        let text = read();
        assert!(text.contains("Open problems: 1") && text.matches("**Solved:**").count() == 1 && text.contains("My own words"), "{text}");
        write_errors(&folder, "car", 180, &[], false).unwrap();
        write_errors(&folder, "car", 240, &[], false).unwrap();
        let text = read();
        assert!(text.matches("No open problems").count() == 2 && text.matches("**Solved:**").count() == 2, "{text}");
        assert_eq!(text.matches("### Error").count(), 2);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn notes_lie_beside_the_mod() {
        let folder = folder("place");
        fs::create_dir_all(folder.join("car/scene/exterior")).unwrap();
        fs::create_dir_all(folder.join("car/textures")).unwrap();
        fs::write(folder.join("car/scene/car.carbin"), b"").unwrap();
        for file in ["car/scene/exterior/a.modelbin", "car/scene/car.carbin", "car/textures/a.swatchbin"] {
            assert_eq!(car_folder(&folder.join(file)), Some(folder.join("car")), "{file}");
        }
        assert_eq!(car_folder(&folder.join("x.modelbin")), None);
        let none = BTreeMap::new();
        assert_eq!(place(&folder.join("car"), &none), (folder.clone(), "car".into()));
        assert_eq!(place(&folder.join("My.Car.zip"), &none), (folder.clone(), "My.Car".into()));
        let games = BTreeMap::from([("FH6".to_owned(), folder.display().to_string())]);
        assert_ne!(place(&folder.join("car.zip"), &games).0, folder);
        fs::remove_dir_all(folder).unwrap();
    }
}
