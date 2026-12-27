//! Starts the GTA VI engine, and knows the folders it works with.

use crate::{kit::Job, store};
use eframe::egui;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

pub const EXECUTABLE: &str = "game_scarlett_master.exe";
/// What the game loads changed archives with. It belongs to Vice City Studio and only runs on Windows.
pub const LOADER: &str = "vicerpf_mods.dll";

/// Folders and choices of the GTA VI pages
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Gta {
    pub game: String,
    /// Where the program that starts the game looks for mods
    pub mods: String,
    /// The mods being made
    pub projects: String,
    pub work: String,
    /// The mod the editors save into
    pub edit_mod: String,
}

impl Default for Gta {
    fn default() -> Self {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let text = |p: PathBuf| p.to_string_lossy().into_owned();
        Self {
            game: String::new(),
            mods: String::new(),
            projects: text(home.join("Documents/Torqsmith/GTA VI Mods")),
            work: text(folder().join("work")),
            edit_mod: "my-mod".into(),
        }
    }
}

static NOW: Mutex<Option<Gta>> = Mutex::new(None);

/// Data of the GTA VI pages
pub fn folder() -> PathBuf {
    store::folder().join("GTA VI")
}

impl Gta {
    pub fn now() -> Self {
        let mut now = NOW.lock().unwrap();
        let read = || std::fs::read_to_string(folder().join("settings.json")).ok().and_then(|t| serde_json::from_str(&t).ok());
        now.get_or_insert_with(|| read().unwrap_or_default()).clone()
    }

    pub fn change(edit: impl FnOnce(&mut Self)) -> Result<(), String> {
        let mut new = Self::now();
        edit(&mut new);
        *NOW.lock().unwrap() = Some(new.clone());
        if cfg!(test) {
            return Ok(());
        }
        let text = serde_json::to_string_pretty(&new).map_err(|e| e.to_string())?;
        let write = || {
            std::fs::create_dir_all(folder())?;
            let temporary = folder().join("settings.tmp");
            std::fs::write(&temporary, text)?;
            std::fs::rename(temporary, folder().join("settings.json"))
        };
        write().map_err(|e| format!("The GTA VI settings could not be saved: {e}"))
    }

    pub fn exe(&self) -> PathBuf {
        Path::new(&self.game).join(EXECUTABLE)
    }

    /// Why the game cannot be read, or nothing
    pub fn problem(&self) -> Option<String> {
        if self.game.is_empty() {
            return Some("Choose the folder of the game".into());
        }
        let folder = Path::new(&self.game);
        if !folder.is_dir() {
            return Some(format!("{} is not there. Is the drive connected?", self.game));
        }
        let missing = [EXECUTABLE, "packs.rpf"].into_iter().find(|n| !folder.join(n).is_file());
        missing.map(|n| format!("{n} is missing in this folder"))
    }

    /// Why nothing can be installed, or nothing
    pub fn mods_problem(&self) -> Option<String> {
        if self.mods.is_empty() {
            return Some("Choose the mods folder in the GTA VI Game Setup first".into());
        }
        (!Path::new(&self.mods).is_dir()).then(|| format!("The mods folder {} is not there", self.mods))
    }

    pub fn loader_installed(&self) -> bool {
        !self.mods.is_empty() && Path::new(&self.mods).join(LOADER).is_file()
    }

    pub fn work(&self) -> PathBuf {
        PathBuf::from(&self.work)
    }

    pub fn mod_folder(&self, name: &str) -> PathBuf {
        Path::new(&self.projects).join(name)
    }

    /// An entry such as `levels.rpf/a/b.zft` as the archive tool wants it
    pub fn full(&self, entry: &str) -> String {
        format!("{}/{entry}", self.game.trim_end_matches('/'))
    }
}

pub fn names_file() -> PathBuf {
    folder().join("names.txt")
}

/// Unpacks the list of file names that comes with the app, once.
fn unpack_names() -> Result<(), String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let file = names_file();
    if file.is_file() {
        return Ok(());
    }
    let write = || {
        std::fs::create_dir_all(folder())?;
        let temporary = file.with_extension("tmp");
        std::fs::write(&temporary, torqsmith_gta6::names())?;
        std::fs::rename(temporary, &file)
    };
    write().map_err(|e: std::io::Error| format!("The list of file names could not be written: {e}"))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Engine {
    Core,
    Archives,
}

