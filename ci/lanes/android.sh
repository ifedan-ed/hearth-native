#!/bin/bash
# image: native
# kvm: yes
#
# ci/lanes/android.sh [build|test|emulator|attached|maestro|release|play|play-start|live|store|walk|readium|livekit|talk-scroll|all] - the Android apps
# (Hearth, android/app; Hearth Talk, android/talk; both over android/shared):
#   build     the debug, benchmark and test APKs of both apps for the
#             emulator (x86_64), and lint
#   test      the JVM tests (the bindings over the host's core, against
#             the stand-in Hearth); HN_UNIT_TESTS=<filter> HN_UNIT_REPEAT=N
#             runs one class or test N times instead (use the full
#             package com.danvics.hearth.talk for the Talk module)
#   emulator  the UI tests of both apps on a phone and a tablet AVD, each in
#             light, dark and at font scale 2.0, against the stand-in
#             started here; the screenshots (Talk's: talk-<device>-<mode>-*);
#             and on the phone the speed budgets (plan 5.4):
#             the cold start to the Files list from the cache, measured
#             with am start on the benchmark build, and the transfer
#             budgets (a 64 MiB download and upload through the core);
#             HN_UI_REPEAT=N runs each UI test run N times anew (with
#             HN_ONLY or HN_CLASS, to judge a flake; ui-repeat.txt)
#   release   the release APK for phones (arm64-v8a, R8), unsigned:
#             ci/android-sign.sh signs it where the key is; neither
#             app's may hold REQUEST_INSTALL_PACKAGES, nor Talk's photo
#             access (release/*-permissions.txt)
#   play      both apps' Google Play AABs,
#             unsigned, and the proof that neither holds
#             REQUEST_INSTALL_PACKAGES nor Talk photo access
#             (play/*-permissions.txt)
#   play-start  a Google Play AAB (HN_PLAY_AAB, a path in the checkout,
#             required) installed on a phone AVD as Play would install it
#             (bundletool's universal APK, signed with a key made for the
#             run) and started: the app in front, no crash, no update
#             prompt, and Hearth on its Server screen (play-start/)
#   attached  the emulator step on a device already running (HN_DEVICE
#             phone or tablet names it; GitHub's emulator runner)
#   maestro   the Maestro flows (flows/maestro/*-android.yaml) on a
#             device already running (GitHub's emulator runner), the debug
#             build against the stand-in started here: their screenshots
#             and reports in maestro/ (Maestro on the PATH)
#   live      the debug build against a real Hearth with a temporary
#             account (HN_LIVE_*; see live() below)
#   walk      the live walk: the release builds of both apps on a phone,
#             used as a person uses them by Maestro's flows
#             (flows/maestro/live) against a real Hearth with two
#             temporary accounts, each step checked on the screen and on
#             Hearth (HN_LIVE_*; see walk() below)
#   store     Google Play's listing screenshots of both apps against a
#             real Hearth's review account (HN_LIVE_*; see store() below)
#   talk-scroll  the build, then the long chat's scrolling alone on the
#             tablet and the phone (HN_TRACE=1: with a system trace and
#             the frames' timelines)
#   all       (default) build, test, emulator, release, in that order
#
# Run on the test machine with `testrun native <checkout> android [step]`, on
# GitHub by .github/workflows/android.yml (build and test there; its
# emulator runs through android-emulator-runner), or anywhere the native
# image runs with /dev/kvm.
#
# Writes to $HN_OUT (default .work/out): apks/, unit/, shots/<HN_ONLY or
# all>/ (every screenshot, <device>-<mode>-<name>.png), instrument-*.txt, budgets.txt,
# release/.
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
out=${HN_OUT:-$root/.work/out}
mkdir -p "$out"
# Each run's pictures in a folder of its own (shots/<HN_ONLY, or all>), so
# a run of one step (talk, handoff) never clears another's.
shots=$out/shots/${HN_ONLY:-all}
export CARGO_BUILD_JOBS=${HN_JOBS:-$(nproc)}
# Use the Android image's installed compiler. Reading every target in
# rust-toolchain.toml through rustup would install Apple targets here too.
rust_version=$(sed -n 's/^channel = "\(.*\)"/\1/p' core/rust-toolchain.toml)
export RUSTUP_TOOLCHAIN=${rust_version:?missing Rust version in core/rust-toolchain.toml}
step() { echo "== $* ($(date +%H:%M:%S))"; }

# The core's own crates as changed now: a build machine's cargo target is
# shared by every checkout that runs there, and the copy of a checkout
# keeps its files' times, so a crate built later from another branch
# would otherwise pass for up to date (the workspace's crates rebuild,
# about a minute; their dependencies do not). The API's document and its
# list of operations too: the API crate's build script generates its
# types from them, and a stale copy built from another branch's document
# breaks the build.
find core/crates core/api -type f -exec touch {} +
target=${CARGO_TARGET_DIR:-$root/core/target}
apks=android/app/build/outputs/apk
talk_apks=android/talk/build/outputs/apk

# Gradle as the image has it (8.14.3, no wrapper jar in git):
# gradle_ ABIS TASKS... Both settings are required by the
# build files; every build here but the play step's is `direct`. The
# lane's test builds have the core's speed-lane switch on (LiveTransferSpeed
# calls it); its release and play steps and fastlane's builds have it off.
# Either way coreSwitchCheck, before every build, fails one whose core
# disagrees (docs/decisions.md, "The speed lane's switch").
gradle_() {
  local abis=$1; shift
  # No app build without the pinned Readium and the mended LiveKit in place.
  readium_fork || return 1
  livekit_fork || return 1
  (cd android && gradle --no-daemon --console=plain --stacktrace -Phearth.abis="$abis" -Phearth.speedLane=on -Phearth.push="${HN_PUSH:-off}" "$@")
}

# gradle_release ABIS TASKS...: as gradle_, the switch off,
# as a release ships.
gradle_release() {
  local abis=$1; shift
  # No app build without the pinned Readium and the mended LiveKit in place.
  readium_fork || return 1
  livekit_fork || return 1
  (cd android && gradle --no-daemon --console=plain --stacktrace -Phearth.abis="$abis" -Phearth.speedLane=off -Phearth.push="${HN_PUSH:-off}" "$@")
}

# Permissions Google Play reviews: installing apps, which no build holds
# (decisions.md, "The stores update the apps"); and broad photo access, which
# Talk never holds (photos come through the system's photo picker).
install_permission=android.permission.REQUEST_INSTALL_PACKAGES
photo_permissions="android.permission.READ_MEDIA_IMAGES android.permission.READ_MEDIA_VISUAL_USER_SELECTED android.permission.READ_EXTERNAL_STORAGE"

# permissions_of FILE: the permissions an APK, or an AAB's base module,
# declares (aapt2 dump permissions). An AAB's manifest is in protobuf
# form: it is put in a zip of its own and converted to binary first. The
# manifest alone: with the resource table, aapt2 convert also wants every
# resource file the table names, which the zip does not hold.
permissions_of() {
  local file=$1
  case $file in
    *.apk) aapt2 dump permissions "$file" ;;
    *.aab)
      local tmp; tmp=$(mktemp -d "$out/aab.XXXXXX")
      unzip -q "$file" base/manifest/AndroidManifest.xml -d "$tmp"
      jar cfM "$tmp/proto.zip" -C "$tmp/base/manifest" AndroidManifest.xml
      aapt2 convert --output-format binary -o "$tmp/binary.apk" "$tmp/proto.zip"
      aapt2 dump permissions "$tmp/binary.apk"
      rm -rf "$tmp" ;;
  esac
}

# Hearth's foreground services: read aloud's alone. Transfers have jobs of
# the person's own from Android 14 on, so Play has no data sync to review.
hearth_services="android.permission.FOREGROUND_SERVICE_DATA_SYNC=no android.permission.FOREGROUND_SERVICE_MEDIA_PLAYBACK=yes android.permission.RUN_USER_INITIATED_JOBS=yes"

