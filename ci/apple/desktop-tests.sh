#!/bin/bash
# ci/apple/desktop-tests.sh build|screens - Hearth Desktop's tests on a Mac
# (.github/workflows/desktop-mac.yml):
#
#   build    the app with its test settings (HEARTH_TEST_SEAMS) and its UI
#            tests, once for both runs; the sync service at
#            .work/hearth-sync goes into the bundle when it is there
#            (ci/apple/build-sync.sh), for the live run
#   screens  every screen against the stand-in sync service
#            (SyncScreenTests), light and dark (the Mac has no Dynamic Type)
#
# The live run is ci/apple/desktop-live.sh. Needs ci/apple/build-desktop.sh
# and apple/Desktop/HearthDesktop.xcodeproj (xcodegen generate). Writes to
# .work/desktop-mac: shots/*.png, results/*.xcresult, logs/*.log.
set -uo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
out=$root/.work/desktop-mac
mkdir -p "$out/shots" "$out/results" "$out/logs"
. ci/apple/desktop-xcode.sh

case "${1:-}" in
build)
  sync=
  [ ! -x "$root/.work/hearth-sync" ] || sync=$root/.work/hearth-sync
  "${xcb[@]}" HEARTH_SYNC_PROGRAM="$sync" build-for-testing >"$out/logs/build.log" 2>&1 || {
    grep -E -A5 'error:|BUILD FAILED' "$out/logs/build.log" | head -80
    exit 1
  }
  grep 'warning:' "$out/logs/build.log" | sort -u | head -30
  codesign --verify --deep --strict --verbose=2 "$app"
  ;;
screens)
  standin=$root/.work/desktop-core/hearth-sync-standin
  [ -x "$standin" ] || { echo "no $standin (ci/apple/build-desktop.sh)" >&2; exit 2; }
  rc=0
  for theme in light dark; do
    ui_tests "screens-$theme" "$theme" SyncScreenTests TEST_RUNNER_HN_SYNC_STANDIN="$standin" || rc=1
    screencapture -x "$out/shots/screens-$theme/end.png"
  done
  # The stand-in services each test left.
  pkill -f "^$standin " || true
  exit $rc
  ;;
*) sed -n '2,15p' "$0" >&2; exit 2 ;;
esac
