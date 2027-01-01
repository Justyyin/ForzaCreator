//! Settings, recent files, favourites and guide progress, kept between starts.

use crate::data::{GAMES, Page};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

const MAX_RECENT: usize = 12;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Recent {
    pub path: PathBuf,
    pub page: Page,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub accent: String,
    /// How much of the desktop shines through the window, 0 to 1
    pub transparency: f32,
    /// "Expanded", "Compact" or "Top"
    pub navigation: String,
    /// Sections of the menu that are folded
    pub folded: Vec<String>,
    /// "Compact", "Full" or "Hidden"
    pub status_display: String,
    pub advanced: bool,
    /// How a clicked part is marked: "outline", "fill" or "both"
    pub highlight: String,
    pub game_paths: BTreeMap<String, String>,
    pub default_game: String,
    /// Folder with the exact shapes for the Livery page
    pub livery_shapes: String,
    /// Folder with pictures of the cars, instead of the ones of the game
    pub thumbnails: String,
    /// Folder CacheThumbnails with the photos of the garage
    pub garage_photos: String,
    /// Write Update.md and Error.md next to every mod
    pub mod_notes: bool,
    /// Obsidian vault for notes; empty for none
    pub vault: String,
    /// Write down saved files in the vault
    pub vault_log: bool,
    /// Programs of the assistants that were chosen by hand
    pub assistants: BTreeMap<String, String>,
    /// Programs of other makers that were chosen by hand
    pub tools: BTreeMap<String, String>,
    /// Ask GitHub once a day for a new version
    pub check_updates: bool,
    /// Read files again when another program has saved them
    pub live: bool,
    /// Seconds between two copies of unsaved work; 0 switches that off
    pub autosave: u32,
    /// Seconds since 1970
    pub update_checked: u64,
    pub skipped_version: String,
    pub recent: Vec<Recent>,
    pub favourites: Vec<Page>,
    pub welcome_hidden_for: String,
    /// Raised when the look changes so much that old theme settings no longer fit
    #[serde(default)]
    pub look: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "Dark".into(),
            accent: "Grey".into(),
            // Only the Mac blurs what lies behind; without that, text gets hard to read sooner.
            transparency: if cfg!(target_os = "macos") { 0.35 } else { 0.05 },
            navigation: "Expanded".into(),
            folded: crate::data::FOLDED.iter().map(|s| (*s).to_owned()).collect(),
            status_display: "Compact".into(),
            advanced: false,
            highlight: "outline".into(),
            game_paths: BTreeMap::new(),
            default_game: String::new(),
            livery_shapes: String::new(),
            thumbnails: String::new(),
            garage_photos: String::new(),
            mod_notes: true,
            vault: String::new(),
            vault_log: true,
            assistants: BTreeMap::new(),
            tools: BTreeMap::new(),
            check_updates: true,
            live: true,
            autosave: 60,
            update_checked: 0,
            skipped_version: String::new(),
            recent: Vec::new(),
            favourites: Vec::new(),
            welcome_hidden_for: String::new(),
            look: 1,
        }
    }
}

/// Folder for settings and backups. TORQSMITH_DATA_DIR replaces it, for tests.
pub fn folder() -> PathBuf {
    folder_of("Torqsmith")
}

/// Takes over settings and backups from versions before 0.8, when the app had another name.
pub fn take_over() {
    if std::env::var_os("TORQSMITH_DATA_DIR").is_none() {
        move_folder(&folder_of("ForzaCreator"), &folder());
    }
}

fn move_folder(old: &Path, new: &Path) {
    if old.is_dir() && !new.exists() {
        let _ = std::fs::rename(old, new);
    }
}

fn folder_of(name: &str) -> PathBuf {
    if let Some(path) = std::env::var_os("TORQSMITH_DATA_DIR") {
        return path.into();
    }
    crate::system::settings().join(name)
}

pub fn file() -> PathBuf {
    folder().join("settings.json")
}

/// List of the materials, shaders and textures of a game
pub fn list_file(game: &str) -> PathBuf {
    folder().join("Assets").join(format!("{game}.txt"))
}

impl Settings {
    /// Unreadable settings start fresh; the old file is kept under another name.
    pub fn load() -> Self {
        let Ok(text) = std::fs::read_to_string(file()) else {
            return Self::default();
        };
        let mut settings: Self = serde_json::from_str(&text).unwrap_or_else(|_| {
            let _ = std::fs::rename(file(), file().with_extension("broken.json"));
            Self::default()
        });
        // The app became dark; a light theme can be chosen again afterwards.
        if settings.look < 1 {
            settings.theme = "Dark".into();
            settings.look = 1;
        }
        settings
    }

