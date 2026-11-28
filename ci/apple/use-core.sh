#!/bin/bash
# ci/apple/use-core.sh [DIR] - puts the core's Apple build (DIR, default
# .work/apple-core, from ci/apple/build-core.sh or the workflow's artifact)
# into apple/HearthKit: the XCFramework, after checking the zip against its
# checksum, and the Swift bindings. The stand-in stays in DIR.
set -euo pipefail
cd "$(dirname "$0")/../.."
dir=${1:-.work/apple-core}
kit=apple/HearthKit
want=$(cat "$dir/HearthCoreFFI.xcframework.zip.sha256")
have=$(shasum -a 256 "$dir/HearthCoreFFI.xcframework.zip" | cut -d' ' -f1)
[ "$want" = "$have" ] || { echo "HearthCoreFFI.xcframework.zip: checksum $have, expected $want" >&2; exit 1; }
rm -rf "$kit/Frameworks" && mkdir -p "$kit/Frameworks" "$kit/Sources/HearthCore"
ditto -x -k "$dir/HearthCoreFFI.xcframework.zip" "$kit/Frameworks"
cp "$dir/HearthCore.swift" "$kit/Sources/HearthCore/"
chmod +x "$dir/hearth-standin"
echo "core $(cat "$dir/core-hash.txt") in $kit"
