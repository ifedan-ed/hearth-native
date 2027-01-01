#!/bin/bash
# image: native
#
# ci/lanes/live.sh TEST - one of the stand-in crate's ignored tests against a
# real Hearth (live_speed, live_delete, live_notes), which HN_LIVE_ORIGIN and the
# temporary accounts in HN_LIVE_* name. Never part of the checks.
set -euo pipefail
cd "$(dirname "$0")/../../core"
find crates api -type f -exec touch {} +
cargo test -p hearth-core-standin --test "$1" --locked -j "${HN_JOBS:-$(nproc)}" -- --ignored --nocapture
