#!/bin/bash
# ci/apple/walk.sh - the live walk on an iPhone simulator: Hearth and
# Hearth Talk as a person has them (Release, no test settings:
# apple/Config/Walk.xcconfig), used by Maestro's flows in
# flows/maestro/live against a real Hearth with two temporary accounts.
# The Android lane's walk step (ci/lanes/android.sh walk) on Apple's side;
# the same accounts, the same checks on Hearth (flows/maestro/live/api.js).
#
# From the environment:
#   HN_LIVE_ORIGIN, HN_LIVE_USER, HN_LIVE_PASSWORD   the Hearth and the
#                  account the apps sign in as
#   HN_LIVE_USER_B, HN_LIVE_PASSWORD_B               the other person
#   HN_WALK_APPS   "hearth talk" (default) or one of them
#   HN_WALK_FLOWS  only the numbered flows whose names match this
#                  extended regular expression (sign-in always runs)
#   HN_WALK_MODES  the tour's modes (default "light dark large"; "none"
#                  skips the tours)
#   HN_WALK_APPS_DIR  where the built apps are kept with the hash of
#                  their sources (default .work/walk-apps): a run that
#                  changes only the flows builds nothing
#
# On an iPhone 17 simulator: every numbered flow of an app in light, in
# order; then its tour (every screen, nothing changed) in light, dark and
# at the largest text; then its sign-out. Output in .work/walk
# (HN_OUT): shots/<app>-<flow>/*.png, debug/ (Maestro's record of each
# flow), failed/ (the screen and what it held when a flow failed),
# results.txt (one line per flow), logs/.
set -uo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
: "${HN_LIVE_ORIGIN:?}" "${HN_LIVE_USER:?}" "${HN_LIVE_PASSWORD:?}" "${HN_LIVE_USER_B:?}" "${HN_LIVE_PASSWORD_B:?}"
out=${HN_OUT:-$root/.work/walk}
keep=${HN_WALK_APPS_DIR:-$root/.work/walk-apps}
dd=$root/.work/derived-walk
rm -rf "$out" && mkdir -p "$out/logs" "$out/debug" "$out/failed" "$out/shots"
step() { echo "== $* ($(date +%H:%M:%S))"; }
failed=()

# The simulator the UI tests use (ci/apple/ui-tests.sh).
ios=26.5
sim="iPhone 17"
udid=$(xcrun simctl list devices available -j |
  jq -r --arg n "$sim" --arg r "com.apple.CoreSimulator.SimRuntime.iOS-${ios//./-}" '.devices[$r][]|select(.name==$n)|.udid' | head -1)
[ -n "$udid" ] || { echo "no simulator $sim on iOS $ios" >&2; xcrun simctl list devices available; exit 2; }

# What the apps are built from: the Apple sources and the core's build.
walk_hash() {
  { find apple -type f -not -path 'apple/Hearth.xcodeproj/*' -not -path '*/.build/*' -not -path 'apple/HearthKit/Frameworks/*' -print0 |
    sort -z | xargs -0 shasum -a 256; cat .work/apple-core/core-hash.txt
    grep -E '^val (hearth|talk)(Version|Build) = ' android/app/build.gradle.kts android/talk/build.gradle.kts; } | shasum -a 256 | cut -d' ' -f1
}

