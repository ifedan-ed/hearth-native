#!/bin/bash
# ci/apple/store-shots.sh SIZE - the App Store's screenshots on a Mac
# (.github/workflows/store-shots.yml): SIZE is iphone69, iphone65 or
# ipad13, the three display sizes App Store Connect asks for, or duo, the
# iPhone Duo's two screens (Xcode 27.1; DEVICEHUBCTL names the tool that
# opens it, for ci/apple/duo-fold.sh): duo-outer-NN-name.png closed,
# duo-inner-NN-name.png open.
#
#   - a simulator of that size (made from its device type when the runner
#     has none), light mode, Apple's usual status bar (9:41, full signal
#     and battery);
#   - the app and its UI tests built once (Release with
#     apple/Config/CI.xcconfig, as ci/apple/ui-tests.sh builds them);
#   - testStoreShots against Hearth's review account when HN_LIVE_ORIGIN,
#     HN_LIVE_USER and HN_LIVE_PASSWORD are set (HN_STORE_LIVE=1: the
#     pictures for the listing), else against a fresh stand-in (a check of
#     the flow);
#   - each picture's pixel size checked against the size App Store Connect
#     takes for SIZE; a wrong one fails the run.
#
# Needs apple/Hearth.xcodeproj (xcodegen generate) and the core in
# apple/HearthKit (ci/apple/use-core.sh). Writes $HN_OUT/SIZE/SIZE-NN-name.png
# (default .work/store-shots) and logs/.
set -uo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
size=${1:?usage: ci/apple/store-shots.sh iphone69|iphone65|ipad13|duo}
out=${HN_OUT:-$root/.work/store-shots}
dd=$root/.work/derived
step() { echo "== $* ($(date +%H:%M:%S))"; }

# The runner's iOS (macos-26: Xcode 26.6, iOS 26.5). Per size: the device
# types to use, first found first, the test's device kind, and the pixel
# sizes App Store Connect takes (portrait; the iPad is pictured landscape,
# as the UI tests hold it).
ios=26.5
case "$size" in
  iphone69) types=("iPhone 17 Pro Max" "iPhone 16 Pro Max"); kind=iphone; want="1320x2868 1290x2796" ;;
  iphone65) types=("iPhone 14 Plus" "iPhone 11 Pro Max"); kind=iphone; want="1284x2778 1242x2688" ;;
  ipad13) types=("iPad Pro 13-inch (M5)" "iPad Pro 13-inch (M4)" "iPad Air 13-inch (M3)"); kind=ipad; want="2752x2064 2732x2048" ;;
  duo) types=("iPhone Duo"); kind=iphone; want="1398x2034 2007x2853" ios=27.1 ;;
  *) echo "unknown size $size" >&2; exit 2 ;;
esac
runtime="com.apple.CoreSimulator.SimRuntime.iOS-${ios//./-}"

# A simulator of the first device type the runner has: an existing one, or
# one made for this run.
udid=
for t in "${types[@]}"; do
  udid=$(xcrun simctl list devices available -j |
    jq -r --arg n "$t" --arg r "$runtime" '.devices[$r][]? | select(.name==$n) | .udid' | head -1)
  [ -n "$udid" ] && break
  id=$(xcrun simctl list devicetypes -j | jq -r --arg n "$t" '.devicetypes[] | select(.name==$n) | .identifier' | head -1)
  if [ -n "$id" ]; then
    udid=$(xcrun simctl create "store $t" "$id" "$runtime") && break
  fi
done
[ -n "$udid" ] || { echo "none of ${types[*]} on iOS $ios" >&2; xcrun simctl list devicetypes; exit 2; }
step "booting $t ($udid)"
xcrun simctl boot "$udid" 2>/dev/null
xcrun simctl bootstatus "$udid" -b >/dev/null
xcrun simctl ui "$udid" appearance light
# The keyboard's one-time "slide to type" card would cover the Server
# screen's picture: marked as already shown.
xcrun simctl spawn "$udid" defaults write com.apple.keyboard.preferences DidShowContinuousPathIntroduction -bool true
xcrun simctl spawn "$udid" defaults write com.apple.Preferences DidShowContinuousPathIntroduction -bool true
xcrun simctl status_bar "$udid" override --time "9:41" --dataNetwork wifi --wifiMode active --wifiBars 3 \
  --cellularMode active --cellularBars 4 --batteryState charged --batteryLevel 100

mkdir -p "$out/$size" "$out/logs"
shots=$out/raw-$size
rm -rf "$shots" && mkdir -p "$shots"

