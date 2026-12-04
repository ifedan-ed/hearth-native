#!/bin/bash
# tools/notes/fixtures.sh [--check] - the Notes core's compatibility
# fixtures, made by the web editor's own libraries (fixtures.mjs says what
# and why). The libraries are installed into .work/notes-fixtures at the
# versions in package.json (the web's). The syntax vectors are read from a
# checkout of Hearth (HEARTH_DIR, default ../hearth beside this checkout).
#
#   tools/notes/fixtures.sh           # write core/crates/notes/tests/fixtures
#   tools/notes/fixtures.sh --check   # the web reads the core's states
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
hearth="${HEARTH_DIR:-$root/../hearth}"
work="$root/.work/notes-fixtures"
mkdir -p "$work"
cp "$root/tools/notes/package.json" "$root/tools/notes/fixtures.mjs" "$work/"
if [ ! -d "$work/node_modules" ] || [ "$root/tools/notes/package.json" -nt "$work/node_modules" ]; then
  (cd "$work" && npm install --ignore-scripts --no-audit --no-fund --silent && touch node_modules)
fi
exec node "$work/fixtures.mjs" "$hearth/docs/notes-syntax/vectors" "$root/core/crates/notes/tests/fixtures" "$@"