# expect_permissions FILE REPORT PERMISSION=yes|no...: writes FILE's
# permissions to REPORT and fails unless each PERMISSION is there (yes)
# or absent (no).
expect_permissions() {
  local file=$1 report=$2 rc=0 pair name want have; shift 2
  permissions_of "$file" > "$report"
  for pair in "$@"; do
    name=${pair%=*} want=${pair#*=} have=no
    grep -q "'$name'" "$report" && have=yes
    echo "$(basename "$file"): $name $have"
    [ "$have" = "$want" ] || { echo "$(basename "$file"): expected $name $want" >&2; rc=1; }
  done
  return $rc
}

# The no's for each of Talk's photo permissions.
no_photos() { local p; for p in $photo_permissions; do echo "$p=no"; done; }

# A stopped publication can leave a revision stamp but no usable module.
# Check every module even on a cache hit.
readium_present() {
  local repo=$1 version=$2 name file
  for name in readium-shared readium-streamer readium-navigator; do
    file="$repo/$name/$version/$name-$version"
    [ -s "$file.pom" ] && [ -s "$file.aar" ] || return 1
  done
}

# Hearth's own Readium Kotlin (projects/hearth-readium-kotlin, branch
# hearth: upstream 3.3.0 plus Hearth's patches; never updated from
# upstream by itself), at the commit android/READIUM_REV pins. Its files
# are at .engine/readium-kotlin: ci/readium.sh unpack on this server and
# the test machine (testrun copies .engine with the worktree), ci/eas-run.sh's
# upload on EAS, the public copy's readium-kotlin/<commit> tag on GitHub
# (.github/actions/readium). Its shared, streamer and navigator modules
# are published to the local Maven repository at the version
# android/gradle/libs.versions.toml names (readium), the only place the
# app's build takes Readium from (android/settings.gradle.kts), and
# published again whenever the pinned commit changes. Readium's own
# build (its Gradle wrapper, buildSrc and plugins) stays apart from the
# app's: as an included build its plugins and Gradle version would meet
# the app's.
readium_fork() {
  local version rev src m2 got repo
  version=$(sed -n 's/^readium = { strictly = "\(.*\)" }$/\1/p' android/gradle/libs.versions.toml)
  [ -n "$version" ] || { echo "readium: no 'readium = { strictly = \"...\" }' in android/gradle/libs.versions.toml" >&2; return 1; }
  rev=$(tr -d '[:space:]' < android/READIUM_REV)
  src=.engine/readium-kotlin
  repo=${HOME}/.m2/repository/org/readium/kotlin-toolkit
  m2=$repo/readium-navigator/$version
  if [ "$(cat "$m2/.hearth-rev" 2>/dev/null)" = "$rev" ] && readium_present "$repo" "$version"; then
    return 0
  fi
  got=$(cat "$src/.engine-rev" 2>/dev/null || true)
  if [ "$got" != "$rev" ]; then
    echo "readium: .engine/readium-kotlin is ${got:-missing}, android/READIUM_REV pins $rev (ci/readium.sh unpack kotlin)" >&2
    return 1
  fi
  step "readium $version"
  # Only the three modules the app uses, at Hearth's version (the
  # command line's pom.version wins over the fork's gradle.properties).
  # Unsigned: the fork signs only when a signing key is given
  # (hearth-3.3.0-2), and a copy only this machine's builds read needs
  # none. Skipping the sign tasks from here is not enough: the
  # publication still lists the signature files and the publish fails.
  # Local builds consume compiled Android libraries and Maven metadata.
  # Skip Dokka's HTML rendering here. It can fail while rendering the
  # navigator's Javadoc, even with all three libraries built.
  (cd "$src" && ./gradlew --no-daemon --console=plain -Ppom.version="$version" \
    -x javaDocReleaseGeneration \
    :readium:readium-shared:publishToMavenLocal \
    :readium:readium-streamer:publishToMavenLocal \
    :readium:readium-navigator:publishToMavenLocal) || return 1
  readium_present "$repo" "$version" || { echo "readium: missing published AAR or POM for $version" >&2; return 1; }
  echo "$rev" > "$m2/.hearth-rev"
}

# LiveKit's SDK (Hearth Talk's calls) with two faults mended: android/livekit
# says what and why, and when to drop it. Everything comes from Maven
# Central, checked against the sums there. Published to the local Maven
# repository at the version android/gradle/libs.versions.toml names, and
# again whenever a file of android/livekit changes.
livekit_fork() {
  local version rev m2 f
  version=$(sed -n 's/^livekit = { strictly = "\(.*\)" }$/\1/p' android/gradle/libs.versions.toml)
  [ -n "$version" ] || { echo "livekit: no 'livekit = { strictly = \"...\" }' in android/gradle/libs.versions.toml" >&2; return 1; }
  rev=$(cat android/livekit/{LICENSE,offer.patch,sender.patch,build.gradle.kts,settings.gradle.kts} android/livekit/stubs/android/net/*.java | sha256sum | cut -d' ' -f1)
  m2=${HOME}/.m2/repository/io/livekit/livekit-android/$version
  f=$m2/livekit-android-$version
  if [ "$(cat "$m2/.hearth-rev" 2>/dev/null)" = "$rev" ] && [ -s "$f.aar" ] && [ -s "$f.pom" ]; then
    return 0
  fi
  step "livekit $version"
  rm -rf "$m2"
  (cd android/livekit && gradle --no-daemon --console=plain -Phearth.livekit="$version" publishLocal) || return 1
  [ -s "$f.aar" ] && [ -s "$f.pom" ] || { echo "livekit: missing AAR or POM for $version" >&2; return 1; }
  echo "$rev" > "$m2/.hearth-rev"
}

build() {
  step build
  local rc=0
  # Lint in a run of its own: beside Kotlin's compiler, which keeps its
  # memory until Gradle ends, the two were ended by the machine.
  # --continue: every module's lint report is written, failing or not.
  gradle_ x86_64 --continue assembleDebug assembleBenchmark assembleDebugAndroidTest || rc=$?
  gradle_ x86_64 --continue lintDebug || rc=$?
  rm -rf "$out/apks" && mkdir -p "$out/apks"
  for m in app talk shared; do
    cp "android/$m/build/reports/lint-results-debug.html" "$out/apks/$m-lint-results-debug.html" 2>/dev/null || true
    cp "android/$m/build/reports/lint-results-debug.txt" "$out/apks/$m-lint-results-debug.txt" 2>/dev/null || true
  done
  [ $rc = 0 ] || return $rc
  cp "$apks/debug/app-debug.apk" "$apks/benchmark/app-benchmark.apk" \
    "$apks/androidTest/debug/app-debug-androidTest.apk" "$out/apks/"
  cp "$talk_apks/debug/talk-debug.apk" "$talk_apks/androidTest/debug/talk-debug-androidTest.apk" "$out/apks/"
  ls -l "$out/apks"
}

# Gradle can complete a filtered task with no executed cases. Require
# evidence from its own module, including when a filter matched only skips.
unit_results() {
  python3 - "$1" <<'PY'
import pathlib, sys, xml.etree.ElementTree as ET
folder = pathlib.Path("android", sys.argv[1], "build", "test-results", "testDebugUnitTest")
cases = [case for report in folder.glob("TEST-*.xml") for case in ET.parse(report).iter("testcase")]
ran = [case for case in cases if case.find("skipped") is None]
print(f"{sys.argv[1]}: {len(ran)} JVM cases ran, {len(cases) - len(ran)} skipped")
if not ran or any(case.find("failure") is not None or case.find("error") is not None for case in ran):
    sys.exit("No successful JVM run for " + sys.argv[1])
PY
}

unit() {
  step JVM tests
  local rc=0
  # HN_UNIT_TESTS: one class or test of the app (gradle's --tests filter)
  # run HN_UNIT_REPEAT times (default 1), each run anew (--rerun): a
  # flaky test's proof. The count of runs passed goes to unit-repeat.txt.
  if [ -n "${HN_UNIT_TESTS:-}" ]; then
    local n=${HN_UNIT_REPEAT:-1} passed=0 i module=app
    [[ "$n" =~ ^[1-9][0-9]*$ ]] || { echo "HN_UNIT_REPEAT must be positive" >&2; return 2; }
    case "$HN_UNIT_TESTS" in com.danvics.hearth.talk.*) module=talk ;; esac
    for i in $(seq 1 "$n"); do
      if gradle_ x86_64 ":${module}:testDebugUnitTest" --rerun --tests "$HN_UNIT_TESTS" && unit_results "$module"; then
        passed=$((passed + 1))
      else
        rc=1
        mkdir -p "$out/unit-failed/$i"
        cp -r "android/$module/build/test-results/testDebugUnitTest/." "$out/unit-failed/$i/" 2>/dev/null || true
      fi
      echo "== $HN_UNIT_TESTS: run $i of $n, $passed passed"
    done
    echo "$HN_UNIT_TESTS: $passed of $n runs passed" | tee "$out/unit-repeat.txt"
    return $rc
  fi
  gradle_ x86_64 testDebugUnitTest || rc=$?
  unit_results app || rc=1
  unit_results talk || rc=1
  rm -rf "$out/unit" && mkdir -p "$out/unit"
  cp -r android/app/build/test-results/testDebugUnitTest/. "$out/unit/" 2>/dev/null || true
  cp -r android/talk/build/test-results/testDebugUnitTest/. "$out/unit/" 2>/dev/null || true
  return $rc
}

release() {
  step release
  gradle_release arm64-v8a assembleRelease
  rm -rf "$out/release" && mkdir -p "$out/release"
  cp "$apks/release/app-release-unsigned.apk" "$out/release/"
  cp "$talk_apks/release/talk-release-unsigned.apk" "$out/release/"
  # shellcheck disable=SC2086
  expect_permissions "$out/release/app-release-unsigned.apk" "$out/release/app-permissions.txt" "$install_permission=no" $hearth_services
  # shellcheck disable=SC2046
  expect_permissions "$out/release/talk-release-unsigned.apk" "$out/release/talk-permissions.txt" "$install_permission=no" $(no_photos)
  cp android/app/build/outputs/mapping/release/mapping.txt "$out/release/" 2>/dev/null || true
  sed -n 's/^val hearth\(Version\|Build\) = "\{0,1\}\([^"]*\)"\{0,1\}$/\1=\2/p' android/app/build.gradle.kts > "$out/release/version.txt"
  ls -l "$out/release"; cat "$out/release/version.txt"
}

# Both apps' Google Play AABs, unsigned (fastlane's play lane signs its
# own on GitHub), and the proof that neither may
# install apps.
play() {
  step play
  gradle_release arm64-v8a :app:bundleRelease :talk:bundleRelease
  rm -rf "$out/play" && mkdir -p "$out/play"
  cp android/app/build/outputs/bundle/release/app-release.aab android/talk/build/outputs/bundle/release/talk-release.aab "$out/play/"
  cp android/app/build/intermediates/merged_manifests/release/processReleaseManifest/AndroidManifest.xml "$out/play/app-merged-manifest.xml" 2>/dev/null || true
  # shellcheck disable=SC2086
  expect_permissions "$out/play/app-release.aab" "$out/play/app-permissions.txt" "$install_permission=no" $hearth_services
  # shellcheck disable=SC2046
  expect_permissions "$out/play/talk-release.aab" "$out/play/talk-permissions.txt" "$install_permission=no" $(no_photos)
  ls -l "$out/play"
}

# Google's bundletool, pinned by version and checksum, fetched once into
# the lane's cache: it turns a Play AAB into the APK a phone gets.
bundletool_version=1.18.1
bundletool_sha256=675786493983787ffa11550bdb7c0715679a44e1643f3ff980a529e9c822595c

bundletool_jar() {
  local jar=${XDG_CACHE_HOME:-$HOME/.cache}/hearth/bundletool-$bundletool_version.jar
  if ! echo "$bundletool_sha256  $jar" | sha256sum -c --status 2>/dev/null; then
    mkdir -p "$(dirname "$jar")"
    curl -fsSL -o "$jar.part" "https://github.com/google/bundletool/releases/download/$bundletool_version/bundletool-all-$bundletool_version.jar"
    echo "$bundletool_sha256  $jar.part" | sha256sum -c --status || { echo "bundletool $bundletool_version: checksum differs" >&2; rm -f "$jar.part"; return 1; }
    mv "$jar.part" "$jar"
  fi
  echo "$jar"
}

# play_start: the Play build started as a person gets it from Play. The
# AAB (HN_PLAY_AAB) becomes bundletool's universal APK, signed with a key
# made for this run (Play re-signs anyway; only the code and manifest
# matter here), installed fresh on a phone AVD and launched. It passes
# when the app is in front 10 s later, logcat has no crash of it, nothing
# on screen offers an update (decisions.md, "The stores update
# the apps"), and Hearth shows its Server screen. The release AAB
# is arm64-v8a; the x86_64 image runs it through Android's ARM translation.
play_start() {
  step play-start
  local aab=${HN_PLAY_AAB:?set HN_PLAY_AAB to the Play AAB (a path in the checkout)}
  [ -f "$aab" ] || { echo "play-start: no $aab" >&2; return 1; }
  local dir=$out/play-start jar
  rm -rf "$dir" && mkdir -p "$dir"
  jar=$(bundletool_jar)
  keytool -genkeypair -keystore "$dir/run.jks" -storepass play-start -keypass play-start -alias run \
    -keyalg RSA -keysize 2048 -validity 1 -dname CN=play-start >/dev/null 2>&1
  local package
  package=$(java -jar "$jar" dump manifest --bundle "$aab" --xpath /manifest/@package)
  java -jar "$jar" build-apks --bundle "$aab" --output "$dir/play.apks" --mode universal \
    --ks "$dir/run.jks" --ks-pass pass:play-start --ks-key-alias run --key-pass pass:play-start
  unzip -q -o "$dir/play.apks" universal.apk -d "$dir"
  boot playstart pixel_7
  adb install -r "$dir/universal.apk" >/dev/null
  adb logcat -c
  adb shell monkey -p "$package" -c android.intent.category.LAUNCHER 1 >/dev/null 2>&1
  sleep 10
  adb exec-out screencap -p > "$dir/started.png"
  adb shell uiautomator dump /data/local/tmp/ui.xml >/dev/null 2>&1 || true
  adb shell cat /data/local/tmp/ui.xml > "$dir/ui.xml"
  adb logcat -d > "$dir/logcat.txt"
  local bad=()
  adb shell dumpsys activity activities | grep -E "topResumedActivity|mResumedActivity" | grep -q "$package/" || bad+=("not in front")
  grep -A3 "FATAL EXCEPTION" "$dir/logcat.txt" | grep -q "Process: $package" && bad+=("crashed")
  grep -qE 'text="(Update available|Update Hearth|Update)"' "$dir/ui.xml" && bad+=("offers an update")
  if [ "$package" = "$pkg" ]; then
    grep -q 'text="Server"' "$dir/ui.xml" && grep -q 'text="Continue"' "$dir/ui.xml" || bad+=("no Server screen")
  fi
  halt
  if [ ${#bad[@]} -gt 0 ]; then
    echo "play-start $package: ${bad[*]}" | tee "$dir/result.txt" >&2
    return 1
  fi
  echo "play-start $package: started, in front, no crash, no update offered" | tee "$dir/result.txt"
}

# --- The emulator ----------------------------------------------------------

image="system-images;android-35;google_apis;x86_64"
origin=http://127.0.0.1:18990
pkg=com.danvics.hearth
runner=$pkg.test/androidx.test.runner.AndroidJUnitRunner
talk_pkg=com.danvics.hearth.talk
talk_runner=$talk_pkg.test/androidx.test.runner.AndroidJUnitRunner
failed=()

standin() {
  local bin=$target/debug/hearth-standin
  [ -x "$bin" ] || (cd core && cargo build -p hearth-core-standin --locked)
  "$bin" --listen 127.0.0.1:18990 > "$out/standin.log" 2>&1 &
  standin_pid=$!
  for _ in $(seq 1 50); do (echo > /dev/tcp/127.0.0.1/18990) 2>/dev/null && return 0; sleep 0.2; done
  echo "the stand-in did not start" >&2; return 1
}

# boot NAME DEVICE: a fresh AVD of DEVICE (avdmanager's device id), booted
# headless with KVM, animations off, the stand-in reachable at $origin.
# HN_GPU: the emulator's renderer (swiftshader_indirect unless set; the
# release walk's Office pages have taken that one down).
# DISPLAY (optional, WIDTHxHEIGHT@DENSITY) replaces the device's own
# screen: Play's listing wants sizes no stock profile has (a 9:16 phone,
# a 7-inch tablet).
boot() {
  local name=$1 device=$2 display=${3:-}
  export ANDROID_AVD_HOME=$HOME/.android/avd
  mkdir -p "$ANDROID_AVD_HOME"
  echo no | avdmanager create avd -f -n "$name" -k "$image" -d "$device" >/dev/null
  printf 'hw.ramSize=3072\nhw.keyboard=yes\ndisk.dataPartition.size=4G\n' >> "$ANDROID_AVD_HOME/$name.avd/config.ini"
  if [ -n "$display" ]; then
    local size=${display%@*} w h
    w=${size%x*}; h=${size#*x}
    sed -i '/^hw.lcd.width=/d; /^hw.lcd.height=/d; /^hw.lcd.density=/d; /^skin.name=/d; /^skin.path=/d; /^hw.initialOrientation=/d' \
      "$ANDROID_AVD_HOME/$name.avd/config.ini"
    printf 'hw.lcd.width=%s\nhw.lcd.height=%s\nhw.lcd.density=%s\nskin.name=%s\nskin.path=_no_skin\nhw.initialOrientation=%s\n' \
      "$w" "$h" "${display#*@}" "$size" "$([ "$w" -gt "$h" ] && echo landscape || echo portrait)" >> "$ANDROID_AVD_HOME/$name.avd/config.ini"
  fi
  # HN_EMU_AUDIO=1 (the live call check): the device keeps its sound
  # devices, fed by no host device (the microphone hears silence), so a
  # call's audio is captured and sent; otherwise none at all.
  local audio=(-no-audio)
  [ -n "${HN_EMU_AUDIO:-}" ] && { audio=(); export QEMU_AUDIO_DRV=none; }
  # HN_EMU_CAMERA=1 (the live call check): both cameras emulated (a moving
  # test picture drawn by the emulator, no host camera), so a video call
  # sends a real picture.
  local camera=()
  [ -n "${HN_EMU_CAMERA:-}" ] && camera=(-camera-back emulated -camera-front emulated)
  # HN_EMU_DNS (optional, comma-separated addresses): the device's DNS
  # servers instead of the host's. A host whose resolver is a local stub
  # (127.0.0.53) can leave the device's lookups refused: its network is
  # then never validated and WorkManager's and the sync adapters' work,
  # which wait for a validated network, never run.
  local dns=()
  [ -n "${HN_EMU_DNS:-}" ] && dns=(-dns-server "$HN_EMU_DNS")
  emulator -avd "$name" -no-window "${audio[@]}" "${camera[@]}" "${dns[@]}" -no-boot-anim -no-snapshot -gpu "${HN_GPU:-swiftshader_indirect}" \
    -accel on -cores 4 > "$out/emulator-$name.log" 2>&1 &
  emu_pid=$!
  timeout 120 adb wait-for-device
  local t=0
  until [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; do
    sleep 3; t=$((t + 3))
    [ $t -lt 400 ] || { echo "$name did not boot" >&2; tail -30 "$out/emulator-$name.log" >&2; return 1; }
  done
  prepare
  echo "$name booted in ${t}s: $(adb shell wm size | tr -d '\r') $(adb shell wm density | tr -d '\r')"
}

# A booted device made ready: animations off, no error dialogs of other
# apps, the screen awake, the
# stand-in reachable at $origin, and Chrome (it opens Hearth's page for
# the device grant) without its first-run screens.
prepare() {
  for s in window_animation_scale transition_animation_scale animator_duration_scale; do adb shell settings put global $s 0; done
  # A slow runner makes other apps (the launcher) "not responding"; their
  # dialogs would cover the screens being checked.
  adb shell settings put global hide_error_dialogs 1
  # A 24-hour clock, as the design's pictures show times.
  adb shell settings put system time_12_24 24
  adb shell input keyevent 82 || true
  adb shell 'echo "chrome --no-first-run --disable-fre --no-default-browser-check" > /data/local/tmp/chrome-command-line'
  adb shell am set-debug-app --persistent com.android.chrome >/dev/null 2>&1 || true
  adb reverse tcp:18990 tcp:18990
}

halt() {
  adb emu kill >/dev/null 2>&1 || true
  wait "$emu_pid" 2>/dev/null || true
}

# mode NAME: light, dark, or large (light at font scale 2.0).
mode() {
  case $1 in
    light) adb shell cmd uimode night no; adb shell settings put system font_scale 1.0 ;;
    dark) adb shell cmd uimode night yes; adb shell settings put system font_scale 1.0 ;;
    large) adb shell cmd uimode night no; adb shell settings put system font_scale 2.0 ;;
  esac
  sleep 2
  device_ready
}

# device_ready: waits (two minutes at most) until adb sees the device and
# it reports booted, then puts the stand-in's tunnel back. A mode switch
# restarts every activity; on GitHub's software-drawn phone emulator adb
# was lost a few seconds after one (run 47506822655, attempts 1 and 2, at
# the dark pass's start), and the next am instrument then ended the whole
# lane with no test run. adb's reverse tunnel goes with the connection: a
# device lost and found again reached nothing at $origin, and every test
# of the runs after it failed as Offline (run 48425605888, phone-large).
device_ready() {
  timeout 120 adb wait-for-device || { echo "the device did not come back to adb in 120 s" >&2; return 0; }
  local i
  for i in $(seq 1 120); do
    if [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; then
      tunnel
      return 0
    fi
    sleep 1
  done
  echo "the device was not booted 120 s after it came back to adb" >&2
}

# tunnel: the stand-in reachable from the device at $origin, made again when
# missing: through adb (adb reverse), or with way=net past it (net_tunnel).
tunnel() {
  if [ "${way:-}" = net ]; then net_tunnel && return 0; fi
  adb reverse --list 2>/dev/null | grep -q 'tcp:18990 tcp:18990' || adb reverse tcp:18990 tcp:18990 >/dev/null || true
  adb reverse --list 2>/dev/null | grep -q 'tcp:18990 tcp:18990' || echo "the stand-in's tunnel could not be made again" >&2
}

# net_tunnel: the device's own port handed on to the host over the
# emulator's network (10.0.2.2), past adb. A photo of megabytes sent
# through adb's reverse tunnel broke adb's connection on GitHub, four times
# of four in ShareFlowTest's photosAndAFileSharedWithTalkOpen (runs
# 53185211317 and 53199215149, phone). Airplane mode cuts this way, so the
# runs that use it keep adb's. Fails when the device's nc cannot do it.
net_tunnel() {
  net_answers && return 0
  adb reverse --remove tcp:18990 >/dev/null 2>&1 || true
  adb shell 'setsid toybox nc -s 127.0.0.1 -p 18990 -L toybox nc 10.0.2.2 18990 >/dev/null 2>&1 </dev/null &' || true
  local i
  for i in 1 2 3 4 5; do net_answers && return 0; sleep 1; done
  echo "no way to the stand-in past adb; through adb then" >&2
  net_end
  return 1
}

# net_answers: whether the stand-in answers on the device, and not through adb.
net_answers() {
  ! adb reverse --list 2>/dev/null | grep -q 'tcp:18990 tcp:18990' &&
    adb shell 'printf "GET / HTTP/1.0\r\n\r\n" | timeout 5 toybox nc 127.0.0.1 18990' 2>/dev/null | grep -aq '^HTTP/1'
}

# net_end: back to adb's tunnel (the listening nc ended, its port free).
net_end() {
  way=
  adb shell 'pkill -f "[n]c -s 127.0.0.1 -p 18990"' >/dev/null 2>&1 || true
  tunnel
}

# instrument PREFIX ARGS...: one am instrument run (its log
# instrument-PREFIX.txt, its shots PREFIX-*), a failure recorded with the
# device's logcat. HN_UI_REPEAT=N runs each call N times anew instead, as
# PREFIX-r1 .. PREFIX-rN, and appends "PREFIX: passed P of N" to
# ui-repeat.txt: how a suspected flake in one class is judged (with
# HN_ONLY or HN_CLASS to keep the run to that class).
instrument() {
  local prefix=$1; shift
  local n=${HN_UI_REPEAT:-}
  if [ -z "$n" ]; then
    instrument_once "$prefix" "$@"
    return 0
  fi
  local i passed=0 before
  for i in $(seq 1 "$n"); do
    before=${#failed[@]}
    instrument_once "$prefix-r$i" "$@"
    [ "${#failed[@]}" = "$before" ] && passed=$((passed + 1))
  done
  echo "$prefix: passed $passed of $n" | tee -a "$out/ui-repeat.txt"
}

instrument_once() {
  local prefix=$1; shift
  local log=$out/instrument-$prefix.txt
  # Check before am instrument takes the device's UI automation connection.
  wait_past_anr
  adb logcat -c 2>/dev/null || true
  # Each run starts with the stand-in reachable (a device lost in an
  # earlier run's last seconds came back without its tunnel).
  tunnel
  # adb ending in an error means the device was lost, not a test result
  # (GitHub's emulators, now and then): once the device is back the run
  # is made again whole, once, its log after the lost one's; lost twice,
  # it is recorded as failed with the logcat, and the lane goes on to its
  # other runs instead of stopping.
  if ! adb shell am instrument -w -e hearthOrigin "$origin" -e shots "$prefix" "$@" "${use_runner:-$runner}" | tr -d '\r' | tee "$log"; then
    echo "UI tests $prefix: adb lost the device; the run again" | tee -a "$log" >&2
    device_ready
    # What the run needs in place and has used up by now.
    if [ -n "${before_again:-}" ]; then $before_again; fi
    if ! adb shell am instrument -w -e hearthOrigin "$origin" -e shots "$prefix" "$@" "${use_runner:-$runner}" | tr -d '\r' | tee -a "$log"; then
      echo "UI tests $prefix: adb lost the device again" | tee -a "$log" >&2
      device_ready
    fi
  fi
  grep -Eq '^OK \([1-9][0-9]* tests?\)' "$log" || { failed+=("$prefix"); echo "UI tests failed or empty: $prefix" >&2; adb logcat -d > "$out/logcat-$prefix.txt" 2>/dev/null || true; }
}

pull_shots() {
  mkdir -p "$shots"
  for p in $pkg $talk_pkg; do
    adb pull "/sdcard/Android/data/$p/files/shots/." "$shots/" >/dev/null 2>&1 || true
    adb shell rm -rf "/sdcard/Android/data/$p/files/shots"
  done
  adb pull /data/local/tmp/hearth-shots/. "$shots/" >/dev/null 2>&1 || true
  adb shell rm -rf /data/local/tmp/hearth-shots
}

# talk_unasked: Hearth Talk's permissions as on a phone that was never asked.
# Taking one away ends the app's process, so only between runs.
# GitHub's emulator drops off adb now and then: waited for, as before each run.
talk_unasked() {
  local perm
  device_ready
  for perm in RECORD_AUDIO CAMERA POST_NOTIFICATIONS; do
    adb shell pm revoke $talk_pkg android.permission.$perm 2>/dev/null || true
    adb shell pm clear-permission-flags $talk_pkg android.permission.$perm user-set user-fixed || device_ready
  done
}

# talk_refuse: refused for good; Android does not ask again.
talk_refuse() {
  local perm
  talk_unasked
  for perm in RECORD_AUDIO CAMERA POST_NOTIFICATIONS; do adb shell pm set-permission-flags $talk_pkg android.permission.$perm user-set user-fixed || device_ready; done
}

# talk_permissions NAME: calls on a phone that allowed nothing beforehand
# (CallPermissionsTest), each test on a phone never asked, the last on one
# that refused for good. The permissions come back after.
talk_permissions() {
  local name=$1 t perm
  local use_runner=$talk_runner c=com.danvics.hearth.talk.CallPermissionsTest
  for t in aCallAsksAndTurnsThemOn aRingShowsAndAnsweringAsks aPhotoAndAVoiceNoteAsk; do
    talk_unasked
    instrument "talk-$name-$t" -e class $c#$t
  done
  talk_refuse
  instrument "talk-$name-refused" -e class $c#refusedForGoodACallGoesOn
  talk_unasked
  for perm in RECORD_AUDIO CAMERA POST_NOTIFICATIONS; do adb shell pm grant $talk_pkg android.permission.$perm 2>/dev/null || true; done
}

# talk_share NAME: this phone's screen shared with someone else in a call
# (ShareScreenTest), over a LiveKit server of the run's own: the release
# Hearth runs, in the lane's container. Signalling comes through adb's tunnel,
# media to the host as the emulator sees it (10.0.2.2).
# LiveKit 2.29.2 now and then loses an offer on a slow device, and then
# nothing new is published in that call (its issue 1088, mended after 2.32.0):
# a run that failed is made once more, both kept and said. To go with the
# LiveKit that has it mended.
livekit_version=1.14.1
livekit_sha256=29343c0fec9fd0ef87e68fd339eb7aae4b8c9c22217db7b5695bb0290f91eb54
talk_share() {
  local name=$1 dir=$target/livekit-$livekit_version lk secret
  secret=$(od -An -N24 -tx1 /dev/urandom | tr -d ' \n')
  if [ ! -x "$dir/livekit-server" ]; then
    mkdir -p "$dir"
    curl -fsSL -o "$dir/livekit.tar.gz" "https://github.com/livekit/livekit/releases/download/v$livekit_version/livekit_${livekit_version}_linux_amd64.tar.gz"
    echo "$livekit_sha256  $dir/livekit.tar.gz" | sha256sum -c - >/dev/null
    tar -xzf "$dir/livekit.tar.gz" -C "$dir" livekit-server
  fi
  "$dir/livekit-server" --config-body "$(printf '%s\n' 'port: 7880' 'rtc:' '  tcp_port: 7881' '  udp_port: 7882' '  use_external_ip: false' \
    '  node_ip: 10.0.2.2' '  enable_loopback_candidate: true' 'keys:' "  test: $secret")" > "$out/livekit-$name.log" 2>&1 &
  lk=$!
  adb reverse tcp:7880 tcp:7880 >/dev/null
  local before=${#failed[@]} share=(-e timeout_msec 300000 -e livekitSecret "$secret" -e class com.danvics.hearth.talk.ShareScreenTest)
  use_runner=$talk_runner instrument "talk-$name-share" "${share[@]}"
  if [ -z "${HN_UI_REPEAT:-}" ] && [ "${#failed[@]}" -gt "$before" ]; then
    unset 'failed[-1]'
    echo "talk-$name-share failed once; the run again" | tee -a "$out/ui-repeat.txt"
    use_runner=$talk_runner instrument "talk-$name-share-again" "${share[@]}"
  fi
  kill "$lk" 2>/dev/null || true
  wait "$lk" 2>/dev/null || true
}

# Hearth signed in on the device, for Talk's handoff flow (see talk_tests).
hearth_signed_in() {
  adb shell am instrument -w -e hearthOrigin "$origin" -e class com.danvics.hearth.HandoffSide#signIn "$runner" || true
}

# talk_tests NAME: Hearth Talk's UI tests on the device adb sees, in light,
# dark and at the largest text, screenshots talk-NAME-<mode>-*.png.
talk_tests() {
  local name=$1
  adb install -r -t "$talk_apks/debug/talk-debug.apk" >/dev/null
  adb install -r -t "$talk_apks/androidTest/debug/talk-debug-androidTest.apk" >/dev/null
  # The permissions its flows use, granted as a person would.
  for perm in RECORD_AUDIO CAMERA POST_NOTIFICATIONS; do adb shell pm grant $talk_pkg android.permission.$perm 2>/dev/null || true; done
  # Talk's photos go past adb, which they broke (net_tunnel).
  way=net
  tunnel
  # Hearth too, for the handoff flow (signed in before each round).
  # HN_TALK_CLASS: only these Talk tests (Class or Class#test, a run each), light
  # unless HN_CLASS_MODES names others (a
  # quick look at one while fixing it, as HN_CLASS for Hearth's);
  # `permissions` is the runs with nothing allowed beforehand, `share` the
  # shared screen over a LiveKit server.
  if [ -n "${HN_TALK_CLASS:-}" ]; then
    local c
    for m in ${HN_CLASS_MODES:-light}; do
      mode $m
      for c in $HN_TALK_CLASS; do
        if [ "$c" = permissions ]; then talk_permissions "$name"
        elif [ "$c" = share ]; then talk_share "$name"
        else use_runner=$talk_runner instrument "talk-$name-${c##*[.#]}-$m" -e class "$c"; fi
      done
    done
    net_end
    return 0
  fi
  adb install -r -t "$apks/debug/app-debug.apk" >/dev/null
  adb install -r -t "$apks/androidTest/debug/app-debug-androidTest.apk" >/dev/null
  for m in light dark large; do
    mode $m
    instrument "handoff-$name-$m" -e class com.danvics.hearth.HandoffSide#signIn
    # The handoff flow ends with Hearth signed out: a run made again after a
    # lost device needs it signed in again.
    # LiveTalkPresence and LiveTalkMatrix run against live Hearth only (live, HN_ONLY=talk-presence, talk-call).
    before_again=hearth_signed_in use_runner=$talk_runner instrument "talk-$name-$m" -e notClass com.danvics.hearth.talk.LiveTalkPresence,com.danvics.hearth.talk.LiveTalkMatrix,com.danvics.hearth.talk.LiveCallPair,com.danvics.hearth.talk.LiveTyping,com.danvics.hearth.talk.CallPermissionsTest,com.danvics.hearth.talk.ShareScreenTest
  done
  mode light
  talk_permissions "$name"
  talk_share "$name"
  talk_scroll "$name"
  net_end
}

# talk_scroll NAME: how a chat of 5,000 messages scrolls (the samples'
# long chat), on the benchmark build (not debuggable, compiled as
# installed) started plainly and flung by the system's own touches, in
# real time: the open, then 40 flings back through its history, older
# pages of 50 read on the way. The system's frame statistics over the
# flings go to talk-long-NAME.txt and budgets.txt. Informational: an
# emulator draws in software, so its frame times are not a phone's; a
# column that built every row, or laid out anew each frame, shows as
# times that grow with each fling. (Under the UI tests the frames follow
# the test's own clock, so nothing can be read from them there.)
talk_scroll() {
  local name=$1
  step "talk long chat ($name)"
  adb install -r -d "$talk_apks/benchmark/talk-benchmark.apk" >/dev/null
  adb shell cmd package compile -f -m speed-profile $talk_pkg >/dev/null
  adb shell am force-stop $talk_pkg
  adb shell am start -W -n $talk_pkg/.app.TalkActivity --ez hearth.talk.samples true --ei hearth.talk.samples.long 5000 >/dev/null
  sleep 5
  local size sw sh
  size=$(adb shell wm size | tr -d '\r' | sed -n 's/.*: \([0-9]*\)x\([0-9]*\)$/\1 \2/p' | tail -1)
  read -r sw sh <<<"$size"
  mkdir -p "$shots"
  if ! tap "Kemi Alabi"; then failed+=("talk-long-$name"); adb install -r -d "$talk_apks/debug/talk-debug.apk" >/dev/null; return 0; fi
  sleep 4
  adb exec-out screencap -p > "$shots/talk-$name-long-open.png"
  {
    echo "messages 5000; 40 flings towards older messages; benchmark build"
    # Two rounds of 20 flings, each with its own statistics: the second
    # starts some 1,000 messages in.
    # HN_TRACE=1: a system trace of the flings as well (Perfetto:
    # scheduling, the frames, the views; talk-trace-NAME.pftrace).
    if [ "${HN_TRACE:-}" = 1 ]; then
      adb shell rm -f /data/misc/perfetto-traces/talk.pftrace
      adb shell perfetto --background -o /data/misc/perfetto-traces/talk.pftrace -t 40s -b 96mb \
        -a $talk_pkg sched freq gfx view input am >/dev/null 2>&1 || true
      sleep 1
    fi
    for round in 1 2; do
      adb shell dumpsys gfxinfo $talk_pkg reset >/dev/null
      for _ in $(seq 20); do adb shell input swipe $((sw / 2)) $((sh / 3)) $((sw / 2)) $((sh * 3 / 4)) 120; sleep 0.6; done
      sleep 1
      # Each frame's timeline (its input, animation, layout and drawing).
      adb shell dumpsys gfxinfo $talk_pkg framestats | tr -d '\r' > "$out/talk-framestats-$name-r$round.txt"
      adb shell dumpsys gfxinfo $talk_pkg | tr -d '\r' \
        | grep -E 'Total frames rendered|Janky frames:|50th percentile|90th percentile|95th percentile|99th percentile|Number Slow UI thread|Number Missed Vsync' \
        | sed "s/^ */round $round: /"
    done
    if [ "${HN_TRACE:-}" = 1 ]; then
      sleep 20
      adb pull /data/misc/perfetto-traces/talk.pftrace "$out/talk-trace-$name.pftrace" >/dev/null 2>&1 || true
    fi
    adb exec-out screencap -p > "$shots/talk-$name-long-flung.png"
    # The emulator's own floor, the same flings over the system's
    # Settings (a plain native list): a software-drawn emulator's frames
    # are slow for every app, so the chat's are read against these.
    adb shell am force-stop com.android.settings
    adb shell am start -W -a android.settings.SETTINGS >/dev/null
    sleep 3
    adb shell dumpsys gfxinfo com.android.settings reset >/dev/null
    for _ in $(seq 20); do
      adb shell input swipe $((sw / 2)) $((sh * 3 / 4)) $((sw / 2)) $((sh / 3)) 120; sleep 0.3
      adb shell input swipe $((sw / 2)) $((sh / 3)) $((sw / 2)) $((sh * 3 / 4)) 120; sleep 0.3
    done
    sleep 1
    adb shell dumpsys gfxinfo com.android.settings | tr -d '\r' \
      | grep -E 'Total frames rendered|Janky frames:|50th percentile|90th percentile|95th percentile|99th percentile|Number Slow UI thread|Number Missed Vsync' \
      | sed "s/^ */floor (Settings): /"
    adb shell am force-stop com.android.settings
  } | tee "$out/talk-long-$name.txt"
  awk -v dev="$name" '/^floor/ && /50th percentile/ { f50 = $NF; next } /^floor/ && /95th percentile/ { f95 = $NF; next } /^floor/ { next }
    /50th percentile/ { p50 = p50 " " $NF } /95th percentile/ { p95 = p95 " " $NF } /Total frames/ { n = n " " $NF }
    END { printf "speed-talk-long-chat-frames%s; median%s; 95th%s; the emulator floor (Settings) median %s 95th %s (%s; two rounds of 20 flings in 5,000 messages; informational)\n", n, p50, p95, f50, f95, dev }' \
    "$out/talk-long-$name.txt" | tee -a "$out/budgets.txt"
  adb shell am force-stop $talk_pkg
  adb install -r -d "$talk_apks/debug/talk-debug.apk" >/dev/null
}

# Milliseconds from am start's "Fully drawn ... +1s23ms" line.
drawn_ms() {
  sed -n 's/.*Fully drawn [^ ]* +\(\([0-9]*\)s\)\{0,1\}\([0-9]*\)ms.*/\2 \3/p' | head -1 | awk '{ if (NF == 2) print $1 * 1000 + $2; else print $1 }'
}

# launches LABEL [ACTIVITY]: eleven cold launches of the installed app
# (MainActivity, or ACTIVITY); the first is
# a warm-up, the median of the other ten is recorded as LABEL. For each:
# am start's first frame, its "Fully drawn" (the Files list from the
# cache: FolderPane's ReportDrawnWhen), and the app's own marks.
launches() {
  local label=$1 activity=${2:-.app.MainActivity} totals=() drawn=() rows=()
  for i in $(seq 0 10); do
    adb shell am force-stop $pkg
    adb logcat -c
    local r; r=$(adb shell am start -W -n "$pkg/$activity" --es hearth.origin "$origin" | tr -d '\r')
    sleep 3
    local log; log=$(adb logcat -d)
    local d; d=$(drawn_ms <<<"$log")
    local t; t=$(sed -n 's/^TotalTime: //p' <<<"$r")
    local marks; marks=$(grep -o 'hearth.timing: start-[a-z-]* +[0-9]*' <<<"$log" | sed 's/hearth.timing: //' | tr '\n' ' ')
    echo "$label launch $i: first frame ${t} ms, fully drawn ${d:-none} ms; $marks"
    [ "$i" = 0 ] && continue
    totals+=("$t"); drawn+=("${d:-99999}")
    rows+=("$(sed -n 's/.*start-first-rows +\([0-9]*\).*/\1/p' <<<"$marks")")
  done
  median() { printf '%s\n' "$@" | sort -n | sed -n 5,6p | awk '{s+=$1} END {print s/NR}'; }
  {
    echo "cold-start-$label-first-frame-median-ms $(median "${totals[@]}")"
    echo "cold-start-$label-files-list-median-ms $(median "${drawn[@]}") (budget 400)"
    [ "$label" = floor ] || echo "cold-start-$label-first-rows-mark-median-ms $(median "${rows[@]}")"
    echo "cold-start-$label-files-list-all-ms ${drawn[*]}"
  } | tee -a "$out/budgets.txt"
  if [ "$label" = floor ]; then floor_median=$(median "${drawn[@]}"); else cold_median=$(median "${drawn[@]}"); fi
}

# The 10,000-entry folder's budget (plan 5.4: first rows in 50 ms), on
# the benchmark build, compiled, with /Big cached by StartupPrepare: the
# app is started, the row "Big" found in uiautomator's dump of the screen
# and tapped, and the app's span (tap to the first frame with rows,
# hearth.timing "folder-first-rows /Big") read from the log. Ten times.
big_open() {
  local vals=()
  for i in $(seq 1 10); do
    adb shell am force-stop $pkg
    adb shell am start -W -n $pkg/.app.MainActivity --es hearth.origin "$origin" >/dev/null
    sleep 2
    # The app opens on Home; Files is one tap away.
    tap Files || true
    sleep 1
    wait_past_anr
    adb shell uiautomator dump /data/local/tmp/ui.xml >/dev/null || true
    adb shell cat /data/local/tmp/ui.xml > "$out/big-open-ui.xml" || true
    local b; b=$(grep -o 'text="Big"[^>]*bounds="[^"]*"' "$out/big-open-ui.xml" | sed 's/.*bounds="\[\([0-9]*\),\([0-9]*\)\]\[\([0-9]*\),\([0-9]*\)\]"/\1 \2 \3 \4/' | head -1 || true)
    [ -n "$b" ] || { echo "no row Big on screen (big-open-ui.xml)" >&2; failed+=(big-open); return 0; }
    read -r x1 y1 x2 y2 <<<"$b"
    adb logcat -c
    adb shell input tap $(((x1 + x2) / 2)) $(((y1 + y2) / 2))
    sleep 2
    local ms; ms=$(adb logcat -d -s hearth.timing:I | sed -n 's/.*folder-first-rows \/Big \([0-9.]*\).*/\1/p' | tail -1 || true)
    echo "open /Big $i: first rows ${ms:-none} ms"
    vals+=("${ms:-99999}")
  done
  local m; m=$(printf '%s\n' "${vals[@]}" | sort -n | sed -n 5,6p | awk '{s+=$1} END {print s/NR}')
  echo "big-first-rows-cached-median-ms $m (budget 50) all: ${vals[*]}" | tee -a "$out/budgets.txt"
  awk -v m="$m" 'BEGIN { exit !(m <= 50) }' || { failed+=(big-open); echo "/Big over budget: $m ms" >&2; }
}

# The cold start budget (plan 5.4: 400 ms on phones to a usable Files list
# from the cache): the debug build signs in and lists / (StartupPrepare),
# the benchmark build (debuggable off) is installed over it keeping that
# data, and launched cold: first as installed (a sideloaded APK runs on
# the JIT until the device compiles it), then after the compile Android
# does when the device is idle (speed-profile, from the baseline profiles
# the APK carries). The budget is judged on the second: the state the app
# is in from its first idle night on.
cold_start() {
  step cold start budget
  instrument startup-prepare -e class com.danvics.hearth.StartupPrepare
  adb install -r -d "$apks/benchmark/app-benchmark.apk" >/dev/null
  launches installed
  adb shell cmd package compile -f -m speed-profile $pkg >/dev/null
  launches compiled
  # The floor: one text in Material 3 in this process, no core, same
  # build and device; what is above it is the app's own cost.
  launches floor .app.FloorActivity
  big_open
  # Judged on the app's own cost (the time above the floor, measured in
  # this run) on an emulator, whose own launch cost alone is over the
  # budget (an empty activity 0.8 to 1.3 s); on the raw time on a phone.
  # Both are recorded.
  local own judged kind
  own=$(awk -v m="$cold_median" -v f="$floor_median" 'BEGIN { print m - f }')
  if [ "$(adb shell getprop ro.kernel.qemu | tr -d '\r')" = 1 ] || [ "$(adb shell getprop ro.boot.qemu | tr -d '\r')" = 1 ]; then
    judged=$own kind=own
  else
    judged=$cold_median kind=raw
  fi
  echo "cold-start-own-ms $own (median $cold_median minus the floor $floor_median; budget 400 on the $kind time)" | tee -a "$out/budgets.txt"
  awk -v m="$judged" 'BEGIN { exit !(m <= 400) }' || { failed+=(cold-start); echo "cold start over budget: $judged ms ($kind)" >&2; }
  # Back to the debug build for anything after.
  adb install -r -d "$apks/debug/app-debug.apk" >/dev/null
}

# Notes on the benchmark build (already running, signed in): the list
# read on the tab's tap, a note opened from it, then typing in it through
# the system's keyboard path (each keystroke to the frame that draws it).
notes_steps() {
  # Phones open Notes on its folders: All notes is the list measured.
  tap Notes last || true; sleep 2
  tap "All notes" || true; sleep 2
  tap Home last || true; sleep 1
  tap Notes last || true; sleep 2
  tap "All notes" || true; sleep 2
  tap Groceries || true; sleep 3
  # The page under its lines: a tap there puts the caret at the end of
  # the last one.
  local size; size=$(adb shell wm size | tr -d '\r' | sed -n 's/.*: \([0-9]*\)x\([0-9]*\)$/\1 \2/p' | tail -1)
  read -r sw sh <<<"$size"
  adb shell input tap $((sw * 3 / 4)) $((sh * 45 / 100)); sleep 1
  for w in and tea with honey and lemon; do adb shell input text "$w"; adb shell input keyevent 62; done
  sleep 2
  adb shell input keyevent KEYCODE_BACK; sleep 1
  adb shell input keyevent KEYCODE_BACK; sleep 1
}

# notes_budgets FILE: Notes' spans in FILE (hearth.timing lines) into
# budgets.txt, judged (plan 5.4): the list from the device and a note
# opened within 100 ms, a keystroke's work done within a frame (16 ms;
# the time to its frame, vsync's wait included, is recorded beside it).
notes_budgets() {
  awk '
    $1 == "notes-list-first-rows" { l = $2 }
    $1 == "notes-open" { o = $2 }
    $1 == "notes-keystroke" { v = $2 + 0; kn++; ks += v; if (v > km) km = v }
    $1 == "notes-keystroke-work" { v = $2 + 0; wn++; ws += v; if (v > wm) wm = v }
    END {
      if (l != "") printf "speed-notes-list-first-rows-ms %s (budget 100)\n", l
      if (o != "") printf "speed-notes-open-ms %s (budget 100)\n", o
      if (kn) printf "speed-notes-keystroke-to-frame-mean-ms %.1f (max %.1f, %d keys)\n", ks / kn, km, kn
      if (wn) printf "speed-notes-keystroke-work-mean-ms %.1f (max %.1f, %d keys; budget 16)\n", ws / wn, wm, wn
    }' "$1" | tee -a "$out/budgets.txt" | awk '
    /^speed-notes-list-first-rows-ms/ && $2 + 0 > 100 { bad = 1 }
    /^speed-notes-open-ms/ && $2 + 0 > 100 { bad = 1 }
    /^speed-notes-keystroke-work-mean-ms/ && $2 + 0 > 16 { bad = 1 }
    END { exit bad }' || { failed+=(notes-budgets); echo "Notes over budget" >&2; }
}

# tap_desc LABEL: taps the first view whose description is LABEL (an
# icon button: the Copilot, Chats, Send).
tap_desc() {
  wait_past_anr
  adb shell uiautomator dump /data/local/tmp/ui.xml >/dev/null 2>&1 || true
  local b; b=$(adb shell cat /data/local/tmp/ui.xml | grep -o "content-desc=\"$1\"[^>]*bounds=\"[^\"]*\"" | sed 's/.*bounds="\[\([0-9]*\),\([0-9]*\)\]\[\([0-9]*\),\([0-9]*\)\]"/\1 \2 \3 \4/' | head -1 || true)
  [ -n "$b" ] || { echo "nothing is \"$1\"" >&2; return 1; }
  read -r x1 y1 x2 y2 <<<"$b"
  adb shell input tap $(((x1 + x2) / 2)) $(((y1 + y2) / 2))
}

# The Copilot's budgets (plan 5.4) on the benchmark build signed in with
# the stand-in's cache: Chats tapped to the list drawn from the device
# within 100 ms; each streamed update drawn within a frame (16.7 ms) of
# arriving (the copilot-stream-drawn spans of a scripted answer).
copilot_speed() {
  step copilot budgets
  instrument copilot-prepare -e class com.danvics.hearth.StartupPrepare
  adb install -r -d "$apks/benchmark/app-benchmark.apk" >/dev/null
  adb shell cmd package compile -f -m speed-profile $pkg >/dev/null
  adb shell am force-stop $pkg
  adb logcat -c
  adb shell am start -W -n $pkg/.app.MainActivity --es hearth.origin "$origin" >/dev/null
  sleep 4
  tap_desc Copilot || true; sleep 2
  for _ in 1 2 3; do tap_desc Chats || true; sleep 2; adb shell input keyevent KEYCODE_BACK; sleep 1; done
  tap "Ask Copilot" || true; sleep 1
  adb shell input text "Make%sa%spage"; sleep 1
  tap_desc Send || true; sleep 8
  adb logcat -d -s hearth.timing:I | sed -n 's/.*hearth.timing: //p' > "$out/copilot-speed.txt"
  awk '
    $1 == "copilot-list" { l = $2 }
    $1 == "copilot-stream-drawn" { v = $2 + 0; n++; t += v; if (v > m) m = v }
    END {
      if (l != "") printf "speed-copilot-list-ms %s (budget 100)\n", l
      if (n) printf "speed-copilot-stream-drawn-mean-ms %.1f (max %.1f, %d updates; budget 16.7)\n", t / n, m, n
      if (l == "" || !n) print "speed-copilot-missing (no list or no stream measured)"
    }' "$out/copilot-speed.txt" | tee -a "$out/budgets.txt" | awk '
    /^speed-copilot-list-ms/ && $2 + 0 > 100 { bad = 1 }
    /^speed-copilot-stream-drawn-mean-ms/ && $2 + 0 > 16.7 { bad = 1 }
    /^speed-copilot-missing/ { bad = 1 }
    END { exit bad }' || { failed+=(copilot-budgets); echo "Copilot over budget" >&2; }
  adb install -r -d "$apks/debug/app-debug.apk" >/dev/null
}

# Notes' budgets alone (HN_ONLY=notes, the phone): signed in with the
# stand-in's cache, then the benchmark build compiled as installed.
notes_speed() {
  step notes budgets
  instrument notes-prepare -e class com.danvics.hearth.StartupPrepare
  adb install -r -d "$apks/benchmark/app-benchmark.apk" >/dev/null
  adb shell cmd package compile -f -m speed-profile $pkg >/dev/null
  adb shell am force-stop $pkg
  adb logcat -c
  adb shell am start -W -n $pkg/.app.MainActivity --es hearth.origin "$origin" >/dev/null
  sleep 4
  notes_steps
  adb logcat -d -s hearth.timing:I | sed -n 's/.*hearth.timing: //p' > "$out/notes-speed.txt"
  notes_budgets "$out/notes-speed.txt"
  adb install -r -d "$apks/debug/app-debug.apk" >/dev/null
}

# The PDF screen's budgets (HN_ONLY=pdf, the phone and the tablet: its
# large pages draw fewer ahead, PageBitmaps.kt pagesAhead), on the benchmark
# build signed in with StartupPrepare's cache: the long PDF opened twice
# (the second from the device's copy) and its pages turned by flings.
# Judged: the first page on screen within 200 ms of the tap from the
# copy (the median of five opens), and every page turn's picture ready within a frame (16 ms;
# pages near the one in view are drawn ahead). A turn is a page brought
# in by scrolling; the others on screen at the open are reported apart.
pdf_speed() {
  local dev=$1
  step "pdf budgets ($dev)"
  instrument pdf-prepare -e class com.danvics.hearth.StartupPrepare
  adb install -r -d "$apks/benchmark/app-benchmark.apk" >/dev/null
  adb shell cmd package compile -f -m speed-profile $pkg >/dev/null
  adb shell am force-stop $pkg
  adb logcat -c
  adb shell am start -W -n $pkg/.app.MainActivity --es hearth.origin "$origin" >/dev/null
  sleep 4
  local size; size=$(adb shell wm size | tr -d '\r' | sed -n 's/.*: \([0-9]*\)x\([0-9]*\)$/\1 \2/p' | tail -1)
  read -r sw sh <<<"$size"
  # Flings a round: a tablet's pages are about twice a screen tall, so
  # it needs more to turn 20 or more pages over the two rounds.
  local flings=12; [ "$dev" = tablet ] && flings=60
  tap Files last || true; sleep 2
  tap Documents || true; sleep 2
  # Six opens: the first fetches the file, the other five open the
  # device's copy, and their median is judged.
  for round in 1 2 3 4 5 6; do
    tap "Long read.pdf" || true; sleep 3
    for _ in $(seq "$flings"); do adb shell input swipe $((sw / 2)) $((sh * 3 / 4)) $((sw / 2)) $((sh / 4)) 120; sleep 0.4; done
    sleep 1
    # The reader's memory after the flings (pages drawn ahead are held in
    # a cache of an eighth of the app's heap; the ones far behind age out).
    if [ "$round" = 6 ]; then adb shell dumpsys meminfo $pkg | tr -d '\r' \
      | awk -v dev="$dev" '/TOTAL PSS:/ { printf "speed-pdf-reader-pss-mb %.0f (%s; informational)\n", $3 / 1024, dev }' | tee -a "$out/budgets.txt"; fi
    adb shell input keyevent KEYCODE_BACK; sleep 2
  done
  adb logcat -d -s hearth.timing:I | sed -n 's/.*hearth.timing: //p' > "$out/pdf-speed-$dev.txt"
  awk -v dev="$dev" '
    $1 == "pdf-first-page" { opens++; if (opens > 1) { f[++nf] = $2 + 0; all = all (all == "" ? "" : ", ") $2 } }
    $1 == "pdf-page-turn" { v = $2 + 0; n++; s += v; if (v > m) m = v; if ($3 == "cached") c++ }
    $1 == "pdf-page-open" { v = $2 + 0; if (v > om) om = v }
    END {
      # The median of the opens from the copy (sorted by insertion).
      for (i = 2; i <= nf; i++) { v = f[i]; j = i - 1; while (j > 0 && f[j] > v) { f[j + 1] = f[j]; j-- } f[j + 1] = v }
      first = nf ? (nf % 2 ? f[(nf + 1) / 2] : (f[nf / 2] + f[nf / 2 + 1]) / 2) : ""
      printf "speed-pdf-first-page-ms %s (%s; median of %d from the copy: %s; target 200)\n", (first == "" ? "none" : first), dev, nf, all
      if (n) printf "speed-pdf-page-turn-max-ms %.1f (%s; mean %.1f, %d turns, %d ready ahead; target 16)\n", m, dev, s / n, n, c
      else print "speed-pdf-page-turn-max-ms none (" dev ")"
      # The pages beside the first on screen at the open: not turns.
      printf "speed-pdf-page-open-max-ms %.1f (%s; informational)\n", om, dev
    }' "$out/pdf-speed-$dev.txt" | tee -a "$out/budgets.txt"
  # The turns' spread: the 95th percentile, and each turn as ms/c
  # (drawn ahead) or ms/d (drawn while the page waited), in order.
  awk '$1 == "pdf-page-turn" { print $2 }' "$out/pdf-speed-$dev.txt" | sort -n | awk -v dev="$dev" '
    { v[NR] = $1 } END { if (NR) { i = int(NR * 0.95 + 0.999); if (i > NR) i = NR; printf "speed-pdf-page-turn-p95-ms %.1f (%s; %d turns; informational)\n", v[i], dev, NR } }' | tee -a "$out/budgets.txt"
  awk '$1 == "pdf-page-turn" { printf "%s/%s ", $2, ($3 == "cached" ? "c" : "d") } END { print "" }' "$out/pdf-speed-$dev.txt" | sed "s/^/pdf-turns $dev: /"
  grep -E '^speed-pdf' "$out/budgets.txt" | awk '
    /^speed-pdf-first-page-ms/ && ($2 == "none" || $2 + 0 > 200) { bad = 1 }
    /^speed-pdf-page-turn-max-ms/ && ($2 == "none" || $2 + 0 > 16) { bad = 1 }
    END { exit bad }' || { failed+=(pdf-budgets); echo "PDF over budget" >&2; }
  adb install -r -d "$apks/debug/app-debug.apk" >/dev/null
}

# tasks_budgets FILE: Tasks' spans in FILE (hearth.timing lines) into
# budgets.txt, judged (plan 5.4): a view from the device to its first
# rows within 100 ms, quick add's work to the new row drawn within a
# frame (16 ms; Enter to that frame, vsync's wait included, is recorded
# beside it).
tasks_budgets() {
  awk '
    $1 == "tasks-list-first-rows" { v = $2 + 0; ln++; ls += v; if (v > lm) lm = v }
    $1 == "tasks-quick-add" { v = $2 + 0; qn++; qs += v; if (v > qm) qm = v }
    $1 == "tasks-quick-add-work" { v = $2 + 0; wn++; ws += v; if (v > wm) wm = v }
    END {
      if (ln) printf "speed-tasks-list-first-rows-max-ms %.1f (mean %.1f, %d opens; budget 100)\n", lm, ls / ln, ln
      if (qn) printf "speed-tasks-quick-add-to-frame-mean-ms %.1f (max %.1f, %d adds)\n", qs / qn, qm, qn
      if (wn) printf "speed-tasks-quick-add-work-mean-ms %.1f (max %.1f, %d adds; budget 16)\n", ws / wn, wm, wn
      if (!ln || wn < 5) printf "speed-tasks-missing (%d list opens, %d of 5 quick adds measured)\n", ln, wn
    }' "$1" | tee -a "$out/budgets.txt" | awk '
    /^speed-tasks-missing/ { bad = 1 }
    /^speed-tasks-list-first-rows-max-ms/ && $2 + 0 > 100 { bad = 1 }
    /^speed-tasks-quick-add-work-mean-ms/ && $2 + 0 > 16 { bad = 1 }
    END { exit bad }' || { failed+=(tasks-budgets); echo "Tasks over budget" >&2; }
}

# Tasks' budgets (HN_ONLY=tasks, the phone): signed in with the
# stand-in's cache, then the benchmark build compiled as installed:
# Tasks opened from Home five times, then five lines added in Today.
tasks_speed() {
  step tasks budgets
  instrument tasks-prepare -e class com.danvics.hearth.StartupPrepare
  adb install -r -d "$apks/benchmark/app-benchmark.apk" >/dev/null
  adb shell cmd package compile -f -m speed-profile $pkg >/dev/null
  adb shell am force-stop $pkg
  adb logcat -c
  adb shell am start -W -n $pkg/.app.MainActivity --es hearth.origin "$origin" >/dev/null
  sleep 4
  for _ in 1 2 3 4 5; do
    tap Tasks || true; sleep 2
    adb shell input keyevent KEYCODE_BACK; sleep 1
  done
  tap Tasks || true; sleep 2
  # Quick add at the foot, by its id (the Tasks screen gives its tags
  # to uiautomator as resource ids).
  for i in 1 2 3 4 5; do
    tap_id quick-add || { failed+=(tasks-speed-quick-add); echo "Tasks' quick add not found" >&2; break; }
    sleep 1
    adb shell input text "Speed%sline%s$i"; sleep 1
    adb shell input keyevent KEYCODE_ENTER; sleep 1
  done
  sleep 2
  adb logcat -d -s hearth.timing:I | sed -n 's/.*hearth.timing: //p' > "$out/tasks-speed.txt"
  tasks_budgets "$out/tasks-speed.txt"
  adb install -r -d "$apks/debug/app-debug.apk" >/dev/null
}

# tap_desc DESC: taps the middle of the node described DESC (an icon
# button's content description: the reader's Contents).
tap_desc() {
  adb shell uiautomator dump /data/local/tmp/ui.xml >/dev/null 2>&1 || true
  local b; b=$(adb shell cat /data/local/tmp/ui.xml | grep -o "content-desc=\"$1\"[^>]*bounds=\"[^\"]*\"" | sed 's/.*bounds="\[\([0-9]*\),\([0-9]*\)\]\[\([0-9]*\),\([0-9]*\)\]"/\1 \2 \3 \4/' | head -1 || true)
  [ -n "$b" ] || { echo "nothing described \"$1\"" >&2; return 1; }
  read -r x1 y1 x2 y2 <<<"$b"
  adb shell input tap $(((x1 + x2) / 2)) $(((y1 + y2) / 2))
}

# The Library's steps on the installed app, signed in (StartupPrepare),
# five rounds: the Library tab (its shelf from the device), the book
# opened (to its first page drawn), Contents' jump to the other chapter (to its
# page shown), back to the shelf and Home. The app's spans go to the log.
library_steps() {
  # The jump goes to the other chapter each round: the place is saved
  # where the last one ended, and a jump to the chapter shown moves
  # nothing (Readium tells no new place, so nothing would be measured).
  local i target
  for i in 1 2 3 4 5; do
    if [ $((i % 2)) = 1 ]; then target="Two: The Lamp"; else target="One: The Quay"; fi
    tap Library last || true; sleep 2
    tap "Harbour Lights" last || true; sleep 4
    # The bar is always shown.
    tap_desc Contents || true; sleep 2
    tap "$target" || true; sleep 3
    adb shell input keyevent KEYCODE_BACK; sleep 2
    tap Home last || true; sleep 1
  done
}

# library_budgets FILE: the Library's spans in FILE (hearth.timing lines)
# into budgets.txt as medians, judged against the web's own (measured on
# live Hearth, build 16: shelf 412 ms, a book open at its place 453 ms, a
# chapter jump 81 ms): the app is never slower.
library_budgets() {
  awk '
    function median(a, n,   i, j, t) { for (i = 2; i <= n; i++) { t = a[i]; for (j = i - 1; j > 0 && a[j] > t; j--) a[j + 1] = a[j]; a[j + 1] = t } return n % 2 ? a[(n + 1) / 2] : (a[n / 2] + a[n / 2 + 1]) / 2 }
    NF == 2 && $1 == "library-shelf-first-rows" { s[++sn] = $2 + 0 }
    NF == 2 && $1 == "library-book-open" { o[++on] = $2 + 0 }
    NF == 2 && $1 == "library-chapter-jump" { j[++jn] = $2 + 0 }
    END {
      if (sn) printf "speed-library-shelf-ms %.1f (median of %d; budget 412)\n", median(s, sn), sn
      if (on) printf "speed-library-book-open-ms %.1f (median of %d; budget 453)\n", median(o, on), on
      if (jn) printf "speed-library-chapter-jump-ms %.1f (median of %d; budget 81)\n", median(j, jn), jn
      if (!sn || !on || !jn) print "speed-library: a span was not measured"
    }' "$1" | tee -a "$out/budgets.txt" | awk '
    /^speed-library-shelf-ms/ && $2 + 0 > 412 { bad = 1 }
    /^speed-library-book-open-ms/ && $2 + 0 > 453 { bad = 1 }
    /^speed-library-chapter-jump-ms/ && $2 + 0 > 81 { bad = 1 }
    /not measured/ { bad = 1 }
    END { exit bad }' || { failed+=(library-budgets); echo "Library over budget" >&2; }
}

# The open and the jump taken apart: each step's median ms into its span
# ("library-book-open @readium-opened 140.2"), and the open to Readium's
# first place (its 100 ms debounce included). Logged, never judged.
library_parts() {
  awk '
    function median(a, n,   i, j, t) { for (i = 2; i <= n; i++) { t = a[i]; for (j = i - 1; j > 0 && a[j] > t; j--) a[j + 1] = a[j]; a[j + 1] = t } return n % 2 ? a[(n + 1) / 2] : (a[n / 2] + a[n / 2 + 1]) / 2 }
    NF == 3 && $2 ~ /^@/ { k = $1 " " $2; n[k]++; v[k, n[k]] = $3 + 0; if (!(k in seen)) { seen[k] = 1; order[++m] = k } }
    NF == 2 && $1 == "library-book-placed" { k = $1; n[k]++; v[k, n[k]] = $2 + 0; if (!(k in seen)) { seen[k] = 1; order[++m] = k } }
    END { for (i = 1; i <= m; i++) { k = order[i]; delete a; for (c = 1; c <= n[k]; c++) a[c] = v[k, c]; printf "part %s %.1f (median of %d)\n", k, median(a, n[k]), n[k] } }
  ' "$1" | tee -a "$out/budgets.txt"
}

# The Library's budgets alone (HN_ONLY=library, the phone): signed in with
# the stand-in's cache, then the benchmark build compiled as installed.
library_speed() {
  step library budgets
  instrument library-prepare -e class com.danvics.hearth.StartupPrepare
  adb install -r -d "$apks/benchmark/app-benchmark.apk" >/dev/null
  adb shell cmd package compile -f -m speed-profile $pkg >/dev/null
  adb shell am force-stop $pkg
  adb logcat -c
  adb shell am start -W -n $pkg/.app.MainActivity --es hearth.origin "$origin" >/dev/null
  sleep 4
  library_steps
  adb logcat -d -s hearth.timing:I | sed -n 's/.*hearth.timing: //p' > "$out/library-speed.txt"
  library_budgets "$out/library-speed.txt"
  library_parts "$out/library-speed.txt"
  adb install -r -d "$apks/debug/app-debug.apk" >/dev/null
}

# What a person feels after the start (docs/design.md, "Speed"), on the
# benchmark build signed in with StartupPrepare's cache: each tab's tap
# to its first frame (the app's "tab <place>" spans; target 100 ms), the
# web places' pages to their first paint (or none: loaded ahead), a folder opened,
# a file opened, the thumbnails of a folder of pictures; then, after the
# app's data is cleared, the sign-in to Home's recent files. Recorded in
# budgets.txt as speed-*; the spans' every value in speed.txt.
speed() {
  step speed
  adb install -r -d "$apks/benchmark/app-benchmark.apk" >/dev/null
  adb shell cmd package compile -f -m speed-profile $pkg >/dev/null
  adb shell am force-stop $pkg
  adb logcat -c
  adb shell am start -W -n $pkg/.app.MainActivity --es hearth.origin "$origin" >/dev/null
  sleep 4
  for t in Files Notes Library Home Files Notes Library Home; do tap "$t" last || true; sleep 2; done
  sleep 3
  tap Files || true; sleep 1
  tap Photos || true; sleep 4
  adb shell input keyevent KEYCODE_BACK; sleep 1
  tap Welcome.txt || true; sleep 3
  adb shell input keyevent KEYCODE_BACK; sleep 1
  notes_steps
  adb logcat -d -s hearth.timing:I | sed -n 's/.*hearth.timing: //p' > "$out/speed.txt"
  # Signing in from nothing: the app's data cleared, the fields typed
  # (the UI tests' screenshots, kept in the app's own folder, are taken
  # off the device first).
  pull_shots
  adb shell pm clear $pkg >/dev/null
  adb logcat -c
  adb shell am start -W -n $pkg/.app.MainActivity --es hearth.origin "$origin" >/dev/null
  sleep 3
  tap "Username or email" && adb shell input text demo
  tap Password && adb shell input text demo && adb shell input keyevent KEYCODE_ENTER
  sleep 8
  adb logcat -d -s hearth.timing:I | sed -n 's/.*hearth.timing: //p' >> "$out/speed.txt"
  awk '
    $1 == "tab" { v = $NF + 0; n[$2]++; s[$2] += v; if (v > mx[$2]) mx[$2] = v }
    $1 == "web-first-paint" { printf "speed-web-first-paint-%s-ms %s\n", $2, $3 }
    $1 == "folder-first-rows" { printf "speed-folder-first-rows-%s-ms %s\n", $2, $3 }
    $1 == "open-file" { printf "speed-open-file-ms %s\n", $2 }
    $1 == "thumb" { v = $NF + 0; t++; ts += v; if (v > tm) tm = v }
    $1 == "signin-to-home" { printf "speed-signin-to-home-ms %s\n", $2 }
    END {
      for (k in n) printf "speed-tab-%s-mean-ms %.1f (max %.1f, %d taps; target 100)\n", k, s[k] / n[k], mx[k], n[k]
      if (t) printf "speed-thumbnail-mean-ms %.1f (max %.1f, %d)\n", ts / t, tm, t
    }' "$out/speed.txt" | tee -a "$out/budgets.txt"
  notes_budgets "$out/speed.txt"
  # The debug build again, signed in, for the steps after.
  adb install -r -d "$apks/debug/app-debug.apk" >/dev/null
  instrument startup-prepare-again -e class com.danvics.hearth.StartupPrepare
}

# The transfer budgets (N1): a 64 MiB download and upload through the
# app's core against the stand-in (TransferBudget, five each, medians),
# on the debug build (the core is the release build in every APK).
# Floors: download 40 MB/s, upload 25 MB/s. The stand-in runs on the
# emulator itself (built for Android), so the bytes go over the device's
# own loopback: what is measured is the app and its core on the device's
# CPU, not a transport between host and emulator (adb's reverse tunnel
# and the emulator's NAT each cap below the floors and vary with the
# host's load).
transfer_budgets() {
  step transfer budgets
  (cd core && cargo ndk -t x86_64 --platform 29 build -p hearth-core-standin --release --locked >/dev/null)
  adb push "$target/x86_64-linux-android/release/hearth-standin" /data/local/tmp/hearth-standin >/dev/null
  adb shell chmod 755 /data/local/tmp/hearth-standin
  adb shell "nohup /data/local/tmp/hearth-standin --listen 127.0.0.1:18991 >/dev/null 2>&1 &"
  sleep 2
  origin=http://127.0.0.1:18991 instrument transfer-budget -e class com.danvics.hearth.TransferBudget
  adb shell "pkill -x hearth-standin; rm -f /data/local/tmp/hearth-standin" || true
  pull_shots
  local f=$shots/budgets-transfer-budget.txt
  [ -f "$f" ] || { failed+=(transfer-budgets); echo "no transfer budgets recorded" >&2; return 0; }
  local d u; d=$(sed -n 's/^transfer-download-64mib-median-mbs //p' "$f"); u=$(sed -n 's/^transfer-upload-64mib-median-mbs //p' "$f")
  echo "transfer-download-64mib-median ${d} MB/s (floor 40); upload ${u} MB/s (floor 25)" | tee -a "$out/budgets.txt"
  awk -v d="$d" -v u="$u" 'BEGIN { exit !(d >= 40 && u >= 25) }' || { failed+=(transfer-budgets); echo "transfer budgets missed" >&2; }
}

# transfers_check: transfers as a person meets them, the app started plainly
# (Android lifts its rules on what may start when for an app under test).
# First an upload: the app opened, left at once and the upload going on with
# its notification, in the person's job (before Android 14 in WorkManager's
# foreground service); on Android 14 and later stopped as the shade's Stop
# does (am stop-app), it stays stopped; the app opened again, it goes on.
# It arrives with the app left, its notification gone. Then what was done
# offline (a folder made, one kept, a long upload): the app left, it goes
# by itself once there is a network. Its story is transfers-check.txt.
transfers_check() {
  step transfers with the app left
  local log=$out/transfers-check.txt before after ok=1 web=(-fsS -H "Authorization: Bearer s-demo")
  local sdk service=transfers.TransferJobService
  sdk=$(adb shell getprop ro.build.version.sdk | tr -d '\r')
  [ "$sdk" -ge 34 ] || service=SystemForegroundService
  echo "Android API $sdk" | tee "$log"
  mkdir -p "$shots"
  check_() { local what=$1; shift; if "$@"; then echo "ok   $what" | tee -a "$log"; else echo "FAIL $what" | tee -a "$log"; ok=0; fi; }
  wait_() { local n=$1 i; shift; for ((i = 0; i < n; i++)); do "$@" && return 0; sleep 1; done; return 1; }
  received() { curl "${web[@]}" "$origin/standin/received" | sed 's/[^0-9]//g'; }
  fetched() { curl "${web[@]}" "$origin/standin/asked?call=GET%20/api/v1/files/content" | sed 's/[^0-9]//g'; }
  knob() { curl "${web[@]}" -X POST -H 'Content-Type: application/json' -d "$2" "$origin/standin/$1"; }
  slow() { knob slow "{\"chunk_ms\":$1}"; }
  arrived() { curl "${web[@]}" "$origin/api/v1/files/list?path=/Documents" | grep -q "$1"; }
  # (Read whole before grep: a pipe closed early fails under pipefail.)
  noticed() { local n; n=$(adb shell dumpsys notification --noredact); grep -Eq "android.title=.*$1" <<<"$n"; }
  unnoticed() { ! noticed "$1"; }
  serves() { local n; n=$(adb shell dumpsys activity services $pkg); grep -q "$1" <<<"$n"; }
  serves_not() { ! serves "$1"; }
  quiet() { ! grep -E "FATAL EXCEPTION|ANR in $pkg|ForegroundServiceDidNotStart|FOREGROUND_SERVICE_DATA_SYNC" "$out/transfers-logcat.txt"; }
  more() { [ "$2" -gt "$1" ]; }
  more_fetched() { more "$1" "$(fetched)"; }
  open_app() { adb shell am start -W -n $pkg/.app.MainActivity --es hearth.origin "$origin" >/dev/null; }
  adb shell pm grant $pkg android.permission.POST_NOTIFICATIONS 2>/dev/null || true

  instrument upload-prepare -e class com.danvics.hearth.UploadPrepare#signInAndQueue
  adb shell am force-stop $pkg
  adb logcat -c
  slow 5000
  open_app
  check_ "it runs in $service" wait_ 40 serves "$service"
  adb shell input keyevent KEYCODE_HOME
  before=$(received); sleep 30; after=$(received)
  check_ "with the app left it goes on ($before, then $after parts)" more "$before" "$after"
  check_ "its notification names the file" noticed Leaving.bin
  adb shell cmd statusbar expand-notifications; sleep 2
  adb exec-out screencap -p > "$shots/phone-transfers-left.png"
  adb shell cmd statusbar collapse
  adb shell dumpsys jobscheduler $pkg > "$out/transfers-jobs.txt"
  if [ "$sdk" -ge 34 ]; then
    check_ "no data-sync service" serves_not SystemForegroundService
    adb shell am stop-app $pkg
    sleep 8; before=$(received); sleep 30; after=$(received)
    check_ "stopped by the person it stays stopped ($before, then $after parts)" [ "$before" = "$after" ]
    check_ "and its notification is gone" unnoticed Leaving.bin
    open_app
    check_ "the app opened again, it runs" wait_ 40 serves "$service"
    adb shell input keyevent KEYCODE_HOME
  fi
  slow 1000
  check_ "it arrives with the app left" wait_ 120 arrived Leaving.bin
  check_ "and its notification goes" wait_ 20 unnoticed Leaving.bin
  slow 0
  # (The next instrument run clears the device's log.)
  adb logcat -d > "$out/transfers-logcat.txt"
  instrument offline-prepare -e class com.danvics.hearth.UploadPrepare#signInAndChangeOffline
  adb shell am force-stop $pkg
  adb shell cmd connectivity airplane-mode enable
  open_app; sleep 5
  adb shell input keyevent KEYCODE_HOME; sleep 15
  knob network '{"up":true}'
  # Slow enough for the upload to outlast the catch-up that begins it.
  slow 6000
  before=$(fetched)
  check_ "without a network nothing went" eval '! arrived "Made offline"'
  adb shell cmd connectivity airplane-mode disable
  check_ "a network again, the app left: the folder made offline is made" wait_ 120 arrived "Made offline"
  check_ "the kept folder's files are fetched" wait_ 120 more_fetched "$before"
  sleep 25
  if noticed Offline.bin; then echo "     its upload has a notification" | tee -a "$log"; else echo "     its upload has no notification" | tee -a "$log"; fi
  [ "$sdk" -lt 34 ] || check_ "no service of the person's and no data sync" eval 'serves_not TransferJobService && serves_not SystemForegroundService'
  check_ "the long upload made offline arrives" wait_ 240 arrived Offline.bin
  slow 0
  adb logcat -d >> "$out/transfers-logcat.txt"
  check_ "no crash and nothing refused" quiet
  [ $ok = 1 ] || failed+=(transfers-check)
}

# open_ LINK: the debug app opens LINK (an http link to the stand-in: the
# activity is named, since the manifest's filter is for Hearth's https
# host). Quoted for the device's shell: links carry & and #.
open_() {
  adb shell "am start -W -a android.intent.action.VIEW -d '$1' -n $pkg/.app.MainActivity --es hearth.origin $origin" >/dev/null
}

# Pixel Launcher can stop responding during boot on API 35 (a phone too),
# even with hide_error_dialogs set. The dialog keeps keyboard focus and
# intercepts Back through the whole run. Only answer the launcher's own
# system prompt. An error in either app must remain visible to the test.
wait_past_anr() {
  local xml wait x1 y1 x2 y2
  # Read a fresh dump. A failed dump must never reuse earlier coordinates.
  xml=$(adb exec-out uiautomator dump /dev/tty 2>/dev/null) || return 0
  grep -Eq 'text="Pixel Launcher isn[^"]*t responding"[^>]*package="android"' <<<"$xml" || return 0
  wait=$(grep -o 'text="Wait"[^>]*package="android"[^>]*bounds="[^"]*"' <<<"$xml" |
    sed -n 's/.*bounds="\[\([0-9]*\),\([0-9]*\)\]\[\([0-9]*\),\([0-9]*\)\]"/\1 \2 \3 \4/p' | head -1 || true)
  [ -n "$wait" ] || return 0
  read -r x1 y1 x2 y2 <<<"$wait"
  echo "Answered Wait on the Pixel Launcher dialog" >&2
  adb shell input tap "$(((x1+x2)/2))" "$(((y1+y2)/2))"
  sleep 1
}

# tap TEXT [last]: taps the middle of what shows TEXT (uiautomator's
# dump): the first such node, or with "last" the last one (the phones'
# pill is drawn after the screen, so a tab named like a folder, Notes, is
# the last node showing that text).
tap() {
  wait_past_anr
  adb shell uiautomator dump /data/local/tmp/ui.xml >/dev/null 2>&1 || true
  local pick=head; [ "${2:-}" = last ] && pick=tail
  local b; b=$(adb shell cat /data/local/tmp/ui.xml | grep -o "text=\"$1\"[^>]*bounds=\"[^\"]*\"" | sed 's/.*bounds="\[\([0-9]*\),\([0-9]*\)\]\[\([0-9]*\),\([0-9]*\)\]"/\1 \2 \3 \4/' | $pick -1 || true)
  [ -n "$b" ] || { echo "nothing shows \"$1\"" >&2; return 1; }
  read -r x1 y1 x2 y2 <<<"$b"
  adb shell input tap $(((x1 + x2) / 2)) $(((y1 + y2) / 2))
}

# tap_id ID: taps the element whose resource id is ID (a Compose test
# tag, where the screen hands its tags to uiautomator); fails when none
# shows.
tap_id() {
  wait_past_anr
  adb shell uiautomator dump /data/local/tmp/ui.xml >/dev/null 2>&1 || true
  local b; b=$(adb shell cat /data/local/tmp/ui.xml | grep -o "resource-id=\"$1\"[^>]*bounds=\"[^\"]*\"" | sed 's/.*bounds="\[\([0-9]*\),\([0-9]*\)\]\[\([0-9]*\),\([0-9]*\)\]"/\1 \2 \3 \4/' | head -1 || true)
  [ -n "$b" ] || { echo "nothing has the id \"$1\"" >&2; return 1; }
  read -r x1 y1 x2 y2 <<<"$b"
  adb shell input tap $(((x1 + x2) / 2)) $(((y1 + y2) / 2))
}

# The mailed sign-in link (a fresh stand-in: the first code's state is
# st-1): started in the app (MailedCodeStart), then opened as the mail's
# link with that state, which signs in at once; started again and opened
# with a state this device did not keep, which shows the code with
# "Sign in here", which signs in.
mail_link_check() {
  step mailed sign-in link
  local link="$origin/app/signin/code#a=demo%40example.org&c=123456"
  instrument mail-start-1 -e class com.danvics.hearth.MailedCodeStart
  open_ "$link&s=st-1"
  on_screen phone-mail-link-this-device Home
  instrument mail-start-2 -e class com.danvics.hearth.MailedCodeStart
  open_ "$link&s=st-elsewhere"
  on_screen phone-mail-link-other-device 123456
  tap "Sign in here" || failed+=(mail-link-sign-in-here)
  on_screen phone-mail-link-signed-in-here Home
}

# on_screen NAME TEXT: the screen (uiautomator's dump) shows TEXT (a
# node's words, description, or test tag: ToolIds makes tags resource ids); the
# emulator's screencap is kept as shots/NAME.png either way.
on_screen() {
  local name=$1 text=$2
  sleep 3
  wait_past_anr
  mkdir -p "$shots"
  adb exec-out screencap -p > "$shots/$name.png"
  # A web view's text may be a node's text or its description, and its
  # first page can reach the accessibility tree a while after it draws
  # (seen drawn but not yet in the tree on GitHub's emulator): read the
  # screen up to six times.
  for _ in 1 2 3 4 5 6; do
    wait_past_anr
    adb shell uiautomator dump /data/local/tmp/ui.xml >/dev/null 2>&1 || true
    if adb shell cat /data/local/tmp/ui.xml | grep -q -E "(text|content-desc|resource-id)=\"$text\""; then
      echo "$name: shows \"$text\""
      return 0
    fi
    sleep 2
  done
  echo "$name: \"$text\" not on screen" >&2; failed+=("$name")
}

# App Links (the debug build, signed in as demo with / and /Documents
# cached by StartupPrepare): links to the stand-in opened with am start,
# a cold start and then while running (onNewIntent); a share's page; and
# what Android says of the built-in host's verification. Links to the
# stand-in name the activity (its http address is not in the manifest's
# filter, which is for Hearth's https host); the built-in host's link goes
# through Android's own resolution.
links_check() {
  step app links
  adb shell am force-stop $pkg
  open_ "$origin/files/all/Documents/Letters"
  on_screen phone-links-cold-folder Letters
  # A file's link opens the file: a PDF on the PDF screen (the stand-in's
  # Contract.pdf is not a real PDF, so the screen says it cannot be read;
  # the screen is what is checked). It checked for the details' "Type"
  # once, from before files opened from a link.
  open_ "$origin/files/all/Documents/Contract.pdf"
  on_screen phone-links-running-file pdf-screen
  open_ "$origin/s/AbC123"
  on_screen phone-links-share "/s/AbC123"
  adb shell input keyevent KEYCODE_BACK
  # An area not native yet: its web screen, signed in by a web ticket
  # (the stand-in's page shows the path it landed on).
  open_ "$origin/calendar/week"
  on_screen phone-links-web-calendar "/calendar/week"
  adb shell input keyevent KEYCODE_BACK
  # A Talk link: Hearth Talk's, an app of its own, never a web screen
  # here. With Hearth Talk installed (the lane installs it) the link starts
  # it; without it, "Get Hearth Talk".
  open_ "$origin/talk/r/42"
  if adb shell pm path com.danvics.hearth.talk >/dev/null 2>&1; then
    sleep 3
    mkdir -p "$out/shots"
    adb exec-out screencap -p > "$out/shots/phone-links-talk-app.png"
    if adb shell dumpsys activity activities | grep -E "mResumedActivity|topResumedActivity" | grep -q "com.danvics.hearth.talk"; then
      echo "phone-links-talk-app: Hearth Talk in front"
    else
      echo "phone-links-talk-app: Hearth Talk not in front" >&2; failed+=(phone-links-talk-app)
    fi
    adb shell am force-stop com.danvics.hearth.talk
  else
    on_screen phone-links-get-talk "Get Hearth Talk"
    adb shell input keyevent KEYCODE_BACK
  fi
  local host; host=$(sed -n 's|^val hearthOrigin = "https://\([^"]*\)"|\1|p' android/app/build.gradle.kts)
  {
    echo "\$ pm get-app-links $pkg"
    adb shell pm get-app-links $pkg | tr -d '\r'
    echo "\$ pm query-activities -a VIEW -c BROWSABLE -d https://$host/files/all/Documents"
    adb shell pm query-activities --brief -a android.intent.action.VIEW -c android.intent.category.BROWSABLE -d "https://$host/files/all/Documents" | tr -d '\r'
  } | tee "$out/app-links.txt"
  adb shell am start -W -a android.intent.action.VIEW -c android.intent.category.BROWSABLE -d "https://$host/files/all/Documents" | tr -d '\r' | tee -a "$out/app-links.txt"
  sleep 4
  adb exec-out screencap -p > "$shots/phone-links-built-in-host.png"
}

# Hearth in the system's Files app (signed in as demo, StartupPrepare):
# the Files app opened on Hearth's root as Home's card opens it, listing
# its folders; then the system's picker (any app's "open a file") with its
# roots shown, Hearth among them.
files_app_check() {
  step files app
  adb shell am force-stop com.google.android.documentsui 2>/dev/null || true
  adb shell "am start -W -a android.intent.action.VIEW -t vnd.android.document/root -d content://$pkg.documents/root/hearth" >/dev/null
  on_screen phone-files-app-hearth Documents
  adb shell input keyevent KEYCODE_HOME
  adb shell "am start -W -a android.intent.action.OPEN_DOCUMENT -c android.intent.category.OPENABLE -t '*/*'" >/dev/null
  sleep 3
  adb shell uiautomator dump /data/local/tmp/ui.xml >/dev/null 2>&1 || true
  local b; b=$(adb shell cat /data/local/tmp/ui.xml | grep -o 'content-desc="Show roots"[^>]*bounds="[^"]*"' | sed 's/.*bounds="\[\([0-9]*\),\([0-9]*\)\]\[\([0-9]*\),\([0-9]*\)\]"/\1 \2 \3 \4/' | head -1 || true)
  if [ -n "$b" ]; then read -r x1 y1 x2 y2 <<<"$b"; adb shell input tap $(((x1 + x2) / 2)) $(((y1 + y2) / 2)); fi
  on_screen phone-files-picker-roots Hearth
  adb shell input keyevent KEYCODE_BACK
  adb shell input keyevent KEYCODE_BACK
}

# The UI tests and screenshots on the device adb sees, named NAME.
# Office's flow alone (OfficeFlowTest) on the device that is up, named
# $1: installed, then light, dark and large, and its pictures pulled.
office_tests() {
  adb install -r -t "$apks/debug/app-debug.apk" >/dev/null
  adb install -r -t "$apks/androidTest/debug/app-debug-androidTest.apk" >/dev/null
  for m in light dark large; do
    mode $m
    instrument "$1-$m" -e class com.danvics.hearth.OfficeFlowTest
  done
  pull_shots
  # How long each hand-over took, tap to file on Hearth (ms), per mode.
  grep -H office-import "$shots"/budgets-*.txt 2>/dev/null || true
}

device_tests() {
  local name=$1
  # HN_ONLY=talk: Hearth Talk's flows alone.
  if [ "${HN_ONLY:-}" = talk ]; then
    talk_tests "$name"
    pull_shots
    return 0
  fi
  # HN_ONLY=transfers: the background transfers' tests (or HN_CLASS); on
  # the phone transfers_check too.
  if [ "${HN_ONLY:-}" = transfers ]; then
    adb install -r -t "$apks/debug/app-debug.apk" >/dev/null
    adb install -r -t "$apks/androidTest/debug/app-debug-androidTest.apk" >/dev/null
    mode light
    instrument "$name-light" -e class "${HN_CLASS:-com.danvics.hearth.BackgroundWorkTest}"
    [ "$name" = phone ] && transfers_check
    pull_shots
    return 0
  fi
  # HN_ONLY=office: Office's flow alone, light, dark and large.
  if [ "${HN_ONLY:-}" = office ]; then
    office_tests "$name"
    return 0
  fi
  adb install -r -t "$apks/debug/app-debug.apk" >/dev/null
  adb install -r -t "$apks/androidTest/debug/app-debug-androidTest.apk" >/dev/null
  # HN_ONLY=capture: Quick capture's flow and Scan's (CaptureFlowTest,
  # ScanTest) alone, in light, dark and large, with their screenshots.
  if [ "${HN_ONLY:-}" = capture ]; then
    for m in light dark large; do
      mode $m
      instrument "$name-$m" -e class com.danvics.hearth.CaptureFlowTest,com.danvics.hearth.ScanTest
    done
    pull_shots
    return 0
  fi
  # HN_ONLY=copilot: the Copilot's flow alone in light, dark and large
  # with its screenshots; on the phone its budgets too.
  if [ "${HN_ONLY:-}" = copilot ]; then
    for m in light dark large; do
      mode $m
      instrument "$name-$m" -e class com.danvics.hearth.CopilotFlowTest
    done
    mode light
    [ "$name" = phone ] && copilot_speed
    pull_shots
    return 0
  fi
  # HN_ONLY=tasks: Tasks' flow alone in light, dark and large, then (the
  # phone) its budgets.
  if [ "${HN_ONLY:-}" = tasks ]; then
    for m in light dark large; do
      mode $m
      instrument "$name-$m" -e class com.danvics.hearth.TasksFlowTest
    done
    mode light
    [ "$name" = phone ] && tasks_speed
    pull_shots
    return 0
  fi
  # HN_ONLY=library: the Library's flow alone in light, dark and large,
  # then its budgets on the phone (as emulator_ does on a booted one).
  if [ "${HN_ONLY:-}" = library ]; then
    local m
    for m in light dark large; do
      mode $m
      instrument "$name-$m" -e class com.danvics.hearth.LibraryFlowTest
    done
    mode light
    [ "$name" = phone ] && library_speed
    pull_shots
    return 0
  fi
  # First, while the stand-in has started no mailed code.
  [ "$name" = phone ] && [ -z "${HN_CLASS:-}" ] && mail_link_check
  # HN_CLASS: only that test class, light only unless HN_CLASS_MODES names
  # the modes, nothing else (a quick look at one class while fixing it).
  if [ -n "${HN_CLASS:-}" ]; then
    for m in ${HN_CLASS_MODES:-light}; do
      mode "$m"
      instrument "$name-$m" -e class "$HN_CLASS"
    done
    pull_shots
    return 0
  fi
  for m in light dark large; do
    mode $m
    instrument "$name-$m" -e notClass com.danvics.hearth.StartupPrepare,com.danvics.hearth.UploadPrepare,com.danvics.hearth.HandoffSide,com.danvics.hearth.MailedCodeStart,com.danvics.hearth.LiveFlow,com.danvics.hearth.LiveSignOut,com.danvics.hearth.LiveFiles,com.danvics.hearth.LiveTransferSpeed,com.danvics.hearth.LiveTypst,com.danvics.hearth.TransferBudget,com.danvics.hearth.DavSyncTest,com.danvics.hearth.DavShowcase,com.danvics.hearth.LiveDav
  done
  mode light
  talk_tests "$name"
  [ "$name" = phone ] && cold_start && speed && tasks_speed && files_app_check && links_check && transfer_budgets && transfers_check
  [ "$name" = phone ] && dav_check
  pull_shots
}

# Hearth's contacts and calendars in the system's own stores (no DAVx5):
# the system account's adapters both ways (DavSyncTest), then the account
# left synced (DavShowcase) and the system's Contacts and Calendar apps
# opened on Hearth's data, their screens kept.
# past_intro: taps through a system app's first-start screens (Google
# Calendar's welcome pages), up to six steps.
past_intro() {
  for _ in 1 2 3 4 5 6; do
    sleep 2
    adb shell uiautomator dump /data/local/tmp/ui.xml >/dev/null 2>&1 || true
    local b; b=$(adb shell cat /data/local/tmp/ui.xml | grep -o -E '(text|content-desc)="(Got it|Skip|Next|next page|Continue|Allow|OK|Close|Dismiss)"[^>]*bounds="[^"]*"' | sed 's/.*bounds="\[\([0-9]*\),\([0-9]*\)\]\[\([0-9]*\),\([0-9]*\)\]"/\1 \2 \3 \4/' | head -1 || true)
    [ -n "$b" ] || return 0
    read -r x1 y1 x2 y2 <<<"$b"
    adb shell input tap $(((x1 + x2) / 2)) $(((y1 + y2) / 2))
  done
}

# system_apps NAME CONTACT EVENT AT: the system's Contacts app (its list,
# then CONTACT opened) and Calendar app (at AT, Unix ms) showing Hearth's
# data; screenshots NAME-system-*.png.
system_apps() {
  local name=$1 contact=$2 event=$3 at=$4
  adb shell "am start -W -a android.intent.action.VIEW -d content://com.android.contacts/contacts" >/dev/null
  past_intro
  on_screen "$name-system-contacts" "$contact"
  # The contact opened: its screen kept (Google Contacts' first-visit tip
  # keeps uiautomator from reading it, so the list above is the check).
  tap "$contact" && { sleep 3; adb exec-out screencap -p > "$shots/$name-system-contact.png"; }
  adb shell input keyevent KEYCODE_HOME
  adb shell "am start -W -a android.intent.action.VIEW -d content://com.android.calendar/time/$at" >/dev/null
  past_intro
  # The welcome pages may have dropped the day asked for: asked again.
  adb shell "am start -W -a android.intent.action.VIEW -d content://com.android.calendar/time/$at" >/dev/null
  # Its nodes carry more than the title ("Planning, 9 – 10 AM"): matched
  # as part of the text.
  on_screen "$name-system-calendar" "[^\"]*$event[^\"]*"
  adb shell input keyevent KEYCODE_HOME
}

# OpenTasks from F-Droid (pinned by version and digest), the task store
# Hearth's tasks go into on Android.
opentasks() {
  local apk=$root/.work/opentasks-82200.apk
  [ -f "$apk" ] || curl -fsSL -o "$apk" https://f-droid.org/repo/org.dmfs.tasks_82200.apk
  echo "$OPENTASKS_SHA256  $apk" | sha256sum -c - >/dev/null || { echo "OpenTasks' digest differs" >&2; rm -f "$apk"; return 1; }
  adb install -r "$apk" >/dev/null
}
OPENTASKS_SHA256=7f3a1528142c8a8a0ab1ecf6b83f0620eb31cd8daa94b299149c21982e3c2f14

dav_check() {
  step contacts and calendars
  opentasks
  instrument dav-sync -e class com.danvics.hearth.DavSyncTest
  instrument dav-showcase -e class com.danvics.hearth.DavShowcase
  # The stand-in's event: 2026-12-01 09:00 London.
  system_apps phone "Ada Lovelace" "Planning" 1796115600000
  adb shell monkey -p org.dmfs.tasks -c android.intent.category.LAUNCHER 1 >/dev/null 2>&1
  past_intro
  # OpenTasks lists its lists folded: Hearth's Personal opened.
  tap Personal
  on_screen phone-system-tasks "[^\"]*Buy stamps[^\"]*"
  adb shell input keyevent KEYCODE_HOME
}

# Before the devices: the APKs, the stand-in, adb; after: the results.
emulator_begin() {
  # Always through Gradle: APKs left by an earlier run on the same
  # machine would be tested otherwise (it rebuilds only what changed).
  build
  rm -rf "$shots" "$out/budgets.txt"
  standin
  # The lane's own status is kept: with set -e, a failing `adb emu kill`
  # (the emulator already halted) at the end of an && list ended the
  # trap, and the lane, with 1 after every step had passed.
  trap 'rc=$?; kill $standin_pid 2>/dev/null || true; if [ -n "${emu_pid:-}" ]; then adb emu kill >/dev/null 2>&1 || true; fi; exit $rc' EXIT
  adb start-server >/dev/null
}
emulator_end() {
  cat "$shots"/budgets-*.txt >> "$out/budgets.txt" 2>/dev/null || true
  echo "screenshots: $(ls "$shots" | grep -c '\.png$')"
  cat "$out/budgets.txt" 2>/dev/null || true
  if [ ${#failed[@]} -gt 0 ]; then echo "failed: ${failed[*]}" >&2; return 1; fi
}

emulator_() {
  emulator_begin
  # HN_ONLY=dav: the phone, the contacts and calendar flow in light, and
  # the system account's check (dav_check) alone.
  if [ "${HN_ONLY:-}" = dav ]; then
    boot phone pixel_7
    adb install -r -t "$apks/debug/app-debug.apk" >/dev/null
    adb install -r -t "$apks/androidTest/debug/app-debug-androidTest.apk" >/dev/null
    mode light
    instrument phone-light -e class com.danvics.hearth.ContactsCalendarFlowTest
    dav_check
    pull_shots
    halt
    emulator_end
    return
  fi
  # HN_ONLY=talk-scroll: the long chat's scrolling alone, on the tablet
  # and the phone (talk_scroll; HN_TRACE=1 adds a system trace).
  if [ "${HN_ONLY:-}" = talk-scroll ]; then
    for d in tablet:pixel_tablet phone:pixel_7; do
      boot "${d%%:*}" "${d#*:}"
      adb install -r -t "$talk_apks/debug/talk-debug.apk" >/dev/null
      mkdir -p "$shots"
      talk_scroll "${d%%:*}"
      halt
    done
    emulator_end
    return
  fi
  # HN_ONLY=pdf: the PDF screen alone: its flow (PdfFlowTest) on the phone
  # and the tablet in light, dark and large, PdfRenderer and the engine
  # agreeing (PdfAgreementTest), and on both its budgets.
  if [ "${HN_ONLY:-}" = pdf ]; then
    for d in phone:pixel_7 tablet:pixel_tablet; do
      step "pdf on ${d%%:*}"
      boot "${d%%:*}" "${d#*:}"
      adb install -r -t "$apks/debug/app-debug.apk" >/dev/null
      adb install -r -t "$apks/androidTest/debug/app-debug-androidTest.apk" >/dev/null
      instrument "${d%%:*}-agreement" -e class com.danvics.hearth.PdfAgreementTest
      for m in light dark large; do
        mode $m
        instrument "${d%%:*}-$m" -e class com.danvics.hearth.PdfFlowTest
      done
      mode light
      pdf_speed "${d%%:*}"
      pull_shots
      halt
    done
    emulator_end
    return
  fi
  # HN_ONLY=narrow: a 7-inch tablet upright (600 dp wide): the rail and
  # every place beside it (NarrowTabletTest), in light, dark and large,
  # with its pictures.
  if [ "${HN_ONLY:-}" = narrow ]; then
    boot tablet7 pixel_tablet 1200x1920@320
    adb install -r -t "$apks/debug/app-debug.apk" >/dev/null
    adb install -r -t "$apks/androidTest/debug/app-debug-androidTest.apk" >/dev/null
    for m in light dark large; do
      mode $m
      instrument "tablet7-$m" -e class com.danvics.hearth.NarrowTabletTest
    done
    pull_shots
    halt
    emulator_end
    return
  fi
  # HN_ONLY=notes: Notes and its folders, on the phone and the tablet
  # in light, dark and large, with their screenshots and Notes' budgets.
  if [ "${HN_ONLY:-}" = notes ]; then
    for d in phone:pixel_7 tablet:pixel_tablet; do
      step "notes on ${d%%:*}"
      boot "${d%%:*}" "${d#*:}"
      adb install -r -t "$apks/debug/app-debug.apk" >/dev/null
      adb install -r -t "$apks/androidTest/debug/app-debug-androidTest.apk" >/dev/null
      for m in light dark large; do
        mode $m
        instrument "${d%%:*}-$m" -e class com.danvics.hearth.NotesFlowTest,com.danvics.hearth.NotesFolderTest,com.danvics.hearth.DiaryFlowTest,com.danvics.hearth.NotesTagsTest
      done
      [ "${d%%:*}" = phone ] && notes_speed
      pull_shots
      halt
    done
    emulator_end
    return
  fi
  # HN_ONLY=office: Office's flow alone (OfficeFlowTest: New's document,
  # a document from another app taken in and edited), on the phone and
  # the tablet in light, dark and large.
  if [ "${HN_ONLY:-}" = office ]; then
    for d in phone:pixel_7 tablet:pixel_tablet; do
      step "office on ${d%%:*}"
      boot "${d%%:*}" "${d#*:}"
      office_tests "${d%%:*}"
      halt
    done
    emulator_end
    return
  fi
  # HN_ONLY=copilot: the Copilot's flow alone (CopilotFlowTest), on the
  # phone and the tablet in light, dark and large, with its screenshots;
  # its budgets on the phone's benchmark build.
  if [ "${HN_ONLY:-}" = copilot ]; then
    for d in phone:pixel_7 tablet:pixel_tablet; do
      step "copilot on ${d%%:*}"
      boot "${d%%:*}" "${d#*:}"
      adb install -r -t "$apks/debug/app-debug.apk" >/dev/null
      adb install -r -t "$apks/androidTest/debug/app-debug-androidTest.apk" >/dev/null
      for m in light dark large; do
        mode $m
        instrument "${d%%:*}-$m" -e class com.danvics.hearth.CopilotFlowTest
      done
      [ "${d%%:*}" = phone ] && copilot_speed
      pull_shots
      halt
    done
    emulator_end
    return
  fi
  # HN_ONLY=tasks: Tasks' flow alone (TasksFlowTest), on the phone and the
  # tablet in light, dark and large, with its screenshots and budgets.
  if [ "${HN_ONLY:-}" = tasks ]; then
    for d in phone:pixel_7 tablet:pixel_tablet; do
      step "tasks on ${d%%:*}"
      boot "${d%%:*}" "${d#*:}"
      adb install -r -t "$apks/debug/app-debug.apk" >/dev/null
      adb install -r -t "$apks/androidTest/debug/app-debug-androidTest.apk" >/dev/null
      for m in light dark large; do
        mode $m
        instrument "${d%%:*}-$m" -e class com.danvics.hearth.TasksFlowTest
      done
      [ "${d%%:*}" = phone ] && tasks_speed
      pull_shots
      halt
    done
    emulator_end
    return
  fi
  # HN_ONLY=library: the Library's flow alone (LibraryFlowTest: the
  # shelf, a book at its place, read aloud) on the phone in light, dark
  # and large, with its screenshots, then its budgets (library_speed).
  if [ "${HN_ONLY:-}" = library ]; then
    step "library on phone"
    boot phone pixel_7
    adb install -r -t "$apks/debug/app-debug.apk" >/dev/null
    adb install -r -t "$apks/androidTest/debug/app-debug-androidTest.apk" >/dev/null
    for m in light dark large; do
      mode $m
      instrument "phone-$m" -e class com.danvics.hearth.LibraryFlowTest
    done
    mode light
    library_speed
    pull_shots
    halt
    emulator_end
    return
  fi
  # HN_ONLY=transfers: the phone alone (device_tests has the steps).
  if [ "${HN_ONLY:-}" = transfers ]; then
    boot phone pixel_7
    device_tests phone
    halt
    emulator_end
    return
  fi
  # HN_ONLY=transfer-budgets: the phone and the transfer budgets alone.
  if [ "${HN_ONLY:-}" = transfer-budgets ]; then
    boot phone pixel_7
    adb install -r -t "$apks/debug/app-debug.apk" >/dev/null
    adb install -r -t "$apks/androidTest/debug/app-debug-androidTest.apk" >/dev/null
    transfer_budgets
    halt
    emulator_end
    return
  fi
  for d in phone:pixel_7 tablet:pixel_tablet; do
    step "emulator ${d%%:*} (${d#*:})"
    boot "${d%%:*}" "${d#*:}"
    device_tests "${d%%:*}"
    halt
  done
  emulator_end
}

# An emulator someone else booted (GitHub's android-emulator-runner),
# named by HN_DEVICE (phone or tablet).
attached() {
  emulator_begin
  prepare
  device_tests "${HN_DEVICE:?HN_DEVICE: phone or tablet}"
  emulator_end
}

# GitHub lost adb at the launch command (50651984516), taking the
# stand-in's connection with it. Retry only that transport failure,
# before any of the flow's actual interactions or assertions.
maestro_launch_offline() {
  python3 - "$1" <<'PY'
import json
import pathlib
import re
import sys

reports = list(pathlib.Path(sys.argv[1]).rglob("commands.json"))
if len(reports) != 1:
    sys.exit(1)
commands = json.loads(reports[0].read_text())
for setup in commands[:-1]:
    if setup["metadata"]["status"] != "COMPLETED" or not set(setup["command"]) <= {"defineVariablesCommand", "applyConfigurationCommand", "runScriptCommand"}:
        sys.exit(1)
last = commands[-1]
error = last["metadata"].get("error") or {}
offline = re.fullmatch(r"Command failed \(host:transport:emulator-\d+\): device offline", error.get("message", ""))
sys.exit(0 if offline and "launchAppCommand" in last["command"] and last["metadata"]["status"] == "FAILED" else 1)
PY
}

maestro_attempt() {
  local dir=$1 flow=$2
  tunnel
  (cd "$dir" && maestro test "$root/$flow" -e ORIGIN="$origin" -e STANDIN="$origin" \
    --test-output-dir "$dir" --format junit --output "$dir/report.xml")
}

# maestro_flows: every flows/maestro/*-android.yaml on the device adb
# sees, the debug build installed fresh and started by each flow on the
# stand-in (ORIGIN, through adb reverse; STANDIN is the same address as
# the runner reaches it, for the flows' checks of what Hearth stored).
# Each flow's screenshots and report go to maestro/<flow>/.
maestro_flows() {
  emulator_begin
  prepare
  command -v maestro >/dev/null || { echo "maestro is not on the PATH" >&2; return 1; }
  adb install -r -t "$apks/debug/app-debug.apk" >/dev/null
  mode light
  local f name dir
  for f in flows/maestro/*-android.yaml; do
    name=$(basename "$f" .yaml)
    dir=$out/maestro/$name
    rm -rf "$dir" "$dir-offline" && mkdir -p "$dir"
    step "maestro $name"
    if maestro_attempt "$dir" "$f"; then continue; fi
    if maestro_launch_offline "$dir"; then
      step "maestro $name lost adb before launch, retrying once"
      mv "$dir" "$dir-offline"
      mkdir "$dir"
      device_ready
      if maestro_attempt "$dir" "$f"; then continue; fi
    fi
    failed+=("maestro-$name")
    adb logcat -d > "$dir/logcat.txt" 2>/dev/null || true
  done
  emulator_end
}

# --- Live Hearth ------------------------------------------------------------

# live: the debug build against a real Hearth (HN_LIVE_ORIGIN) with a
# temporary account (HN_LIVE_USER, HN_LIVE_PASSWORD, never printed: they go
# to the device in a file the test reads and that is removed after), on a
# phone and a tablet, light and dark: sign-in, Files, Notes, Apps and a web
# screen through a ticket (LiveFlow), with screenshots; on the phone the
# cold start against it (am start on the benchmark build, as
# cold_start), and, when HN_LIVE_RELEASE_APK names the signed release
# APK (a path in the checkout), what Android says of its App Links.
live() {
  : "${HN_LIVE_ORIGIN:?}" "${HN_LIVE_USER:?}" "${HN_LIVE_PASSWORD:?}"
  [ "${HN_ONLY:-}" = dav ] && { live_dav; return; }
  [ "${HN_ONLY:-}" = walk ] && { live_walk; return; }
  [ "${HN_ONLY:-}" = handoff ] && { live_handoff; return; }
  [ "${HN_ONLY:-}" = talk-presence ] && { live_talk_presence; return; }
  [ "${HN_ONLY:-}" = talk-call ] && { live_talk_call; return; }
  [ "${HN_ONLY:-}" = talk-pair ] && { live_talk_pair; return; }
  [ "${HN_ONLY:-}" = talk-typing ] && { live_talk_typing; return; }
  [ "${HN_ONLY:-}" = typst ] && { live_typst; return; }
  [ "${HN_ONLY:-}" = speed ] && { live_speed; return; }
  build
  rm -rf "$shots" "$out/budgets.txt"
  adb start-server >/dev/null
  local secret=$root/.work/hearth-live
  for d in phone:pixel_7 tablet:pixel_tablet; do
    local name=${d%%:*}
    step "live $name (${d#*:})"
    boot "$name" "${d#*:}"
    adb install -r -t "$apks/debug/app-debug.apk" >/dev/null
    adb install -r -t "$apks/androidTest/debug/app-debug-androidTest.apk" >/dev/null
    ( umask 077; printf '%s\n%s\n' "$HN_LIVE_USER" "$HN_LIVE_PASSWORD" > "$secret" )
    adb push "$secret" /data/local/tmp/hearth-live >/dev/null
    rm -f "$secret"
    for m in light dark; do
      mode $m
      origin=$HN_LIVE_ORIGIN instrument "$name-$m" -e class com.danvics.hearth.LiveFlow
    done
    # Files on live Hearth: sample files, made and removed by the test.
    origin=$HN_LIVE_ORIGIN instrument "$name-files" -e class com.danvics.hearth.LiveFiles
    adb shell rm -f /data/local/tmp/hearth-live
    if [ "$name" = phone ]; then
      # Signed in from the last LiveFlow: the cold start against live Hearth.
      local saved=$origin; origin=$HN_LIVE_ORIGIN
      adb install -r -d "$apks/benchmark/app-benchmark.apk" >/dev/null
      launches live
      adb install -r -d "$apks/debug/app-debug.apk" >/dev/null
      origin=$saved
    fi
    origin=$HN_LIVE_ORIGIN instrument "$name-signout" -e class com.danvics.hearth.LiveSignOut
    # The shots live in the app's files: taken before the release APK
    # replaces the app.
    pull_shots
    [ "$name" = phone ] && [ -n "${HN_LIVE_RELEASE_APK:-}" ] && release_links
    halt
  done
  cat "$shots"/budgets-*.txt >> "$out/budgets.txt" 2>/dev/null || true
  cat "$out/budgets.txt" 2>/dev/null || true
  if [ ${#failed[@]} -gt 0 ]; then echo "failed: ${failed[*]}" >&2; return 1; fi
}

# live, HN_ONLY=speed: a 200 MB upload and its download three times as
# one stream and three times as ranges, by turns, through the app's core
# against the real Hearth on a phone (LiveTransferSpeed), MB/s of each
# into budgets.txt; fails when the ranges' median download is slower than
# the upload.
live_speed() {
  build
  rm -rf "$shots"
  adb start-server >/dev/null
  local secret=$root/.work/hearth-live
  boot phone pixel_7
  adb install -r -t "$apks/debug/app-debug.apk" >/dev/null
  adb install -r -t "$apks/androidTest/debug/app-debug-androidTest.apk" >/dev/null
  ( umask 077; printf '%s\n%s\n' "$HN_LIVE_USER" "$HN_LIVE_PASSWORD" > "$secret" )
  adb push "$secret" /data/local/tmp/hearth-live >/dev/null
  rm -f "$secret"
  origin=$HN_LIVE_ORIGIN instrument phone-speed -e class com.danvics.hearth.LiveTransferSpeed
  adb shell rm -f /data/local/tmp/hearth-live
  pull_shots
  halt
  cat "$shots"/budgets-*.txt > "$out/budgets.txt" 2>/dev/null || true
  cat "$out/budgets.txt" 2>/dev/null || true
  # The budget: a download at least as fast as an upload over the same
  # link (ranges at once down, chunks at once up).
  local d u
  d=$(sed -n 's/^live-download-200mb-mbs //p' "$out/budgets.txt")
  u=$(sed -n 's/^live-upload-200mb-mbs //p' "$out/budgets.txt")
  if [ -z "$d" ] || [ -z "$u" ]; then
    failed+=("speed: no measurement")
  elif awk -v d="$d" -v u="$u" 'BEGIN { exit !(d < u) }'; then
    failed+=("speed: download $d MB/s under upload $u MB/s")
  fi
  local one
  one=$(sed -n 's/^live-download-200mb-one-stream-median-mbs //p' "$out/budgets.txt")
  echo "live 200 MB: download ${d:-?} MB/s as ranges (one stream ${one:-?}; medians of 3), upload ${u:-?} MB/s (budget: download at least upload)" | tee -a "$out/budgets.txt"
  if [ ${#failed[@]} -gt 0 ]; then echo "failed: ${failed[*]}" >&2; return 1; fi
}

# live, HN_ONLY=handoff: one sign-in for both apps against the real Hearth
# on a phone: Hearth signed in as the temporary account, Hearth Talk's
# Continue as and Hearth's Allow, then Hearth's sign-out ending Talk's
# session (HandoffFlowTest), shots live-handoff-*.
live_handoff() {
  build
  rm -rf "$shots"
  adb start-server >/dev/null
  local secret=$root/.work/hearth-live
  boot phone pixel_7
  adb install -r -t "$apks/debug/app-debug.apk" >/dev/null
  adb install -r -t "$apks/androidTest/debug/app-debug-androidTest.apk" >/dev/null
  adb install -r -t "$talk_apks/debug/talk-debug.apk" >/dev/null
  adb install -r -t "$talk_apks/androidTest/debug/talk-debug-androidTest.apk" >/dev/null
  ( umask 077; printf '%s\n%s\n' "$HN_LIVE_USER" "$HN_LIVE_PASSWORD" > "$secret" )
  adb push "$secret" /data/local/tmp/hearth-live >/dev/null
  rm -f "$secret"
  mode light
  origin=$HN_LIVE_ORIGIN instrument live-handoff-hearth -e class com.danvics.hearth.HandoffSide#signInLive
  origin=$HN_LIVE_ORIGIN use_runner=$talk_runner instrument live-handoff -e class com.danvics.hearth.talk.HandoffFlowTest
  adb shell rm -f /data/local/tmp/hearth-live
  pull_shots
  halt
  if [ ${#failed[@]} -gt 0 ]; then echo "failed: ${failed[*]}" >&2; return 1; fi
}

# live, HN_ONLY=talk-presence: Hearth Talk's typing and online marks
# both ways against live Hearth (LiveTalkPresence): the app signed in as
# one temporary account (HN_LIVE_USER), the test speaking for a second
# (HN_LIVE_USER_B) over Hearth's API and event stream. The accounts are
# made and deleted by whoever runs it.
live_talk_presence() {
  : "${HN_LIVE_USER_B:?two temporary accounts}" "${HN_LIVE_PASSWORD_B:?}"
  build
  rm -rf "$shots"
  adb start-server >/dev/null
  local secret=$root/.work/hearth-live
  boot phone pixel_7
  adb install -r -t "$talk_apks/debug/talk-debug.apk" >/dev/null
  adb install -r -t "$talk_apks/androidTest/debug/talk-debug-androidTest.apk" >/dev/null
  ( umask 077; printf '%s\n%s\n%s\n%s\n' "$HN_LIVE_USER" "$HN_LIVE_PASSWORD" "$HN_LIVE_USER_B" "$HN_LIVE_PASSWORD_B" > "$secret" )
  adb push "$secret" /data/local/tmp/hearth-live >/dev/null
  rm -f "$secret"
  mode light
  origin=$HN_LIVE_ORIGIN use_runner=$talk_runner instrument live-talk-presence -e class com.danvics.hearth.talk.LiveTalkPresence
  adb shell rm -f /data/local/tmp/hearth-live
  pull_shots
  halt
  if [ ${#failed[@]} -gt 0 ]; then echo "failed: ${failed[*]}" >&2; return 1; fi
}

# live, HN_ONLY=talk-call: Hearth Talk's live check (LiveTalkMatrix) on a
# phone against live Hearth: calls and messages with the web and the
# iPhone app on the plan's clock (ci/talk-live/plan.py; HN_TALK_PLAN, the
# plan's JSON). The app signs in as HN_LIVE_USER ("Callq Ada"); the web
# runs beside it from Hearth's scripts/golive-dell.sh with
# web/golive/talk-matrix.spec.ts, the iPhone on GitHub
# (ci/apple/talk-live.sh). The emulator keeps its sound devices (silence)
# and has emulated cameras (a moving picture) for the video calls; HN_PUSH
# (Firebase's google-services.json in the checkout) gives the build push,
# for the notification of a message while the app is in the background.
# Each scenario's figures land in shots/callq-*.txt (ci/talk-live/report.py).
# live, HN_ONLY=talk-pair: Hearth Talk and the person at the other end
# (LiveCallPair: a second core and engine in the test, so what the other
# side sees is asserted) on the real Hearth and its LiveKit, two temporary
# accounts (HN_LIVE_USER, _PASSWORD, _USER_B, _PASSWORD_B). First with
# nothing allowed beforehand, each question answered as it comes; then with
# no screen of Talk open (Decline from the notification, a headset's
# answer); then with the microphone and the camera refused for good.
# Notifications are never allowed: a ring must show without.
# HN_ATTACHED=1 (GitHub's runners): the APKs are built and the emulator adb
# sees is running already.
live_talk_pair() {
  : "${HN_LIVE_USER_B:?two temporary accounts}" "${HN_LIVE_PASSWORD_B:?}"
  [ -n "${HN_ATTACHED:-}" ] || build
  rm -rf "$shots"
  adb start-server >/dev/null
  local secret=$root/.work/hearth-live
  if [ -n "${HN_ATTACHED:-}" ]; then prepare; else HN_EMU_AUDIO=1 HN_EMU_CAMERA=1 boot phone pixel_7; fi
  adb install -r -t "$talk_apks/debug/talk-debug.apk" >/dev/null
  adb install -r -t "$talk_apks/androidTest/debug/talk-debug-androidTest.apk" >/dev/null
  ( umask 077; printf '%s\n%s\n%s\n%s\n' "$HN_LIVE_USER" "$HN_LIVE_PASSWORD" "$HN_LIVE_USER_B" "$HN_LIVE_PASSWORD_B" > "$secret" )
  adb push "$secret" /data/local/tmp/hearth-live >/dev/null
  rm -f "$secret"
  mode light
  local origin=$HN_LIVE_ORIGIN use_runner=$talk_runner pair=com.danvics.hearth.talk.LiveCallPair
  instrument live-pair-asked -e permissions asked -e class $pair#calls
  instrument live-pair-closed -e permissions asked -e class $pair#withTalkClosed
  talk_refuse
  instrument live-pair-refused -e permissions refused -e class $pair#calls
  adb shell rm -f /data/local/tmp/hearth-live
  pull_shots
  [ -n "${HN_ATTACHED:-}" ] || halt
  if [ ${#failed[@]} -gt 0 ]; then echo "failed: ${failed[*]}" >&2; return 1; fi
}

# live, HN_ONLY=talk-typing: "typing…" between Hearth Talk, Hearth's web
# page in Chromium on this machine (ci/talk-live/typing-web.mjs; `npm i
# playwright` and its Chromium in HN_WEB_MODULES beforehand) and a second
# phone's core (LiveTyping), on the real Hearth with three temporary
# accounts (HN_LIVE_USER, _USER_B the web's, _USER_C and their passwords).
# HN_ATTACHED=1 as for talk-pair.
live_talk_typing() {
  : "${HN_LIVE_USER_B:?three temporary accounts}" "${HN_LIVE_PASSWORD_B:?}" "${HN_LIVE_USER_C:?}" "${HN_LIVE_PASSWORD_C:?}" "${HN_WEB_MODULES:?}"
  [ -n "${HN_ATTACHED:-}" ] || build
  rm -rf "$shots"
  mkdir -p "$shots"
  adb start-server >/dev/null
  local secret=$root/.work/hearth-live web
  if [ -n "${HN_ATTACHED:-}" ]; then prepare; else boot phone pixel_7; fi
  adb install -r -t "$talk_apks/debug/talk-debug.apk" >/dev/null
  adb install -r -t "$talk_apks/androidTest/debug/talk-debug-androidTest.apk" >/dev/null
  ( umask 077; printf '%s\n%s\n%s\n%s\n%s\n%s\n' "$HN_LIVE_USER" "$HN_LIVE_PASSWORD" "$HN_LIVE_USER_B" "$HN_LIVE_PASSWORD_B" "$HN_LIVE_USER_C" "$HN_LIVE_PASSWORD_C" > "$secret" )
  adb push "$secret" /data/local/tmp/hearth-live >/dev/null
  rm -f "$secret"
  mode light
  cp ci/talk-live/typing-web.mjs "$HN_WEB_MODULES/"
  HN_WEB_PORT=18991 HN_WEB_SHOTS=$shots node "$HN_WEB_MODULES/typing-web.mjs" > "$out/typing-web.txt" 2>&1 &
  web=$!
  local i
  for i in $(seq 1 90); do grep -q 'is ready' "$out/typing-web.txt" && break; kill -0 "$web" 2>/dev/null || break; sleep 1; done
  if grep -q 'is ready' "$out/typing-web.txt"; then
    adb reverse tcp:18991 tcp:18991 >/dev/null
    origin=$HN_LIVE_ORIGIN use_runner=$talk_runner instrument live-typing -e class com.danvics.hearth.talk.LiveTyping
  else
    cat "$out/typing-web.txt" >&2
    failed+=("typing-web")
  fi
  kill "$web" 2>/dev/null || true
  adb shell rm -f /data/local/tmp/hearth-live
  pull_shots
  [ -n "${HN_ATTACHED:-}" ] || halt
  if [ ${#failed[@]} -gt 0 ]; then echo "failed: ${failed[*]}" >&2; return 1; fi
}

live_talk_call() {
  : "${HN_TALK_PLAN:?the plan, from ci/talk-live/plan.py}"
  build
  rm -rf "$shots"
  adb start-server >/dev/null
  local secret=$root/.work/hearth-live
  HN_EMU_AUDIO=1 HN_EMU_CAMERA=1 boot phone pixel_7
  adb install -r -t "$talk_apks/debug/talk-debug.apk" >/dev/null
  adb install -r -t "$talk_apks/androidTest/debug/talk-debug-androidTest.apk" >/dev/null
  ( umask 077; printf '%s\n%s\n' "$HN_LIVE_USER" "$HN_LIVE_PASSWORD" > "$secret" )
  adb push "$secret" /data/local/tmp/hearth-live >/dev/null
  rm -f "$secret"
  printf '%s' "$HN_TALK_PLAN" > "$root/.work/hearth-plan"
  adb push "$root/.work/hearth-plan" /data/local/tmp/hearth-plan >/dev/null
  mode light
  origin=$HN_LIVE_ORIGIN use_runner=$talk_runner instrument live-talk-call -e class com.danvics.hearth.talk.LiveTalkMatrix#matrix
  adb shell rm -f /data/local/tmp/hearth-live
  # The main run's figures, before the closed app's run clears the log.
  adb logcat -d -v time -s HearthCall:D Callq:I > "$out/live-talk-call-figures.txt" 2>/dev/null || true
  talk_closed

  pull_shots
  halt
  if [ ${#failed[@]} -gt 0 ]; then echo "failed: ${failed[*]}" >&2; return 1; fi
}

# An absent process is expected before the web sends. Convert pidof's
# no-match on the device so losing adb cannot pass as a closed process.
talk_pid() {
  local pid
  pid=$(adb shell "pidof '$talk_pkg' || [ \$? -eq 1 ]" 2>/dev/null | tr -d '\r') || return 1
  [[ "$pid" =~ ^[0-9\ ]*$ ]] || return 1
  echo "${pid:-none}"
}

# Inspect only the active list on the isolated emulator. Read the whole
# dump (an early exit gives adb SIGPIPE), return only the match status.
talk_notification() {
  adb shell dumpsys notification --noredact 2>/dev/null | tr -d '\r' |
    awk -v pkg="pkg=$talk_pkg " -v title="android.title=String ($1)" '
      /^[[:space:]]*Notification List:/ {list=1; supported=1; next}
      list && /^[[:space:]]*NotificationRecord\(/ {on = index($0, pkg) > 0; next}
      list && /^[[:space:]]*(Snoozed [Nn]otifications|Ranking Config|Historical notifications|Enqueued Notification List|Notification listeners):/ {list=0}
      list && on && index($0, title) {seen=1}
      END {if (!supported) exit 2; print seen ? "present" : "absent"}'
}

# LiveTalkMatrix ends before the scheduled send. Verify that Talk is
# stopped and the chat has no stale notification just before that send.
# Firebase may start Talk again for delivery. Record the first sighting
# for both the report and the tap test, regardless of the new process.
talk_closed() {
  local steps t0
  # A plan with T0 0 negotiates the start time on the device.
  # Keep the main run's evidence if it failed before negotiation.
  t0=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["t0"])' "$root/.work/hearth-plan")
  if [ "$t0" = 0 ] && ! t0=$(adb shell cat "/sdcard/Android/data/$talk_pkg/files/shots/t0.txt" 2>/dev/null | tr -d '\r'); then
    t0=
  fi
  if ! [[ "$t0" =~ ^[1-9][0-9]{9}$ ]]; then
    echo "Talk's start time was not available for the closed-app check" >&2
    failed+=("live-talk-start-time")
    return 0
  fi
  steps=$(python3 - "$root/.work/hearth-plan" "$t0" <<'PY'
import json, sys
p = json.load(open(sys.argv[1]))
if p["t0"] == 0:
    p["t0"] = int(sys.argv[2])
for s in p["scenarios"]:
    if not s.get("after"):
        continue
    for st in s["steps"]:
        if st["who"] == "android" and st["do"] == "tapNotification":
            sent = next(t for t in s["steps"] if t["who"] == st["chat"] and t["do"] == "send" and t["chat"] == "android")
            print(p["t0"] + s["at"] + sent["at"], s["id"], p["names"][st["chat"]])
PY
)
  [ -n "$steps" ] || return 0
  mkdir -p "$shots"
  local at id name checked running status seen closed send before
  local stamp="/sdcard/Android/data/$talk_pkg/files/shots/notified-at.txt"
  while read -r at id name; do
    send=$((at * 1000))
    seen=0
    closed=false
    while (( $(date +%s%3N) < send - 4000 )); do sleep 0.5; done
    status=$(talk_notification "$name") || status=unknown
    before=$(talk_pid) || before=unknown
    checked=$(date +%s%3N)
    if [[ "$before" == none && "$status" == absent ]] && (( checked >= send - 5000 && checked < send )); then
      closed=true
      while (( $(date +%s%3N) < send + 60000 )); do
        status=$(talk_notification "$name") || break
        if [ "$status" = present ]; then
          seen=$(date +%s%3N)
          break
        fi
        sleep 0.5
      done
    else
      echo "Could not verify closed Talk before $id (process=$before, notification=$status)" >&2
      failed+=("live-talk-preflight-$id")
    fi
    if ! running=$(talk_pid); then
      running=unknown
      failed+=("live-talk-process-$id")
    fi
    echo "callq {\"actor\":\"android-lane\",\"scenario\":\"$id\",\"checkedAt\":$checked,\"closedBeforeSend\":$closed,\"notifiedAt\":$seen,\"processAtCheck\":\"$running\"}" | tee -a "$shots/callq-closed.txt"
    if (( seen < send - 500 || seen > send + 60000 )); then
      echo "No fresh on-time notification for $id" >&2
      failed+=("live-talk-closed-$id")
      continue
    fi
    if ! adb shell "echo '$seen' > '$stamp'"; then
      failed+=("live-talk-stamp-$id")
      continue
    fi
    origin=$HN_LIVE_ORIGIN use_runner=$talk_runner instrument live-talk-closed -e class com.danvics.hearth.talk.LiveTalkMatrix#fromNotification
  done <<<"$steps"
}

# live, HN_ONLY=walk: only the signed release APK walked against live
# Hearth on a phone (release_links), for a web screen's fix tried again
# without the instrumented flows first.
# HN_ATTACHED=1: on an emulator someone else booted (release.yml's walk
# after the signed build, GitHub's android-emulator-runner).
live_walk() {
  : "${HN_LIVE_RELEASE_APK:?}"
  rm -rf "$shots" "$out/budgets.txt"
  adb start-server >/dev/null
  if [ -n "${HN_ATTACHED:-}" ]; then
    release_links
  else
    boot phone pixel_7
    release_links
    halt
  fi
  cat "$out/budgets.txt" 2>/dev/null || true
}

# live, HN_ONLY=dav: Hearth's contacts and calendars on a phone against
# the real Hearth (LiveDav): what the account holds on Hearth reaches the
# system's stores, what the phone makes reaches Hearth (the caller checks
# Hearth's side); the system's Contacts and Calendar apps' screens kept.
live_dav() {
  build
  rm -rf "$shots"
  adb start-server >/dev/null
  local secret=$root/.work/hearth-live
  boot phone pixel_7
  adb install -r -t "$apks/debug/app-debug.apk" >/dev/null
  adb install -r -t "$apks/androidTest/debug/app-debug-androidTest.apk" >/dev/null
  ( umask 077; printf '%s\n%s\n' "$HN_LIVE_USER" "$HN_LIVE_PASSWORD" > "$secret" )
  adb push "$secret" /data/local/tmp/hearth-live >/dev/null
  rm -f "$secret"
  mode light
  origin=$HN_LIVE_ORIGIN instrument live-dav -e class com.danvics.hearth.LiveDav
  adb shell rm -f /data/local/tmp/hearth-live
  system_apps live "Live Hearth Contact" "Live Phone Event" 1796223600000
  pull_shots
  halt
  if [ ${#failed[@]} -gt 0 ]; then echo "failed: ${failed[*]}" >&2; return 1; fi
}

# live, HN_ONLY=typst: a new Typst document on a phone against live
# Hearth, opened in Hearth's own Typst editor in the app's web view (the
# stand-in only draws a placeholder there): its source editor, then its
# pages drawn in Preview, with a shot of each (LiveTypst; the document is
# removed by the test).
live_typst() {
  build
  rm -rf "$shots"
  adb start-server >/dev/null
  local secret=$root/.work/hearth-live
  boot phone pixel_7
  adb install -r -t "$apks/debug/app-debug.apk" >/dev/null
  adb install -r -t "$apks/androidTest/debug/app-debug-androidTest.apk" >/dev/null
  ( umask 077; printf '%s\n%s\n' "$HN_LIVE_USER" "$HN_LIVE_PASSWORD" > "$secret" )
  adb push "$secret" /data/local/tmp/hearth-live >/dev/null
  rm -f "$secret"
  mode light
  origin=$HN_LIVE_ORIGIN instrument live-typst -e class com.danvics.hearth.LiveTypst
  adb shell rm -f /data/local/tmp/hearth-live
  pull_shots
  halt
  if [ ${#failed[@]} -gt 0 ]; then echo "failed: ${failed[*]}" >&2; return 1; fi
}

# The signed release APK's App Links (it carries the key Hearth's
# assetlinks.json names): installed in place of the test builds, verified
# again, and asked of; then a link to Hearth opened as any app would.
release_links() {
  step "release APK: App Links"
  adb uninstall com.danvics.hearth.test >/dev/null 2>&1 || true
  adb uninstall $pkg >/dev/null 2>&1 || true
  adb install "$HN_LIVE_RELEASE_APK" | tr -d '\r' | tee "$out/release-install.txt"
  adb shell pm verify-app-links --re-verify $pkg
  sleep 20
  local host; host=$(sed -n 's|^val hearthOrigin = "https://\([^"]*\)"|\1|p' android/app/build.gradle.kts)
  {
    echo "\$ pm get-app-links $pkg"
    adb shell pm get-app-links $pkg | tr -d '\r'
    echo "\$ am start -a VIEW -c BROWSABLE -d https://$host/files/all/Documents"
    adb shell am start -W -a android.intent.action.VIEW -c android.intent.category.BROWSABLE -d "https://$host/files/all/Documents" | tr -d '\r'
  } | tee "$out/release-app-links.txt"
  sleep 5
  mkdir -p "$shots"
  adb exec-out screencap -p > "$shots/phone-release-link.png"
  release_walk
  adb uninstall $pkg >/dev/null
}

# The signed release APK used as a person would, against live Hearth: the
# temporary account typed into sign-in, then Home, Files, a folder, an
# office document and a PDF, Notes and the Library (Talk is Hearth Talk's), light and dark, each screen kept as
# phone-release-<theme>-<screen>.png; then cold starts from the app's own
# cache (median of five, "Fully drawn").
release_walk() {
  step "release APK: walked against live"
  rm -f "$out/office-opens.txt"
  # The web screens' console (WebPage's log, hearth.web) kept as it comes,
  # so it survives an emulator that goes down mid-walk.
  adb logcat -c
  adb logcat -v epoch -s hearth.web:W > "$out/web-console.txt" 2>/dev/null &
  local console=$!
  adb shell am force-stop $pkg
  # Allowed beforehand: Android's question lay over Home and took the taps.
  adb shell pm grant $pkg android.permission.POST_NOTIFICATIONS 2>/dev/null || true
  adb shell am start -W -n $pkg/.app.MainActivity >/dev/null
  sleep 4
  # The Server screen first (a fresh install assumes no server): the
  # built-in address's host, then Continue (the app checks it is Hearth).
  local server; server=$(sed -n 's|^val hearthOrigin = "https://\([^"]*\)"|\1|p' android/app/build.gradle.kts)
  tap Server && sleep 2 && adb shell input text "$server" && tap Continue
  sleep 6
  # Typed once the keyboard is up (keys sent before it are lost).
  tap "Username or email" && sleep 2 && adb shell input text "$HN_LIVE_USER"
  tap Password && sleep 2 && adb shell input text "$HN_LIVE_PASSWORD" && adb shell input keyevent KEYCODE_ENTER
  sleep 8
  for m in light dark; do
    mode $m
    # Dark from a fresh start of the app: the second pass's Office open is
    # then the warm open of a later visit (the engine's files cached, the
    # app new), and the emulator's renderer, which has gone down in a
    # second Office open within one run, starts afresh.
    if [ $m = dark ]; then
      adb shell am force-stop $pkg
      adb shell am start -W -n $pkg/.app.MainActivity >/dev/null
      # A minute with the app open, as a person browses before opening a
      # document: the kept page and the editor it keeps ready settle.
      sleep "${HN_SETTLE:-60}"
    fi
    local p=$shots/phone-release-$m
    tap Home || true; sleep 3; adb exec-out screencap -p > "$p-home.png"
    # Scan: Google's scanner opens (it is Play services' own screen; what
    # it saves is ScanTest's), pictured, then closed.
    [ $m = light ] && tap Scan && { sleep 8; adb exec-out screencap -p > "$p-scan.png"; adb shell input keyevent KEYCODE_BACK; sleep 2; }
    tap Files || true; sleep 3; adb exec-out screencap -p > "$p-files.png"
    tap Notes || true; sleep 3; adb exec-out screencap -p > "$p-folder.png"
    adb shell input keyevent KEYCODE_BACK; sleep 1
    # Office documents and PDFs open full screen (an account without
    # them skips these screens).
    # Office: kept until the editor says it has loaded (its timing mark in
    # the console), a minute at most.
    tap Report.docx && {
      local tapped; tapped=$(adb shell date +%s%3N | tr -d '\r')
      local before; before=$(grep -c "mark hearth-office-loaded" "$out/web-console.txt" || true)
      for _ in $(seq 60); do
        [ "$(grep -c "mark hearth-office-loaded" "$out/web-console.txt" || true)" -gt "$before" ] && break
        sleep 1
      done
      # From the tap to the editor loaded, by the device's clock.
      grep "mark hearth-office-loaded" "$out/web-console.txt" | tail -n +$((before + 1)) | head -1 \
        | awk -v t="$tapped" '{printf "%d\n", $1 * 1000 - t}' >> "$out/office-opens.txt" || true
      sleep 1; adb exec-out screencap -p > "$p-office.png"; adb shell input keyevent KEYCODE_BACK; sleep 2; }
    tap Reading.pdf && { sleep 10; adb exec-out screencap -p > "$p-pdf.png"; adb shell input keyevent KEYCODE_BACK; sleep 2; }
    tap Notes last || true; sleep 8; adb exec-out screencap -p > "$p-notes.png"
    tap Library last || true; sleep 8; adb exec-out screencap -p > "$p-library.png"
    tap Home || true; sleep 1
  done
  # Hearth's own timing marks (WebPage's console log, kept above):
  # Office's opens, cold then warm.
  kill $console 2>/dev/null || true
  echo "release-live-office-open-ms $(tr '\n' ' ' < "$out/office-opens.txt" 2>/dev/null)" | tee -a "$out/budgets.txt"
  mode light
  local drawn=()
  for i in 1 2 3 4 5; do
    adb shell am force-stop $pkg
    adb logcat -c
    adb shell am start -W -n $pkg/.app.MainActivity >/dev/null
    sleep 3
    drawn+=("$(adb logcat -d | drawn_ms)")
  done
  echo "release-live-cold-start-ms ${drawn[*]}" | tee -a "$out/budgets.txt"
}


# --- Google Play's listing screenshots ---------------------------------------

# store: the pictures for Google Play's listing of both apps, taken from a
# real Hearth (HN_LIVE_ORIGIN) signed in as the review account
# (HN_LIVE_USER, HN_LIVE_PASSWORD: appreview-ios, which holds made-up
# files and chats only; never printed), light, the status bar in the
# system's demo mode. Three screens, the sizes Play asks for: a 9:16 phone
# (1080x1920), a 7-inch tablet held sideways (1920x1200; upright, at 600
# dp, Hearth's three panes leave the file list a sliver) and a 10-inch
# tablet (2560x1600). The debug builds, typed in as a person would (Server, then
# the account). Pictures: shots/store/<app>-<device>-<screen>.png; the
# chosen ones are copied into fastlane/play/<app>/en-US/images.
store() {
  : "${HN_LIVE_ORIGIN:?}" "${HN_LIVE_USER:?}" "${HN_LIVE_PASSWORD:?}"
  build
  shots=$out/shots/store
  rm -rf "$shots" && mkdir -p "$shots"
  adb start-server >/dev/null
  for d in phone:pixel_7:1080x1920@420 tablet7:pixel_tablet:1920x1200@320 tablet10:pixel_tablet:2560x1600@320; do
    local name=${d%%:*} rest=${d#*:}
    # HN_STORE_DEVICES (phone, tablet7, tablet10; space-separated): only
    # these screens, to take one size again.
    [[ " ${HN_STORE_DEVICES:-phone tablet7 tablet10} " == *" $name "* ]] || continue
    step "store $name (${rest#*:})"
    boot "$name" "${rest%%:*}" "${rest#*:}"
    demo_status
    mode light
    adb install -r -t "$apks/debug/app-debug.apk" >/dev/null
    store_hearth "$name"
    # Talk alone on the device: its own Server and sign-in (with Hearth
    # installed it would offer Continue as instead).
    adb uninstall $pkg >/dev/null
    adb install -r -t "$talk_apks/debug/talk-debug.apk" >/dev/null
    store_talk "$name"
    halt
  done
  ls "$shots"
  if [ ${#failed[@]} -gt 0 ]; then echo "failed: ${failed[*]}" >&2; return 1; fi
}

# The system's demo mode: a fixed clock, full signal and battery, no
# notifications, so the pictures show the app and nothing of the machine.
demo_status() {
  adb shell settings put global sysui_demo_allowed 1
  local b="adb shell am broadcast -a com.android.systemui.demo"
  $b -e command enter >/dev/null
  $b -e command clock -e hhmm 0941 >/dev/null
  $b -e command battery -e level 100 -e plugged false >/dev/null
  $b -e command network -e wifi show -e level 4 -e mobile show -e datatype none -e level 4 >/dev/null
  $b -e command notifications -e visible false >/dev/null
}

# shot APP DEVICE SCREEN: the screen as it is now.
shot() {
  sleep "${4:-3}"
  adb exec-out screencap -p > "$shots/$1-$2-$3.png"
}

# store_signin PACKAGE: the app started fresh, then the sign-in form as a
# person fills it with the keyboard's own actions: the server and Next
# (the app checks it, then shows the account's fields), the account and
# Next (to the password, which a phone's keyboard would otherwise cover),
# the password and Go. A screen without the fields is kept as
# <package>-signin-<device>.png.
store_signin() {
  local host=${HN_LIVE_ORIGIN#https://}
  adb shell am force-stop "$1"
  adb shell monkey -p "$1" -c android.intent.category.LAUNCHER 1 >/dev/null 2>&1
  sleep 6
  # Again once the app is up: the first time can come before System UI
  # listens.
  demo_status
  tap Server || { shot "$1" "$2" signin 0; return 1; }
  sleep 2; adb shell input text "$host"; adb shell input keyevent KEYCODE_ENTER
  sleep 6
  tap "Username or email" || { shot "$1" "$2" signin 0; return 1; }
  sleep 2; adb shell input text "$HN_LIVE_USER"; adb shell input keyevent KEYCODE_ENTER
  sleep 2; adb shell input text "$HN_LIVE_PASSWORD"; adb shell input keyevent KEYCODE_ENTER
  sleep 12
}

# back DEVICE: in Talk, the system's Back where a chat was opened over the
# list (phones); tablets show both side by side, and Back would leave the
# app.
back() {
  [ "$1" = phone ] || return 0
  adb shell input keyevent KEYCODE_BACK
  sleep 2
}

# store_hearth DEVICE: Hearth's screens. Taps that find nothing leave the
# screen as it was, and the picture shows it (looked at before use).
# Notes and the Library are left out: the review account has none.
store_hearth() {
  local d=$1
  store_signin $pkg "$d" || { echo "store: Hearth's sign-in not found on $d" >&2; failed+=("store-hearth-$d"); return 0; }
  tap Home || true; shot hearth "$d" 1-home
  tap Files || true; shot hearth "$d" 2-files
  tap Photos && shot hearth "$d" 3-photos 5
  adb shell input keyevent KEYCODE_BACK; sleep 2
  tap "Community fair" && shot hearth "$d" 4-folder
  # Office opens full screen on every device; Back closes it.
  tap "Fair budget.xlsx" && { shot hearth "$d" 5-office 45; adb shell input keyevent KEYCODE_BACK; sleep 3; }
  adb shell input keyevent KEYCODE_BACK; sleep 2
  tap Travel && sleep 3 && tap "Lisbon trip.pdf" && { shot hearth "$d" 6-pdf 10; adb shell input keyevent KEYCODE_BACK; sleep 3; }
  return 0
}

# store_talk DEVICE: Hearth Talk's screens: the list, a group chat, a
# direct chat.
store_talk() {
  local d=$1
  store_signin $talk_pkg "$d" || { echo "store: Talk's sign-in not found on $d" >&2; failed+=("store-talk-$d"); return 0; }
  shot talk "$d" 1-list 5
  tap "Weekend hike" && shot talk "$d" 2-chat 5
  back "$d"
  tap "Ada Okafor" && shot talk "$d" 3-direct 5
  back "$d"
  tap "Community fair" && shot talk "$d" 4-group 5
  return 0
}

# --- The live walk (Maestro) --------------------------------------------------

# Maestro, pinned (the release workflow's smoke flow uses the same), kept
# in the lane's cache.
maestro_version=2.13.0
maestro_bin() {
  local home=${XDG_CACHE_HOME:-$HOME/.cache}/hearth/maestro-$maestro_version
  if [ ! -x "$home/bin/maestro" ]; then
    mkdir -p "$home"
    curl -fsSL -o "$home.zip" "https://github.com/mobile-dev-inc/Maestro/releases/download/cli-$maestro_version/maestro.zip"
    unzip -q -o "$home.zip" -d "$home.tmp" && rm -f "$home.zip"
    rm -rf "$home" && mv "$home.tmp/maestro" "$home" && rm -rf "$home.tmp"
  fi
  echo "$home/bin/maestro"
}

# walk_hash: what the walk's APKs are built from (the apps, the core, the
# engine's pin), so APKs kept from an earlier run (HN_WALK_APKS) are used
# only for the same sources.
walk_hash() {
  find android core -type f -not -path '*/build/*' -not -path 'core/target/*' -not -path '*/.gradle/*' -print0 |
    sort -z | xargs -0 sha256sum | sha256sum | cut -d' ' -f1
}

# walk_apks: both apps as a release ships them (R8, no test seams, the
# speed lane's switch off), for the emulator's x86_64 and signed with a
# key made for the run (the release key never leaves Hearth's server).
# The Server screen is typed like on any fresh install. Kept in
# HN_WALK_APKS (default .work/walk-apks) with the hash of their sources:
# a run that changes only the flows builds nothing.
walk_apks() {
  local keep=${HN_WALK_APKS:-$root/.work/walk-apks} hash
  hash=$(walk_hash)
  if [ -f "$keep/hash.txt" ] && [ "$(cat "$keep/hash.txt")" = "$hash" ] && [ -f "$keep/app.apk" ] && [ -f "$keep/talk.apk" ]; then
    echo "walk: APKs of $hash kept from an earlier run"
    return 0
  fi
  step "walk: release APKs for the emulator"
  gradle_release x86_64 :app:assembleRelease :talk:assembleRelease
  rm -rf "$keep" && mkdir -p "$keep"
  keytool -genkeypair -keystore "$keep/run.jks" -storepass live-walk -keypass live-walk -alias run \
    -keyalg RSA -keysize 2048 -validity 30 -dname CN=live-walk >/dev/null 2>&1
  local m
  for m in app talk; do
    zipalign -f 4 "android/$m/build/outputs/apk/release/$m-release-unsigned.apk" "$keep/$m.apk"
    apksigner sign --ks "$keep/run.jks" --ks-pass pass:live-walk --ks-key-alias run --key-pass pass:live-walk "$keep/$m.apk"
  done
  rm -f "$keep/run.jks" "$keep"/*.idsig
  echo "$hash" > "$keep/hash.txt"
  ls -l "$keep"
}

# walk_restart: the walk's emulator started again on the device it had
# (boot would make the device anew, without the apps and their sign-ins).
walk_restart() {
  adb kill-server >/dev/null 2>&1 || true
  adb start-server >/dev/null
  emulator -avd walk -no-window -no-audio -no-boot-anim -no-snapshot -gpu "${HN_GPU:-swiftshader_indirect}" \
    -accel on -cores 4 > "$out/emulator-walk-again.log" 2>&1 &
  emu_pid=$!
  timeout 120 adb wait-for-device
  local t=0
  until [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; do
    sleep 3; t=$((t + 3))
    [ $t -lt 400 ] || { echo "walk: the emulator did not start again" >&2; return 1; }
  done
  prepare
  echo "walk: the emulator is up again after ${t}s"
}

# walk_flow APP NAME FILE [MODE]: one flow, with the run's values (seed.py's
# file) as its environment. Its screenshots go to walk/shots/<app>-<NAME>/,
# Maestro's own record (the commands as run, its log) to walk/debug/<app>-<NAME>;
# a flow that fails leaves the screen and what the screen holds
# (walk/failed/<app>-<NAME>.png and .json) and the device's log.
walk_flow() {
  local app=$1 name=$2 file=$3 mode=${4:-light} again=${5:-}
  local dir=$out/walk maestro; maestro=$(maestro_bin)
  local env=() line
  while IFS= read -r line; do env+=(-e "$line"); done < "$dir/walk.env"
  env+=(-e "MODE=$mode")
  mkdir -p "$dir/shots/$app-$name" "$dir/debug" "$dir/failed"
  adb logcat -c 2>/dev/null || true
  # Screenshots are written where Maestro runs; the flow is named by its
  # full path. Maestro's log holds what the flows type, the temporary
  # accounts' passwords among it: those accounts end with the walk.
  local rc=0
  (cd "$dir/shots/$app-$name" && MAESTRO_CLI_NO_ANALYTICS=1 MAESTRO_CLI_ANALYSIS_NOTIFICATION_DISABLED=true \
    "$maestro" test "${env[@]}" --debug-output "$dir/debug/$app-$name" --flatten-debug-output \
    --format junit --output "$dir/debug/$app-$name.xml" "$root/$file") > "$dir/debug/$app-$name.txt" 2>&1 || rc=$?
  tail -n 60 "$dir/debug/$app-$name.txt" | grep -v '^\s*$' | tail -n 25
  # The emulator itself can die under a flow (seen twice with an Office
  # document open: a segmentation fault of the emulator on the worker, not
  # of the app). It is started again with what it held (the apps, their
  # sign-ins) and the flow is run once more; a second death is a failure.
  if ! kill -0 "$emu_pid" 2>/dev/null; then
    echo "walk: the emulator died during $app $name" >&2
    walk_restart
    if [ -z "$again" ]; then
      rm -rf "$dir/debug/$app-$name" "$dir/debug/$app-$name.txt" "$dir/debug/$app-$name.xml"
      walk_flow "$app" "$name" "$file" "$mode" again
      return 0
    fi
  fi
  # Maestro's own server on the device can die (DeviceServerDiedException,
  # seen once before a flow's first step): a fault of the tool, not of the
  # app. The flow is run once more; a second death is a failure.
  if [ $rc != 0 ] && [ -z "$again" ] && grep -q DeviceServerDiedException "$dir/debug/$app-$name/maestro.log" 2>/dev/null; then
    echo "walk: Maestro's device server died during $app $name; once more" >&2
    rm -rf "$dir/debug/$app-$name" "$dir/debug/$app-$name.txt" "$dir/debug/$app-$name.xml"
    walk_flow "$app" "$name" "$file" "$mode" again
    return 0
  fi
  # The flow's own pictures (Maestro keeps them in its record), in step order.
  find "$dir/debug/$app-$name" -path '*takeScreenshot*' -name '*.png' -exec cp {} "$dir/shots/$app-$name/" \; 2>/dev/null || true
  # What the screen held when the flow ended, passed or not.
  "$maestro" hierarchy > "$dir/debug/$app-$name-end.json" 2>/dev/null || true
  if [ $rc != 0 ]; then
    failed+=("walk-$app-$name")
    echo "walk: $app $name failed" >&2
    adb exec-out screencap -p > "$dir/failed/$app-$name.png" 2>/dev/null || true
    cp "$dir/debug/$app-$name-end.json" "$dir/failed/$app-$name.json" 2>/dev/null || true
    adb logcat -d > "$dir/failed/$app-$name-logcat.txt" 2>/dev/null || true
  fi
  return 0
}

# walk: the installed release builds of Hearth and Hearth Talk used as a
# person uses them, against a real Hearth (HN_LIVE_ORIGIN) with two
# temporary accounts (HN_LIVE_USER, HN_LIVE_PASSWORD: the one the apps
# sign in as; HN_LIVE_USER_B, HN_LIVE_PASSWORD_B: the other person), by
# Maestro's flows in flows/maestro/live (docs/development.md, "The live walk" says what they
# cover). Every step is checked on the screen and on Hearth itself
# (flows/maestro/live/api.js). On a phone: every numbered flow of an app
# in light, in order; then its tour (every screen, nothing changed) in
# light, dark and at the largest text; then its sign-out.
#   HN_WALK_APPS   "hearth talk" (default) or one of them
#   HN_WALK_FLOWS  only the numbered flows whose names match this
#                  extended regular expression (sign-in always runs)
#   HN_WALK_MODES  the tour's modes (default "light dark large"; "none"
#                  skips the tours)
# Output: walk/shots/<app>-<flow>/*.png, walk/debug/, walk/failed/,
# walk/results.txt (one line per flow).
walk() {
  : "${HN_LIVE_ORIGIN:?}" "${HN_LIVE_USER:?}" "${HN_LIVE_PASSWORD:?}" "${HN_LIVE_USER_B:?}" "${HN_LIVE_PASSWORD_B:?}"
  local dir=$out/walk keep=${HN_WALK_APKS:-$root/.work/walk-apks}
  rm -rf "$dir" && mkdir -p "$dir"
  walk_apks
  maestro_bin >/dev/null
  step "walk: the accounts made ready"
  # Whatever an earlier walk left goes first: each walk starts the same.
  python3 flows/maestro/live/seed.py sweep
  python3 flows/maestro/live/seed.py seed "$dir/walk.env"
  adb start-server >/dev/null
  boot walk pixel_7
  mode light
  # Files for the system's picker (Upload files, Upload photos).
  printf 'Uploaded from the phone by the walk.\n' > "$dir/Phone note.txt"
  python3 -B -c 'import sys; sys.path.insert(0, "flows/maestro/live"); import os; os.environ.setdefault("HN_LIVE_ORIGIN", "x"); import seed; open(sys.argv[1], "wb").write(seed.png(640, 480))' "$dir/Phone picture.png"
  adb push "$dir/Phone note.txt" "/sdcard/Download/Phone note.txt" >/dev/null
  adb push "$dir/Phone picture.png" "/sdcard/Pictures/Phone picture.png" >/dev/null
  adb shell am broadcast -a android.intent.action.MEDIA_SCANNER_SCAN_FILE -d "file:///sdcard/Pictures/Phone picture.png" >/dev/null 2>&1 || true
  rm -f "$dir/Phone note.txt" "$dir/Phone picture.png"
  local app flows f name m
  for app in ${HN_WALK_APPS:-hearth talk}; do
    flows=flows/maestro/live/$app/android
    [ -d "$flows" ] || { echo "walk: no flows for $app on Android ($flows)" >&2; failed+=("walk-$app"); continue; }
    case $app in
      hearth) adb install -r "$keep/app.apk" >/dev/null ;;
      talk) adb install -r "$keep/talk.apk" >/dev/null ;;
    esac
    for f in "$flows"/[0-9]*.yaml; do
      name=$(basename "$f" .yaml)
      case "$name" in
        00-*) ;;
        *) [ -z "${HN_WALK_FLOWS:-}" ] || echo "$name" | grep -Eq "$HN_WALK_FLOWS" || continue ;;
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
  halt
  # The run's values held both accounts' sessions and passwords.
  rm -f "$dir/walk.env"
  local n
  for n in "$dir"/debug/*.xml; do
    [ -f "$n" ] || continue
    name=$(basename "$n" .xml)
    case " ${failed[*]} " in *" walk-$name "*) echo "FAILED $name" ;; *) echo "passed $name" ;; esac
  done | tee "$dir/results.txt"
  if [ ${#failed[@]} -gt 0 ]; then echo "failed: ${failed[*]}" >&2; return 1; fi
}

case "${1:-all}" in
  build) build ;;
  test) unit ;;
  emulator) emulator_ ;;
  attached) attached ;;
  maestro) maestro_flows ;;
  live) live ;;
  store) store ;;
  walk) walk ;;
  release) release ;;
  play) play ;;
  # Hearth's Readium, or the mended LiveKit, in the local Maven repository
  # alone, for a build that does not go through this lane (the release
  # workflow's fastlane).
  readium) readium_fork ;;
  livekit) livekit_fork ;;
  play-start) play_start ;;
  all) build; unit; emulator_; release ;;
  # The build and the long chat's scrolling alone (HN_ONLY=talk-scroll).
  talk-scroll) build; HN_ONLY=talk-scroll emulator_ ;;
  *) echo "usage: ci/lanes/android.sh [build|test|emulator|attached|release|play|play-start|live|store|walk|readium|livekit|talk-scroll|all]" >&2; exit 2 ;;
esac
