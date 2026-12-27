//! Updates: asks GitHub for a newer release, loads it after the user agreed, checks it and replaces the app.

use crate::{data, kit::Job, store, system};
use eframe::egui;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};

const LATEST: &str = "https://api.github.com/repos/Justyyin/Torqsmith/releases/latest";
/// Files are only loaded from here: the repository under its name and its earlier one.
const DOWNLOADS: [&str; 2] = ["https://github.com/Justyyin/ForzaCreator/releases/download/", "https://github.com/Justyyin/Torqsmith/releases/download/"];
/// Largest download that is accepted
const LIMIT: u64 = 500_000_000;
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    /// The package for this computer; missing when the release has none
    pub package: Option<Package>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Package {
    pub name: String,
    url: String,
    pub size: u64,
    sha256: String,
}

/// Name of the package in a release for the system this program was built for
fn package_name() -> String {
    if cfg!(target_os = "macos") {
        "Torqsmith-macos.zip".into()
    } else if cfg!(windows) {
        format!("torqsmith-windows-{}.zip", std::env::consts::ARCH)
    } else {
        format!("torqsmith-linux-{}.tar.gz", std::env::consts::ARCH)
    }
}

/// "v1.2.3" as numbers
fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.trim().trim_start_matches(['v', 'V']).split('.');
    let mut next = || parts.next().unwrap_or("0").parse().ok();
    Some([next()?, next()?, next()?])
}

pub fn newer(version: &str, than: &str) -> bool {
    matches!((numbers(version), numbers(than)), (Some(a), Some(b)) if a > b)
}

fn read_release(answer: &Value, package: &str) -> Result<Release, String> {
    let version = answer["tag_name"].as_str().filter(|v| numbers(v).is_some()).ok_or("The answer of GitHub has no version number")?;
    let find = |asset: &Value| {
        let url = asset["browser_download_url"].as_str().filter(|u| DOWNLOADS.iter().any(|d| u.starts_with(d)) && !u.contains(".."))?;
        let sha256 = asset["digest"].as_str()?.strip_prefix("sha256:").filter(|d| d.len() == 64)?;
        let size = asset["size"].as_u64().filter(|s| (1..LIMIT).contains(s))?;
        Some(Package { name: package.into(), url: url.into(), size, sha256: sha256.to_lowercase() })
    };
    let package = answer["assets"].as_array().into_iter().flatten().find(|a| a["name"] == package).and_then(find);
    Ok(Release { version: version.trim_start_matches(['v', 'V']).into(), notes: answer["body"].as_str().unwrap_or("").into(), package })
}

/// `curl` is part of macOS, Windows and nearly every Linux.
fn curl(arguments: &[&str]) -> Result<Vec<u8>, String> {
    let secure = ["-fsSL", "--proto", "=https", "--proto-redir", "=https"];
    let output = system::command(system::tool("curl")).args(secure).args(arguments).output().map_err(|e| format!("curl could not be started: {e}"))?;
    match output.status.code() {
        Some(0) => Ok(output.stdout),
        Some(22) => Err("No published release was found on GitHub yet.".into()),
        _ => Err("Could not reach GitHub. Check your internet connection and try again.".into()),
    }
}

fn ask() -> Result<Release, String> {
    let answer = curl(&["--max-time", "15", "-H", "Accept: application/vnd.github+json", LATEST])?;
    let answer: Value = serde_json::from_slice(&answer).map_err(|_| "GitHub sent an answer that could not be read")?;
    read_release(&answer, &package_name())
}

// ---------------------------------------------------------------- installing

/// What gets replaced: the app bundle on a Mac, the program file elsewhere
fn installed() -> Result<PathBuf, String> {
    let program = std::env::current_exe().and_then(|p| p.canonicalize()).map_err(|e| e.to_string())?;
    if !cfg!(target_os = "macos") {
        return Ok(program);
    }
    let bundle = program.ancestors().nth(3).filter(|p| p.extension().is_some_and(|e| e == "app"));
    let bundle = bundle.ok_or("Torqsmith does not run from its app, so it cannot replace itself. Load the new version from GitHub.")?;
    if bundle.components().any(|c| c.as_os_str() == "AppTranslocation") {
        return Err("macOS runs the app from a protected place. Move Torqsmith to the Applications folder, open it there and try again.".into());
    }
    Ok(bundle.to_owned())
}

