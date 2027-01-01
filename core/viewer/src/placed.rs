//! Files that a page puts into the folder mediapc of Forza, and how they come out again.

use crate::{kit, store};
use std::path::{Path, PathBuf};

/// What the makers say about changed games. Shown wherever something goes into the game.
pub const RULES: &str = "The code of conduct of Forza does not allow changed game files, and its protection can warn or suspend accounts. You use this at your own risk; do not go online with it.";

/// The files of one page: each with the copy of what was there before
pub struct Placed {
    keep: PathBuf,
    list: Vec<(PathBuf, Option<PathBuf>)>,
}

impl Placed {
    /// `name` is the folder of the page in the data of the app.
    pub fn of(name: &str) -> Self {
        Self::at(store::folder().join(name))
    }
    pub fn at(keep: PathBuf) -> Self {
        let list = std::fs::read(keep.join("files.json")).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
        Self { keep, list }
    }
    fn save(&self) -> Result<(), String> {
        std::fs::create_dir_all(&self.keep).map_err(|e| e.to_string())?;
        kit::write_file(&self.keep.join("files.json"), &serde_json::to_vec_pretty(&self.list).map_err(|e| e.to_string())?)
    }
    /// Whether something of this page is in the game
    pub fn any(&self, root: &Path) -> bool {
        self.list.iter().any(|l| l.0.starts_with(root))
    }

    /// Writes a file of the game. `write` makes it under the name it is given, which then takes the place of the old one.
    pub fn put(&mut self, target: &Path, write: impl FnOnce(&Path) -> Result<(), String>) -> Result<(), String> {
        let say = |e: std::io::Error| format!("{}: {e}", target.display());
        std::fs::create_dir_all(target.parent().unwrap_or(target)).map_err(say)?;
        let new = target.with_extension("new");
        write(&new).inspect_err(|_| drop(std::fs::remove_file(&new)))?;
        if !self.list.iter().any(|l| l.0 == target) {
            let mut copy = None;
            if target.exists() {
                std::fs::create_dir_all(&self.keep).map_err(say)?;
                let name = kit::file_name(target);
                let to = (0..).map(|n| self.keep.join(if n == 0 { name.clone() } else { format!("{n}_{name}") })).find(|p| !p.exists()).expect("some number is free");
                std::fs::copy(target, &to).map_err(say)?;
                copy = Some(to);
            }
            self.list.push((target.to_owned(), copy));
            self.save()?;
        }
        std::fs::rename(&new, target).map_err(say)
    }

    /// Removes the files that were made and puts replaced ones back.
    pub fn take_out(&mut self, root: &Path) -> Result<usize, String> {
        let (mine, mut left): (Vec<_>, Vec<_>) = std::mem::take(&mut self.list).into_iter().partition(|l| l.0.starts_with(root));
        let (mut done, mut wrong) = (0, None);
        for (path, copy) in mine {
            let result = match &copy {
                Some(copy) => std::fs::copy(copy, &path).and_then(|_| std::fs::remove_file(copy)),
                None if path.exists() => std::fs::remove_file(&path),
                None => Ok(()),
            };
            match result {
                Ok(()) => done += 1,
                Err(e) => {
                    wrong = Some(format!("{}: {e}", path.display()));
                    left.push((path, copy));
                }
            }
        }
        self.list = left;
        self.save()?;
        wrong.map_or(Ok(done), Err)
    }
}
