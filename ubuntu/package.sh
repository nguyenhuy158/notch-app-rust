#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
out=${1:-"$root/target/debian"}
mkdir -p "$out"
out=$(CDPATH= cd -- "$out" && pwd)
cd "$root"
cargo build --release --locked
version=$(awk -F '"' '$1 == "version = " {print $2; exit}' Cargo.toml)
arch=$(dpkg --print-architecture)
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
install -Dm755 "${CARGO_TARGET_DIR:-target}/release/notch" "$stage/usr/bin/notch"
app=io.github.nguyenhuy158.Notch
install -Dm644 "$app.desktop" "$stage/usr/share/applications/$app.desktop"
install -Dm644 ../Resources/AppIcon-source.png "$stage/usr/share/pixmaps/$app.png"
install -Dm644 ../Resources/VT323-Regular.ttf "$stage/usr/share/fonts/truetype/notch/VT323-Regular.ttf"
install -Dm644 ../Resources/OFL-VT323.txt "$stage/usr/share/doc/notch/OFL-VT323.txt"
install -Dm644 ../Resources/DesktopPet/KuroCat-LICENSE.txt "$stage/usr/share/doc/notch/KuroCat-LICENSE.txt"
for sprite in ../Resources/Calendar/*.png; do
    install -Dm644 "$sprite" "$stage/usr/share/notch/calendar/${sprite##*/}"
done
for stamp in ../Resources/Beret/beret-*.png; do
    install -Dm644 "$stamp" "$stage/usr/share/notch/beret/${stamp##*/}"
done
install -Dm644 ../Resources/Beret/PatrickHandSC-Regular.ttf "$stage/usr/share/fonts/truetype/notch/PatrickHandSC-Regular.ttf"
install -Dm644 ../Resources/Beret/OFL-PatrickHandSC.txt "$stage/usr/share/doc/notch/OFL-PatrickHandSC.txt"
extension=notch-placement@nguyenhuy158.github.io
for item in extension.js metadata.json; do
    install -Dm644 "gnome-shell/$item" "$stage/usr/share/gnome-shell/extensions/$extension/$item"
done
chmod 0755 "$stage"
install -Dm644 ../LICENSE "$stage/usr/share/doc/notch/copyright"
mkdir "$stage/DEBIAN"
cat > "$stage/DEBIAN/control" <<EOF
Package: notch
Version: $version
Architecture: $arch
Maintainer: Notch contributors <nguyenhuy158@users.noreply.github.com>
Depends: libsecret-tools, libwnck-3-0, libglib2.0-bin, curl, opencv-data, evolution-data-server, libecal-2.0-3, libgstreamer1.0-0, gstreamer1.0-plugins-base, gstreamer1.0-plugins-good, gstreamer1.0-gtk3, pulseaudio-utils, libgtk-3-0t64 | libgtk-3-0, libglib2.0-0t64 | libglib2.0-0, libatk1.0-0t64 | libatk1.0-0
Recommends: adwaita-icon-theme, librsvg2-common, gnome-sushi
Suggests: xdg-utils
Section: utils
Priority: optional
Description: A Rust desktop notch for Ubuntu
 An expandable top-center GTK desktop panel with GNOME Shell placement.
EOF
dpkg-deb --root-owner-group --build "$stage" "$out/notch_${version}_${arch}.deb"
