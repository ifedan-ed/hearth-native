#!/bin/bash
# ci/apple/build-core.sh [--hash] - the core for Apple's platforms, on a Mac
# (GitHub's macOS runners; .github/workflows/apple.yml, job core):
#
#   - release static libraries for aarch64-apple-ios, aarch64-apple-ios-sim,
#     aarch64-apple-darwin and x86_64-apple-darwin (the two Mac ones made
#     one with lipo);
#   - the Swift bindings from the built library (UniFFI library mode; the
#     module names are core/crates/ffi/uniffi.toml's: HearthCore,
#     HearthCoreFFI);
#   - one XCFramework, HearthCoreFFI.xcframework, with the C header and its
#     module.modulemap in each slice, zipped, with its SwiftPM checksum
#     (SHA-256 of the zip);
#   - the stand-in Hearth for the Mac, for the UI tests;
#   - Hearth Desktop's shared code for the Mac app alone and the stand-in
#     sync service (ci/apple/build-desktop-core.sh, into the same folder).
#
# Everything is named by the core's hash (--hash prints it): the content
# of every file of core/ in git and of this script and the desktop one. The workflow caches the
# output by that hash, so a Swift-only change never builds Rust.
#
# Writes to $HN_OUT (default .work/apple-core): HearthCoreFFI.xcframework.zip,
# HearthCoreFFI.xcframework.zip.sha256, HearthCore.swift, hearth-standin,
# web-voice.caf, core-hash.txt, and build-desktop-core.sh's files.
# ci/apple/use-core.sh puts them into apple/HearthKit.
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD

core_hash() {
  git ls-files -z core ci/apple/build-core.sh ci/apple/build-desktop-core.sh | xargs -0 shasum -a 256 | shasum -a 256 | cut -c1-20
}
if [ "${1:-}" = --hash ]; then core_hash; exit 0; fi

out=${HN_OUT:-$root/.work/apple-core}
work=$root/.work/apple-core-build
rm -rf "$out" "$work" && mkdir -p "$out" "$work"
export RUSTUP_TOOLCHAIN=1.100.0
targets=(aarch64-apple-ios aarch64-apple-ios-sim aarch64-apple-darwin x86_64-apple-darwin)
rustup target add --toolchain 1.100.0 "${targets[@]}"
# The app's deployment targets (apple/project.yml): the libraries are
# built for the same ones, so the linker never warns of newer objects.
export IPHONEOS_DEPLOYMENT_TARGET=26.0 MACOSX_DEPLOYMENT_TARGET=26.0
target=${CARGO_TARGET_DIR:-$root/core/target}
export CARGO_TARGET_DIR=$target
step() { echo "== $* ($(date +%H:%M:%S))"; }

cd core
for t in "${targets[@]}"; do
  step "static library for $t"
  # The static library alone: the crate also makes a cdylib for Android
  # and Linux, which Apple's apps do not link.
  cargo rustc -p hearth-core-ffi --lib --release --locked --target "$t" --crate-type staticlib
done

step bindings
cargo run -q -p hearth-core-ffi --features bindgen --bin uniffi-bindgen --locked -- \
  generate --library "$target/aarch64-apple-darwin/release/libhearth_core.a" --language swift --out-dir "$work/swift"
cp "$work/swift/HearthCore.swift" "$out/"

step stand-in
cargo build -p hearth-core-standin --release --locked --target aarch64-apple-darwin
cp "$target/aarch64-apple-darwin/release/hearth-standin" "$out/"

# A voice message the web recorded in WebM, repackaged by the core for
# Apple's players (crates/talk/tests/voice.rs writes it to HN_VOICE_OUT):
# the quick job plays it on an iPhone simulator (ci/apple/voice-probe.sh).
step voice message
HN_VOICE_OUT="$out/web-voice.caf" cargo test -p hearth-core-talk --test voice --release --locked --target aarch64-apple-darwin

step xcframework
mkdir -p "$work/headers" "$work/macos"
cp "$work/swift/HearthCoreFFI.h" "$work/headers/"
cp "$work/swift/HearthCoreFFI.modulemap" "$work/headers/module.modulemap"
lipo -create "$target/aarch64-apple-darwin/release/libhearth_core.a" \
  "$target/x86_64-apple-darwin/release/libhearth_core.a" -output "$work/macos/libhearth_core.a"
xcodebuild -create-xcframework \
  -library "$target/aarch64-apple-ios/release/libhearth_core.a" -headers "$work/headers" \
  -library "$target/aarch64-apple-ios-sim/release/libhearth_core.a" -headers "$work/headers" \
  -library "$work/macos/libhearth_core.a" -headers "$work/headers" \
  -output "$work/HearthCoreFFI.xcframework"
(cd "$work" && ditto -c -k --sequesterRsrc --keepParent HearthCoreFFI.xcframework "$out/HearthCoreFFI.xcframework.zip")
shasum -a 256 "$out/HearthCoreFFI.xcframework.zip" | cut -d' ' -f1 > "$out/HearthCoreFFI.xcframework.zip.sha256"
HN_OUT=$out "$root/ci/apple/build-desktop-core.sh"
(cd "$root" && core_hash) > "$out/core-hash.txt"
ls -l "$out"
for t in "${targets[@]}"; do
  echo "$t: $(stat -f %z "$target/$t/release/libhearth_core.a") bytes (static, before the app's link)"
done
