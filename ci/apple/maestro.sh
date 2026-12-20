#!/bin/bash
# ci/apple/maestro.sh - the Maestro flows (flows/maestro/*-ios.yaml) on an
# iPhone simulator, on a Mac (.github/workflows/apple.yml, job maestro):
#
#   - starts the stand-in Hearth (from the core's build, .work/apple-core);
#   - builds the app as the UI tests build it (Release with
#     Config/CI.xcconfig) for the simulator and installs it fresh;
#   - runs each flow with ORIGIN, the stand-in's address the flow types in
#     the Server field as a person types theirs, and STANDIN, the same
#     address for the flow's checks of what Hearth stored.
#
# Needs apple/Hearth.xcodeproj (xcodegen generate), the core in
# apple/HearthKit (ci/apple/use-core.sh) and maestro on the PATH. Writes
# to $HN_OUT (default .work/apple-maestro): <flow>/ (its screenshots and
# report), build.log, standin.log.
set -uo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
out=${HN_OUT:-$root/.work/apple-maestro}
mkdir -p "$out"
dd=$root/.work/derived
step() { echo "== $* ($(date +%H:%M:%S))"; }

# The runner image's simulator (macos-26: Xcode 26.6, iOS 26.5), as the
# UI tests use.
ios=26.5
sim="iPhone 17"
udid=$(xcrun simctl list devices available -j |
  jq -r --arg n "$sim" --arg r "com.apple.CoreSimulator.SimRuntime.iOS-${ios//./-}" '.devices[$r][]|select(.name==$n)|.udid' | head -1)
[ -n "$udid" ] || { echo "no simulator $sim on iOS $ios" >&2; xcrun simctl list devices available; exit 2; }
step "booting $sim ($udid)"
xcrun simctl boot "$udid" 2>/dev/null
xcrun simctl bootstatus "$udid" -b >/dev/null
# A new simulator's keyboard opens with its "Speed up your typing" page
# over the keys, and the flows' typing then goes nowhere (both flows
# stopped at sign-in on it, 2026-12-10): marked as seen.
xcrun simctl spawn "$udid" defaults write com.apple.keyboard.preferences DidShowContinuousPathIntroduction -bool true
xcrun simctl spawn "$udid" defaults write com.apple.Preferences DidShowContinuousPathIntroduction -bool true

port=18990
origin="http://127.0.0.1:$port"
chmod +x .work/apple-core/hearth-standin
.work/apple-core/hearth-standin --listen "127.0.0.1:$port" >"$out/standin.log" 2>&1 &
standin=$!
trap 'kill $standin 2>/dev/null' EXIT
for _ in $(seq 1 50); do curl -fsS "$origin/api/v1/sync/hello" >/dev/null 2>&1 && break; sleep 0.1; done

step "build for the simulator"
xcodebuild -project apple/Hearth.xcodeproj -scheme Hearth -configuration Release \
  -destination "platform=iOS Simulator,id=$udid" -xcconfig apple/Config/CI.xcconfig -derivedDataPath "$dd" \
  build >"$out/build.log" 2>&1 || {
  grep -E -A5 'error:|BUILD FAILED' "$out/build.log" | head -80
  exit 1
}
xcrun simctl install "$udid" "$dd/Build/Products/Release-iphonesimulator/Hearth.app"

rc=0
for f in flows/maestro/*-ios.yaml; do
  name=$(basename "$f" .yaml)
  dir=$out/$name
  rm -rf "$dir" && mkdir -p "$dir"
  step "maestro $name"
  args=(-e ORIGIN="$origin" -e STANDIN="$origin")
  # Each invocation runs a single file from its output directory.
  if [ "$name" = pdf-sign-locked-ios ]; then args+=(--config "$root/ci/apple/maestro-pdf.yaml"); fi
  (cd "$dir" && maestro --device "$udid" test "${args[@]}" \
    --test-output-dir "$dir" --format junit --output "$dir/report.xml" "$root/$f") || {
    echo "flow failed: $name" >&2
    xcrun simctl io "$udid" screenshot "$dir/end.png" >/dev/null 2>&1 || true
    rc=1
  }
  if [ "$name" = pdf-sign-locked-ios ]; then
    # Show the setting the driver actually received alongside the result.
    find "$dir" -name device-xctest.log -exec grep -i 'snapshotKeyHonorModalViews configured' {} \;
  fi
done
exit $rc
