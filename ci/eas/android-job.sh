#!/bin/bash
# ci/eas/android-job.sh STEP - what an EAS Linux worker runs for one
# Android job (ci/eas/android-quick.yml and android-ui.yml, custom jobs
# of EAS Workflows, call the steps in this order; ci/eas-run.sh starts
# the run). The Apple jobs' ci/eas/job.sh in shape; the work itself is
# ci/lanes/android.sh, the lane the test machine and GitHub run, so a result here
# means what it means there.
#
#   setup  the tools the native image has (ci/images/native.Dockerfile),
#          at the same pins: JDK 21, Gradle 8.14.3, the Android SDK
#          (platform 36, build-tools 36.0.0, NDK r28c; for android-ui the
#          emulator and the API 35 x86_64 system image), Rust from
#          core/rust-toolchain.toml and cargo-ndk 3.5.4. Cargo's home and
#          Gradle's home are under .work/, where the workflow's cache
#          steps keep them between runs (cargo's target beside them is
#          not kept: too big for EAS's cache).
#   run    the job named by HN_EAS_JOB (the workflow file sets it):
#            android-quick  the lane's build (debug, benchmark and test
#                           APKs of both apps, lint) and its JVM tests
#            android-ui     the lane's emulator step on this worker's
#                           KVM: a phone (HN_DEVICE, default phone; tablet
#                           the other) booted as the lane boots its own,
#                           then `android.sh attached` (light, dark and
#                           large, Talk, the speed budgets, links, the
#                           system apps; HN_ONLY=talk and HN_CLASS as on
#                           the test machine). HN_ONLY=dav, notes or
#                           transfer-budgets run the lane's own
#                           `emulator` step, which boots its devices;
#                           HN_ONLY=speed its `live` step (a 200 MB
#                           upload and download against a real Hearth
#                           over the internet, HN_LIVE_* from the run's
#                           inputs).
#            android-walk   the lane's walk step: the release builds of
#                           both apps on a phone, used by Maestro's
#                           flows (flows/maestro/live) against a real
#                           Hearth with two temporary accounts (HN_LIVE_*
#                           from the run's inputs; HN_WALK_APPS,
#                           HN_WALK_FLOWS and HN_WALK_MODES as the lane
#                           reads them). The APKs are kept between runs
#                           (.work/walk-apks, the workflow's cache), so a
#                           run that changes only the flows builds nothing
#   pack   .work/eas-out.tgz for the artifact step: the lane's output
#          (.work/out: shots, instrument and logcat files, budgets, unit
#          results, lint, the emulator's log) with Gradle's reports in
#          out/reports/<module>; no APKs (run
#          even after a failed job, so a failure still brings its
#          pictures)
#
# The job's own exit status is kept in .work/eas-status and returned by
# "pack", after the pack is written, as job.sh does.
set -uo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
step=${1:?usage: ci/eas/android-job.sh setup|run|pack}
mkdir -p .work

# Pins: the native image's (ci/images/native.Dockerfile). Raised with it.
cmdline_tools=13114758
gradle_version=8.14.3
cargo_ndk=3.5.4
sdk_packages=("platform-tools" "platforms;android-36" "build-tools;36.0.0" "ndk;28.2.13676358")
emulator_packages=("emulator" "system-images;android-35;google_apis;x86_64")

# Where everything lives; every step sets the same (each workflow step is
# a shell of its own).
export ANDROID_HOME=$HOME/android-sdk ANDROID_SDK_ROOT=$HOME/android-sdk
export ANDROID_NDK_HOME=$ANDROID_HOME/ndk/28.2.13676358
export JAVA_HOME=$HOME/jdk-21
export CARGO_HOME=$root/.work/core-cache/cargo CARGO_TARGET_DIR=$root/.work/core-cache/target
export RUSTUP_HOME=$HOME/.rustup
export GRADLE_USER_HOME=$root/.work/gradle-home
export HN_OUT=$root/.work/out
export CARGO_TERM_COLOR=never CARGO_INCREMENTAL=0 GRADLE_OPTS=-Dorg.gradle.daemon=false
export PATH=$JAVA_HOME/bin:$HOME/gradle-$gradle_version/bin:$CARGO_HOME/bin:$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$ANDROID_HOME/build-tools/36.0.0:$PATH

