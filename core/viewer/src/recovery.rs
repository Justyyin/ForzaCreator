//! Copies of unsaved work, so a crash or a power cut costs a minute at most.

use crate::{
    data::Page,
    kit::{Source, Unsaved},
    store,
};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    path::{Path, PathBuf},
};

#[derive(Clone, Serialize, Deserialize)]
pub struct Entry {
    pub page: Page,
    pub name: String,
    /// The file it was opened from, for the list
    pub from: String,
    pub time: u64,
    file: String,
    #[serde(skip)]
    folder: PathBuf,
}

/// The copies this run of the app makes. The open lock tells other runs that they are in use.
#[derive(Default)]
pub struct Recovery {
    own: Option<(PathBuf, File)>,
    written: u64,
    last: f64,
}

fn root() -> PathBuf {
    store::folder().join("Recovery")
}

fn hash(parts: &[(Page, Unsaved)]) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    parts.iter().for_each(|(page, u)| (page, u.source.label(), &u.data).hash(&mut h));
    h.finish()
}

impl Recovery {
    /// Whether it is time for the next copy
    pub fn due(&mut self, now: f64, seconds: u32) -> bool {
        if seconds == 0 || now - self.last < f64::from(seconds) {
            return false;
        }
        self.last = now;
        true
    }

    /// Replaces the last copies with these. Nothing unsaved means nothing to keep.
    pub fn keep(&mut self, work: &[(Page, Unsaved)]) -> std::io::Result<()> {
        let hash = hash(work);
        if hash == self.written || work.is_empty() && self.own.is_none() {
            return Ok(());
        }
        if self.own.is_none() {
            let folder = root().join(format!("{}-{}", store::now(), std::process::id()));
            std::fs::create_dir_all(&folder)?;
            let lock = File::create(folder.join("lock"))?;
            lock.try_lock().map_err(std::io::Error::from)?;
            self.own = Some((folder, lock));
        }
        let folder = &self.own.as_ref().expect("made above").0;
        // First the new files, then the list that names them, then the old ones go.
        let mut entries = Vec::new();
        for (i, (page, unsaved)) in work.iter().enumerate() {
            let file = format!("{hash:016x}-{i}");
            std::fs::write(folder.join(&file), &unsaved.data)?;
            let from = match &unsaved.source {
                Source::New(_) => String::new(),
                Source::File(path) => path.display().to_string(),
                Source::Zip(path, entry) => format!("{} > {entry}", path.display()),
            };
            entries.push(Entry { page: *page, name: unsaved.source.name(), from, time: store::now(), file, folder: PathBuf::new() });
        }
        let temporary = folder.join("list.tmp");
        std::fs::write(&temporary, serde_json::to_string(&entries)?)?;
        std::fs::rename(temporary, folder.join("list.json"))?;
        for old in std::fs::read_dir(folder)?.flatten() {
            let name = old.file_name().to_string_lossy().into_owned();
            if !["lock", "list.json"].contains(&name.as_str()) && !entries.iter().any(|e| e.file == name) {
                let _ = std::fs::remove_file(old.path());
            }
        }
        self.written = hash;
        Ok(())
    }

    /// At the end of the app: the folder goes when nothing in it is needed.
    pub fn finish(&mut self) {
        if let Some((folder, lock)) = self.own.take() {
            let empty = std::fs::read_to_string(folder.join("list.json")).is_ok_and(|t| t.trim() == "[]");
            drop(lock);
            if empty {
                let _ = std::fs::remove_dir_all(folder);
            }
        }
    }
}

/// Work that earlier runs left behind
pub fn left_behind() -> Vec<Entry> {
    let mut found = Vec::new();
    for folder in std::fs::read_dir(root()).into_iter().flatten().flatten().map(|e| e.path()) {
        // Another window of the app still works with a locked folder.
        if File::open(folder.join("lock")).is_ok_and(|f| f.try_lock().is_err()) {
            continue;
        }
        let list = std::fs::read_to_string(folder.join("list.json")).ok();
        let list: Vec<Entry> = list.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let safe = |e: &Entry| !e.file.contains(['/', '\\']) && folder.join(&e.file).is_file();
        found.extend(list.into_iter().filter(safe).map(|e| Entry { folder: folder.clone(), ..e }));
    }
    found
}

