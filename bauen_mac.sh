#!/bin/bash
# Baut ymshTalk am Mac (Metal) und legt ymshTalk.app nach ~/Applications.
#   ./bauen_mac.sh        bauen und installieren
#   ./bauen_mac.sh test   nur die Tests
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
# .cargo/config.toml nennt Windows-Pfade; gesetzte Variablen haben Vorrang.
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export LIBCLANG_PATH="$(xcode-select -p)/usr/lib"
[ -d "$LIBCLANG_PATH/libclang.dylib" ] || [ -f "$LIBCLANG_PATH/libclang.dylib" ] ||
  LIBCLANG_PATH="$(xcode-select -p)/Toolchains/XcodeDefault.xctoolchain/usr/lib"
export BINDGEN_EXTRA_CLANG_ARGS=""
export MACOSX_DEPLOYMENT_TARGET=12.0 CMAKE_OSX_DEPLOYMENT_TARGET=12.0

if [ "${1:-}" = test ]; then exec cargo test --release --locked; fi
cargo build --release --locked

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
stage="$CARGO_TARGET_DIR/paket/$(date +%Y%m%d-%H%M%S)"
app="$stage/ymshTalk.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$stage/icon.iconset"
cp "$CARGO_TARGET_DIR/release/yumoshTalk" "$app/Contents/MacOS/"
for s in 16 32 128 256 512; do
  sips -z $s $s icons/icon.png --out "$stage/icon.iconset/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) icons/icon.png --out "$stage/icon.iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$stage/icon.iconset" -o "$app/Contents/Resources/icon.icns"
cp Info.plist "$app/Contents/Info.plist"
plist="$app/Contents/Info.plist"
for pair in CFBundleName:ymshTalk CFBundleDisplayName:ymshTalk CFBundleIdentifier:studio.yumosh.talk \
  CFBundleExecutable:yumoshTalk CFBundleIconFile:icon CFBundlePackageType:APPL \
  "CFBundleShortVersionString:$version" "CFBundleVersion:$version" LSMinimumSystemVersion:12.0; do
  plutil -insert "${pair%%:*}" -string "${pair#*:}" "$plist"
done
plutil -insert NSHighResolutionCapable -bool true "$plist"
codesign --force --sign - "$app"

# Eine vorhandene Fassung wird beiseitegelegt, nicht gelöscht.
mkdir -p "$HOME/Applications"
if [ -e "$HOME/Applications/ymshTalk.app" ]; then
  mv "$HOME/Applications/ymshTalk.app" "$stage/vorher.app"
fi
ditto "$app" "$HOME/Applications/ymshTalk.app"
echo "Fertig: $HOME/Applications/ymshTalk.app ($version)"
