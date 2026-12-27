//! Mods being made: their folders, the files of the game in a form people can edit, and installing.

use super::{
    engine::{self, Gta, Runner, files_in, last_lines},
    extension, last_name,
};
use crate::kit;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

const TABLES: [&str; 3] = ["zldbmt", "pldbmt", "yldbmt"];
const PICTURES: [&str; 4] = ["ztd", "ptd", "ytd", "ttpf"];
const TEXTS: [&str; 20] = ["zmt", "zmap", "ztyp", "pmt", "pmap", "ptyp", "ymt", "ymap", "ytyp", "meta", "xml", "txt", "dat", "json", "list", "ini", "csv", "zpm", "zkit", "cfg"];
/// Folders of a mod that hold no files of the game
const OWN_FOLDERS: [&str; 5] = ["vcs", "tuning", "liveries", "pictures", "vcs-sources"];
pub const MANIFEST: &str = "vicerpf-mod.json";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Code,
    Table,
    Textures,
}

pub fn kind_of(path: &str) -> Kind {
    let e = extension(path);
    if TABLES.contains(&e.as_str()) {
        Kind::Table
    } else if PICTURES.contains(&e.as_str()) {
        Kind::Textures
    } else {
        Kind::Code
    }
}

pub fn can_edit(path: &str) -> bool {
    let e = extension(path);
    [&TABLES[..], &PICTURES, &TEXTS].iter().any(|l| l.contains(&e.as_str()))
}

/// Groups of the list of files
pub const GROUPS: [&str; 8] = ["All files", "Menus and HUD", "Game text (English)", "Game text (all)", "Textures", "Vehicles", "Weapons", "Weather and light"];

pub fn in_group(path: &str, group: usize) -> bool {
    let picture = kind_of(path) == Kind::Textures;
    match group {
        1 => path.contains("/data/ui/"),
        2 => path.contains("/lang/american"),
        3 => kind_of(path) == Kind::Table,
        4 => picture,
        5 => path.contains("vehicle") && !picture,
        6 => path.contains("weapon") && !picture,
        7 => path.contains("timecycle") || path.contains("weather"),
        _ => true,
    }
}

/// Every file of the game that can be edited, kept until an archive changes
pub fn editable(run: &Runner) -> Result<Vec<String>, String> {
    let now = Gta::now();
    let kept = now.work().join("files/list.txt");
    let time = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
    let game = files_in(Path::new(&now.game));
    let newest = game.iter().filter(|f| kit::has_extension(f, "rpf")).filter_map(|f| time(f)).max();
    if time(&kept) >= newest && let Ok(text) = std::fs::read_to_string(&kept) {
        return Ok(text.lines().map(str::to_owned).collect());
    }
    run.say("Looking through all archives. This takes a while the first time");
    let found = run.archives(&["find", &now.game, "*"])?;
    if !found.ok && found.out.is_empty() {
        return Err(last_lines(&found.err));
    }
    let root = format!("{}/", now.game.trim_end_matches('/'));
    let stores = game.iter().filter(|f| kit::has_extension(f, "ttpf")).map(|f| f.to_string_lossy().into_owned());
    let lines = found.out.lines().map(|l| l.trim().replace('\\', "/")).chain(stores);
    let all: BTreeSet<String> = lines.map(|l| l.strip_prefix(&root).unwrap_or(&l).to_owned()).filter(|l| can_edit(l)).collect();
    let all: Vec<String> = all.into_iter().collect();
    // Without this file the list is only made again next time.
    let _ = std::fs::create_dir_all(kept.parent().expect("has one")).and_then(|()| std::fs::write(&kept, all.join("\n")));
    Ok(all)
}

/// An opened file of the game
#[derive(Clone, Debug, PartialEq)]
pub struct GameFile {
    /// Its path in the game, archives included
    pub entry: String,
    pub kind: Kind,
    /// The version of the game in the form it is edited in: a file, or a folder of pictures
    pub stock: PathBuf,
    /// What the file of a mod is called after the entry: ".xml", ".json", or nothing
    pub form: &'static str,
}

