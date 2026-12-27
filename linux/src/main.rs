//! Torqsmith for Linux.

use torqsmith_viewer::Platform;
use std::{ffi::OsStr, path::Path, process::Command};

fn main() -> std::process::ExitCode {
    torqsmith_viewer::run(Platform {
        reveal_label: "Open folder",
        reveal,
        open,
    })
}

fn reveal(path: &Path) {
    let _ = Command::new("xdg-open").arg(path.parent().unwrap_or(path)).spawn();
}

fn open(target: &OsStr) {
    let _ = Command::new("xdg-open").arg(target).spawn();
}
