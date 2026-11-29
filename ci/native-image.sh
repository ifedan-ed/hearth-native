#!/bin/bash
# ci/native-image.sh - prints the native runner image's tag
# (ci/images/native.Dockerfile, tagged by its Dockerfile's hash as testrun
# tags it on the test machine), building it here once if it is missing. Used by
# the scripts that run Android's build tools on this server
# (ci/android-sign.sh, release/release.sh).
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
df=$(sha256sum "$root/ci/images/native.Dockerfile" | cut -c1-12)
image=hearth-native-runner:$df
if ! docker image inspect "$image" >/dev/null 2>&1; then
  echo "building $image (once)" >&2
  /usr/local/bin/loadwait docker build -q -t "$image" -f "$root/ci/images/native.Dockerfile" "$root/ci/images" >/dev/null
fi
echo "$image"
