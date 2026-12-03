#!/bin/bash
# ci/retry-net.sh COMMAND [ARGS...] - runs COMMAND, and again (three tries
# in all, a minute and then two apart) only when it failed on the network:
# Maven Central answering 429 Too Many Requests or a 5xx to GitHub's
# runners (android runs 47030513182 and 47046528736 lost their builds to
# it). Any other failure fails at once, as the command's own.
set -uo pipefail
log=$(mktemp)
trap 'rm -f "$log"' EXIT
for attempt in 1 2 3; do
  "$@" 2>&1 | tee "$log"
  status=${PIPESTATUS[0]}
  [ "$status" = 0 ] && exit 0
  grep -qE "status code (429|5[0-9][0-9])|Could not GET|Connection reset|Read timed out" "$log" || exit "$status"
  [ "$attempt" = 3 ] && exit "$status"
  echo "retry-net: a network failure (attempt $attempt); again in $((attempt * 60)) s" >&2
  sleep $((attempt * 60))
done
