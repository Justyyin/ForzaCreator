#!/bin/bash
# Builds "dist/ForzaCreator.app". Needs Rust (https://rustup.rs) and the Xcode Command Line Tools.
set -euo pipefail
cd "$(dirname "$0")/.."

# Cargo cannot build inside a path that contains ":".
if [[ -z "${CARGO_TARGET_DIR:-}" && "$PWD" == *:* ]]; then
    export CARGO_TARGET_DIR="$HOME/Library/Caches/forzacreator-build"
    echo "The folder path contains ':', building in $CARGO_TARGET_DIR"
fi
# Folders of this computer do not belong in the program.
home="${CARGO_HOME:-$HOME/.cargo}"
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/home"$'\x1f'"--remap-path-prefix=$PWD=/forzacreator"$'\x1f'"--remap-path-prefix=$home=/cargo"
export MACOSX_DEPLOYMENT_TARGET=12.0
# One app for Apple and Intel processors, when Rust has both targets:
# rustup target add aarch64-apple-darwin x86_64-apple-darwin
out="${CARGO_TARGET_DIR:-target}"
binaries=()
targets=$(rustup target list --installed 2>/dev/null | grep apple-darwin || true)
if [[ $(wc -l <<< "$targets") -ge 2 ]]; then
    for target in $targets; do
        cargo build --release --locked -p forzacreator-mac --target "$target"
        binaries+=("$out/$target/release/forzacreator")
    done
else
    cargo build --release --locked -p forzacreator-mac
    binaries+=("$out/release/forzacreator")
fi

app="dist/ForzaCreator.app"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# A running copy keeps its old files this way.
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create "${binaries[@]}" -output "$app/Contents/MacOS/forzacreator"
cp LICENSE core/viewer/assets/third-party.txt "$app/Contents/Resources/"
cp core/livery/LICENSE "$app/Contents/Resources/LICENSE-AGPL.txt"
cp core/viewer/assets/fonts/Inter-LICENSE.txt "$app/Contents/Resources/LICENSE-Inter.txt"
sed "s/@VERSION@/$version/g" mac/Info.plist > "$app/Contents/Info.plist"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/icon.iconset"
for size in 16 32 128 256 512; do
    sips -z $size $size core/viewer/assets/icon.png --out "$work/icon.iconset/icon_${size}x${size}.png" > /dev/null
    sips -z $((size * 2)) $((size * 2)) core/viewer/assets/icon.png --out "$work/icon.iconset/icon_${size}x${size}@2x.png" > /dev/null
done
iconutil -c icns "$work/icon.iconset" -o "$app/Contents/Resources/icon.icns"

# Signed only for this Mac. Passing the app on without a warning needs an Apple developer certificate.
codesign --force --sign - "$app"
# The package for a release; the updater of the app looks for this name.
rm -f dist/ForzaCreator-macos.zip
ditto -c -k --keepParent "$app" dist/ForzaCreator-macos.zip
echo "Done: $PWD/$app and ForzaCreator-macos.zip"
