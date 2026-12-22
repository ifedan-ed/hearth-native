#!/bin/bash
# ci/apple/find-core.sh HASH - the core for Apple's platforms as another
# run already built it, for the workflows on GitHub: any branch's run that
# built the core of this hash (ci/apple/build-core.sh --hash) keeps it as
# the artifact apple-core-HASH for 14 days. Artifacts and not the caches: a
# branch reads only its own caches and main's, and the 10 GB all of them
# share push the finished core out within the hour, for 40 minutes of a
# Mac each time.
#
# Puts it into .work/apple-core and says found=true, or found=false when
# there is none or it is not what it says (it is then built). Needs GH_TOKEN
# (actions: read) and GITHUB_REPOSITORY.
set -uo pipefail
cd "$(dirname "$0")/../.."
hash=${1:?usage: ci/apple/find-core.sh HASH}
out=$PWD/.work/apple-core
none() { echo "no core $hash to take: $*" >&2; rm -rf "$out"; echo found=false; exit 0; }

# Of this repository's own runs alone, never a fork's.
id=$(gh api "repos/$GITHUB_REPOSITORY/actions/artifacts?name=apple-core-$hash&per_page=10" \
  --jq '[.artifacts[] | select((.expired | not) and .workflow_run.head_repository_id == .workflow_run.repository_id)][0].id // empty') \
  || none "GitHub did not say"
[ -n "$id" ] || none "no run kept one"
rm -rf "$out" && mkdir -p "$out"
zip=$(mktemp)
gh api "repos/$GITHUB_REPOSITORY/actions/artifacts/$id/zip" > "$zip" && unzip -q -o "$zip" -d "$out" || none "artifact $id did not download"
rm -f "$zip"
[ "$(cat "$out/core-hash.txt" 2>/dev/null)" = "$hash" ] || none "artifact $id holds another"
[ "$(shasum -a 256 "$out/HearthCoreFFI.xcframework.zip" | cut -d' ' -f1)" = "$(cat "$out/HearthCoreFFI.xcframework.zip.sha256")" ] \
  || none "artifact $id is damaged"
echo "the core $hash, as artifact $id has it" >&2
echo found=true