setup() {
  set -e
  local job=${HN_EAS_JOB:?HN_EAS_JOB is not set (the workflow file sets it)}
  echo "job $job, commit $(cat ci/eas/commit.txt)"
  grep PRETTY_NAME /etc/os-release
  echo "$(nproc) cores, $(free -g | awk '/^Mem:/ { print $2 }') GiB, disk: $(df -h --output=avail . | tail -1)"
  if [ "$job" = android-ui ] || [ "$job" = android-walk ]; then
    # The emulator needs KVM: the worker must be a nested-virtualization one.
    [ -e /dev/kvm ] || { echo "no /dev/kvm on this worker (android-ui.yml's runs_on)" >&2; exit 1; }
    [ -w /dev/kvm ] || sudo chmod 666 /dev/kvm
  fi

  # JDK 21 (the image's own is 17): Temurin, the build GitHub's runners use.
  mkdir -p "$JAVA_HOME"
  curl -fsSL "https://api.adoptium.net/v3/binary/latest/21/ga/linux/x64/jdk/hotspot/normal/eclipse" |
    tar -xz -C "$JAVA_HOME" --strip-components=1
  java -version

  curl -fsSL -o "$HOME/gradle.zip" "https://services.gradle.org/distributions/gradle-$gradle_version-bin.zip"
  unzip -q "$HOME/gradle.zip" -d "$HOME" && rm "$HOME/gradle.zip"

  # The SDK of our own at the image's pins, not the worker image's.
  mkdir -p "$ANDROID_HOME/cmdline-tools"
  curl -fsSL -o "$HOME/tools.zip" "https://dl.google.com/android/repository/commandlinetools-linux-${cmdline_tools}_latest.zip"
  unzip -q "$HOME/tools.zip" -d "$ANDROID_HOME/cmdline-tools" && mv "$ANDROID_HOME/cmdline-tools/cmdline-tools" "$ANDROID_HOME/cmdline-tools/latest"
  rm "$HOME/tools.zip"
  yes | sdkmanager --licenses >/dev/null || true
  local packages=("${sdk_packages[@]}")
  if [ "$job" = android-ui ] || [ "$job" = android-walk ]; then packages+=("${emulator_packages[@]}"); fi
  sdkmanager --install "${packages[@]}" >/dev/null

  # Rust as core/rust-toolchain.toml pins it; cargo-ndk from the cache
  # when it is there.
  # The pinned version is also rustup's default: cargo run outside core/
  # (cargo install below) needs one.
  local rust_want
  rust_want=$(sed -n 's/^channel = "\(.*\)"/\1/p' core/rust-toolchain.toml)
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain "$rust_want" --no-modify-path
  (cd core && rustup toolchain install)
  command -v cargo-ndk || cargo install cargo-ndk --version "$cargo_ndk" --locked
  df -h --output=avail . | tail -1
}

