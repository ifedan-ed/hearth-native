// A wiped device (Hearth's remote wipe, 401 `device_wiped`): what every
// app of Hearth's deletes of its own, after the core has deleted the
// session, the store and the account's folders. Hearth adds its Files
// domain and web data (DeviceWipe); Hearth Talk its notifications
// (TalkWipe).

import Foundation
import os

enum AppDataWipe {
    private static let log = Logger(subsystem: "com.danvics.hearth", category: "wipe")

    /// The Keychain items of the app's service (the session, Talk's keys),
    /// the caches, and the settings.
    static func run() {
        if let group = try? LaunchSettings.value("HearthKeychainGroup") {
            KeychainStore(group: group).deleteAll()
        }
        caches()
        if let id = Bundle.main.bundleIdentifier { UserDefaults.standard.removePersistentDomain(forName: id) }
    }

    /// The URL cache, the caches folder and the temporary files.
    static func caches() {
        URLCache.shared.removeAllCachedResponses()
        let fm = FileManager.default
        for dir in [fm.urls(for: .cachesDirectory, in: .userDomainMask).first, fm.temporaryDirectory].compactMap({ $0 }) {
            for item in (try? fm.contentsOfDirectory(at: dir, includingPropertiesForKeys: nil)) ?? [] {
                do { try fm.removeItem(at: item) } catch { log.error("remove \(item.lastPathComponent, privacy: .public): \(error)") }
            }
        }
    }
}
