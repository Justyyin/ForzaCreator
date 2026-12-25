# ForzaCreator für Windows: Plan

[English](WINDOWS-PLAN.md)

Das Programm ist in Rust geschrieben, der Kern hängt nicht vom System ab. Eine Windows-Version braucht deshalb ein drittes Startprogramm neben `mac` und `linux`, keinen Neubau.

## 1. Startprogramm

- Neues Workspace-Mitglied `windows` mit `Platform { reveal_label: "Show in Explorer", … }`: `explorer /select,` zeigt eine Datei, `ShellExecuteW` öffnet Links.
- `#![windows_subsystem = "windows"]`, damit keine Konsole aufgeht; für die Kommandozeile an die vorhandene Konsole hängen.
- Symbol und Versionsangaben über `winresource`.

## 2. Was im Kern vom System abhängt

| Stelle | Heute | Windows |
| --- | --- | --- |
| `store::folder` | `~/Library`, `~/.config` | `%APPDATA%\ForzaCreator` |
| `store::detect_game` | Steam-Ordner auf Mac und Linux | Steam über die Registry, Xbox-App über `C:\XboxGames` und `.GamingRoot` |
| `vibrancy.rs` | `NSVisualEffectView` | Mica oder Acryl über `DwmSetWindowAttribute`, unter Windows 10 schlichtes Grau |
| `update.rs` | `ditto`, `tar`, Umbenennen | `tar.exe` (ab Windows 10 1803 dabei). Eine laufende EXE lässt sich umbenennen, aber nicht löschen; die alte Datei verschwindet beim nächsten Start |
| `theme.rs` | SF oder Inter | Segoe UI Variable aus dem System, nicht mitgeliefert |
| Kürzel | Cmd oder Strg | Strg, geht schon |

## 3. Bauen

- Ziel `x86_64-pc-windows-msvc` auf Windows, später `aarch64-pc-windows-msvc`.
- `windows/build.ps1` erzeugt `ForzaCreator-windows-x64.zip`, danach ein Installationsprogramm (Inno Setup oder MSIX).
- GitHub Actions mit `windows-latest`, `macos-latest` und `ubuntu-latest` baut alle Pakete eines Releases.

## 4. Was erst unter Windows geht

- Dateien direkt im installierten Spiel testen.
- Jede Seite am selben Rechner mit ForzaTech Studio EXT vergleichen.
- Xbox-Texturen und ZIP-Methode 22 bleiben offen; fremde DLLs werden nicht mitgeliefert.

## 5. Reihenfolge

1. Startprogramm, Pfade, Bauskript: Die App läuft.
2. Alle Seiten durchgehen; Schrift, Skalierung über 100 % und Pfade mit Laufwerksbuchstaben richten.
3. Updater und Mica.
4. Mit echten Autos aus FH5 und FH6 testen.
5. Signatur (ohne Zertifikat warnt SmartScreen), Installationsprogramm, Release.

Fertig heißt: Alle Tests laufen unter Windows, jede Seite war mit einer echten Datei offen, und ein geändertes Auto lädt im Spiel.
