#!/bin/bash
# ci/readium.sh unpack [swift|kotlin] - Hearth's own Readium (the Library's
# EPUB reader) at the commits the apps pin, the way ci/pdf-engine.sh puts
# the PDF engine in place.
#
#   apple/READIUM_REV    the commit of projects/hearth-readium-swift
#                        (branch hearth: upstream 3.11.1 plus Hearth's
#                        patches) apple/project.yml builds, from
#                        .engine/readium-swift
#   android/READIUM_REV  the commit of projects/hearth-readium-kotlin
#                        (branch hearth: upstream 3.3.0 plus Hearth's
#                        patches) ci/lanes/android.sh publishes to the
#                        local Maven repository, from .engine/readium-kotlin
#
# unpack puts the files of each pinned commit (or only the one named) at
# .engine/readium-swift and .engine/readium-kotlin (not committed), from
# the fork's git folder: READIUM_SWIFT_CHECKOUT / READIUM_KOTLIN_CHECKOUT,
# or the fork's checkout next to this repository's main checkout
# (../hearth-readium-swift, ../hearth-readium-kotlin). Nothing is fetched:
# the commit must be in that checkout, or it stops with one line saying
# which. Already there at that commit: nothing to do. ci/eas-run.sh
# copies the result into what it sends to EAS; on GitHub the workflows
# check out the public copy's readium-swift/<commit> and
# readium-kotlin/<commit> tags instead (tools/export/public-mirror.sh,
# .github/actions/readium).
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"

# unpack_one NAME PIN CHECKOUT-VARIABLE
unpack_one() {
  local name=$1 pin=$2 var=$3 rev dest common checkout gitdir
  [ -f "$root/$pin" ] || { echo "no $pin" >&2; exit 1; }
  rev=$(tr -d '[:space:]' < "$root/$pin")
  dest="$root/.engine/readium-$name"
  if [ "$(cat "$dest/.engine-rev" 2>/dev/null)" = "$rev" ]; then
    return
  fi
  common=$(git -C "$root" rev-parse --path-format=absolute --git-common-dir)
  checkout=${!var:-$(dirname "$common")/../hearth-readium-$name}
  gitdir=$(git -C "$checkout" rev-parse --path-format=absolute --git-common-dir 2>/dev/null) ||
    { echo "no Readium $name checkout at $checkout (set $var)" >&2; exit 1; }
  git --git-dir="$gitdir" cat-file -e "$rev^{commit}" 2>/dev/null ||
    { echo "$checkout has no commit $rev ($pin)" >&2; exit 1; }
  rm -rf "$dest"
  mkdir -p "$dest"
  git --git-dir="$gitdir" archive "$rev" | tar -x -C "$dest"
  echo "$rev" > "$dest/.engine-rev"
  echo "readium-$name $rev at .engine/readium-$name"
}

case "${1:-}:${2:-}" in
  unpack:swift) unpack_one swift apple/READIUM_REV READIUM_SWIFT_CHECKOUT ;;
  unpack:kotlin) unpack_one kotlin android/READIUM_REV READIUM_KOTLIN_CHECKOUT ;;
  unpack:)
    unpack_one swift apple/READIUM_REV READIUM_SWIFT_CHECKOUT
    unpack_one kotlin android/READIUM_REV READIUM_KOTLIN_CHECKOUT
    ;;
  *) echo "usage: ci/readium.sh unpack [swift|kotlin]" >&2; exit 2 ;;
esac
