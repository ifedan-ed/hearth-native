#!/bin/bash
# image: native
#
# ci/lanes/core.sh [quick] - the core's checks on Linux: formatting,
# clippy with warnings as errors, the tests, and (unless "quick") the
# size budget of the Android library and the bindings for Swift, Kotlin.
# Run on the test machine with `testrun native <checkout> core`, on GitHub by
# .github/workflows/core.yml, or anywhere the native image runs.
#
# Writes to $HN_OUT (default .work/out): size.txt and the bindings.
set -euo pipefail
cd "$(dirname "$0")/../.."
out=${HN_OUT:-$PWD/.work/out}
mkdir -p "$out"
jobs=${HN_JOBS:-$(nproc)}
cd core
step() { echo "== $* ($(date +%H:%M:%S))"; }

# The core as changed now, as android.sh does: the build machine's cargo
# target is shared by every checkout that runs there and a copy keeps its
# files' times, so another branch's later build (its generated API, its
# crates) would pass for up to date.
find crates api -type f -exec touch {} +

# HN_LOCK=1: bring Cargo.lock up to date with the manifests first and
# hand it back in $HN_OUT (for a machine that cannot run cargo itself).
if [ "${HN_LOCK:-}" = 1 ]; then
  step lock file
  cargo update -w
  cp Cargo.lock "$out/Cargo.lock"
fi
step formatting
cargo fmt --all --check
step clippy
cargo clippy --workspace --all-targets --locked -j "$jobs" -- -D warnings
step tests
cargo test --workspace --locked -j "$jobs"
[ "${1:-}" = quick ] && exit 0

step bindings
cargo build -p hearth-core-ffi --locked -j "$jobs"
target=${CARGO_TARGET_DIR:-target}
lib="$target/debug/libhearth_core.so"
rm -rf "$out/bindings" && mkdir -p "$out/bindings"
for lang in swift kotlin; do
  cargo run -q -p hearth-core-ffi --features bindgen --bin uniffi-bindgen --locked -- \
    generate --library "$lib" --language "$lang" --out-dir "$out/bindings/$lang"
done
ls -R "$out/bindings" | head -20

# The size budget (plan 2.4: 15 to 25 MB per architecture with every
# part; with only N0's parts, far less). Measured on the Android arm64
# release library, stripped, with LTO.
step size budget
cargo ndk -t arm64-v8a --platform 29 build -p hearth-core-ffi --release --locked -j "$jobs" >/dev/null
so="$target/aarch64-linux-android/release/libhearth_core.so"
bytes=$(stat -c %s "$so")
echo "android arm64 libhearth_core.so: $bytes bytes" | tee "$out/size.txt"
limit=$((25 * 1024 * 1024))
[ "$bytes" -le "$limit" ] || { echo "over the 25 MB budget" >&2; exit 1; }
