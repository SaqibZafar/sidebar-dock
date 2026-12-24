#!/bin/bash
# Builds "Sidebar Dock.app" and a disk image with it, for Intel Macs, into mac/out. Run it on a Mac.
set -euo pipefail
cd "$(dirname "$0")"
export MACOSX_DEPLOYMENT_TARGET=11.0
# Keeps this Mac's folder names out of the program.
export RUSTFLAGS="--remap-path-prefix=$HOME=~ --remap-path-prefix=$(cd .. && pwd)=sidebar-dock"
target=x86_64-apple-darwin
cargo build --release --locked --target "$target"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)

rm -rf ./out
mkdir -p out/dmg
app="out/dmg/Sidebar Dock.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "target/$target/release/SidebarDock" "$app/Contents/MacOS/"
sed "s/VERSION/$version/" Info.plist > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"

logo="../packaging/Assets/Square44x44Logo.targetsize-256_altform-unplated.png"
set=out/AppIcon.iconset; mkdir -p "$set"
for s in 16 32 128; do
  sips -z $s $s "$logo" --out "$set/icon_${s}x${s}.png" >/dev/null
  sips -z $((s*2)) $((s*2)) "$logo" --out "$set/icon_${s}x${s}@2x.png" >/dev/null
done
sips -z 256 256 "$logo" --out "$set/icon_256x256.png" >/dev/null
iconutil -c icns "$set" -o "$app/Contents/Resources/AppIcon.icns"

# Signed without an Apple developer account: macOS can check the app is whole, but not who made it.
codesign --force --sign - "$app"
codesign --verify --strict "$app"

ln -s /Applications out/dmg/Applications
hdiutil create -volname "Sidebar Dock" -srcfolder out/dmg -ov -format UDZO "out/SidebarDock-$version-Intel.dmg" >/dev/null
ls -l out/*.dmg "$app/Contents/MacOS/SidebarDock"