    pub fn save(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(folder())?;
        let temporary = file().with_extension("tmp");
        std::fs::write(&temporary, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(temporary, file())
    }

    pub fn add_recent(&mut self, path: &Path, page: Page) {
        self.recent.retain(|r| r.path != path);
        self.recent.insert(0, Recent { path: path.to_owned(), page });
        self.recent.truncate(MAX_RECENT);
    }

    pub fn toggle_favourite(&mut self, page: Page) {
        match self.favourites.iter().position(|p| *p == page) {
            Some(i) => {
                self.favourites.remove(i);
            }
            None => self.favourites.push(page),
        }
    }

    /// Where pictures of the cars are, and whether the user chose that folder
    pub fn thumbnail_folder(&self) -> Option<(PathBuf, bool)> {
        if !self.thumbnails.is_empty() {
            return Some((PathBuf::from(&self.thumbnails), true));
        }
        self.connected_game().map(|g| (g.1, false))
    }

    /// Id and folder of the first game that is set up, newest first.
    pub fn connected_game(&self) -> Option<(&'static str, PathBuf)> {
        ["FH6", "FH5", "FH4"].into_iter().find_map(|id| {
            let path = self.game_paths.get(id).filter(|p| !p.is_empty())?;
            Some((id, check_game(id, Path::new(path)).ok()?))
        })
    }
}

/// The game folder itself, or the only subfolder that is one.
pub fn check_game(id: &str, path: &Path) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() {
        return Err("Not configured".into());
    }
    if !path.is_dir() {
        return Err("Folder does not exist".into());
    }
    let signature = GAMES.iter().find(|g| g.0 == id).map_or(&[][..], |g| g.2);
    let valid = |folder: &Path| {
        std::fs::read_dir(folder).is_ok_and(|entries| {
            entries.flatten().any(|e| {
                let name = e.file_name().to_string_lossy().to_lowercase();
                signature.contains(&name.as_str())
            })
        })
    };
    if valid(path) {
        return Ok(path.to_owned());
    }
    let mut inside: Vec<PathBuf> = std::fs::read_dir(path)
        .map(|entries| entries.flatten().map(|e| e.path()).filter(|p| p.is_dir() && valid(p)).collect())
        .unwrap_or_default();
    match inside.len() {
        1 => Ok(inside.remove(0)),
        _ => Err("Game files not found in this folder".into()),
    }
}

