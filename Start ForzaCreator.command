#!/bin/bash
# Double-click to start ForzaCreator. Builds the app first when it is missing (needs Rust, https://rustup.rs).
cd "$(dirname "$0")" || exit 1
app="dist/ForzaCreator.app"
if [[ ! -d "$app" ]]; then
    if ! command -v cargo > /dev/null && [[ -f "$HOME/.cargo/env" ]]; then
        source "$HOME/.cargo/env"
    fi
    if ! command -v cargo > /dev/null; then
        echo "The app is not built yet and Rust is missing. Install it from https://rustup.rs and start again."
        read -r -p "Press Return to close."
        exit 1
    fi
    ./mac/build.sh || { read -r -p "The build failed. Press Return to close."; exit 1; }
fi
open "$app"
