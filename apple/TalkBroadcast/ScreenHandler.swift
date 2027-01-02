// Hearth Talk's broadcast extension: the system runs it while the person
// shares this phone's screen, whichever app is in front, and gives it the
// pictures. LiveKit's handler passes them to Talk through a socket in Talk's
// App Group, and Talk sends them into the call under the call's key
// (Platform/ScreenShare.swift). Nothing is sent from here, and this
// extension holds neither the session nor a key.

import LiveKit
import ReplayKit

final class ScreenHandler: LKSampleHandler, @unchecked Sendable {}
