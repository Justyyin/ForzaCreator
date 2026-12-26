# ForzaCreator for Linux

Runs on distributions with glibc 2.28 or later (Ubuntu 20.04, Debian 10, Fedora, Arch, SteamOS and others), with X11 or Wayland. Needs a graphics driver with Vulkan or OpenGL.

## English

Choose `x86_64` for normal PCs and the Steam Deck, `aarch64` for ARM. Open a terminal in the folder of the package.

```bash
tar -xzf forzacreator-linux-x86_64.tar.gz
```

```bash
./forzacreator-linux-x86_64/install.sh
```

This installs for your user only, without root. Start ForzaCreator from the application menu or with `~/.local/bin/forzacreator`. You can also start `forzacreator` from the unpacked folder without installing it.

**Update:** the app asks when there is a new version, or look at *Update* in the menu. It needs `curl` and `tar`.
**Remove:** `./forzacreator-linux-x86_64/install.sh --remove`. Settings and backups are in `~/.config/ForzaCreator`.
**File dialogs** need the desktop portal (`xdg-desktop-portal`), which most desktops include.

## Deutsch

Nimm `x86_64` für normale PCs und das Steam Deck, `aarch64` für ARM. Öffne ein Terminal im Ordner des Pakets.

```bash
tar -xzf forzacreator-linux-x86_64.tar.gz
```

```bash
./forzacreator-linux-x86_64/install.sh
```

Das installiert nur für deinen Benutzer, ohne root. Starte ForzaCreator über das Anwendungsmenü oder mit `~/.local/bin/forzacreator`. Du kannst `forzacreator` auch ohne Installation aus dem entpackten Ordner starten.

**Update:** Die App meldet sich bei einer neuen Version, oder du siehst im Menü unter *Update* nach. Sie braucht `curl` und `tar`.
**Entfernen:** `./forzacreator-linux-x86_64/install.sh --remove`. Einstellungen und Backups liegen in `~/.config/ForzaCreator`.
**Dateidialoge** brauchen das Desktop-Portal (`xdg-desktop-portal`), das die meisten Desktops mitbringen.

The source code of this program is in this repository. License: AGPL-3.0, see `LICENSE-AGPL.txt` in the package.
