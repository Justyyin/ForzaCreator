#!/bin/sh
# Installs ForzaCreator for the current user, without root. "./install.sh --remove" undoes it.
set -eu
data="${XDG_DATA_HOME:-$HOME/.local/share}"
bin="$HOME/.local/bin"
desktop="$data/applications/de.justyin-dev.forzacreator.desktop"
icon="$data/icons/hicolor/1024x1024/apps/de.justyin-dev.forzacreator.png"

if [ "${1:-}" = "--remove" ]; then
    rm -f "$bin/forzacreator" "$desktop" "$icon"
    echo "ForzaCreator was removed."
    exit 0
fi
cd "$(dirname "$0")"
mkdir -p "$bin" "$(dirname "$desktop")" "$(dirname "$icon")"
install -m 755 forzacreator "$bin/forzacreator"
install -m 644 forzacreator.png "$icon"
sed "s|@BIN@|$bin/forzacreator|" forzacreator.desktop > "$desktop"
echo "Installed. Start it from the application menu or with: $bin/forzacreator"
