# ci/apple/desktop-xcode.sh - read by desktop-tests.sh and desktop-live.sh:
# how the test build of Hearth Desktop is made and its UI tests are run.
# Expects $root (the checkout) and $out (the results).

dd=$root/.work/derived-desktop
app="$dd/Build/Products/Release/Hearth Desktop.app"
xcb=(xcodebuild -project apple/Desktop/HearthDesktop.xcodeproj -scheme HearthDesktop -configuration Release
  -destination "platform=macOS,arch=$(uname -m)" -derivedDataPath "$dd"
  ONLY_ACTIVE_ARCH=YES SWIFT_ACTIVE_COMPILATION_CONDITIONS=HEARTH_TEST_SEAMS)

# ui_tests NAME THEME TEST [TEST_RUNNER_X=Y...]: the UI tests TEST (a class,
# or class/test), their log, result bundle and pictures (shots/NAME/).
ui_tests() {
  local name=$1 theme=$2 test=$3 r=0
  shift 3
  # The Mac's UI test runner is sandboxed: it writes its pictures in its
  # own container.
  local shots=$HOME/Library/Containers/com.danvics.hearth.desktop.uitests.xctrunner/Data/tmp/HearthShots
  echo "== $name ($(date +%H:%M:%S))"
  rm -rf "$shots" "$out/results/$name.xcresult"
  env "$@" TEST_RUNNER_HN_SHOTS="$shots" TEST_RUNNER_HN_THEME="$theme" \
    "${xcb[@]}" test-without-building -test-timeouts-enabled YES -default-test-execution-time-allowance 240 \
    -maximum-test-execution-time-allowance 400 -only-testing:"DesktopUITests/$test" \
    -resultBundlePath "$out/results/$name.xcresult" >"$out/logs/$name.log" 2>&1 || r=$?
  grep -E "Test Case .*(passed|failed|skipped)|error:" "$out/logs/$name.log" | sed 's/^/  /' || true
  mkdir -p "$out/shots/$name"
  cp "$shots"/*.png "$out/shots/$name/" 2>/dev/null || true
  [ $r = 0 ] || { echo "  FAILED ($name)"; grep -E -A80 "^sync: no " "$out/logs/$name.log" | head -80 || true; }
  return $r
}
