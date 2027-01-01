#!/bin/bash
# image: desktop-linux
#
# ci/lanes/desktop-linux.sh - Hearth Desktop for Linux (desktop/linux):
# formatting, clippy with warnings as errors (the release build and the
# test-seams build), the app's data files checked (desktop-file-validate,
# appstreamcli), its tests, and every screen in light, dark and the
# largest text against the stand-in sync service, rendered by the app
# itself to PNG under Xvfb; then the speed and memory budgets on the
# optimised build. The stand-in (hearth-sync-standin) is built from the
# core's workspace, so the PDF engine must be at .engine/pdfcraft first
# (ci/pdf-engine.sh unpack; on GitHub .github/actions/pdf-engine).
# Run on the test machine with `testrun native <checkout> desktop-linux`, on GitHub
# by .github/workflows/desktop-linux.yml, or anywhere the image runs.
#
# Writes to $HN_OUT (default .work/out): shots/<look>-<screen>.png and
# shots/budget-*.txt.
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
out=${HN_OUT:-$PWD/.work/out}
mkdir -p "$out"
rm -rf "$out/shots"
jobs=${HN_JOBS:-$(nproc)}
target=${CARGO_TARGET_DIR:-$root/desktop/linux/target}
export CARGO_TARGET_DIR=$target
step() { echo "== $* ($(date +%H:%M:%S))"; }
[ -d .engine/pdfcraft/crates ] || { echo "no PDF engine at .engine/pdfcraft: run ci/pdf-engine.sh unpack" >&2; exit 1; }

cd desktop/linux
step formatting
cargo fmt --check
step clippy
cargo clippy --all-targets --locked -j "$jobs" -- -D warnings
cargo clippy --all-targets --locked -j "$jobs" --features test-seams -- -D warnings
step data files
desktop-file-validate data/com.danvics.hearth.desktop.desktop
appstreamcli validate --no-net --explain data/com.danvics.hearth.desktop.metainfo.xml

step the stand-in sync service
cargo build --manifest-path "$root/core/Cargo.toml" -p hearth-core-desktop-standin --locked -j "$jobs"
export HEARTH_SYNC_PROGRAM=$target/debug/hearth-sync-standin
# Each app's session bus (dbus-run-session) refuses a user it cannot look
# up: a runner's user without a passwd entry (the test machine's job) gets one
# through nss_wrapper.
if ! getent passwd "$(id -u)" >/dev/null; then
  ids=$out/ids
  mkdir -p "$ids"
  { cat /etc/passwd; echo "runner:x:$(id -u):$(id -g):runner:$HOME:/bin/sh"; } >"$ids/passwd"
  { cat /etc/group; echo "runner:x:$(id -g):"; } >"$ids/group"
  export LD_PRELOAD=libnss_wrapper.so NSS_WRAPPER_PASSWD=$ids/passwd NSS_WRAPPER_GROUP=$ids/group
fi
export HEARTH_TEST_SHOTS=$out/shots

# One X server for the run: 24-bit colour, a screen larger than the window,
# never reset between two apps (a reset races the next app to the display).
xvfb=(xvfb-run -a -s "-screen 0 1600x1200x24 -nolisten tcp -noreset")
step tests and screens
"${xvfb[@]}" cargo test --release --locked -j "$jobs" --features test-seams --bins --test screens --test instances
step budgets
"${xvfb[@]}" cargo test --release --locked -j "$jobs" --features test-seams --test budgets -- --test-threads 1
cat "$HEARTH_TEST_SHOTS"/budget-panel.txt "$HEARTH_TEST_SHOTS"/budget-idle.txt
ls "$HEARTH_TEST_SHOTS" | grep -c '\.png$' | sed 's/$/ pictures/'
