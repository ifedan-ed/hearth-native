#!/bin/bash
# ci/apple/desktop-dmg.sh - Hearth Desktop for the Mac as a person gets it:
# a universal release build with the sync service in it (.work/hearth-sync,
# ci/apple/build-sync.sh), in a disk image beside a link to Applications.
# Signed ad hoc, not notarised: a Mac that downloaded it opens it only once
# the person allowed it (System Settings, Privacy & Security, Open Anyway).
# Writes .work/desktop-mac/Hearth-Desktop.dmg.
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
out=$root/.work/desktop-mac dd=$root/.work/derived-desktop-release
mkdir -p "$out/logs"
[ -x .work/hearth-sync ] || { echo "no .work/hearth-sync (ci/apple/build-sync.sh)" >&2; exit 2; }
xcodebuild -project apple/Desktop/HearthDesktop.xcodeproj -scheme HearthDesktop -configuration Release \
  -destination 'generic/platform=macOS' -derivedDataPath "$dd" HEARTH_SYNC_PROGRAM="$root/.work/hearth-sync" \
  build >"$out/logs/release.log" 2>&1 || { grep -E -A5 'error:|BUILD FAILED' "$out/logs/release.log" | head -80; exit 1; }
app="$dd/Build/Products/Release/Hearth Desktop.app"
for program in "Hearth Desktop" hearth-sync-agent hearth-sync; do lipo -info "$app/Contents/MacOS/$program"; done
plutil -lint "$app/Contents/Library/LaunchAgents/"*.plist
codesign --verify --deep --strict --verbose=2 "$app"
image=$(mktemp -d)
ditto "$app" "$image/Hearth Desktop.app"
ln -s /Applications "$image/Applications"
rm -f "$out/Hearth-Desktop.dmg"
hdiutil create -quiet -volname "Hearth Desktop" -srcfolder "$image" -fs HFS+ -format UDZO "$out/Hearth-Desktop.dmg"
rm -rf "$image"
ls -l "$out/Hearth-Desktop.dmg"
shasum -a 256 "$out/Hearth-Desktop.dmg"
