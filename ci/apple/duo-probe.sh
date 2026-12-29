#!/bin/bash
# ci/apple/duo-probe.sh DEVICEHUBCTL OUT - looks, with no app of ours, at what
# a script can do to the iPhone Duo's simulator through Device Hub: the
# buttons and menus it has, a turn, and two of the system's apps side by
# side. Everything it learns is in OUT.
set -uo pipefail
tool=$1 out=$2
mkdir -p "$out"
udid=$(xcrun simctl list devices available -j |
  jq -r '.devices["com.apple.CoreSimulator.SimRuntime.iOS-27-1"][]|select(.name=="iPhone Duo")|.udid' | head -1)
[ -n "$udid" ] || { echo "no iPhone Duo"; exit 1; }
xcrun simctl boot "$udid"; xcrun simctl bootstatus "$udid" >/dev/null
open "$(xcode-select -p)/Applications/DeviceHub.app" || open -a DeviceHub
sleep 20
see() {
  xcrun simctl io "$udid" screenshot --display=3 "$out/$1-inner.png" >/dev/null 2>&1
  screencapture -x "$out/$1-mac.png"
}
dump() {
  xcrun swift - > "$out/$1-tree.txt" 2>&1 <<'S'
import AppKit
let pid = NSWorkspace.shared.runningApplications.first { $0.localizedName == "Device Hub" || $0.executableURL?.lastPathComponent == "DeviceHub" }!.processIdentifier
let app = AXUIElementCreateApplication(pid)
AXUIElementSetMessagingTimeout(app, 20)
func get(_ e: AXUIElement, _ k: String) -> (CFTypeRef?, AXError) { var v: CFTypeRef?; let r = AXUIElementCopyAttributeValue(e, k as CFString, &v); return (v, r) }
var n = 0
func walk(_ e: AXUIElement, _ d: Int) {
  n += 1; if n > 1500 || d > 45 { return }
  let words = ["AXRole", "AXSubrole", "AXIdentifier", "AXDescription", "AXTitle"].map { get(e, $0).0 as? String ?? "" }
  let (kids, err) = get(e, "AXChildren")
  print(String(repeating: " ", count: d) + words.joined(separator: "|") + (err == .success || err == .noValue || err == .attributeUnsupported ? "" : " children: error \(err.rawValue)"))
  for k in kids as? [AXUIElement] ?? [] { walk(k, d + 1) }
}
print("trusted", AXIsProcessTrusted())
walk(app, 0)
S
}
dump 0
echo "== controls"; "$tool" "$udid" controls
"$tool" "$udid" hinge 180 1; sleep 3; see 1-open
echo "== pose open"; "$tool" "$udid" pose open; sleep 3; see 2-pose
echo "== rotate"; "$tool" "$udid" rotate 1; sleep 4; see 3-rotate
if ! "$tool" "$udid" controls | grep -qi rotate; then
  for menu in Device Controls; do
    echo "== menu $menu"
    osascript -e "tell application \"System Events\" to tell process \"DeviceHub\" to get name of every menu item of menu 1 of menu bar item \"$menu\" of menu bar 1"
  done
  echo "== the menu's turn"
  for menu in Device Controls; do
    osascript -e "tell application \"System Events\" to tell process \"DeviceHub\" to click (first menu item of menu 1 of menu bar item \"$menu\" of menu bar 1 whose name contains \"Rotate Right\")" && break
  done
  sleep 4; see 4-menu
fi
"$tool" "$udid" state
dump 5
echo "== split"
xcrun simctl launch "$udid" com.apple.MobileAddressBook; sleep 5
"$tool" "$udid" press Home; sleep 3; see 5-home
"$tool" "$udid" split Contacts com.apple.Preferences; sleep 5; see 6-split