fn check(file: &Path, package: &Package) -> Result<(), String> {
    let data = std::fs::read(file).map_err(|e| e.to_string())?;
    let sum: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
    if data.len() as u64 == package.size && sum == package.sha256 {
        Ok(())
    } else {
        Err("The download is incomplete or was changed. Nothing was installed.".into())
    }
}

fn run(program: &str, arguments: &[&std::ffi::OsStr]) -> Result<(), String> {
    let output = system::command(program).args(arguments).output().map_err(|e| format!("{program}: {e}"))?;
    if output.status.success() { Ok(()) } else { Err(format!("{program}: {}", String::from_utf8_lossy(&output.stderr).trim())) }
}

/// Unpacks the checked package next to the installed version and swaps both. On an error the old version stays.
fn replace(archive: &Path, target: &Path, work: &Path) -> Result<(), String> {
    let unpacked = work.join("new");
    std::fs::create_dir_all(&unpacked).map_err(|e| e.to_string())?;
    let folder = || archive.file_name().unwrap_or_default().to_string_lossy().trim_end_matches(".tar.gz").trim_end_matches(".zip").to_owned();
    let new = if cfg!(windows) {
        // The tar of Windows reads ZIP files as well.
        run(&system::tool("tar").to_string_lossy(), &["-xf".as_ref(), archive.as_ref(), "-C".as_ref(), unpacked.as_ref()])?;
        unpacked.join(folder()).join("Torqsmith.exe")
    } else if archive.extension().is_some_and(|e| e == "zip") {
        run("/usr/bin/ditto", &["-x".as_ref(), "-k".as_ref(), archive.as_ref(), unpacked.as_ref()])?;
        let app = unpacked.join("Torqsmith.app");
        if !app.join("Contents/MacOS/torqsmith").is_file() {
            return Err("The package does not contain the app.".into());
        }
        run("/usr/bin/codesign", &["--verify".as_ref(), "--deep".as_ref(), app.as_ref()])?;
        app
    } else {
        run("tar", &["-xzf".as_ref(), archive.as_ref(), "-C".as_ref(), unpacked.as_ref()])?;
        unpacked.join(folder()).join("torqsmith")
    };
    if !new.exists() {
        return Err("The package does not contain the program.".into());
    }
    // Windows lets a running program be renamed, but not deleted: `clean` does that at the next start.
    let old = work.join("old");
    std::fs::rename(target, &old).map_err(|e| format!("The installed version could not be replaced: {e}"))?;
    std::fs::rename(&new, target).map_err(|e| {
        let _ = std::fs::rename(&old, target);
        format!("The new version could not be put in place: {e}")
    })
}

