//! What differs between macOS, Linux and Windows below the window: folders, helper programs, the clock.

use std::{ffi::OsStr, path::PathBuf, process::Command};

/// Folder of the user
pub fn home() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default().into()
}

/// Where programs keep the settings of the user
pub fn settings() -> PathBuf {
    if cfg!(target_os = "macos") {
        return home().join("Library/Application Support");
    }
    let (name, usual) = if cfg!(windows) { ("APPDATA", "AppData/Roaming") } else { ("XDG_CONFIG_HOME", ".config") };
    std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home().join(usual))
}

/// A helper program that works in the background. Windows would open a console window for it.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// A program that comes with the system. On Windows its full path, so that no other one with the same name is started.
pub fn tool(name: &str) -> PathBuf {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        return root.join("System32").join(format!("{name}.exe"));
    }
    name.into()
}

/// Seconds the clock of the user is ahead of UTC
#[cfg(not(windows))]
pub fn clock_offset() -> i64 {
    let text = Command::new("/bin/date").arg("+%z").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned()).unwrap_or_default();
    let number: i64 = text.parse().unwrap_or(0);
    (number / 100 * 60 + number % 100) * 60
}
#[cfg(windows)]
pub fn clock_offset() -> i64 {
    use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    let mut zone: TIME_ZONE_INFORMATION = unsafe { std::mem::zeroed() };
    let kind = unsafe { GetTimeZoneInformation(&mut zone) };
    let extra = match kind {
        1 => zone.StandardBias,
        2 => zone.DaylightBias,
        _ => 0,
    };
    -i64::from(zone.Bias + extra) * 60
}

/// Lets the command line write into the console it was called from. A program with a window has none of its own there.
pub fn use_console() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE};
        // Output that goes into a file or another program stays there.
        if GetStdHandle(STD_OUTPUT_HANDLE).is_null() {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn folders_and_clock_are_known() {
        assert!(super::home().is_dir() && super::settings().is_absolute());
        assert!(super::clock_offset().abs() <= 14 * 3600 && super::clock_offset() % 900 == 0);
    }
}
