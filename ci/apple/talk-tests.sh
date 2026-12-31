#!/bin/bash
# ci/apple/talk-tests.sh DEVICE - Hearth Talk's UI tests on one simulator
# (.github/workflows/apple.yml, job talk): DEVICE is iphone or ipad.
#
#   - starts the stand-in Hearth (from the core's build, .work/apple-core),
#     which signs the flows in; the chats are the samples
#     (HEARTH_TEST_TALK=samples, TalkUITests);
#   - builds Talk and its UI tests once (build-for-testing), optimised,
#     with the test settings of Config/CI.xcconfig, and Hearth beside it
#     (testHandoff signs Talk in through Hearth's app);
#   - runs them light and dark, at the default and the largest text size,
#     a fresh stand-in for each, and keeps the screen at the end of each;
#   - samples the app when it stalls (watch_stalls: logs/stall-*);
#   - keeps the app's crash reports beside the screenshots, the crashing
#     thread's frames in the log (crash_reports: shots/talk-crash-*).
#
# A narrower run, for diagnosis (ci/eas-run.sh passes them to the EAS
# talk-iphone and talk-ipad jobs): HN_UI_MODES the modes ("light:default
# light:xxxl"), HN_UI_TESTS the tests' names ("testChat testStandinChat").
# HN_UI_REPEAT=N runs each test N times in a mode, to judge a flake.
# Unset: every mode and every test, as always (the empty list is spelled
# ${ui_only[@]+...} for macOS's bash 3.2 under set -u). Hearth is
# installed beside Talk only when testHandoff, the one test that opens
# it, is in the run (its build is ten minutes of a narrowed run).
#
# Needs apple/Hearth.xcodeproj (xcodegen generate) and the core in
# apple/HearthKit (ci/apple/use-core.sh). Writes to $HN_OUT (default
# .work/talk-ui): shots/*.png, results/*.xcresult, logs/*.log.
set -uo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
device=${1:?usage: ci/apple/talk-tests.sh iphone|ipad}
out=${HN_OUT:-$root/.work/talk-ui}
mkdir -p "$out/shots" "$out/results" "$out/logs"
dd=$root/.work/derived-talk
step() { echo "== $* ($(date +%H:%M:%S))"; }

# The simulators of the runner image (macos-26: Xcode 26.6, iOS 26.5).
# HN_SIM and HN_IOS name another iPhone (.github/workflows/duo.yml).
ios=${HN_IOS:-26.5}
case "$device" in
  iphone) sim=${HN_SIM:-iPhone 17} ;;
  ipad) sim="iPad Air 11-inch (M4)" ;;
  *) echo "unknown device $device" >&2; exit 2 ;;
esac
udid=$(xcrun simctl list devices available -j |
  jq -r --arg n "$sim" --arg r "com.apple.CoreSimulator.SimRuntime.iOS-${ios//./-}" '.devices[$r][]|select(.name==$n)|.udid' | head -1)
[ -n "$udid" ] || { echo "no simulator $sim on iOS $ios" >&2; exit 2; }
step "booting $sim ($udid)"
xcrun simctl boot "$udid" 2>/dev/null
xcrun simctl bootstatus "$udid" -b >/dev/null
# The microphone for the voice note's tests (testVoiceLock): granted, as a
# person would when asked; the system's prompt would stand over the chat.
# The camera for the video call's (testOwnCallNeverRings). Granted again for
# each mode: the last test of one refuses the microphone
# (testZMicrophoneIsAskedForAtSignIn).
allow() { for p in microphone camera; do xcrun simctl privacy "$udid" grant "$p" com.danvics.hearth.talk 2>/dev/null || true; done; }

# Apple's usual status bar for the App Store's pictures (testStoreShots).
[ "${TEST_RUNNER_HN_STORE:-}" != 1 ] || xcrun simctl status_bar "$udid" override --time "9:41" --dataNetwork wifi \
  --wifiMode active --wifiBars 3 --cellularMode active --cellularBars 4 --batteryState charged --batteryLevel 100

