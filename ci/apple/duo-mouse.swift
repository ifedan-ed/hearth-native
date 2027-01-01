// ci/apple/duo-mouse.swift - the Mac's mouse and keys for Device Hub, whose
// buttons a script cannot always reach by name (ci/apple/duo-fold.sh).
// X Y: a click there. key CODE [shift]: that key with Command (and Shift).
import AppKit
let a = CommandLine.arguments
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
