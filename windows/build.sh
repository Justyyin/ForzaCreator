#!/bin/bash
# Builds dist/torqsmith-windows-x86_64.zip.
# On Windows (Git Bash) it needs Rust (https://rustup.rs) with the C++ build tools; windows\build.ps1 does the same.
# From another system it needs Zig and "cargo install cargo-zigbuild", and "rustup target add x86_64-pc-windows-gnu".
set -euo pipefail
cd "$(dirname "$0")/.."

# Cargo cannot build inside a path that contains ":".
if [[ -z "${CARGO_TARGET_DIR:-}" && "$(uname)" == Darwin && "$PWD" == *:* ]]; then
    export CARGO_TARGET_DIR="$HOME/.cache/torqsmith-build"
    echo "The folder path contains ':', building in $CARGO_TARGET_DIR"
fi
out="${CARGO_TARGET_DIR:-target}"
if [[ "$(uname)" == MINGW* || "$(uname)" == MSYS* ]]; then
    # The runtime of the compiler goes into the program, so that nothing has to be installed.
    export RUSTFLAGS="-C target-feature=+crt-static"
    cargo build --release --locked -p torqsmith-windows
    binary="$out/release/Torqsmith.exe"
else
    # Folders of this computer do not belong in the program.
    home="${CARGO_HOME:-$HOME/.cargo}"
    export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/home"$'\x1f'"--remap-path-prefix=$PWD=/torqsmith"$'\x1f'"--remap-path-prefix=$home=/cargo"$'\x1f'"--remap-path-prefix=$out=/target"
    cargo zigbuild --release --locked -p torqsmith-windows --target x86_64-pc-windows-gnu
    binary="$out/x86_64-pc-windows-gnu/release/Torqsmith.exe"
fi

name="torqsmith-windows-x86_64"
rm -rf "dist/$name" "dist/$name.zip"
mkdir -p "dist/$name"
cp "$binary" LICENSE core/viewer/assets/third-party.txt "dist/$name/"
cp core/livery/LICENSE "dist/$name/LICENSE-AGPL.txt"
# The code from other projects in the GTA 6 part keeps its licenses.
(cd core/gta6/vendor && for f in */LICENSE */THIRD_PARTY_NOTICES.md; do printf '\n===== %s =====\n\n' "$f"; cat "$f"; done) > "dist/$name/LICENSE-GTA6.txt"
cp core/viewer/assets/fonts/Inter-LICENSE.txt "dist/$name/LICENSE-Inter.txt"
if command -v zip > /dev/null; then
    (cd dist && zip -qr -X "$name.zip" "$name")
else
    powershell -NoProfile -Command "Compress-Archive -Path 'dist/$name' -DestinationPath 'dist/$name.zip'"
fi
echo "Done: dist/$name.zip"