#[derive(Debug, Clone, Default)]
pub struct Output {
    pub ok: bool,
    pub out: String,
    pub err: String,
}

impl Output {
    /// Everything that was said, for a message
    pub fn all(&self) -> String {
        let text = format!("{}\n{}", self.out.trim(), self.err.trim());
        text.trim().to_owned()
    }

    /// One JSON object for each line that is one
    pub fn lines(&self) -> Vec<Value> {
        self.out.lines().filter(|l| l.starts_with('{')).filter_map(|l| serde_json::from_str(l).ok()).collect()
    }
}

/// Runs the engine, tells how far it is, and can be stopped.
#[derive(Clone, Default)]
pub struct Runner {
    said: Arc<Mutex<String>>,
    log: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
}

/// Words for a step of the engine
fn progress_text(line: &str) -> Option<String> {
    let value: Value = serde_json::from_str(line).ok()?;
    let p = value.get("progress")?;
    let phase = p["phase"].as_str().unwrap_or("Working");
    let (done, total) = (p["done"].as_u64().unwrap_or(0), p["total"].as_u64().unwrap_or(0));
    Some(if total > 0 { format!("{phase} ({}%)", done.min(total) * 100 / total) } else { phase.into() })
}

impl Runner {
    pub fn say(&self, text: impl Into<String>) {
        *self.said.lock().unwrap() = text.into();
    }

    pub fn note(&self, line: impl Into<String>) {
        self.log.lock().unwrap().push(line.into());
    }

    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Starts the engine and waits for it. An error only when it could not run or was stopped.
    pub fn run(&self, engine: Engine, arguments: &[String]) -> Result<Output, String> {
        unpack_names()?;
        let program = std::env::var_os("TORQSMITH_ENGINE").map(PathBuf::from);
        let program = program.map_or_else(|| std::env::current_exe().map_err(|e| e.to_string()), Ok)?;
        let mut command = Command::new(program);
        command.arg(if engine == Engine::Core { "--gta6-core" } else { "--gta6-archives" });
        command.args(arguments).env("VICERPF_NAMES", names_file()).env("XDG_DATA_HOME", folder());
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|e| format!("The GTA VI engine could not be started: {e}"))?;
        let (mut out, err) = (child.stdout.take().expect("piped"), child.stderr.take().expect("piped"));
        let reader = std::thread::spawn(move || {
            let mut data = Vec::new();
            let _ = out.read_to_end(&mut data);
            String::from_utf8_lossy(&data).into_owned()
        });
        let this = self.clone();
        let errors = std::thread::spawn(move || {
            let mut text = String::new();
            let mut lines = BufReader::new(err);
            let mut line = Vec::new();
            while lines.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
                let one = String::from_utf8_lossy(&line).trim_end().to_owned();
                line.clear();
                match progress_text(&one) {
                    Some(said) => this.say(said),
                    None => {
                        this.note(one.clone());
                        text += &one;
                        text.push('\n');
                    }
                }
            }
            text
        });
        let status = loop {
            if self.stopped() {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Stopped".into());
            }
            match child.try_wait().map_err(|e| e.to_string())? {
                Some(status) => break status,
                None => std::thread::sleep(std::time::Duration::from_millis(25)),
            }
        };
        let out = reader.join().unwrap_or_default();
        Ok(Output { ok: status.success(), out, err: errors.join().unwrap_or_default() })
    }

    /// One answer of the backend
    pub fn core(&self, arguments: &[&str]) -> Result<Value, String> {
        let output = self.run(Engine::Core, &owned(arguments))?;
        let value: Option<Value> = serde_json::from_str(output.out.trim()).ok();
        if let Some(error) = value.as_ref().and_then(|v| v["error"].as_str()) {
            return Err(error.into());
        }
        value.filter(|_| output.ok).ok_or_else(|| {
            let said = output.all();
            if said.is_empty() { "The GTA VI engine stopped without an answer".into() } else { last_lines(&said) }
        })
    }

    /// The archive tool with the game's program, which the keys are read from
    pub fn archives(&self, arguments: &[&str]) -> Result<Output, String> {
        let exe = Gta::now().exe().to_string_lossy().into_owned();
        let mut all = vec!["--exe".to_owned(), exe];
        all.extend(owned(arguments));
        self.run(Engine::Archives, &all)
    }
}

