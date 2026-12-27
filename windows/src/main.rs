//! Torqsmith for Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::{ffi::OsStr, path::Path, process::Command};
use torqsmith_viewer::Platform;

fn main() -> std::process::ExitCode {
    torqsmith_viewer::run(Platform { reveal_label: "Show in Explorer", reveal, open })
}

/// Explorer reads its arguments in its own way: the comma belongs to the switch, quotes only around the path.
fn reveal(path: &Path) {
    let mut command = Command::new("explorer.exe");
    #[cfg(windows)]
    std::os::windows::process::CommandExt::raw_arg(&mut command, format!("/select,\"{}\"", path.display()));
    #[cfg(not(windows))]
    command.arg(path);
    let _ = command.spawn();
}

/// Explorer opens folders, and addresses with the browser of the user.
fn open(target: &OsStr) {
    let _ = Command::new("explorer.exe").arg(target).spawn();
}
