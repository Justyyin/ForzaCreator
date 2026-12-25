//! Saves of the emulator Azimuth: next to the folder of the player, every livery has a folder with numbered
//! revisions. A new livery gets a folder of its own; nothing that is there is changed.

use crate::{Error, Result, create::{Game, game}, err, save::Asset};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const TITLES: [(&str, &str); 5] = [("FH2", "1A96545B"), ("FH2", "5A9771A4"), ("FH3", "4CE1DFAB"), ("FM5", "7B35D917"), ("FM6", "64F9397E")];

fn io(path: &Path, e: std::io::Error) -> Error {
    Error(format!("{}: {e}", path.display()))
}

fn name(path: &Path) -> &str {
    path.file_name().and_then(|n| n.to_str()).unwrap_or_default()
}

/// The number of the account in the name of a player's folder
fn account(path: &Path) -> Option<u64> {
    let (start, number) = name(path).split_at_checked(5)?;
    let digits = (1..=16).contains(&number.len()) && number.bytes().all(|b| b.is_ascii_hexdigit());
    (start.eq_ignore_ascii_case("User_") && digits).then(|| u64::from_str_radix(number, 16).ok())?.filter(|n| *n != 0)
}

/// Folder of the player, game and account of a save. None if the path is not in a save of Azimuth.
pub(crate) fn find(path: &Path) -> Option<Result<(PathBuf, &'static Game, [u8; 8])>> {
    let path = path.canonicalize().ok()?;
    let player = path.ancestors().find(|p| account(p).is_some()).map(Path::to_owned);
    let player = match player {
        Some(p) => p,
        None if name(&path) == "player-1" => {
            let mut all = std::fs::read_dir(&path).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir() && account(p).is_some());
            match (all.next(), all.next()) {
                (Some(one), None) => one,
                _ => return Some(err("Choose the User_ folder of the player")),
            }
        }
        None => return None,
    };
    let saves = player.parent()?.parent()?;
    if name(player.parent()?) != "player-1" || name(saves) != "saves" {
        return None;
    }
    let title = name(saves.parent()?);
    let code = TITLES.iter().find(|t| t.1.eq_ignore_ascii_case(title)).map(|t| t.0);
    Some(match code.and_then(game) {
        Some(game) => Ok((player.clone(), game, account(&player)?.to_le_bytes())),
        None => err("This is not the save of a Forza game this program knows"),
    })
}

/// Liveries and vinyl groups next to the folder of the player, each in its newest revision
pub(crate) fn assets(player: &Path) -> Vec<Asset> {
    let list = |p: &Path| std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let mut out = Vec::new();
    for folder in list(player.parent().unwrap_or(player)) {
        if !name(&folder).starts_with("Livery_") && !name(&folder).starts_with("LayerGroup_") {
            continue;
        }
        let number = |p: &PathBuf| Some(name(p)).filter(|n| n.len() == 16).and_then(|n| u64::from_str_radix(n, 16).ok());
        let mut revisions: Vec<_> = list(&folder.join("revisions")).into_iter().filter_map(|p| Some((number(&p)?, p))).collect();
        revisions.sort();
        let newest = revisions.into_iter().rev().map(|r| r.1.join("data")).find_map(|data| {
            let livery = data.join("C_livery");
            let file = if livery.is_file() { livery } else { data.join("C_group") };
            file.is_file().then_some((data, file))
        });
        let Some((data, file)) = newest else { continue };
        let header = Some(data.join("header")).filter(|h| h.is_file());
        let title = header.as_ref().and_then(|h| std::fs::read(h).ok()).and_then(|h| crate::game::header_name(&h));
        let container = name(&folder).to_owned();
        out.push(Asset { title: title.unwrap_or_else(|| container.clone()), container, livery: file.ends_with("C_livery"), file, header });
    }
    out.sort_by(|a, b| a.container.cmp(&b.container));
    out
}

/// Adds a livery as a new folder and gives its place.
pub(crate) fn add(player: &Path, car: u32, digits: u64, mut files: Vec<(&str, Vec<u8>)>) -> Result<PathBuf> {
    files.sort_by_key(|f| f.0);
    let mut commit = format!("Azimuth complete save revision v2\nblobs {}\n", files.len());
    for (name, data) in &files {
        let sum: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
        commit += &format!("{sum} {} {name}\n", data.len());
    }
    let slot = player.parent().unwrap_or(player);
    let folder = (0..).map(|i| slot.join(format!("Livery_{car:04}_{}", digits + i))).find(|p| !p.exists()).expect("endless");
    // The game only sees the folder when everything is in it.
    let part = slot.join(format!(".forzacreator-{digits}-{}", std::process::id()));
    let revision = part.join("revisions").join(format!("{:016x}", 1));
    let write = || -> std::io::Result<()> {
        std::fs::create_dir(&part)?;
        std::fs::create_dir_all(revision.join("data"))?;
        for (name, data) in &files {
            std::fs::write(revision.join("data").join(name), data)?;
        }
        std::fs::write(revision.join("commit"), &commit)?;
        std::fs::rename(&part, &folder)
    };
    let exists = part.exists();
    write().map_err(|e| {
        if !exists {
            let _ = std::fs::remove_dir_all(&part);
        }
        io(&folder, e)
    })?;
    Ok(folder)
}
