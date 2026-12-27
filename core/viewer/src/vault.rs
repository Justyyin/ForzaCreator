//! Notes in the Obsidian vault of the user. Everything lies in one folder named Torqsmith; notes are only added
//! to, so what the user writes there stays. The settings of Obsidian are never touched.

use crate::NAME;
use torqsmith_formats::zip_write::civil_time;
use serde_json::Value;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
    time::{Duration, SystemTime},
};

const FOLDER: &str = "Torqsmith";
/// Folder of versions before 0.8, when the app had another name. Its notes link to each other, so it stays.
const EARLIER: &str = "ForzaCreator";
const MARKS: [&str; 2] = ["<!-- tasks -->", "<!-- end of tasks -->"];

/// Date and time where the user is
pub fn local_time(seconds: u64) -> (String, String) {
    static OFFSET: OnceLock<i64> = OnceLock::new();
    let offset = *OFFSET.get_or_init(|| {
        let text = Command::new("/bin/date").arg("+%z").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned()).unwrap_or_default();
        let number: i64 = text.parse().unwrap_or(0);
        (number / 100 * 60 + number % 100) * 60
    });
    let time = SystemTime::UNIX_EPOCH + Duration::from_secs(seconds.saturating_add_signed(offset));
    let (y, m, d, h, min, _) = civil_time(time);
    (format!("{y}-{m:02}-{d:02}"), format!("{h:02}:{min:02}"))
}

/// Vaults Obsidian knows
pub fn known() -> Vec<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let files = ["Library/Application Support/obsidian", ".config/obsidian", ".var/app/md.obsidian.Obsidian/config/obsidian", "snap/obsidian/current/.config/obsidian"];
    let mut found: Vec<PathBuf> = files.iter().filter_map(|f| fs::read_to_string(home.join(f).join("obsidian.json")).ok()).flat_map(|t| listed(&t)).collect();
    found.retain(|p| p.is_dir());
    found
}

fn listed(text: &str) -> Vec<PathBuf> {
    let root: Value = serde_json::from_str(text).unwrap_or_default();
    let mut all: Vec<PathBuf> = root["vaults"].as_object().into_iter().flatten().filter_map(|v| v.1["path"].as_str().map(PathBuf::from)).collect();
    all.sort();
    all
}

pub fn is_vault(folder: &Path) -> bool {
    folder.join(".obsidian").is_dir()
}

/// Text usable as the name of a note and in links to it
pub fn note_name(text: &str) -> String {
    let clean: String = text.chars().map(|c| if c.is_control() || "*\"\\/<>:|?#^[]".contains(c) { ' ' } else { c }).collect();
    let words: Vec<&str> = clean.split_whitespace().collect();
    let name: String = words.join(" ").chars().take(60).collect();
    let name = name.trim().trim_start_matches('.').trim_end_matches('.').trim();
    if name.is_empty() { "Untitled".into() } else { name.to_owned() }
}

fn append(path: &Path, start: &str, text: &str) -> Result<(), String> {
    let work = || {
        fs::create_dir_all(path.parent().unwrap_or(path))?;
        let new = !path.exists();
        let mut file = fs::OpenOptions::new().create(true).append(true).open(path)?;
        file.write_all(if new { format!("{start}{text}") } else { text.to_owned() }.as_bytes())
    };
    work().map_err(|e: std::io::Error| format!("{}: {e}", path.display()))
}

/// The vault as chosen in the settings
pub struct Vault(PathBuf);

/// One question with its answer
pub struct Turn<'a> {
    pub provider: &'a str,
    pub folder: &'a Path,
    pub time: u64,
    pub question: &'a str,
    pub answer: &'a str,
    pub actions: &'a [String],
    pub files: &'a [PathBuf],
    pub error: Option<&'a str>,
}

impl Vault {
    /// `None` when no vault is chosen
    pub fn open(folder: &str) -> Option<Self> {
        (!folder.is_empty()).then(|| Self(folder.into()))
    }

