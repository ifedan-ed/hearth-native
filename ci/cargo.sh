#!/bin/bash
# ci/cargo.sh ARGS... - cargo for the core (core/), in the pinned Rust
# container, capped, with core dumps off, on a test machine or a CI
# runner; the lanes (ci/lanes/, through x86run native) and GitHub run the
# full work.
#
#   - waits for room through /usr/local/bin/loadwait (NO_LOADWAIT=1 skips:
#     on a CI runner the runner is the limit);
#   - caps CPUs (HN_CPUS, default 4), memory (HN_MEM, default 8g) and
#     cargo's jobs (HN_JOBS, default 4): the server is shared;
#   - the registry and the target folder are named volumes
#     (hearth-native-cargo, and hearth-native-target or HN_TARGET for a
#     second checkout), so nothing is written into the checkout as root.
#
#   - HEARTH_WRITE_CORE_YJS=1 is passed in: the Notes core's test then
#     writes its own co-editing states for tools/notes/fixtures.sh --check.
#
#   ci/cargo.sh test --workspace --locked
set -euo pipefail
# Never on the live server (2026-12-05: all build and test work on the
# rented test machines): the server that holds the test runners' settings
# is that one. There, use `x86run native <checkout> core quick` (or the
# lane that does the work); on a test machine or a CI runner this runs.
if [ -e /usr/local/lib/testrun/settings.x86 ]; then
  echo "ci/cargo.sh: not on the live server; run it on a test machine: x86run native <checkout> core quick (AGENTS.md)" >&2
  exit 3
fi
root="$(cd "$(dirname "$0")/.." && pwd)"
image="${HN_IMAGE:-rust:1.100.0-trixie}"
run=(docker run --rm --init
  --name "hearth-native-cargo-$$"
  --memory "${HN_MEM:-8g}" --memory-swap "${HN_MEM:-8g}"
  --cpus "${HN_CPUS:-4}"
  --ulimit core=0
  -e CARGO_BUILD_JOBS="${HN_JOBS:-4}"
  -e CARGO_TARGET_DIR=/target
  -e CARGO_INCREMENTAL=0
  -e TMPDIR=/target/tmp
  -e RUSTUP_TOOLCHAIN=1.100.0
  -e HEARTH_WRITE_CORE_YJS
  # The Talk cross test writes its own vectors when asked (tools/crypt).
  -e HN_WRITE_VECTORS
  # The ignored live speed test (standin/tests/live_speed.rs).
  -e HN_LIVE_ORIGIN
  -e HN_LIVE_USER
  -e HN_LIVE_PASSWORD
  -v hearth-native-cargo:/usr/local/cargo/registry
  -v "${HN_TARGET:-hearth-native-target}:/target"
  -v "$root:/src"
  -w /src/core)
run+=("$image" bash -c 'ulimit -c 0 && mkdir -p /target/tmp && rustup component add rustfmt clippy >/dev/null 2>&1; exec cargo "$@"' cargo "$@")
if [ "${NO_LOADWAIT:-}" = 1 ]; then exec "${run[@]}"; fi
exec /usr/local/bin/loadwait "${run[@]}"
