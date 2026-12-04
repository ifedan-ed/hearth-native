#!/bin/bash
# ci/apple/build-desktop-core.sh - Hearth Desktop's shared code for the Mac
# app (hearth-core-desktop-ffi, docs/plans/desktop.md section 4) and the
# stand-in sync service, on a Mac. ci/apple/build-core.sh runs it after
# the core, into the same folder, so it is built and cached with the core
# by the same hash (every file of core/ and both scripts): a Swift-only
# change never builds Rust.
#
#   - a universal static library for the Mac alone (aarch64 and x86_64,
#     made one with lipo): the iPhone and iPad never link it;
#   - each architecture's library first made one object that exports only
#     its UniFFI symbols (ld -r with an exported symbols list): the Mac
#     app links two Rust static libraries (the core's and this one), and
#     each carries its own copy of Rust's runtime, whose global symbols
#     (the unwinding personality, the allocator's shims, the compiler's
#     builtins) would otherwise be defined twice in one link;
#   - the Swift bindings (UniFFI library mode, one Swift module from two
#     files: HearthDesktop.swift and HearthDesktopTypes.swift, each over
#     a C module of its own, both declared in the one module map);
#   - HearthDesktopFFI.xcframework, zipped, with its SwiftPM checksum;
#   - hearth-sync-standin for the runner's Mac (arm64), for the UI tests.
#
# Expects build-core.sh's environment (the toolchain, the deployment
# targets, CARGO_TARGET_DIR) and writes to $HN_OUT:
# HearthDesktopFFI.xcframework.zip(.sha256), HearthDesktop.swift,
# HearthDesktopTypes.swift, hearth-sync-standin. ci/apple/use-core.sh puts
# them into apple/HearthKit.
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
out=${HN_OUT:?HN_OUT names the output folder (ci/apple/build-core.sh sets it)}
target=${CARGO_TARGET_DIR:?CARGO_TARGET_DIR (ci/apple/build-core.sh sets it)}
work=$root/.work/desktop-core-build
rm -rf "$work" && mkdir -p "$work/macos" "$work/headers"
step() { echo "== desktop: $* ($(date +%H:%M:%S))"; }

# The UniFFI symbols of the two crates (hearth-core-desktop-ffi, library
# hearth_desktop, and the types of hearth-core-desktop): everything the
# Swift bindings call, and nothing else.
cat >"$work/exports.txt" <<'EOF'
_uniffi_hearth_desktop_*
_ffi_hearth_desktop_*
_uniffi_hearth_core_desktop_*
_ffi_hearth_core_desktop_*
EOF

cd core
slices=()
for t in aarch64-apple-darwin x86_64-apple-darwin; do
  step "static library for $t"
  cargo rustc -p hearth-core-desktop-ffi --lib --release --locked --target "$t" --crate-type staticlib
  arch=${t%%-*}
  [ "$arch" = aarch64 ] && arch=arm64
  # ld64 wants the platform and versions spelled out when it is called
  # directly (clang would pass them): the app's macOS floor, this SDK.
  xcrun ld -r -arch "$arch" -platform_version macos "${MACOSX_DEPLOYMENT_TARGET:-26.0}" "$(xcrun --sdk macosx --show-sdk-version)" \
    -o "$work/$t.o" -exported_symbols_list "$work/exports.txt" \
    -force_load "$target/$t/release/libhearth_desktop.a"
  xcrun libtool -static -o "$work/$t.a" "$work/$t.o"
  slices+=("$work/$t.a")
done
lipo -create "${slices[@]}" -output "$work/macos/libhearth_desktop.a"
# Proof the hiding held: no Rust runtime symbol is left global.
if nm -gU "$work/macos/libhearth_desktop.a" | grep -E ' [TDS] ' | grep -vE ' _(uniffi|ffi)_hearth_(core_)?desktop_' | grep -q .; then
  echo "libhearth_desktop.a exports more than its UniFFI symbols:" >&2
  nm -gU "$work/macos/libhearth_desktop.a" | grep -E ' [TDS] ' | grep -vE ' _(uniffi|ffi)_hearth_(core_)?desktop_' | head >&2
  exit 1
fi

step bindings
cargo run -q -p hearth-core-desktop-ffi --features bindgen --bin uniffi-bindgen-desktop --locked -- \
  generate --library "$target/aarch64-apple-darwin/release/libhearth_desktop.a" --language swift --out-dir "$work/swift"
cp "$work/swift/HearthDesktop.swift" "$work/swift/HearthDesktopTypes.swift" "$out/"
# Two C modules, each Swift file imports its own; each in a folder named
# after it, with its own module.modulemap. Xcode copies every
# xcframework's headers into one include/ folder, where the core's
# module.modulemap already sits, and Clang finds a module in the folder
# of its name there.
for m in HearthDesktopFFI HearthDesktopTypesFFI; do
  mkdir -p "$work/headers/$m"
  cp "$work/swift/$m.h" "$work/headers/$m/"
  cp "$work/swift/$m.modulemap" "$work/headers/$m/module.modulemap"
done

step stand-in
cargo build -p hearth-core-desktop-standin --release --locked --target aarch64-apple-darwin
cp "$target/aarch64-apple-darwin/release/hearth-sync-standin" "$out/"

step xcframework
xcodebuild -create-xcframework -library "$work/macos/libhearth_desktop.a" -headers "$work/headers" \
  -output "$work/HearthDesktopFFI.xcframework"
(cd "$work" && ditto -c -k --sequesterRsrc --keepParent HearthDesktopFFI.xcframework "$out/HearthDesktopFFI.xcframework.zip")
shasum -a 256 "$out/HearthDesktopFFI.xcframework.zip" | cut -d' ' -f1 >"$out/HearthDesktopFFI.xcframework.zip.sha256"
echo "libhearth_desktop.a (universal): $(stat -f %z "$work/macos/libhearth_desktop.a") bytes"
