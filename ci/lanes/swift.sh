#!/bin/bash
# image: swift
#
# ci/lanes/swift.sh - the Apple app's logic (apple/HearthKit) built and
# tested on Linux against the core's Linux library: no Mac needed for
# most Swift changes (plan 7.1). Steps:
#   1. the core's .so and the stand-in Hearth, Hearth Desktop's .so and
#      the stand-in sync service (debug, quick to build);
#   2. the Swift bindings from those libraries (UniFFI library mode),
#      written into the package as its HearthCore and HearthDesktop
#      targets, with the C headers and module maps as the HearthCoreFFI
#      and HearthDesktopFFI system libraries;
#   3. the stand-in started on a free port, and `swift test`, whose
#      stand-in tests use it (HN_STANDIN_ORIGIN) and the stand-in sync
#      service (HN_SYNC_STANDIN).
# Run with `testrun native <checkout> swift`, on GitHub by
# .github/workflows/apple.yml (job linux), or anywhere the swift image runs.
# Writes to $HN_OUT (default .work/out): swift-test.txt.
# HN_SWIFT_TESTS=<filter> HN_SWIFT_REPEAT=N runs only those tests, N times.
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
out=${HN_OUT:-$root/.work/out}
mkdir -p "$out" "$root/.work/tmp"
export TMPDIR=$root/.work/tmp
jobs=${HN_JOBS:-$(nproc)}
# The Linux toolchain alone: the toolchain file's Apple and Android
# targets are not needed here.
export RUSTUP_TOOLCHAIN=1.100.0
target=${CARGO_TARGET_DIR:-$root/core/target}
export CARGO_TARGET_DIR=$target
step() { echo "== $* ($(date +%H:%M:%S))"; }

# The core's own crates as changed now, as core.sh and android.sh do: the
# build machine's cargo target is shared by every checkout that runs
# there and a copy keeps its files' times, so a crate built later from
# another branch would pass for up to date.
find core/crates core/api -type f -exec touch {} +

step core and stand-in
(cd core && cargo build -p hearth-core-ffi -p hearth-core-standin -p hearth-core-desktop-ffi \
  -p hearth-core-desktop-standin --locked -j "$jobs")

step bindings
kit=$root/apple/HearthKit
gen=$root/.work/swift-bindings
rm -rf "$gen" && mkdir -p "$gen"
(cd core && cargo run -q -p hearth-core-ffi --features bindgen --bin uniffi-bindgen --locked -j "$jobs" -- \
  generate --library "$target/debug/libhearth_core.so" --language swift --out-dir "$gen")
mkdir -p "$kit/Sources/HearthCore" "$kit/Sources/HearthCoreFFI"
cp "$gen/HearthCore.swift" "$kit/Sources/HearthCore/"
# The bindings come back with the results too, so an agent on a machine
# without cargo reads the interface it writes Swift against.
mkdir -p "$out/bindings" && cp "$gen/HearthCore.swift" "$out/bindings/"
cp "$gen/HearthCoreFFI.h" "$kit/Sources/HearthCoreFFI/"
# UniFFI's module map names Apple's modules (Darwin); Linux's links the .so.
cat > "$kit/Sources/HearthCoreFFI/module.modulemap" <<'MAP'
module HearthCoreFFI {
    header "HearthCoreFFI.h"
    link "hearth_core"
    export *
}
MAP

# Hearth Desktop's bindings: one Swift module from two files, each over a
# C module of its own (the one module map declares both).
desk=$root/.work/swift-desktop-bindings
rm -rf "$desk" && mkdir -p "$desk"
(cd core && cargo run -q -p hearth-core-desktop-ffi --features bindgen --bin uniffi-bindgen-desktop --locked -j "$jobs" -- \
  generate --library "$target/debug/libhearth_desktop.so" --language swift --out-dir "$desk")
mkdir -p "$kit/Sources/HearthDesktop" "$kit/Sources/HearthDesktopFFI"
cp "$desk/HearthDesktop.swift" "$desk/HearthDesktopTypes.swift" "$kit/Sources/HearthDesktop/"
cp "$desk/HearthDesktopFFI.h" "$desk/HearthDesktopTypesFFI.h" "$kit/Sources/HearthDesktopFFI/"
cat > "$kit/Sources/HearthDesktopFFI/module.modulemap" <<'MAP'
module HearthDesktopFFI {
    header "HearthDesktopFFI.h"
    link "hearth_desktop"
    export *
}
module HearthDesktopTypesFFI {
    header "HearthDesktopTypesFFI.h"
    export *
}
MAP

step stand-in
port=$((20000 + RANDOM % 20000))
"$target/debug/hearth-standin" --listen "127.0.0.1:$port" &
standin=$!
trap 'kill $standin 2>/dev/null || true' EXIT
for _ in $(seq 1 50); do
  curl -fsS "http://127.0.0.1:$port/api/v1/sync/hello" >/dev/null 2>&1 && break
  sleep 0.1
done

step swift test
cd "$kit"
export HN_STANDIN_ORIGIN="http://127.0.0.1:$port"
export HN_SYNC_STANDIN="$target/debug/hearth-sync-standin"
# The core here is a debug build: the speed budgets print their times
# and are held on the macOS lane, whose core is the release build.
export HN_CORE_DEBUG=1
export LD_LIBRARY_PATH="$target/debug${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
swift --version
# HN_SWIFT_TESTS: only the tests its --filter names, HN_SWIFT_REPEAT times
# (default 1): a flaky test's proof; the count passed goes to
# swift-repeat.txt.
if [ -n "${HN_SWIFT_TESTS:-}" ]; then
  n=${HN_SWIFT_REPEAT:-1} passed=0 rc=0
  for i in $(seq 1 "$n"); do
    # A hang ends the run, not the slot: the first run builds too (20
    # minutes), each after it 5. Lines unbuffered, so a run cut off names
    # the test it was in.
    limit=300; [ "$i" = 1 ] && limit=1200
    if timeout -k 20 "$limit" stdbuf -oL -eL swift test -Xlinker -L"$target/debug" --filter "$HN_SWIFT_TESTS" \
      >"$out/swift-test-$i.txt" 2>&1; then
      passed=$((passed + 1))
    else
      rc=1
      tail -30 "$out/swift-test-$i.txt"
    fi
    echo "== $HN_SWIFT_TESTS: run $i of $n, $passed passed"
  done
  echo "$HN_SWIFT_TESTS: $passed of $n runs passed" | tee "$out/swift-repeat.txt"
  exit $rc
fi
swift test -Xlinker -L"$target/debug" 2>&1 | tee "$out/swift-test.txt"
