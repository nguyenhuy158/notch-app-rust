#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
destination=${1:?Pass a new .app output path}
[[ $destination == *.app ]]
mkdir "$destination"
trap 'rm -rf "$destination"' ERR
contents="$destination/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources"
target_dir=${CARGO_TARGET_DIR:-"$PWD/rust/target"}
cargo build --locked --release --manifest-path rust/Cargo.toml --target-dir "$target_dir"
cp "$target_dir/release/roost-notch" "$contents/MacOS/"
ln -s roost-notch "$contents/MacOS/notch"
cp Resources/Calendar/*.png Resources/Beret/beret-*.png Resources/VanGogh/vangogh-panel.jpg Resources/VanGogh/vangogh-painter.png Resources/VT323-Regular.ttf Resources/OFL-VT323.txt Resources/Beret/PatrickHandSC-Regular.ttf Resources/Beret/OFL-PatrickHandSC.txt Resources/AppIcon.icns Resources/DesktopPet/KuroCat-LICENSE.txt LICENSE "$contents/Resources/"
cp rust/Info.plist "$contents/"
bash scripts/bundle-media-adapter.sh "$destination"
codesign --force --sign - "$contents/Frameworks/MediaRemoteAdapter.framework"
codesign --force --sign - "$destination"
codesign --verify --deep --strict "$destination"
