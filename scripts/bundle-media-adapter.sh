#!/bin/bash
set -euo pipefail
APP=${1:?app bundle path required}
MRA_SRC=Vendor/MediaRemoteAdapter
MRA_FW="${MRA_BUILD_DIR:-.build/mediaremote}/MediaRemoteAdapter.framework"
MRA_BIN="$MRA_FW/Versions/A/MediaRemoteAdapter"
if [ ! -f "$MRA_BIN" ] || [ -n "$(find "$MRA_SRC/src" "$MRA_SRC/include" -newer "$MRA_BIN" -print -quit)" ]; then
  rm -rf "$MRA_FW"
  mkdir -p "$MRA_FW/Versions/A/Resources"
  clang -dynamiclib -fobjc-arc -fvisibility=default -O2 -mmacosx-version-min=14.0 \
    -I "$MRA_SRC/include" -I "$MRA_SRC/src" \
    "$MRA_SRC"/src/adapter/*.m "$MRA_SRC"/src/private/*.m "$MRA_SRC"/src/utility/*.m \
    -framework Foundation -framework AppKit -framework UniformTypeIdentifiers -framework ImageIO -framework CoreServices \
    -install_name @rpath/MediaRemoteAdapter.framework/Versions/A/MediaRemoteAdapter \
    -o "$MRA_BIN"
  cat > "$MRA_FW/Versions/A/Resources/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleExecutable</key><string>MediaRemoteAdapter</string>
  <key>CFBundleIdentifier</key><string>io.github.letoan1.roost.MediaRemoteAdapter</string>
  <key>CFBundlePackageType</key><string>FMWK</string>
  <key>CFBundleShortVersionString</key><string>0.7.7</string>
  <key>CFBundleVersion</key><string>0.7.7</string>
</dict></plist>
PLIST
  ln -sfn A "$MRA_FW/Versions/Current"
  ln -sfn Versions/Current/MediaRemoteAdapter "$MRA_FW/MediaRemoteAdapter"
  ln -sfn Versions/Current/Resources "$MRA_FW/Resources"
fi
mkdir -p "$APP/Contents/Frameworks"
cp -R "$MRA_FW" "$APP/Contents/Frameworks/"
cp "$MRA_SRC/mediaremote-adapter.pl" "$APP/Contents/Resources/mediaremote-adapter.pl"
cp "$MRA_SRC/LICENSE" "$APP/Contents/Resources/LICENSE-mediaremote-adapter.txt"