/// Removes what the last update could not delete while the old version was running.
fn clean() {
    let Some(parent) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_owned)) else { return };
    for entry in std::fs::read_dir(parent).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(".torqsmith-update-") {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Loads, checks and installs. Returns what has to be started afterwards.
fn install(package: &Package) -> Result<PathBuf, String> {
    let target = installed()?;
    // Next to the app, because renaming only works on the same drive.
    let parent = target.parent().ok_or("The app has no folder")?;
    let work = parent.join(format!(".torqsmith-update-{}", std::process::id()));
    std::fs::create_dir(&work).map_err(|e| format!("No permission to change {}: {e}", parent.display()))?;
    let archive = work.join(&package.name);
    let load = || {
        let limit = LIMIT.to_string();
        curl(&["--max-time", "900", "--max-filesize", &limit, "-o", &archive.to_string_lossy(), &package.url])?;
        check(&archive, package)?;
        replace(&archive, &target, &work)
    };
    let result = load();
    let _ = std::fs::remove_dir_all(&work);
    result.map(|()| target)
}

// ---------------------------------------------------------------- state for the window

#[derive(Default)]
pub enum State {
    #[default]
    Idle,
    Checking(Job<Result<Release, String>>),
    Known(Release),
    Loading(Release, Job<Result<PathBuf, String>>),
    /// The new version is in place and starts with the next start.
    Ready(PathBuf),
    Failed(String),
}

#[derive(Default)]
pub struct Updater {
    pub state: State,
    /// Asked by the program itself: errors stay quiet, a new version opens a window.
    quiet: bool,
}

impl Updater {
    /// Once a day, when the user has not switched it off
    pub fn check_on_start(&mut self, ctx: &egui::Context, settings: &mut store::Settings) {
        if cfg!(windows) {
            clean();
        }
        let now = UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs());
        if settings.check_updates && now.saturating_sub(settings.update_checked) > Duration::from_hours(20).as_secs() {
            settings.update_checked = now;
            let _ = settings.save();
            self.check(ctx);
            self.quiet = true;
        }
    }

    pub fn check(&mut self, ctx: &egui::Context) {
        self.quiet = false;
        self.state = State::Checking(Job::start(ctx, ask));
    }

    pub fn install(&mut self, ctx: &egui::Context) {
        if let State::Known(release) = &self.state
            && let Some(package) = release.package.clone()
        {
            self.state = State::Loading(release.clone(), Job::start(ctx, move || install(&package)));
        }
    }

    /// Takes over finished work. Returns true when the user should be asked about a new version.
    pub fn poll(&mut self, skipped: &str) -> bool {
        match &self.state {
            State::Checking(job) => match job.poll().map(|r| r.and_then(|r| r)) {
                Some(Ok(release)) => {
                    let ask = self.quiet && release.package.is_some() && newer(&release.version, CURRENT) && release.version != skipped;
                    self.state = State::Known(release);
                    return ask;
                }
                Some(Err(_)) if self.quiet => self.state = State::Idle,
                Some(Err(e)) => self.state = State::Failed(e),
                None => {}
            },
            State::Loading(_, job) => match job.poll().map(|r| r.and_then(|r| r)) {
                Some(Ok(path)) => self.state = State::Ready(path),
                Some(Err(e)) => self.state = State::Failed(e),
                None => {}
            },
            _ => {}
        }
        false
    }

    /// Starts the new version and closes this one.
    pub fn restart(&self, ctx: &egui::Context) {
        let State::Ready(path) = &self.state else { return };
        let started = if cfg!(target_os = "macos") {
            system::command("/usr/bin/open").arg("-n").arg(path).spawn()
        } else {
            system::command(path).spawn()
        };
        if started.is_ok() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

pub fn releases() -> String {
    format!("{}/releases", data::GITHUB)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_by_number() {
        assert!(newer("v0.10.0", "0.9.9") && newer("1.0", "0.9.9") && newer("0.2.1", "0.2"));
        assert!(!newer("0.2.0", "v0.2.0") && !newer("0.1.9", "0.2.0") && !newer("latest", "0.1.0"));
    }

    #[test]
    fn only_checked_packages_of_this_project_are_offered() {
        let asset = |url: &str, digest: &str| serde_json::json!({"name": "a.zip", "browser_download_url": url, "size": 5, "digest": digest});
        let good = format!("{}v9.0.0/a.zip", DOWNLOADS[0]);
        let sum = format!("sha256:{}", "a".repeat(64));
        for (url, digest, offered) in [
            (good.as_str(), sum.as_str(), true),
            (&good, "", false),
            ("https://example.com/a.zip", &sum, false),
            (&format!("{}../../other/a.zip", DOWNLOADS[1]), &sum, false),
        ] {
            let answer = serde_json::json!({"tag_name": "v9.0.0", "body": "News", "assets": [asset(url, digest)]});
            assert_eq!(read_release(&answer, "a.zip").unwrap().package.is_some(), offered, "{url}");
        }
        assert!(read_release(&serde_json::json!({"message": "Not Found"}), "a.zip").is_err());
    }

    #[cfg(not(windows))]
    #[test]
    fn packages_replace_the_program_only_when_complete() {
        let folder = std::env::temp_dir().join(format!("torqsmith-update-{}", std::process::id()));
        let (target, work) = (folder.join("torqsmith"), folder.join("work"));
        std::fs::create_dir_all(folder.join("p/pack")).unwrap();
        std::fs::create_dir_all(&work).unwrap();
        std::fs::write(&target, "old").unwrap();
        std::fs::write(folder.join("p/pack/torqsmith"), "new").unwrap();
        let archive = work.join("pack.tar.gz");
        run("tar", &["-czf".as_ref(), archive.as_ref(), "-C".as_ref(), folder.join("p").as_ref(), "pack".as_ref()]).unwrap();
        let data = std::fs::read(&archive).unwrap();
        let sha256 = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
        let package = Package { name: "pack.tar.gz".into(), url: String::new(), size: data.len() as u64, sha256 };
        check(&archive, &package).unwrap();
        assert!(check(&archive, &Package { sha256: "0".repeat(64), ..package }).is_err());

        let broken = work.join("broken.tar.gz");
        std::fs::write(&broken, "nothing").unwrap();
        assert!(replace(&broken, &target, &work).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        replace(&archive, &target, &work).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