# boot DEVICE: an AVD of avdmanager's DEVICE, made and booted as the lane's
# boot() does (same image, memory, disk and emulator flags), left running
# for `android.sh attached`, which prepares it.
boot() {
  local device=$1
  export ANDROID_AVD_HOME=$HOME/.android/avd
  mkdir -p "$ANDROID_AVD_HOME" "$HN_OUT"
  echo no | avdmanager create avd -f -n eas -k "system-images;android-35;google_apis;x86_64" -d "$device" >/dev/null
  printf 'hw.ramSize=3072\nhw.keyboard=yes\ndisk.dataPartition.size=4G\n' >> "$ANDROID_AVD_HOME/eas.avd/config.ini"
  emulator -avd eas -no-window -no-audio -no-boot-anim -no-snapshot -gpu swiftshader_indirect \
    -accel on -cores 4 -camera-back none > "$HN_OUT/emulator-eas.log" 2>&1 &
  emu_pid=$!
  timeout 180 adb wait-for-device
  local t=0
  until [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; do
    sleep 3; t=$((t + 3))
    [ $t -lt 600 ] || { echo "the emulator did not boot" >&2; tail -30 "$HN_OUT/emulator-eas.log" >&2; return 1; }
  done
  echo "booted in ${t}s: $(adb shell wm size | tr -d '\r')"
}

quick() {
  set -e
  # The lane's build writes every lint report before it fails; the JVM
  # tests run after a failed build only when the APKs were made.
  ci/retry-net.sh ci/lanes/android.sh build
  ci/lanes/android.sh test
}

ui() {
  case "${HN_ONLY:-}" in
    dav | notes | transfer-budgets)
      ci/retry-net.sh ci/lanes/android.sh build || return 1
      ci/lanes/android.sh emulator
      return
      ;;
    speed)
      ci/retry-net.sh ci/lanes/android.sh build || return 1
      ci/lanes/android.sh live
      return
      ;;
  esac
  local device=${HN_DEVICE:-phone} profile
  case "$device" in
    phone) profile=pixel_7 ;;
    tablet) profile=pixel_tablet ;;
    *) echo "HN_DEVICE is phone or tablet, not $device" >&2; return 2 ;;
  esac
  export HN_DEVICE=$device
  # The build first (it downloads; retried on the network), then the
  # device: the lane's attached step builds again, finding it done.
  ci/retry-net.sh ci/lanes/android.sh build || return 1
  adb start-server >/dev/null
  boot "$profile" || return 1
  local rc=0
  ci/lanes/android.sh attached || rc=$?
  # The screen as the run left it, beside the flows' own pictures.
  mkdir -p "$HN_OUT/shots"
  adb exec-out screencap -p > "$HN_OUT/shots/$device-eas-end.png" 2>/dev/null || true
  adb logcat -d > "$HN_OUT/logcat-end.txt" 2>/dev/null || true
  adb emu kill >/dev/null 2>&1 || true
  wait "$emu_pid" 2>/dev/null || true
  return $rc
}

run() {
  local job=${HN_EAS_JOB:?HN_EAS_JOB is not set (the workflow file sets it)}
  echo "job $job, commit $(cat ci/eas/commit.txt), HN_ONLY=${HN_ONLY:-} HN_CLASS=${HN_CLASS:-} HN_DEVICE=${HN_DEVICE:-}"
  local started=$SECONDS rc
  case "$job" in
    android-quick) (quick) ;;
    android-ui) (ui) ;;
    android-walk) (ci/lanes/android.sh walk) ;;
    *) echo "unknown job $job" >&2; (exit 2) ;;
  esac
  rc=$?
  echo "$rc" > .work/eas-status
  echo "job $job ended with status $rc after $((SECONDS - started)) s"
  df -h --output=avail . | tail -1
  du -sh .work/core-cache .work/gradle-home 2>/dev/null || true
}

pack() {
  # Gradle's reports (lint, the JVM tests' pages) beside the lane's own.
  local m
  for m in app talk shared; do
    [ -d "android/$m/build/reports" ] || continue
    mkdir -p "$HN_OUT/reports/$m" && cp -r "android/$m/build/reports/." "$HN_OUT/reports/$m/"
  done
  local paths=() p
  for p in .work/out .work/eas-status; do
    [ -e "$p" ] && paths+=("$p")
  done
  [ ${#paths[@]} -gt 0 ] || { echo "the job left nothing (its setup failed)" >&2; exit 1; }
  tar -czf .work/eas-out.tgz --exclude='*.apk' "${paths[@]}"
  ls -l .work/eas-out.tgz
  [ -f .work/eas-status ] || { echo "the job never ran" >&2; exit 1; }
  exit "$(cat .work/eas-status)"
}

case "$step" in
  setup | run | pack) "$step" ;;
  *) echo "unknown step $step" >&2; exit 2 ;;
esac
