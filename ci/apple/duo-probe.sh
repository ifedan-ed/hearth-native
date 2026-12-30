#!/bin/bash
# ci/apple/duo-probe.sh DEVICEHUBCTL OUT - with no app of ours: whether this
# Xcode's own Device Hub shows a script its buttons, and two of the system's
# apps side by side on the open iPhone Duo. Everything it learns is in OUT.
set -uo pipefail
tool=$1 out=$2
mkdir -p "$out"
udid=$(xcrun simctl list devices available -j |
  jq -r '.devices["com.apple.CoreSimulator.SimRuntime.iOS-27-1"][]|select(.name=="iPhone Duo")|.udid' | head -1)
[ -n "$udid" ] || { echo "no iPhone Duo"; exit 1; }
hub="$(xcode-select -p)/../Applications/DeviceHub.app"
swiftc -O "$(dirname "$0")/duo-mouse.swift" -o "$out/mouse" || exit 1
see() {
  xcrun simctl io "$udid" screenshot --display=3 "$out/$1-inner.png" >/dev/null 2>&1
  screencapture -x "$out/$1-mac.png"
}
xcrun simctl boot "$udid"; xcrun simctl bootstatus "$udid" >/dev/null
open "$hub"; sleep 20
echo "== programs"; pgrep -lf DeviceHub
echo "== controls"; "$tool" "$udid" controls
"$tool" "$udid" hinge 180 1; sleep 3; see 1-open
echo "== tree"; "$tool" "$udid" tree
echo "== split by the tool"; "$tool" "$udid" split Settings com.apple.mobilesafari; sleep 5; see 2-split
echo "== split by touch"
open "$hub"; "$out/mouse" key 4 shift; sleep 3
"$tool" --display inner "$udid" touch 0.525 0.125 1.0; sleep 2; see 3-menu
"$tool" "$udid" state
