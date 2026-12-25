//! ForzaCreator for macOS.

use forzacreator_viewer::Platform;
use std::{ffi::OsStr, path::Path, process::Command};

fn main() -> std::process::ExitCode {
    forzacreator_viewer::run(Platform {
        reveal_label: "Show in Finder",
        reveal,
        open,
    })
}

fn reveal(path: &Path) {
    let _ = Command::new("/usr/bin/open").arg("-R").arg(path).spawn();
}

fn open(target: &OsStr) {
    let _ = Command::new("/usr/bin/open").arg(target).spawn();
}
