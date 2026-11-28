#!/bin/bash
# ci/fmt.sh - rustfmt over the core in the pinned container (no compiling,
# so it needs no load guard); `ci/fmt.sh --check` only checks.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
exec docker run --rm --name "hearth-native-fmt-$$" -v "$root/core:/src" -w /src -u "$(id -u):$(id -g)" \
  -e RUSTUP_HOME=/usr/local/rustup -e CARGO_HOME=/usr/local/cargo rust:1.100.0-trixie \
  cargo fmt --all "$@"
