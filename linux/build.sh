#!/bin/bash
# Builds dist/torqsmith-linux-<cpu>.tar.gz. On Linux it needs Rust (https://rustup.rs) and a C compiler.
# From another system: ./linux/build.sh x86_64 (or aarch64), needs Zig and "cargo install cargo-zigbuild".
set -euo pipefail
cd "$(dirname "$0")/.."

# Cargo cannot build inside a path that contains ":".
if [[ -z "${CARGO_TARGET_DIR:-}" && "$PWD" == *:* ]]; then
    export CARGO_TARGET_DIR="$HOME/.cache/torqsmith-build"
    echo "The folder path contains ':', building in $CARGO_TARGET_DIR"
fi
# Folders of this computer do not belong in the program.
home="${CARGO_HOME:-$HOME/.cargo}"
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/home"$'\x1f'"--remap-path-prefix=$PWD=/torqsmith"$'\x1f'"--remap-path-prefix=$home=/cargo"
out="${CARGO_TARGET_DIR:-target}"
if [[ $# -eq 0 && "$(uname)" == Linux ]]; then
    cpu=$(uname -m)
    cargo build --release --locked -p torqsmith-linux
    binary="$out/release/torqsmith"
else
    cpu=${1:-x86_64}
    target="$cpu-unknown-linux-gnu"
    # glibc 2.28 runs on every common distribution since 2018.
    cargo zigbuild --release --locked -p torqsmith-linux --target "$target.2.28"
    binary="$out/$target/release/torqsmith"
fi

name="torqsmith-linux-$cpu"
rm -rf "dist/$name"
mkdir -p "dist/$name"
cp "$binary" linux/install.sh linux/torqsmith.desktop LICENSE core/viewer/assets/third-party.txt "dist/$name/"
cp core/livery/LICENSE "dist/$name/LICENSE-AGPL.txt"
# The code from other projects in the GTA 6 part keeps its licenses.
(cd core/gta6/vendor && for f in */LICENSE */THIRD_PARTY_NOTICES.md; do printf '\n===== %s =====\n\n' "$f"; cat "$f"; done) > "dist/$name/LICENSE-GTA6.txt"
cp core/viewer/assets/fonts/Inter-LICENSE.txt "dist/$name/LICENSE-Inter.txt"
cp core/viewer/assets/icon.png "dist/$name/torqsmith.png"
chmod +x "dist/$name/torqsmith" "dist/$name/install.sh"
owner=(--uid 0 --gid 0 --uname root --gname root)
[[ "$(uname)" == Linux ]] && owner=(--owner=root:0 --group=root:0)
COPYFILE_DISABLE=1 tar "${owner[@]}" -czf "dist/$name.tar.gz" -C dist "$name"
echo "Done: $PWD/dist/$name.tar.gz"