impl GameFile {
    /// The edited version in the folder of a mod
    pub fn inside(&self, folder: &Path) -> PathBuf {
        folder.join(format!("{}{}", self.entry, self.form))
    }
}

fn with_end(path: &Path, end: &str) -> PathBuf {
    PathBuf::from(format!("{}{end}", path.display()))
}

/// Brings a file of the game into the form it is edited in.
pub fn open(run: &Runner, entry: &str) -> Result<GameFile, String> {
    let now = Gta::now();
    let root = now.work().join("files/stock");
    let at = root.join(entry);
    let file = |kind, stock: PathBuf, form| GameFile { entry: entry.into(), kind, stock, form };
    if extension(entry) == "ttpf" {
        return Ok(file(Kind::Textures, at, ""));
    }
    let have = || {
        for (end, kind) in [(".json", Kind::Table), (".xml", Kind::Code)] {
            let path = with_end(&at, end);
            if engine::fresh(&path, entry) {
                return Some(file(kind, path, end));
            }
        }
        if at.is_dir() {
            return (kind_of(entry) == Kind::Textures && files_in(&at).iter().any(|f| engine::fresh(f, entry))).then(|| file(Kind::Textures, at.clone(), ""));
        }
        engine::fresh(&at, entry).then(|| file(Kind::Code, at.clone(), ""))
    };
    if let Some(kept) = have() {
        return Ok(kept);
    }
    run.say(format!("Opening {}", last_name(entry)));
    let full = now.full(entry);
    let converted = run.archives(&["convert", &full, "-o", &root.to_string_lossy()])?;
    if let Some(file) = have() {
        return Ok(file);
    }
    // A plain text of the game has no other form.
    let raw = now.work().join("files/raw").join(format!("{}", std::process::id()));
    let said = run.archives(&["extract", &full, "-o", &raw.to_string_lossy()])?;
    let first = files_in(&raw).into_iter().next().and_then(|f| std::fs::read(f).ok());
    let _ = std::fs::remove_dir_all(&raw);
    match first {
        Some(data) if !data.contains(&0) && std::str::from_utf8(&data).is_ok() => {
            std::fs::create_dir_all(at.parent().expect("has one")).and_then(|()| std::fs::write(&at, data)).map_err(|e| e.to_string())?;
            Ok(file(Kind::Code, at, ""))
        }
        Some(_) => Err(format!("{} is in a form that cannot be edited here.\n\n{}", last_name(entry), last_lines(&converted.all()))),
        None => Err(last_lines(&format!("{}\n{}", converted.all(), said.all()))),
    }
}

/// One picture of a texture store, by its name
pub fn store_texture(run: &Runner, store: &str, name: &str) -> Result<PathBuf, String> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || "_-+@.".contains(c)) || name.starts_with('.') {
        return Err("This is not the name of a texture".into());
    }
    let now = Gta::now();
    let root = now.work().join("files/textures");
    let picture = root.join(last_name(store)).join(format!("{name}.png"));
    if !picture.is_file() {
        run.archives(&["convert", &format!("{}/{name}", now.full(store)), "-o", &root.to_string_lossy()])?;
    }
    picture.is_file().then_some(picture).ok_or_else(|| format!("{} has no texture called {name}", last_name(store)))
}

pub fn read_table(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("The text table could not be read: {e}"))
}

// ---------------------------------------------------------------- mods

pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn scripts_folder(folder: &Path) -> PathBuf {
    folder.join("vcs/scripts")
}

