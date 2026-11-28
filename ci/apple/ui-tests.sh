#!/bin/bash
# ci/apple/ui-tests.sh DEVICE - the Apple full lane on one device, on a Mac
# (.github/workflows/apple.yml, job full): DEVICE is iphone, ipad or mac.
#
#   - starts the stand-in Hearth (from the core's build, .work/apple-core);
#   - builds the app and its UI tests once (build-for-testing);
#   - runs the UI tests in each theme and text size: on the simulators
#     light and dark at the default and the largest accessibility size,
#     on the Mac light and dark (the Mac has no Dynamic Type for apps);
#     the speed budgets in the first run only;
#   - after each run, the whole screen as the system took it (simctl io /
#     screencapture), so a run that failed early still leaves a picture;
#   - reads the budgets the app logged and fails when one is missed
#     (plan 5.4: never loosened).
#
# Needs apple/Hearth.xcodeproj (xcodegen generate) and the core in
# apple/HearthKit (ci/apple/use-core.sh). Writes to $HN_OUT (default
# .work/apple-ui): shots/*.png, results/*.xcresult, logs/*.log,
# budgets-DEVICE.txt. LIVE=1 runs the live check instead (testLive, with
# HN_LIVE_ORIGIN, HN_LIVE_USER, HN_LIVE_PASSWORD; no screenshots kept).
set -uo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
device=${1:?usage: ci/apple/ui-tests.sh iphone|ipad|mac}
out=${HN_OUT:-$root/.work/apple-ui}
mkdir -p "$out/shots" "$out/results" "$out/logs"
dd=$root/.work/derived
step() { echo "== $* ($(date +%H:%M:%S))"; }

# The simulators of the runner image (macos-26: Xcode 26.6, iOS 26.5).
ios=26.5
case "$device" in
  iphone) sim="iPhone 17" ;;
  ipad) sim="iPad Air 11-inch (M4)" ;;
  mac) sim= ;;
  *) echo "unknown device $device" >&2; exit 2 ;;
esac
if [ -n "$sim" ]; then
  udid=$(xcrun simctl list devices available -j |
    jq -r --arg n "$sim" --arg r "com.apple.CoreSimulator.SimRuntime.iOS-${ios//./-}" '.devices[$r][]|select(.name==$n)|.udid' | head -1)
  [ -n "$udid" ] || { echo "no simulator $sim on iOS $ios" >&2; xcrun simctl list devices available; exit 2; }
  destination="platform=iOS Simulator,id=$udid"
  step "booting $sim ($udid)"
  xcrun simctl boot "$udid" 2>/dev/null
  xcrun simctl bootstatus "$udid" -b >/dev/null
  configs="light:default dark:default light:xxxl dark:xxxl"
else
  destination="platform=macOS,arch=arm64"
  configs="light:default dark:default"
fi

port=18990
origin="http://127.0.0.1:$port"
"$root/.work/apple-core/hearth-standin" --listen "127.0.0.1:$port" >"$out/logs/standin.log" 2>&1 &
standin=$!
trap 'kill $standin 2>/dev/null' EXIT
for _ in $(seq 1 50); do curl -fsS "$origin/api/v1/sync/hello" >/dev/null 2>&1 && break; sleep 0.1; done

xcb=(xcodebuild -project apple/Hearth.xcodeproj -scheme Hearth -configuration Debug
  -destination "$destination" -xcconfig apple/Config/CI.xcconfig -derivedDataPath "$dd")
step "build for testing ($device)"
"${xcb[@]}" build-for-testing >"$out/logs/build-$device.log" 2>&1 || {
  grep -E -A5 'error:|BUILD FAILED' "$out/logs/build-$device.log" | head -80
  exit 1
}

