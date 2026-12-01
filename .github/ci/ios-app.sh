#!/bin/bash
# Puts the iOS player together as GEX.app: ios-app.sh <gex-ios program> <out folder>
# Export swaps in the game's name, id, turning and icons (the icons here are stand-ins).
set -euo pipefail
exe="$1"; out="$2"
app="$out/GEX.app"
rm -rf "$app"; mkdir -p "$app"
cp "$exe" "$app/gex-ios"
cp crates/gex-ios/app/Info.plist "$app/Info.plist"
icon=crates/gex-editor/assets/game-icon.png
for spec in "AppIcon60x60@2x.png 120" "AppIcon76x76@2x.png 152" "AppIcon83.5x83.5@2x.png 167"; do
  set -- $spec
  sips -z "$2" "$2" "$icon" --out "$app/$1" >/dev/null
done
