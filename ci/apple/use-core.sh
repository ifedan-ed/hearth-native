#!/bin/bash
# ci/apple/use-core.sh [DIR] - puts the core's Apple build (DIR, default
# .work/apple-core, from ci/apple/build-core.sh or the workflow's artifact)
# into apple/HearthKit: the XCFrameworks (the core's, and Hearth Desktop's
# for the Mac), after checking each zip against its checksum, and their
# Swift bindings. The stand-ins stay in DIR.
set -euo pipefail
cd "$(dirname "$0")/../.."
dir=${1:-.work/apple-core}
kit=apple/HearthKit
rm -rf "$kit/Frameworks" && mkdir -p "$kit/Frameworks" "$kit/Sources/HearthCore" "$kit/Sources/HearthDesktop"
for fw in HearthCoreFFI HearthDesktopFFI; do
  want=$(cat "$dir/$fw.xcframework.zip.sha256")
  have=$(shasum -a 256 "$dir/$fw.xcframework.zip" | cut -d' ' -f1)
  [ "$want" = "$have" ] || { echo "$fw.xcframework.zip: checksum $have, expected $want" >&2; exit 1; }
  ditto -x -k "$dir/$fw.xcframework.zip" "$kit/Frameworks"
done
cp "$dir/HearthCore.swift" "$kit/Sources/HearthCore/"
cp "$dir/HearthDesktop.swift" "$dir/HearthDesktopTypes.swift" "$kit/Sources/HearthDesktop/"
chmod +x "$dir/hearth-standin" "$dir/hearth-sync-standin"
echo "core $(cat "$dir/core-hash.txt") in $kit"
