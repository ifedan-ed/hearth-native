#!/bin/bash
# ci/apple/talk-live.sh - Hearth Talk's live check on an iPhone simulator
# (.github/workflows/apple.yml, job talk-live): TalkLiveTests against a real Hearth,
# beside the web and the Android app on the plan's clock
# (ci/talk-live/plan.py; this client is "iphone").
#
# From the environment: HN_TALK_PLAN (the plan's JSON), HN_LIVE_ORIGIN,
# HN_LIVE_USER and HN_LIVE_PASSWORD (a temporary account, "Callq Cy",
# made for the run and deleted after; never printed).
#
#   - a silent sound input for the runner (BlackHole, set as the Mac's
#     input), so the call's microphone opens and sends as a phone's does
#     in a quiet room; the simulator has no camera, so the iPhone sends
#     no picture (a video call here measures what it receives);
#   - Talk and its UI tests built once (optimised, the test settings of
#     Config/CI.xcconfig), the microphone granted;
#   - the app's log of its calls (subsystem com.danvics.hearth.talk:
#     CallKit's answers and LiveKitMedia's figures every two seconds)
#     streamed to logs/app-log.txt, and the simulator's call service
#     actions and failures in logs/call-service.txt;
#   - the plan's netOff and netOn for "iphone" done here at their times:
#     the runner's packet filter drops everything to and from Hearth's
#     addresses (and their states, so the call's flows stop too) for that
#     stretch, as a phone losing its network;
#   - the screenshots, callq-iphone.txt and crash reports in shots/.
#
# Writes to $HN_OUT (default .work/talk-live).
set -uo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
out=${HN_OUT:-$root/.work/talk-live}
mkdir -p "$out/shots" "$out/results" "$out/logs"
dd=$root/.work/derived-talk
step() { echo "== $* ($(date -u +%H:%M:%S))"; }
: "${HN_TALK_PLAN:?}" "${HN_LIVE_ORIGIN:?}" "${HN_LIVE_USER:?}" "${HN_LIVE_PASSWORD:?}"

step "sound input"
brew install --cask blackhole-2ch >/dev/null 2>&1 || { echo "BlackHole did not install" >&2; exit 1; }
brew install switchaudio-osx >/dev/null 2>&1 || { echo "SwitchAudioSource did not install" >&2; exit 1; }
sudo killall coreaudiod 2>/dev/null; sleep 3
SwitchAudioSource -t input -s "BlackHole 2ch" || { echo "no BlackHole input" >&2; SwitchAudioSource -a -t input; exit 1; }
echo "input: $(SwitchAudioSource -c -t input), output: $(SwitchAudioSource -c -t output)"

ios=26.5
sim="iPhone 17"
udid=$(xcrun simctl list devices available -j |
  jq -r --arg n "$sim" --arg r "com.apple.CoreSimulator.SimRuntime.iOS-${ios//./-}" '.devices[$r][]|select(.name==$n)|.udid' | head -1)
[ -n "$udid" ] || { echo "no simulator $sim on iOS $ios" >&2; exit 2; }
step "booting $sim ($udid)"
xcrun simctl boot "$udid" 2>/dev/null
xcrun simctl bootstatus "$udid" -b >/dev/null
for p in microphone camera; do xcrun simctl privacy "$udid" grant "$p" com.danvics.hearth.talk 2>/dev/null || true; done

xcb=(xcodebuild -project apple/Hearth.xcodeproj -scheme Talk -configuration Release
  -destination "platform=iOS Simulator,id=$udid" -xcconfig apple/Config/CI.xcconfig -derivedDataPath "$dd")
step "build for testing"
"${xcb[@]}" build-for-testing >"$out/logs/build.log" 2>&1 || {
  grep -E -A5 'error:|BUILD FAILED' "$out/logs/build.log" | head -80
  exit 1
}

xcrun simctl spawn "$udid" log stream --level info --style compact \
  --predicate 'subsystem == "com.danvics.hearth.talk"' > "$out/logs/app-log.txt" 2>&1 &
logger=$!

