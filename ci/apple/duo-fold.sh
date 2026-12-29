#!/bin/bash
# ci/apple/duo-fold.sh DEVICEHUBCTL DIR - opens and closes the iPhone Duo's
# simulator for the UI tests (.github/workflows/duo.yml): each time a test
# makes DIR/fold, the phone goes to its other state, both its screens are
# pictured (DIR/N-open-inner.png ...), and the file is taken away. The phone
# boots closed. DIR/look, with a name in it, is a picture of both screens
# alone (DIR/look-NAME-inner.png ...). DIR/do is one thing done by Device
# Hub's own buttons: "right" and "left" turn the phone a quarter, "split NAME"
# puts the app NAME beside Settings. Runs until it is stopped.
set -uo pipefail
tool=$1 dir=$2
open=false n=0
udid=$(xcrun simctl list devices available -j |
  jq -r '.devices["com.apple.CoreSimulator.SimRuntime.iOS-27-1"][]|select(.name=="iPhone Duo")|.udid' | head -1)
[ -n "$udid" ] || { echo "no iPhone Duo"; exit 1; }
# Device Hub's window is wanted for DIR/do alone, not to open and close, and
# takes its time: it is started first.
hub="$(xcode-select -p)/Applications/DeviceHub.app"
if [ -d "$hub" ]; then open "$hub"; else open -a DeviceHub; fi
while sleep 0.3; do
  if [ -s "$dir/look" ]; then
    name=$(tr -cd 'a-z0-9-' < "$dir/look")
    xcrun simctl io "$udid" screenshot --display=1 "$dir/look-$name-outer.png"
    xcrun simctl io "$udid" screenshot --display=3 "$dir/look-$name-inner.png"
    rm -f "$dir/look"
  fi
  if [ -s "$dir/do" ]; then
    read -r verb name < "$dir/do" || true
    echo "== $verb $name ($(date +%H:%M:%S))"
    # Its buttons may come long after its window on a busy Mac; the first
    # look at them opens the window.
    for _ in 1 2 3 4 5 6 7 8; do
      [ -z "$("$tool" "$udid" controls 2>&1 | tee /dev/stderr | grep -i rotate)" ] || break
      sleep 5
    done
    screencapture -x "$dir/mac-$verb.png"
    # Not the file taken away when it fails: the test then says so. Tried
    # once: a second turn would be one too many.
    case $verb in
      right) "$tool" "$udid" rotate 1 ;;
      left) "$tool" "$udid" rotate 3 ;;
      split) "$tool" "$udid" press Home && sleep 2 && "$tool" "$udid" split "$name" com.apple.Preferences ;;
    esac && rm -f "$dir/do" || mv "$dir/do" "$dir/do-failed"
    "$tool" "$udid" state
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
