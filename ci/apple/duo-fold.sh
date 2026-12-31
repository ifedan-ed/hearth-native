#!/bin/bash
# ci/apple/duo-fold.sh DEVICEHUBCTL DIR - opens and closes the iPhone Duo's
# simulator for the UI tests (.github/workflows/duo.yml): each time a test
# makes DIR/fold, the phone goes to its other state, both its screens are
# pictured (DIR/N-open-inner.png ...), and the file is taken away. The phone
# boots closed. DIR/look, with a name in it, is a picture of both screens
# alone (DIR/look-NAME-inner.png ...). DIR/do is one thing done by Device
# Hub's own buttons: "right" and "left" turn the phone a quarter, "split NAME"
# puts the app NAME beside Settings, "closed" closes it if it is open,
# "home" presses Home, "board" starts the Home Screen itself, "hold NAME" holds
# an icon for a second, for its menu, "start ID" starts an app. Runs until it is
# stopped.
set -uo pipefail
tool=$1 dir=$2
open=false n=0
udid=$(xcrun simctl list devices available -j |
  jq -r '.devices["com.apple.CoreSimulator.SimRuntime.iOS-27-1"][]|select(.name=="iPhone Duo")|.udid' | head -1)
[ -n "$udid" ] || { echo "no iPhone Duo"; exit 1; }
# Device Hub's window takes its time: it is started first.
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
# Opens or closes the phone, by the system's own test sweep: Device Hub's
# buttons for it did nothing on a busy Mac (run 52679767702), or closed a
# phone the sweep had opened (run 52670129294).
hinge() {
  local angle=0
  [ "$1" = closed ] || angle=180
  "$tool" "$udid" hinge $angle 1
}
# The Home Screen: by Device Hub's button, by starting the Home Screen's own
# program, or by Device Hub's key, as the button is at times not heard; the
# tool's list of what is on the screen says whether the Home Screen came.
home() {
  local way
  for way in button springboard key button springboard; do
    case $way in
      button) "$tool" "$udid" press Home ;;
      springboard) xcrun simctl launch "$udid" com.apple.springboard ;;
      key) open "$hub"; sleep 1; "$dir/mouse" key 4 shift ;;
    esac
    for _ in 1 2 3; do
      sleep 2
      # Read to its end first: a grep that stops early breaks the tool off,
      # which with pipefail counted as no Home Screen (run 52700180425).
      "$tool" "$udid" tree > "$dir/tree.txt" 2>&1
      if grep -q spotlight-search-button "$dir/tree.txt"; then
        echo "Home by $way"; return 0
      fi
    done
    echo "no Home by $way ($(date +%H:%M:%S))"
    xcrun simctl io "$udid" screenshot --display=3 "$dir/no-home-$way-inner.png"
  done
  # The tool at times sees nothing of a Home Screen that is there (its
  # pictures showed it): what comes next says so when it is not.
}
# The app NAME beside Settings. A hold on the icon is lost now and then (run
# 52758157183); the tool is then back at the Home Screen, and it is tried again.
beside() {
  local try hold
  for try in 1 2 3; do
    home
    "$tool" "$udid" split "$1" com.apple.Preferences && return
    # Its steps one by one, on the Home Screen page it left, with shorter
    # holds: on a busy Mac the finger is lifted late, and its hold of a
    # second had the icons moved about instead (run 52909514423).
    for hold in 0.7 0.5 0.35 0.2; do
      "$tool" "$udid" longpress "$1" $hold; sleep 3
      xcrun simctl io "$udid" screenshot --display=3 "$dir/split-menu-$try-$hold-inner.png"
      if "$tool" "$udid" tap com.apple.springboardhome.application-shortcut-item.open-in-split; then
        sleep 2
        xcrun simctl launch "$udid" com.apple.Preferences && { echo "split by its steps, held $hold"; return; }
      fi
      # Ends the moving of icons, or leaves the app a short hold opened.
      "$tool" "$udid" press Home; sleep 2
    done
  done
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
      closed) if $open; then hinge closed && open=false; fi ;;
      split) beside "$name" ;;
      home) "$tool" "$udid" press Home; sleep 2 ;;
      board) xcrun simctl launch "$udid" com.apple.springboard; sleep 2 ;;
      hold) "$tool" "$udid" longpress "$name" 1.0; sleep 1 ;;
      start) xcrun simctl launch "$udid" "$name" ;;
    esac && rm -f "$dir/do" || mv "$dir/do" "$dir/do-failed"
    screencapture -x "$dir/mac-$verb-after.png"
    xcrun simctl io "$udid" screenshot --display=3 "$dir/after-$verb-inner.png"
    "$tool" "$udid" state
  fi
  [ -e "$dir/fold" ] || continue
  n=$((n + 1))
  if $open; then open=false state=closed; else open=true state=open; fi
  echo "== $n: $state ($(date +%H:%M:%S))"
  # Not the file taken away when it fails: the test then says so.
  hinge $state || continue
  sleep 2
  xcrun simctl io "$udid" screenshot --display=1 "$dir/$(printf %02d $n)-$state-outer.png"
  xcrun simctl io "$udid" screenshot --display=3 "$dir/$(printf %02d $n)-$state-inner.png"
  rm -f "$dir/fold"
done