    /// Name of the folder inside the vault
    fn name(&self) -> &'static str {
        if !self.0.join(FOLDER).exists() && self.0.join(EARLIER).is_dir() { EARLIER } else { FOLDER }
    }

    /// The note everything is linked from, as a path inside the vault
    pub fn index_note(&self) -> String {
        format!("{0}/{0}.md", self.name())
    }

    fn folder(&self) -> Result<PathBuf, String> {
        // A vault on a drive that is not connected must not be created anew.
        if self.0.is_dir() { Ok(self.0.join(self.name())) } else { Err(format!("The Obsidian vault {} was not found.", self.0.display())) }
    }

    /// The note everything is linked from
    fn index(&self, line: &str) -> Result<(), String> {
        let start = format!("---\ntags: [torqsmith]\n---\n# {NAME}\n\nWritten by {NAME}. You can add your own text everywhere.\n\n- [[{}/Tasks|Tasks]]\n\n", self.name());
        self.folder()?;
        append(&self.0.join(self.index_note()), &start, line)
    }

    /// Picks a free note for a new chat and links it. Returns its path inside the vault.
    pub fn new_chat(&self, title: &str, provider: &str, time: u64) -> Result<String, String> {
        let folder = self.folder()?;
        let (date, clock) = local_time(time);
        let base = format!("{date} {}", note_name(title));
        let name = (1..).map(|n| if n == 1 { base.clone() } else { format!("{base} {n}") });
        let name = name.into_iter().find(|n| !folder.join("Chats").join(format!("{n}.md")).exists()).expect("endless");
        let place = self.name();
        let inside = format!("{place}/Chats/{name}.md");
        let start = format!("---\ntags: [torqsmith, chat]\nassistant: {provider}\ndate: {date}\n---\n# {}\n", note_name(title));
        append(&self.0.join(&inside), &start, "")?;
        self.index(&format!("- {date} {clock} {provider}: [[{place}/Chats/{name}|{}]]\n", note_name(title)))?;
        Ok(inside)
    }

    pub fn add_turn(&self, note: &str, turn: &Turn) -> Result<(), String> {
        self.folder()?;
        let (date, clock) = local_time(turn.time);
        let quote: String = turn.question.lines().map(|l| format!("> {l}\n")).collect();
        let mut text = format!("\n## {date} {clock}\n\n**Task**\n\n{quote}\n**{}**\n\n{}\n", turn.provider, turn.answer.trim());
        if let Some(error) = turn.error {
            text += &format!("\n**Not finished:** {}\n", error.trim());
        }
        if !turn.files.is_empty() {
            text += "\n**Changed files**\n\n";
            turn.files.iter().for_each(|f| text += &format!("- `{}`\n", f.display()));
        }
        if !turn.actions.is_empty() {
            text += &format!("\n**Steps** in `{}`\n\n", turn.folder.display());
            turn.actions.iter().for_each(|a| text += &format!("- `{}`\n", a.replace('`', "'")));
        }
        append(&self.0.join(note), "", &text)
    }

    /// Replaces the list of tasks. Text around it stays.
    pub fn write_tasks(&self, tasks: &[(bool, String, Option<String>)]) -> Result<(), String> {
        let path = self.folder()?.join("Tasks.md");
        let old = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => format!("---\ntags: [torqsmith]\n---\n# Tasks\n\n{}\n{}\n", MARKS[0], MARKS[1]),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let mut list = String::from("\n");
        for (done, text, note) in tasks {
            let link = note.as_ref().map(|n| format!(" [[{}|Chat]]", n.trim_end_matches(".md"))).unwrap_or_default();
            let text: Vec<&str> = text.split_whitespace().collect();
            list += &format!("- [{}] {}{link}\n", if *done { 'x' } else { ' ' }, text.join(" "));
        }
        let place = old.find(MARKS[0]).map(|i| i + MARKS[0].len()).and_then(|a| Some((a, a + old[a..].find(MARKS[1])?)));
        let text = match place {
            Some((from, to)) => format!("{}{list}{}", &old[..from], &old[to..]),
            // The user removed the marks: start a new list below.
            None => format!("{}\n\n{}{list}{}\n", old.trim_end(), MARKS[0], MARKS[1]),
        };
        let work = || {
            fs::create_dir_all(path.parent().unwrap_or(&path))?;
            let temporary = path.with_extension("md.tmp");
            fs::write(&temporary, text)?;
            fs::rename(temporary, &path)
        };
        work().map_err(|e: std::io::Error| format!("{}: {e}", path.display()))
    }

    /// One line in the diary of the day
    pub fn log(&self, time: u64, text: &str) -> Result<(), String> {
        let (date, clock) = local_time(time);
        let path = self.folder()?.join("Log").join(format!("{date}.md"));
        if !path.exists() {
            self.index(&format!("- [[{}/Log/{date}|Log {date}]]\n", self.name()))?;
        }
        append(&path, &format!("---\ntags: [torqsmith, log]\n---\n# {date}\n\n"), &format!("- {clock} {text}\n"))
    }
}

