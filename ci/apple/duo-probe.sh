#!/bin/bash
# ci/apple/duo-probe.sh DEVICEHUBCTL OUT - looks, with no app of ours, at what
# a script can do to the iPhone Duo's simulator when Device Hub's
# accessibility tree is empty: mouse clicks on its buttons, its keyboard
# shortcuts, touches sent to the phone itself, and whether Device Hub started
# again answers. Everything it learns is in OUT.
set -uo pipefail
tool=$1 out=$2
mkdir -p "$out"
udid=$(xcrun simctl list devices available -j |
  jq -r '.devices["com.apple.CoreSimulator.SimRuntime.iOS-27-1"][]|select(.name=="iPhone Duo")|.udid' | head -1)
[ -n "$udid" ] || { echo "no iPhone Duo"; exit 1; }

# mouse X Y: a click there. mouse key CODE: that key with Command (and Shift
# when a third word is given). mouse find PICTURE WORDS: where a picture has
# these words, as fractions of its width and height.
cat > "$out/mouse.swift" <<'S'
import AppKit
import Vision
let a = CommandLine.arguments
if a[1] == "find" {
  let r = VNRecognizeTextRequest()
  try! VNImageRequestHandler(url: URL(fileURLWithPath: a[2])).perform([r])
  for o in r.results ?? [] {
    guard let t = o.topCandidates(1).first?.string, t.localizedCaseInsensitiveContains(a[3]) else { continue }
    print(o.boundingBox.midX, 1 - o.boundingBox.midY); exit(0)
  }
  exit(1)
}
if a[1] == "key" {
  for down in [true, false] {
    let e = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(a[2])!, keyDown: down)!
    e.flags = a.count > 3 ? [.maskCommand, .maskShift] : .maskCommand
    e.post(tap: .cghidEventTap); usleep(80_000)
  }
  exit(0)
}
let p = CGPoint(x: Double(a[1])!, y: Double(a[2])!)
for t in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
  CGEvent(mouseEventSource: nil, mouseType: t, mouseCursorPosition: p, mouseButton: .left)!.post(tap: .cghidEventTap)
  usleep(120_000)
}
S
swiftc -O "$out/mouse.swift" -o "$out/mouse" || exit 1
mouse=$out/mouse

see() {
  xcrun simctl io "$udid" screenshot --display=3 "$out/$1-inner.png" >/dev/null 2>&1
  screencapture -x "$out/$1-mac.png"
  echo "-- $1: $(sips -g pixelWidth -g pixelHeight "$out/$1-inner.png" | awk '/pixel/{print $2}' | xargs)"
}
xcrun simctl boot "$udid"; xcrun simctl bootstatus "$udid" >/dev/null
open -a DeviceHub; sleep 20
echo "== programs"; pgrep -lf DeviceHub
echo "== controls"; "$tool" "$udid" controls
osascript -e 'tell application "DeviceHub" to activate'; sleep 2
echo "== click open"; "$mouse" 743 679; sleep 5; see 1-open; "$tool" "$udid" state
echo "== click turn"; "$mouse" 638 679; sleep 5; see 2-turned; "$tool" "$udid" state
echo "== Command-Right"; "$mouse" key 124; sleep 5; see 3-key-right
echo "== Command-Left"; "$mouse" key 123; sleep 5; see 4-key-left
echo "== Command-Shift-H from Settings"
xcrun simctl launch "$udid" com.apple.Preferences; sleep 5; see 5-settings
"$mouse" key 4 shift; sleep 4; see 6-home

# Device Hub started again; the phone too, since quitting it may stop it.
echo "== started again"
osascript -e 'tell application "DeviceHub" to quit'; sleep 5
xcrun simctl boot "$udid" 2>/dev/null; xcrun simctl bootstatus "$udid" >/dev/null
open -a DeviceHub; sleep 20
"$tool" "$udid" controls; "$tool" "$udid" hinge 180 1; sleep 3
"$tool" "$udid" rotate 1; sleep 4; see 7-again

# Side by side by touches alone: Settings held on the Home Screen, its menu's
# Split View line found by its words, another app started beside it.
echo "== split by touch"
"$mouse" key 4 shift; sleep 3; see 8-home
if at=$("$mouse" find "$out/8-home-inner.png" Settings); then
  read -r x y <<<"$at"
  y=$(awk "BEGIN{print $y - 0.06}")
  echo "Settings' icon at $x $y"
  "$tool" "$udid" --display inner touch "$x" "$y" 1.0; sleep 2; see 9-menu
  if at=$("$mouse" find "$out/9-menu-inner.png" Split); then
    "$tool" "$udid" --display inner touch $at; sleep 3; see 10-chosen
    xcrun simctl launch "$udid" com.apple.mobilesafari; sleep 6; see 11-beside
  else echo "no Split in the menu"; fi
else echo "no Settings on the Home Screen"; fi
"$tool" "$udid" state
