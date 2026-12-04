#!/bin/bash
# image: native
#
# Scratch lane (never committed): the new tests of fix-data-loss over
# main's sources of the fixed files, to show each failing without its fix.
set -uo pipefail
cd "$(dirname "$0")/../../core"
find crates api -type f -exec touch {} +
cargo test -p hearth-core-files -p hearth-core-notes -p hearth-core-standin --locked --no-fail-fast -j "${HN_JOBS:-$(nproc)}" -- --test-threads 4
echo "cargo test exit $?"