# The network steps: Hearth's addresses (the site, its LiveKit and TURN
# names resolve to the same host today; each is resolved here anyway).
host=$(python3 -c 'import sys,urllib.parse;print(urllib.parse.urlparse(sys.argv[1]).hostname)' "$HN_LIVE_ORIGIN")
addrs=$( { dig +short A "$host"; dig +short A "calls.${host#*.}"; dig +short A "calls-turn.${host#*.}"; } | grep -E '^[0-9.]+$' | sort -u)
net() {  # net off|on
  if [ "$1" = off ]; then
    { for a in $addrs; do echo "block drop quick from any to $a"; echo "block drop quick from $a to any"; done; } |
      sudo pfctl -a com.apple/talkq -f - 2>/dev/null
    sudo pfctl -E >/dev/null 2>&1
    for a in $addrs; do sudo pfctl -k 0.0.0.0/0 -k "$a" >/dev/null 2>&1; sudo pfctl -k "$a" >/dev/null 2>&1; done
  else
    sudo pfctl -a com.apple/talkq -F rules >/dev/null 2>&1
  fi
  echo "callq {\"actor\":\"iphone-host\",\"event\":\"net-$1\",\"t\":$(python3 -c 'import time;print(int(time.time()*1000))')}" | tee -a "$out/shots/callq-iphone.txt"
}
# The network steps' times once T0 is known: the plan's, or with a plan
# whose T0 is 0 the one the UI test chose when it was ready (shots/t0.txt).
(
  t0=$(python3 -c 'import json,sys;print(json.loads(sys.argv[1])["t0"])' "$HN_TALK_PLAN")
  if [ "$t0" = 0 ]; then
    until [ -s "$out/shots/t0.txt" ]; do sleep 1; done
    t0=$(cat "$out/shots/t0.txt")
  fi
  python3 - "$HN_TALK_PLAN" "$t0" > "$out/logs/net-steps.txt" <<'PY'
import json, sys
p = json.loads(sys.argv[1])
t0 = int(sys.argv[2])
for s in p["scenarios"]:
    for st in s["steps"]:
        if st["who"] == "iphone" and st["do"] in ("netOff", "netOn"):
            print(t0 + s["at"] + st["at"], "off" if st["do"] == "netOff" else "on")
PY
  while read -r at what; do
    while [ "$(date +%s)" -lt "$at" ]; do sleep 0.2; done
    net "$what"
  done < "$out/logs/net-steps.txt"
) &
netter=$!
trap 'kill $logger $netter 2>/dev/null; sudo pfctl -a com.apple/talkq -F rules >/dev/null 2>&1' EXIT

step "TalkLiveTests"
started=$(date +%s)
env TEST_RUNNER_HN_TALK_PLAN="$HN_TALK_PLAN" TEST_RUNNER_HN_LIVE_ORIGIN="$HN_LIVE_ORIGIN" \
  TEST_RUNNER_HN_LIVE_USER="$HN_LIVE_USER" TEST_RUNNER_HN_LIVE_PASSWORD="$HN_LIVE_PASSWORD" TEST_RUNNER_HN_SHOTS="$out/shots" \
  "${xcb[@]}" test-without-building -test-timeouts-enabled NO -resultBundlePath "$out/results/live.xcresult" \
  -only-testing:TalkUITests/TalkLiveTests/testMatrix >"$out/logs/live.log" 2>&1
rc=$?
if ! grep -Eq 'Test Case .*TalkLiveTests testMatrix.* passed \(' "$out/logs/live.log"; then
  echo "No completed Talk live test" >&2
  rc=1
fi
grep -E "^callq |Test Case .*(passed|failed)|error:" "$out/logs/live.log" | sed 's/^/  /'
grep -c " fig " "$out/logs/app-log.txt" | sed 's/^/  figure lines: /'
# Whatever ended the app: crash reports of the run (any name; the host's
# and the simulator's own folder), and the app's log as the simulator kept
# it (the stream above has missed it before).
find "$HOME/Library/Logs/DiagnosticReports" "$HOME/Library/Developer/CoreSimulator/Devices/$udid/data/Library/Logs" \
  -newer "$out/logs/net-steps.txt" -type f \( -name '*.ips' -o -name '*.crash' \) -exec cp {} "$out/shots/" \; 2>/dev/null
xcrun simctl spawn "$udid" log show --last 40m --style compact \
  --predicate 'process == "HearthTalk" OR subsystem == "com.danvics.hearth.talk"' > "$out/logs/app-log-show.txt" 2>&1 || true
# Keep the call service's reason when it sends a system End while the app
# is joining. Limit the artifact to this run's call events and leave the
# system's privacy redaction in place. Never print the log in the job.
xcrun simctl spawn "$udid" log show --last "$(( $(date +%s) - started + 1 ))s" --info --style compact \
  --predicate 'process == "callservicesd" AND (eventMessage CONTAINS[c] "CallAction" OR eventMessage CONTAINS[c] "endCall" OR eventMessage CONTAINS[c] "timed out" OR eventMessage CONTAINS[c] "disconnect" OR eventMessage CONTAINS[c] "failed")' \
  > "$out/logs/call-service.txt" 2>&1 || echo "Call service log unavailable" >&2
xcrun simctl io "$udid" screenshot "$out/shots/talkq-end.png" >/dev/null 2>&1
exit $rc
