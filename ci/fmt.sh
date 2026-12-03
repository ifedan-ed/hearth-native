#!/bin/bash
# ci/fmt.sh - rustfmt over the core in the pinned container (no compiling,
# so it needs no load guard); `ci/fmt.sh --check` only checks.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
# The whole checkout, not core/ alone: cargo reads the PDF engine at
# .engine/pdfcraft (ci/pdf-engine.sh unpack) beside it.
exec docker run --rm --name "hearth-native-fmt-$$" -v "$root:/src" -w /src/core -u "$(id -u):$(id -g)" \
  -e RUSTUP_HOME=/usr/local/rustup -e CARGO_HOME=/usr/local/cargo rust:1.100.0-trixie \
  cargo fmt --all "$@"
