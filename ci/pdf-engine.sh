#!/bin/bash
# ci/pdf-engine.sh unpack|check - Hearth's PDF engine for the core
# (crates/pdf), at the commit in core/crates/pdf/ENGINE_REV: the same
# commit Hearth's pdf/ENGINE_REV pins for the web and the server
# (docs/plans/pdf-native.md).
#
#   unpack  puts the engine's files at .engine/pdfcraft (not committed),
#           from the engine's git folder: PDF_ENGINE_CHECKOUT, or the
#           engine checkout next to this repository's main checkout
#           (../hearth-pdfcraft). Nothing is fetched: the commit must be
#           in that checkout. Already there at that commit: nothing to do.
#           On GitHub the workflows check out the public copy's
#           pdf-engine/<commit> tag instead (tools/export/public-mirror.sh).
#   check   every package of crates/pdf's graph is at the version the
#           engine's own lock file has, so the apps build the code the web
#           runs (but those in core/crates/pdf/engine-lock-shared.txt, which
#           the rest of the core pinned first); the core's
#           [patch.crates-io] is the engine's for each package it names
#           (but those in core/crates/pdf/engine-patches-own.txt, the
#           core's own, outside the PDF graph).
#           Runs cargo (in the core lane, or through ci/cargo.sh's image).
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
rev=$(tr -d '[:space:]' < "$root/core/crates/pdf/ENGINE_REV")
dest="$root/.engine/pdfcraft"

unpack() {
  if [ "$(cat "$dest/.engine-rev" 2>/dev/null)" = "$rev" ]; then
    return
  fi
  local common checkout gitdir
  common=$(git -C "$root" rev-parse --path-format=absolute --git-common-dir)
  checkout=${PDF_ENGINE_CHECKOUT:-$(dirname "$common")/../hearth-pdfcraft}
  gitdir=$(git -C "$checkout" rev-parse --path-format=absolute --git-common-dir) ||
    { echo "no engine checkout at $checkout (set PDF_ENGINE_CHECKOUT)" >&2; exit 1; }
  git --git-dir="$gitdir" cat-file -e "$rev^{commit}" 2>/dev/null ||
    { echo "$checkout has no commit $rev (core/crates/pdf/ENGINE_REV)" >&2; exit 1; }
  rm -rf "$dest"
  mkdir -p "$dest"
  git --git-dir="$gitdir" archive "$rev" | tar -x -C "$dest"
  echo "$rev" > "$dest/.engine-rev"
  echo "engine $rev at .engine/pdfcraft"
}

# name version lines of a Cargo.lock, for names listed once in it.
versions() {
  awk '/^name = /{n=$3} /^version = /{print n, $3}' "$1" | tr -d '"' | sort | awk '{c[$1]++; v[$1]=$2} END {for (n in c) if (c[n] == 1) print n, v[n]}' | sort
}

check() {
  [ -f "$dest/Cargo.lock" ] || { echo "the engine is not unpacked (ci/pdf-engine.sh unpack)" >&2; exit 1; }
  local bad=0 differ patches graph
  graph=$(cd "$root/core" && cargo tree -p hearth-core-pdf -e normal,build --prefix none --target all --locked | awk '{print $1}' | sort -u)
  differ=$(join <(versions "$root/core/Cargo.lock") <(versions "$dest/Cargo.lock") | awk '$2 != $3' |
    join - <(echo "$graph") | join -v1 - <(grep -v '^#' "$root/core/crates/pdf/engine-lock-shared.txt" | sort) |
    awk '{print "  " $1 ": core " $2 ", engine " $3}')
  if [ -n "$differ" ]; then
    echo "core/Cargo.lock differs from the engine's (cargo update -p NAME --precise VERSION):"
    echo "$differ"
    bad=1
  fi
  # Every patch line of the core must be the engine's, with the engine's
  # paths seen from core/ (../.engine/pdfcraft/...).
  patches=$(sed -n '/^\[patch.crates-io\]/,/^\[/p' "$root/core/Cargo.toml" | grep -E '^[a-z0-9_-]+ = ')
  local own
  own=$(grep -v '^#' "$root/core/crates/pdf/engine-patches-own.txt" | grep -v '^$' || true)
  while IFS= read -r line; do
    name=${line%% =*}
    # The core's own patches (engine-patches-own.txt) are not the engine's.
    grep -qxF "$name" <<< "$own" && continue
    # A patch the engine lacks leaves want empty (grep finds nothing):
    # that is a difference to name below, not a reason to stop here.
    want=$(sed -n '/^\[patch.crates-io\]/,/^\[/p' "$dest/Cargo.toml" | grep -E "^$name = " | sed 's#path = "#path = "../.engine/pdfcraft/#' || true)
    if [ "$line" != "$want" ]; then
      echo "core/Cargo.toml patches $name otherwise than the engine:"
      echo "  core:   $line"
      echo "  engine: ${want:-(not patched)}"
      bad=1
    fi
  done <<< "$patches"
  [ "$bad" = 0 ] && echo "the core builds the engine's versions"
  return "$bad"
}

case "${1:-}" in
  unpack) unpack ;;
  check) check ;;
  *) echo "usage: ci/pdf-engine.sh unpack|check" >&2; exit 2 ;;
esac
