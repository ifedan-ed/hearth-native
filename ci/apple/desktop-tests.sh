#!/bin/bash
# ci/apple/desktop-tests.sh - Hearth Desktop's Mac screens (the menu bar
# panel, the sync window, Settings' Sync pane) on a Mac
# (.github/workflows/desktop-mac.yml):
#
#   - builds the app and its UI tests once (build-for-testing, Release with
#     Config/CI-desktop.xcconfig: CI's test settings, outside the sandbox);
#   - runs the sync flows (SyncUITests.swift) light and dark, as
#     ui-tests.sh mac does: the Mac has no Dynamic Type (SwiftUI's
#     dynamicTypeSize changes nothing there; a run at accessibility5 drew
#     the same pixels), so there is no larger-text look; the app starts
#     the stand-in sync service
#     (hearth-sync-standin from the core's build, .work/apple-core) in each
#     test's scene;
#   - after each look, the whole screen as the system took it.
#
# Needs apple/Hearth.xcodeproj (xcodegen generate) and the core in
# apple/HearthKit (ci/apple/use-core.sh). Writes to $HN_OUT (default
# .work/desktop-mac): shots/*.png, results/*.xcresult, logs/*.log.
set -uo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
out=${HN_OUT:-$root/.work/desktop-mac}
mkdir -p "$out/shots" "$out/results" "$out/logs"
dd=$root/.work/derived-desktop
standin=$root/.work/apple-core/hearth-sync-standin
[ -x "$standin" ] || { echo "no $standin (ci/apple/build-core.sh, ci/apple/use-core.sh)" >&2; exit 2; }
step() { echo "== $* ($(date +%H:%M:%S))"; }

xcb=(xcodebuild -project apple/Hearth.xcodeproj -scheme Hearth -configuration Release
  -destination "platform=macOS,arch=arm64" -xcconfig apple/Config/CI-desktop.xcconfig -derivedDataPath "$dd")
step "build for testing"
"${xcb[@]}" build-for-testing >"$out/logs/build.log" 2>&1 || {
  grep -E -A5 'error:|BUILD FAILED' "$out/logs/build.log" | head -80
  exit 1
}
# The iPhone's build is untouched by the desktop: the Mac app alone links
# its library and carries its icons.
app="$dd/Build/Products/Release/Hearth.app"
echo "Mac app: $(du -sk "$app" | cut -f1) KB; desktop symbols: $(nm -gU "$app/Contents/MacOS/Hearth" | grep -c 'uniffi_hearth_desktop_fn')"

tests=(testSyncSignIn testSyncSignInEnds testSyncPanelSyncing testSyncPanelPaused testSyncPanelOffline
  testSyncLargeRemoval testSyncStopped testSyncItemsNotSynced testSyncConflicts testSyncSettings)
only=()
for t in "${tests[@]}"; do only+=("-only-testing:HearthUITests/HearthUITests/$t"); done

# The Mac's UI test runner is sandboxed: it writes its screenshots in its
# own container (as ci/apple/ui-tests.sh mac), copied out after each look.
shots=$HOME/Library/Containers/com.danvics.hearth.uitests.xctrunner/Data/tmp/HearthShots

rc=0
for look in light:default dark:default; do
  theme=${look%%:*} text=${look##*:}
  name="mac-$theme-$text"
  step "sync UI tests ($name)"
  rm -rf "$shots"
  env TEST_RUNNER_HN_SYNC_STANDIN="$standin" TEST_RUNNER_HN_SHOTS="$shots" TEST_RUNNER_HN_DEVICE=mac \
    TEST_RUNNER_HN_THEME="$theme" TEST_RUNNER_HN_TEXT="$text" \
    "${xcb[@]}" test-without-building -test-timeouts-enabled YES -default-test-execution-time-allowance 240 \
    -maximum-test-execution-time-allowance 300 "${only[@]}" -resultBundlePath "$out/results/$name.xcresult" \
    >"$out/logs/$name.log" 2>&1
  r=$?
  grep -E "Test Case .*(passed|failed|skipped)|error:" "$out/logs/$name.log" | sed 's/^/  /'
  [ $r = 0 ] || { echo "  FAILED ($name)"; rc=1; grep -A60 "^sync: no panel" "$out/logs/$name.log" | head -80; }
  if [ -d "$shots" ]; then cp "$shots"/*.png "$out/shots/" 2>/dev/null
  else echo "  no $shots; the containers: $(ls "$HOME/Library/Containers" | grep -i hearth | tr '\n' ' ')"; fi
  screencapture -x "$out/shots/end-$name.png"
done
cp "$HOME"/Library/Logs/DiagnosticReports/Hearth* "$out/logs/" 2>/dev/null
ls "$out/shots" | sed 's/^/  /'
exit $rc