port=18992
origin="http://127.0.0.1:$port"
standin=
fresh_standin() {
  [ -n "$standin" ] && { kill "$standin" 2>/dev/null; wait "$standin" 2>/dev/null; }
  "$root/.work/apple-core/hearth-standin" --listen "127.0.0.1:$port" >>"$out/logs/standin.log" 2>&1 &
  standin=$!
  for _ in $(seq 1 50); do curl -fsS "$origin/api/v1/sync/hello" >/dev/null 2>&1 && break; sleep 0.1; done
}
fresh_standin
trap 'kill $standin 2>/dev/null' EXIT

xcb=(xcodebuild -project apple/Hearth.xcodeproj -scheme Talk -configuration Release
  -destination "platform=iOS Simulator,id=$udid" -xcconfig apple/Config/CI.xcconfig -derivedDataPath "$dd")
step "build for testing ($device)"
"${xcb[@]}" build-for-testing >"$out/logs/build-$device.log" 2>&1 || {
  grep -E -A5 'error:|BUILD FAILED' "$out/logs/build-$device.log" | head -80
  exit 1
}

ui_only=()
[ -n "${HN_UI_REPEAT:-}" ] && ui_only+=(-test-iterations "$HN_UI_REPEAT")
for t in ${HN_UI_TESTS:-}; do ui_only+=("-only-testing:TalkUITests/TalkUITests/$t"); done
# The live case has its own job and needs temporary accounts. Running it
# here would only add a skipped case to every stand-in run.
if [ -z "${HN_UI_TESTS:-}" ]; then ui_only+=("-only-testing:TalkUITests/TalkUITests"); fi
if [ -z "${HN_UI_TESTS:-}" ] || [[ " $HN_UI_TESTS " == *" testHandoff "* ]]; then
  step "Hearth beside Talk ($device)"
  xcodebuild -project apple/Hearth.xcodeproj -scheme Hearth -configuration Release -destination "platform=iOS Simulator,id=$udid" \
    -xcconfig apple/Config/CI.xcconfig -derivedDataPath "$dd" build >"$out/logs/build-hearth-$device.log" 2>&1 || {
    grep -E -A5 'error:|BUILD FAILED' "$out/logs/build-hearth-$device.log" | head -40
    exit 1
  }
  xcrun simctl install "$udid" "$dd/Build/Products/Release-iphonesimulator/Hearth.app"
fi

# A stalled app leaves a record of where it stopped. While a mode's tests
# run, a log that has not grown for 20 s (XCTest prints at least once a
# second while it waits; its own wait for the app to go idle is 60 s) has
# Talk's process (HearthTalk; the simulator's apps are this Mac's
# processes) sampled from the host for 3 s, at most three times a mode:
# logs/stall-MODE-N.txt (its CPU and state) and stall-MODE-N-sample.txt
# (every thread's stacks; the main thread's name the loop or the wait),
# with the screen at that moment in shots/talk-stall-MODE-N.png. The
# xxxl freeze of 2026-12-05 was found so (docs/progress.md).
# A test that fails has the app sampled at once too: a screen that no
# longer changes while the app answers the test is seen only so.
watch_stalls() {
  local log=$1 name=$2 last=-1 quiet=0 n=0 size pid errors=0 now
  while [ $n -lt 3 ]; do
    sleep 5
    size=$(stat -f %z "$log" 2>/dev/null || echo 0)
    if [ "$size" = "$last" ]; then quiet=$((quiet + 5)); else quiet=0; last=$size; fi
    now=$(grep -c 'error: -\[' "$log" 2>/dev/null); now=${now:-0}
    [ $quiet -ge 20 ] || [ "$now" -gt "$errors" ] || continue
    errors=$now
    quiet=0
    pid=$(pgrep -f '/HearthTalk\.app/HearthTalk( |$)' | head -1)
    [ -n "$pid" ] || continue
    n=$((n + 1))
    {
      ps -o pid,stat,%cpu,command -p "$pid"
      sample "$pid" 3 -file "$out/logs/stall-$name-$n-sample.txt"
    } >"$out/logs/stall-$name-$n.txt" 2>&1
    xcrun simctl io "$udid" screenshot "$out/shots/talk-stall-$name-$n.png" >/dev/null 2>&1
  done
}

