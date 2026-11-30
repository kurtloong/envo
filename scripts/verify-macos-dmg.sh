#!/usr/bin/env bash
set -euo pipefail

dmg=${1:?expected a DMG}
arch=${2:?expected arm64 or x86_64}
mount_dir=$(mktemp -d)
trap 'rmdir "$mount_dir"' EXIT
hdiutil attach -readonly -nobrowse -mountpoint "$mount_dir" "$dmg" >/dev/null
trap 'hdiutil detach "$mount_dir" >/dev/null && rmdir "$mount_dir"' EXIT
app="$mount_dir/Envo.app"
binary=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$app/Contents/Info.plist")
lipo "$app/Contents/MacOS/$binary" -verify_arch "$arch"
codesign --verify --strict --deep --verbose=2 "$app"

if [[ ${3:-} == --distribution ]]; then
  codesign --verify --strict -R '=anchor apple generic and certificate leaf[field.1.2.840.113635.100.6.1.13] exists' "$app"
  xcrun stapler validate "$app"
  xcrun stapler validate "$dmg"
  spctl --assess --type execute --verbose=2 "$app"
  spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
fi
