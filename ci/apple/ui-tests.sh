#!/bin/bash
# ci/apple/ui-tests.sh DEVICE [ui|budgets|webreader] - the Apple full lane
# on one device, on a Mac (.github/workflows/apple.yml, job full): DEVICE
# is iphone, ipad or mac; "ui" runs the UI tests and screenshots,
# "budgets" the speed budgets (separate steps, so a run shows which one
# failed); both when no part is given. "webreader" (a simulator) is the
# budgets' web reader step alone, for work on it.
#
#   - starts the stand-in Hearth (from the core's build, .work/apple-core);
#   - builds the app and its UI tests once (build-for-testing);
#   - runs the UI tests in each theme and text size: on the simulators
#     light and dark at the default and the largest accessibility size,
#     on the Mac light and dark (the Mac has no Dynamic Type for apps);
#     a fresh stand-in for each run;
#   - after each run, the whole screen as the system took it (simctl io /
#     screencapture), so a run that failed early still leaves a picture;
#   - the speed budgets: an optimised build started plainly, the times
#     the app logs read back; fails when one is missed (plan 5.4: never
#     loosened). On a virtual machine (the simulators, a virtual Mac:
#     every GitHub runner) the budgets are judged on the app's own cost,
#     the time above the same kind of floor measured in the same run (an
#     empty window's start; a small folder's first rows); on a real Mac
#     on the raw time. Both are always recorded.
#
# Needs apple/Hearth.xcodeproj (xcodegen generate) and the core in
# apple/HearthKit (ci/apple/use-core.sh). Writes to $HN_OUT (default
# .work/apple-ui): shots/*.png, results/*.xcresult, logs/*.log,
# budgets-DEVICE.txt. LIVE=1 runs the live check instead (testLive, with
# HN_LIVE_ORIGIN, HN_LIVE_USER, HN_LIVE_PASSWORD; its screenshots go to
# shots/ as the others' do, and the workflow keeps them one day only).
set -uo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
device=${1:?usage: ci/apple/ui-tests.sh iphone|ipad|mac [ui|budgets|webreader]}
part=${2:-all}
out=${HN_OUT:-$root/.work/apple-ui}
mkdir -p "$out/shots" "$out/results" "$out/logs"
dd=$root/.work/derived
step() { echo "== $* ($(date +%H:%M:%S))"; }

# The simulators of the runner image (macos-26: Xcode 26.6, iOS 26.5);
# HN_SIM and HN_IOS name another iPhone (.github/workflows/duo.yml).
ios=${HN_IOS:-26.5}
case "$device" in
  iphone) sim=${HN_SIM:-iPhone 17} ;;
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
  # Pictures of our own in Photos, the newest, for testShareFromPhotos
  # (it shares one, five and two): the icon and five copies of other
  # sizes, so no two are the same picture.
  pics=$(mktemp -d)
  # A film first (older than the pictures, so the photo tests' newest
  # are still pictures), for testShareAVideoAndAPhotoToFiles: several
  # upload chunks, as a phone's are.
  swift "$root/ci/apple/make-video.swift" "$pics/share-video.mov" &&
    xcrun simctl addmedia "$udid" "$pics/share-video.mov"
  for px in 900 800 700 600 500; do
    sips -z "$px" "$px" "$root/apple/Hearth/Assets.xcassets/AppIcon.appiconset/icon-1024.png" --out "$pics/share-$px.png" >/dev/null
  done
  xcrun simctl addmedia "$udid" "$pics"/share-*.png "$root/apple/Hearth/Assets.xcassets/AppIcon.appiconset/icon-1024.png"
  rm -rf "$pics"
  configs="light:default dark:default light:xxxl dark:xxxl"
else
  destination="platform=macOS,arch=arm64"
  configs="light:default dark:default"
fi

port=18990
origin="http://127.0.0.1:$port"
standin=
# A fresh stand-in (its counters at nought: the mailed code's first state
# is st-1, which testEmailLink uses). Arguments go to the stand-in (the
# budgets' web step gives --web DIR).
fresh_standin() {
  [ -n "$standin" ] && { kill "$standin" 2>/dev/null; wait "$standin" 2>/dev/null; }
  "$root/.work/apple-core/hearth-standin" --listen "127.0.0.1:$port" "$@" >>"$out/logs/standin.log" 2>&1 &
  standin=$!
  for _ in $(seq 1 50); do curl -fsS "$origin/api/v1/sync/hello" >/dev/null 2>&1 && break; sleep 0.1; done
}
fresh_standin
# The web reader's own stand-in (web_reader below), on a port of its own.
web_port=18991
web_origin="http://127.0.0.1:$web_port"
web_standin=
trap 'kill $standin $web_standin 2>/dev/null' EXIT
# stop_web_standin: ends the web reader's stand-in (the app's goes on).
stop_web_standin() {
  [ -n "$web_standin" ] && { kill "$web_standin" 2>/dev/null; wait "$web_standin" 2>/dev/null; }
  web_standin=
}

