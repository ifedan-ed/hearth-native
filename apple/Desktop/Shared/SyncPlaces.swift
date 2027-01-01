// What the app and its LaunchAgent's program both know: the agent's name
// and where the accounts' services have their homes.

import Foundation

enum SyncPlaces {
    /// The LaunchAgent's label (com.danvics.hearth.desktop.sync.plist).
    static let label = "com.danvics.hearth.desktop.sync"

    /// The desktop's own folder: accounts.json, settings.json and, under
    /// accounts/, each account's service home.
    static let state = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        .appending(path: "Hearth Desktop")

    /// Runs launchctl with `arguments` on this person's agent; true when it
    /// did as asked.
    @discardableResult
    static func launchctl(_ arguments: String...) -> Bool {
        let p = Process()
        p.executableURL = URL(filePath: "/bin/launchctl")
        p.arguments = arguments + ["gui/\(getuid())/\(label)"]
        p.standardOutput = FileHandle.nullDevice
        p.standardError = FileHandle.nullDevice
        guard (try? p.run()) != nil else { return false }
        p.waitUntilExit()
        return p.terminationStatus == 0
    }
}
