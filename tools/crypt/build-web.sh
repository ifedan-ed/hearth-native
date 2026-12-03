#!/bin/bash
# tools/crypt/build-web.sh [HEARTH_CHECKOUT] - builds the web's crypto
# (Hearth's crypt/wasm, the code Talk's worker runs) into
# .work/webcrypt/pkg, through Hearth's own Dockerfile stage (crypt-pkg):
# the same pinned Rust and wasm-bindgen as Hearth's release image. The
# cross tests (web-vectors.mjs, web-check.mjs) run against it.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
src="$(cd "${1:-$root/../hearth}" && pwd)"
out="$root/.work/webcrypt/pkg"
rm -rf "$out" && mkdir -p "$out"
cd "$src"
/usr/local/bin/loadwait docker buildx build --target crypt-pkg --output "type=local,dest=$out" .
git -C "$src" rev-parse HEAD > "$out/HEARTH_REV"
ls -l "$out"