/// Moves the work into the folder "Recovered" and returns the files with their pages.
pub fn recover(entries: &[Entry]) -> Result<Vec<(Page, PathBuf)>, String> {
    let mut out = Vec::new();
    for entry in entries {
        let target = store::folder().join("Recovered").join(format!("{}-{}", entry.time, entry.file)).join(Path::new(&entry.name).file_name().unwrap_or("file".as_ref()));
        let copy = || {
            std::fs::create_dir_all(target.parent().expect("has a folder"))?;
            std::fs::copy(entry.folder.join(&entry.file), &target)
        };
        copy().map_err(|e| format!("{}: {e}", entry.name))?;
        out.push((entry.page, target));
    }
    discard(entries);
    Ok(out)
}

pub fn discard(entries: &[Entry]) {
    let folders: std::collections::BTreeSet<&PathBuf> = entries.iter().map(|e| &e.folder).collect();
    for folder in folders.into_iter().filter(|f| f.starts_with(root())) {
        let _ = std::fs::remove_dir_all(folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_survives_a_crash_and_backups_come_back() {
        // The data folder counts for the whole process, so this test gets one of its own.
        const MARK: &str = "FORZACREATOR_RECOVERY_TEST";
        let Some(folder) = std::env::var_os(MARK).map(PathBuf::from) else {
            let folder = std::env::temp_dir().join(format!("forzacreator-recovery-{}", std::process::id()));
            let name = "recovery::tests::work_survives_a_crash_and_backups_come_back";
            let mut run = std::process::Command::new(std::env::current_exe().unwrap());
            let run = run.args(["--exact", name]).env(MARK, &folder).env("FORZACREATOR_DATA_DIR", &folder).output().unwrap();
            let text = String::from_utf8_lossy(&run.stdout);
            assert!(run.status.success() && text.contains("1 passed"), "{text}{}", String::from_utf8_lossy(&run.stderr));
            return;
        };
        let work = |text: &str| vec![(Page::Carbin, Unsaved { source: Source::File("/cars/a.carbin".into()), data: text.into() })];
        let mut run = Recovery::default();
        assert!(!run.due(30.0, 60) && run.due(60.0, 60) && !run.due(90.0, 60) && !run.due(900.0, 0));
        run.keep(&work("one")).unwrap();
        run.keep(&work("two")).unwrap();
        assert!(left_behind().is_empty(), "still running");
        // A crash releases the lock and leaves the folder.
        drop(run);
        let left = left_behind();
        assert_eq!((left.len(), left[0].name.as_str(), left[0].from.as_str()), (1, "a.carbin", "/cars/a.carbin"));
        let files = recover(&left).unwrap();
        assert_eq!((files[0].0, std::fs::read_to_string(&files[0].1).unwrap().as_str()), (Page::Carbin, "two"));
        assert!(left_behind().is_empty());
        let mut run = Recovery::default();
        run.keep(&work("three")).unwrap();
        run.keep(&[]).unwrap();
        run.finish();
        assert!(left_behind().is_empty() && std::fs::read_dir(root()).unwrap().next().is_none());

        // Backups know where they came from, and restoring keeps what was there.
        let path = folder.join("file.bin");
        std::fs::write(&path, "old").unwrap();
        crate::kit::write_file(&path, b"new").unwrap();
        crate::kit::write_file(&path, b"newer").unwrap();
        let list: Vec<_> = store::backups().into_iter().filter(|b| b.path.as_ref() == Some(&path)).collect();
        assert_eq!((list.len(), list[0].path.as_deref(), list[0].name().as_str()), (1, Some(path.as_path()), "file.bin"));
        store::restore(&list[0], &path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old");
        let list: Vec<_> = store::backups().into_iter().filter(|b| b.path.as_ref() == Some(&path)).collect();
        assert!(list.len() == 2 && list.iter().any(|b| std::fs::read_to_string(b.location()).unwrap() == "newer"));
        std::fs::write(store::backups_folder().join("1700000000_older.zip"), "x").unwrap();
        assert_eq!(store::backups().iter().find(|b| b.path.is_none()).map(|b| (b.name(), b.path.clone())), Some(("older.zip".into(), None)));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
