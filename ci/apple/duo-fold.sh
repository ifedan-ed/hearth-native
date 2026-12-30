#!/bin/bash
# ci/apple/duo-fold.sh DEVICEHUBCTL DIR - opens and closes the iPhone Duo's
# simulator for the UI tests (.github/workflows/duo.yml): each time a test
# makes DIR/fold, the phone goes to its other state, both its screens are
# pictured (DIR/N-open-inner.png ...), and the file is taken away. The phone
# boots closed. DIR/look, with a name in it, is a picture of both screens
# alone (DIR/look-NAME-inner.png ...). DIR/do is one thing done by Device
# Hub's own buttons: "right" and "left" turn the phone a quarter, "split NAME"
# puts the app NAME beside Settings, "closed" closes it if it is open. Runs until it is stopped.
set -uo pipefail
tool=$1 dir=$2
open=false n=0
udid=$(xcrun simctl list devices available -j |
  jq -r '.devices["com.apple.CoreSimulator.SimRuntime.iOS-27-1"][]|select(.name=="iPhone Duo")|.udid' | head -1)
[ -n "$udid" ] || { echo "no iPhone Duo"; exit 1; }
# Device Hub's window is wanted for DIR/do alone, not to open and close, and
# takes its time: it is started first.
# This Xcode's own: by its name alone the Mac opens another Xcode's.
hub="$(xcode-select -p)/../Applications/DeviceHub.app"
open "$hub"
swiftc -O "$(dirname "$0")/duo-mouse.swift" -o "$dir/mouse"

# A quarter turn of the open phone: by the tool when it sees Device Hub's
# buttons, else by Device Hub's keys (Command and an arrow). Its own hinge
# is opened first (the last button of its bar), or its turn closes the phone.
quarter() {
  if "$tool" "$udid" controls 2>/dev/null | grep -qi rotate; then
    if [ "$1" = right ]; then "$tool" "$udid" rotate 1; else "$tool" "$udid" rotate 3; fi
    return
  fi
  open "$hub"; sleep 1
  "$dir/mouse" 743 679; sleep 3
  if [ "$1" = right ]; then "$dir/mouse" key 124; else "$dir/mouse" key 123; fi
  sleep 3
}
# The Home Screen, with Device Hub's own hinge opened first: with it closed
# (duo-fold's own opening does not move it) its Home button did not leave
# the app. By its button, then by its key; the tool's list of what is on the
# screen says whether the Home Screen came.
home() {
  "$tool" "$udid" pose open; sleep 3
  local way
  for way in button key button key; do
    if [ "$way" = button ]; then "$tool" "$udid" press Home
    else open "$hub"; sleep 1; "$dir/mouse" key 4 shift; fi
    for _ in 1 2 3; do
      sleep 2
      if "$tool" "$udid" tree 2>/dev/null | grep -q spotlight-search-button; then
        echo "Home by $way"; return 0
      fi
    done
  done
  xcrun simctl io "$udid" screenshot --display=3 "$dir/no-home-inner.png"
  return 1
}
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
    screencapture -x "$dir/mac-$verb.png"
    # Not the file taken away when it fails: the test then says so. Tried
    # once: a second turn would be one too many.
    case $verb in
      right|left) quarter "$verb" ;;
      closed) if $open; then "$tool" "$udid" hinge 0 1 && open=false; fi ;;
      split) home && "$tool" "$udid" split "$name" com.apple.Preferences ;;
    esac && rm -f "$dir/do" || mv "$dir/do" "$dir/do-failed"
    screencapture -x "$dir/mac-$verb-after.png"
    xcrun simctl io "$udid" screenshot --display=3 "$dir/after-$verb-inner.png"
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
