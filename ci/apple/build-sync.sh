#!/bin/bash
# ci/apple/build-sync.sh HEARTH_SYNC_CHECKOUT OUT - the sync service for
# Hearth Desktop on the Mac: hearth-sync's program, universal (Apple silicon
# and Intel), on a Mac. It runs on the macOS the app does
# (apple/Desktop/project.yml).
set -euo pipefail
[ "$#" -eq 2 ] || { sed -n '2,5p' "$0" >&2; exit 2; }
out=$(mkdir -p "$(dirname "$2")" && cd "$(dirname "$2")" && pwd)/$(basename "$2")
cd "$1"
export MACOSX_DEPLOYMENT_TARGET=26.0
targets=(aarch64-apple-darwin x86_64-apple-darwin)
# The compiler its rust-toolchain.toml names.
rustup toolchain install --no-self-update
rustup target add "${targets[@]}"
programs=()
for t in "${targets[@]}"; do
  echo "== hearth-sync for $t ($(date +%H:%M:%S))"
  cargo build --release --locked -p hearth-sync-cli --target "$t"
  programs+=("target/$t/release/hearth-sync")
done
lipo -create "${programs[@]}" -output "$out"
lipo -info "$out"
"$out" --version
