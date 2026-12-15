#!/bin/bash
# image: desktop-linux
#
# ci/lanes/desktop-e2e-build.sh - builds what the desktop end-to-end run
# (ci/desktop-e2e/run.sh) runs on a machine with Docker, since a lane's
# container has none: the live test of hearth-core-desktop
# (core/crates/desktop/tests/live.rs), and the Linux app with its test
# seams (its screens drawn against the real service after the run).
# Run with `testrun native <checkout> desktop-e2e-build`; the PDF engine
# must be at .engine/pdfcraft (the core's workspace names it).
#
# Writes to $HN_OUT (default .work/out): e2e/live (the test program) and
# e2e/hearth-desktop.
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
out=${HN_OUT:-$PWD/.work/out}
mkdir -p "$out/e2e"
jobs=${HN_JOBS:-$(nproc)}
target=${CARGO_TARGET_DIR:-$root/core/target}
export CARGO_TARGET_DIR=$target
[ -d .engine/pdfcraft/crates ] || { echo "no PDF engine at .engine/pdfcraft: run ci/pdf-engine.sh unpack" >&2; exit 1; }

echo "== the live test ($(date +%H:%M:%S))"
# The test program's path, from cargo's own report of what it built.
live=$(cd core && cargo test -p hearth-core-desktop --test live --no-run --locked -j "$jobs" \
  --message-format=json-render-diagnostics |
  python3 -I -c 'import json, sys
for line in sys.stdin:
    m = json.loads(line)
    if m.get("reason") == "compiler-artifact" and m["target"]["name"] == "live" and m.get("executable"):
        print(m["executable"])')
[ -n "$live" ] || { echo "the live test was not built" >&2; exit 1; }
cp "$live" "$out/e2e/live"

echo "== the Linux app with its test seams ($(date +%H:%M:%S))"
(cd desktop/linux && cargo build --release --locked -j "$jobs" --features test-seams)
cp "$target/release/hearth-desktop" "$out/e2e/hearth-desktop"
ls -l "$out/e2e"