/// Opens a note in Obsidian.
pub fn link(vault: &str, note: &str) -> String {
    let path = Path::new(vault).join(note);
    let encoded: String = path.to_string_lossy().bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect();
    format!("obsidian://open?path={encoded}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_are_added_and_own_text_stays() {
        let folder = std::env::temp_dir().join(format!("fc-vault-{}", std::process::id()));
        fs::create_dir_all(folder.join(".obsidian")).unwrap();
        assert!(is_vault(&folder));
        let vault = Vault::open(folder.to_str().unwrap()).unwrap();
        let note = vault.new_chat("Fix: the [rim]?", "Claude", 0).unwrap();
        let second = vault.new_chat("Fix: the [rim]?", "Claude", 0).unwrap();
        assert!(note.ends_with("Fix the rim.md") && second.ends_with("Fix the rim 2.md"), "{note} {second}");
        let turn = Turn {
            provider: "Claude", folder: Path::new("/mods"), time: 0, question: "One\nTwo", answer: "Done.",
            actions: &["Edit a`b".into()], files: &["a.xml".into()], error: Some("limit"),
        };
        vault.add_turn(&note, &turn).unwrap();
        let read = |n: &str| fs::read_to_string(folder.join(n)).unwrap();
        for part in ["> One\n> Two\n", "Done.", "- `a.xml`", "- `Edit a'b`", "**Not finished:** limit"] {
            assert!(read(&note).contains(part), "{part}");
        }
        vault.write_tasks(&[(false, "Paint\nit".into(), None)]).unwrap();
        let tasks = folder.join("Torqsmith/Tasks.md");
        fs::write(&tasks, fs::read_to_string(&tasks).unwrap().replace("# Tasks", "# Tasks\n\nMy text")).unwrap();
        vault.write_tasks(&[(true, "Paint it".into(), Some(note.clone()))]).unwrap();
        let text = read("Torqsmith/Tasks.md");
        assert!(text.contains("My text") && text.contains("- [x] Paint it [[Torqsmith/Chats/") && !text.contains("[ ]"), "{text}");
        vault.log(0, "Saved a").unwrap();
        vault.log(0, "Saved b").unwrap();
        assert_eq!(read("Torqsmith/Torqsmith.md").matches("|Log ").count(), 1);
        // A vault of an earlier version keeps its folder.
        fs::rename(folder.join("Torqsmith"), folder.join("ForzaCreator")).unwrap();
        assert_eq!(Vault(folder.clone()).index_note(), "ForzaCreator/ForzaCreator.md");
        fs::remove_dir_all(&folder).unwrap();
        assert!(vault.log(0, "x").is_err() && !folder.exists());
        assert_eq!(listed(r#"{"vaults":{"1":{"path":"/a b"}}}"#), [PathBuf::from("/a b")]);
        assert_eq!(link("/a b", "c.md"), "obsidian://open?path=%2Fa%20b%2Fc.md");
    }
}