/// The files of the game a mod changes, by their paths in the game
pub fn changed_files(folder: &Path) -> Vec<String> {
    let mut all = BTreeSet::new();
    for file in files_in(folder) {
        let Ok(inside) = file.strip_prefix(folder) else { continue };
        let path = inside.to_string_lossy().replace('\\', "/");
        let Some((top, _)) = path.split_once('/') else { continue };
        if OWN_FOLDERS.contains(&top.to_lowercase().as_str()) || top.starts_with('.') || path.ends_with(".DS_Store") {
            continue;
        }
        all.insert(match extension(&path).as_str() {
            "vcsadd" => path.trim_end_matches(".vcsadd").to_owned(),
            "png" | "dds" => path.rsplit_once('/').map_or(path.clone(), |p| p.0.to_owned()),
            "xml" | "json" if can_edit(path.rsplit_once('.').expect("has one").0) => path.rsplit_once('.').expect("has one").0.to_owned(),
            _ => path,
        });
    }
    all.into_iter().collect()
}

pub fn has_scripts(folder: &Path) -> bool {
    !files_in(&folder.join("vcs")).is_empty()
}

/// Names of the mods in the projects folder
pub fn projects() -> Vec<String> {
    let read = std::fs::read_dir(&Gta::now().projects).into_iter().flatten().flatten();
    let mut all: Vec<String> = read.filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| valid_name(n)).collect();
    all.sort_by_key(|n| n.to_lowercase());
    all
}

/// Writes the list of files of a mod and checks the mod. An error tells what is wrong.
pub fn package(run: &Runner, folder: &Path, name: &str) -> Result<(), String> {
    if changed_files(folder).is_empty() {
        return if has_scripts(folder) { Ok(()) } else { Err("There is nothing in this mod yet".into()) };
    }
    let now = Gta::now();
    // Finder puts these into folders; they would count as files of the mod.
    files_in(folder).iter().filter(|f| f.file_name().is_some_and(|n| n == ".DS_Store")).for_each(|f| {
        let _ = std::fs::remove_file(f);
    });
    let path = folder.to_string_lossy();
    run.say("Writing the list of files");
    let said = run.archives(&["mod", "init", &path, "--name", name, "--game", &now.game])?;
    if !said.ok {
        return Err(last_lines(&said.all()));
    }
    run.say("Checking the mod");
    let mut arguments = vec!["mod", "check", &now.game, &path];
    if now.mods_problem().is_none() {
        arguments.extend(["--mods", &now.mods]);
    }
    let said = run.archives(&arguments)?;
    if said.ok { Ok(()) } else { Err(last_lines(&said.all())) }
}

/// The name a mod is installed under
pub fn name_of(folder: &Path) -> String {
    let manifest = std::fs::read_to_string(folder.join(MANIFEST)).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    let named = manifest.and_then(|m| m["name"].as_str().filter(|n| !n.is_empty()).map(str::to_owned));
    named.unwrap_or_else(|| kit::file_name(folder))
}

/// What a mod does on the computer besides changing the game
pub fn warnings(folder: &Path) -> Vec<String> {
    let actions = std::fs::read_to_string(folder.join("vcs/actions.txt")).unwrap_or_default();
    let mut all: Vec<String> = actions
        .lines()
        .filter_map(|l| {
            let mut parts = l.splitn(3, '\t').skip(1);
            match (parts.next()?, parts.next()?) {
                ("run", what) => Some(format!("A button starts {what}")),
                ("url", what) => Some(format!("A button opens {what}")),
                _ => None,
            }
        })
        .collect();
    let scripts = files_in(&scripts_folder(folder));
    if !scripts.is_empty() {
        let names: Vec<String> = scripts.iter().map(|s| kit::file_name(s)).collect();
        all.push(format!("It runs scripts in the game: {}", names.join(", ")));
    }
    all
}