rc=0
# run NAME VAR=VALUE... : one test run; TEST_RUNNER_X reaches the test
# process as X. $only limits the tests (xcodebuild -only-testing).
only=()
run() {
  local name=$1; shift
  step "UI tests $name"
  env "$@" "${xcb[@]}" test-without-building ${only[@]+"${only[@]}"} -resultBundlePath "$out/results/$name.xcresult" \
    >"$out/logs/$name.log" 2>&1
  local r=$?
  grep -E "Test Case .*(passed|failed|skipped)|error:|measured \[" "$out/logs/$name.log" | sed 's/^/  /'
  [ $r = 0 ] || { echo "  FAILED ($name)"; rc=1; }
}

if [ "${LIVE:-}" = 1 ]; then
  only=(-only-testing:HearthUITests/HearthUITests/testLive)
  run "live-$device" TEST_RUNNER_HN_LIVE_ORIGIN="$HN_LIVE_ORIGIN" TEST_RUNNER_HN_LIVE_USER="$HN_LIVE_USER" \
    TEST_RUNNER_HN_LIVE_PASSWORD="$HN_LIVE_PASSWORD" TEST_RUNNER_HN_DEVICE="$device"
  rm -rf "$out/shots" "$out/results"
  exit $rc
fi

first=1
since=$(date "+%Y-%m-%d %H:%M:%S")
for c in $configs; do
  theme=${c%%:*} text=${c##*:}
  if [ -n "$sim" ]; then
    xcrun simctl ui "$udid" appearance "$theme"
  fi
  run "$device-$theme-$text" TEST_RUNNER_HN_STANDIN_ORIGIN="$origin" TEST_RUNNER_HN_SHOTS="$out/shots" \
    TEST_RUNNER_HN_DEVICE="$device" TEST_RUNNER_HN_THEME="$theme" TEST_RUNNER_HN_TEXT="$text" \
    TEST_RUNNER_HN_BUDGETS="$first"
  first=0
  if [ -n "$sim" ]; then
    xcrun simctl io "$udid" screenshot "$out/shots/end-$device-$theme-$text.png" >/dev/null 2>&1
  else
    screencapture -x "$out/shots/end-$device-$theme-$text.png"
  fi
done

step "budgets ($device)"
predicate='subsystem == "com.danvics.hearth" AND category == "budget"'
if [ -n "$sim" ]; then
  xcrun simctl spawn "$udid" log show --start "$since" --predicate "$predicate" --style compact
else
  log show --start "$since" --predicate "$predicate" --style compact
fi >"$out/logs/budget-$device.log" 2>&1
# Plan 5.4: 400 ms on the phones (and the iPad), 300 ms on the desktops.
cold_budget=400
[ "$device" = mac ] && cold_budget=300
python3 - "$out/logs/budget-$device.log" "$device" "$cold_budget" >"$out/budgets-$device.txt" <<'PY'
import re, statistics, sys
log, device, cold_budget = sys.argv[1], sys.argv[2], float(sys.argv[3])
cold, big = [], []
for line in open(log, errors="replace"):
    m = re.search(r"budget cold-start-files ms=([\d.]+)", line)
    if m: cold.append(float(m.group(1)))
    m = re.search(r"budget folder-first-rows entries=10000 ms=([\d.]+)", line)
    if m: big.append(float(m.group(1)))
ok = True
for name, values, budget in (("cold start to Files from the cache", cold, cold_budget),
                             ("first rows of 10,000 entries from the cache", big, 50.0)):
    if not values:
        print(f"{device}: {name}: no measurement"); ok = False; continue
    med = statistics.median(values)
    verdict = "within" if med <= budget else "OVER"
    ok &= med <= budget
    print(f"{device}: {name}: median {med:.1f} ms of {len(values)} ({', '.join(f'{v:.1f}' for v in values)}); budget {budget:.0f} ms: {verdict}")
sys.exit(0 if ok else 1)
PY
budgets=$?
cat "$out/budgets-$device.txt"
[ $budgets = 0 ] || rc=1
ls "$out/shots" | sed 's/^/  /'
exit $rc