# Both apps for the simulator, kept with the hash of their sources.
build_apps() {
  local hash; hash=$(walk_hash)
  if [ -f "$keep/hash.txt" ] && [ "$(cat "$keep/hash.txt")" = "$hash" ] && [ -d "$keep/Hearth.app" ] && [ -d "$keep/HearthTalk.app" ]; then
    echo "walk: apps of $hash kept from an earlier run"
    return 0
  fi
  # Each app under its release's version and build number (the one place
  # they are written: the Android build files, as fastlane reads them), so
  # Settings and the updater see the build a person would have.
  local scheme gradle version build
  for scheme in Hearth Talk; do
    case $scheme in
      Hearth) gradle=android/app/build.gradle.kts; version=$(sed -n 's/^val hearthVersion = "\(.*\)"$/\1/p' $gradle); build=$(sed -n 's/^val hearthBuild = \([0-9]*\)$/\1/p' $gradle) ;;
      Talk) gradle=android/talk/build.gradle.kts; version=$(sed -n 's/^val talkVersion = "\(.*\)"$/\1/p' $gradle); build=$(sed -n 's/^val talkBuild = \([0-9]*\)$/\1/p' $gradle) ;;
    esac
    [ -n "$version" ] && [ -n "$build" ] || { echo "walk: no version and build for $scheme in $gradle" >&2; return 1; }
    step "walk: $scheme $version ($build) for the simulator (Release, no test settings)"
    xcodebuild -project apple/Hearth.xcodeproj -scheme "$scheme" -configuration Release \
      -destination "platform=iOS Simulator,id=$udid" -xcconfig apple/Config/Walk.xcconfig -derivedDataPath "$dd" \
      MARKETING_VERSION="$version" CURRENT_PROJECT_VERSION="$build" \
      build > "$out/logs/build-$scheme.log" 2>&1 || {
      grep -E -A5 'error:|BUILD FAILED' "$out/logs/build-$scheme.log" | head -80
      return 1
    }
  done
  rm -rf "$keep" && mkdir -p "$keep"
  cp -R "$dd/Build/Products/Release-iphonesimulator/Hearth.app" "$dd/Build/Products/Release-iphonesimulator/HearthTalk.app" "$keep/" || return 1
  echo "$hash" > "$keep/hash.txt"
  du -sh "$keep"/*.app
}

# Maestro, pinned as the Android lane pins it.
maestro_version=2.13.0
maestro_bin() {
  local home=$HOME/.cache/hearth/maestro-$maestro_version
  if [ ! -x "$home/bin/maestro" ]; then
    mkdir -p "$(dirname "$home")"
    curl -fsSL -o "$home.zip" "https://github.com/mobile-dev-inc/Maestro/releases/download/cli-$maestro_version/maestro.zip" || return 1
    rm -rf "$home.tmp" && unzip -q -o "$home.zip" -d "$home.tmp" && rm -f "$home.zip"
    rm -rf "$home" && mv "$home.tmp/maestro" "$home" && rm -rf "$home.tmp"
  fi
  echo "$home/bin/maestro"
}

# mode NAME: light, dark, or large (light at the largest text size the
# UI tests use).
mode() {
  case $1 in
    light) xcrun simctl ui "$udid" appearance light; xcrun simctl ui "$udid" content_size large ;;
    dark) xcrun simctl ui "$udid" appearance dark; xcrun simctl ui "$udid" content_size large ;;
    large) xcrun simctl ui "$udid" appearance light; xcrun simctl ui "$udid" content_size extra-extra-extra-large ;;
  esac
  sleep 2
}

# walk_flow APP NAME FILE [MODE]: one flow with the run's values as its
# environment (as the Android lane's walk_flow).
walk_flow() {
  local app=$1 name=$2 file=$3 mode=${4:-light}
  local env=() line
  while IFS= read -r line; do env+=(-e "$line"); done < "$out/walk.env"
  env+=(-e "MODE=$mode")
  mkdir -p "$out/shots/$app-$name"
  local rc=0
  (cd "$out/shots/$app-$name" && MAESTRO_CLI_NO_ANALYTICS=1 MAESTRO_CLI_ANALYSIS_NOTIFICATION_DISABLED=true MAESTRO_DRIVER_STARTUP_TIMEOUT=240000 \
    "$maestro" --device "$udid" test "${env[@]}" --debug-output "$out/debug/$app-$name" --flatten-debug-output \
    --format junit --output "$out/debug/$app-$name.xml" "$root/$file") > "$out/debug/$app-$name.txt" 2>&1 || rc=$?
  grep -v '^\s*$' "$out/debug/$app-$name.txt" | tail -n 25
  # The flow's own pictures (Maestro keeps them in its record), in step order.
  find "$out/debug/$app-$name" -path '*takeScreenshot*' -name '*.png' -exec cp {} "$out/shots/$app-$name/" \; 2>/dev/null || true
  # What the screen held when the flow ended, passed or not.
  "$maestro" --device "$udid" hierarchy > "$out/debug/$app-$name-end.json" 2>/dev/null || true
  if [ $rc != 0 ]; then
    failed+=("walk-$app-$name")
    echo "walk: $app $name failed" >&2
    xcrun simctl io "$udid" screenshot "$out/failed/$app-$name.png" >/dev/null 2>&1 || true
    cp "$out/debug/$app-$name-end.json" "$out/failed/$app-$name.json" 2>/dev/null || true
  fi
  return 0
}

build_apps || exit 1
maestro=$(maestro_bin) || { echo "Maestro could not be fetched" >&2; exit 1; }
java -version 2>&1 | head -1
step "walk: the accounts made ready"
python3 flows/maestro/live/seed.py sweep || exit 1
python3 flows/maestro/live/seed.py seed "$out/walk.env" || exit 1

step "walk: booting $sim ($udid)"
xcrun simctl boot "$udid" 2>/dev/null
xcrun simctl bootstatus "$udid" -b >/dev/null
mode light
# A picture in Photos and a file under On My iPhone, for the pickers
# (Upload photos, Upload files).
python3 -B -c 'import sys, os; sys.path.insert(0, "flows/maestro/live"); import seed; open(sys.argv[1], "wb").write(seed.png(640, 480))' "$out/Phone picture.png"
xcrun simctl addmedia "$udid" "$out/Phone picture.png"
local_files=$(xcrun simctl listapps "$udid" | plutil -convert json -o - - |
  jq -r '.["com.apple.DocumentsApp"].GroupContainers["group.com.apple.FileProvider.LocalStorage"] // empty' | sed 's|^file://||')
if [ -n "$local_files" ]; then
  mkdir -p "$local_files/File Provider Storage"
  printf 'Uploaded from the phone by the walk.\n' > "$local_files/File Provider Storage/Phone note.txt"
else
  echo "walk: no On My iPhone folder found; the file upload has nothing to pick" >&2
fi
rm -f "$out/Phone picture.png"

for app in ${HN_WALK_APPS:-hearth talk}; do
  flows=flows/maestro/live/$app/ios
  [ -d "$flows" ] || { echo "walk: no flows for $app on iOS ($flows)" >&2; failed+=("walk-$app"); continue; }
  case $app in
    hearth) xcrun simctl install "$udid" "$keep/Hearth.app" ;;
    # Hearth is ended first: left in front it was what Maestro read while
    # Talk was still starting, and its touches then landed in Talk.
    talk) xcrun simctl terminate "$udid" com.danvics.hearth 2>/dev/null; xcrun simctl install "$udid" "$keep/HearthTalk.app" ;;
  esac
  for f in "$flows"/[0-9]*.yaml; do
    name=$(basename "$f" .yaml)
    case "$name" in
      00-*) ;;
      *) [ -z "${HN_WALK_FLOWS:-}" ] || echo "$name" | grep -Eq "$HN_WALK_FLOWS" || continue ;;
    esac
    # The paste flow's clipboard: Markdown as a chat answer or a file
    # writes it (a flow cannot fill the clipboard itself).
    case "$name" in
      *paste*) printf 'Pasted table\n\n| City | Nights |\n| --- | --- |\n| Lagos | 2 |\n| Accra | 3 |\n' | xcrun simctl pbcopy "$udid" ;;
    esac
    step "walk: $app $name"
    walk_flow "$app" "$name" "$f"
  done
  if [ "${HN_WALK_MODES:-light dark large}" != none ] && [ -f "$flows/tour.yaml" ]; then
    for m in ${HN_WALK_MODES:-light dark large}; do
      mode "$m"
      step "walk: $app tour ($m)"
      walk_flow "$app" "tour-$m" "$flows/tour.yaml" "$m"
    done
    mode light
  fi
  if [ -f "$flows/signout.yaml" ]; then
    step "walk: $app sign-out"
    walk_flow "$app" signout "$flows/signout.yaml"
  fi
done
xcrun simctl shutdown "$udid" 2>/dev/null
# The run's values held both accounts' sessions and passwords.
rm -f "$out/walk.env"
for n in "$out"/debug/*.xml; do
  [ -f "$n" ] || continue
  name=$(basename "$n" .xml)
  case " ${failed[*]-} " in *" walk-$name "*) echo "FAILED $name" ;; *) echo "passed $name" ;; esac
done | tee "$out/results.txt"
if [ ${#failed[@]} -gt 0 ]; then echo "failed: ${failed[*]}" >&2; exit 1; fi
