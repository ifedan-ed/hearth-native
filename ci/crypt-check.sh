#!/bin/bash
# ci/crypt-check.sh [HEARTH_CHECKOUT] - fails when core/crates/crypt is not
# exactly Hearth's crypt/core and crypt/vectors at the commit recorded in
# core/crates/crypt/HEARTH_REV (an edit made here, or a partial copy).
# Needs a Hearth checkout, so it runs on the build server, not on GitHub.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
src="$(cd "${1:-$root/../hearth}" && pwd)"
copy="$root/core/crates/crypt"
rev="$(cat "$copy/HEARTH_REV")"
want="$root/.work/crypt-check"
rm -rf "$want" && mkdir -p "$want"
git -C "$src" archive "$rev" crypt/core crypt/vectors | tar -x -C "$want" --strip-components=1
diff -r "$want/core" "$copy/core" && diff -r "$want/vectors" "$copy/vectors"
echo "core/crates/crypt is Hearth's crypt at $rev"