/// Steam, with all of its libraries
fn steam() -> Vec<PathBuf> {
    let home = crate::system::home();
    let mut roots: Vec<PathBuf> = [".local/share/Steam", ".steam/steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam", "Library/Application Support/Steam"]
        .iter()
        .map(|p| home.join(p))
        .chain(cfg!(windows).then(|| PathBuf::from(r"C:\Program Files (x86)\Steam")))
        .collect();
    // Further Steam libraries, for example on other drives
    for root in roots.clone() {
        let text = std::fs::read_to_string(root.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
        roots.extend(text.lines().filter_map(|l| {
            let mut parts = l.split('"').skip(1).step_by(2);
            (parts.next()? == "path").then(|| parts.next().map(|p| PathBuf::from(p.replace(r"\\", r"\")))).flatten()
        }));
    }
    roots
}

/// Places where a game with one of these folder names can be: Steam, Heroic, Epic, the Xbox app and other launchers.
pub fn places(names: &[&str]) -> Vec<PathBuf> {
    let home = crate::system::home();
    let mut out: Vec<PathBuf> = steam().into_iter().map(|r| r.join("steamapps/common")).chain([home.join("Games"), home.join("Games/Heroic"), home.join("XboxGames"), home.join("Library/Application Support"), home.clone()]).collect();
    if cfg!(windows) {
        out.extend(std::env::var_os("APPDATA").map(PathBuf::from));
        out.extend([r"C:\Program Files\Rockstar Games", r"C:\Program Files (x86)\Rockstar Games", r"C:\Program Files\Epic Games", r"C:\Program Files (x86)\GOG Galaxy\Games", r"C:\GOG Games"].map(PathBuf::from));
        out.extend(('C'..='Z').flat_map(|d| [format!(r"{d}:\Games"), format!(r"{d}:\XboxGames"), format!(r"{d}:\Epic Games"), format!(r"{d}:\Rockstar Games"), format!(r"{d}:\SteamLibrary\steamapps\common")].map(PathBuf::from)));
    }
    // The Xbox app keeps the files of a game one folder deeper.
    out.iter().flat_map(|f| names.iter().flat_map(move |n| [f.join(n), f.join(n).join("Content")])).collect()
}

/// Folders with settings of games: documents, application data, and the same inside of Steam's Windows layer
pub fn user_places() -> Vec<PathBuf> {
    let home = crate::system::home();
    let of = |h: &Path| ["Documents", "Documents/My Games", "AppData/Local", "AppData/Roaming"].map(|p| h.join(p));
    let mut out: Vec<PathBuf> = of(&home).to_vec();
    out.push(home.join("Library/Application Support"));
    for root in steam() {
        for e in std::fs::read_dir(root.join("steamapps/compatdata")).into_iter().flatten().flatten() {
            out.extend(of(&e.path().join("pfx/drive_c/users/steamuser")));
        }
    }
    out
}

/// Folders where Steam, Heroic or Wine usually keep the games.
pub fn detect_game(id: &str) -> Option<PathBuf> {
    let names: &[&str] = match id {
        "FH4" => &["ForzaHorizon4", "Forza Horizon 4"],
        "FH5" => &["ForzaHorizon5", "Forza Horizon 5"],
        "FH6" => &["ForzaHorizon6", "Forza Horizon 6"],
        "FM2023" => &["ForzaMotorsport", "Forza Motorsport"],
        _ => return None,
    };
    places(names).into_iter().find_map(|p| check_game(id, &p).ok())
}

/// Copy of a file before it is changed for the first time in a session.
pub fn backup(path: &Path) -> Result<(), String> {
    use std::{collections::HashSet, sync::Mutex};
    static DONE: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);
    let mut done = DONE.lock().map_err(|e| e.to_string())?;
    let done = done.get_or_insert_default();
    if done.contains(path) {
        return Ok(());
    }
    copy_to_backups(path).map_err(|e| format!("No backup could be made, so the file was not changed: {e}"))?;
    done.insert(path.to_owned());
    Ok(())
}

/// Seconds since 1970
pub fn now() -> u64 {
    std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs())
}

pub fn backups_folder() -> PathBuf {
    folder().join("Backups")
}

/// One copy in the backup folder
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Backup {
    /// Name in the backup folder
    pub file: String,
    /// Where it came from. Unknown for copies of version 0.4.0 and older
    pub path: Option<PathBuf>,
    /// Seconds since 1970
    pub time: u64,
    #[serde(default)]
    pub size: u64,
}

impl Backup {
    pub fn location(&self) -> PathBuf {
        backups_folder().join(&self.file)
    }
    /// Name of the original file
    pub fn name(&self) -> String {
        let own = || self.file.split_once('_').map_or(self.file.as_str(), |n| n.1).to_owned();
        self.path.as_ref().and_then(|p| p.file_name()).map_or_else(own, |n| n.to_string_lossy().into_owned())
    }
}

fn copy_to_backups(path: &Path) -> std::io::Result<()> {
    use std::io::Write;
    let folder = backups_folder();
    std::fs::create_dir_all(&folder)?;
    let time = now();
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    // Two files with the same name may be changed in the same second.
    let free = |n: u32| if n == 0 { format!("{time}_{name}") } else { format!("{time}-{n}_{name}") };
    let file = (0..).map(free).find(|f| !folder.join(f).exists()).expect("endless");
    let size = std::fs::copy(path, folder.join(&file))?;
    let entry = Backup { file, path: std::path::absolute(path).ok(), time, size };
    let mut list = std::fs::OpenOptions::new().create(true).append(true).open(folder.join("list.jsonl"))?;
    writeln!(list, "{}", serde_json::to_string(&entry)?)
}

/// All backups, newest first.
pub fn backups() -> Vec<Backup> {
    let folder = backups_folder();
    let text = std::fs::read_to_string(folder.join("list.jsonl")).unwrap_or_default();
    let known: BTreeMap<String, Backup> =
        text.lines().filter_map(|l| serde_json::from_str::<Backup>(l).ok()).map(|b| (b.file.clone(), b)).collect();
    let mut found: Vec<Backup> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let file = e.file_name().into_string().ok()?;
            let (number, _) = file.split_once('_')?;
            let time = number.split('-').next()?.parse().ok()?;
            let size = e.metadata().ok().filter(|m| m.is_file())?.len();
            Some(Backup { path: known.get(&file).and_then(|b| b.path.clone()), file, time, size })
        })
        .collect();
    found.sort_by(|a, b| (b.time, &b.file).cmp(&(a.time, &a.file)));
    found
}

/// Puts a backup in place of `target`. What is there now becomes a backup itself.
pub fn restore(backup: &Backup, target: &Path) -> Result<(), String> {
    let data = std::fs::read(backup.location()).map_err(|e| format!("{}: {e}", backup.file))?;
    if target.exists() {
        copy_to_backups(target).map_err(|e| format!("No backup could be made, so the file was not changed: {e}"))?;
    }
    crate::kit::write_file(target, &data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_of_older_versions_stay_readable() {
        let old = r#"{"favourites":["FirstModGuide","Carbin"],"guide_done":["1"],"theme":"Dark"}"#;
        let settings: Settings = serde_json::from_str(old).unwrap();
        assert_eq!(settings.favourites, [Page::Tutorials, Page::Carbin]);
    }


    #[test]
    fn old_and_partial_settings_are_read() {
        let settings: Settings = serde_json::from_str(r#"{"theme":"Dark","unknown":1}"#).unwrap();
        assert_eq!((settings.theme.as_str(), settings.accent.as_str()), ("Dark", "Grey"));
    }

    #[test]
    fn recent_files_are_unique_and_limited() {
        let mut settings = Settings::default();
        for i in 0..20 {
            settings.add_recent(Path::new(&format!("/{}.zip", i % 15)), Page::Viewer);
        }
        assert_eq!(settings.recent.len(), MAX_RECENT);
        assert_eq!(settings.recent[0].path, Path::new("/4.zip"));
        settings.toggle_favourite(Page::Zip);
        settings.toggle_favourite(Page::Zip);
        assert!(settings.favourites.is_empty());
    }
}
