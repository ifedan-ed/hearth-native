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
# THROWAWAY BRANCH fix-data-loss-flake, never merged: the stand-in's
# Talk tests in a loop with the HTTP client's own error printed, to catch
# the first sign-in's Offline where it happens (GitHub's runners).
exec ../ci/lanes/flake.sh 250
