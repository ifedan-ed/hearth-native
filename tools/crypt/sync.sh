#!/bin/bash
# tools/crypt/sync.sh [HEARTH_CHECKOUT] [REV] - copies Hearth's crypto
# crate (crypt/core and its test vectors crypt/vectors, at REV, default
# HEAD) into core/crates/crypt, unchanged, and records the commit in
# core/crates/crypt/HEARTH_REV. The only way the copy changes: it is
# never edited here (docs/plans/talk-core.md, section 1). Review the diff,
# then run the core's tests (the web's vectors included).
#
#   tools/crypt/sync.sh ../hearth
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
src="$(cd "${1:-$root/../hearth}" && pwd)"
rev="$(git -C "$src" rev-parse "${2:-HEAD}")"
dest="$root/core/crates/crypt"
rm -rf "$dest/core" "$dest/vectors"
mkdir -p "$dest"
# git archive: exactly what the commit holds, nothing from the work tree.
git -C "$src" archive "$rev" crypt/core crypt/vectors | tar -x -C "$dest" --strip-components=1
echo "$rev" > "$dest/HEARTH_REV"
echo "core/crates/crypt now Hearth's crypt at $rev"
