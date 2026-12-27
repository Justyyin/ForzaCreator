//! Mods of San Andreas and MTA: what is installed, in which order, on or off, and putting them in and out.
//! The game reads mods from its folder `modloader`, a server of MTA from `resources`. Files of the game are never changed.

use crate::{kit, store};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Component, Path, PathBuf},
};
use torqsmith_formats::{gtasa::{data::Text, dff::Dff, img, txd::Txd}, zip::Archive};

/// Folders the pages work with
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Folders {
    pub game: String,
    /// The folder `resources` of a server
    pub server: String,
}

fn settings() -> PathBuf {
    super::work().join("folders.json")
}

impl Folders {
    pub fn load() -> Self {
        std::fs::read_to_string(settings()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn save(&self) -> Result<(), String> {
        if cfg!(test) {
            return Ok(());
        }
        std::fs::create_dir_all(super::work()).map_err(|e| e.to_string())?;
        kit::write_file(&settings(), serde_json::to_string_pretty(self).map_err(|e| e.to_string())?.as_bytes())
    }
}

/// Why a folder is not that of the game
pub fn game_problem(folder: &str) -> Option<String> {
    if folder.is_empty() {
        return Some("Choose the folder of the game".into());
    }
    let there = |p: &str| Path::new(folder).join(p).is_file();
    (!there("models/gta3.img") || !there("data/peds.ide")).then(|| "models/gta3.img and data/peds.ide are not in this folder".into())
}

#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// The folder of the game
    Game(PathBuf),
    /// The folder `resources` of a server
    Server(PathBuf),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mod {
    pub name: String,
    pub on: bool,
    pub files: Vec<String>,
    /// Files another mod that is on has too
    pub shared: Vec<String>,
    pub folder: PathBuf,
}

type Files = Vec<(String, Vec<u8>)>;

fn say(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Files below a folder with `/` in their paths; links are not followed.
fn below(folder: &Path) -> Vec<String> {
    fn walk(folder: &Path, start: &str, out: &mut Vec<String>, deep: usize) {
        for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let (Ok(kind), name) = (e.file_type(), e.file_name().to_string_lossy().into_owned()) else { continue };
            if kind.is_dir() && deep < 12 {
                walk(&e.path(), &format!("{start}{name}/"), out, deep + 1);
            } else if kind.is_file() && name != ".DS_Store" {
                out.push(format!("{start}{name}"));
            }
        }
    }
    let mut out = Vec::new();
    walk(folder, "", &mut out, 0);
    out.sort();
    out
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 60 && !name.starts_with(['.', '_', ' ']) && !name.ends_with([' ', '.']) && name.chars().all(|c| c.is_alphanumeric() || " -_.()+".contains(c))
}

// ---------------------------------------------------------------- the settings of the loader

/// Lines of a section: from the one after its name to the next section
fn section(text: &Text, name: &str) -> Option<std::ops::Range<usize>> {
    let head = |l: &str| l.trim().strip_prefix('[').and_then(|l| l.split(']').next()).map(|s| s.trim().to_lowercase());
    let start = text.lines.iter().position(|l| head(l).as_deref() == Some(&name.to_lowercase()))? + 1;
    let end = text.lines[start..].iter().position(|l| head(l).is_some()).map_or(text.lines.len(), |n| start + n);
    Some(start..end)
}

fn key(line: &str) -> (&str, &str) {
    let line = line.split(';').next().unwrap_or("");
    let (k, v) = line.split_once('=').unwrap_or((line, ""));
    (k.trim(), v.trim())
}

/// `modloader.ini` with what this page needs of it
struct Loader {
    path: PathBuf,
    text: Text,
    profile: String,
}

impl Loader {
    fn open(game: &Path) -> Self {
        let path = game.join("modloader/modloader.ini");
        let text = Text::read(&std::fs::read(&path).unwrap_or_default());
        let profile = section(&text, "Folder.Config").and_then(|r| text.lines[r].iter().map(|l| key(l)).find(|k| k.0.eq_ignore_ascii_case("Profile")).map(|k| k.1.to_owned())).filter(|p| !p.is_empty()).unwrap_or_else(|| "Default".into());
        Self { path, text, profile }
    }
    fn name(&self, part: &str) -> String {
        format!("Profiles.{}.{part}", self.profile)
    }
    fn find(&self, part: &str, name: &str) -> Option<usize> {
        section(&self.text, &self.name(part))?.find(|i| key(&self.text.lines[*i]).0.eq_ignore_ascii_case(name))
    }
    fn on(&self, name: &str) -> bool {
        self.find("IgnoreMods", name).is_none() && self.priority(name) != 0
    }
    fn priority(&self, name: &str) -> i64 {
        self.find("Priority", name).and_then(|i| key(&self.text.lines[i]).1.parse().ok()).unwrap_or(50)
    }
    /// Sets the line of a mod in a section, or takes it out.
    fn set(&mut self, part: &str, name: &str, line: Option<String>) {
        if let Some(i) = self.find(part, name) {
            match line {
                Some(line) => self.text.lines[i] = line,
                None => drop(self.text.lines.remove(i)),
            }
            return;
        }
        let Some(line) = line else { return };
        let title = self.name(part);
        let Some(range) = section(&self.text, &title) else {
            self.text.lines.extend([String::new(), format!("[{title}]"), line]);
            return;
        };
        // After the last line that says something
        let at = range.clone().rev().find(|i| !self.text.lines[*i].trim().is_empty()).map_or(range.start, |i| i + 1);
        self.text.lines.insert(at, line);
    }
    fn save(&self) -> Result<(), String> {
        if self.path.is_file() {
            store::backup(&self.path)?;
        }
        kit::write_file(&self.path, &self.text.write())
    }
}

pub fn has_loader(game: &Path) -> bool {
    ["modloader.asi", "scripts/modloader.asi", "plugins/modloader.asi"].iter().any(|f| game.join(f).is_file())
}

// ---------------------------------------------------------------- the settings of a server

/// `mtaserver.conf` next to the resources
struct Server {
    path: PathBuf,
    text: Text,
}

/// Where the value of an attribute stands in a line
fn attribute(line: &str, name: &str) -> Option<std::ops::Range<usize>> {
    let lower = line.to_ascii_lowercase();
    let at = lower.find(&format!(" {name}="))? + name.len() + 2;
    let quote = line[at..].chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let start = at + 1;
    Some(start..start + line[start..].find(quote)?)
}

impl Server {
    fn open(resources: &Path) -> Self {
        let path = resources.parent().unwrap_or(resources).join("mtaserver.conf");
        let text = Text::read(&std::fs::read(&path).unwrap_or_default());
        Self { path, text }
    }
    /// Lines that name a resource and are not in a comment of several lines
    fn lines(&self) -> Vec<(usize, String)> {
        let mut inside = false;
        let mut out = Vec::new();
        for (i, l) in self.text.lines.iter().enumerate() {
            if !inside && l.trim_start().to_ascii_lowercase().starts_with("<resource ") && let Some(r) = attribute(l, "src") {
                out.push((i, l[r].to_owned()));
            }
            if let Some(at) = l.rfind("<!--") {
                inside = !l[at..].contains("-->");
            } else if l.contains("-->") {
                inside = false;
            }
        }
        out
    }
    fn find(&self, name: &str) -> Option<usize> {
        self.lines().into_iter().find(|l| l.1.eq_ignore_ascii_case(name)).map(|l| l.0)
    }
    fn on(&self, name: &str) -> bool {
        self.find(name).is_some_and(|i| { let l = &self.text.lines[i]; attribute(l, "startup").is_some_and(|r| &l[r] == "1") })
    }
    fn set(&mut self, name: &str, on: bool) -> Result<(), String> {
        let value = if on { "1" } else { "0" };
        if let Some(i) = self.find(name) {
            let line = &mut self.text.lines[i];
            match attribute(line, "startup") {
                Some(r) => line.replace_range(r, value),
                None => { let at = attribute(line, "src").expect("found by it").end + 1; line.insert_str(at, &format!(" startup=\"{value}\"")) }
            }
            return Ok(());
        }
        let end = self.text.lines.iter().rposition(|l| l.trim().eq_ignore_ascii_case("</config>")).ok_or("mtaserver.conf was not found next to the folder resources, or it is damaged")?;
        self.text.lines.insert(end, format!("    <resource src=\"{name}\" startup=\"{value}\" protected=\"0\" />"));
        Ok(())
    }
    fn save(&self) -> Result<(), String> {
        store::backup(&self.path)?;
        kit::write_file(&self.path, &self.text.write())
    }
}

// ---------------------------------------------------------------- scripts of a mod beside the loader

/// Files of a mod in the folder `moonloader` of a game, by game and mod
type Scripts = BTreeMap<String, BTreeMap<String, Vec<String>>>;

/// Kept beside the mods, so that it goes with the game
fn scripts_file(game: &Path) -> PathBuf {
    game.join("moonloader/torqsmith-mods.json")
}

fn scripts(game: &Path) -> Scripts {
    std::fs::read_to_string(scripts_file(game)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn own_scripts(game: &Path, name: &str) -> Vec<String> {
    scripts(game).get("mods").and_then(|m| m.get(name)).cloned().unwrap_or_default().into_iter().filter(|f| clean(f).is_some()).collect()
}

fn note_scripts(game: &Path, name: &str, files: Option<Vec<String>>) -> Result<(), String> {
    let mut all = scripts(game);
    let mods = all.entry("mods".into()).or_default();
    match files {
        Some(files) => drop(mods.insert(name.into(), files)),
        None => drop(mods.remove(name)),
    }
    std::fs::create_dir_all(game.join("moonloader")).map_err(say)?;
    kit::write_file(&scripts_file(game), serde_json::to_string_pretty(&all).map_err(say)?.as_bytes())
}

/// A script that is off keeps its place under a name the loader does not read.
const OFF: &str = ".off";

// ---------------------------------------------------------------- the list

fn is_resource(path: &Path) -> bool {
    path.join("meta.xml").is_file() || kit::has_extension(path, "zip") && Archive::open(path).is_ok_and(|a| a.entries.iter().any(|e| e.name.eq_ignore_ascii_case("meta.xml")))
}

/// Resources in a folder and in its groups, whose names stand in brackets
fn resources(folder: &Path, out: &mut Vec<Mod>, config: &Server, deep: usize) {
    for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let (path, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
        if name.starts_with('[') && path.is_dir() && deep < 6 {
            resources(&path, out, config, deep + 1);
        } else if is_resource(&path) {
            let name = if path.is_file() { path.file_stem().unwrap_or_default().to_string_lossy().into_owned() } else { name };
            let files = if path.is_dir() { below(&path) } else { Archive::open(&path).map(|a| a.entries.iter().map(|e| e.name.clone()).collect()).unwrap_or_default() };
            out.push(Mod { on: config.on(&name), name, files, shared: Vec::new(), folder: path });
        }
    }
}

/// Files the loader puts together line by line, so that two mods can both have them
fn merges(file: &str) -> bool {
    [".dat", ".cfg", ".ide", ".ini", ".txt", ".md", ".fxt", ".lua", ".cs", ".wav", ".mp3", ".png", ".jpg"].iter().any(|e| file.ends_with(e))
}

/// The mods in the order they are read; a later one wins over the ones before.
pub fn list(place: &Place) -> Result<Vec<Mod>, String> {
    let mut mods = Vec::new();
    match place {
        Place::Game(game) => {
            let loader = Loader::open(game);
            for e in std::fs::read_dir(game.join("modloader")).into_iter().flatten().flatten().filter(|e| e.path().is_dir()) {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    continue;
                }
                let mut files = below(&e.path());
                files.extend(own_scripts(game, &name).into_iter().map(|f| format!("moonloader/{f}")));
                mods.push(Mod { on: loader.on(&name), files, shared: Vec::new(), folder: e.path(), name });
            }
            mods.sort_by_key(|m| (loader.priority(&m.name), m.name.to_lowercase()));
        }
        Place::Server(folder) => {
            if !folder.is_dir() {
                return Err(format!("{} is not there", folder.display()));
            }
            let config = Server::open(folder);
            resources(folder, &mut mods, &config, 0);
            let order: BTreeMap<String, usize> = config.lines().into_iter().map(|l| (l.1.to_lowercase(), l.0)).collect();
            mods.sort_by_key(|m| (order.get(&m.name.to_lowercase()).copied().unwrap_or(usize::MAX), m.name.to_lowercase()));
        }
    }
    if matches!(place, Place::Game(_)) {
        let mut owners: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, m) in mods.iter().enumerate().filter(|m| m.1.on) {
            for f in &m.files {
                let name = f.rsplit('/').next().unwrap_or(f).to_lowercase();
                if !merges(&name) {
                    owners.entry(name).or_default().push(i);
                }
            }
        }
        for (file, mut of) in owners {
            of.dedup();
            let Some(last) = of.last().copied().filter(|_| of.len() > 1) else { continue };
            let winner = mods[last].name.clone();
            of.iter().for_each(|i| mods[*i].shared.push(format!("{file}: {winner} wins")));
        }
    }
    Ok(mods)
}

pub fn set_on(place: &Place, name: &str, on: bool) -> Result<(), String> {
    match place {
        Place::Game(game) => {
            let mut loader = Loader::open(game);
            loader.set("IgnoreMods", name, (!on).then(|| name.to_owned()));
            if on && loader.priority(name) == 0 {
                loader.set("Priority", name, Some(format!("{name}=50")));
            }
            loader.save()?;
            for file in own_scripts(game, name).iter().filter(|f| f.to_lowercase().ends_with(".lua")) {
                let path = game.join("moonloader").join(file);
                let off = PathBuf::from(format!("{}{OFF}", path.display()));
                let (from, to) = if on { (off, path) } else { (path, off) };
                if from.is_file() && !to.exists() {
                    std::fs::rename(from, to).map_err(say)?;
                }
            }
            Ok(())
        }
        Place::Server(folder) => {
            let mut config = Server::open(folder);
            config.set(name, on)?;
            config.save()
        }
    }
}

/// Puts a mod one place earlier or later.
pub fn shift(place: &Place, name: &str, later: bool) -> Result<(), String> {
    let mods = list(place)?;
    let at = mods.iter().position(|m| m.name == name).ok_or("The mod is gone")?;
    let Some(other) = (if later { at.checked_add(1) } else { at.checked_sub(1) }).filter(|o| *o < mods.len()) else { return Ok(()) };
    match place {
        Place::Game(game) => {
            let mut names: Vec<&str> = mods.iter().map(|m| m.name.as_str()).collect();
            names.swap(at, other);
            if names.len() > 99 {
                return Err("The loader knows 100 places at most. Remove mods, or set the order in modloader.ini".into());
            }
            let mut loader = Loader::open(game);
            let off: Vec<&str> = mods.iter().filter(|m| loader.priority(&m.name) == 0).map(|m| m.name.as_str()).collect();
            // Around 50, where the loader puts what has no line
            let first = 50 - names.len() as i64 / 2;
            for (i, name) in names.iter().enumerate().filter(|n| !off.contains(n.1)) {
                loader.set("Priority", name, Some(format!("{name}={}", first + i as i64)));
            }
            loader.save()
        }
        Place::Server(folder) => {
            let mut config = Server::open(folder);
            let (Some(a), Some(b)) = (config.find(name), config.find(&mods[other].name)) else {
                return Err("Only resources that stand in mtaserver.conf have an order. Switch both on first".into());
            };
            config.text.lines.swap(a, b);
            config.save()
        }
    }
}

// ---------------------------------------------------------------- putting in and out

/// A path that stays inside of its folder
fn clean(path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    let good = !path.is_empty() && !path.contains([':', '\0']) && Path::new(&path).components().all(|c| matches!(c, Component::Normal(_)));
    good.then_some(path)
}

/// The files of a mod from a folder, a ZIP or single files
pub fn read(paths: &[PathBuf]) -> Result<Files, String> {
    const MOST: u64 = 2 << 30;
    let (mut out, mut size): (Files, u64) = (Vec::new(), 0);
    let mut put = |name: &str, data: Vec<u8>| {
        size += data.len() as u64;
        if size > MOST {
            return Err("The mod is larger than 2 GB".to_owned());
        }
        out.push((clean(name).ok_or_else(|| format!("\"{name}\" points outside of the mod. It was not opened"))?, data));
        Ok(())
    };
    for path in paths {
        if path.is_dir() {
            for f in below(path) {
                put(&f, std::fs::read(path.join(&f)).map_err(say)?)?;
            }
        } else if kit::has_extension(path, "zip") {
            let archive = Archive::open(path).map_err(say)?;
            for e in archive.entries.iter().filter(|e| !e.name.ends_with(['/', '\\']) && !e.name.starts_with("__MACOSX")) {
                put(&e.name, archive.extract(e).map_err(say)?)?;
            }
        } else {
            put(&kit::file_name(path), std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?)?;
        }
    }
    // One folder around everything is only a wrapping.
    const OWN: [&str; 9] = ["moonloader", "modloader", "cleo", "data", "models", "audio", "anim", "text", "mta"];
    while let Some(first) = out.first().and_then(|f| f.0.split_once('/')).map(|f| f.0.to_owned()) {
        let around = format!("{first}/");
        if OWN.contains(&first.to_lowercase().as_str()) && !first.eq_ignore_ascii_case("modloader") || first.to_lowercase().ends_with(".img") || !out.iter().all(|f| f.0.starts_with(&around)) {
            break;
        }
        out.iter_mut().for_each(|f| f.0 = f.0[around.len()..].to_owned());
    }
    if out.is_empty() {
        return Err("The mod has no files".into());
    }
    Ok(out)
}

/// What is wrong with a mod, and what to know about it
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Checked {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

pub fn check(files: &Files, server: bool) -> Checked {
    let mut out = Checked::default();
    let ends = |f: &str, e: &[&str]| e.iter().any(|e| f.to_lowercase().ends_with(e));
    for (name, data) in files {
        let short = name.rsplit('/').next().unwrap_or(name);
        if ends(name, &[".dff"]) {
            if let Err(e) = Dff::read(data) {
                out.errors.push(format!("{name}: {e}"));
            }
        } else if ends(name, &[".txd"]) {
            if let Err(e) = Txd::read(data) {
                out.errors.push(format!("{name}: {e}"));
            }
        } else if ends(name, &[".exe", ".dll", ".asi", ".bat", ".cmd", ".ps1", ".scr", ".com", ".vbs", ".luac"]) {
            out.warnings.push(format!("{name} is a program that runs on your computer. It cannot be checked here"));
        } else if ends(name, &[".cs", ".lua"]) && !server {
            out.warnings.push(format!("{name} is a script that runs in the game"));
        }
        if !server && ends(name, &[".dff", ".txd", ".col", ".ifp"]) && !img::valid_name(short) {
            out.errors.push(format!("{name}: a name in the archives has 23 letters at most and no spaces"));
        }
    }
    if server {
        match files.iter().find(|f| f.0.eq_ignore_ascii_case("meta.xml")) {
            None => out.errors.push("meta.xml is missing, so this is no resource".into()),
            Some((_, data)) => {
                let text = Text::read(data);
                for line in &text.lines {
                    let line = line.trim().to_owned();
                    if ["<script ", "<file ", "<map ", "<config ", "<html "].iter().any(|t| line.to_lowercase().starts_with(t)) && let Some(r) = attribute(&line, "src") {
                        let wanted = line[r].replace('\\', "/");
                        if !wanted.contains('*') && !files.iter().any(|f| f.0 == wanted) {
                            out.errors.push(format!("{wanted} is named in meta.xml, but it is not there"));
                        }
                    }
                }
            }
        }
    } else if files.iter().all(|f| ends(&f.0, &[".txt", ".md", ".png", ".jpg", ".jpeg", ".url", ".html"])) {
        out.errors.push("The mod has only texts and pictures".into());
    }
    out
}

fn write_all(folder: &Path, files: &[(String, &[u8])]) -> Result<(), String> {
    for (name, data) in files {
        let path = folder.join(name);
        std::fs::create_dir_all(path.parent().unwrap_or(folder)).map_err(say)?;
        std::fs::write(&path, data).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// Puts a mod in. A mod of the same name goes to the removed ones first. Gives the folder.
pub fn install(place: &Place, name: &str, files: &Files) -> Result<PathBuf, String> {
    let server = matches!(place, Place::Server(_));
    if !valid_name(name) || server && !torqsmith_formats::gtasa::mta::valid_name(name) {
        return Err("Choose another name: letters, digits, - and _".into());
    }
    if let Some(e) = check(files, server).errors.first() {
        return Err(e.clone());
    }
    let home = match place { Place::Game(game) => game.join("modloader"), Place::Server(folder) => folder.clone() };
    // The whole mod is written beside its place first, so that nothing is there by halves.
    let temporary = home.join(format!(".torqsmith-{}", crate::view::next_id()));
    let (lua, own): (Vec<_>, Vec<_>) = files.iter().partition(|f| !server && f.0.to_lowercase().starts_with("moonloader/"));
    let own: Vec<(String, &[u8])> = own.iter().map(|f| (f.0.clone(), f.1.as_slice())).collect();
    let lua: Vec<(String, &[u8])> = lua.iter().map(|f| (f.0["moonloader/".len()..].to_owned(), f.1.as_slice())).filter(|f| !f.0.eq_ignore_ascii_case("torqsmith-mods.json")).collect();
    std::fs::create_dir_all(&temporary).map_err(say)?;
    let written = write_all(&temporary, &own);
    let done = written.and_then(|()| {
        let old = list(place)?.into_iter().find(|m| m.name.eq_ignore_ascii_case(name));
        if let Some(old) = old {
            remove(place, &old)?;
        }
        if let Place::Game(game) = place && !lua.is_empty() {
            let taken = lua.iter().find(|f| game.join("moonloader").join(&f.0).exists());
            if let Some(f) = taken {
                return Err(format!("The script {} is in the game already and belongs to no mod of this list. Remove it first", f.0));
            }
            write_all(&game.join("moonloader"), &lua)?;
            note_scripts(game, name, Some(lua.iter().map(|f| f.0.clone()).collect()))?;
        }
        let target = home.join(name);
        std::fs::rename(&temporary, &target).map_err(say)?;
        Ok(target)
    });
    if done.is_err() {
        let _ = std::fs::remove_dir_all(&temporary);
    }
    done
}

/// Where removed mods are kept
pub fn removed() -> PathBuf {
    super::work().join("Removed mods")
}

fn carry(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to.parent().unwrap_or(to)).map_err(say)?;
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    // Another drive: copied, and taken away only when all is there
    if from.is_file() {
        std::fs::copy(from, to).map_err(say)?;
        return std::fs::remove_file(from).map_err(say);
    }
    for f in below(from) {
        let target = to.join(&f);
        std::fs::create_dir_all(target.parent().unwrap_or(to)).map_err(say)?;
        std::fs::copy(from.join(&f), target).map_err(say)?;
    }
    std::fs::remove_dir_all(from).map_err(say)
}

/// Takes a mod out. It is moved to the folder of removed mods, not deleted.
pub fn remove(place: &Place, old: &Mod) -> Result<PathBuf, String> {
    let free = (0..).map(|n| if n == 0 { format!("{}_{}", store::now(), old.name) } else { format!("{}-{n}_{}", store::now(), old.name) }).map(|n| removed().join(n)).find(|p| !p.exists()).expect("endless");
    let inside = if old.folder.is_file() { free.join(kit::file_name(&old.folder)) } else { free.clone() };
    carry(&old.folder, &inside)?;
    match place {
        Place::Game(game) => {
            let own = own_scripts(game, &old.name);
            for file in &own {
                for end in ["", OFF] {
                    let path = game.join("moonloader").join(format!("{file}{end}"));
                    if path.is_file() {
                        carry(&path, &free.join("moonloader").join(file))?;
                    }
                }
                // Folders of the mod that are empty now
                let mut up = Path::new(file).parent();
                while let Some(p) = up.filter(|p| !p.as_os_str().is_empty()) {
                    let _ = std::fs::remove_dir(game.join("moonloader").join(p));
                    up = p.parent();
                }
            }
            if !own.is_empty() {
                note_scripts(game, &old.name, None)?;
            }
            let mut loader = Loader::open(game);
            if loader.find("IgnoreMods", &old.name).is_some() || loader.find("Priority", &old.name).is_some() {
                loader.set("IgnoreMods", &old.name, None);
                loader.set("Priority", &old.name, None);
                loader.save()?;
            }
        }
        Place::Server(folder) => {
            let mut config = Server::open(folder);
            if let Some(i) = config.find(&old.name) {
                config.text.lines.remove(i);
                config.save()?;
            }
        }
    }
    Ok(free)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let f = std::env::temp_dir().join(format!("torqsmith-samods-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&f);
        std::fs::create_dir_all(&f).unwrap();
        f
    }

    #[test]
    fn mods_of_the_game_go_in_and_out() {
        let game = folder("game");
        std::fs::create_dir_all(game.join("modloader")).unwrap();
        let ini = "; mine\r\n[Folder.Config]\r\nProfile = Fast ; which\r\n\r\n[Profiles.Fast.Priority]\r\n;MyMod=50\r\n\r\n[Profiles.Fast.IgnoreMods]\r\n_ignore\r\n";
        std::fs::write(game.join("modloader/modloader.ini"), ini).unwrap();
        let place = Place::Game(game.clone());
        let car = crate::studio::sa::sample(&folder("car"));
        let dff = std::fs::read(&car).unwrap();
        let files: Files = vec![("infernus.dff".into(), dff.clone()), ("moonloader/a.lua".into(), b"x".to_vec()), ("moonloader/a/1.wav".into(), b"y".to_vec())];
        assert_eq!(check(&files, false).errors, Vec::<String>::new());
        install(&place, "First", &files).unwrap();
        install(&place, "Second", &vec![("sub/INFERNUS.dff".into(), dff)]).unwrap();
        assert!(game.join("moonloader/a/1.wav").is_file() && !game.join("modloader/First/moonloader").exists());
        let names = || list(&place).unwrap().into_iter().map(|m| (m.name, m.on)).collect::<Vec<_>>();
        assert_eq!(names(), [("First".into(), true), ("Second".into(), true)]);
        assert_eq!(list(&place).unwrap()[0].shared, ["infernus.dff: Second wins"]);
        shift(&place, "First", true).unwrap();
        assert_eq!(names()[1].0, "First");
        set_on(&place, "First", false).unwrap();
        let text = std::fs::read_to_string(game.join("modloader/modloader.ini")).unwrap();
        assert!(text.starts_with("; mine\r\n") && text.contains("_ignore\r\nFirst") && text.contains("[Profiles.Fast.Priority]\r\n;MyMod=50\r\nSecond=49\r\nFirst=50"), "{text}");
        assert!(game.join("moonloader/a.lua.off").is_file() && !names()[1].1 && list(&place).unwrap()[1].shared.is_empty());
        set_on(&place, "First", true).unwrap();
        assert!(names()[1].1 && game.join("moonloader/a.lua").is_file());
        let first = list(&place).unwrap().remove(1);
        let kept = remove(&place, &first).unwrap();
        assert!(kept.join("infernus.dff").is_file() && kept.join("moonloader/a/1.wav").is_file() && !game.join("moonloader/a").exists());
        assert!(names() == [("Second".into(), true)] && !std::fs::read_to_string(game.join("modloader/modloader.ini")).unwrap().contains("First"));
        std::fs::remove_dir_all(kept).unwrap();
        std::fs::remove_dir_all(game).unwrap();
    }

    #[test]
    fn resources_of_a_server_are_switched() {
        let home = folder("server");
        let res = home.join("resources");
        std::fs::create_dir_all(res.join("[mine]/old")).unwrap();
        std::fs::write(res.join("[mine]/old/meta.xml"), "<meta />").unwrap();
        std::fs::write(home.join("mtaserver.conf"), "<config>\n    <!-- <resource src=\"no\" startup=\"1\" /> -->\n    <resource src=\"old\" startup=\"1\" protected=\"0\" />\n</config>\n").unwrap();
        let place = Place::Server(res.clone());
        let files: Files = vec![("meta.xml".into(), b"<meta>\n<script src=\"a.lua\" type=\"client\" />\n</meta>".to_vec())];
        assert!(install(&place, "new", &files).unwrap_err().contains("a.lua"));
        let files: Files = files.into_iter().chain([("a.lua".into(), Vec::new())]).collect();
        install(&place, "new", &files).unwrap();
        assert!(res.read_dir().unwrap().count() == 2, "nothing is left behind");
        let state = || list(&place).unwrap().into_iter().map(|m| (m.name, m.on)).collect::<Vec<_>>();
        assert_eq!(state(), [("old".into(), true), ("new".into(), false)]);
        set_on(&place, "new", true).unwrap();
        set_on(&place, "old", false).unwrap();
        shift(&place, "new", false).unwrap();
        assert_eq!(state(), [("new".into(), true), ("old".into(), false)]);
        let new = list(&place).unwrap().remove(0);
        let kept = remove(&place, &new).unwrap();
        assert!(kept.join("a.lua").is_file() && !std::fs::read_to_string(home.join("mtaserver.conf")).unwrap().contains("\"new\""));
        std::fs::remove_dir_all(kept).unwrap();
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn bad_mods_stay_out() {
        assert!(clean("../x").is_none() && clean("/x").is_none() && clean("C:\\x").is_none() && clean("a\\b") == Some("a/b".into()));
        let c = check(&vec![("a very long name for a model.dff".into(), vec![1]), ("x.asi".into(), Vec::new())], false);
        assert!(c.errors.len() == 2 && c.warnings.len() == 1);
        assert!(check(&vec![("read me.txt".into(), Vec::new())], false).errors.len() == 1);
        assert!(!valid_name("../a") && !valid_name(".data") && valid_name("My Mod 1.2"));
        let f = folder("wrapped");
        std::fs::create_dir_all(f.join("pack/modloader/Car")).unwrap();
        std::fs::write(f.join("pack/modloader/Car/car.dff"), "x").unwrap();
        assert_eq!(read(std::slice::from_ref(&f)).unwrap()[0].0, "car.dff");
        std::fs::remove_dir_all(f).unwrap();
    }
}