port=18990
origin="http://127.0.0.1:$port"
"$root/.work/apple-core/hearth-standin" --listen "127.0.0.1:$port" >>"$out/logs/standin-$size.log" 2>&1 &
standin=$!
trap 'kill $standin 2>/dev/null' EXIT
for _ in $(seq 1 50); do curl -fsS "$origin/api/v1/sync/hello" >/dev/null 2>&1 && break; sleep 0.1; done

xcb=(xcodebuild -project apple/Hearth.xcodeproj -scheme Hearth -configuration Release
  -destination "platform=iOS Simulator,id=$udid" -xcconfig apple/Config/CI.xcconfig -derivedDataPath "$dd")
step "build for testing ($size)"
"${xcb[@]}" build-for-testing >"$out/logs/build-$size.log" 2>&1 || {
  grep -E -A5 'error:|BUILD FAILED' "$out/logs/build-$size.log" | head -80
  exit 1
}

rc=0
# The iPhone Duo is opened and pictured by duo-fold.sh, at the test's asking.
fold=
if [ "$size" = duo ]; then
  fold=$out/raw-duo-fold
  rm -rf "$fold" && mkdir -p "$fold"
  export TEST_RUNNER_HN_FOLD=$fold
  ci/apple/duo-fold.sh "${DEVICEHUBCTL:?names devicehubctl}" "$fold" >"$out/logs/fold.log" 2>&1 &
  folding=$!
  trap 'kill $standin $folding 2>/dev/null' EXIT
fi
# run NAME VAR=VALUE...: testStoreShots once; TEST_RUNNER_X reaches the
# test process as X.
run() {
  local name=$1; shift
  step "store shots $name"
  env TEST_RUNNER_HN_STORE=1 TEST_RUNNER_HN_DEVICE="$kind" TEST_RUNNER_HN_THEME=light TEST_RUNNER_HN_TEXT=default \
    TEST_RUNNER_HN_SHOTS="$shots" "$@" "${xcb[@]}" test-without-building \
    -only-testing:HearthUITests/HearthUITests/testStoreShots -resultBundlePath "$out/logs/$name.xcresult" \
    >"$out/logs/$name.log" 2>&1
  local r=$?
  grep -E "Test Case .*(passed|failed|skipped)|error:" "$out/logs/$name.log" | sed 's/^/  /'
  [ $r = 0 ] || { echo "  FAILED ($name)"; rc=1; }
}
if [ -n "${HN_LIVE_ORIGIN:-}" ]; then
  run "$size-live" TEST_RUNNER_HN_STORE_LIVE=1 TEST_RUNNER_HN_LIVE_ORIGIN="$HN_LIVE_ORIGIN" \
    TEST_RUNNER_HN_LIVE_USER="$HN_LIVE_USER" TEST_RUNNER_HN_LIVE_PASSWORD="$HN_LIVE_PASSWORD"
  # The live run's result bundle and log may carry the account's name.
  rm -rf "$out/logs/$size-live.xcresult" "$out/logs/$size-live.log"
else
  run "$size-standin" TEST_RUNNER_HN_STANDIN_ORIGIN="$origin"
fi

# store-NN-name-<kind>-light-default.png becomes SIZE-NN-name.png, at a
# size App Store Connect takes for SIZE (failure pictures are kept aside).
if [ -n "$fold" ]; then
  # The lit screen of each: the outer one closed, the inner one open.
  for f in "$fold"/look-store-open-*-inner.png; do
    [ -e "$f" ] || continue
    name=${f##*/look-store-open-}; cp "$f" "$shots/store-inner-${name%-inner.png}-$kind-light-default.png"
  done
  for f in "$fold"/look-store-[0-9]*-outer.png; do
    [ -e "$f" ] || continue
    name=${f##*/look-store-}; cp "$f" "$shots/store-outer-${name%-outer.png}-$kind-light-default.png"
  done
fi
step "checking sizes"
for f in "$shots"/store-*.png; do
  [ -e "$f" ] || { echo "  no store pictures"; rc=1; break; }
  name=$(basename "$f" .png); name=${name#store-}; name=${name%-"$kind"-light-default}
  px=$(sips -g pixelWidth -g pixelHeight "$f" | awk '/pixelWidth/{w=$2} /pixelHeight/{h=$2} END{print w "x" h}')
  echo "  $size-$name.png $px"
  ok=0
  for w in $want; do
    [ "$px" = "$w" ] || [ "$px" = "${w#*x}x${w%x*}" ] && ok=1
  done
  [ $ok = 1 ] || { echo "  $px is not one of $want"; rc=1; }
  cp "$f" "$out/$size/$size-$name.png"
done
cp "$shots"/failed-*.png "$out/logs/" 2>/dev/null
exit $rc
