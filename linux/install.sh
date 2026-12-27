#!/bin/sh
# Installs Torqsmith for the current user, without root. "./install.sh --remove" undoes it.
set -eu
data="${XDG_DATA_HOME:-$HOME/.local/share}"
bin="$HOME/.local/bin"
desktop="$data/applications/de.justyin-dev.torqsmith.desktop"
icon="$data/icons/hicolor/1024x1024/apps/de.justyin-dev.torqsmith.png"

if [ "${1:-}" = "--remove" ]; then
    rm -f "$bin/torqsmith" "$desktop" "$icon"
    echo "Torqsmith was removed."
    exit 0
fi
cd "$(dirname "$0")"
mkdir -p "$bin" "$(dirname "$desktop")" "$(dirname "$icon")"
install -m 755 torqsmith "$bin/torqsmith"
install -m 644 torqsmith.png "$icon"
sed "s|@BIN@|$bin/torqsmith|" torqsmith.desktop > "$desktop"
echo "Installed. Start it from the application menu or with: $bin/torqsmith"