/// Copies scripts and buttons of a mod to where the mod loader reads them, in place of the earlier ones.
pub fn install_scripts(folder: &Path, mods: &Path, name: &str) -> Result<(), String> {
    let target = mods.join("vcs").join(name);
    if !valid_name(name) {
        return if has_scripts(folder) { Err(format!("\"{name}\" has scripts, and a mod with scripts needs a name of letters, digits, - and _ only")) } else { Ok(()) };
    }
    let work = || {
        // What the scripts have saved in the game stays.
        if target.join("scripts").is_dir() {
            std::fs::remove_dir_all(target.join("scripts"))?;
        }
        for list in ["actions.txt", "cars.txt"] {
            let _ = std::fs::remove_file(target.join(list));
        }
        for file in files_in(&folder.join("vcs")) {
            let inside = file.strip_prefix(folder.join("vcs")).expect("below it");
            let wanted = inside == Path::new("actions.txt") || inside == Path::new("cars.txt") || inside.starts_with("scripts") && kit::has_extension(inside, "lua");
            if wanted {
                let to = target.join(inside);
                std::fs::create_dir_all(to.parent().expect("has one"))?;
                std::fs::copy(&file, to)?;
            }
        }
        Ok(())
    };
    work().map_err(|e: std::io::Error| format!("The scripts could not be copied: {e}"))
}

/// Checks and installs a mod folder. The archive tool leaves everything as it was when something fails.
pub fn install(run: &Runner, folder: &Path) -> Result<String, String> {
    let now = Gta::now();
    if let Some(problem) = now.mods_problem() {
        return Err(problem);
    }
    if !now.loader_installed() {
        return Err(format!("The mod loader {} is missing in {}. The game would not start with changed archives. See the GTA 6 Setup.", engine::LOADER, now.mods));
    }
    let name = name_of(folder);
    if has_scripts(folder) && !valid_name(&name) {
        return Err(format!("\"{name}\" has scripts, and a mod with scripts needs a name of letters, digits, - and _ only"));
    }
    package(run, folder, &name)?;
    if !changed_files(folder).is_empty() {
        run.say("Installing. The first change of a large archive copies it, which takes minutes");
        let said = run.archives(&["mod", "install", &now.game, &folder.to_string_lossy(), "--mods", &now.mods])?;
        if !said.ok {
            return Err(last_lines(&said.all()));
        }
    }
    install_scripts(folder, Path::new(&now.mods), &name)?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mod_tells_which_files_of_the_game_it_changes() {
        let folder = std::env::temp_dir().join(format!("torqsmith-gta-mod-{}", std::process::id()));
        let mods = folder.join("game-mods");
        let source = folder.join("my-mod");
        for file in ["common.rpf/data/a.zmt.xml", "common.rpf/data/ui.ztd/logo.png", "lang.rpf/american.zldbmt.json", "levels.rpf/car.zft", "vcs/scripts/start.lua", "vcs/actions.txt", "notes.txt"] {
            std::fs::create_dir_all(source.join(file).parent().unwrap()).unwrap();
            std::fs::write(source.join(file), "Radio\turl\thttps://example.com\n").unwrap();
        }
        assert_eq!(changed_files(&source), ["common.rpf/data/a.zmt", "common.rpf/data/ui.ztd", "lang.rpf/american.zldbmt", "levels.rpf/car.zft"]);
        assert_eq!(warnings(&source), ["A button opens https://example.com", "It runs scripts in the game: start.lua"]);
        std::fs::create_dir_all(mods.join("vcs/my-mod/scripts")).unwrap();
        std::fs::write(mods.join("vcs/my-mod/scripts/old.lua"), "").unwrap();
        std::fs::write(mods.join("vcs/my-mod/saved.txt"), "").unwrap();
        install_scripts(&source, &mods, "my-mod").unwrap();
        let there: Vec<String> = files_in(&mods).iter().map(|f| kit::file_name(f)).collect();
        assert_eq!(there, ["actions.txt", "saved.txt", "start.lua"]);
        assert!(install_scripts(&source, &mods, "../out").is_err());
        assert!(kind_of("x.zldbmt") == Kind::Table && can_edit("a/b.ztd") && !can_edit("a/b.zft") && valid_name("a-b_1") && !valid_name("a b"));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
