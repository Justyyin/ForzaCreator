# ForzaCreator for Windows: plan

[Deutsch](WINDOWS-PLAN.de.md)

The program is written in Rust, and its core does not depend on a system. A Windows version therefore needs a third start program next to `mac` and `linux`, not a rewrite.

## 1. Start program

- New workspace member `windows` with `Platform { reveal_label: "Show in Explorer", … }`: `explorer /select,` to show a file, `cmd /c start` or `ShellExecuteW` to open a link.
- `#![windows_subsystem = "windows"]`, so that no console opens; attach to the parent console for the command line.
- Icon and version details through `winresource`.

## 2. What depends on the system in the core

| Place | Today | Windows |
| --- | --- | --- |
| `store::folder` | `~/Library`, `~/.config` | `%APPDATA%\ForzaCreator` |
| `store::detect_game` | Steam folders on Mac and Linux | Steam through the registry, Xbox app through `C:\XboxGames` and `.GamingRoot` |
| `vibrancy.rs` | `NSVisualEffectView` | Mica or acrylic through `DwmSetWindowAttribute`, plain grey on Windows 10 |
| `update.rs` | `ditto`, `tar`, rename | `tar.exe` (part of Windows 10 1803 and later). A running EXE can be renamed but not deleted, so the old file goes at the next start |
| `theme.rs` | SF or Inter | Segoe UI Variable from the system, not shipped |
| Shortcuts | Cmd or Ctrl | Ctrl, already handled |

## 3. Building

- Target `x86_64-pc-windows-msvc` on Windows, later `aarch64-pc-windows-msvc`.
- `windows/build.ps1` makes `ForzaCreator-windows-x64.zip`, afterwards an installer (Inno Setup or MSIX).
- GitHub Actions with `windows-latest`, `macos-latest` and `ubuntu-latest` builds all packages for a release.

## 4. What only Windows makes possible

- Test files straight in the installed game.
- Compare every page with ForzaTech Studio EXT on the same computer.
- Xbox textures and ZIP method 22 stay open; no DLLs of others are shipped.

## 5. Order

1. Start program, paths, build script: the app runs.
2. Go through all pages, fix fonts, scaling above 100 % and paths with drive letters.
3. Updater and Mica.
4. Test with real cars of FH5 and FH6.
5. Signing (without a certificate, SmartScreen warns), installer, release.

Done means: all tests pass on Windows, every page was opened with a real file, and a changed car loads in the game.
