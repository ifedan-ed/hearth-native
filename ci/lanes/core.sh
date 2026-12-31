#!/bin/bash
# image: native
#
# ci/lanes/core.sh [quick] - the core's checks on Linux: formatting,
# clippy with warnings as errors, the tests, and (unless "quick") the PDF
# edits against the server's (pdf-parity), the PDF speed budgets, the
# size budget of the Android library and the bindings for Swift, Kotlin.
# The PDF engine must be at .engine/pdfcraft first (ci/pdf-engine.sh
# unpack; on GitHub .github/actions/pdf-engine).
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
[ -d ../.engine/pdfcraft/crates ] || { echo "no PDF engine at .engine/pdfcraft: run ci/pdf-engine.sh unpack" >&2; exit 1; }
# HN_FMT=write: format the core and hand the Rust sources formatting
# changed back in $HN_OUT/fmt.tar (unpack it over core/ on a machine with
# no cargo; fmt.list names them), then go on with the checks. Only those:
# unpacked over a checkout edited meanwhile, an unchanged file must not
# take back the edits.
if [ "${HN_FMT:-}" = write ]; then
  step formatting written
  sums() { find crates -name '*.rs' -exec md5sum {} + | sort -k2; }
  before=$(sums)
  cargo fmt --all
  diff <(echo "$before") <(sums) | sed -n 's/^> [0-9a-f]*  //p' > "$out/fmt.list" || true
  tar -cf "$out/fmt.tar" -T "$out/fmt.list"
fi
step formatting
cargo fmt --all --check
step clippy
cargo clippy --workspace --all-targets --locked -j "$jobs" -- -D warnings
# The FFI with the speed lane's test switch too (the Android lane builds it).
cargo clippy -p hearth-core-ffi --all-targets --features speed-lane --locked -j "$jobs" -- -D warnings
step tests
# All of them: a speed check missed on a busy machine hides no other test.
cargo test --workspace --no-fail-fast --locked -j "$jobs"
# HN_MEASURE_BIN=1: the transfers crate's tests built for release and
# handed back as $HN_OUT/transfer-measure, to run the rig measurement
# (measure_against_a_real_hearth, docs/development.md, "Transfer speed, measured")
# where the rig is, with no Rust there.
if [ "${HN_MEASURE_BIN:-}" = 1 ]; then
  step measurement binary
  bin=$(cargo test -p hearth-core-transfers --release --locked -j "$jobs" --no-run --message-format=json |
    sed -n 's/.*"executable":"\([^"]*\/hearth_core_transfers-[^"]*\)".*/\1/p' | tail -1)
  [ -n "$bin" ] || { echo "no test binary of hearth-core-transfers" >&2; exit 1; }
  cp "$bin" "$out/transfer-measure"
fi
[ "${1:-}" = quick ] && exit 0

# The engine's lock file is not in GitHub's copy of the engine (its
# pdf-engine tag): the versions are checked where the engine's own
# checkout is (the test machine, this server).
step pdf engine versions
if [ -f ../.engine/pdfcraft/Cargo.lock ]; then ../ci/pdf-engine.sh check
else echo "the engine's lock file is not here; checked on the test machine"; fi
step pdf parity
cargo test --manifest-path pdf-parity/Cargo.toml --locked -j "$jobs"
step pdf budgets
cargo test --profile budget -p hearth-core-pdf --features corpus --test budgets --locked -j "$jobs" -- --nocapture --test-threads 1 |
  tee "$out/pdf-budgets.txt"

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
