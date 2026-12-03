#!/bin/bash
# ci/apple/voice-probe.sh - proves a voice message the web recorded in WebM
# plays on an iPhone once the core repackaged it (core/crates/talk/src/
# voice.rs; docs/plans/talk-core.md, section 5): voice-probe.swift is
# built for the iOS simulator and run inside one (simctl spawn) on
# .work/apple-core/web-voice.caf, what the core made of a real Chrome
# recording when ci/apple/build-core.sh built it.
# macOS with Xcode only (the apple workflow's quick job).
set -euo pipefail
cd "$(dirname "$0")/../.."
out=.work/voice-probe
mkdir -p "$out"
ios=$(xcrun --sdk iphonesimulator --show-sdk-version)
arch=$(uname -m)
xcrun --sdk iphonesimulator swiftc -O -target "$arch-apple-ios$ios-simulator" ci/apple/voice-probe.swift -o "$out/voice-probe"
udid=$(xcrun simctl list devices available -j |
  python3 -c 'import json,sys
d=json.load(sys.stdin)["devices"]
print(next((x["udid"] for k,v in d.items() if "iOS" in k for x in v if x["name"].startswith("iPhone")), ""))')
[ -n "$udid" ] || { echo "no iPhone simulator" >&2; xcrun simctl list devices available; exit 2; }
xcrun simctl boot "$udid" 2>/dev/null || true
trap 'xcrun simctl shutdown "$udid" 2>/dev/null || true' EXIT
xcrun simctl bootstatus "$udid" -b >/dev/null
cp .work/apple-core/web-voice.caf "$out/"
xcrun simctl spawn "$udid" "$PWD/$out/voice-probe" "$PWD/$out/web-voice.caf"
