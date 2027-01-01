#!/bin/bash
# image: swift
#
# ci/lanes/desktop-swift.sh - Hearth Desktop for the Mac below its views
# (apple/DesktopKit) built and tested on Linux against the desktop apps'
# shared Rust code and the stand-in sync service: no Mac needed for most
# of its changes. As ci/lanes/swift.sh does for the phones' HearthKit.
# Run by .github/workflows/desktop-mac.yml (job kit), or anywhere the swift
# image runs. Writes desktop-swift-test.txt and the bindings to $HN_OUT
# (default .work/out).
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
out=${HN_OUT:-$root/.work/out}
mkdir -p "$out/bindings" "$root/.work/tmp"
export TMPDIR=$root/.work/tmp RUSTUP_TOOLCHAIN=1.100.0
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$root/core/target}
target=$CARGO_TARGET_DIR
kit=$root/apple/DesktopKit
# The build machine's cargo target is shared by every checkout (swift.sh).
find core/crates/desktop core/crates/desktop-ffi core/crates/desktop-standin -type f -exec touch {} +

gen=$root/.work/swift-desktop-bindings
rm -rf "$gen" && mkdir -p "$gen"
(cd core && cargo build -p hearth-core-desktop-ffi -p hearth-core-desktop-standin --locked &&
  cargo run -q -p hearth-core-desktop-ffi --features bindgen --bin uniffi-bindgen-desktop --locked -- \
    generate --library "$target/debug/libhearth_desktop.so" --language swift --out-dir "$gen")
# One Swift module from two files, each over a C module of its own.
mkdir -p "$kit/Sources/HearthDesktop" "$kit/Sources/HearthDesktopFFI"
cp "$gen"/HearthDesktop.swift "$gen"/HearthDesktopTypes.swift "$kit/Sources/HearthDesktop/"
cp "$gen"/HearthDesktop.swift "$gen"/HearthDesktopTypes.swift "$out/bindings/"
cp "$gen"/HearthDesktopFFI.h "$gen"/HearthDesktopTypesFFI.h "$kit/Sources/HearthDesktopFFI/"
cat > "$kit/Sources/HearthDesktopFFI/module.modulemap" <<'MAP'
module HearthDesktopFFI {
    header "HearthDesktopFFI.h"
    link "hearth_desktop"
    export *
}
module HearthDesktopTypesFFI {
    header "HearthDesktopTypesFFI.h"
    export *
}
MAP

# The app's own files need a Mac to compile; what can be told here is that
# they parse, and that the LaunchAgent's program, Foundation alone, compiles.
find apple/Desktop apple/DesktopUITests -name '*.swift' -print0 | xargs -0 swiftc -frontend -parse -swift-version 6
swiftc -swift-version 6 -o "$root/.work/hearth-sync-agent" apple/Desktop/Agent/main.swift apple/Desktop/Shared/*.swift

cd "$kit"
export HN_SYNC_STANDIN="$target/debug/hearth-sync-standin"
export LD_LIBRARY_PATH="$target/debug${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
swift test -Xlinker -L"$target/debug" 2>&1 | tee "$out/desktop-swift-test.txt"