# The web reader on the same simulator (iPhone and iPad): "never slower
# than the web" judged on one machine. Hearth's web app as its built-in
# Hearth (HEARTH_HOST) serves it, fetched here (ci/apple/web-app.py: the
# built files only), served by a second stand-in of the same build (--web,
# on $web_port, with its request trace in logs/standin-web.log), so the
# book, its place and chapter, the server and the machine are the native
# open's. The app's own stand-in is never restarted for it: a restart
# forgets the session testBudgetsPrepare signed the app in with, and
# every budget after this step then met a signed-out Hearth (the
# transfers had no measurement from cd03a75a, which restarted it).
# Safari opens the Library's page with its timing script (core/crates/standin/src/web.rs):
# a second after Continue reading is up it clicks the book and reports
# when the words shown start at the place. Six opens, each a fresh page
# (its own ?run=N) in Safari started afresh, as the app is; the first not
# counted (Safari's first start and the files into its cache, as the
# native's first start is not counted). Every open is tried, a failed one
# too: each is independent, and the log then says of each where it
# stopped. Each open's picture is shots/budget-webreader-DEVICE-open-N.png
# (0 the uncounted one). When the app cannot be fetched or an open has no
# time, the log says why and the open has no web figure to be judged
# against: the budgets fail, plainly, never against an older figure.
#
# The log's lines: "budget web-app" (the build timed), "budget
# web-first-open" (open 0), "budget web-book-open" (opens 1 to 5, each
# its first report: the time, at its place or not, what the timed
# stretch saw), "budget web-error" (an open with no report: whether the
# stand-in served its page, the stages its page reached, its errors).
web_reader() {
  step "budgets ($device): the web reader in Safari"
  web_log=$out/logs/budget-webreader-$device.log
  : >"$web_log"
  local host web_dir i
  host=$(sed -n 's/^HEARTH_HOST = //p' "$root/apple/Config/Hearth.xcconfig")
  web_dir=$root/.work/web-app
  rm -rf "$web_dir"
  if ! python3 "$root/ci/apple/web-app.py" "https://$host" "$web_dir" >"$out/logs/web-app-$device.log" 2>&1; then
    sed 's/^/  /' "$out/logs/web-app-$device.log"
    echo "budget web-error Hearth's web app could not be fetched from https://$host (logs/web-app-$device.log)" >>"$web_log"
    return
  fi
  sed 's/^/  /' "$out/logs/web-app-$device.log"
  sed 's/^/budget web-app /' "$out/logs/web-app-$device.log" >>"$web_log"
  HEARTH_STANDIN_TRACE=1 "$root/.work/apple-core/hearth-standin" --listen "127.0.0.1:$web_port" --web "$web_dir" \
    >>"$out/logs/standin-web.log" 2>&1 &
  web_standin=$!
  for _ in $(seq 1 50); do curl -fsS "$web_origin/api/v1/sync/hello" >/dev/null 2>&1 && break; sleep 0.1; done
  # records N: what the stand-in and open N's page recorded, oldest
  # first ("served" by the stand-in; the page's "stage", "error" and
  # "open" reports). opened N: how many "open" reports it made (one per
  # page; a tab Safari restores and loads again reports with its own old
  # N, and only an open's first report is used).
  records() { curl -fsS "$web_origin/standin/web-timing" | jq -c --arg n "$1" '[.timings[] | select(.run == $n)]'; }
  opened() { records "$1" | jq '[.[] | select(.kind == "open")] | length'; }
  if [ "$(curl -fsS "$web_origin/standin/web-timing" | jq '.timings | length' 2>/dev/null)" != 0 ]; then
    echo "budget web-error the stand-in did not start with the web app (logs/standin-web.log)" >>"$web_log"
    stop_web_standin
    return
  fi
  xcrun simctl terminate "$udid" com.apple.mobilesafari 2>/dev/null
  for i in 0 1 2 3 4 5; do
    xcrun simctl openurl "$udid" "$web_origin/files/library?time=open&run=$i"
    # The page reports within about 12 s (20 s for its card, at most);
    # twenty-five allowed.
    for _ in $(seq 1 125); do [ "$(opened "$i")" -gt 0 ] && break; sleep 0.2; done
    xcrun simctl io "$udid" screenshot "$out/shots/budget-webreader-$device-open-$i.png" >/dev/null 2>&1
    xcrun simctl terminate "$udid" com.apple.mobilesafari
    # An open with no report: why, from what was recorded of it.
    [ "$(opened "$i")" -gt 0 ] || records "$i" | jq -r --arg n "$i" '
      "budget web-error open \($n): no report in 25 s; " +
      (if any(.[]; .kind == "served") then "its page was served" else "the stand-in never served its page" end) +
      "; stages: " + ([.[] | select(.kind == "stage") | .stage + (if .visible then "(\(.visible))" else "" end)] | join(", ") | if . == "" then "none" else . end) +
      ([.[] | select(.kind == "stage" and .stage == "page") | "; browser \(.agent), \(.size)"] | first // "") +
      "; errors: " + ([.[] | select(.kind == "error") | "\(.message) at \(.where)"] | join(" | ") | if . == "" then "none" else . end)' >>"$web_log"
  done
  # One line for each open that reported, its first report: open 0 apart
  # (not counted), 1 to 5 as the summary reads them.
  curl -fsS "$web_origin/standin/web-timing" | jq -r '.timings as $t | range(0; 6) | tostring as $n |
    [$t[] | select(.run == $n and .kind == "open")][0] | select(. != null) |
    (if $n == "0" then "budget web-first-open " else "budget web-book-open " end) +
    (if .ms then "ms=\(.ms) painted-ms=\(.painted) " else "" end) +
    "at-place=\(if .atPlace then 1 else 0 end) words=\(.words // "") top=\(.top // "") column-ms=\(.columnAt // "")" +
    " words-ms=\(.wordsAt // "") frames=\(.frames // "") error=\(.error // "")" +
    (if .labels then " buttons=\(.labels | join("|"))" else "" end)' >>"$web_log"
  stop_web_standin
}

# HN_UI_MODES=webreader (ci/eas-run.sh, ci/eas/job.sh): the web reader's
# step alone, for work on it: no app is built and nothing else is timed.
# Its log is printed; it fails unless the five counted opens were timed
# at their place. The budgets part runs the same step with the rest.
if [ "$part" = webreader ]; then
  [ -n "$sim" ] || { echo "the web reader's step is for the simulators" >&2; exit 2; }
  web_reader
  sed 's/^/  /' "$out/logs/budget-webreader-$device.log"
  [ "$(grep -c '^budget web-book-open ms=.* at-place=1 ' "$out/logs/budget-webreader-$device.log")" = 5 ]
  exit
fi

# The optimised build (Release) with the test settings of Config/CI.xcconfig:
# the UI tests and the budgets' plain starts use one and the same app (the
# Mac keeps an app's sandbox container to the signature that made it).
xcb=(xcodebuild -project apple/Hearth.xcodeproj -scheme Hearth -configuration Release
  -destination "$destination" -xcconfig apple/Config/CI.xcconfig -derivedDataPath "$dd")
step "build for testing ($device)"
"${xcb[@]}" build-for-testing >"$out/logs/build-$device.log" 2>&1 || {
  grep -E -A5 'error:|BUILD FAILED' "$out/logs/build-$device.log" | head -80
  exit 1
}

rc=0
# run NAME VAR=VALUE... : one test run (a test that hangs is stopped
# after eight minutes (four were too few on a slow GitHub Mac: tests passed
# and the run still failed, 28 December 2026), or the longer allowance it asks for, ten at most,
# so one stuck flow cannot hold the lane for hours); TEST_RUNNER_X reaches the test
# process as X. $only limits the tests (xcodebuild -only-testing).
only=()

# A mode that hangs outside any one test (the per-test allowance stops a
# test, not xcodebuild or the simulator) held the iPhone and iPad jobs to
# GitHub's six-hour limit with no log or artifact kept (runs 49057911199,
# 49160048855, 49483656818). Each mode now has a wall clock
# (HN_UI_MODE_MINUTES, 90 by default: a whole iPad mode takes about 55),
# after which xcodebuild is stopped and the test it was in is named; the
# job log says every 10 minutes which test is running and the disk left;
# and a log quiet for 60 s has the app sampled (at most three times a
# mode: logs/stall-NAME-N.txt with every thread's stacks, and the screen
# in shots/stall-NAME-N.png), as Talk's tests do (talk-tests.sh).
mode_limit=$(( ${HN_UI_MODE_MINUTES:-90} * 60 ))

# The test running in log $1: the last one started.
current_test() {
  grep -E "Test Case .* started" "$1" 2>/dev/null | tail -1 | sed -E "s/.*\[[^ ]+ (test[A-Za-z0-9_]+)\].*/\1/"
}

# watch_mode PID LOG NAME: the wall clock, the progress lines and the
# stall samples of one xcodebuild run.
watch_mode() {
  local pid=$1 log=$2 name=$3 began=$SECONDS last=-1 quiet=0 n=0 size app said=$SECONDS
  while kill -0 "$pid" 2>/dev/null; do
    sleep 5
    if [ $((SECONDS - said)) -ge 600 ]; then
      said=$SECONDS
      echo "  ($name, $(( (SECONDS - began) / 60 )) min) in $(current_test "$log"); disk free $(df -h . | awk 'NR==2 {print $4}')"
    fi
    if [ $((SECONDS - began)) -ge $mode_limit ]; then
      echo "  TIMED OUT ($name) after $((mode_limit / 60)) min, in $(current_test "$log"); tail of its log:"
      tail -15 "$log" | cut -c1-200 | sed 's/^/    /'
      app=$(pgrep -f '/Hearth\.app/(Contents/MacOS/)?Hearth( |$)' | head -1)
      [ -n "$app" ] && sample "$app" 3 -file "$out/logs/stall-$name-timeout-sample.txt" >/dev/null 2>&1
      [ -n "$sim" ] && xcrun simctl io "$udid" screenshot "$out/shots/stall-$name-timeout.png" >/dev/null 2>&1
      pkill -TERM -P "$pid" 2>/dev/null; kill -TERM "$pid" 2>/dev/null
      sleep 20
      pkill -KILL -P "$pid" 2>/dev/null; kill -KILL "$pid" 2>/dev/null
      return
    fi
    size=$(stat -f %z "$log" 2>/dev/null || echo 0)
    if [ "$size" = "$last" ]; then quiet=$((quiet + 5)); else quiet=0; last=$size; fi
    [ $quiet -ge 60 ] && [ $n -lt 3 ] || continue
    quiet=0
    app=$(pgrep -f '/Hearth\.app/(Contents/MacOS/)?Hearth( |$)' | head -1)
    [ -n "$app" ] || continue
    n=$((n + 1))
    echo "  ($name) quiet for 60 s in $(current_test "$log"): sampled, stall-$name-$n"
    {
      ps -o pid,stat,%cpu,command -p "$app"
      sample "$app" 3 -file "$out/logs/stall-$name-$n-sample.txt"
    } >"$out/logs/stall-$name-$n.txt" 2>&1
    [ -n "$sim" ] && xcrun simctl io "$udid" screenshot "$out/shots/stall-$name-$n.png" >/dev/null 2>&1
  done
}

# The longest one test may take, in seconds. An iPhone Duo's waits on Device
# Hub's buttons (duo-fold.sh).
longest=600; [ -z "${TEST_RUNNER_HN_FOLD:-}" ] || longest=1200
run() {
  local name=$1; shift
  step "UI tests $name"
  env "$@" "${xcb[@]}" test-without-building -test-timeouts-enabled YES -default-test-execution-time-allowance 480 -maximum-test-execution-time-allowance "$longest" ${only[@]+"${only[@]}"} -resultBundlePath "$out/results/$name.xcresult" \
    >"$out/logs/$name.log" 2>&1 &
  local tests=$!
  watch_mode "$tests" "$out/logs/$name.log" "$name" &
  local watcher=$!
  wait "$tests"
  local r=$?
  kill "$watcher" 2>/dev/null; wait "$watcher" 2>/dev/null
  grep -E "Test Case .*(passed|failed|skipped)|error:|measured \[" "$out/logs/$name.log" | sed 's/^/  /'
  [ $r = 0 ] || { echo "  FAILED ($name)"; rc=1; }
}

if [ "${LIVE:-}" = 1 ]; then
  only=(-only-testing:HearthUITests/HearthUITests/testLive)
  run "live-$device" TEST_RUNNER_HN_LIVE_ORIGIN="$HN_LIVE_ORIGIN" TEST_RUNNER_HN_LIVE_USER="$HN_LIVE_USER" \
    TEST_RUNNER_HN_LIVE_PASSWORD="$HN_LIVE_PASSWORD" TEST_RUNNER_HN_DEVICE="$device" TEST_RUNNER_HN_SHOTS="$out/shots"
  # The result bundle and logs may carry the account's name: not kept.
  rm -rf "$out/results" "$out/logs"
  exit $rc
fi

# The Mac's UI test runner is sandboxed: it writes its screenshots in its
# own container, and they are copied out after each run. The simulators'
# runners write to $out/shots directly.
if [ -n "$sim" ]; then
  shots=$out/shots
else
  shots=$HOME/Library/Containers/com.danvics.hearth.uitests.xctrunner/Data/tmp/HearthShots
fi
[ "$part" = budgets ] && configs=
# A narrower run, for diagnosis (ci/eas-run.sh passes them to the EAS
# job): HN_UI_MODES the modes ("light:default dark:xxxl"), HN_UI_TESTS
# the tests' names ("testCopilot testLibrary"). Unset: every mode and
# every test, as always.
[ "$part" = ui ] && [ -n "${HN_UI_MODES:-}" ] && configs=$HN_UI_MODES
ui_only=()
for t in ${HN_UI_TESTS:-}; do ui_only+=("-only-testing:HearthUITests/HearthUITests/$t"); done
# The File Provider's side of testFilesApp: the extension's own log lines,
# what fileproviderd said of Hearth's domain, and any crash report of the
# extension (a simulator's crashes are written on the host).
provider_logs() {
  # The Mac's app runs on the host: its crash reports, if any.
  if [ -z "$sim" ]; then
    cp "$HOME"/Library/Logs/DiagnosticReports/Hearth* "$out/logs/" 2>/dev/null
    echo "  Mac crash reports: $(ls "$out/logs" | grep -c '^Hearth')"
    return 0
  fi
  xcrun simctl spawn "$udid" log show --last 90m --style compact --predicate \
    'process == "HearthFiles" OR (subsystem == "com.danvics.hearth" AND category == "diagnostics") OR (process == "fileproviderd" AND eventMessage CONTAINS[c] "com.danvics.hearth")' \
    >"$out/logs/fileprovider-$device.log" 2>&1
  cp "$HOME"/Library/Logs/DiagnosticReports/HearthFiles* "$out/logs/" 2>/dev/null
  echo "  File Provider log: $(wc -l <"$out/logs/fileprovider-$device.log") lines; crash reports: $(ls "$out/logs" | grep -c '^HearthFiles')"
}
for c in $configs; do
  theme=${c%%:*} text=${c##*:}
  if [ -n "$sim" ]; then
    xcrun simctl ui "$udid" appearance "$theme"
  fi
  fresh_standin
  only=(${ui_only[@]+"${ui_only[@]}"})
  run "$device-$theme-$text" TEST_RUNNER_HN_STANDIN_ORIGIN="$origin" TEST_RUNNER_HN_SHOTS="$shots" \
    TEST_RUNNER_HN_DEVICE="$device" TEST_RUNNER_HN_THEME="$theme" TEST_RUNNER_HN_TEXT="$text" \
    TEST_RUNNER_HN_BUDGETS=0
  if [ -n "$sim" ]; then
    xcrun simctl io "$udid" screenshot "$out/shots/end-$device-$theme-$text.png" >/dev/null 2>&1
  else
    if [ -d "$shots" ]; then cp "$shots"/*.png "$out/shots/" 2>/dev/null
    else echo "  no $shots; the containers: $(ls "$HOME/Library/Containers" | grep -i hearth | tr '\n' ' ')"; fi
    screencapture -x "$out/shots/end-$device-$theme-$text.png"
  fi
done
only=()

# The speed budgets (plan 5.4), as a person meets them: the same app,
# started plainly with no UI test attached, so the harness's accessibility
# traffic is not measured. testBudgetsPrepare (run here, against this
# phase's stand-in) leaves demo signed in with the top folder cached. One
# start to warm up (not counted; with /Big open, which also caches /Big),
# then five counted to the Files list and
# five with /Big opened at start (HEARTH_TEST_OPEN).
if [ "$part" = ui ]; then
  provider_logs
  ls "$out/shots" | sed 's/^/  /'
  exit $rc
fi
step "budgets ($device): plain starts"
fresh_standin
only=(-only-testing:HearthUITests/HearthUITests/testBudgetsPrepare)
run "$device-budgets-prepare" TEST_RUNNER_HN_STANDIN_ORIGIN="$origin" TEST_RUNNER_HN_DEVICE="$device" \
  TEST_RUNNER_HN_BUDGETS=1
only=()
if [ -n "$sim" ]; then
  xcrun simctl ui "$udid" appearance light
else
  bin="$dd/Build/Products/Release/Hearth.app/Contents/MacOS/Hearth"
fi
# start [PATH|floor] [NOTE] [KEYS] [LIBRARY]: one plain start, given four
# seconds (more when keys are typed or a chapter is jumped to), then ended;
# PATH opens that folder at start, "floor" starts the empty window, NOTE
# opens a note (or "list", Notes' list), KEYS letters typed into it,
# LIBRARY the Library's shelf ("shelf"), a book (its id) or a book and a
# jump to its last chapter (ID:jump). A book opens from the shelf a second
# after the shelf is up, as a tap would (the shelf readies it meanwhile).
# On a simulator, $shot (set for the call) names a picture of the screen
# five seconds in, with the book drawn at the place it opened at (the app
# jumps four seconds after its page is up), and for a jump a second one
# at the end ("-jumped"): what each open's at-place was judged on.
start() {
  local open= floor= wait=4
  if [ "${1:-}" = floor ]; then floor=1; else open=${1:-}; fi
  [ -n "${3:-}" ] && wait=$((4 + ${3} / 20))
  case "${4:-}" in shelf|"") ;; *:jump) wait=12 ;; *) wait=6 ;; esac
  if [ -n "$sim" ]; then
    env SIMCTL_CHILD_HEARTH_TEST_ORIGIN="$origin" ${open:+SIMCTL_CHILD_HEARTH_TEST_OPEN="$open"} \
      ${floor:+SIMCTL_CHILD_HEARTH_TEST_FLOOR=1} \
      ${2:+SIMCTL_CHILD_HEARTH_TEST_NOTE="$2"} ${3:+SIMCTL_CHILD_HEARTH_TEST_TYPE="$3"} \
      ${4:+SIMCTL_CHILD_HEARTH_TEST_LIBRARY="$4"} \
      xcrun simctl launch --terminate-running-process "$udid" com.danvics.hearth >/dev/null
    if [ -n "${shot:-}" ]; then
      sleep 5
      xcrun simctl io "$udid" screenshot "$shot" >/dev/null 2>&1 || echo "  no picture: $shot"
      sleep $((wait - 5))
      case "${4:-}" in *:jump) xcrun simctl io "$udid" screenshot "${shot%.png}-jumped.png" >/dev/null 2>&1 ;; esac
    else
      sleep "$wait"
    fi
    xcrun simctl terminate "$udid" com.danvics.hearth
  else
    env HEARTH_TEST_ORIGIN="$origin" HEARTH_TEST_STORAGE=1 ${open:+HEARTH_TEST_OPEN="$open"} \
      ${floor:+HEARTH_TEST_FLOOR=1} ${2:+HEARTH_TEST_NOTE="$2"} ${3:+HEARTH_TEST_TYPE="$3"} \
      ${4:+HEARTH_TEST_LIBRARY="$4"} "$bin" >/dev/null 2>&1 &
    local pid=$!
    sleep "$wait"
    kill "$pid"
    wait "$pid" 2>/dev/null
  fi
}
budget_log() {
  local predicate='subsystem == "com.danvics.hearth" AND category == "budget"'
  if [ -n "$sim" ]; then
    xcrun simctl spawn "$udid" log show --start "$1" --predicate "$predicate" --style compact
  else
    log show --start "$1" --predicate "$predicate" --style compact
  fi
}
# HN_BUDGETS_ONLY=library (a narrowed run, ci/eas-run.sh): the Library's
# budgets alone, so a change to the reader is measured in minutes; the
# other parts' logs are left empty and the summary says "no measurement"
# for them (such a run is never a release's record). Unset: every part.
budgets_only=${HN_BUDGETS_ONLY:-}
case "$budgets_only" in ""|library) ;; *) echo "HN_BUDGETS_ONLY=$budgets_only: only library is known" >&2; exit 2 ;; esac
# measured PART: whether this run measures PART.
measured() { [ -z "$budgets_only" ] || [ "$budgets_only" = "$1" ]; }
# HN_LIBRARY_OPENS: how many times the book opens at its kept place (5
# when unset); more for a proof that an intermittent fault is gone.
library_opens=${HN_LIBRARY_OPENS:-5}
[[ "$library_opens" =~ ^[1-9][0-9]*$ ]] || { echo "HN_LIBRARY_OPENS=$library_opens is not a count" >&2; exit 2; }
# The parts: starts (cold, big, floor and small), notes, pdf, library,
# webreader, transfer (and the host's download it is judged against).
measured starts || for l in cold big floor small; do : >"$out/logs/budget-$l-$device.log"; done
for l in notes pdf webreader transfer; do measured "$l" || : >"$out/logs/budget-$l-$device.log"; done
measured transfer || : >"$out/logs/budget-host-$device.log"
if measured starts; then
start /Big
since=$(date "+%Y-%m-%d %H:%M:%S")
for _ in 1 2 3 4 5; do start; done
budget_log "$since" >"$out/logs/budget-cold-$device.log" 2>&1
since=$(date "+%Y-%m-%d %H:%M:%S")
for _ in 1 2 3 4 5; do start /Big; done
budget_log "$since" >"$out/logs/budget-big-$device.log" 2>&1
# The floors, in the same run: five starts of the empty window, five with
# a small folder (/Documents) opened at start.
since=$(date "+%Y-%m-%d %H:%M:%S")
for _ in 1 2 3 4 5; do start floor; done
budget_log "$since" >"$out/logs/budget-floor-$device.log" 2>&1
# /Documents once first, not counted: its rows were not yet on the
# device, so the first start measured Hearth's answer (315 ms on the Mac,
# run 47038582408), not a small folder's rows from the cache as /Big's are.
start /Documents
since=$(date "+%Y-%m-%d %H:%M:%S")
for _ in 1 2 3 4 5; do start /Documents; done
budget_log "$since" >"$out/logs/budget-small-$device.log" 2>&1
fi
# Virtual: a simulator, or a Mac whose kernel says it runs under a
# hypervisor (GitHub's macOS runners).
virtual=0
if [ -n "$sim" ] || [ "$(sysctl -n kern.hv_vmm_present 2>/dev/null)" = 1 ]; then virtual=1; fi

# Notes (plan 5.4 for native Notes): the list read from the device (2,000
# notes, testBudgetsPrepare), a note opened, and 80 keys typed into it.
if measured notes; then
since=$(date "+%Y-%m-%d %H:%M:%S")
for _ in 1 2 3 4 5; do start "" list; done
for _ in 1 2 3 4 5; do start "" p-groceries; done
start "" p-groceries 80
budget_log "$since" >"$out/logs/budget-notes-$device.log" 2>&1
fi

# The PDF screen: the long PDF opened a second after the start settles
# (once to fetch its copy, not counted, then five times from the device's
# copy), and in the last start twenty pages turned. Needs /Documents' rows
# on the device (its starts above list it).
start_pdf() {
  if [ -n "$sim" ]; then
    env SIMCTL_CHILD_HEARTH_TEST_ORIGIN="$origin" SIMCTL_CHILD_HEARTH_TEST_PDF="$1" \
      ${2:+SIMCTL_CHILD_HEARTH_TEST_PDF_TURNS="$2"} \
      xcrun simctl launch --terminate-running-process "$udid" com.danvics.hearth >/dev/null
    sleep 10
    xcrun simctl terminate "$udid" com.danvics.hearth
  else
    env HEARTH_TEST_ORIGIN="$origin" HEARTH_TEST_STORAGE=1 HEARTH_TEST_PDF="$1" ${2:+HEARTH_TEST_PDF_TURNS="$2"} \
      "$bin" >/dev/null 2>&1 &
    local pid=$!
    sleep 10
    kill "$pid"
    wait "$pid" 2>/dev/null
  fi
}
if measured pdf; then
start_pdf "/Documents/Long read.pdf"
since=$(date "+%Y-%m-%d %H:%M:%S")
for _ in 1 2 3 4; do start_pdf "/Documents/Long read.pdf"; done
start_pdf "/Documents/Long read.pdf" 20
budget_log "$since" >"$out/logs/budget-pdf-$device.log" 2>&1
fi
# The Library (plan section 3, "never slower" than the web Library): the
# shelf from the device, the stand-in's book (id 60, kept on the device by
# testBudgetsPrepare) opened from the shelf at its place, and a jump to its last chapter
# from Contents. iPhone and iPad (the Mac reads books in Hearth's web
# reader: its shelf alone).
since=$(date "+%Y-%m-%d %H:%M:%S")
for _ in 1 2 3 4 5; do start "" "" "" shelf; done
if [ -n "$sim" ]; then
  # Each open's picture, numbered as the log's opens are (1 to
  # HN_LIBRARY_OPENS at the kept place, the five after with the jump;
  # the log's reader-words lines say what was looked for and what was
  # shown).
  for i in $(seq 1 "$library_opens"); do shot="$out/shots/budget-library-$device-open-$i.png" start "" "" "" 60; done
  for i in $(seq $((library_opens + 1)) $((library_opens + 5))); do shot="$out/shots/budget-library-$device-open-$i.png" start "" "" "" 60:jump; done
fi
budget_log "$since" >"$out/logs/budget-library-$device.log" 2>&1

if [ -n "$sim" ] && measured webreader; then web_reader; fi

# The transfer budgets (N1): one plain start that downloads the stand-in's
# 64 MiB /Documents/Film.mp4 and uploads it again, through the background
# URLSession only (HEARTH_TEST_TRANSFERS=background); the app logs both.
# On a simulator the host Mac first fetches the same bytes with curl to a
# file, three times (the median kept): the machine's own speed, measured
# in the same run, which the simulator's download is judged against.
host_mbs=
if measured transfer; then
if [ -n "$sim" ]; then
  for _ in 1 2 3; do
    curl -fsS -o "$root/.work/host-film.bin" -H "Authorization: Bearer s-demo" -H "X-Hearth-Client: app" \
      -w '%{speed_download}\n' "$origin/api/v1/files/content?path=%2FDocuments%2FFilm.mp4"
  done >"$out/logs/budget-host-$device.log" 2>&1
  rm -f "$root/.work/host-film.bin"
  host_mbs=$(sort -n "$out/logs/budget-host-$device.log" | sed -n 2p | awk '{ printf "%.1f", $1 / 1e6 }')
fi
since=$(date "+%Y-%m-%d %H:%M:%S")
if [ -n "$sim" ]; then
  env SIMCTL_CHILD_HEARTH_TEST_ORIGIN="$origin" SIMCTL_CHILD_HEARTH_TEST_TRANSFERS=background \
    SIMCTL_CHILD_HEARTH_TEST_TRANSFER_BUDGET=1 \
    xcrun simctl launch --terminate-running-process "$udid" com.danvics.hearth >/dev/null
  for _ in $(seq 1 90); do
    budget_log "$since" 2>/dev/null | grep -Eq "budget transfer( up|-stopped)" && break
    sleep 2
  done
  xcrun simctl terminate "$udid" com.danvics.hearth
else
  env HEARTH_TEST_ORIGIN="$origin" HEARTH_TEST_STORAGE=1 HEARTH_TEST_TRANSFERS=background HEARTH_TEST_TRANSFER_BUDGET=1 \
    "$bin" >/dev/null 2>&1 &
  pid=$!
  for _ in $(seq 1 90); do
    budget_log "$since" 2>/dev/null | grep -Eq "budget transfer( up|-stopped)" && break
    sleep 2
  done
  kill "$pid"
  wait "$pid" 2>/dev/null
fi
budget_log "$since" >"$out/logs/budget-transfer-$device.log" 2>&1
fi

# The simulators' download floor: this share of the host Mac's own curl
# download of the same file in the same run (AGENTS.md, "Building and
# testing", says why this share).
sim_download_share=0.05
# Plan 5.4: 400 ms on the phones (the iPad too), 300 ms on the desktops.
cold_budget=400
[ "$device" = mac ] && cold_budget=300
python3 - "$out/logs" "$device" "$cold_budget" "$virtual" "$host_mbs" "$sim_download_share" >"$out/budgets-$device.txt" <<'PY'
import re, statistics, sys
logs, device, cold_budget, virtual = sys.argv[1], sys.argv[2], float(sys.argv[3]), sys.argv[4] == "1"
host = float(sys.argv[5]) if sys.argv[5] else None
share = float(sys.argv[6])
def values(name, pattern):
    return [float(m.group(1)) for line in open(f"{logs}/budget-{name}-{device}.log", errors="replace")
            if (m := re.search(pattern, line))]
cold = values("cold", r"budget cold-start-files ms=([\d.]+)")
main = values("cold", r"budget cold-start-files ms=[\d.]+ main-ms=([\d.]+)")
core = values("cold", r"budget start core-ms=([\d.]+)")
resume = values("cold", r"budget start core-ms=[\d.]+ resume-ms=([\d.]+)")
big = values("big", r"budget folder-first-rows entries=10000 ms=([\d.]+)")
notes_list = values("notes", r"budget notes-list rows=\d+ ms=([\d.]+)")
note_open = values("notes", r"budget note-open lines=\d+ ms=([\d.]+)")
typing = values("notes", r"budget note-typing keys=\d+ median-ms=([\d.]+)")
typing95 = values("notes", r"budget note-typing keys=\d+ median-ms=[\d.]+ p95-ms=([\d.]+)")
pdf_first = values("pdf", r"budget pdf-first-page ms=([\d.]+)")
pdf_turn = values("pdf", r"budget pdf-page-turn ms=([\d.]+)")
# Where a PDF's first page's time goes (each from the same start).
pdf_copy = values("pdf", r"budget pdf-first-page .* copy-ms=([\d.]+)")
pdf_doc = values("pdf", r"budget pdf-first-page .* doc-ms=([\d.]+)")
pdf_ready = values("pdf", r"budget pdf-first-page .* ready-ms=([\d.]+)")
floor = values("floor", r"budget floor ms=([\d.]+)")
small = values("small", r"budget folder-first-rows entries=(?!10000 )\d+ ms=([\d.]+)")
ok = True
print(f"{device}: judged on {'the app’s own cost (a virtual machine)' if virtual else 'the raw time (a real device)'}")
for name, vals, floors, floor_name, budget in (
        ("cold start to the first screen from the cache", cold, floor, "an empty window's start", cold_budget),
        ("first rows of 10,000 entries from the cache", big, small, "a small folder's first rows", 50.0)):
    if not vals or not floors:
        print(f"{device}: {name}: no measurement ({len(vals)} times, {len(floors)} floors)")
        ok = False; continue
    med, base = statistics.median(vals), statistics.median(floors)
    own = med - base
    judged = own if virtual else med
    ok &= judged <= budget
    print(f"{device}: {name}: median {med:.1f} ms of {len(vals)} ({', '.join(f'{v:.1f}' for v in vals)}); "
          f"floor ({floor_name}) {base:.1f} ms; own {own:.1f} ms; "
          f"budget {budget:.0f} ms on the {'own' if virtual else 'raw'} time: {'within' if judged <= budget else 'OVER'}")
# Notes' budgets on the raw time (each is the app's own work alone: a read
# from the device, a page laid out, a key handled).
for name, vals, budget in (("Notes' list from the device", notes_list, 100.0),
                           ("a note opened to its lines drawn", note_open, 100.0),
                           ("a keystroke in a note (median of each run of 40)", typing, 16.0),
                           ("a PDF's first page from the device's copy", pdf_first, 200.0),
                           ("a PDF's page turn to its frame", pdf_turn, 16.0)):
    if not vals:
        print(f"{device}: {name}: no measurement"); ok = False; continue
    med = statistics.median(vals)
    ok &= med <= budget
    print(f"{device}: {name}: median {med:.1f} ms of {len(vals)} "
          f"({', '.join(f'{v:.1f}' for v in vals)}); budget {budget:.0f} ms: {'within' if med <= budget else 'OVER'}")
# The Library on the raw time: never slower than the web. A book's open
# against the web reader's on this same simulator in this run (the web
# step above: the same book, place and chapter from the same stand-in);
# the shelf and the chapter jump still against the web's medians on live
# Hearth at a phone's size (390x844, five runs each, 2026-12-04).
web_shelf_ms, web_jump_ms = 412.0, 81.0
web_open = None
if device != "mac":
    web_lines = [line.rstrip("\n") for line in open(f"{logs}/budget-webreader-{device}.log", errors="replace")]
    for line in web_lines:
        if line.startswith(("budget web-app ", "budget web-error ")):
            print(f"{device}: the web reader: {line.split(' ', 2)[2]}")
        elif line.startswith("budget web-first-open "):
            print(f"{device}: the web reader: open 0 (not counted): {line[len('budget web-first-open '):]}")
    web_vals = values("webreader", r"budget web-book-open ms=([\d.]+)")
    web_painted = values("webreader", r"budget web-book-open ms=[\d.]+ painted-ms=([\d.]+)")
    web_landed = values("webreader", r"budget web-book-open .*at-place=(\d)")
    for i, line in enumerate((l for l in web_lines if l.startswith("budget web-book-open ")), 1):
        print(f"{device}:   web open {i}: {line[len('budget web-book-open '):]}")
    # The web's figure only from five opens, each at its place: anything
    # less is no figure, and the open is not judged against an old one.
    if len(web_vals) == 5 and len(web_landed) == 5 and all(v == 1 for v in web_landed):
        web_open = statistics.median(web_vals)
        print(f"{device}: the web reader on this simulator: a book opened at its place: median {web_open:.1f} ms of 5 "
              f"({', '.join(f'{v:.1f}' for v in web_vals)}); on screen (the next frame) median {statistics.median(web_painted):.1f} ms")
    else:
        print(f"{device}: the web reader on this simulator: no figure ({len(web_vals)} timed opens, "
              f"{sum(1 for v in web_landed if v == 1)} at their place, of the 5 needed)")
library = [("the Library's shelf from the device", values("library", r"budget library-shelf books=\d+ ms=([\d.]+)"), web_shelf_ms, "the web's")]
if device != "mac":
    library += [("a book opened at its place", values("library", r"budget book-open ms=([\d.]+)"), web_open, "the web reader's here"),
                ("a chapter jump from Contents", values("library", r"budget chapter-jump ms=([\d.]+)"), web_jump_ms, "the web's")]
for name, vals, budget, whose in library:
    if not vals:
        print(f"{device}: {name}: no measurement"); ok = False; continue
    med = statistics.median(vals)
    if budget is None:
        print(f"{device}: {name}: median {med:.1f} ms of {len(vals)} "
              f"({', '.join(f'{v:.1f}' for v in vals)}); no web figure to judge it by: OVER")
        ok = False; continue
    ok &= med <= budget
    print(f"{device}: {name}: median {med:.1f} ms of {len(vals)} "
          f"({', '.join(f'{v:.1f}' for v in vals)}); {whose} {budget:.0f} ms: {'within' if med <= budget else 'OVER'}")
# A quick open or jump counts only where it landed: each one's first
# drawing at the place asked for (the open's words on screen, the jump's
# chapter shown), every one of them.
if device != "mac":
    for kind, timed in (("open", "book-open"), ("jump", "chapter-jump")):
        landed = values("library", rf"budget reader-landed {kind} at-place=(\d)")
        runs = len(values("library", rf"budget {timed} ms=([\d.]+)"))
        good = sum(1 for v in landed if v == 1)
        ok &= runs > 0 and good == runs == len(landed)
        print(f"{device}: {kind}: at its place in {good} of {runs}: {'within' if runs and good == runs == len(landed) else 'OVER'}")
    # Each open's words (test builds log them): the start of the place's
    # against the first shown, numbered as the pictures are.
    words = [m.group(1) for line in open(f"{logs}/budget-library-{device}.log", errors="replace")
             if (m := re.search(r"budget reader-words open (.*)", line))]
    for i, w in enumerate(words, 1):
        print(f"{device}:   open {i}: {w}")
    # Each jump's words the same way. A jump with no words to compare
    # (wanted empty) checked its page alone: not counted as checked.
    jumps = [m.group(1) for line in open(f"{logs}/budget-library-{device}.log", errors="replace")
             if (m := re.search(r"budget reader-words jump (.*)", line))]
    for i, w in enumerate(jumps, 1):
        print(f"{device}:   jump {i}: {w}")
    compared = sum(1 for w in jumps if 'wanted=""' not in w)
    ok &= len(jumps) > 0 and compared == len(jumps)
    print(f"{device}: jump: its chapter's first words compared in {compared} of {len(jumps)}: "
          f"{'within' if jumps and compared == len(jumps) else 'OVER'}")
# Where a book's open and a chapter jump spend their time: each step's
# median time from the start (the book read, the publication, the
# navigator made, Readium's move returned, Readium's first place told;
# the open ends when the page answers with its words).
for kind in ("open", "jump"):
    for step in ("book", "publication", "navigator", "go", "located"):
        vals = values("library", rf"budget reader-step {kind}-{step} ms=([\d.]+)")
        if vals:
            # Not every open has every step (a go only when Hearth's place
            # moved the page): how many had it, beside the median.
            print(f"{device}:   {kind}: {step} by median {statistics.median(vals):.1f} ms ({len(vals)} of them)")
# Where a cold start's time goes: the app's own part (from its first code
# to the rows), and in it the core's making and the resume from the cache.
root = values("cold", r"budget start-step root ms=([\d.]+)")
folder = values("cold", r"budget start-step folder ms=([\d.]+)")
pages = values("big", r"budget folder-first-rows entries=10000 .* pages=(\d+)")
view = values("big", r"budget folder-first-rows entries=10000 ms=[\d.]+ view-ms=([\d.]+)")
for name, vals in (("of which from the app's first code", main), ("making the core", core),
                   ("resuming from the cache", resume), ("to the root view on screen", root),
                   ("to the folder view on screen", folder), ("/Big: to its view on screen", view),
                   ("pages read for /Big's first rows", pages),
                   ("a keystroke in a note, the slowest but one in twenty", typing95),
                   ("a PDF's copy found on the device", pdf_copy), ("a PDF's document open in the core", pdf_doc),
                   ("a PDF's pages asked for", pdf_ready)):
    if vals:
        unit = "" if name.startswith("pages") else " ms"
        print(f"{device}:   {name}: median {statistics.median(vals):.1f}{unit}")
# The transfer floors through the background session (N1): 40 MB/s down,
# 25 MB/s up against the stand-in.
# On a simulator the download is judged against the host's own speed in
# this run (a share of it, $sim_download_share below); the upload and
# every real device keep the fixed floors.
# A run with no measurement says why: the step the app's run stopped at
# (budget transfer-stopped), or that the app logged nothing of it.
stopped = [m.group(1) for line in open(f"{logs}/budget-transfer-{device}.log", errors="replace")
           if (m := re.search(r"budget transfer-stopped at=(\S+)", line))]
why = f"the app stopped at {stopped[-1]}" if stopped else "the app logged no transfer"
for kind, floor in (("down", 40.0), ("up", 25.0)):
    v = values("transfer", rf"budget transfer {kind} bytes=\d+ ms=[\d.]+ mbs=([\d.]+)")
    if not v:
        print(f"{device}: 64 MiB {kind}load through the background session: no measurement ({why}): OVER"); ok = False; continue
    if kind == "down" and host is not None:
        need = host * share
        ok &= v[-1] >= need
        print(f"{device}: 64 MiB download through the background session: {v[-1]:.1f} MB/s; the host's curl "
              f"{host:.1f} MB/s; floor {share:.0%} of it, {need:.1f} MB/s: {'within' if v[-1] >= need else 'UNDER'}")
        continue
    ok &= v[-1] >= floor
    print(f"{device}: 64 MiB {kind}load through the background session: {v[-1]:.1f} MB/s; floor {floor:.0f} MB/s: "
          f"{'within' if v[-1] >= floor else 'UNDER'}")
sys.exit(0 if ok else 1)
PY
budgets=$?
cat "$out/budgets-$device.txt"
[ $budgets = 0 ] || rc=1
ls "$out/shots" | sed 's/^/  /'
exit $rc
