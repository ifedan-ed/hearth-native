#!/bin/bash
# ci/apple/build-desktop.sh [--hash] - the Rust under Hearth Desktop for the
# Mac, on a Mac (.github/workflows/desktop-mac.yml): the desktop apps'
# shared code (hearth-core-desktop-ffi, docs/plans/desktop.md section 4)
# and the stand-in sync service. Nothing of the phones' core is built.
#
#   - a universal static library (aarch64 and x86_64, made one with lipo);
#   - the Swift bindings (UniFFI library mode, one Swift module from two
#     files: HearthDesktop.swift and HearthDesktopTypes.swift, each over a
#     C module of its own, both in one XCFramework);
#   - hearth-sync-standin for this Mac, for the tests.
#
# Everything is named by the hash of the files it is made from (--hash
# prints it), by which the workflow keeps it, so a Swift change never
# builds Rust. Writes to .work/desktop-core; `use` (the workflow's every
# run) puts it into apple/DesktopKit:
#   ci/apple/build-desktop.sh use
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
out=$root/.work/desktop-core
kit=$root/apple/DesktopKit

case "${1:-build}" in
--hash)
  git ls-files -z core/crates/desktop core/crates/desktop-ffi core/crates/desktop-standin core/Cargo.toml core/Cargo.lock \
    core/rust-toolchain.toml ci/apple/build-desktop.sh | xargs -0 shasum -a 256 | shasum -a 256 | cut -c1-20
  exit 0
  ;;
use)
  rm -rf "$kit/Frameworks" "$kit/Sources/HearthDesktop"
  mkdir -p "$kit/Frameworks" "$kit/Sources/HearthDesktop"
  cp -R "$out/HearthDesktopFFI.xcframework" "$kit/Frameworks/"
  cp "$out/HearthDesktop.swift" "$out/HearthDesktopTypes.swift" "$kit/Sources/HearthDesktop/"
  exit 0
  ;;
build) ;;
*) sed -n '2,20p' "$0" >&2; exit 2 ;;
esac

work=$root/.work/desktop-core-build
rm -rf "$out" "$work" && mkdir -p "$out" "$work/macos" "$work/headers"
step() { echo "== desktop: $* ($(date +%H:%M:%S))"; }
export RUSTUP_TOOLCHAIN=1.100.0
# The app's own (apple/Desktop/project.yml), so the linker never warns of
# newer objects.
export MACOSX_DEPLOYMENT_TARGET=26.0
export CARGO_TARGET_DIR=$root/core/target
targets=(aarch64-apple-darwin x86_64-apple-darwin)
rustup toolchain install "$RUSTUP_TOOLCHAIN" --profile minimal --no-self-update
rustup target add --toolchain "$RUSTUP_TOOLCHAIN" "${targets[@]}"

cd core
libs=()
for t in "${targets[@]}"; do
  step "static library for $t"
  cargo rustc -p hearth-core-desktop-ffi --lib --release --locked --target "$t" --crate-type staticlib
  libs+=("$CARGO_TARGET_DIR/$t/release/libhearth_desktop.a")
done
lipo -create "${libs[@]}" -output "$work/macos/libhearth_desktop.a"

step bindings
cargo run -q -p hearth-core-desktop-ffi --features bindgen --bin uniffi-bindgen-desktop --locked -- \
  generate --library "${libs[0]}" --language swift --out-dir "$work/swift"
cp "$work/swift/HearthDesktop.swift" "$work/swift/HearthDesktopTypes.swift" "$out/"
# Each C module in a folder named after it, with its own module.modulemap:
# Xcode copies an XCFramework's headers into one include/ folder, and
# Clang finds a module in the folder of its name there.
for m in HearthDesktopFFI HearthDesktopTypesFFI; do
  mkdir -p "$work/headers/$m"
  cp "$work/swift/$m.h" "$work/headers/$m/"
  cp "$work/swift/$m.modulemap" "$work/headers/$m/module.modulemap"
done

step stand-in
cargo build -p hearth-core-desktop-standin --release --locked --target aarch64-apple-darwin
cp "$CARGO_TARGET_DIR/aarch64-apple-darwin/release/hearth-sync-standin" "$out/"

step xcframework
xcodebuild -create-xcframework -library "$work/macos/libhearth_desktop.a" -headers "$work/headers" \
  -output "$out/HearthDesktopFFI.xcframework"
echo "libhearth_desktop.a (universal): $(stat -f %z "$work/macos/libhearth_desktop.a") bytes"
