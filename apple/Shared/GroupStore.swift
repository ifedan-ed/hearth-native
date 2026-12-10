// Small values the app and its extensions share (the server typed, the
// device's name, the test runner's address, the Problems record, the
// share sheet's last folder), kept as
// one JSON file in the App Group's container.
//
// They were in the App Group's UserDefaults (cfprefsd) until the File
// Provider extension was seen not to read them on the simulator: its core
// was never made (no server) and its own failures, written there, never
// reached the app. The container itself is what the extension already
// opens for the store, so the shared values live beside it. Writes are
// whole-file and atomic; a write racing another loses at most that one
// value's change, which none of these values minds.

import Foundation
import os

enum GroupStore {
    private static let log = Logger(subsystem: "com.danvics.hearth", category: "group-store")

    /// The file: in the App Group's container for an app that names one
    /// (Info.plist's HearthAppGroup: Hearth and its extensions); in the
    /// app's own Application Support for one that does not (Hearth Talk,
    /// which shares nothing with Hearth but the handoff's link). Nil when
    /// the named group has no container (the Mac's test build).
    private static var url: URL? {
        guard let group = Bundle.main.object(forInfoDictionaryKey: "HearthAppGroup") as? String, !group.isEmpty else {
            return URL.applicationSupportDirectory.appending(path: "shared.json")
        }
        guard let container = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group) else {
            return nil
        }
        return container.appending(path: "Library/Application Support/shared.json")
    }

    static func get(_ key: String) -> String? { read()[key] }

    /// Sets `key` to `value` (nil removes it).
    static func set(_ key: String, _ value: String?) {
        guard let url else { return }
        var values = read()
        values[key] = value
        do {
            try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
            try JSONEncoder().encode(values).write(to: url, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
        } catch {
            log.error("write \(key, privacy: .public): \(String(describing: error), privacy: .public)")
        }
    }

    /// Removes every value whose key starts with `prefix`.
    static func removeAll(prefix: String) {
        guard let url else { return }
        let values = read()
        let kept = values.filter { !$0.key.hasPrefix(prefix) }
        guard kept.count != values.count else { return }
        do {
            try JSONEncoder().encode(kept).write(to: url, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
        } catch {
            log.error("remove \(prefix, privacy: .public): \(String(describing: error), privacy: .public)")
        }
    }

    private static func read() -> [String: String] {
        guard let url, let data = try? Data(contentsOf: url) else { return [:] }
        return (try? JSONDecoder().decode([String: String].self, from: data)) ?? [:]
    }
}

