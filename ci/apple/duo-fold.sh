#!/bin/bash
# ci/apple/duo-fold.sh DEVICEHUBCTL DIR - opens and closes the iPhone Duo's
# simulator for the UI tests (.github/workflows/duo.yml): each time a test
# makes DIR/fold, the phone goes to its other state, both its screens are
# pictured (DIR/N-open-inner.png ...), and the file is taken away. The phone
# boots closed. DIR/look, with a name in it, is a picture of both screens
# alone (DIR/look-NAME-inner.png ...). Runs until it is stopped.
set -uo pipefail
tool=$1 dir=$2
open=false n=0
udid=$(xcrun simctl list devices available -j |
  jq -r '.devices["com.apple.CoreSimulator.SimRuntime.iOS-27-1"][]|select(.name=="iPhone Duo")|.udid' | head -1)
[ -n "$udid" ] || { echo "no iPhone Duo"; exit 1; }
while sleep 0.3; do
  if [ -s "$dir/look" ]; then
    name=$(tr -cd 'a-z0-9-' < "$dir/look")
    xcrun simctl io "$udid" screenshot --display=1 "$dir/look-$name-outer.png"
    xcrun simctl io "$udid" screenshot --display=3 "$dir/look-$name-inner.png"
    rm -f "$dir/look"
  fi
  [ -e "$dir/fold" ] || continue
  n=$((n + 1))
  if $open; then open=false angle=0 state=closed; else open=true angle=180 state=open; fi
  echo "== $n: $state ($(date +%H:%M:%S))"
  # Not the file taken away when it fails: the test then says so.
  "$tool" "$udid" hinge $angle 1 || continue
  sleep 2
  xcrun simctl io "$udid" screenshot --display=1 "$dir/$(printf %02d $n)-$state-outer.png"
  xcrun simctl io "$udid" screenshot --display=3 "$dir/$(printf %02d $n)-$state-inner.png"
  rm -f "$dir/fold"
done
