#!/bin/bash
# image: native
#
# Scratch lane (never committed): the stand-in's Talk tests in a loop on
# two processors, with the HTTP client's own error printed, to catch the
# first sign-in's Offline.
set -uo pipefail
cd "$(dirname "$0")/../../core"
find crates api -type f -exec touch {} +
n=${1:-300}
cargo test -p hearth-core-standin --test talk --locked --no-run -j "${HN_JOBS:-$(nproc)}" 2>&1 | tail -3
fails=0
for i in $(seq 1 "$n"); do
  out=$(cargo test -p hearth-core-standin --test talk --locked 2>&1)
  if ! grep -q "test result: ok" <<<"$out"; then
    fails=$((fails + 1))
    echo "== run $i failed"
    grep -n "FLAKE\|panicked\|Offline\|FAILED\|hearth-standin" <<<"$out" | head -40
  fi
done
echo "flake: $fails failed of $n"