# crash_reports NAME: the app's crash reports written during mode NAME
# (a simulator's are written on the host), moved beside the screenshots
# as talk-crash-NAME-N.ips, with each one's crashing thread's first frames
# in the log.
crash_reports() {
  local name=$1 n=0 f
  for f in "$HOME"/Library/Logs/DiagnosticReports/HearthTalk*.ips; do
    [ -f "$f" ] || continue
    n=$((n + 1))
    mv "$f" "$out/shots/talk-crash-$name-$n.ips"
    echo "  the app crashed: talk-crash-$name-$n.ips"
    python3 - "$out/shots/talk-crash-$name-$n.ips" <<'PY' 2>/dev/null | sed 's/^/    /'
import json, sys
report = json.loads(open(sys.argv[1]).read().partition("\n")[2])
print(report.get("exception", {}).get("type"), report.get("termination", {}).get("indicator"))
images = report["usedImages"]
for frame in report["threads"][report.get("faultingThread", 0)]["frames"][:25]:
    print(images[frame["imageIndex"]].get("name"), frame.get("symbol"), frame.get("sourceFile", ""), frame.get("sourceLine", ""))
PY
  done
}

# The longest one test may take, in seconds. An iPhone Duo's waits on Device
# Hub's buttons (duo-fold.sh).
longest=300; [ -z "${TEST_RUNNER_HN_FOLD:-}" ] || longest=1200
rc=0
ran=0
for c in ${HN_UI_MODES:-light:default dark:default light:xxxl dark:xxxl}; do
  theme=${c%%:*} text=${c##*:}
  name=$device-$theme-$text
  xcrun simctl ui "$udid" appearance "$theme"
  fresh_standin
  allow
  began=$(date '+%Y-%m-%d %H:%M:%S')
  step "UI tests $name"
  env TEST_RUNNER_HN_STANDIN_ORIGIN="$origin" TEST_RUNNER_HN_SHOTS="$out/shots" TEST_RUNNER_HN_DEVICE="$device" \
    TEST_RUNNER_HN_THEME="$theme" TEST_RUNNER_HN_TEXT="$text" \
    "${xcb[@]}" test-without-building -test-timeouts-enabled YES -default-test-execution-time-allowance 480 \
    -maximum-test-execution-time-allowance "$longest" -resultBundlePath "$out/results/$name.xcresult" ${ui_only[@]+"${ui_only[@]}"} >"$out/logs/$name.log" 2>&1 &
  tests=$!
  watch_stalls "$out/logs/$name.log" "$name" &
  watcher=$!
  wait $tests
  r=$?
  kill $watcher 2>/dev/null; wait $watcher 2>/dev/null
  ls "$out/logs" | grep "^stall-$name-.*-sample" | sed 's/^/  the app stalled: /'
  # A timed-out case can restart the runner without a "failed" line.
  grep -E "Test Case .*(passed|failed|skipped|exceeded execution time allowance)|error:" "$out/logs/$name.log" | sed 's/^/  /'
  if ! grep -Eq 'Test Case .*TalkUITests\.TalkUITests test.* passed \(' "$out/logs/$name.log"; then
    echo "  No Talk UI case passed in $name" >&2
    r=1
  else
    ran=1
  fi
  [ $r = 0 ] || { echo "  FAILED ($name)"; rc=1; }
  crash_reports "$name"
  # What the app says of the keyboard and the open chat as its frame turns.
  xcrun simctl spawn "$udid" log show --start "$began" --style compact \
    --predicate 'subsystem == "com.danvics.hearth.test"' >"$out/logs/turn-$name.log" 2>&1
  xcrun simctl io "$udid" screenshot "$out/shots/talk-end-$name.png" >/dev/null 2>&1
done
[ "$ran" = 1 ] || { echo "No completed Talk UI mode" >&2; rc=1; }
ls "$out/shots" | sed 's/^/  /'
exit $rc