fn owned(arguments: &[&str]) -> Vec<String> {
    arguments.iter().map(|a| (*a).to_owned()).collect()
}

/// The end of a long message
pub fn last_lines(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(12)..].join("\n")
}

/// Work with the engine on another thread
pub struct Task<T> {
    job: Job<Result<T, String>>,
    runner: Runner,
}

impl<T: Send + 'static> Task<T> {
    pub fn start(ctx: &egui::Context, said: &str, work: impl FnOnce(&Runner) -> Result<T, String> + Send + 'static) -> Self {
        let runner = Runner::default();
        runner.say(said);
        let inner = runner.clone();
        Self { job: Job::start(ctx, move || work(&inner)), runner }
    }

    pub fn poll(&self) -> Option<Result<T, String>> {
        self.job.poll().map(|r| r.and_then(|r| r))
    }

    pub fn said(&self) -> String {
        self.runner.said.lock().unwrap().clone()
    }

    /// Lines of the engine since the last call
    pub fn news(&self) -> Vec<String> {
        std::mem::take(&mut *self.runner.log.lock().unwrap())
    }

    pub fn stop(&self) {
        self.runner.stop.store(true, Ordering::Relaxed);
    }
}

/// The result of a task that has ended, which is then gone. Asks for another frame while it runs.
pub fn finished<T: Send + 'static>(ctx: &egui::Context, task: &mut Option<Task<T>>) -> Option<Result<T, String>> {
    let result = task.as_ref()?.poll();
    match result {
        Some(_) => *task = None,
        None => ctx.request_repaint_after(std::time::Duration::from_millis(120)),
    }
    result.filter(|r| !matches!(r, Err(e) if e == "Stopped"))
}

// ---------------------------------------------------------------- converting

/// The largest glTF file in a folder
pub fn find_model(folder: &Path) -> Option<PathBuf> {
    let mut best: Option<(u64, PathBuf)> = None;
    for file in files_in(folder) {
        let wanted = file.extension().is_some_and(|e| e.eq_ignore_ascii_case("glb") || e.eq_ignore_ascii_case("gltf"));
        let size = file.metadata().map_or(0, |m| m.len());
        if wanted && best.as_ref().is_none_or(|b| size > b.0) {
            best = Some((size, file));
        }
    }
    best.map(|b| b.1)
}

/// All files below a folder. Links are not followed.
pub fn files_in(folder: &Path) -> Vec<PathBuf> {
    let (mut open, mut found) = (vec![folder.to_owned()], Vec::new());
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => open.push(entry.path()),
                Ok(kind) if kind.is_file() => found.push(entry.path()),
                _ => {}
            }
        }
    }
    found.sort();
    found
}

/// A folder of the work folder for one entry
pub fn convert_folder(entry: &str) -> PathBuf {
    let safe: String = entry.chars().map(|c| if c.is_alphanumeric() || "._-+".contains(c) { c } else { '_' }).collect();
    let start = safe.char_indices().rev().nth(119).map_or(0, |c| c.0);
    Gta::now().work().join("convert").join(&safe[start..])
}

fn time(path: &Path) -> Option<std::time::SystemTime> {
    path.metadata().and_then(|m| m.modified()).ok()
}

/// Whether a file made from an entry is newer than its archive
pub fn fresh(made: &Path, entry: &str) -> bool {
    let end = entry.to_lowercase().find(".rpf").map_or(entry.len(), |i| i + 4);
    let archive = Path::new(&Gta::now().game).join(&entry[..end]);
    match (time(made), time(&archive)) {
        (Some(made), Some(archive)) => made > archive,
        _ => false,
    }
}

/// A model of the game as glTF. Made once, until the game changes.
pub fn model(runner: &Runner, entry: &str) -> Result<PathBuf, String> {
    let folder = convert_folder(entry);
    if let Some(have) = find_model(&folder).filter(|m| fresh(m, entry)) {
        return Ok(have);
    }
    runner.say(format!("Converting {}", super::last_name(entry)));
    let said = runner.archives(&["convert", &Gta::now().full(entry), "-o", &folder.to_string_lossy()])?;
    find_model(&folder).ok_or_else(|| format!("The model could not be converted.\n\n{}", last_lines(&said.all())))
}
